use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};

use super::openai_compat_client::OpenAiCompatClient;
use crate::infra::loader::config::RuntimeConfig;

fn config_clients_fingerprint(config: &RuntimeConfig) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    config.memory.request_context_window_tokens.hash(&mut hasher);
    config.memory.reserved_output_tokens.hash(&mut hasher);
    let mut names: Vec<&String> = config.providers.keys().collect();
    names.sort();
    for name in names {
        name.hash(&mut hasher);
        if let Some(p) = config.providers.get(name) {
            p.base_url.hash(&mut hasher);
            p.api_key.hash(&mut hasher);
            p.api_keys.hash(&mut hasher);
            std::mem::discriminant(&p.api_key_strategy).hash(&mut hasher);
            p.auto_prune_exhausted_keys.hash(&mut hasher);
            std::mem::discriminant(&p.api_type).hash(&mut hasher);
            p.timeout_seconds.hash(&mut hasher);
            p.max_tokens.hash(&mut hasher);
            p.temperature.to_bits().hash(&mut hasher);
            let mut model_names: Vec<&String> = p.model_parameters.keys().collect();
            model_names.sort();
            model_names.len().hash(&mut hasher);
            for model_name in model_names {
                model_name.hash(&mut hasher);
                if let Some(params) = p.model_parameters.get(model_name) {
                    serde_json::to_string(params)
                        .unwrap_or_default()
                        .hash(&mut hasher);
                }
            }
        }
    }
    hasher.finish()
}

/// Build (or reuse cached) map of provider_name → OpenAiCompatClient from RuntimeConfig.
/// `OpenAiCompatClient` clones the shared process-wide HTTP/2 `reqwest::Client`, and
/// caching the map by config fingerprint avoids rebuilding provider metadata on every turn.
pub fn build_clients(config: &RuntimeConfig) -> HashMap<String, OpenAiCompatClient> {
    static CACHE: OnceLock<Mutex<Option<(u64, HashMap<String, OpenAiCompatClient>)>>> =
        OnceLock::new();
    let fp = config_clients_fingerprint(config);
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some((cached_fp, map)) = guard.as_ref() {
            if *cached_fp == fp {
                return map.clone();
            }
        }
    }
    let built: HashMap<String, OpenAiCompatClient> = config
        .providers
        .iter()
        .filter_map(|(name, _)| {
            build_client_for_provider(config, name).map(|client| (name.clone(), client))
        })
        .collect();
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((fp, built.clone()));
    }
    built
}

/// Build clients from a neutral provider snapshot without an owner's business configuration.
pub fn build_clients_for_providers(
    providers: &HashMap<String, crate::infra::loader::config::ProviderConfig>,
) -> HashMap<String, OpenAiCompatClient> {
    providers
        .iter()
        .map(|(name, provider)| {
            (
                name.clone(),
                OpenAiCompatClient::new(
                    provider.base_url.clone(),
                    provider.api_key.clone(),
                    provider.timeout_seconds,
                    provider.max_tokens,
                    provider.temperature,
                )
                .with_api_keys(provider.api_keys.clone(), provider.api_key_strategy)
                .with_auto_prune_exhausted_keys(provider.auto_prune_exhausted_keys)
                .with_api_type(provider.api_type)
                .with_model_parameters(provider.model_parameters.clone())
                .with_request_context_budget(None, 4096),
            )
        })
        .collect()
}

/// Resolve a provider from the same config snapshot as the selected model.
/// Call at a request boundary so saved connection changes take effect without
/// replacing a client while an earlier request is in flight.
pub fn build_client_for_provider(
    config: &RuntimeConfig,
    provider: &str,
) -> Option<OpenAiCompatClient> {
    let provider = config.providers.get(provider)?;
    if provider.api_type == crate::infra::loader::config::ProviderApiType::ComfyUi {
        return None;
    }
    Some(
        OpenAiCompatClient::new(
            provider.base_url.clone(),
            provider.api_key.clone(),
            provider.timeout_seconds,
            provider.max_tokens,
            provider.temperature,
        )
        .with_api_keys(provider.api_keys.clone(), provider.api_key_strategy)
        .with_auto_prune_exhausted_keys(provider.auto_prune_exhausted_keys)
        .with_api_type(provider.api_type)
        .with_model_parameters(provider.model_parameters.clone())
        .with_request_context_budget(
            config.memory.request_context_window_tokens,
            config.memory.reserved_output_tokens,
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::build_client_for_provider;
    use crate::infra::loader::config::{ModelRoute, ProviderConfig, RuntimeConfig};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn mock_provider(
        expected_key: &'static str,
        expected_model: &'static str,
    ) -> (String, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let count = socket.read(&mut buffer).await.unwrap();
                assert!(count > 0);
                request.extend_from_slice(&buffer[..count]);
                let text = String::from_utf8_lossy(&request).to_ascii_lowercase();
                let Some((headers, body)) = text.split_once("\r\n\r\n") else {
                    continue;
                };
                let length = headers
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: "))
                    .unwrap()
                    .trim()
                    .parse::<usize>()
                    .unwrap();
                if body.len() < length {
                    continue;
                }
                assert!(headers.contains(&format!("authorization: bearer {expected_key}")));
                assert!(body.contains(&format!("\"model\":\"{expected_model}\"")));
                break;
            }
            let body = r#"{"choices":[{"message":{"content":"ok"}}]}"#;
            socket.write_all(format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len(),
            ).as_bytes()).await.unwrap();
        });
        (endpoint, task)
    }

    #[tokio::test]
    async fn saved_provider_changes_apply_to_the_next_request() {
        let (first_url, first_server) = mock_provider("first-key", "first-model").await;
        let (second_url, second_server) = mock_provider("second-key", "second-model").await;
        let mut config = RuntimeConfig::default();
        config.providers.clear();
        config.providers.insert(
            "Switch".into(),
            ProviderConfig {
                model_parameters: Default::default(),
                enabled_models: Vec::new(),
                api_type: Default::default(),
                base_url: first_url,
                api_key: "first-key".into(),
                api_keys: Vec::new(),
                api_key_strategy: Default::default(),
                auto_prune_exhausted_keys: false,
                timeout_seconds: 5,
                max_tokens: 20,
                temperature: 0.5,
            },
        );
        config.reason_primary = ModelRoute {
            provider: "Switch".into(),
            model: "first-model".into(),
            ..Default::default()
        };
        let first = build_client_for_provider(&config, &config.reason_primary.provider).unwrap();
        assert_eq!(
            first
                .chat(&config.reason_primary.model, "system", "hello")
                .await
                .unwrap(),
            "ok"
        );
        tokio::time::timeout(std::time::Duration::from_secs(2), first_server)
            .await
            .unwrap()
            .unwrap();

        config.providers.get_mut("Switch").unwrap().base_url = second_url;
        config.providers.get_mut("Switch").unwrap().api_key = "second-key".into();
        config.reason_primary.model = "second-model".into();
        let second = build_client_for_provider(&config, &config.reason_primary.provider).unwrap();
        assert_eq!(
            second
                .chat(&config.reason_primary.model, "system", "hello")
                .await
                .unwrap(),
            "ok"
        );
        tokio::time::timeout(std::time::Duration::from_secs(2), second_server)
            .await
            .unwrap()
            .unwrap();

        let (new_url, new_server) = mock_provider("new-key", "new-model").await;
        config.providers.insert(
            "NewProvider".into(),
            ProviderConfig {
                model_parameters: Default::default(),
                enabled_models: Vec::new(),
                api_type: Default::default(),
                base_url: new_url,
                api_key: "new-key".into(),
                api_keys: Vec::new(),
                api_key_strategy: Default::default(),
                auto_prune_exhausted_keys: false,
                timeout_seconds: 5,
                max_tokens: 20,
                temperature: 0.5,
            },
        );
        config.reason_primary.provider = "NewProvider".into();
        config.reason_primary.model = "new-model".into();
        let added = build_client_for_provider(&config, &config.reason_primary.provider).unwrap();
        assert_eq!(
            added
                .chat(&config.reason_primary.model, "system", "hello")
                .await
                .unwrap(),
            "ok"
        );
        tokio::time::timeout(std::time::Duration::from_secs(2), new_server)
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn multi_key_pool_fails_over_on_429_and_does_not_retry_400() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let mut seen_auths = Vec::new();
            for _ in 0..3 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut req = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    let n = socket.read(&mut buf).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&buf[..n]);
                    if req.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&req).to_ascii_lowercase();
                let auth_line = text
                    .lines()
                    .find(|l| l.starts_with("authorization:"))
                    .unwrap_or("")
                    .to_string();
                seen_auths.push(auth_line.clone());

                let (status, body) = if auth_line.contains("rate-limited-key") {
                    ("429 Too Many Requests", r#"{"error":"rate limit"}"#)
                } else if auth_line.contains("bad-request-trigger") {
                    ("400 Bad Request", r#"{"error":"invalid prompt"}"#)
                } else {
                    ("200 OK", r#"{"choices":[{"message":{"content":"backup-ok"}}]}"#)
                };
                socket
                    .write_all(
                        format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        )
                        .as_bytes(),
                    )
                    .await
                    .unwrap();
            }
            seen_auths
        });

        let mut config = RuntimeConfig::default();
        config.providers.clear();
        config.providers.insert(
            "Pool".into(),
            ProviderConfig {
                model_parameters: Default::default(),
                enabled_models: Vec::new(),
                api_type: Default::default(),
                base_url: endpoint.clone(),
                api_key: "rate-limited-key".into(),
                api_keys: vec!["healthy-backup-key".into()],
                api_key_strategy: crate::infra::loader::config::ApiKeyRotationStrategy::Failover,
                auto_prune_exhausted_keys: false,
                timeout_seconds: 5,
                max_tokens: 20,
                temperature: 0.5,
            },
        );
        let client = build_client_for_provider(&config, "Pool").unwrap();
        let reply = client.chat("m", "sys", "hi").await.unwrap();
        assert_eq!(reply, "backup-ok");

        // Now verify HTTP 400 does NOT burn through the backup key
        config.providers.get_mut("Pool").unwrap().api_key = "bad-request-trigger".into();
        config.providers.get_mut("Pool").unwrap().api_keys = vec!["should-not-be-called".into()];
        let client2 = build_client_for_provider(&config, "Pool").unwrap();
        let err = client2.chat("m", "sys", "hi").await.unwrap_err().to_string();
        assert!(err.contains("400"));

        let seen = tokio::time::timeout(std::time::Duration::from_secs(3), server)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(seen.len(), 3);
        assert!(seen[0].contains("rate-limited-key"));
        assert!(seen[1].contains("healthy-backup-key"));
        assert!(seen[2].contains("bad-request-trigger"));
    }

    #[test]
    fn build_clients_invalidates_cache_on_in_place_model_parameter_edit() {
        use super::{build_clients, config_clients_fingerprint};
        use crate::infra::loader::config::ModelRequestParameters;

        let mut config = RuntimeConfig::default();
        config.providers.clear();
        let mut params = std::collections::HashMap::new();
        params.insert(
            "demo-model".to_string(),
            ModelRequestParameters {
                max_tokens: Some(1024),
                timeout_seconds: Some(30),
                temperature: Some(0.4),
            },
        );
        config.providers.insert(
            "TestP".into(),
            ProviderConfig {
                model_parameters: params,
                enabled_models: Vec::new(),
                api_type: Default::default(),
                base_url: "https://example.invalid/v1".into(),
                api_key: "sk-test".into(),
                api_keys: Vec::new(),
                api_key_strategy: Default::default(),
                auto_prune_exhausted_keys: false,
                timeout_seconds: 60,
                max_tokens: 1200,
                temperature: 0.5,
            },
        );

        let fp1 = config_clients_fingerprint(&config);
        let _ = build_clients(&config);

        // Mutate existing model parameter in place (map len stays 1).
        config
            .providers
            .get_mut("TestP")
            .unwrap()
            .model_parameters
            .get_mut("demo-model")
            .unwrap()
            .max_tokens = Some(4096);
        let fp2 = config_clients_fingerprint(&config);
        assert_ne!(fp1, fp2, "in-place max_tokens edit must change fingerprint");

        config
            .providers
            .get_mut("TestP")
            .unwrap()
            .model_parameters
            .get_mut("demo-model")
            .unwrap()
            .temperature = Some(0.95);
        let fp3 = config_clients_fingerprint(&config);
        assert_ne!(fp2, fp3, "in-place temperature edit must change fingerprint");
    }
}
