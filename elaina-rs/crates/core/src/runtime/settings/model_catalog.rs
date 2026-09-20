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

use std::collections::BTreeSet;

use crate::infra::providers::model_catalog::{
    fetch_provider_models, CatalogProvider, DEFAULT_REFRESH_TTL_SECS,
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
            "refresh_all_provider_models" => Some(self.refresh_all_provider_models().await),
            "upsert_manual_model" => Some(self.upsert_manual_model(command)),
            "seed_provider_presets" => Some(self.seed_provider_presets(command)),
            "remove_provider_models" => Some(self.remove_provider_models(command)),
            "rename_provider_models" => Some(self.rename_provider_models(command)),
            _ => None,
        }
    }

    async fn refresh_provider_models(
        &self,
        command: &AppCommand,
    ) -> Result<serde_json::Value> {
        let provider = payload_str(command, "provider")?.to_string();
        let entry = self.refresh_one_provider(&provider).await;
        serde_json::to_value(entry).map_err(AppError::from)
    }

    async fn refresh_all_provider_models(&self) -> Result<serde_json::Value> {
        let config = self.current_runtime_config();
        let providers: Vec<String> = config.providers.keys().cloned().collect();

        let mut entries: Vec<CatalogProvider> = Vec::new();
        for chunk in providers.chunks(MAX_PARALLEL_REFRESHES) {
            let mut handles = Vec::new();
            for provider in chunk {
                handles.push(self.refresh_one_provider(provider));
            }
            let results = futures::future::join_all(handles).await;
            entries.extend(results);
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
        let base_url = provider_config.base_url.clone();
        let api_key = provider_config.api_key.clone();

        match fetch_provider_models(&base_url, &api_key).await {
            Ok(models) => self
                .model_catalog
                .merge_live(provider, &base_url, models)
                .unwrap_or_else(|error| {
                    tracing::warn!(provider, "Failed to persist model catalog entry: {error}");
                    CatalogProvider::unavailable(provider)
                }),
            Err(error) => {
                tracing::warn!(provider, "Model list refresh failed: {error}");
                self.model_catalog
                    .record_failure(provider, &base_url, error.to_string())
                    .unwrap_or_else(|_| CatalogProvider::unavailable(provider))
            }
        }
    }

    fn upsert_manual_model(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let provider = payload_str(command, "provider")?;
        let model = payload_str(command, "model")?;
        let entry = self.model_catalog.upsert_manual(provider, model)?;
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
            if provider.base_url.trim().is_empty() || provider.api_key.trim().is_empty() {
                continue;
            }
            if self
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
