use std::collections::HashMap;

use super::openai_compat_client::OpenAiCompatClient;
use crate::infra::loader::config::RuntimeConfig;

/// Build a map of provider_name → OpenAiCompatClient from RuntimeConfig.
pub fn build_clients(config: &RuntimeConfig) -> HashMap<String, OpenAiCompatClient> {
    config
        .providers
        .iter()
        .filter_map(|(name, _)| {
            build_client_for_provider(config, name).map(|client| (name.clone(), client))
        })
        .collect()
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
    Some(
        OpenAiCompatClient::new(
            provider.base_url.clone(),
            provider.api_key.clone(),
            provider.timeout_seconds,
            provider.max_tokens,
            provider.temperature,
        )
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
}
