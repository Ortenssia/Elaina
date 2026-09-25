use std::collections::HashMap;

use serde_json::Value;

use crate::infra::loader::config::RuntimeConfig;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::Result;

use futures::future::BoxFuture;

const TOOL_PLANNING_INSTRUCTION: &str = r#"## Internal tool-planning pass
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

fn tool_planning_system_prompt(system_prompt: &str) -> String {
    format!("{system_prompt}\n\n{TOOL_PLANNING_INSTRUCTION}")
}

fn selected_reason_route<'a>(
    config: &'a RuntimeConfig,
    model_route: Option<&str>,
) -> &'a crate::infra::loader::config::ModelRoute {
    match model_route.unwrap_or("reason_primary") {
        "reason_backup" => &config.reason_backup,
        _ => &config.reason_primary,
    }
}

/// The fused path is deliberately explicit and fail-closed. A route must
/// opt in after a live compatibility probe, tools must actually be present,
/// and required-first turns keep the established planner/degraded semantics.
pub fn should_use_streaming_tool_loop(
    config: &RuntimeConfig,
    model_route: Option<&str>,
    tools: Option<&[Value]>,
    required_first_tool: Option<&str>,
) -> bool {
    required_first_tool.is_none()
        && tools.is_some_and(|schemas| !schemas.is_empty())
        && selected_reason_route(config, model_route).supports_streaming_tools()
        && config
            .providers
            .get(&selected_reason_route(config, model_route).provider)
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
        .starts_with("error executing tool:")
    {
        return false;
    }
    if let Ok(payload) = serde_json::from_str::<Value>(tool_result) {
        if payload.get("success").and_then(Value::as_bool) == Some(false)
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
    runtime
        .run(
            config,
            clients,
            &planning_system_prompt,
            messages,
            tools,
            dispatch_tool,
            model_route,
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
            thinking_mode: None,
            streaming_tools: false,
        }
    }

    #[test]
    fn explicit_failure_payloads_do_not_count_as_success() {
        assert!(!tool_result_succeeded(
            "change_avatar_skin",
            r#"{"success":false,"error":"missing asset"}"#
        ));
        assert!(!tool_result_succeeded(
            "read_web_page",
            "Error executing tool: grant required"
        ));
        assert!(tool_result_succeeded(
            "read_web_page",
            "An article mentioning Error executing tool: in its body"
        ));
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

    #[test]
    fn empty_tool_planner_bypass_is_strict() {
        let empty: Vec<Value> = Vec::new();
        let one_tool = vec![serde_json::json!({ "type": "function" })];

        assert!(should_skip_tool_planning(None, None));
        assert!(should_skip_tool_planning(Some(&empty), None));
        assert!(!should_skip_tool_planning(Some(&one_tool), None));
        assert!(!should_skip_tool_planning(
            None,
            Some("capability.web_search")
        ));
        assert!(!should_skip_tool_planning(None, Some("")));
        assert!(!should_skip_tool_planning(
            Some(&one_tool),
            Some("capability.web_search")
        ));
    }

    #[test]
    fn streaming_tool_loop_requires_explicit_route_opt_in() {
        let mut config = RuntimeConfig::default();
        let tools = vec![serde_json::json!({ "type": "function" })];

        assert!(!should_use_streaming_tool_loop(
            &config,
            None,
            Some(&tools),
            None
        ));
        config.reason_primary.streaming_tools = true;
        assert!(should_use_streaming_tool_loop(
            &config,
            None,
            Some(&tools),
            None
        ));
        assert!(!should_use_streaming_tool_loop(
            &config,
            None,
            Some(&tools),
            Some("capability.web_search")
        ));
        assert!(!should_use_streaming_tool_loop(
            &config,
            None,
            Some(&[]),
            None
        ));
    }

    #[test]
    fn planning_prompt_requests_only_tool_decision_or_final_sentinel() {
        let prompt = tool_planning_system_prompt("canonical dialogue contract");
        assert!(prompt.starts_with("canonical dialogue contract"));
        assert!(prompt.contains("output exactly ##FINAL##"));
        assert!(prompt.contains("Do not draft, translate, or format"));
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

    #[test]
    fn budget_exhausted_when_count_meets_budget() {
        // search_only budget = 1: at exactly 1 call the budget is exhausted.
        assert!(budget_exhausted(1, Some(1)));
        assert!(budget_exhausted(2, Some(1)));
        // search_and_read budget = 2: at exactly 2 calls the budget is exhausted.
        assert!(budget_exhausted(2, Some(2)));
        assert!(budget_exhausted(3, Some(2)));
    }

    #[test]
    fn budget_not_exhausted_when_under_budget() {
        assert!(!budget_exhausted(0, Some(1)));
        assert!(!budget_exhausted(1, Some(2)));
        assert!(!budget_exhausted(0, Some(2)));
    }

    #[test]
    fn budget_none_leaves_iteration_ceiling_in_control() {
        // None delegates the hard stop to AgentRuntime's iteration ceiling.
        assert!(!budget_exhausted(0, None));
        assert!(!budget_exhausted(3, None));
        assert!(!budget_exhausted(100, None));
    }

    #[test]
    fn budget_zero_exhausts_immediately() {
        // timed_roast carries a no-tools policy with max_tool_calls = 0:
        // the budget is exhausted before any tool can execute.
        assert!(budget_exhausted(0, Some(0)));
    }

    #[test]
    fn tool_planning_result_records_executed_tool_names() {
        let mut result = ToolPlanningResult::new();
        assert!(result.executed_tool_names.is_empty());
        assert!(result.successful_tool_names.is_empty());
        assert_eq!(result.executed_tool_calls, 0);

        result.executed_tool_calls += 1;
        result.executed_tool_names.push("web_search".into());
        result.executed_tool_calls += 1;
        result.executed_tool_names.push("read_web_page".into());

        assert_eq!(result.executed_tool_calls, 2);
        assert_eq!(
            result.executed_tool_names,
            vec!["web_search".to_string(), "read_web_page".to_string()]
        );
    }

    #[test]
    fn forced_choice_uses_short_function_name() {
        assert_eq!(
            forced_tool_choice(Some("capability.web_search")),
            Some(serde_json::json!({
                "type": "function",
                "function": { "name": "web_search" }
            }))
        );
        assert_eq!(forced_tool_choice(None), None);
    }

    #[test]
    fn single_use_tool_rejects_repeated_search() {
        assert!(single_use_tool_already_executed(
            "web_search",
            &[
                "capability.web_search".into(),
                "capability.read_web_page".into()
            ],
            &["web_search".into()],
        ));
        assert!(!single_use_tool_already_executed(
            "read_web_page",
            &[
                "capability.web_search".into(),
                "capability.read_web_page".into()
            ],
            &["web_search".into()],
        ));
    }

    #[test]
    fn disabled_search_is_not_successful_research() {
        assert!(!tool_result_succeeded(
            "web_search",
            "Web search is disabled by default. Set ELAINA_SEARCH_BACKEND=brave."
        ));
        assert!(tool_result_succeeded(
            "web_search",
            "1. Example result\nhttps://example.com"
        ));
        assert!(tool_result_succeeded(
            "web_search",
            "Title: API key error handling\nSummary: A legitimate result snippet."
        ));
    }
    #[test]
    fn native_routes_use_signature_preserving_planning_even_when_streaming_tools_was_enabled() {
        use crate::infra::loader::config::ProviderApiType as Api;
        use crate::infra::loader::config::{ProviderConfig, RuntimeConfig};
        let mut config = RuntimeConfig::default();
        config.reason_primary.provider = "fixture".into();
        config.reason_primary.streaming_tools = true;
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
}
