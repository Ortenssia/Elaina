use std::collections::HashMap;

use serde_json::Value;

use crate::infra::loader::config::RuntimeConfig;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::Result;

use futures::future::BoxFuture;

const MAX_ITERATIONS: usize = 3;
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

/// Decide whether the per-turn tool-call budget is exhausted.
///
/// `None` preserves the legacy `MAX_ITERATIONS`-only bound. This is the
/// single place the proactive-research budget is enforced; the planning
/// loop consults it before each tool dispatch.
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
    run_bounded_planning(
        config,
        clients,
        system_prompt,
        messages,
        tools,
        dispatch_tool,
        model_route,
        None,
        None,
        &[],
    )
    .await
}

/// Same as `prepare_agent_messages_with_tools_and_route`, but enforces an
/// explicit per-turn `max_tool_calls` budget in code.
///
/// The budget is the *only* mechanism that can stop a chatty model from
/// executing more tool calls than the turn policy allows. When the budget
/// is reached the loop returns immediately even if iterations remain, so
/// proactive-research turns stay bounded (`search_only` → 1, `search_and_read`
/// → at most 2). `max_tool_calls = None` preserves the legacy
/// `MAX_ITERATIONS`-bounded behavior.
pub async fn prepare_agent_messages_with_tools_bounded(
    config: &RuntimeConfig,
    clients: &HashMap<String, OpenAiCompatClient>,
    system_prompt: &str,
    messages: &mut Vec<Value>,
    tools: Option<&[Value]>,
    dispatch_tool: &(dyn Fn(&str, &str) -> BoxFuture<'static, String> + Send + Sync),
    model_route: Option<&str>,
    max_tool_calls: Option<u32>,
    required_first_tool: Option<&str>,
    single_use_tools: &[String],
) -> Result<ToolPlanningResult> {
    run_bounded_planning(
        config,
        clients,
        system_prompt,
        messages,
        tools,
        dispatch_tool,
        model_route,
        max_tool_calls,
        required_first_tool,
        single_use_tools,
    )
    .await
}

/// V7 path: run the unified `AgentRuntime` loop instead of the legacy
/// `run_bounded_planning`. Argument shape mirrors
/// `prepare_agent_messages_with_tools_bounded` so the dialogue call site can
/// switch between them behind the `legacy_chat_runner` feature. The hard
/// iteration ceiling comes from `config.agent_runtime.max_iterations`; the
/// per-turn budget (`max_tool_calls`) remains the tighter bound.
pub async fn run_agent_loop(
    config: &RuntimeConfig,
    clients: &HashMap<String, OpenAiCompatClient>,
    system_prompt: &str,
    messages: &mut Vec<Value>,
    tools: Option<&[Value]>,
    dispatch_tool: &(dyn Fn(&str, &str) -> BoxFuture<'static, String> + Send + Sync),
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

async fn run_bounded_planning(
    config: &RuntimeConfig,
    clients: &HashMap<String, OpenAiCompatClient>,
    system_prompt: &str,
    messages: &mut Vec<Value>,
    tools: Option<&[Value]>,
    dispatch_tool: &(dyn Fn(&str, &str) -> BoxFuture<'static, String> + Send + Sync),
    model_route: Option<&str>,
    max_tool_calls: Option<u32>,
    required_first_tool: Option<&str>,
    single_use_tools: &[String],
) -> Result<ToolPlanningResult> {
    if should_skip_tool_planning(tools, required_first_tool) {
        tracing::debug!(
            planning_skipped = true,
            "Skipping legacy tool planner because no tools are available"
        );
        return Ok(ToolPlanningResult::new());
    }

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

    let mut result = ToolPlanningResult::new();
    let planning_system_prompt = tool_planning_system_prompt(system_prompt);
    for _iteration in 0..MAX_ITERATIONS {
        // Enforce the per-turn budget in code. The legacy path passes
        // `None` and is bounded only by MAX_ITERATIONS.
        if budget_exhausted(result.executed_tool_calls, max_tool_calls) {
            break;
        }

        let first_tool_choice = if result.executed_tool_calls == 0 {
            forced_tool_choice(required_first_tool)
        } else {
            None
        };
        let response = match client
            .chat_agent_with_tool_choice_and_thinking(
                &route.model,
                &planning_system_prompt,
                messages,
                tools,
                first_tool_choice.as_ref(),
                None,
                route.effective_thinking_mode(),
            )
            .await
        {
            Ok(response) => response,
            Err(error) if first_tool_choice.is_some() => {
                tracing::warn!(
                    "Provider rejected required-first-tool planning request; degrading locally: {error}"
                );
                return Ok(result);
            }
            Err(error) => return Err(error),
        };

        let message = response["choices"][0]["message"].clone();
        if message.is_null() {
            return Ok(result);
        }

        let tool_calls = message["tool_calls"].clone();
        if tool_calls.is_null() || tool_calls.as_array().map_or(true, |a| a.is_empty()) {
            return Ok(result);
        }

        messages.push(message);
        for tc in tool_calls.as_array().unwrap_or(&vec![]) {
            // Stop as soon as the per-turn budget is reached, even mid-batch.
            if budget_exhausted(result.executed_tool_calls, max_tool_calls) {
                break;
            }
            let func = &tc["function"];
            let name = func["name"].as_str().unwrap_or("");
            let args = func["arguments"].as_str().unwrap_or("{}");
            if result.executed_tool_calls == 0 {
                if let Some(required) = required_first_tool {
                    if !tool_name_matches(name, required) {
                        result.executed_tool_calls += 1;
                        messages.push(serde_json::json!({
                            "role": "tool",
                            "tool_call_id": tc["id"],
                            "content": format!(
                                "Tool policy rejected '{name}': the first tool must be '{}'.",
                                normalized_tool_name(required)
                            ),
                        }));
                        return Ok(result);
                    }
                }
            }
            if single_use_tool_already_executed(name, single_use_tools, &result.executed_tool_names)
            {
                result.executed_tool_calls += 1;
                messages.push(serde_json::json!({
                    "role": "tool",
                    "tool_call_id": tc["id"],
                    "content": format!(
                        "Tool policy rejected repeated single-use tool '{}'.",
                        normalized_tool_name(name)
                    ),
                }));
                continue;
            }
            let tool_result = dispatch_tool(name, args).await;
            result.executed_tool_calls += 1;
            if !name.is_empty() {
                result.executed_tool_names.push(name.to_string());
                if tool_result_succeeded(name, &tool_result) {
                    result.successful_tool_names.push(name.to_string());
                }
            }
            messages.push(serde_json::json!({
                "role": "tool",
                "tool_call_id": tc["id"],
                "content": tool_result,
            }));
        }
    }

    Ok(result)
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
        }
    }

    fn unused_dispatch(_name: &str, _args: &str) -> BoxFuture<'static, String> {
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
    async fn empty_tool_legacy_loop_skips_provider_lookup_and_preserves_messages() {
        let config = RuntimeConfig::default();
        let clients = HashMap::new();
        let mut messages = user_messages();
        let original = messages.clone();

        let result = prepare_agent_messages_with_tools_bounded(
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
        .expect("an empty tool set must bypass legacy provider lookup");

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
        assert!(prepare_agent_messages_with_tools_bounded(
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
    fn budget_none_never_exhausts_legacy_behavior() {
        // Legacy path passes None → only MAX_ITERATIONS bounds the loop.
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
}
