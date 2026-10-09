//! Provider execution accepts explicit routes and has no business state.
use crate::infra::loader::config::ModelRoute;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::infra::providers::openai_stream::ChatStreamEvent;
use crate::Result;
use futures::{Stream, StreamExt};
use serde_json::Value;
use std::collections::HashMap;
use std::pin::Pin;
pub async fn stream_chat(
    clients: &HashMap<String, OpenAiCompatClient>,
    primary: &ModelRoute,
    backup: Option<&ModelRoute>,
    system_prompt: &str,
    messages: &[Value],
) -> Result<Pin<Box<dyn Stream<Item = Result<String>> + Send>>> {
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
        Ok(stream) => Ok(stream),
        Err(error) => {
            tracing::warn!(provider=%primary.provider,"Primary provider failed: {error}");
            let fallback = backup.ok_or(error)?;
            let client = clients.get(&fallback.provider).ok_or_else(|| {
                crate::AppError::NotFound(format!(
                    "Fallback streaming provider '{}' not found",
                    fallback.provider
                ))
            })?;
            client
                .chat_agent_stream_with_thinking(
                    &fallback.model,
                    system_prompt,
                    messages,
                    fallback.effective_thinking_mode(),
                )
                .await
        }
    }
}
/// A piece of one streamed answer: text, or a usage report from the provider.
pub enum ChatStreamPiece {
    Text(String),
    Usage(Value),
}

/// Streams one route's answer text with any usage reports its provider sends.
pub async fn stream_chat_pieces(
    clients: &HashMap<String, OpenAiCompatClient>,
    route: &ModelRoute,
    system_prompt: &str,
    messages: &[Value],
) -> Result<Pin<Box<dyn Stream<Item = Result<ChatStreamPiece>> + Send>>> {
    let client = clients.get(&route.provider).ok_or_else(|| {
        crate::AppError::NotFound(format!("Streaming provider '{}' not found", route.provider))
    })?;
    let stream = client
        .chat_agent_event_stream_with_tools_and_thinking(
            &route.model,
            system_prompt,
            messages,
            None,
            None,
            route.effective_thinking_mode(),
        )
        .await?
        .filter_map(|event| async move {
            match event {
                Ok(ChatStreamEvent::ContentDelta { text, .. }) => {
                    Some(Ok(ChatStreamPiece::Text(text)))
                }
                Ok(ChatStreamEvent::Usage(report)) => Some(Ok(ChatStreamPiece::Usage(report))),
                Ok(_) => None,
                Err(error) => Some(Err(error)),
            }
        });
    Ok(Box::pin(stream))
}
pub async fn custom_chat(
    clients: &HashMap<String, OpenAiCompatClient>,
    route: &ModelRoute,
    system_prompt: &str,
    messages: &[Value],
    schema: Option<&Value>,
) -> Result<String> {
    let client = clients.get(&route.provider).ok_or_else(|| {
        crate::AppError::NotFound(format!("Provider '{}' not found", route.provider))
    })?;
    let response = if let Some(schema) = schema {
        let tools = [
            serde_json::json!({"type":"function","function":{"name":"submit_structured_response","description":"Submit the single response object required by the caller.","parameters":schema}}),
        ];
        let choice =
            serde_json::json!({"type":"function","function":{"name":"submit_structured_response"}});
        client
            .chat_agent_with_tool_choice_and_thinking(
                &route.model,
                system_prompt,
                messages,
                Some(&tools),
                Some(&choice),
                Some(4096),
                None,
            )
            .await?
    } else {
        client
            .chat_agent_with_tool_choice_and_thinking(
                &route.model,
                system_prompt,
                messages,
                None,
                None,
                Some(4096),
                None,
            )
            .await?
    };
    Ok(extract_custom_reply(&response))
}
pub fn extract_custom_reply(response: &Value) -> String {
    if let Some(value) =
        response["choices"][0]["message"]["tool_calls"][0]["function"]["arguments"].as_str()
    {
        return value.trim().into();
    }
    if let Some(value) = response["choices"][0]["message"]["content"].as_str() {
        return value.trim().into();
    }
    if let Some(parts) = response["choices"][0]["message"]["content"].as_array() {
        return parts
            .iter()
            .filter_map(|v| v["text"].as_str())
            .collect::<Vec<_>>()
            .join("")
            .trim()
            .into();
    }
    "[no final answer returned]".into()
}
