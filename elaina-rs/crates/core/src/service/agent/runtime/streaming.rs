use std::collections::{BTreeMap, HashSet};

use futures::future::BoxFuture;
use futures::StreamExt;
use serde_json::{json, Value};

use super::{resolve_model_route, AgentRuntime, ToolBatchOutcome};
use crate::infra::loader::config::RuntimeConfig;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::infra::providers::openai_stream::ChatStreamEvent;
use crate::service::dialogue::chat_runner::{forced_tool_choice, ToolPlanningResult};
use crate::{AppError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StreamDisposition {
    Undecided,
    Content,
    ToolCalls,
}

#[derive(Debug, Default)]
struct PartialToolCall {
    id: String,
    name: String,
    arguments: String,
}

#[derive(Debug)]
struct CompletedStreamTurn {
    content: String,
    reasoning: String,
    tool_calls: Vec<Value>,
    finish_reason: String,
}

fn protocol_error(message: impl Into<String>) -> AppError {
    AppError::Parse(format!(
        "Invalid streamed tool-call response: {}",
        message.into()
    ))
}

fn append_fragment(target: &mut String, fragment: Option<String>) {
    if let Some(fragment) = fragment {
        target.push_str(&fragment);
    }
}

fn finalize_tool_calls(partials: BTreeMap<usize, PartialToolCall>) -> Result<Vec<Value>> {
    let mut completed = Vec::with_capacity(partials.len());
    let mut ids = HashSet::with_capacity(partials.len());

    for (expected_index, (actual_index, partial)) in partials.into_iter().enumerate() {
        if actual_index != expected_index {
            return Err(protocol_error(format!(
                "tool-call indexes must be contiguous from zero; expected {expected_index}, got {actual_index}"
            )));
        }
        if partial.id.trim().is_empty() {
            return Err(protocol_error(format!(
                "tool call at index {actual_index} has no id"
            )));
        }
        if !ids.insert(partial.id.clone()) {
            return Err(protocol_error(format!(
                "duplicate completed tool-call id '{}'",
                partial.id
            )));
        }
        if partial.name.trim().is_empty() {
            return Err(protocol_error(format!(
                "tool call '{}' has no function name",
                partial.id
            )));
        }

        let arguments = if partial.arguments.trim().is_empty() {
            "{}".to_string()
        } else {
            partial.arguments
        };
        let parsed_arguments: Value = serde_json::from_str(&arguments).map_err(|error| {
            protocol_error(format!(
                "tool call '{}' contains incomplete or malformed arguments: {error}",
                partial.id
            ))
        })?;
        if !parsed_arguments.is_object() {
            return Err(protocol_error(format!(
                "tool call '{}' arguments must be a JSON object",
                partial.id
            )));
        }

        completed.push(json!({
            "id": partial.id,
            "type": "function",
            "function": {
                "name": partial.name,
                "arguments": arguments,
            },
        }));
    }

    Ok(completed)
}

async fn collect_stream_turn(
    mut stream: std::pin::Pin<Box<dyn futures::Stream<Item = Result<ChatStreamEvent>> + Send>>,
    on_content: &mut (dyn FnMut(&str) -> Result<()> + Send),
    is_cancelled: &(dyn Fn() -> bool + Send + Sync),
) -> Result<CompletedStreamTurn> {
    let headers_received = std::time::Instant::now();
    let mut first_event_logged = false;
    let mut first_reasoning_logged = false;
    let mut first_content_logged = false;
    let mut first_tool_logged = false;
    let mut disposition = StreamDisposition::Undecided;
    let mut content = String::new();
    let mut reasoning = String::new();
    let mut tool_calls = BTreeMap::<usize, PartialToolCall>::new();
    let mut finish_reason = None::<String>;

    while let Some(event) = stream.next().await {
        if is_cancelled() {
            return Err(AppError::Api("Streaming agent turn cancelled".into()));
        }

        let event = event?;
        if !first_event_logged {
            first_event_logged = true;
            tracing::info!(
                phase = "model_first_sse_event",
                since_headers_ms = headers_received.elapsed().as_millis(),
                "Model stream produced its first event"
            );
        }
        match event {
            ChatStreamEvent::ContentDelta { choice_index, text } => {
                if choice_index != 0 {
                    return Err(protocol_error(format!(
                        "only choice 0 is supported, got {choice_index}"
                    )));
                }
                if text.is_empty() {
                    continue;
                }
                if !first_content_logged {
                    first_content_logged = true;
                    tracing::info!(
                        phase = "first_model_content",
                        since_headers_ms = headers_received.elapsed().as_millis(),
                        "Model stream produced its first visible content"
                    );
                }
                if disposition == StreamDisposition::ToolCalls {
                    return Err(protocol_error(
                        "provider mixed visible content after tool-call deltas",
                    ));
                }
                disposition = StreamDisposition::Content;
                content.push_str(&text);
                on_content(&text)?;
            }
            ChatStreamEvent::ReasoningDelta { choice_index, text } => {
                if choice_index != 0 {
                    return Err(protocol_error(format!(
                        "only choice 0 is supported, got {choice_index}"
                    )));
                }
                if !first_reasoning_logged {
                    first_reasoning_logged = true;
                    tracing::info!(
                        phase = "model_first_reasoning",
                        since_headers_ms = headers_received.elapsed().as_millis(),
                        "Model stream produced a hidden reasoning event"
                    );
                }
                reasoning.push_str(&text);
            }
            ChatStreamEvent::ToolCallDelta {
                choice_index,
                tool_index,
                id,
                name,
                arguments,
            } => {
                if choice_index != 0 {
                    return Err(protocol_error(format!(
                        "only choice 0 is supported, got {choice_index}"
                    )));
                }
                if disposition == StreamDisposition::Content {
                    return Err(protocol_error(
                        "provider emitted tool-call deltas after visible content",
                    ));
                }
                if !first_tool_logged {
                    first_tool_logged = true;
                    tracing::info!(
                        phase = "model_first_tool_call",
                        since_headers_ms = headers_received.elapsed().as_millis(),
                        "Model stream produced a tool-call event"
                    );
                }
                disposition = StreamDisposition::ToolCalls;
                let partial = tool_calls.entry(tool_index).or_default();
                append_fragment(&mut partial.id, id);
                append_fragment(&mut partial.name, name);
                append_fragment(&mut partial.arguments, arguments);
            }
            ChatStreamEvent::Finish {
                choice_index,
                reason,
            } => {
                if choice_index != 0 {
                    return Err(protocol_error(format!(
                        "only choice 0 is supported, got {choice_index}"
                    )));
                }
                if finish_reason.replace(reason).is_some() {
                    return Err(protocol_error(
                        "provider emitted more than one finish reason",
                    ));
                }
            }
            ChatStreamEvent::Usage(_) => {}
        }
    }

    let finish_reason = finish_reason.ok_or_else(|| protocol_error("missing finish reason"))?;
    let tool_calls = finalize_tool_calls(tool_calls)?;
    tracing::info!(
        phase = "model_stream_events_complete",
        since_headers_ms = headers_received.elapsed().as_millis(),
        reasoning_seen = first_reasoning_logged,
        tool_call_seen = first_tool_logged,
        content_seen = first_content_logged,
        "Model stream events completed"
    );

    match disposition {
        StreamDisposition::ToolCalls if finish_reason != "tool_calls" => Err(protocol_error(
            format!("tool-call deltas ended with finish reason '{finish_reason}'"),
        )),
        StreamDisposition::Content if !tool_calls.is_empty() => Err(protocol_error(
            "provider mixed visible content and tool calls",
        )),
        StreamDisposition::Content if finish_reason != "stop" => Err(protocol_error(format!(
            "visible content ended with unsupported finish reason '{finish_reason}'"
        ))),
        StreamDisposition::Undecided if finish_reason == "stop" => Err(protocol_error(
            "provider returned no content and no tool calls",
        )),
        StreamDisposition::Undecided if finish_reason == "tool_calls" => {
            Err(protocol_error("tool-call finish contained no tool calls"))
        }
        StreamDisposition::Undecided => Err(protocol_error(format!(
            "empty response ended with unsupported finish reason '{finish_reason}'"
        ))),
        StreamDisposition::ToolCalls if tool_calls.is_empty() => {
            Err(protocol_error("tool-call finish contained no tool calls"))
        }
        _ => Ok(CompletedStreamTurn {
            content,
            reasoning,
            tool_calls,
            finish_reason,
        }),
    }
}

impl AgentRuntime {
    /// Run a provider-opted-in, tool-capable streaming loop.
    ///
    /// Content-only turns stream directly to the caller in one foreground
    /// request. Tool turns assemble a complete assistant tool-call message,
    /// execute it through the same governance path as `run`, then issue the
    /// next streamed request with the tool results appended.
    pub(crate) async fn run_streaming(
        &mut self,
        config: &RuntimeConfig,
        clients: &std::collections::HashMap<String, OpenAiCompatClient>,
        system_prompt: &str,
        messages: &mut Vec<Value>,
        tools: Option<&[Value]>,
        dispatch_tool: &(dyn Fn(&str, &str) -> BoxFuture<'static, Result<String>> + Send + Sync),
        model_route: Option<&str>,
        on_content: &mut (dyn FnMut(&str) -> Result<()> + Send),
        is_cancelled: &(dyn Fn() -> bool + Send + Sync),
    ) -> Result<ToolPlanningResult> {
        self.start_time = Some(std::time::Instant::now());

        let route = resolve_model_route(config, model_route);
        if !route.supports_streaming_tools() {
            return Err(AppError::Unsupported(format!(
                "Model route '{}:{}' is not opted in to streaming tool calls",
                route.provider, route.model
            )));
        }
        let client = clients.get(&route.provider).ok_or_else(|| {
            AppError::NotFound(format!(
                "Provider '{}' not found for streaming agent runtime",
                route.provider
            ))
        })?;

        let mut request_index = 0usize;
        loop {
            if is_cancelled() {
                return Err(AppError::Api("Streaming agent turn cancelled".into()));
            }

            let can_call_tools = !self.is_budget_exhausted()
                && !self.is_iteration_ceiling_reached()
                && tools.is_some_and(|schemas| !schemas.is_empty());
            let request_tools = can_call_tools.then_some(tools).flatten();
            let tool_choice = if can_call_tools && self.executed_tool_calls == 0 {
                forced_tool_choice(self.required_first_tool.as_deref())
            } else {
                None
            };

            request_index += 1;
            let request_started = std::time::Instant::now();
            tracing::info!(
                phase = "model_http_request_start",
                request_index,
                provider = %route.provider,
                model = %route.model,
                tool_count = request_tools.map_or(0, <[_]>::len),
                thinking_mode = route.effective_thinking_mode().unwrap_or("provider_default"),
                "Model HTTP stream request starting"
            );
            let stream = client
                .chat_agent_event_stream_with_tools_and_thinking(
                    &route.model,
                    system_prompt,
                    messages,
                    request_tools,
                    tool_choice.as_ref(),
                    route.effective_thinking_mode(),
                )
                .await?;
            tracing::info!(
                phase = "model_http_headers",
                request_index,
                elapsed_ms = request_started.elapsed().as_millis(),
                "Model HTTP stream headers received"
            );
            let turn = collect_stream_turn(stream, on_content, is_cancelled).await?;

            if turn.tool_calls.is_empty() {
                tracing::debug!(
                    finish_reason = %turn.finish_reason,
                    executed_tool_calls = self.executed_tool_calls,
                    "Streaming agent produced final content"
                );
                return Ok(self.build_result());
            }
            if !can_call_tools {
                return Err(protocol_error(
                    "provider emitted tool calls after the tool budget was exhausted",
                ));
            }

            let mut assistant_message = json!({
                "role": "assistant",
                "content": if turn.content.is_empty() {
                    Value::Null
                } else {
                    Value::String(turn.content)
                },
                "tool_calls": turn.tool_calls,
            });
            if !turn.reasoning.is_empty() {
                assistant_message["reasoning_content"] = Value::String(turn.reasoning);
            }
            messages.push(assistant_message);

            let tool_calls = messages
                .last()
                .and_then(|message| message["tool_calls"].as_array())
                .cloned()
                .ok_or_else(|| protocol_error("assembled assistant tool calls disappeared"))?;

            if is_cancelled() {
                return Err(AppError::Api("Streaming agent turn cancelled".into()));
            }
            if self
                .execute_tool_batch(messages, &tool_calls, dispatch_tool)
                .await
                == ToolBatchOutcome::Stop
            {
                return Ok(self.build_result());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use futures::stream;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    fn boxed_events(
        events: Vec<Result<ChatStreamEvent>>,
    ) -> std::pin::Pin<Box<dyn futures::Stream<Item = Result<ChatStreamEvent>> + Send>> {
        Box::pin(stream::iter(events))
    }

    async fn spawn_sse_sequence_server(
        responses: Vec<String>,
    ) -> (String, tokio::task::JoinHandle<Vec<Value>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind streaming agent mock server");
        let address = listener.local_addr().expect("mock server address");
        let task = tokio::spawn(async move {
            let mut bodies = Vec::with_capacity(responses.len());
            for response_body in responses {
                let (mut socket, _) = listener.accept().await.expect("accept request");
                let mut request = Vec::new();
                let mut buffer = [0_u8; 4096];
                loop {
                    let read = socket.read(&mut buffer).await.expect("read request");
                    if read == 0 {
                        break;
                    }
                    request.extend_from_slice(&buffer[..read]);
                    let Some(header_end) =
                        request.windows(4).position(|window| window == b"\r\n\r\n")
                    else {
                        continue;
                    };
                    let headers = String::from_utf8_lossy(&request[..header_end]);
                    let content_length = headers
                        .lines()
                        .find_map(|line| {
                            let (name, value) = line.split_once(':')?;
                            name.eq_ignore_ascii_case("content-length")
                                .then(|| value.trim().parse::<usize>().ok())
                                .flatten()
                        })
                        .unwrap_or_default();
                    if request.len() >= header_end + 4 + content_length {
                        let body = &request[header_end + 4..header_end + 4 + content_length];
                        bodies
                            .push(serde_json::from_slice(body).expect("request body must be JSON"));
                        break;
                    }
                }

                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    response_body.len(),
                    response_body
                );
                socket
                    .write_all(response.as_bytes())
                    .await
                    .expect("write response");
            }
            bodies
        });
        (format!("http://{address}"), task)
    }

    fn streaming_config(provider: &str) -> RuntimeConfig {
        let mut config = RuntimeConfig::default();
        config.reason_primary.provider = provider.to_string();
        config.reason_primary.model = "mock-model".into();
        config.reason_primary.streaming_tools = true;
        config
    }

    fn tool_schema() -> Value {
        json!({
            "type": "function",
            "function": {
                "name": "web_search",
                "description": "search",
                "parameters": {
                    "type": "object",
                    "properties": { "q": { "type": "string" } },
                    "required": ["q"]
                }
            }
        })
    }

    #[tokio::test]
    async fn content_stream_forwards_immediately_and_completes() {
        let events = vec![
            Ok(ChatStreamEvent::ContentDelta {
                choice_index: 0,
                text: "你".into(),
            }),
            Ok(ChatStreamEvent::ContentDelta {
                choice_index: 0,
                text: "好".into(),
            }),
            Ok(ChatStreamEvent::Finish {
                choice_index: 0,
                reason: "stop".into(),
            }),
        ];
        let mut visible = String::new();
        let turn = collect_stream_turn(
            boxed_events(events),
            &mut |chunk| {
                visible.push_str(chunk);
                Ok(())
            },
            &|| false,
        )
        .await
        .unwrap();

        assert_eq!(visible, "你好");
        assert_eq!(turn.content, "你好");
        assert!(turn.tool_calls.is_empty());
    }

    #[tokio::test]
    async fn fragmented_tool_call_is_assembled_without_visible_content() {
        let events = vec![
            Ok(ChatStreamEvent::ToolCallDelta {
                choice_index: 0,
                tool_index: 0,
                id: Some("call_".into()),
                name: Some("web_".into()),
                arguments: Some("{\"q\":\"".into()),
            }),
            Ok(ChatStreamEvent::ToolCallDelta {
                choice_index: 0,
                tool_index: 0,
                id: Some("1".into()),
                name: Some("search".into()),
                arguments: Some("魔女\"}".into()),
            }),
            Ok(ChatStreamEvent::Finish {
                choice_index: 0,
                reason: "tool_calls".into(),
            }),
        ];
        let mut forwarded = Vec::new();
        let turn = collect_stream_turn(
            boxed_events(events),
            &mut |chunk| {
                forwarded.push(chunk.to_string());
                Ok(())
            },
            &|| false,
        )
        .await
        .unwrap();

        assert!(forwarded.is_empty());
        assert_eq!(turn.tool_calls.len(), 1);
        assert_eq!(turn.tool_calls[0]["id"], "call_1");
        assert_eq!(turn.tool_calls[0]["function"]["name"], "web_search");
        assert_eq!(
            turn.tool_calls[0]["function"]["arguments"],
            "{\"q\":\"魔女\"}"
        );
    }

    #[tokio::test]
    async fn visible_content_then_tool_call_fails_before_dispatch() {
        let events = vec![
            Ok(ChatStreamEvent::ContentDelta {
                choice_index: 0,
                text: "partial".into(),
            }),
            Ok(ChatStreamEvent::ToolCallDelta {
                choice_index: 0,
                tool_index: 0,
                id: Some("call_1".into()),
                name: Some("web_search".into()),
                arguments: Some("{}".into()),
            }),
        ];
        let error = collect_stream_turn(boxed_events(events), &mut |_| Ok(()), &|| false)
            .await
            .unwrap_err();
        assert!(error.to_string().contains("after visible content"));
    }

    #[tokio::test]
    async fn malformed_tool_arguments_fail_closed() {
        let events = vec![
            Ok(ChatStreamEvent::ToolCallDelta {
                choice_index: 0,
                tool_index: 0,
                id: Some("call_1".into()),
                name: Some("web_search".into()),
                arguments: Some("{\"q\":".into()),
            }),
            Ok(ChatStreamEvent::Finish {
                choice_index: 0,
                reason: "tool_calls".into(),
            }),
        ];
        let error = collect_stream_turn(boxed_events(events), &mut |_| Ok(()), &|| false)
            .await
            .unwrap_err();
        assert!(error.to_string().contains("malformed arguments"));
    }

    #[tokio::test]
    async fn content_only_turn_uses_exactly_one_foreground_request() {
        let response = concat!(
            "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"final answer\"},\"finish_reason\":\"stop\"}]}\n\n",
            "data: [DONE]\n\n"
        );
        let (url, server) = spawn_sse_sequence_server(vec![response.into()]).await;
        let client = OpenAiCompatClient::new(url, "key".into(), 5, 256, 0.1);
        let mut clients = HashMap::new();
        clients.insert("mock".into(), client);
        let config = streaming_config("mock");
        let tools = vec![tool_schema()];
        let mut messages = vec![json!({"role":"user","content":"hello"})];
        let original = messages.clone();
        let mut visible = String::new();
        let mut runtime = AgentRuntime::new(10, None, None, &[]);

        let result = runtime
            .run_streaming(
                &config,
                &clients,
                "system",
                &mut messages,
                Some(&tools),
                &|_, _| Box::pin(async { panic!("content turn must not dispatch") }),
                None,
                &mut |text| {
                    visible.push_str(text);
                    Ok(())
                },
                &|| false,
            )
            .await
            .expect("content-only streaming turn");

        let bodies = server.await.expect("mock server");
        assert_eq!(bodies.len(), 1, "content turn must issue one request");
        assert!(bodies[0]["stream"].as_bool().unwrap());
        assert_eq!(bodies[0]["tools"].as_array().unwrap().len(), 1);
        assert_eq!(visible, "final answer");
        assert_eq!(messages, original);
        assert_eq!(result.executed_tool_calls, 0);
    }

    #[tokio::test]
    async fn one_tool_turn_uses_two_requests_and_reuses_governance_dispatch() {
        let tool_response = concat!(
            "data: {\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"type\":\"function\",\"function\":{\"name\":\"web_search\",\"arguments\":\"{\\\"q\\\":\\\"Elaina\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n",
            "data: [DONE]\n\n"
        );
        let final_response = concat!(
            "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"grounded answer\"},\"finish_reason\":\"stop\"}]}\n\n",
            "data: [DONE]\n\n"
        );
        let (url, server) =
            spawn_sse_sequence_server(vec![tool_response.into(), final_response.into()]).await;
        let client = OpenAiCompatClient::new(url, "key".into(), 5, 256, 0.1);
        let mut clients = HashMap::new();
        clients.insert("mock".into(), client);
        let config = streaming_config("mock");
        let tools = vec![tool_schema()];
        let mut messages = vec![json!({"role":"user","content":"search"})];
        let dispatches = Arc::new(AtomicUsize::new(0));
        let dispatch_counter = Arc::clone(&dispatches);
        let dispatch = move |name: &str, arguments: &str| {
            let name = name.to_string();
            let arguments = arguments.to_string();
            let counter = Arc::clone(&dispatch_counter);
            Box::pin(async move {
                assert_eq!(name, "web_search");
                assert_eq!(arguments, "{\"q\":\"Elaina\"}");
                counter.fetch_add(1, Ordering::SeqCst);
                Ok("search result".to_string())
            }) as BoxFuture<'static, Result<String>>
        };
        let mut visible = String::new();
        let mut runtime = AgentRuntime::new(10, None, None, &[]);

        let result = runtime
            .run_streaming(
                &config,
                &clients,
                "system",
                &mut messages,
                Some(&tools),
                &dispatch,
                None,
                &mut |text| {
                    visible.push_str(text);
                    Ok(())
                },
                &|| false,
            )
            .await
            .expect("one-tool streaming turn");

        let bodies = server.await.expect("mock server");
        assert_eq!(bodies.len(), 2, "one tool requires exactly two requests");
        assert!(bodies[0]["messages"]
            .as_array()
            .unwrap()
            .iter()
            .all(|message| message["role"] != "tool"));
        assert!(bodies[1]["messages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|message| message["role"] == "tool"));
        assert_eq!(dispatches.load(Ordering::SeqCst), 1);
        assert_eq!(result.executed_tool_calls, 1);
        assert_eq!(result.successful_tool_names, ["web_search"]);
        assert_eq!(visible, "grounded answer");
    }

    /// Explicitly invoked compatibility probe for the locally configured
    /// primary provider. It never prints credentials or response bodies and
    /// is ignored by normal test runs.
    #[tokio::test]
    #[ignore = "requires the user's configured provider and network access"]
    async fn live_primary_provider_streams_ordered_tool_call_deltas() {
        let config_dir = crate::infra::loader::paths::get_config_dir();
        let config = crate::infra::loader::config::load_runtime_config(&config_dir)
            .expect("load local runtime config");
        let route = &config.reason_primary;
        let provider = config
            .providers
            .get(&route.provider)
            .expect("configured primary provider");
        let client = OpenAiCompatClient::new(
            provider.base_url.clone(),
            provider.api_key.clone(),
            provider.timeout_seconds,
            128,
            0.0,
        );
        let tools = vec![json!({
            "type": "function",
            "function": {
                "name": "probe_streaming_tool",
                "description": "Compatibility probe. Always call this tool.",
                "parameters": {
                    "type": "object",
                    "properties": { "token": { "type": "string" } },
                    "required": ["token"]
                }
            }
        })];
        let tool_choice = json!({
            "type": "function",
            "function": { "name": "probe_streaming_tool" }
        });
        let mut messages = vec![json!({
            "role": "user",
            "content": "Call probe_streaming_tool exactly once with token set to ok. After its result, answer briefly."
        })];

        let stream = client
            .chat_agent_event_stream_with_tools_and_thinking(
                &route.model,
                "This is a transport compatibility probe. Call the tool exactly once, then use its result to answer.",
                &messages,
                Some(&tools),
                Some(&tool_choice),
                route.effective_thinking_mode(),
            )
            .await
            .expect("provider must accept streamed tools and forced tool choice");
        let mut visible_content = String::new();
        let turn = collect_stream_turn(
            stream,
            &mut |chunk| {
                visible_content.push_str(chunk);
                Ok(())
            },
            &|| false,
        )
        .await
        .expect("provider must emit an unambiguous streamed tool call");

        assert!(visible_content.is_empty());
        assert_eq!(turn.finish_reason, "tool_calls");
        assert_eq!(turn.tool_calls.len(), 1);
        assert_eq!(
            turn.tool_calls[0]["function"]["name"],
            "probe_streaming_tool"
        );
        let arguments: Value = serde_json::from_str(
            turn.tool_calls[0]["function"]["arguments"]
                .as_str()
                .expect("arguments string"),
        )
        .expect("valid arguments");
        assert_eq!(arguments["token"], "ok");

        messages.push(json!({
            "role": "assistant",
            "content": Value::Null,
            "tool_calls": turn.tool_calls,
        }));
        let tool_call_id = messages
            .last()
            .and_then(|message| message["tool_calls"][0]["id"].as_str())
            .expect("tool-call id")
            .to_string();
        messages.push(json!({
            "role": "tool",
            "tool_call_id": tool_call_id,
            "content": "probe succeeded",
        }));
        let continuation = client
            .chat_agent_event_stream_with_tools_and_thinking(
                &route.model,
                "The probe tool already succeeded. Do not call it again; answer briefly in text.",
                &messages,
                Some(&tools),
                None,
                route.effective_thinking_mode(),
            )
            .await
            .expect("provider must accept a streamed continuation after tool results");
        let mut final_content = String::new();
        let final_turn = collect_stream_turn(
            continuation,
            &mut |chunk| {
                final_content.push_str(chunk);
                Ok(())
            },
            &|| false,
        )
        .await
        .expect("provider must complete the post-tool continuation as text");
        assert!(final_turn.tool_calls.is_empty());
        assert!(!final_content.trim().is_empty());

        let irrelevant_tools = vec![json!({
            "type": "function",
            "function": {
                "name": "lookup_only_when_requested",
                "description": "Only call when the user explicitly asks for a lookup.",
                "parameters": { "type": "object", "properties": {} }
            }
        })];
        let content_only_messages = vec![json!({
            "role": "user",
            "content": "Do not use any tool. Reply briefly with the word ready."
        })];
        let content_only_stream = client
            .chat_agent_event_stream_with_tools_and_thinking(
                &route.model,
                "Follow the user's instruction directly.",
                &content_only_messages,
                Some(&irrelevant_tools),
                None,
                route.effective_thinking_mode(),
            )
            .await
            .expect("provider must accept a content-only streamed request with tools present");
        let mut direct_content = String::new();
        let direct_turn = collect_stream_turn(
            content_only_stream,
            &mut |chunk| {
                direct_content.push_str(chunk);
                Ok(())
            },
            &|| false,
        )
        .await
        .expect("provider must stream direct content without a late tool call");
        assert!(direct_turn.tool_calls.is_empty());
        assert!(!direct_content.trim().is_empty());
    }
}
