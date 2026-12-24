use serde_json::Value;

use crate::Result;

pub(crate) const MAX_SSE_BUFFER_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub enum ChatStreamEvent {
    ContentDelta {
        choice_index: usize,
        text: String,
    },
    ReasoningDelta {
        choice_index: usize,
        text: String,
    },
    ToolCallDelta {
        choice_index: usize,
        tool_index: usize,
        id: Option<String>,
        name: Option<String>,
        arguments: Option<String>,
    },
    Finish {
        choice_index: usize,
        reason: String,
    },
    Usage(Value),
}

#[derive(Default)]
pub(crate) struct OpenAiSseDecoder {
    pending: Vec<u8>,
    data_lines: Vec<String>,
    data_bytes: usize,
    done: bool,
}

impl OpenAiSseDecoder {
    pub(crate) fn push(&mut self, bytes: &[u8]) -> Result<Vec<ChatStreamEvent>> {
        if self.done {
            return Ok(Vec::new());
        }

        self.pending.extend_from_slice(bytes);
        let mut events = Vec::new();
        let mut consumed = 0;
        while let Some(relative_newline) = self.pending[consumed..]
            .iter()
            .position(|byte| *byte == b'\n')
        {
            let newline = consumed + relative_newline;
            let mut line_end = newline;
            if line_end > consumed && self.pending[line_end - 1] == b'\r' {
                line_end -= 1;
            }
            let line = self.pending[consumed..line_end].to_vec();
            consumed = newline + 1;
            self.process_line(line, &mut events)?;
            if self.done {
                consumed = self.pending.len();
                break;
            }
        }
        if consumed > 0 {
            self.pending.drain(..consumed);
        }
        self.ensure_buffer_limit()?;
        Ok(events)
    }

    pub(crate) fn finish(&mut self) -> Result<Vec<ChatStreamEvent>> {
        if self.done {
            return Ok(Vec::new());
        }

        let mut events = Vec::new();
        if !self.pending.is_empty() {
            let mut line = std::mem::take(&mut self.pending);
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            self.process_line(line, &mut events)?;
        }
        self.dispatch_event(&mut events)?;
        self.done = true;
        Ok(events)
    }

    pub(crate) fn is_done(&self) -> bool {
        self.done
    }

    fn process_line(&mut self, line: Vec<u8>, events: &mut Vec<ChatStreamEvent>) -> Result<()> {
        if line.len() > MAX_SSE_BUFFER_BYTES {
            return Err(crate::AppError::Api(format!(
                "SSE line exceeded the {MAX_SSE_BUFFER_BYTES}-byte buffer limit"
            )));
        }
        let line = String::from_utf8(line).map_err(|error| {
            crate::AppError::Api(format!("SSE stream contained invalid UTF-8: {error}"))
        })?;
        if line.is_empty() {
            return self.dispatch_event(events);
        }
        if line.starts_with(':') {
            return Ok(());
        }

        let (field, value) = line.split_once(':').unwrap_or((&line, ""));
        if field == "data" {
            let value = value.strip_prefix(' ').unwrap_or(value);
            self.data_bytes = self
                .data_bytes
                .saturating_add(value.len())
                .saturating_add(usize::from(!self.data_lines.is_empty()));
            if self.data_bytes > MAX_SSE_BUFFER_BYTES {
                return Err(crate::AppError::Api(format!(
                    "SSE event exceeded the {MAX_SSE_BUFFER_BYTES}-byte buffer limit"
                )));
            }
            self.data_lines.push(value.to_string());
        }
        Ok(())
    }

    fn dispatch_event(&mut self, events: &mut Vec<ChatStreamEvent>) -> Result<()> {
        if self.data_lines.is_empty() {
            return Ok(());
        }

        let data = self.data_lines.join("\n");
        self.data_lines.clear();
        self.data_bytes = 0;
        if data.trim() == "[DONE]" {
            self.done = true;
            return Ok(());
        }

        let parsed = serde_json::from_str::<Value>(&data).map_err(|error| {
            crate::AppError::Api(format!("Malformed JSON in SSE data event: {error}"))
        })?;
        events.extend(parse_chat_stream_payload(&parsed)?);
        Ok(())
    }

    fn ensure_buffer_limit(&self) -> Result<()> {
        if self.pending.len() > MAX_SSE_BUFFER_BYTES {
            return Err(crate::AppError::Api(format!(
                "SSE line exceeded the {MAX_SSE_BUFFER_BYTES}-byte buffer limit"
            )));
        }
        Ok(())
    }
}

fn parse_chat_stream_payload(payload: &Value) -> Result<Vec<ChatStreamEvent>> {
    if let Some(err_obj) = payload.get("error").filter(|v| !v.is_null()) {
        let msg = err_obj
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| err_obj.to_string());
        return Err(crate::AppError::Api(format!(
            "SSE provider error: {msg}"
        )));
    }
    let mut events = Vec::new();
    let choices = match payload.get("choices").and_then(Value::as_array) {
        Some(arr) => arr.as_slice(),
        None if payload.get("usage").is_some_and(|v| !v.is_null()) => &[],
        None => {
            return Err(crate::AppError::Api(
                "SSE chat payload has no choices array".to_string(),
            ));
        }
    };

    for (position, choice) in choices.iter().enumerate() {
        let choice_index = optional_index(&choice["index"], position, "choice")?;
        let delta = &choice["delta"];
        if let Some(text) = delta["reasoning_content"]
            .as_str()
            .or_else(|| delta["reasoning"].as_str())
        {
            if !text.is_empty() {
                events.push(ChatStreamEvent::ReasoningDelta {
                    choice_index,
                    text: text.to_string(),
                });
            }
        }
        if let Some(text) = delta["content"].as_str() {
            if !text.is_empty() {
                events.push(ChatStreamEvent::ContentDelta {
                    choice_index,
                    text: text.to_string(),
                });
            }
        }
        if let Some(tool_calls) = delta["tool_calls"].as_array() {
            for tool_call in tool_calls {
                let tool_index = required_index(&tool_call["index"], "tool call")?;
                if let Some(kind) = tool_call["type"].as_str() {
                    if kind != "function" {
                        return Err(crate::AppError::Api(format!(
                            "Unsupported streamed tool-call type '{kind}'"
                        )));
                    }
                }
                events.push(ChatStreamEvent::ToolCallDelta {
                    choice_index,
                    tool_index,
                    id: optional_string(&tool_call["id"]),
                    name: optional_string(&tool_call["function"]["name"]),
                    arguments: optional_string(&tool_call["function"]["arguments"]),
                });
            }
        }
        if let Some(reason) = choice["finish_reason"].as_str() {
            events.push(ChatStreamEvent::Finish {
                choice_index,
                reason: reason.to_string(),
            });
        }
    }

    if let Some(usage) = payload.get("usage").filter(|value| !value.is_null()) {
        events.push(ChatStreamEvent::Usage(usage.clone()));
    }
    Ok(events)
}

fn optional_string(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn optional_index(value: &Value, fallback: usize, label: &str) -> Result<usize> {
    if value.is_null() {
        return Ok(fallback);
    }
    required_index(value, label)
}

fn required_index(value: &Value, label: &str) -> Result<usize> {
    let index = value.as_u64().ok_or_else(|| {
        crate::AppError::Api(format!("Streamed {label} is missing a non-negative index"))
    })?;
    usize::try_from(index)
        .map_err(|_| crate::AppError::Api(format!("Streamed {label} index {index} is too large")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content(events: &[ChatStreamEvent]) -> Vec<&str> {
        events
            .iter()
            .filter_map(|event| match event {
                ChatStreamEvent::ContentDelta { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn decoder_handles_crlf_eof_and_usage() {
        let payload = concat!(
            ": keepalive\r\n",
            "event: message\r\n",
            "data: {\"choices\":[{\"delta\":\r\n",
            "data: {\"content\":\"ok\"}}],\"usage\":{\"total_tokens\":2}}"
        );
        let mut decoder = OpenAiSseDecoder::default();
        let mut events = decoder.push(payload.as_bytes()).expect("partial event");
        events.extend(decoder.finish().expect("EOF flush"));
        assert_eq!(content(&events), ["ok"]);
        assert!(matches!(events.last(), Some(ChatStreamEvent::Usage(_))));
    }

    #[test]
    fn decoder_rejects_bad_payloads_and_unbounded_buffers() {
        let mut malformed = OpenAiSseDecoder::default();
        assert!(malformed.push(b"data: {not-json}\n\n").is_err());

        let mut invalid_utf8 = OpenAiSseDecoder::default();
        assert!(invalid_utf8.push(b"data: \xff\n\n").is_err());

        let mut missing_tool_index = OpenAiSseDecoder::default();
        assert!(missing_tool_index
            .push(b"data: {\"choices\":[{\"delta\":{\"tool_calls\":[{}]}}]}\n\n")
            .is_err());

        let mut oversized = OpenAiSseDecoder::default();
        assert!(oversized
            .push(&vec![b'x'; MAX_SSE_BUFFER_BYTES + 1])
            .is_err());
    }
}
