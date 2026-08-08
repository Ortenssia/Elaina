use std::collections::HashMap;
use std::pin::Pin;

use futures::Stream;
use serde_json::Value;

use crate::infra::loader::config::RuntimeConfig;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::Result;

/// Stream tokens from the LLM.
///
/// The active profile's `model_route` determines the primary provider/model:
/// - `reason_primary` → primary = config.reason_primary, fallback = config.reason_backup
/// - `reason_backup`  → primary = config.reason_backup,  fallback = config.reason_primary
/// - unknown / None  → same as reason_primary
pub async fn stream_agent_chat(
    config: &RuntimeConfig,
    clients: &HashMap<String, OpenAiCompatClient>,
    system_prompt: &str,
    messages: &[Value],
) -> Result<Pin<Box<dyn Stream<Item = Result<String>> + Send>>> {
    stream_agent_chat_with_route(config, clients, system_prompt, messages, None).await
}

/// Same as stream_agent_chat, but accepts an optional model_route override
/// from the active AgentProfile.
pub async fn stream_agent_chat_with_route(
    config: &RuntimeConfig,
    clients: &HashMap<String, OpenAiCompatClient>,
    system_prompt: &str,
    messages: &[Value],
    model_route: Option<&str>,
) -> Result<Pin<Box<dyn Stream<Item = Result<String>> + Send>>> {
    // Resolve primary and fallback from the model_route
    let (primary, fallback) = match model_route.unwrap_or("reason_primary") {
        "reason_primary" => (&config.reason_primary, &config.reason_backup),
        "reason_backup" => (&config.reason_backup, &config.reason_primary),
        "vision_primary" => {
            tracing::warn!("vision_primary route not supported for text dialogue; falling back to reason_primary");
            (&config.reason_primary, &config.reason_backup)
        }
        unknown => {
            tracing::warn!("Unknown model_route '{unknown}'; falling back to reason_primary");
            (&config.reason_primary, &config.reason_backup)
        }
    };

    let client = clients.get(&primary.provider).ok_or_else(|| {
        crate::AppError::NotFound(format!(
            "Primary streaming provider '{}' not found",
            primary.provider
        ))
    })?;

    match client
        .chat_agent_stream_with_thinking(
            &primary.model,
            system_prompt,
            messages,
            primary.effective_thinking_mode(),
        )
        .await
    {
        Ok(stream) => return Ok(stream),
        Err(e) => {
            tracing::warn!(
                "Primary provider {} failed: {}. Trying fallback...",
                primary.provider,
                e
            );
        }
    }

    if let Some(client) = clients.get(&fallback.provider) {
        return client
            .chat_agent_stream_with_thinking(
                &fallback.model,
                system_prompt,
                messages,
                fallback.effective_thinking_mode(),
            )
            .await;
    }

    Err(crate::AppError::Api(
        "All providers failed for streaming".into(),
    ))
}
