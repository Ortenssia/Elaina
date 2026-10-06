//! Owner-neutral, explicit route loop. The journal is the effect boundary;
//! legacy companion action review and implicit route fallback never enter here.
use super::{
    validate_native_calls, AgentRuntime, ExplicitAgentCancellation, ExplicitAgentEvent,
    ExplicitAgentLimits, ExplicitAgentOutcome, ExplicitToolCall, ToolReceipt, ToolStatus,
};
use crate::infra::{
    loader::config::ModelRoute,
    providers::{openai_compat_client::OpenAiCompatClient, openai_stream::ChatStreamEvent},
};
use crate::service::dialogue::chat_runner::{
    forced_tool_choice, normalized_tool_name, single_use_tool_already_executed, tool_name_matches,
};
use crate::{AppError, Result};
use futures::{future::BoxFuture, StreamExt};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::Write,
    sync::{Arc, Mutex},
};

fn bound_error(what: &str) -> AppError {
    AppError::Api(format!("Explicit agent {what} exceeds the supported bound"))
}
fn cancelled_error() -> AppError {
    AppError::Conflict {
        code: "AGENT_CANCELLED".into(),
        message: "Agent execution was cancelled".into(),
        details: Value::Null,
    }
}

struct CountingWriter {
    used: usize,
    max: usize,
}
impl Write for CountingWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.used.saturating_add(bytes.len()) > self.max {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "transcript bound",
            ));
        }
        self.used += bytes.len();
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn check_transcript(
    system: &str,
    messages: &[Value],
    tools: Option<&[Value]>,
    max: usize,
) -> Result<()> {
    let mut writer = CountingWriter { used: 0, max };
    serde_json::to_writer(&mut writer, system).map_err(|_| bound_error("transcript"))?;
    serde_json::to_writer(&mut writer, messages).map_err(|_| bound_error("transcript"))?;
    serde_json::to_writer(&mut writer, &tools).map_err(|_| bound_error("transcript"))?;
    Ok(())
}

// Keep provider transport identifiers unique without changing executor/journal
// provenance. A replayed canonical call still has one original receipt; only
// the outgoing assistant ID and its outer tool-message link receive an alias.
fn transport_native_history(messages: &[Value]) -> Result<Vec<Value>> {
    transport_native_history_with_alias(messages, || {
        crate::interface::new_protocol_id("call_stardust_wire")
    })
}
fn transport_native_history_with_alias(
    messages: &[Value],
    mut alias: impl FnMut() -> String,
) -> Result<Vec<Value>> {
    let mut reserved = messages
        .iter()
        .filter_map(|m| m["tool_calls"].as_array())
        .flatten()
        .filter_map(|call| call["id"].as_str().map(str::to_owned))
        .collect::<HashSet<_>>();
    let mut seen = HashSet::new();
    let mut pending = HashMap::<String, String>::new();
    let mut transport = messages.to_vec();
    for message in &mut transport {
        if message["role"] == "tool" {
            let original = message["tool_call_id"].as_str().unwrap_or("");
            let id = pending.remove(original).ok_or_else(|| {
                AppError::Parse("Native tool result has no current proposal".into())
            })?;
            message["tool_call_id"] = Value::String(id);
            continue;
        }
        if !pending.is_empty() {
            return Err(AppError::Parse(
                "Native tool proposal is missing its result".into(),
            ));
        }
        if message.get("tool_calls").is_some() && message["role"] != "assistant" {
            return Err(AppError::Parse(
                "Native tool proposal must be an assistant message".into(),
            ));
        }
        let Some(calls) = message.get_mut("tool_calls").and_then(Value::as_array_mut) else {
            continue;
        };
        validate_native_calls(calls)?;
        for call in calls {
            let original = call["id"].as_str().unwrap().to_owned();
            let wire = if seen.insert(original.clone()) {
                original.clone()
            } else {
                let mut unique = None;
                for _ in 0..16 {
                    let generated = alias();
                    if generated.is_empty()
                        || generated.len() > 128
                        || generated.chars().any(char::is_control)
                    {
                        return Err(AppError::Parse("Invalid native transport alias".into()));
                    }
                    if !reserved.contains(&generated) && !seen.contains(&generated) {
                        unique = Some(generated);
                        break;
                    }
                }
                let generated = unique.ok_or_else(|| {
                    AppError::Parse("Could not allocate a unique native transport alias".into())
                })?;
                reserved.insert(generated.clone());
                seen.insert(generated.clone());
                generated
            };
            call["id"] = Value::String(wire.clone());
            pending.insert(original, wire);
        }
    }
    if !pending.is_empty() {
        return Err(AppError::Parse(
            "Native tool proposal is missing its result".into(),
        ));
    }
    Ok(transport)
}

/// The most usage reports one request keeps; providers send one or a few.
const MAX_USAGE_REPORTS: usize = 16;
#[derive(Default)]
struct StreamUsage {
    content: usize,
    reasoning: usize,
    arguments: usize,
    /// The current request's usage reports, taken when it completes.
    reports: Vec<Value>,
}
#[derive(Default)]
struct CallSize {
    id: usize,
    name: usize,
    arguments: usize,
}

struct ReceiptBudget {
    used: usize,
    per: usize,
    total: usize,
}
impl ReceiptBudget {
    fn retain(&mut self, receipt: &mut ToolReceipt, executor: bool) {
        let remaining = self.total.saturating_sub(self.used).min(self.per);
        if receipt.content.len() > remaining {
            if executor {
                receipt.status = ToolStatus::UnknownOutcome;
                receipt.content="Executor output exceeded the supported bound; the effect may already have occurred. Do not replay automatically.".into();
            }
            if receipt.content.len() > remaining {
                let mut end = remaining;
                while !receipt.content.is_char_boundary(end) {
                    end -= 1;
                }
                receipt.content.truncate(end);
            }
        }
        self.used += receipt.content.len();
    }
}
fn add_size(value: &mut usize, extra: usize, max: usize, label: &str) -> Result<()> {
    let next = value.saturating_add(extra);
    if next > max {
        return Err(bound_error(label));
    }
    *value = next;
    Ok(())
}
fn bounded_events(
    stream: std::pin::Pin<Box<dyn futures::Stream<Item = Result<ChatStreamEvent>> + Send>>,
    limits: ExplicitAgentLimits,
    usage: Arc<Mutex<StreamUsage>>,
) -> std::pin::Pin<Box<dyn futures::Stream<Item = Result<ChatStreamEvent>> + Send>> {
    let mut calls = BTreeMap::<usize, CallSize>::new();
    Box::pin(stream.map(move |event| {
        let event = event?;
        let mut usage = usage
            .lock()
            .map_err(|_| AppError::Api("Agent stream budget lock failed".into()))?;
        match &event {
            ChatStreamEvent::ContentDelta { text, .. } => add_size(
                &mut usage.content,
                text.len(),
                limits.max_content_bytes,
                "visible content",
            )?,
            ChatStreamEvent::ReasoningDelta { text, .. } => add_size(
                &mut usage.reasoning,
                text.len(),
                limits.max_reasoning_bytes,
                "reasoning",
            )?,
            ChatStreamEvent::ToolCallDelta {
                tool_index,
                id,
                name,
                arguments,
                ..
            } => {
                if *tool_index >= limits.max_batch_calls {
                    return Err(bound_error("tool batch"));
                }
                let call = calls.entry(*tool_index).or_default();
                add_size(
                    &mut call.id,
                    id.as_ref().map_or(0, String::len),
                    limits.max_call_id_bytes,
                    "call identifier",
                )?;
                add_size(
                    &mut call.name,
                    name.as_ref().map_or(0, String::len),
                    limits.max_tool_name_bytes,
                    "tool name",
                )?;
                let extra = arguments.as_ref().map_or(0, String::len);
                add_size(
                    &mut call.arguments,
                    extra,
                    limits.max_arguments_bytes,
                    "tool arguments",
                )?;
                add_size(
                    &mut usage.arguments,
                    extra,
                    limits.max_total_arguments_bytes,
                    "aggregate tool arguments",
                )?;
            }
            ChatStreamEvent::Usage(report) if usage.reports.len() < MAX_USAGE_REPORTS => {
                usage.reports.push(report.clone());
            }
            _ => {}
        }
        Ok(event)
    }))
}

impl AgentRuntime {
    pub(crate) async fn run_explicit_streaming(
        &mut self,
        client: &OpenAiCompatClient,
        route: &ModelRoute,
        system_prompt: &str,
        messages: &mut Vec<Value>,
        tools: Option<&[Value]>,
        dispatch: &(dyn Fn(&str, &str, &str) -> BoxFuture<'static, Result<String>> + Send + Sync),
        journal: &(dyn Fn(ExplicitAgentEvent) -> Result<()> + Send + Sync),
        cancellation: &ExplicitAgentCancellation,
        limits: &ExplicitAgentLimits,
    ) -> Result<ExplicitAgentOutcome> {
        limits.validate()?;
        if self.max_iterations == 0
            || self.max_iterations > 32
            || self.turn_budget == Some(0)
            || self.turn_budget.is_some_and(|n| n > 32)
            || !route.is_enabled()
            || route.provider.len() > 128
            || route.model.len() > 512
            || route.provider.chars().any(char::is_control)
            || route.model.chars().any(char::is_control)
            || route
                .thinking_mode
                .as_deref()
                .is_some_and(|mode| !matches!(mode, "enabled" | "disabled"))
        {
            return Err(AppError::Config(
                "Explicit agent requires a complete bounded route and a 1–32 tool budget".into(),
            ));
        }
        let mut allowed = HashSet::new();
        if let Some(tools) = tools {
            if tools.len() > limits.max_batch_calls {
                return Err(bound_error("tool catalog"));
            }
            for schema in tools {
                let name = schema["function"]["name"].as_str().unwrap_or("");
                if schema["type"] != "function"
                    || name.is_empty()
                    || name.len() > limits.max_tool_name_bytes
                    || !allowed.insert(name.to_owned())
                {
                    return Err(AppError::Config(
                        "Malformed or duplicated explicit tool schema".into(),
                    ));
                }
            }
        }
        check_transcript(system_prompt, messages, tools, limits.max_transcript_bytes)?;
        self.start_time = Some(std::time::Instant::now());
        let usage = Arc::new(Mutex::new(StreamUsage::default()));
        let mut receipt_budget = ReceiptBudget {
            used: 0,
            per: limits.max_receipt_bytes,
            total: limits.max_total_receipt_bytes,
        };
        let mut budget_final = false;
        loop {
            if cancellation.is_cancelled() {
                return Err(cancelled_error());
            }
            if self.model_requests >= limits.max_model_requests {
                return Err(bound_error("model requests"));
            }
            let exhausted = self.is_budget_exhausted() || self.is_iteration_ceiling_reached();
            let can_tools = !exhausted && tools.is_some_and(|t| !t.is_empty());
            if exhausted {
                budget_final = true;
            }
            let request_tools = if can_tools { tools } else { None };
            check_transcript(
                system_prompt,
                messages,
                request_tools,
                limits.max_transcript_bytes,
            )?;
            let transport_messages = transport_native_history(messages)?;
            check_transcript(
                system_prompt,
                &transport_messages,
                request_tools,
                limits.max_transcript_bytes,
            )?;
            let tool_choice = if can_tools && self.executed_tool_calls == 0 {
                forced_tool_choice(self.required_first_tool.as_deref())
            } else {
                None
            };
            self.model_requests += 1;
            let stream = tokio::select! {
                biased;
                _ = cancellation.cancelled() => return Err(cancelled_error()),
                result = client.chat_agent_event_stream_with_tools_and_thinking(&route.model, system_prompt, &transport_messages, request_tools, tool_choice.as_ref(), route.effective_thinking_mode()) => result?,
            };
            let stream = bounded_events(stream, limits.clone(), Arc::clone(&usage));
            let mut pending = String::new();
            let mut journal_failed = false;
            let mut on_content = |text: &str| -> Result<()> {
                pending.push_str(text);
                while !pending.is_empty()
                    && (text.is_empty() || pending.len() >= limits.content_batch_bytes)
                {
                    let mut end = pending.len().min(limits.content_batch_bytes);
                    while !pending.is_char_boundary(end) {
                        end -= 1;
                    }
                    let delta = pending.drain(..end).collect();
                    if let Err(error) = journal(ExplicitAgentEvent::Content { delta }) {
                        journal_failed = true;
                        return Err(error);
                    }
                }
                Ok(())
            };
            let is_cancelled = || cancellation.is_cancelled();
            let collected = tokio::select! {
                biased;
                _ = cancellation.cancelled() => Err(cancelled_error()),
                result = super::streaming::collect_stream_turn_with_heartbeat(stream, &mut on_content, &is_cancelled, Some(std::time::Duration::from_millis(200)), true) => result,
            };
            drop(on_content);
            if !journal_failed && !pending.is_empty() {
                journal(ExplicitAgentEvent::Content { delta: pending })?;
            }
            let turn = collected?;
            let reports = std::mem::take(
                &mut usage
                    .lock()
                    .map_err(|_| AppError::Api("Agent stream budget lock failed".into()))?
                    .reports,
            );
            if !reports.is_empty() {
                journal(ExplicitAgentEvent::Usage { reports })?;
            }
            if turn.tool_calls.is_empty() {
                let mut assistant = json!({"role":"assistant", "content":turn.content});
                if !turn.reasoning.is_empty() {
                    assistant["reasoning_content"] = Value::String(turn.reasoning);
                }
                messages.push(assistant);
                check_transcript(system_prompt, messages, None, limits.max_transcript_bytes)?;
                return Ok(ExplicitAgentOutcome {
                    completed: true,
                    model_requests: self.model_requests,
                    executed_tool_calls: self.executed_tool_calls,
                    stop_reason: budget_final.then(|| "budget_exhausted".into()),
                });
            }
            if !can_tools {
                return Err(AppError::Parse(
                    "Provider emitted tools in the final no-tools request".into(),
                ));
            }
            validate_native_calls(&turn.tool_calls)?;
            let mut proposals = Vec::new();
            for call in &turn.tool_calls {
                let id = call["id"].as_str().unwrap();
                let name = call["function"]["name"].as_str().unwrap();
                let arguments = call["function"]["arguments"].as_str().unwrap();
                if id.chars().any(char::is_control)
                    || id.len() > limits.max_call_id_bytes
                    || name.len() > limits.max_tool_name_bytes
                    || arguments.len() > limits.max_arguments_bytes
                {
                    return Err(AppError::Parse(
                        "Native tool identifier or arguments violate explicit bounds".into(),
                    ));
                }
                if !allowed.contains(name) {
                    return Err(AppError::PermissionDenied(
                        "Provider proposed an unadmitted tool".into(),
                    ));
                }
                if let Some((old_name, old_args, _)) = self.delivered_calls.get(id) {
                    if old_name != name || old_args != arguments {
                        return Err(AppError::Parse(
                            "Conflicting repeated tool call ID; no calls in this batch executed"
                                .into(),
                        ));
                    }
                } else {
                    proposals.push(ExplicitToolCall {
                        call_id: id.into(),
                        tool: name.into(),
                        arguments: arguments.into(),
                    });
                }
            }
            // Text the model wrote before its calls stays in the history.
            let content = if turn.content.is_empty() {
                Value::Null
            } else {
                Value::String(turn.content)
            };
            let mut assistant =
                json!({"role":"assistant", "content":content, "tool_calls":turn.tool_calls});
            if !turn.reasoning.is_empty() {
                assistant["reasoning_content"] = Value::String(turn.reasoning);
            }
            let mut checked = messages.clone();
            checked.push(assistant.clone());
            check_transcript(system_prompt, &checked, tools, limits.max_transcript_bytes)?;
            if !proposals.is_empty() {
                journal(ExplicitAgentEvent::Proposal { calls: proposals })?;
            }
            messages.push(assistant);
            let calls = turn.tool_calls;
            for (index, call) in calls.iter().enumerate() {
                let id = call["id"].as_str().unwrap();
                let name = call["function"]["name"].as_str().unwrap();
                let args = call["function"]["arguments"].as_str().unwrap();
                if self.is_budget_exhausted() || self.is_iteration_ceiling_reached() {
                    self.explicit_skip(
                        messages,
                        &calls[index..],
                        "Tool-call budget exhausted",
                        journal,
                        &mut receipt_budget,
                    )?;
                    break;
                }
                if let Some((_, _, cached)) = self.delivered_calls.get(id).cloned() {
                    self.executed_tool_calls += 1;
                    messages.push(cached.to_tool_message());
                    continue;
                }
                let rejection = if cancellation.is_cancelled() {
                    Some("Execution cancelled before dispatch")
                } else if self.executed_tool_calls == 0
                    && self
                        .required_first_tool
                        .as_ref()
                        .is_some_and(|required| !tool_name_matches(name, required))
                {
                    Some("Required first tool was not proposed")
                } else if self.uncertain_tools.contains(normalized_tool_name(name)) {
                    Some("Previous effect is unknown; automatic replay is blocked")
                } else if single_use_tool_already_executed(
                    name,
                    &self.single_use_tools,
                    &self.executed_tool_names,
                ) {
                    Some("Repeated single-use tool is blocked")
                } else {
                    None
                };
                if let Some(reason) = rejection {
                    self.explicit_skip(
                        messages,
                        &calls[index..],
                        reason,
                        journal,
                        &mut receipt_budget,
                    )?;
                    if cancellation.is_cancelled() {
                        return Err(cancelled_error());
                    }
                    return Ok(self.explicit_outcome(false, "not_executed"));
                }
                journal(ExplicitAgentEvent::Attempt { call_id: id.into() })?;
                if cancellation.is_cancelled() {
                    self.explicit_skip(
                        messages,
                        &calls[index..],
                        "Execution cancelled before dispatch",
                        journal,
                        &mut receipt_budget,
                    )?;
                    return Err(cancelled_error());
                }
                let result = tokio::select! {
                    biased;
                    _ = cancellation.cancelled() => Err(AppError::Api("Cancelled during tool dispatch; effect outcome is unknown".into())),
                    result = dispatch(id, name, args) => result,
                };
                let mut receipt = ToolReceipt::new(id, name, self.receipts.len() + 1, &result);
                receipt_budget.retain(&mut receipt, true);
                if receipt.status == ToolStatus::UnknownOutcome
                    && self
                        .failure_feedback
                        .as_ref()
                        .is_some_and(|read_only| read_only.contains(name))
                {
                    receipt.status = ToolStatus::Failed;
                }
                journal(ExplicitAgentEvent::Receipt {
                    receipt: receipt.clone(),
                })?;
                if receipt.status == ToolStatus::Succeeded {
                    self.record_success(name);
                } else {
                    self.record_failure(name);
                }
                if receipt.status == ToolStatus::UnknownOutcome {
                    self.uncertain_tools
                        .insert(normalized_tool_name(name).into());
                }
                self.delivered_calls
                    .insert(id.into(), (name.into(), args.into(), receipt.clone()));
                self.push_receipt(messages, receipt.clone());
                if receipt.status != ToolStatus::Succeeded {
                    self.explicit_skip(
                        messages,
                        &calls[index + 1..],
                        "Previous executor outcome did not succeed",
                        journal,
                        &mut receipt_budget,
                    )?;
                    if cancellation.is_cancelled() {
                        return Err(cancelled_error());
                    }
                    if self.failure_feedback.is_some()
                        && matches!(receipt.status, ToolStatus::Failed | ToolStatus::NeedsInput)
                    {
                        // The model reads the failure and answers or retries.
                        check_transcript(system_prompt, messages, tools, limits.max_transcript_bytes)?;
                        break;
                    }
                    let reason = serde_json::to_value(receipt.status)?
                        .as_str()
                        .unwrap_or("failed")
                        .to_owned();
                    return Ok(self.explicit_outcome(false, &reason));
                }
                check_transcript(system_prompt, messages, tools, limits.max_transcript_bytes)?;
            }
        }
    }

    fn explicit_outcome(&self, completed: bool, reason: &str) -> ExplicitAgentOutcome {
        ExplicitAgentOutcome {
            completed,
            model_requests: self.model_requests,
            executed_tool_calls: self.executed_tool_calls,
            stop_reason: Some(reason.into()),
        }
    }

    fn explicit_skip(
        &mut self,
        messages: &mut Vec<Value>,
        calls: &[Value],
        reason: &str,
        journal: &(dyn Fn(ExplicitAgentEvent) -> Result<()> + Send + Sync),
        budget: &mut ReceiptBudget,
    ) -> Result<()> {
        for call in calls {
            let id = call["id"].as_str().unwrap();
            if let Some((_, _, cached)) = self.delivered_calls.get(id) {
                // Native protocol pairing is required even after the budget
                // ends. Reusing the durable receipt never repeats the effect
                // or creates another journal record for this call identity.
                messages.push(cached.to_tool_message());
                continue;
            }
            let name = call["function"]["name"].as_str().unwrap();
            let mut receipt = ToolReceipt::skipped(id, name, self.receipts.len() + 1, reason);
            budget.retain(&mut receipt, false);
            journal(ExplicitAgentEvent::Receipt {
                receipt: receipt.clone(),
            })?;
            self.delivered_calls.insert(
                id.into(),
                (
                    name.into(),
                    call["function"]["arguments"].as_str().unwrap().into(),
                    receipt.clone(),
                ),
            );
            self.push_receipt(messages, receipt);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
