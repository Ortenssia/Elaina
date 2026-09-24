use std::collections::HashMap;

use super::openai_compat_client::OpenAiCompatClient;
use crate::infra::loader::config::RuntimeConfig;

/// Build a map of provider_name → OpenAiCompatClient from RuntimeConfig.
pub fn build_clients(config: &RuntimeConfig) -> HashMap<String, OpenAiCompatClient> {
    config
        .providers
        .iter()
        .map(|(name, p)| {
            (
                name.clone(),
                OpenAiCompatClient::new(
                    p.base_url.clone(),
                    p.api_key.clone(),
                    p.timeout_seconds,
                    p.max_tokens,
                    p.temperature,
                ).with_context_budget(config.memory.context_window_tokens, config.memory.reserved_output_tokens),
            )
        })
        .collect()
}
