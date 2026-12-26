//! Model catalog settings surface.
//!
//! ```text
//! settings_read  { scope: "model_catalog" }
//! settings_write { action: "refresh_provider_models", provider }
//! settings_write { action: "refresh_all_provider_models" }
//! settings_write { action: "upsert_manual_model", provider, model }
//! settings_write { action: "seed_provider_presets", provider, models }
//! settings_write { action: "remove_provider_models", provider }
//! settings_write { action: "rename_provider_models", from, to }
//! ```
//!
//! The catalog is the single source of truth shared by the Providers and Models
//! settings surfaces. Refresh actions run here so that desktop, mobile, and
//! adapter clients all mutate the same persisted record.

use std::collections::{BTreeSet, HashMap};

use crate::infra::loader::config::ProviderConfig;

use crate::infra::providers::model_catalog::{
    catalog_source_id_with_api_type, CatalogProvider, DEFAULT_REFRESH_TTL_SECS,
};
use crate::interface::command::AppCommand;
use crate::{AppError, Result};

use super::super::helpers::{payload_str, payload_string_list};

/// Upper bound on parallel provider refreshes. Keeps a machine with many
/// configured providers from opening an unbounded number of sockets.
const MAX_PARALLEL_REFRESHES: usize = 3;

impl super::super::AppRuntime {
    pub(super) fn dispatch_model_catalog_read(
        &self,
        scope: &str,
        _command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match scope {
            "model_catalog" => {
                Some(serde_json::to_value(self.model_catalog.snapshot()).map_err(AppError::from))
            }
            _ => None,
        }
    }

    pub(super) async fn dispatch_model_catalog_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match action {
            "refresh_provider_models" => Some(self.refresh_provider_models(command).await),
            "refresh_all_provider_models" => Some(self.refresh_all_provider_models(command).await),
            "upsert_manual_model" => Some(self.upsert_manual_model(command)),
            "seed_provider_presets" => Some(self.seed_provider_presets(command)),
            "remove_provider_models" => Some(self.remove_provider_models(command)),
            "rename_provider_models" => Some(self.rename_provider_models(command)),
            _ => None,
        }
    }

    async fn refresh_provider_models(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let provider = payload_str(command, "provider")?.to_string();
        // A draft connection previews discovery without saving unrelated form
        // fields. Older callers continue to use the saved runtime connection.
        let draft: Option<ProviderConfig> = command
            .payload
            .get("provider_config")
            .map(|value| serde_json::from_value(value.clone()))
            .transpose()?;
        let entry = match draft {
            Some(config) => {
                self.model_catalog
                    .refresh_with_key_pool(
                        &provider,
                        &config.base_url,
                        &config.api_key,
                        &config.api_keys,
                        config.api_key_strategy,
                        config.api_type,
                    )
                    .await?
            }
            None => self.refresh_one_provider(&provider).await,
        };
        serde_json::to_value(entry).map_err(AppError::from)
    }

    async fn refresh_all_provider_models(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let config = self.current_runtime_config();
        let providers: HashMap<String, ProviderConfig> = command
            .payload
            .get("providers")
            .map(|value| serde_json::from_value(value.clone()))
            .transpose()?
            .unwrap_or(config.providers);
        let providers: Vec<_> = providers.into_iter().collect();

        let mut entries: Vec<CatalogProvider> = Vec::new();
        for chunk in providers.chunks(MAX_PARALLEL_REFRESHES) {
            let mut handles = Vec::new();
            for (provider, config) in chunk {
                handles.push(self.model_catalog.refresh_with_key_pool(
                    provider,
                    &config.base_url,
                    &config.api_key,
                    &config.api_keys,
                    config.api_key_strategy,
                    config.api_type,
                ));
            }
            let results = futures::future::join_all(handles).await;
            for result in results {
                entries.push(result?);
            }
        }

        let snapshot = self.model_catalog.snapshot();
        Ok(serde_json::json!({
            "version": snapshot.version,
            "providers": snapshot.providers,
            "refreshed": entries,
        }))
    }

    /// Refresh one provider, folding every failure into a recorded `stale` or
    /// `error` state instead of failing the whole batch.
    async fn refresh_one_provider(&self, provider: &str) -> CatalogProvider {
        let config = self.current_runtime_config();
        let Some(provider_config) = config.providers.get(provider) else {
            return self
                .model_catalog
                .record_failure(provider, "", "提供商不存在")
                .unwrap_or_else(|_| CatalogProvider::unavailable(provider));
        };
        self.model_catalog
            .refresh_with_key_pool(
                provider,
                &provider_config.base_url,
                &provider_config.api_key,
                &provider_config.api_keys,
                provider_config.api_key_strategy,
                provider_config.api_type,
            )
            .await
            .unwrap_or_else(|error| {
                tracing::warn!(
                    provider,
                    "Model catalog refresh could not be published: {error}"
                );
                CatalogProvider::unavailable(provider)
            })
    }

    fn upsert_manual_model(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let provider = payload_str(command, "provider")?;
        let model = payload_str(command, "model")?;
        let config: Option<ProviderConfig> = command
            .payload
            .get("provider_config")
            .map(|value| serde_json::from_value(value.clone()))
            .transpose()?;
        let entry = match config {
            Some(config) => self.model_catalog.upsert_manual_with_api_type(
                provider,
                model,
                &config.base_url,
                config.primary_api_key(),
                config.api_type,
            )?,
            None => self.model_catalog.upsert_manual(provider, model)?,
        };
        serde_json::to_value(entry).map_err(AppError::from)
    }

    fn seed_provider_presets(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let provider = payload_str(command, "provider")?;
        let models = payload_string_list(command, "models")?;
        let entry = self.model_catalog.seed_presets(provider, models)?;
        serde_json::to_value(entry).map_err(AppError::from)
    }

    fn remove_provider_models(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let provider = payload_str(command, "provider")?;
        self.model_catalog.remove_provider(provider)?;
        Ok(serde_json::Value::Null)
    }

    fn rename_provider_models(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let from = payload_str(command, "from")?;
        let to = payload_str(command, "to")?;
        self.model_catalog.rename_provider(from, to)?;
        Ok(serde_json::Value::Null)
    }

    /// Providers that should be refreshed in the background: configured, with a
    /// usable endpoint and key, and past the freshness window.
    pub fn model_catalog_refresh_targets(&self) -> Vec<String> {
        let config = self.current_runtime_config();
        let mut targets = BTreeSet::new();
        for (name, provider) in config.providers.iter() {
            if provider.base_url.trim().is_empty()
                || matches!(
                    provider.api_type,
                    crate::infra::loader::config::ProviderApiType::AzureOpenai
                        | crate::infra::loader::config::ProviderApiType::ComfyUi
                )
            {
                continue;
            }
            if self
                .model_catalog
                .provider(name)
                .map(|entry| {
                    entry.source_id
                        != catalog_source_id_with_api_type(
                            &provider.base_url,
                            provider.primary_api_key(),
                            provider.api_type,
                        )
                })
                .unwrap_or(true)
                || self
                    .model_catalog
                    .needs_refresh(name, DEFAULT_REFRESH_TTL_SECS)
            {
                targets.insert(name.clone());
            }
        }
        targets.into_iter().collect()
    }

    /// Background refresh used on startup. Failures are recorded in the catalog
    /// and never propagate to the caller.
    pub async fn refresh_model_catalog_in_background(&self) {
        for provider in self.model_catalog_refresh_targets() {
            let _ = self.refresh_one_provider(&provider).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primary_api_key_falls_back_to_first_non_empty_pool_key() {
        let mut config: ProviderConfig = serde_json::from_value(serde_json::json!({
            "api_key": "   ",
            "api_keys": ["", "  sk-pool-first  ", "sk-pool-second"]
        }))
        .unwrap();
        assert_eq!(config.primary_api_key(), "sk-pool-first");

        config.api_key = " sk-primary ".into();
        assert_eq!(config.primary_api_key(), "sk-primary");

        config.api_key.clear();
        config.api_keys.clear();
        assert_eq!(config.primary_api_key(), "");
    }
}
