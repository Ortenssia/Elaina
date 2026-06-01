use std::collections::HashMap;

use serde_json::Value;

use crate::infra::loader::config::RuntimeConfig;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::Result;

use futures::future::BoxFuture;

const MAX_ITERATIONS: usize = 3;

/// Run an agent chat loop with tool calling, up to MAX_ITERATIONS.
///
/// If `model_route` is Some, it overrides the default `reason_primary` route.
/// Valid routes: "reason_primary", "reason_backup". Unknown routes fall back
/// to `reason_primary` with a warning.
pub async fn run_agent_chat_with_tools(
    config: &RuntimeConfig,
    clients: &HashMap<String, OpenAiCompatClient>,
    system_prompt: &str,
    messages: &mut Vec<Value>,
    tools: Option<&[Value]>,
    execute_tool: &(dyn Fn(&str, &str) -> BoxFuture<'static, String> + Send + Sync),
) -> Result<Value> {
    run_agent_chat_with_tools_and_route(config, clients, system_prompt, messages, tools, execute_tool, None).await
}

/// Same as run_agent_chat_with_tools, but accepts an optional model_route override
/// from the active AgentProfile.
pub async fn run_agent_chat_with_tools_and_route(
    config: &RuntimeConfig,
    clients: &HashMap<String, OpenAiCompatClient>,
    system_prompt: &str,
    messages: &mut Vec<Value>,
    tools: Option<&[Value]>,
    execute_tool: &(dyn Fn(&str, &str) -> BoxFuture<'static, String> + Send + Sync),
    model_route: Option<&str>,
) -> Result<Value> {
    // Resolve model route from profile, fall back to reason_primary
    let route = match model_route.unwrap_or("reason_primary") {
        "reason_primary" => &config.reason_primary,
        "reason_backup" => &config.reason_backup,
        "vision_primary" => {
            tracing::warn!("vision_primary route not supported for text dialogue; falling back to reason_primary");
            &config.reason_primary
        }
        unknown => {
            tracing::warn!("Unknown model_route '{unknown}'; falling back to reason_primary");
            &config.reason_primary
        }
    };

    let client = clients.get(&route.provider).ok_or_else(|| {
        crate::AppError::NotFound(format!("Provider {} not found", route.provider))
    })?;

    for _iteration in 0..MAX_ITERATIONS {
        let response = client
            .chat_agent(&route.model, system_prompt, messages, tools, None)
            .await?;

        let message = response["choices"][0]["message"].clone();
        if message.is_null() {
            return Ok(serde_json::json!({}));
        }

        let tool_calls = message["tool_calls"].clone();
        messages.push(message.clone());

        if tool_calls.is_null() || tool_calls.as_array().map_or(true, |a| a.is_empty()) {
            return Ok(message);
        }

        for tc in tool_calls.as_array().unwrap_or(&vec![]) {
            let func = &tc["function"];
            let name = func["name"].as_str().unwrap_or("");
            let args = func["arguments"].as_str().unwrap_or("{}");
            let result = execute_tool(name, args).await;
            messages.push(serde_json::json!({
                "role": "tool",
                "tool_call_id": tc["id"],
                "content": result,
            }));
        }
    }

    Ok(messages.last().cloned().unwrap_or_default())
}
