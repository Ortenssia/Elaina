use std::collections::HashMap;
use std::pin::Pin;

use futures::Stream;
use serde_json::Value;

use crate::infra::loader::config::RuntimeConfig;
use crate::service::providers::openai_compat_client::OpenAiCompatClient;
use crate::Result;

/// Stream tokens from the LLM, falling back to backup provider on error.
pub async fn stream_agent_chat(
    config: &RuntimeConfig,
    clients: &HashMap<String, OpenAiCompatClient>,
    system_prompt: &str,
    messages: &[Value],
) -> Result<Pin<Box<dyn Stream<Item = Result<String>> + Send>>> {
    let primary = &config.reason_primary;
    let client = clients.get(&primary.provider).ok_or_else(|| {
        crate::AppError::NotFound(format!(
            "Primary streaming provider '{}' not found",
            primary.provider
        ))
    })?;

    match client
        .chat_agent_stream(&primary.model, system_prompt, messages)
        .await
    {
        Ok(stream) => return Ok(stream),
        Err(e) => {
            tracing::warn!(
                "Primary provider {} failed: {}. Trying backup...",
                primary.provider,
                e
            );
        }
    }

    let backup = &config.reason_backup;
    if let Some(client) = clients.get(&backup.provider) {
        return client
            .chat_agent_stream(&backup.model, system_prompt, messages)
            .await;
    }

    Err(crate::AppError::Api(
        "All providers failed for streaming".into(),
    ))
}
