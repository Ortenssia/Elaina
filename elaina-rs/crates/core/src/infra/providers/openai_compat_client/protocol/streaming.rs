use super::{array, invalid, text, Api};
use crate::infra::providers::openai_stream::{
    ChatStreamEvent as Event, OpenAiSseDecoder, MAX_SSE_BUFFER_BYTES,
};
use crate::Result;
use serde_json::{json, Value};

/// SSE for native cloud APIs and NDJSON for Ollama. Tool planning uses complete
/// native messages so opaque signatures are never reconstructed from deltas.
pub(crate) struct Decoder {
    api: Api,
    openai: OpenAiSseDecoder,
    pending: Vec<u8>,
    data: String,
    done: bool,
    pending_error: Option<crate::AppError>,
    anthropic_usage: Option<Value>,
    allow_tool_calls: bool,
    next_tool_index: usize,
    active_tool_index: Option<usize>,
}
impl Decoder {
    pub(crate) fn new(api: Api) -> Self {
        Self::new_with_tools(api, false)
    }
    pub(crate) fn new_with_tools(api: Api, allow_tool_calls: bool) -> Self {
        Self {
            api,
            openai: OpenAiSseDecoder::default(),
            pending: vec![],
            data: String::new(),
            done: false,
            pending_error: None,
            anthropic_usage: None,
            allow_tool_calls,
            next_tool_index: 0,
            active_tool_index: None,
        }
    }
    fn is_openai(&self) -> bool {
        matches!(self.api, Api::OpenaiChat | Api::AzureOpenai)
    }
    pub(crate) fn is_done(&self) -> bool {
        if self.is_openai() {
            self.openai.is_done()
        } else {
            self.done && self.pending_error.is_none()
        }
    }
    pub(crate) fn take_pending_error(&mut self) -> Option<crate::AppError> {
        let err = self.pending_error.take();
        if err.is_some() {
            self.done = true;
        }
        err
    }
    pub(crate) fn push(&mut self, bytes: &[u8]) -> Result<Vec<Event>> {
        if self.is_openai() {
            return self.openai.push(bytes);
        }
        if let Some(err) = self.pending_error.take() {
            self.done = true;
            return Err(err);
        }
        if self.done {
            return Ok(vec![]);
        }
        let mut events = vec![];
        // Process incrementally, bounding retained data even if one transport
        // chunk contains many frames or has no line delimiter.
        for byte in bytes {
            if *byte == b'\n' {
                let mut line = std::mem::take(&mut self.pending);
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                let line = String::from_utf8(line)
                    .map_err(|_| invalid("Invalid UTF-8 in provider stream"))?;
                self.line(&line, &mut events)?;
                if self.done || self.pending_error.is_some() {
                    break;
                }
            } else {
                self.pending.push(*byte);
            }
            if self.pending.len() + self.data.len() > MAX_SSE_BUFFER_BYTES {
                return Err(invalid("Provider stream frame exceeds 1 MiB"));
            }
        }
        if events.is_empty() {
            if let Some(err) = self.pending_error.take() {
                self.done = true;
                return Err(err);
            }
        }
        Ok(events)
    }
    pub(crate) fn finish(&mut self) -> Result<Vec<Event>> {
        if self.is_openai() {
            return self.openai.finish();
        }
        if let Some(err) = self.pending_error.take() {
            self.done = true;
            return Err(err);
        }
        let mut events = vec![];
        if !self.pending.is_empty() {
            let line = String::from_utf8(std::mem::take(&mut self.pending))
                .map_err(|_| invalid("Truncated UTF-8 in stream"))?;
            self.line(line.trim_end_matches('\r'), &mut events)?;
        }
        if !self.data.is_empty() && self.pending_error.is_none() {
            self.dispatch(&mut events)?;
        }
        if events.is_empty() {
            if let Some(err) = self.pending_error.take() {
                self.done = true;
                return Err(err);
            }
        }
        if !self.done && self.pending_error.is_none() {
            return Err(invalid(
                "Provider stream ended before completion; please retry",
            ));
        }
        Ok(events)
    }
    fn line(&mut self, line: &str, events: &mut Vec<Event>) -> Result<()> {
        if self.api == Api::Ollama {
            if !line.trim().is_empty() {
                self.data = line.to_string();
                self.dispatch(events)?;
            }
        } else if line.is_empty() {
            self.dispatch(events)?;
        } else if let Some(data) = line.strip_prefix("data:") {
            self.data.push_str(data.strip_prefix(' ').unwrap_or(data));
            self.data.push('\n');
        }
        Ok(())
    }
    fn dispatch(&mut self, events: &mut Vec<Event>) -> Result<()> {
        let raw = std::mem::take(&mut self.data);
        if raw.trim().is_empty() {
            return Ok(());
        }
        let data: Value =
            serde_json::from_str(&raw).map_err(|_| invalid("Invalid JSON in provider stream"))?;
        if !data["error"].is_null() || data["type"] == "error" {
            return Err(invalid("Provider reported an error during streaming"));
        }
        let mut delta = String::new();
        let mut reasoning = String::new();
        let mut usage_out: Option<Value> = None;
        let mut tool_events: Vec<Event> = Vec::new();
        let mut terminal_err: Option<crate::AppError> = None;
        let mut defer_truncation_err = false;
        match self.api {
            Api::OpenaiResponses => match text(&data["type"]) {
                "response.output_text.delta" | "response.refusal.delta" => {
                    delta = text(&data["delta"]).into()
                }
                "response.reasoning_summary_text.delta" => reasoning = text(&data["delta"]).into(),
                "response.completed" => {
                    if data["response"]["usage"].is_object() {
                        usage_out = Some(data["response"]["usage"].clone());
                    } else if data["usage"].is_object() {
                        usage_out = Some(data["usage"].clone());
                    }
                    self.done = true;
                }
                "response.failed" | "response.incomplete" => return Err(invalid(
                    "Responses stream did not complete; check provider status and maximum output",
                )),
                "response.output_item.added" if data["item"]["type"] == "function_call" => {
                    if !self.allow_tool_calls {
                        return Err(invalid("Unexpected tool call in final text stream"));
                    }
                    let tool_index = self.next_tool_index;
                    self.next_tool_index += 1;
                    self.active_tool_index = Some(tool_index);
                    let id = data["item"]["call_id"]
                        .as_str()
                        .or_else(|| data["item"]["id"].as_str())
                        .map(str::to_string);
                    let name = data["item"]["name"].as_str().map(str::to_string);
                    let args = data["item"]["arguments"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(str::to_string);
                    tool_events.push(Event::ToolCallDelta {
                        choice_index: 0,
                        tool_index,
                        id,
                        name,
                        arguments: args,
                    });
                }
                "response.function_call_arguments.delta" if self.allow_tool_calls => {
                    let tool_index = self.active_tool_index.unwrap_or_else(|| {
                        let idx = self.next_tool_index;
                        self.next_tool_index += 1;
                        self.active_tool_index = Some(idx);
                        idx
                    });
                    let chunk = text(&data["delta"]);
                    if !chunk.is_empty() {
                        tool_events.push(Event::ToolCallDelta {
                            choice_index: 0,
                            tool_index,
                            id: None,
                            name: None,
                            arguments: Some(chunk.to_string()),
                        });
                    }
                }
                "response.output_item.done" => {
                    self.active_tool_index = None;
                }
                _ => (),
            },
            Api::Anthropic => match text(&data["type"]) {
                "message_start" => {
                    if data["message"]["usage"].is_object() {
                        let u = data["message"]["usage"].clone();
                        self.anthropic_usage = Some(u.clone());
                        usage_out = Some(u);
                    }
                }
                "content_block_delta" => {
                    if data["delta"]["type"] == "input_json_delta" && self.allow_tool_calls {
                        let tool_index = self.active_tool_index.unwrap_or(0);
                        let partial = text(&data["delta"]["partial_json"]);
                        if !partial.is_empty() {
                            tool_events.push(Event::ToolCallDelta {
                                choice_index: 0,
                                tool_index,
                                id: None,
                                name: None,
                                arguments: Some(partial.to_string()),
                            });
                        }
                    } else {
                        delta = text(&data["delta"]["text"]).into();
                        reasoning = text(&data["delta"]["thinking"]).into();
                    }
                }
                "content_block_start" => match text(&data["content_block"]["type"]) {
                    "text" => delta = text(&data["content_block"]["text"]).into(),
                    "tool_use" => {
                        if !self.allow_tool_calls {
                            return Err(invalid("Unexpected tool call in final text stream"));
                        }
                        let tool_index = self.next_tool_index;
                        self.next_tool_index += 1;
                        self.active_tool_index = Some(tool_index);
                        let id = data["content_block"]["id"].as_str().map(str::to_string);
                        let name = data["content_block"]["name"].as_str().map(str::to_string);
                        let initial_args = data["content_block"]["input"]
                            .as_object()
                            .filter(|obj| !obj.is_empty())
                            .and_then(|_| serde_json::to_string(&data["content_block"]["input"]).ok());
                        tool_events.push(Event::ToolCallDelta {
                            choice_index: 0,
                            tool_index,
                            id,
                            name,
                            arguments: initial_args,
                        });
                    }
                    _ => (),
                },
                "content_block_stop" => {
                    self.active_tool_index = None;
                }
                "message_delta" => {
                    if let Some(delta_obj) = data["usage"].as_object() {
                        let mut merged = self
                            .anthropic_usage
                            .take()
                            .and_then(|v| v.as_object().cloned())
                            .unwrap_or_default();
                        for (k, v) in delta_obj {
                            merged.insert(k.clone(), v.clone());
                        }
                        let merged_val = Value::Object(merged);
                        self.anthropic_usage = Some(merged_val.clone());
                        usage_out = Some(merged_val);
                    }
                    if data["delta"]["stop_reason"] == "max_tokens" {
                        terminal_err = Some(invalid("Claude stream reached maximum output tokens"));
                        defer_truncation_err = true;
                    }
                }
                "message_stop" => self.done = true,
                _ => (),
            },
            Api::Gemini | Api::VertexAi => {
                if let Some(block_reason) = data["promptFeedback"]["blockReason"].as_str() {
                    return Err(invalid(&format!(
                        "Gemini blocked the streamed request (blockReason: {block_reason})"
                    )));
                } else if !data["promptFeedback"]["blockReason"].is_null() {
                    return Err(invalid("Gemini blocked the streamed request"));
                }
                if data["usageMetadata"].is_object() {
                    usage_out = Some(data["usageMetadata"].clone());
                }
                let candidate = &data["candidates"][0];
                for part in array(&candidate["content"]["parts"]) {
                    if let Some(fc) = part["functionCall"].as_object() {
                        if !self.allow_tool_calls {
                            return Err(invalid("Unexpected tool call in final text stream"));
                        }
                        let tool_index = self.next_tool_index;
                        self.next_tool_index += 1;
                        let id = fc
                            .get("id")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                            .or_else(|| Some(format!("call_{tool_index}")));
                        let name = fc
                            .get("name")
                            .and_then(Value::as_str)
                            .map(str::to_string);
                        let args_json = match fc.get("args") {
                            Some(Value::String(s)) => Some(s.clone()),
                            Some(other) if !other.is_null() => serde_json::to_string(other).ok(),
                            _ => Some("{}".to_string()),
                        };
                        tool_events.push(Event::ToolCallDelta {
                            choice_index: 0,
                            tool_index,
                            id,
                            name,
                            arguments: args_json,
                        });
                        continue;
                    }
                    if part["thought"] == true {
                        reasoning.push_str(text(&part["text"]));
                    } else {
                        delta.push_str(text(&part["text"]));
                    }
                }
                if let Some(reason) = candidate["finishReason"].as_str() {
                    if reason == "FINISH_REASON_UNSPECIFIED" || reason.is_empty() {
                        // Vertex AI intermediate chunks may emit FINISH_REASON_UNSPECIFIED.
                    } else {
                        let ok_reason = reason == "STOP"
                            || (self.allow_tool_calls
                                && matches!(reason, "TOOL_CALLS" | "FUNCTION_CALL"));
                        if !ok_reason {
                            terminal_err = Some(invalid(&format!(
                                "Gemini stream stopped before normal completion (finishReason: {reason})"
                            )));
                            if reason == "MAX_TOKENS" {
                                defer_truncation_err = true;
                            }
                        } else {
                            self.done = true;
                        }
                    }
                }
            }
            Api::Ollama => {
                let calls = array(&data["message"]["tool_calls"]);
                if !calls.is_empty() {
                    if !self.allow_tool_calls {
                        return Err(invalid("Unexpected tool call in final text stream"));
                    }
                    for call in calls {
                        let tool_index = self.next_tool_index;
                        self.next_tool_index += 1;
                        let id = call["id"]
                            .as_str()
                            .map(str::to_string)
                            .or_else(|| Some(format!("call_{tool_index}")));
                        let name = call["function"]["name"].as_str().map(str::to_string);
                        let args = match &call["function"]["arguments"] {
                            Value::String(s) => Some(s.clone()),
                            other if !other.is_null() => serde_json::to_string(other).ok(),
                            _ => None,
                        };
                        tool_events.push(Event::ToolCallDelta {
                            choice_index: 0,
                            tool_index,
                            id,
                            name,
                            arguments: args,
                        });
                    }
                }
                delta = text(&data["message"]["content"]).into();
                reasoning = text(&data["message"]["thinking"]).into();
                if data["done"] == true {
                    let p = data["prompt_eval_count"].as_u64();
                    let c = data["eval_count"].as_u64();
                    if p.is_some() || c.is_some() {
                        usage_out = Some(json!({
                            "prompt_tokens": p.unwrap_or(0),
                            "completion_tokens": c.unwrap_or(0),
                        }));
                    }
                    if data["done_reason"] == "length" {
                        terminal_err = Some(invalid("Ollama stream reached maximum output tokens"));
                        defer_truncation_err = true;
                    } else {
                        self.done = true;
                    }
                }
            }
            _ => unreachable!(),
        }
        if !reasoning.is_empty() {
            events.push(Event::ReasoningDelta {
                choice_index: 0,
                text: reasoning,
            });
        }
        if !delta.is_empty() {
            events.push(Event::ContentDelta {
                choice_index: 0,
                text: delta,
            });
        }
        events.extend(tool_events);
        if let Some(usage) = usage_out {
            events.push(Event::Usage(usage));
        }
        if let Some(err) = terminal_err {
            if defer_truncation_err && !events.is_empty() {
                // Preserve buffered ContentDelta / ReasoningDelta / ToolCallDelta / Usage
                // from this chunk so callers consume them before handling truncation.
                self.pending_error = Some(err);
                return Ok(());
            }
            return Err(err);
        }
        if self.done {
            events.push(Event::Finish {
                choice_index: 0,
                reason: "stop".into(),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod truncation_tests {
    use super::*;

    #[test]
    fn max_tokens_truncation_preserves_buffered_prose_and_usage_before_reporting_error() {
        // 1. Anthropic: prose delta + message_delta(stop_reason=max_tokens, usage) in one chunk
        let mut claude = Decoder::new(Api::Anthropic);
        let claude_chunk = concat!(
            "event: content_block_delta\n",
            "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"截断前的正文\"}}\n\n",
            "event: message_delta\n",
            "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"max_tokens\"},\"usage\":{\"output_tokens\":4096}}\n\n",
            "event: message_stop\n",
            "data: {\"type\":\"message_stop\"}\n\n"
        );
        let evs = claude
            .push(claude_chunk.as_bytes())
            .expect("buffered prose & usage must be yielded before truncation error");
        assert!(evs
            .iter()
            .any(|e| matches!(e, Event::ContentDelta { text, .. } if text == "截断前的正文")));
        assert!(evs.iter().any(|e| matches!(e, Event::Usage(_))));
        let err = claude
            .finish()
            .expect_err("truncation error must be reported after buffered events");
        assert!(err.to_string().contains("maximum output tokens"));

        // 2. Gemini: final prose + usageMetadata + finishReason=MAX_TOKENS in one frame
        let mut gemini = Decoder::new(Api::Gemini);
        let gemini_chunk = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"最后一段话\"}]},\"finishReason\":\"MAX_TOKENS\"}],\"usageMetadata\":{\"promptTokenCount\":100,\"candidatesTokenCount\":4096}}\n\n";
        let g_evs = gemini
            .push(gemini_chunk.as_bytes())
            .expect("Gemini MAX_TOKENS must preserve final prose and usageMetadata");
        assert!(g_evs
            .iter()
            .any(|e| matches!(e, Event::ContentDelta { text, .. } if text == "最后一段话")));
        assert!(g_evs.iter().any(|e| matches!(e, Event::Usage(_))));
        let g_err = gemini
            .finish()
            .expect_err("Gemini MAX_TOKENS error must surface after buffered events");
        assert!(g_err.to_string().contains("MAX_TOKENS"));

        // 3. Ollama: content + done=true + done_reason=length + token counts in one chunk
        let mut ollama = Decoder::new(Api::Ollama);
        let ollama_chunk = "{\"message\":{\"content\":\"本地截断正文\"},\"done\":true,\"done_reason\":\"length\",\"prompt_eval_count\":50,\"eval_count\":1024}\n";
        let o_evs = ollama
            .push(ollama_chunk.as_bytes())
            .expect("Ollama length truncation must preserve content and usage");
        assert!(o_evs
            .iter()
            .any(|e| matches!(e, Event::ContentDelta { text, .. } if text == "本地截断正文")));
        assert!(o_evs.iter().any(|e| matches!(e, Event::Usage(_))));
        let o_err = ollama
            .finish()
            .expect_err("Ollama length error must surface after buffered events");
        assert!(o_err.to_string().contains("maximum output tokens"));
    }
}
