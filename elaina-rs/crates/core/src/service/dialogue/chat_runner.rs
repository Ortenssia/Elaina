use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use serde_json::Value;

use crate::infra::loader::config::RuntimeConfig;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::Result;

use futures::future::BoxFuture;

pub(crate) const TOOL_PLANNING_INSTRUCTION: &str = r#"## Internal tool-planning pass
Decide only whether one or more provided tools are required for this turn.
If a tool is required, emit the tool call. If no tool is required, output exactly ##FINAL##.
Do not draft, translate, or format the user-visible answer in this pass."#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolPlanningResult {
    pub executed_tool_calls: usize,
    /// Capability short names executed during the planning loop, in
    /// execution order.
    pub executed_tool_names: Vec<String>,
    /// Capability short names whose dispatch returned a usable result.
    /// Required-first-tool outcomes use this list so disabled/degraded
    /// search backends are never reported as successful research.
    pub successful_tool_names: Vec<String>,
}

impl ToolPlanningResult {
    fn new() -> Self {
        Self {
            executed_tool_calls: 0,
            executed_tool_names: Vec::new(),
            successful_tool_names: Vec::new(),
        }
    }
}

fn should_skip_tool_planning(tools: Option<&[Value]>, required_first_tool: Option<&str>) -> bool {
    required_first_tool.is_none() && tools.map_or(true, |schemas| schemas.is_empty())
}

pub(crate) fn tool_planning_system_prompt(system_prompt: &str) -> String {
    let selection = crate::service::dialogue::prompt_contract::companion_selection_context(system_prompt)
        .map(|context| crate::service::dialogue::prompt_contract::neutral_selection_prompt(&context))
        .unwrap_or_else(|| system_prompt.to_string());
    format!("{selection}\n\n{TOOL_PLANNING_INSTRUCTION}")
}

pub(crate) fn selected_reason_route<'a>(
    config: &'a RuntimeConfig,
    model_route: Option<&str>,
) -> &'a crate::infra::loader::config::ModelRoute {
    match model_route.unwrap_or("reason_primary") {
        "reason_backup" => &config.reason_backup,
        _ => &config.reason_primary,
    }
}

fn streaming_tools_quarantine() -> &'static Mutex<HashSet<(String, String)>> {
    static QUARANTINE: OnceLock<Mutex<HashSet<(String, String)>>> = OnceLock::new();
    QUARANTINE.get_or_init(|| Mutex::new(HashSet::new()))
}

fn quarantine_key(provider: &str, model: &str) -> (String, String) {
    (provider.trim().to_string(), model.trim().to_string())
}

pub fn is_streaming_tools_quarantined(provider: &str, model: &str) -> bool {
    streaming_tools_quarantine()
        .lock()
        .map(|set| set.contains(&quarantine_key(provider, model)))
        .unwrap_or(false)
}

pub fn quarantine_streaming_tools(provider: &str, model: &str) {
    if let Ok(mut set) = streaming_tools_quarantine().lock() {
        set.insert(quarantine_key(provider, model));
    }
}

#[cfg(test)]
pub(crate) fn clear_streaming_tools_quarantine(provider: &str, model: &str) {
    if let Ok(mut set) = streaming_tools_quarantine().lock() {
        set.remove(&quarantine_key(provider, model));
    }
}

/// Decide whether a pre-output error from `run_agent_streaming_loop` indicates
/// streaming-tool protocol incompatibility (eligible for seamless two-pass
/// fallback) rather than an auth/quota/rate-limit/network failure.
pub fn is_streaming_tools_fallback_eligible(error: &crate::AppError) -> bool {
    match error {
        crate::AppError::Unsupported(_) | crate::AppError::Parse(_) => true,
        crate::AppError::Api(message) => {
            let lower = message.to_ascii_lowercase();
            if [
                "401",
                "402",
                "403",
                "429",
                "unauthorized",
                "forbidden",
                "insufficient",
                "balance",
                "quota",
                "rate limit",
                "timeout",
                "timed out",
                "cancelled",
            ]
            .iter()
            .any(|needle| lower.contains(needle))
            {
                return false;
            }
            [
                "400",
                "422",
                "tool",
                "function",
                "stream",
                "unsupported",
                "finish reason",
                "invalid_request",
            ]
            .iter()
            .any(|needle| lower.contains(needle))
        }
        _ => false,
    }
}

/// Fused single-request streaming tool loop for OpenAI-compatible routes.
/// Enabled by default unless the route explicitly opted out (`streaming_tools: false`),
/// an explicit Agent planner model is assigned, a required first tool enforces
/// two-pass degradation semantics, the API type requires non-streaming native
/// signatures, or this `(provider, model)` was quarantined after a protocol error.
pub fn should_use_streaming_tool_loop(
    config: &RuntimeConfig,
    model_route: Option<&str>,
    tools: Option<&[Value]>,
    required_first_tool: Option<&str>,
) -> bool {
    let route = selected_reason_route(config, model_route);
    required_first_tool.is_none()
        && !config.role_is_assigned(crate::infra::loader::config::ModelRole::Agent)
        && tools.is_some_and(|schemas| !schemas.is_empty())
        && route.supports_streaming_tools()
        && !is_streaming_tools_quarantined(&route.provider, &route.model)
        && config
            .providers
            .get(&route.provider)
            .is_none_or(|provider| provider.api_type.supports_streaming_tools())
}

/// Decide whether the per-turn tool-call budget is exhausted.
///
/// `None` leaves the unified AgentRuntime iteration ceiling as the only bound.
/// This is the single place the proactive-research budget is evaluated.
///
/// Exposed as a pure helper so the enforcement logic is unit-testable
/// without an HTTP client.
pub fn budget_exhausted(executed_tool_calls: usize, max_tool_calls: Option<u32>) -> bool {
    match max_tool_calls {
        Some(budget) => (executed_tool_calls as u32) >= budget,
        None => false,
    }
}

pub fn normalized_tool_name(name: &str) -> &str {
    name.strip_prefix("capability.").unwrap_or(name)
}

pub fn forced_tool_choice(required_first_tool: Option<&str>) -> Option<Value> {
    required_first_tool.map(|name| {
        serde_json::json!({
            "type": "function",
            "function": {
                "name": normalized_tool_name(name)
            }
        })
    })
}

pub fn tool_name_matches(left: &str, right: &str) -> bool {
    normalized_tool_name(left) == normalized_tool_name(right)
}

pub fn single_use_tool_already_executed(
    name: &str,
    single_use_tools: &[String],
    executed_tool_names: &[String],
) -> bool {
    single_use_tools
        .iter()
        .any(|single_use| tool_name_matches(name, single_use))
        && executed_tool_names
            .iter()
            .any(|executed| tool_name_matches(name, executed))
}

pub fn tool_result_succeeded(name: &str, tool_result: &str) -> bool {
    if tool_result.trim().is_empty() {
        return false;
    }
    if tool_result
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("error")
    {
        return false;
    }
    if let Ok(payload) = serde_json::from_str::<Value>(tool_result) {
        if payload.get("status").and_then(Value::as_str).is_some_and(|s| matches!(s, "failed" | "needs_input" | "pending_approval" | "unknown_outcome" | "not_executed"))
            || payload.get("error").is_some_and(|value| !value.is_null())
            || payload.get("success").and_then(Value::as_bool) == Some(false)
            || payload.get("ok").and_then(Value::as_bool) == Some(false)
        {
            return false;
        }
    }
    if !tool_name_matches(name, "web_search") {
        return true;
    }
    let lower = tool_result.trim_start().to_ascii_lowercase();
    ![
        "web search is disabled",
        "unsupported search backend",
        "brave search is selected but",
        "error executing web search",
        "error building http client",
        "error executing search request",
        "error parsing search response",
    ]
    .iter()
    .any(|marker| lower.starts_with(marker))
}

/// Run the unified `AgentRuntime` planning loop. The hard iteration ceiling
/// comes from `config.agent_runtime.max_iterations`; the per-turn budget
/// (`max_tool_calls`) remains the tighter bound.
pub async fn run_agent_loop(
    config: &RuntimeConfig,
    clients: &HashMap<String, OpenAiCompatClient>,
    system_prompt: &str,
    messages: &mut Vec<Value>,
    tools: Option<&[Value]>,
    dispatch_tool: &(dyn Fn(&str, &str) -> BoxFuture<'static, Result<String>> + Send + Sync),
    model_route: Option<&str>,
    max_tool_calls: Option<u32>,
    required_first_tool: Option<&str>,
    single_use_tools: &[String],
) -> Result<ToolPlanningResult> {
    if should_skip_tool_planning(tools, required_first_tool) {
        tracing::debug!(
            planning_skipped = true,
            "Skipping tool planner because no tools are available"
        );
        return Ok(ToolPlanningResult::new());
    }

    let mut runtime = crate::service::agent::runtime::AgentRuntime::new(
        config.agent_runtime.max_iterations,
        max_tool_calls,
        required_first_tool,
        single_use_tools,
    );
    let planning_system_prompt = tool_planning_system_prompt(system_prompt);
    // Planning is the Agent function; the chat model still writes the reply.
    let planner_route = if config.role_is_assigned(crate::infra::loader::config::ModelRole::Agent) {
        Some(crate::infra::loader::config::ModelRole::Agent.route_key())
    } else {
        model_route
    };
    runtime
        .run(
            config,
            clients,
            &planning_system_prompt,
            messages,
            tools,
            dispatch_tool,
            planner_route,
        )
        .await
}

/// Run the provider-opted-in streaming tool loop. Unlike `run_agent_loop`,
/// the canonical dialogue prompt is used directly because a content-only
/// first response is already the user-visible final answer.
pub async fn run_agent_streaming_loop(
    config: &RuntimeConfig,
    clients: &HashMap<String, OpenAiCompatClient>,
    system_prompt: &str,
    messages: &mut Vec<Value>,
    tools: Option<&[Value]>,
    dispatch_tool: &(dyn Fn(&str, &str) -> BoxFuture<'static, Result<String>> + Send + Sync),
    model_route: Option<&str>,
    max_tool_calls: Option<u32>,
    required_first_tool: Option<&str>,
    single_use_tools: &[String],
    on_content: &mut (dyn FnMut(&str) -> Result<()> + Send),
    is_cancelled: &(dyn Fn() -> bool + Send + Sync),
) -> Result<ToolPlanningResult> {
    let mut runtime = crate::service::agent::runtime::AgentRuntime::new(
        config.agent_runtime.max_iterations,
        max_tool_calls,
        required_first_tool,
        single_use_tools,
    );
    runtime
        .run_streaming(
            config,
            clients,
            system_prompt,
            messages,
            tools,
            dispatch_tool,
            model_route,
            on_content,
            is_cancelled,
        )
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::loader::config::ModelRoute;

    fn make_route(provider: &str, model: &str) -> ModelRoute {
        ModelRoute {
            provider: provider.into(),
            model: model.into(),
            thinking_mode: None,
            streaming_tools: None,
        }
    }

    fn unused_dispatch(_name: &str, _args: &str) -> BoxFuture<'static, Result<String>> {
        Box::pin(async { panic!("empty-tool planning must not dispatch a tool") })
    }

    fn user_messages() -> Vec<Value> {
        vec![serde_json::json!({
            "role": "user",
            "content": "hello"
        })]
    }

    #[tokio::test]
    async fn empty_tool_agent_loop_skips_provider_lookup_and_preserves_messages() {
        let config = RuntimeConfig::default();
        let clients = HashMap::new();
        let mut messages = user_messages();
        let original = messages.clone();

        let result = run_agent_loop(
            &config,
            &clients,
            "system",
            &mut messages,
            None,
            &unused_dispatch,
            None,
            None,
            None,
            &[],
        )
        .await
        .expect("an empty tool set must bypass provider lookup");

        assert_eq!(result, ToolPlanningResult::new());
        assert_eq!(messages, original);
    }

    #[tokio::test]
    async fn planner_bypass_rejects_required_or_nonempty_tool_turns() {
        let config = RuntimeConfig::default();
        let clients = HashMap::new();

        let mut required_messages = user_messages();
        assert!(run_agent_loop(
            &config,
            &clients,
            "system",
            &mut required_messages,
            None,
            &unused_dispatch,
            None,
            None,
            Some("capability.web_search"),
            &[],
        )
        .await
        .is_err());

        let tools = vec![serde_json::json!({ "type": "function" })];
        let mut tool_messages = user_messages();
        assert!(run_agent_loop(
            &config,
            &clients,
            "system",
            &mut tool_messages,
            Some(&tools),
            &unused_dispatch,
            None,
            None,
            None,
            &[],
        )
        .await
        .is_err());
    }

    #[test]
    fn native_routes_use_signature_preserving_planning_even_when_streaming_tools_was_enabled() {
        use crate::infra::loader::config::ProviderApiType as Api;
        use crate::infra::loader::config::{ProviderConfig, RuntimeConfig};
        let mut config = RuntimeConfig::default();
        config.reason_primary.provider = "fixture".into();
        config.reason_primary.streaming_tools = Some(true);
        let tools = [serde_json::json!({"type":"function"})];
        for api in [
            Api::OpenaiChat,
            Api::OpenaiResponses,
            Api::Anthropic,
            Api::Gemini,
            Api::Ollama,
            Api::AzureOpenai,
        ] {
            config.providers.insert(
                "fixture".into(),
                serde_json::from_value::<ProviderConfig>(serde_json::json!({"api_type":api}))
                    .unwrap(),
            );
            assert_eq!(
                should_use_streaming_tool_loop(&config, None, Some(&tools), None),
                api.supports_streaming_tools()
            );
        }
    }

    fn role_config(agent_assigned: bool) -> RuntimeConfig {
        let mut config = RuntimeConfig::default();
        config.reason_primary = make_route("chat-provider", "chat-model");
        config.reason_primary.streaming_tools = Some(true);
        if agent_assigned {
            config.agent_primary = make_route("agent-provider", "agent-model");
        }
        config
    }

    #[test]
    fn assigned_agent_model_replaces_the_fused_stream_with_the_planner() {
        let tools = vec![serde_json::json!({ "type": "function" })];
        assert!(should_use_streaming_tool_loop(&role_config(false), None, Some(&tools), None));
        assert!(!should_use_streaming_tool_loop(&role_config(true), None, Some(&tools), None));
    }

    #[tokio::test]
    async fn planner_uses_the_agent_model_only_when_assigned() {
        let tools = vec![serde_json::json!({ "type": "function" })];
        for (assigned, provider) in [(false, "chat-provider"), (true, "agent-provider")] {
            let mut messages = user_messages();
            let error = run_agent_loop(
                &role_config(assigned),
                &HashMap::new(),
                "system",
                &mut messages,
                Some(&tools),
                &unused_dispatch,
                None,
                None,
                None,
                &[],
            )
            .await
            .expect_err("no client is registered in this fixture");
            assert!(
                error.to_string().contains(&format!("'{provider}'")),
                "planner must ask for {provider}: {error}"
            );
        }
    }

    #[test]
    fn streaming_tools_auto_enables_for_openai_chat_and_respects_explicit_opt_out_and_quarantine() {
        use crate::infra::loader::config::{ProviderApiType, ProviderConfig};
        let mut config = RuntimeConfig::default();
        config.reason_primary = make_route("auto-provider", "auto-model");
        config.providers.insert(
            "auto-provider".into(),
            serde_json::from_value::<ProviderConfig>(
                serde_json::json!({"api_type": ProviderApiType::OpenaiChat}),
            )
            .unwrap(),
        );
        let tools = [serde_json::json!({"type":"function"})];
        clear_streaming_tools_quarantine("auto-provider", "auto-model");

        assert!(should_use_streaming_tool_loop(&config, None, Some(&tools), None));

        config.reason_primary.streaming_tools = Some(false);
        assert!(!should_use_streaming_tool_loop(&config, None, Some(&tools), None));

        config.reason_primary.streaming_tools = None;
        quarantine_streaming_tools("auto-provider", "auto-model");
        assert!(!should_use_streaming_tool_loop(&config, None, Some(&tools), None));
        clear_streaming_tools_quarantine("auto-provider", "auto-model");
    }

    #[test]
    fn streaming_tools_fallback_eligibility_distinguishes_protocol_errors_from_billing_and_auth() {
        assert!(is_streaming_tools_fallback_eligible(&crate::AppError::Parse(
            "missing finish reason".into()
        )));
        assert!(is_streaming_tools_fallback_eligible(&crate::AppError::Unsupported(
            "streaming tools unsupported".into()
        )));
        assert!(is_streaming_tools_fallback_eligible(&crate::AppError::Api(
            "HTTP 400 invalid tool_calls in stream".into()
        )));
        assert!(!is_streaming_tools_fallback_eligible(&crate::AppError::Api(
            "HTTP 402 Insufficient Balance".into()
        )));
        assert!(!is_streaming_tools_fallback_eligible(&crate::AppError::Api(
            "HTTP 401 Unauthorized".into()
        )));
        assert!(!is_streaming_tools_fallback_eligible(&crate::AppError::Api(
            "[timeout] Stream read timed out".into()
        )));
    }
}
