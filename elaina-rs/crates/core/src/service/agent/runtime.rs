//! Unified agent execution runtime (V7).
//!
//! Provides the reusable `AgentRuntime` shared by dialogue and Stardust
//! agent paths.
//!
//! ## Design
//!
//! The runtime owns one **agent loop**: present tools to the LLM, execute
//! tool calls, feed results back, repeat until done or budget exhausted.
//! The established non-streaming planner leaves final rendering to its
//! caller. Explicitly compatible routes may instead use the streaming loop,
//! where a content-only first response is already the final answer.
//!
//! ## Budget Layering
//!
//! Two limits control the loop:
//! - `turn_budget` (from `DialogueTurnToolPolicy`) caps tool calls per
//!   dialogue turn — the tighter bound for proactive turns.
//! - `max_iterations` (from `AgentRuntimeConfig`, default 10) is the hard
//!   ceiling preventing runaway loops in any context.
//!
//! The loop stops when EITHER limit is reached.
//!
//! ## Early Termination
//!
//! The LLM can signal "I have enough context, produce final answer" by
//! including the literal marker `##FINAL##` in its response content. The
//! marker ends planning immediately. The planning response is not appended to
//! `messages`, because the caller performs the single final-answer request.
//!
//! ## Usage
//!
//! ```ignore
//! let mut rt = AgentRuntime::new(max_iterations, turn_budget,
//!     required_first_tool, single_use_tools);
//! let result = rt.run(config, clients, system_prompt, &mut messages,
//!     &tools, model_route, dispatch_fn).await?;
//! // Then call the LLM for the final text response.
//! ```

mod streaming;

use std::collections::{HashMap, HashSet};
pub(crate) use super::tool_outcome::{ToolReceipt, ToolStatus};
use std::time::Instant;

use futures::future::BoxFuture;
use serde_json::Value;

use crate::infra::loader::config::{ModelRoute, RuntimeConfig};
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::service::dialogue::chat_runner::{
    budget_exhausted, forced_tool_choice, normalized_tool_name, single_use_tool_already_executed,
    tool_name_matches, ToolPlanningResult,
};
use crate::Result;

/// The dispatch function signature for tool execution.
///
/// Accepts a tool name (short form, without `capability.` prefix) and
/// a JSON-serialized arguments string. Returns the result string to feed
/// back to the LLM.
pub type ToolDispatchFn =
    Box<dyn Fn(&str, &str) -> BoxFuture<'static, Result<String>> + Send + Sync>;

#[cfg(test)]
fn append_skipped_tool_results(messages: &mut Vec<Value>, tool_calls: &[Value], reason: &str) {
    for tool_call in tool_calls {
        messages.push(ToolReceipt::skipped(tool_call["id"].as_str().unwrap_or(""),
            tool_call["function"]["name"].as_str().unwrap_or(""), 0, reason).to_tool_message());
    }
}

fn validate_native_calls(tool_calls: &[Value]) -> Result<()> {
    let mut ids = HashSet::new();
    for call in tool_calls {
        let id = call["id"].as_str().filter(|s| !s.trim().is_empty());
        let name = call["function"]["name"].as_str().filter(|s| !s.trim().is_empty());
        let arguments = call["function"]["arguments"].as_str().and_then(|s| serde_json::from_str::<Value>(s).ok());
        if id.is_none() || name.is_none() || !arguments.is_some_and(|v| v.is_object())
            || call.get("type").is_some_and(|kind| kind != "function") || !ids.insert(id.unwrap_or("")) {
            return Err(crate::AppError::Parse("Malformed, duplicated or incomplete native tool call".into()));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToolBatchOutcome {
    Continue,
    Stop,
}

fn resolve_model_route<'a>(config: &'a RuntimeConfig, model_route: Option<&str>) -> &'a ModelRoute {
    match model_route.unwrap_or("reason_primary") {
        "reason_primary" => &config.reason_primary,
        "reason_backup" => &config.reason_backup,
        "agent_primary" => config.route_for(crate::infra::loader::config::ModelRole::Agent),
        "vision_primary" => {
            tracing::warn!(
                "vision_primary route not supported for agent loop; falling back to reason_primary"
            );
            &config.reason_primary
        }
        unknown => {
            tracing::warn!(
                "Unknown model_route '{unknown}' in AgentRuntime; falling back to reason_primary"
            );
            &config.reason_primary
        }
    }
}

/// Upper bound for the internal non-streaming tool-planning pass.
/// Fits multiple JSON tool calls while preventing models from wasting seconds
/// generating long discarded prose drafts when no tool is needed.
const TOOL_PLANNING_MAX_TOKENS: u32 = 512;

/// Suppress deep thinking during the lightweight internal tool-selection pass
/// whenever the provider/route safely supports a thinking toggle.
pub(crate) fn planning_thinking_mode(
    config: &RuntimeConfig,
    route: &ModelRoute,
) -> Option<&'static str> {
    if route.effective_thinking_mode().is_some() {
        return Some("disabled");
    }
    let supports_native_suppression = config
        .providers
        .get(&route.provider)
        .is_some_and(|provider| {
            matches!(
                provider.api_type,
                crate::infra::loader::config::ProviderApiType::Gemini
                    | crate::infra::loader::config::ProviderApiType::VertexAi
                    | crate::infra::loader::config::ProviderApiType::Anthropic
                    | crate::infra::loader::config::ProviderApiType::OpenaiResponses
            )
        });
    supports_native_suppression.then_some("disabled")
}

/// The unified agent execution runtime.
///
/// Built per-turn from configuration and dialogue policy, then discarded
/// after the turn completes. Holds no long-lived state — all persistence
/// goes through capabilities (e.g., `agent_memory`).
pub struct AgentRuntime {
    /// Maximum total iterations for this loop instance (hard ceiling).
    max_iterations: u32,

    /// Per-turn tool-call budget from dialogue policy (tighter bound).
    /// `None` means only `max_iterations` bounds the loop.
    turn_budget: Option<u32>,

    /// When set, the turn is expected to execute this capability id
    /// (e.g., `capability.web_search`) before drafting its answer.
    required_first_tool: Option<String>,

    /// Tools marked single-use (only execute once per turn).
    single_use_tools: Vec<String>,

    // ── Runtime state (reset per run()) ──
    executed_tool_calls: usize,
    executed_tool_names: Vec<String>,
    successful_tool_names: Vec<String>,
    start_time: Option<Instant>,
    receipts: Vec<ToolReceipt>,
    delivered_calls: HashMap<String, (String, String, ToolReceipt)>,
    uncertain_tools: HashSet<String>,
    model_requests: usize,
    tools_blocked: bool,
}

impl AgentRuntime {
    /// Construct a new `AgentRuntime` for a single turn.
    ///
    /// `max_iterations` is the hard ceiling (from `AgentRuntimeConfig`).
    /// `turn_budget` is the per-turn narrowing (from `DialogueTurnToolPolicy`).
    /// `required_first_tool` and `single_use_tools` come from the turn policy.
    pub fn new(
        max_iterations: u32,
        turn_budget: Option<u32>,
        required_first_tool: Option<&str>,
        single_use_tools: &[String],
    ) -> Self {
        Self {
            max_iterations,
            turn_budget,
            required_first_tool: required_first_tool.map(|s| s.to_string()),
            single_use_tools: single_use_tools.to_vec(),
            executed_tool_calls: 0,
            executed_tool_names: Vec::new(),
            successful_tool_names: Vec::new(),
            start_time: None,
            receipts: Vec::new(), delivered_calls: HashMap::new(), uncertain_tools: HashSet::new(), model_requests: 0, tools_blocked: false,
        }
    }

    /// Return the number of executed tool calls so far.
    pub fn executed_tool_calls(&self) -> usize {
        self.executed_tool_calls
    }

    /// Check whether the per-turn budget is exhausted.
    fn is_budget_exhausted(&self) -> bool {
        budget_exhausted(self.executed_tool_calls, self.turn_budget)
    }

    /// Check whether the hard iteration ceiling is reached.
    fn is_iteration_ceiling_reached(&self) -> bool {
        (self.executed_tool_calls as u32) >= self.max_iterations
    }

    /// Record a successful tool execution.
    fn record_success(&mut self, name: &str) {
        self.executed_tool_calls += 1;
        if !name.is_empty() {
            self.executed_tool_names.push(name.to_string());
            self.successful_tool_names.push(name.to_string());
        }
    }

    /// Record a failed tool execution (dispatch error or policy rejection).
    fn record_failure(&mut self, name: &str) {
        self.executed_tool_calls += 1;
        if !name.is_empty() {
            self.executed_tool_names.push(name.to_string());
        }
    }

    pub fn model_requests(&self) -> usize { self.model_requests }

    fn push_receipt(&mut self, messages: &mut Vec<Value>, receipt: ToolReceipt) {
        tracing::info!(call_id = %receipt.call_id, capability = %receipt.tool,
            execution_sequence = receipt.sequence, status = ?receipt.status, "Agent tool receipt");
        messages.push(receipt.to_tool_message());
        self.receipts.push(receipt);
    }

    fn skip_remaining(&mut self, messages: &mut Vec<Value>, calls: &[Value], reason: &str) {
        for call in calls {
            let receipt = ToolReceipt::skipped(call["id"].as_str().unwrap_or(""),
                call["function"]["name"].as_str().unwrap_or(""), self.receipts.len() + 1, reason);
            self.push_receipt(messages, receipt);
        }
    }

    async fn execute_tool_batch(
        &mut self, messages: &mut Vec<Value>, tool_calls: &[Value],
        dispatch_tool: &(dyn Fn(&str, &str) -> BoxFuture<'static, Result<String>> + Send + Sync),
    ) -> ToolBatchOutcome {
        if validate_native_calls(tool_calls).is_err() {
            self.skip_remaining(messages, tool_calls, "Malformed native tool batch; no calls executed.");
            return ToolBatchOutcome::Stop;
        }
        for (index, call) in tool_calls.iter().enumerate() {
            if self.is_budget_exhausted() || self.is_iteration_ceiling_reached() {
                self.skip_remaining(messages, &tool_calls[index..], "Tool-call budget exhausted.");
                break;
            }
            let id = call["id"].as_str().unwrap();
            let name = call["function"]["name"].as_str().unwrap();
            let arguments = call["function"]["arguments"].as_str().unwrap();
            if let Some((old_name, old_args, cached)) = self.delivered_calls.get(id).cloned() {
                self.executed_tool_calls += 1; // delivery still consumes the bounded loop budget
                if name == old_name && arguments == old_args {
                    messages.push(cached.to_tool_message());
                    if cached.status == ToolStatus::Succeeded { continue; }
                } else {
                    self.push_receipt(messages, ToolReceipt::skipped(id,name,self.receipts.len()+1,
                        "Repeated call ID has conflicting function or arguments; not executed."));
                }
                self.skip_remaining(messages, &tool_calls[index+1..], "Batch stopped after repeated call.");
                break;
            }
            let required_rejection = self.executed_tool_calls == 0 && self.required_first_tool.as_ref().is_some_and(|required| !tool_name_matches(name,required));
            let result = if required_rejection {
                Err(crate::AppError::PermissionDenied(format!("The first tool must be {}",self.required_first_tool.as_deref().unwrap())))
            } else if self.uncertain_tools.contains(normalized_tool_name(name)) {
                Err(crate::AppError::PermissionDenied("Previous effect is unknown; automatic replay is blocked".into()))
            } else if single_use_tool_already_executed(name,&self.single_use_tools,&self.executed_tool_names) {
                Err(crate::AppError::PermissionDenied("Repeated single-use tool is blocked".into()))
            } else {
                dispatch_tool(name,arguments).await
            };
            let cancelled = matches!(&result, Err(crate::AppError::Conflict { code, .. }) if code == "DIALOGUE_CANCELLED");
            let receipt = ToolReceipt::new(id,name,self.receipts.len()+1,&result);
            if receipt.status == ToolStatus::Succeeded { self.record_success(name); } else { self.record_failure(name); }
            if receipt.status == ToolStatus::UnknownOutcome { self.uncertain_tools.insert(normalized_tool_name(name).into()); }
            self.delivered_calls.insert(id.into(),(name.into(),arguments.into(),receipt.clone()));
            self.push_receipt(messages,receipt.clone());
            if receipt.status != ToolStatus::Succeeded {
                self.skip_remaining(messages,&tool_calls[index+1..],"Not executed: previous action did not succeed; reconsider independent work separately.");
                return if required_rejection || cancelled { ToolBatchOutcome::Stop } else { ToolBatchOutcome::Continue };
            }
        }
        ToolBatchOutcome::Continue
    }

    /// Run the agent loop.
    ///
    /// Presents `tools` to the LLM via `client`, executes returned tool calls
    /// through `dispatch_tool`, and appends results to `messages`. The loop
    /// exits when:
    /// - The LLM returns a message with no tool calls (it's ready to answer).
    /// - The LLM includes `##FINAL##` in its content (early termination).
    /// - The iteration ceiling or turn budget is reached.
    /// - A required-first-tool provider rejection occurs (degraded locally).
    ///
    /// After this returns, the caller must call the LLM one more time with
    /// the accumulated context to produce the final text response.
    pub async fn run(
        &mut self,
        config: &RuntimeConfig,
        clients: &HashMap<String, OpenAiCompatClient>,
        system_prompt: &str,
        messages: &mut Vec<Value>,
        tools: Option<&[Value]>,
        dispatch_tool: &(dyn Fn(&str, &str) -> BoxFuture<'static, Result<String>> + Send + Sync),
        model_route: Option<&str>,
    ) -> Result<ToolPlanningResult> {
        self.start_time = Some(Instant::now());

        let route = resolve_model_route(config, model_route);

        let client = clients.get(&route.provider).ok_or_else(|| {
            crate::AppError::NotFound(format!(
                "Provider '{}' not found for agent runtime",
                route.provider
            ))
        })?;

        while !self.is_iteration_ceiling_reached() {
            if self.is_budget_exhausted() {
                break;
            }

            // Force the required-first-tool on the very first call
            let tool_choice = if self.executed_tool_calls == 0 {
                forced_tool_choice(self.required_first_tool.as_deref())
            } else {
                None
            };

            self.model_requests += 1;
            // Call LLM with current messages + tools
            let planning_thinking = planning_thinking_mode(config, route);
            let response = match client
                .chat_agent_with_tool_choice_and_thinking(
                    &route.model,
                    system_prompt,
                    messages,
                    tools,
                    tool_choice.as_ref(),
                    Some(TOOL_PLANNING_MAX_TOKENS),
                    planning_thinking,
                )
                .await
            {
                Ok(response) => response,
                Err(error) if tool_choice.is_some() => {
                    tracing::warn!(
                        "Provider rejected required-first-tool planning request; \
                         degrading locally: {error}"
                    );
                    return Ok(self.build_result());
                }
                Err(error) => return Err(error),
            };

            let mut message = response["choices"][0]["message"].clone();
            if message.is_null() {
                return Ok(self.build_result());
            }

            // Planning prose is never published. Native calls, when present,
            // must be validated/reviewed even if prose contains a FINAL marker.
            // Check for no tool calls — LLM is ready to answer
            let tool_calls = message["tool_calls"].clone();
            let Some(tool_calls) = tool_calls.as_array() else {
                return Ok(self.build_result());
            };
            if tool_calls.is_empty() {
                return Ok(self.build_result());
            }

            validate_native_calls(tool_calls)?;
            message["content"] = Value::Null;
            // Append only native proposals; hidden planning prose is discarded.
            messages.push(message);
            if self
                .execute_tool_batch(messages, tool_calls, dispatch_tool)
                .await
                == ToolBatchOutcome::Stop
            {
                return Ok(self.build_result());
            }
        }

        Ok(self.build_result())
    }

    /// Build the final `ToolPlanningResult` from accumulated state.
    fn build_result(&self) -> ToolPlanningResult {
        ToolPlanningResult {
            executed_tool_calls: self.executed_tool_calls,
            executed_tool_names: self.executed_tool_names.clone(),
            successful_tool_names: self.successful_tool_names.clone(),
        }
    }

    /// Elapsed time since `run()` started, for diagnostics and logging.
    pub fn elapsed(&self) -> Option<std::time::Duration> {
        self.start_time.map(|t| t.elapsed())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn dispatch_errors_consume_budget_without_counting_as_success() {
        let mut runtime = AgentRuntime::new(10, None, None, &[]);
        let calls = vec![
            serde_json::json!({"id":"failed","function":{"name":"read_web_page","arguments":"{}"}}),
            serde_json::json!({"id":"ok","function":{"name":"web_search","arguments":"{}"}}),
        ];
        let dispatch = |name: &str, _: &str| -> BoxFuture<'static, Result<String>> {
            let fail = name == "read_web_page";
            Box::pin(async move {
                if fail {
                    Err(crate::AppError::PermissionDenied("grant required".into()))
                } else {
                    Ok("search result".into())
                }
            })
        };
        let mut messages = Vec::new();
        runtime
            .execute_tool_batch(&mut messages, &calls, &dispatch)
            .await;
        assert_eq!(runtime.executed_tool_calls(), 1);
        assert_eq!(
            runtime.build_result().successful_tool_names,
            Vec::<String>::new()
        );
        let failed: Value = serde_json::from_str(messages[0]["content"].as_str().unwrap()).unwrap();
        assert_eq!(failed["ok"], false);
        assert!(failed["error"]["message"]
            .as_str()
            .unwrap()
            .contains("grant required"));
        assert_eq!(messages[0]["tool_call_id"], "failed");
    }

    #[test]
    fn skipped_tool_results_pair_every_remaining_call_id() {
        let mut messages = Vec::new();
        let tool_calls = vec![
            serde_json::json!({ "id": "call_1" }),
            serde_json::json!({ "id": "call_2" }),
        ];

        append_skipped_tool_results(&mut messages, &tool_calls, "budget exhausted");

        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["tool_call_id"], "call_1");
        assert_eq!(messages[1]["tool_call_id"], "call_2");
        let receipt: Value = serde_json::from_str(messages[0]["content"].as_str().unwrap()).unwrap();
        assert_eq!(receipt["status"], "not_executed");
    }

}

#[cfg(test)]
mod outcome_tests {
    use super::*;
    use serde_json::json;
    use std::sync::{Arc,Mutex};
    fn call(id: &str, name: &str, args: Value) -> Value {
        json!({"id":id,"type":"function","function":{"name":name,"arguments":args.to_string()}})
    }
    #[tokio::test]
    async fn pending_and_failed_batches_preserve_prior_success_and_skip_dependents() {
        for result in [json!({"status":"pending_approval"}),json!({"success":false}),json!({"status":"needs_input"})] {
            let log = Arc::new(Mutex::new(Vec::<String>::new()));
            let captured = log.clone();
            let dispatch = move |name:&str,_:&str| -> BoxFuture<'static, Result<String>> {
                captured.lock().unwrap().push(name.into());
                let text = if name == "prepare" { result.to_string() } else { "ok".into() };
                Box::pin(async move { Ok(text) })
            };
            let mut runtime = AgentRuntime::new(10,None,None,&[]);
            let mut messages=Vec::new();
            runtime.execute_tool_batch(&mut messages,&[call("a","outfit",json!({})),call("b","prepare",json!({})),call("c","dependent",json!({}))],&dispatch).await;
            assert_eq!(*log.lock().unwrap(),vec!["outfit","prepare"]);
            assert_eq!(runtime.successful_tool_names,vec!["outfit"]);
            assert_eq!(runtime.receipts[2].status,ToolStatus::NotExecuted);
            // Independent work can be reconsidered on a later model step.
            runtime.execute_tool_batch(&mut messages,&[call("d","information",json!({}))],&dispatch).await;
            assert_eq!(runtime.receipts.last().unwrap().status,ToolStatus::Succeeded);
        }
    }
    #[tokio::test]
    async fn repeated_ids_do_not_repeat_effect_but_distinct_requested_calls_can() {
        let count = Arc::new(Mutex::new(0)); let captured=count.clone();
        let dispatch=move |_:&str,_:&str| -> BoxFuture<'static, Result<String>> {
            *captured.lock().unwrap()+=1;Box::pin(async {Ok("ok".into())})
        };
        let mut runtime=AgentRuntime::new(10,None,None,&[]);let mut messages=Vec::new();
        let first=call("same","mutation",json!({"n":1}));
        runtime.execute_tool_batch(&mut messages,&[first.clone()],&dispatch).await;
        runtime.execute_tool_batch(&mut messages,&[first],&dispatch).await;
        runtime.execute_tool_batch(&mut messages,&[call("same","mutation",json!({"n":2}))],&dispatch).await;
        assert_eq!(*count.lock().unwrap(),1);
        runtime.execute_tool_batch(&mut messages,&[call("different","mutation",json!({"n":1}))],&dispatch).await;
        assert_eq!(*count.lock().unwrap(),2);
    }
    #[tokio::test]
    async fn unknown_effect_cancellation_and_malformed_batch_prevent_followup_effects() {
        let count=Arc::new(Mutex::new(0));let captured=count.clone();
        let dispatch=move |_:&str,_:&str| -> BoxFuture<'static, Result<String>> {
            *captured.lock().unwrap()+=1;Box::pin(async {Err(crate::AppError::Api("connection lost after request".into()))})
        };
        let mut runtime=AgentRuntime::new(10,None,None,&[]);let mut messages=Vec::new();
        runtime.execute_tool_batch(&mut messages,&[call("1","mutation",json!({})),call("2","later",json!({}))],&dispatch).await;
        assert_eq!(runtime.receipts[0].status,ToolStatus::UnknownOutcome);
        runtime.execute_tool_batch(&mut messages,&[call("3","mutation",json!({}))],&dispatch).await;
        assert_eq!(*count.lock().unwrap(),1);
        let bad=call("bad","mutation",json!([]));
        runtime.execute_tool_batch(&mut messages,&[call("valid","other",json!({})),bad],&dispatch).await;
        assert_eq!(*count.lock().unwrap(),1);
        let cancelled=|_:&str,_:&str| -> BoxFuture<'static, Result<String>> {Box::pin(async {Err(crate::AppError::Conflict {code:"DIALOGUE_CANCELLED".into(),message:"cancelled".into(),details:Value::Null})})};
        assert_eq!(runtime.execute_tool_batch(&mut messages,&[call("4","other",json!({})),call("5","later",json!({}))],&cancelled).await,ToolBatchOutcome::Stop);
        assert_eq!(runtime.receipts.last().unwrap().status,ToolStatus::NotExecuted);
    }
}

#[cfg(test)]
mod cancellation_tests {
    use super::*;
    use std::sync::{Arc,atomic::{AtomicBool,AtomicUsize,Ordering}};
    #[tokio::test]
    async fn cancellation_between_effects_preserves_completed_receipt_and_blocks_next() {
        let cancel=Arc::new(AtomicBool::new(false));let effects=Arc::new(AtomicUsize::new(0));
        let flag=cancel.clone();let count=effects.clone();
        let dispatch=move |_:&str,_:&str| -> BoxFuture<'static, Result<String>> {
            let flag=flag.clone();let count=count.clone();
            Box::pin(async move {
                if flag.load(Ordering::SeqCst) { return Err(crate::AppError::Conflict {code:"DIALOGUE_CANCELLED".into(),message:"cancelled".into(),details:Value::Null}); }
                count.fetch_add(1,Ordering::SeqCst);flag.store(true,Ordering::SeqCst);Ok("ok".into())
            })
        };
        let mut runtime=AgentRuntime::new(10,None,None,&[]);let mut messages=Vec::new();
        let calls:Vec<_>=(1..=3).map(|n|serde_json::json!({"id":n.to_string(),"function":{"name":"mutation","arguments":"{}"}})).collect();
        assert_eq!(runtime.execute_tool_batch(&mut messages,&calls,&dispatch).await,ToolBatchOutcome::Stop);
        assert_eq!(effects.load(Ordering::SeqCst),1);
        assert_eq!(runtime.receipts.iter().map(|r|r.status).collect::<Vec<_>>(),vec![ToolStatus::Succeeded,ToolStatus::NotExecuted,ToolStatus::NotExecuted]);
    }

    #[test]
    fn planning_thinking_mode_suppresses_native_and_configured_routes_without_polluting_unknown_openai_proxies() {
        use crate::infra::loader::config::{ProviderApiType, ProviderConfig};
        let mut config = RuntimeConfig::default();
        for (name, api_type) in [
            ("gemini", ProviderApiType::Gemini),
            ("vertex", ProviderApiType::VertexAi),
            ("anthropic", ProviderApiType::Anthropic),
            ("responses", ProviderApiType::OpenaiResponses),
            ("openai_chat", ProviderApiType::OpenaiChat),
        ] {
            config.providers.insert(
                name.into(),
                serde_json::from_value::<ProviderConfig>(serde_json::json!({"api_type": api_type}))
                    .unwrap(),
            );
        }
        let route = |provider: &str, thinking_mode: Option<&str>| ModelRoute {
            provider: provider.into(),
            model: "m".into(),
            thinking_mode: thinking_mode.map(str::to_string),
            streaming_tools: None,
        };
        assert_eq!(planning_thinking_mode(&config, &route("gemini", None)), Some("disabled"));
        assert_eq!(planning_thinking_mode(&config, &route("vertex", None)), Some("disabled"));
        assert_eq!(planning_thinking_mode(&config, &route("anthropic", None)), Some("disabled"));
        assert_eq!(planning_thinking_mode(&config, &route("responses", None)), Some("disabled"));
        assert_eq!(planning_thinking_mode(&config, &route("openai_chat", None)), None);
        assert_eq!(
            planning_thinking_mode(&config, &route("openai_chat", Some("enabled"))),
            Some("disabled")
        );
        assert_eq!(
            planning_thinking_mode(&config, &route("openai_chat", Some("disabled"))),
            Some("disabled")
        );
    }
}
