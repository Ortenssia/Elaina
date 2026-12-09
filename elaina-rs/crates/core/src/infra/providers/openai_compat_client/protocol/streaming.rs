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
    anthropic_usage: Option<Value>,
}
impl Decoder {
    pub(crate) fn new(api: Api) -> Self {
        Self {
            api,
            openai: OpenAiSseDecoder::default(),
            pending: vec![],
            data: String::new(),
            done: false,
            anthropic_usage: None,
        }
    }
    fn is_openai(&self) -> bool {
        matches!(self.api, Api::OpenaiChat | Api::AzureOpenai)
    }
    pub(crate) fn is_done(&self) -> bool {
        if self.is_openai() {
            self.openai.is_done()
        } else {
            self.done
        }
    }
    pub(crate) fn push(&mut self, bytes: &[u8]) -> Result<Vec<Event>> {
        if self.is_openai() {
            return self.openai.push(bytes);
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
                if self.done {
                    break;
                }
            } else {
                self.pending.push(*byte);
            }
            if self.pending.len() + self.data.len() > MAX_SSE_BUFFER_BYTES {
                return Err(invalid("Provider stream frame exceeds 1 MiB"));
            }
        }
        Ok(events)
    }
    pub(crate) fn finish(&mut self) -> Result<Vec<Event>> {
        if self.is_openai() {
            return self.openai.finish();
        }
        let mut events = vec![];
        if !self.pending.is_empty() {
            let line = String::from_utf8(std::mem::take(&mut self.pending))
                .map_err(|_| invalid("Truncated UTF-8 in stream"))?;
            self.line(line.trim_end_matches('\r'), &mut events)?;
        }
        if !self.data.is_empty() {
            self.dispatch(&mut events)?;
        }
        if !self.done {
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
                    return Err(invalid("Unexpected tool call in final text stream"))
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
                    delta = text(&data["delta"]["text"]).into();
                    reasoning = text(&data["delta"]["thinking"]).into();
                }
                "content_block_start" => match text(&data["content_block"]["type"]) {
                    "text" => delta = text(&data["content_block"]["text"]).into(),
                    "tool_use" => return Err(invalid("Unexpected tool call in final text stream")),
                    _ => (),
                },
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
                        return Err(invalid("Claude stream reached maximum output tokens"));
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
                    if part["functionCall"].is_object() {
                        return Err(invalid("Unexpected tool call in final text stream"));
                    }
                    if part["thought"] == true {
                        reasoning.push_str(text(&part["text"]));
                    } else {
                        delta.push_str(text(&part["text"]));
                    }
                }
                if let Some(reason) = candidate["finishReason"].as_str() {
                    if reason != "STOP" {
                        return Err(invalid(&format!(
                            "Gemini stream stopped before normal completion (finishReason: {reason})"
                        )));
                    }
                    self.done = true;
                }
            }
            Api::Ollama => {
                if !array(&data["message"]["tool_calls"]).is_empty() {
                    return Err(invalid("Unexpected tool call in final text stream"));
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
                        return Err(invalid("Ollama stream reached maximum output tokens"));
                    }
                    self.done = true;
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
        if let Some(usage) = usage_out {
            events.push(Event::Usage(usage));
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
