use std::collections::HashMap;

use serde_json::Value;

use crate::infra::loader::config::RuntimeConfig;
use crate::service::providers::openai_compat_client::OpenAiCompatClient;
use crate::Result;

use futures::future::BoxFuture;

const MAX_ITERATIONS: usize = 3;

/// Run an agent chat loop with tool calling, up to MAX_ITERATIONS.
pub async fn run_agent_chat_with_tools(
    config: &RuntimeConfig,
    clients: &HashMap<String, OpenAiCompatClient>,
    system_prompt: &str,
    messages: &mut Vec<Value>,
    tools: Option<&[Value]>,
    execute_tool: &(dyn Fn(&str, &str) -> BoxFuture<'static, String> + Send + Sync),
) -> Result<Value> {
    let primary = &config.reason_primary;
    let client = clients.get(&primary.provider).ok_or_else(|| {
        crate::AppError::NotFound(format!("Provider {} not found", primary.provider))
    })?;

    for _iteration in 0..MAX_ITERATIONS {
        let response = client
            .chat_agent(&primary.model, system_prompt, messages, tools, None)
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
