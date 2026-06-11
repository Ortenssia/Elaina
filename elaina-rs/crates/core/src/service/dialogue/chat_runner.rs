use std::collections::HashMap;

use serde_json::Value;

use crate::infra::loader::config::RuntimeConfig;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::Result;

use futures::future::BoxFuture;

const MAX_ITERATIONS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolPlanningResult {
    pub executed_tool_calls: usize,
}

/// Run a bounded non-streaming planning loop that executes governed tool calls.
///
/// Final assistant content from the planning request is intentionally discarded.
/// The caller must generate the single user-visible answer through the streaming
/// path after this function returns.
///
/// If `model_route` is Some, it overrides the default `reason_primary` route.
/// Valid routes: "reason_primary", "reason_backup". Unknown routes fall back
/// to `reason_primary` with a warning.
pub async fn prepare_agent_messages_with_tools(
    config: &RuntimeConfig,
    clients: &HashMap<String, OpenAiCompatClient>,
    system_prompt: &str,
    messages: &mut Vec<Value>,
    tools: Option<&[Value]>,
    dispatch_tool: &(dyn Fn(&str, &str) -> BoxFuture<'static, String> + Send + Sync),
) -> Result<ToolPlanningResult> {
    prepare_agent_messages_with_tools_and_route(
        config,
        clients,
        system_prompt,
        messages,
        tools,
        dispatch_tool,
        None,
    )
    .await
}

/// Same as `prepare_agent_messages_with_tools`, with an AgentProfile route override.
pub async fn prepare_agent_messages_with_tools_and_route(
    config: &RuntimeConfig,
    clients: &HashMap<String, OpenAiCompatClient>,
    system_prompt: &str,
    messages: &mut Vec<Value>,
    tools: Option<&[Value]>,
    dispatch_tool: &(dyn Fn(&str, &str) -> BoxFuture<'static, String> + Send + Sync),
    model_route: Option<&str>,
) -> Result<ToolPlanningResult> {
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

    let mut executed_tool_calls = 0;
    for _iteration in 0..MAX_ITERATIONS {
        let response = client
            .chat_agent(&route.model, system_prompt, messages, tools, None)
            .await?;

        let message = response["choices"][0]["message"].clone();
        if message.is_null() {
            return Ok(ToolPlanningResult {
                executed_tool_calls,
            });
        }

        let tool_calls = message["tool_calls"].clone();
        if tool_calls.is_null() || tool_calls.as_array().map_or(true, |a| a.is_empty()) {
            return Ok(ToolPlanningResult {
                executed_tool_calls,
            });
        }

        messages.push(message);
        for tc in tool_calls.as_array().unwrap_or(&vec![]) {
            let func = &tc["function"];
            let name = func["name"].as_str().unwrap_or("");
            let args = func["arguments"].as_str().unwrap_or("{}");
            let result = dispatch_tool(name, args).await;
            executed_tool_calls += 1;
            messages.push(serde_json::json!({
                "role": "tool",
                "tool_call_id": tc["id"],
                "content": result,
            }));
        }
    }

    Ok(ToolPlanningResult {
        executed_tool_calls,
    })
}

#[cfg(test)]
mod tests {
    use crate::infra::loader::config::ModelRoute;

    // Test helper — mirrors the route resolution in run_agent_chat_with_tools_and_route
    fn resolve_route<'a>(
        primary: &'a ModelRoute,
        backup: &'a ModelRoute,
        model_route: Option<&str>,
    ) -> &'a ModelRoute {
        match model_route.unwrap_or("reason_primary") {
            "reason_primary" => primary,
            "reason_backup" => backup,
            _other => primary, // fallback for vision_primary and unknown
        }
    }

    fn make_route(provider: &str, model: &str) -> ModelRoute {
        ModelRoute {
            provider: provider.into(),
            model: model.into(),
        }
    }

    #[test]
    fn model_route_defaults_to_reason_primary() {
        let primary = make_route("p1", "m1");
        let backup = make_route("p2", "m2");
        let r = resolve_route(&primary, &backup, None);
        assert_eq!(r.provider, "p1");
        assert_eq!(r.model, "m1");
    }

    #[test]
    fn model_route_resolves_backup() {
        let primary = make_route("p1", "m1");
        let backup = make_route("p2", "m2");
        let r = resolve_route(&primary, &backup, Some("reason_backup"));
        assert_eq!(r.provider, "p2");
        assert_eq!(r.model, "m2");
    }

    #[test]
    fn model_route_falls_back_on_unknown() {
        let primary = make_route("p1", "m1");
        let backup = make_route("p2", "m2");
        let r = resolve_route(&primary, &backup, Some("vision_primary"));
        assert_eq!(r.provider, "p1");
        let r2 = resolve_route(&primary, &backup, Some("nonexistent"));
        assert_eq!(r2.provider, "p1");
    }
}
