//! Scoped, snapshot-checked edits to shared provider connections.
use crate::infra::loader::config::{
    load_runtime_config, runtime_config_write_lock, save_runtime_config_vfs, ProviderConfig,
    RuntimeConfig, StardustConfig,
};
use crate::infra::loader::env::env_expand;
use crate::infra::loader::paths::get_config_dir;
use crate::infra::vfs::VfsMount;
use crate::interface::command::AppCommand;
use crate::{AppError, Result};
use serde_json::{json, Value};
use std::path::Path;

struct ProviderUpsert {
    id: String,
    provider: ProviderConfig,
    expected: Option<ProviderConfig>,
}

fn parse_upsert(payload: &Value) -> Result<ProviderUpsert> {
    let id = payload
        .get("provider_id")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::Parse("missing string provider_id".into()))?;
    if id.is_empty()
        || id.len() > 128
        || id.trim() != id
        || matches!(id, "." | "..")
        || id
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
    {
        return Err(AppError::Parse("invalid provider_id".into()));
    }
    let provider = serde_json::from_value(
        payload
            .get("provider")
            .cloned()
            .ok_or_else(|| AppError::Parse("missing provider config".into()))?,
    )
    .map_err(|error| AppError::Parse(format!("invalid provider config: {error}")))?;
    let expected = payload
        .get("expected_provider")
        .ok_or_else(|| AppError::Parse("missing expected_provider snapshot".into()))?;
    let expected = if expected.is_null() {
        None
    } else {
        Some(serde_json::from_value(expected.clone()).map_err(|error| {
            AppError::Parse(format!("invalid expected_provider snapshot: {error}"))
        })?)
    };
    Ok(ProviderUpsert {
        id: id.to_owned(),
        provider,
        expected,
    })
}

/// Compare typed values, including defaults, instead of JSON field ordering or
/// optional serialization details. A null snapshot means the ID must be absent.
fn merge_upsert(mut current: RuntimeConfig, request: &ProviderUpsert) -> Result<RuntimeConfig> {
    if serde_json::to_value(current.providers.get(&request.id))?
        != serde_json::to_value(&request.expected)?
    {
        return Err(AppError::Config(
            "Provider 设置已被其他操作修改，请重新加载后再保存。".into(),
        ));
    }
    let mut provider = request.provider.clone();
    // Match authoritative load semantics for this connection, so the returned
    // and published snapshots remain usable for the next compare-and-swap.
    provider.base_url = env_expand(&provider.base_url);
    provider.api_key = env_expand(&provider.api_key);
    current.providers.insert(request.id.clone(), provider);
    current.validate_budgets()?;
    Ok(current)
}

async fn persist_upsert(
    config_dir: &Path,
    vfs: &VfsMount,
    request: ProviderUpsert,
    publish: impl FnOnce(RuntimeConfig) + Send,
) -> Result<Value> {
    let _write = runtime_config_write_lock().lock().await;
    // Reload inside the shared transaction: neither the UI draft nor the live
    // runtime snapshot may replace a newer unrelated-domain write.
    let config = merge_upsert(load_runtime_config(config_dir)?, &request)?;
    save_runtime_config_vfs(vfs, &config).await?;
    let response = json!({"success":true,"providers":config.providers});
    publish(config);
    Ok(response)
}

impl super::super::AppRuntime {
    pub(super) async fn upsert_provider_config(&self, command: &AppCommand) -> Result<Value> {
        persist_upsert(
            &get_config_dir(),
            &self.vfs_mount,
            parse_upsert(&command.payload)?,
            |config| self.publish_runtime_config(config),
        )
        .await
    }
}

pub(super) fn parse_expected_stardust(payload: &Value) -> Result<Option<StardustConfig>> {
    payload
        .get("expected_stardust")
        .map(|value| {
            serde_json::from_value(value.clone()).map_err(|error| {
                AppError::Parse(format!("invalid expected_stardust snapshot: {error}"))
            })
        })
        .transpose()
}

pub(super) fn check_stardust_snapshot(
    current: &StardustConfig,
    expected: Option<&StardustConfig>,
) -> Result<()> {
    if let Some(expected) = expected {
        if serde_json::to_value(current)? != serde_json::to_value(expected)? {
            return Err(AppError::Config(
                "Stardust 设置已被其他操作修改，请重新加载后再保存。".into(),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::vfs::LocalFsBackend;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    struct Fixture {
        root: std::path::PathBuf,
        vfs: VfsMount,
    }

    impl Fixture {
        async fn new() -> Self {
            let root = std::env::temp_dir().join(crate::interface::new_protocol_id("provider-cas"));
            let vfs = VfsMount::new();
            vfs.mount("/sys", Arc::new(LocalFsBackend::new(root.clone())));
            let mut config = RuntimeConfig::default();
            config.traveler.name = "provider-test-traveler".into();
            config.agent_runtime.max_iterations = 19;
            config.stardust.persona = "provider-test-platform".into();
            save_runtime_config_vfs(&vfs, &config).await.unwrap();
            Self { root, vfs }
        }

        fn load(&self) -> RuntimeConfig {
            load_runtime_config(&self.root).unwrap()
        }

        fn bytes(&self) -> Vec<u8> {
            std::fs::read(self.root.join("setting.yaml")).unwrap()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn request(id: &str, url: &str, expected: Value) -> ProviderUpsert {
        parse_upsert(
            &json!({"provider_id":id,"provider":{"base_url":url},"expected_provider":expected}),
        )
        .unwrap()
    }

    fn without_providers(config: &RuntimeConfig) -> Value {
        let mut value = serde_json::to_value(config).unwrap();
        value.as_object_mut().unwrap().remove("providers");
        value
    }

    #[test]
    fn provider_request_requires_snapshot_and_bounded_exact_id() {
        assert!(parse_upsert(&json!({"provider_id":"ok","provider":{}})).is_err());
        for id in [
            "",
            " ",
            " leading",
            "trailing ",
            ".",
            "..",
            "a/b",
            "a\\b",
            "a:b",
            "a\nb",
            &"x".repeat(129),
        ] {
            assert!(
                parse_upsert(&json!({"provider_id":id,"provider":{},"expected_provider":null}))
                    .is_err(),
                "accepted {id:?}"
            );
        }
        for payload in [
            json!({"provider_id":1,"provider":{},"expected_provider":null}),
            json!({"provider_id":"ok","provider":null,"expected_provider":null}),
            json!({"provider_id":"ok","provider":{},"expected_provider":false}),
            json!({"provider_id":"ok","provider":{"max_tokens":-1},"expected_provider":null}),
        ] {
            assert!(parse_upsert(&payload).is_err());
        }
        assert!(parse_upsert(
            &json!({"provider_id":"共享连接","provider":{},"expected_provider":null})
        )
        .is_ok());
    }

    #[tokio::test]
    async fn provider_placeholder_resolution_matches_publication_response_and_reopen() {
        let fixture = Fixture::new().await;
        let initial = fixture.load();
        let upsert = parse_upsert(&json!({
            "provider_id":"resolved",
            "provider":{"base_url":"${https://literal.invalid/v1}","api_key":"${sk-literal-fixture}"},
            "expected_provider":null
        })).unwrap();
        let response = persist_upsert(&fixture.root, &fixture.vfs, upsert, |published| {
            assert_eq!(
                published.providers["resolved"].base_url,
                "https://literal.invalid/v1"
            );
            assert_eq!(
                published.providers["resolved"].api_key,
                "sk-literal-fixture"
            );
        })
        .await
        .unwrap();
        let reopened = fixture.load();
        assert_eq!(
            response["providers"],
            serde_json::to_value(&reopened.providers).unwrap()
        );
        assert_eq!(without_providers(&initial), without_providers(&reopened));
        persist_upsert(
            &fixture.root,
            &fixture.vfs,
            request(
                "resolved",
                "https://next.invalid",
                response["providers"]["resolved"].clone(),
            ),
            |_| {},
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn provider_update_preserves_every_other_domain_and_connection() {
        let fixture = Fixture::new().await;
        let initial = fixture.load();
        persist_upsert(
            &fixture.root,
            &fixture.vfs,
            request("added", "https://one.invalid", Value::Null),
            |_| {},
        )
        .await
        .unwrap();
        let added = fixture.load();
        let old = serde_json::to_value(&added.providers["added"]).unwrap();
        let response = persist_upsert(
            &fixture.root,
            &fixture.vfs,
            request("added", "https://two.invalid", old),
            |published| {
                assert_eq!(published.providers["added"].base_url, "https://two.invalid");
            },
        )
        .await
        .unwrap();
        let final_config = fixture.load();
        assert_eq!(
            without_providers(&initial),
            without_providers(&final_config)
        );
        for (id, provider) in initial.providers {
            assert_eq!(
                serde_json::to_value(provider).unwrap(),
                serde_json::to_value(&final_config.providers[&id]).unwrap()
            );
        }
        assert_eq!(
            response["providers"],
            serde_json::to_value(final_config.providers).unwrap()
        );
    }

    #[tokio::test]
    async fn provider_canonical_defaults_match_and_rejections_do_not_write_or_publish() {
        let fixture = Fixture::new().await;
        persist_upsert(
            &fixture.root,
            &fixture.vfs,
            request("added", "https://one.invalid", Value::Null),
            |_| {},
        )
        .await
        .unwrap();
        persist_upsert(
            &fixture.root,
            &fixture.vfs,
            request(
                "added",
                "https://two.invalid",
                json!({"base_url":"https://one.invalid"}),
            ),
            |_| {},
        )
        .await
        .unwrap();
        let before = fixture.bytes();
        let published = AtomicUsize::new(0);
        for payload in [
            json!({"provider_id":"added","provider":{},"expected_provider":null}),
            json!({"provider_id":"added","provider":{},"expected_provider":{"base_url":"https://one.invalid"}}),
            json!({"provider_id":"absent","provider":{},"expected_provider":{}}),
            json!({"provider_id":"invalid","provider":{"max_tokens":0},"expected_provider":null}),
            json!({"provider_id":"invalid","provider":{"temperature":3.0},"expected_provider":null}),
        ] {
            assert!(persist_upsert(
                &fixture.root,
                &fixture.vfs,
                parse_upsert(&payload).unwrap(),
                |_| {
                    published.fetch_add(1, Ordering::SeqCst);
                }
            )
            .await
            .is_err());
            assert_eq!(fixture.bytes(), before);
        }
        assert_eq!(published.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn concurrent_new_provider_writes_preserve_both_ids_and_same_id_has_one_winner() {
        let fixture = Fixture::new().await;
        let (left, right) = tokio::join!(
            persist_upsert(
                &fixture.root,
                &fixture.vfs,
                request("left", "https://left.invalid", Value::Null),
                |_| {}
            ),
            persist_upsert(
                &fixture.root,
                &fixture.vfs,
                request("right", "https://right.invalid", Value::Null),
                |_| {}
            ),
        );
        left.unwrap();
        right.unwrap();
        assert!(fixture.load().providers.contains_key("left"));
        assert!(fixture.load().providers.contains_key("right"));
        let expected = serde_json::to_value(&fixture.load().providers["left"]).unwrap();
        let (first, second) = tokio::join!(
            persist_upsert(
                &fixture.root,
                &fixture.vfs,
                request("left", "https://first.invalid", expected.clone()),
                |_| {}
            ),
            persist_upsert(
                &fixture.root,
                &fixture.vfs,
                request("left", "https://second.invalid", expected),
                |_| {}
            ),
        );
        assert_ne!(first.is_ok(), second.is_ok());
        assert!(fixture.load().providers.contains_key("right"));
    }

    #[tokio::test]
    async fn failed_provider_persistence_does_not_publish() {
        let fixture = Fixture::new().await;
        let before = fixture.bytes();
        let published = AtomicUsize::new(0);
        assert!(persist_upsert(
            &fixture.root,
            &VfsMount::new(),
            request("added", "https://one.invalid", Value::Null),
            |_| {
                published.fetch_add(1, Ordering::SeqCst);
            }
        )
        .await
        .is_err());
        assert_eq!(published.load(Ordering::SeqCst), 0);
        assert_eq!(fixture.bytes(), before);
    }

    #[test]
    fn stardust_snapshot_is_optional_typed_and_includes_import_and_prompt_settings() {
        let current = StardustConfig::default();
        assert!(parse_expected_stardust(&json!({})).unwrap().is_none());
        assert!(parse_expected_stardust(&json!({"expected_stardust":null})).is_err());
        assert!(parse_expected_stardust(&json!({"expected_stardust":false})).is_err());
        let defaults = parse_expected_stardust(&json!({"expected_stardust":{}})).unwrap();
        check_stardust_snapshot(&current, defaults.as_ref()).unwrap();
        check_stardust_snapshot(&current, None).unwrap();
        let mut changed = current.clone();
        changed.card_import_enabled = !current.card_import_enabled;
        assert!(check_stardust_snapshot(&changed, Some(&current)).is_err());
        changed = current.clone();
        changed.prompt_presets.prefer_character_prompts = true;
        assert!(check_stardust_snapshot(&changed, Some(&current)).is_err());
    }
}
