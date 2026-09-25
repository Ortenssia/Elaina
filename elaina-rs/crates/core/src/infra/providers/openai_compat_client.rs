use std::{collections::VecDeque, pin::Pin};

use futures::{stream, Stream, StreamExt};
use reqwest::Client as HttpClient;
use serde_json::{json, Value};

use crate::infra::providers::openai_stream::ChatStreamEvent;
use crate::Result;

pub(crate) mod protocol;
mod request_budget;
use crate::infra::loader::config::{ModelRequestParameters, ProviderApiType};
use protocol::streaming::Decoder;

/// Shared model client; native wire formats are translated at the HTTP boundary.
#[derive(Clone)]
pub struct OpenAiCompatClient {
    client: HttpClient,
    api_type: ProviderApiType,
    model_parameters: std::collections::HashMap<String, ModelRequestParameters>,
    base_url: String,
    api_key: String,
    max_tokens: u32,
    temperature: f64,
    context_window_tokens: Option<u32>,
    reserved_output_tokens: u32,
}

impl OpenAiCompatClient {
    pub fn new(
        base_url: String,
        api_key: String,
        timeout_seconds: u32,
        max_tokens: u32,
        temperature: f64,
    ) -> Self {
        let client = HttpClient::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(timeout_seconds as u64))
            .build()
            .expect("Failed to build HTTP client");
        Self {
            client,
            api_type: ProviderApiType::default(),
            model_parameters: Default::default(),
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key: api_key.trim().to_string(),
            max_tokens,
            temperature,
            context_window_tokens: None,
            reserved_output_tokens: 0,
        }
    }

    pub fn with_model_parameters(
        mut self,
        parameters: std::collections::HashMap<String, ModelRequestParameters>,
    ) -> Self {
        self.model_parameters = parameters;
        self
    }

    fn max_tokens_for(&self, model: &str) -> u32 {
        self.model_parameters
            .get(model)
            .and_then(|p| p.max_tokens)
            .unwrap_or(self.max_tokens)
    }

    fn temperature_for(&self, model: &str) -> f64 {
        self.model_parameters
            .get(model)
            .and_then(|p| p.temperature)
            .unwrap_or(self.temperature)
    }

    fn request_for_model(&self, endpoint: String, model: &str) -> reqwest::RequestBuilder {
        let request = self.client.post(endpoint);
        match self
            .model_parameters
            .get(model)
            .and_then(|p| p.timeout_seconds)
        {
            Some(seconds) => request.timeout(std::time::Duration::from_secs(u64::from(seconds))),
            None => request,
        }
    }

    pub fn with_api_type(mut self, api_type: ProviderApiType) -> Self {
        self.api_type = api_type;
        self
    }

    pub fn api_type(&self) -> ProviderApiType {
        self.api_type
    }

    async fn send_chat(&self, body: Value, operation: &str) -> Result<reqwest::Response> {
        let body = self.prepare_chat_body(body).await?;
        let model = body["model"].as_str().unwrap_or_default().to_string();
        let (endpoint, body) = protocol::request(self.api_type, &self.base_url, &body)?;
        let response = protocol::authenticate(
            self.api_type,
            self.request_for_model(endpoint, &model),
            &self.api_key,
        )
        .json(&body)
        .send()
        .await?;
        self.response_or_provider_error(response, operation).await
    }

    pub fn with_context_budget(
        self,
        context_window_tokens: u32,
        reserved_output_tokens: u32,
    ) -> Self {
        self.with_request_context_budget(Some(context_window_tokens), reserved_output_tokens)
    }

    pub fn with_request_context_budget(
        mut self,
        context_window_tokens: Option<u32>,
        reserved_output_tokens: u32,
    ) -> Self {
        self.context_window_tokens = context_window_tokens;
        self.reserved_output_tokens = reserved_output_tokens;
        self
    }

    async fn prepare_chat_body(&self, mut body: Value) -> Result<Value> {
        static COUNTING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
        let permit = COUNTING
            .acquire()
            .await
            .map_err(|error| crate::AppError::Other(error.to_string()))?;
        let context = self.context_window_tokens;
        let reserved = self.reserved_output_tokens;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let report = request_budget::enforce(&mut body, context, reserved)?;
            tracing::debug!(
                input_tokens = report.input,
                reserved_output_tokens = report.output,
                removed_messages = report.removed,
                counting = report.counting,
                context_window_tokens = ?context,
                "LLM request budget checked"
            );
            Ok(body)
        })
        .await
        .map_err(|error| crate::AppError::Other(error.to_string()))?
    }

    async fn response_or_provider_error(
        &self,
        response: reqwest::Response,
        operation: &str,
    ) -> Result<reqwest::Response> {
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }

        let body = response.text().await.unwrap_or_default();
        let redacted = if self.api_key.is_empty() {
            body
        } else {
            body.replace(&self.api_key, "[redacted]")
        };
        let compact = redacted.split_whitespace().collect::<Vec<_>>().join(" ");
        let detail = compact.chars().take(1024).collect::<String>();
        let detail = if detail.is_empty() {
            "provider returned no error detail".to_string()
        } else {
            detail
        };
        Err(crate::AppError::Api(format!(
            "{operation} provider returned HTTP {status}: {detail}"
        )))
    }

    // ── Non-streaming chat ─────────────────────────────────────

    pub async fn chat(
        &self,
        model: &str,
        system_prompt: &str,
        user_prompt: &str,
    ) -> Result<String> {
        self.chat_with_thinking(model, system_prompt, user_prompt, None)
            .await
    }

    pub async fn chat_with_thinking(
        &self,
        model: &str,
        system_prompt: &str,
        user_prompt: &str,
        thinking_mode: Option<&str>,
    ) -> Result<String> {
        let mut body = json!({
            "model": model,
            "messages": [
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": user_prompt}
            ],
            "max_tokens": self.max_tokens_for(model),
            "temperature": self.temperature_for(model),
        });
        apply_thinking_mode(&mut body, thinking_mode);
        let resp = self.send_chat(body, "Chat").await?;
        let data = protocol::response(self.api_type, resp.json().await?)?;
        Ok(extract_text(&data))
    }

    // ── Agent chat (with tool support) ─────────────────────────

    pub async fn chat_agent(
        &self,
        model: &str,
        system_prompt: &str,
        messages: &[Value],
        tools: Option<&[Value]>,
        max_tokens_override: Option<u32>,
    ) -> Result<Value> {
        self.chat_agent_with_tool_choice(
            model,
            system_prompt,
            messages,
            tools,
            None,
            max_tokens_override,
        )
        .await
    }

    pub async fn chat_agent_with_tool_choice(
        &self,
        model: &str,
        system_prompt: &str,
        messages: &[Value],
        tools: Option<&[Value]>,
        tool_choice: Option<&Value>,
        max_tokens_override: Option<u32>,
    ) -> Result<Value> {
        self.chat_agent_with_tool_choice_and_thinking(
            model,
            system_prompt,
            messages,
            tools,
            tool_choice,
            max_tokens_override,
            None,
        )
        .await
    }

    pub async fn chat_agent_with_tool_choice_and_thinking(
        &self,
        model: &str,
        system_prompt: &str,
        messages: &[Value],
        tools: Option<&[Value]>,
        tool_choice: Option<&Value>,
        max_tokens_override: Option<u32>,
        thinking_mode: Option<&str>,
    ) -> Result<Value> {
        let mut full_messages = vec![json!({"role": "system", "content": system_prompt})];
        full_messages.extend(messages.iter().cloned());

        let mut body = json!({
            "model": model,
            "messages": full_messages,
            "max_tokens": max_tokens_override.map(|limit| limit.min(self.max_tokens_for(model))).unwrap_or_else(|| self.max_tokens_for(model)),
            "temperature": self.temperature_for(model),
        });
        if let Some(tools) = tools {
            body["tools"] = json!(tools);
        }
        if let Some(tool_choice) = tool_choice {
            body["tool_choice"] = tool_choice.clone();
        }
        apply_thinking_mode(&mut body, thinking_mode);

        let resp = self.send_chat(body, "Agent chat").await?;
        let data = protocol::response(self.api_type, resp.json().await?)?;
        Ok(data)
    }

    // ── Streaming chat ─────────────────────────────────────────

    pub async fn chat_agent_stream(
        &self,
        model: &str,
        system_prompt: &str,
        messages: &[Value],
    ) -> Result<Pin<Box<dyn Stream<Item = Result<String>> + Send>>> {
        self.chat_agent_stream_with_thinking(model, system_prompt, messages, None)
            .await
    }

    pub async fn chat_agent_stream_with_thinking(
        &self,
        model: &str,
        system_prompt: &str,
        messages: &[Value],
        thinking_mode: Option<&str>,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<String>> + Send>>> {
        let stream = self
            .chat_agent_event_stream_with_tools_and_thinking(
                model,
                system_prompt,
                messages,
                None,
                None,
                thinking_mode,
            )
            .await?
            .filter_map(|event| async move {
                match event {
                    Ok(ChatStreamEvent::ContentDelta { text, .. }) => Some(Ok(text)),
                    Ok(_) => None,
                    Err(error) => Some(Err(error)),
                }
            });
        Ok(Box::pin(stream))
    }

    pub async fn chat_agent_event_stream_with_tools_and_thinking(
        &self,
        model: &str,
        system_prompt: &str,
        messages: &[Value],
        tools: Option<&[Value]>,
        tool_choice: Option<&Value>,
        thinking_mode: Option<&str>,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<ChatStreamEvent>> + Send>>> {
        let mut full_messages = vec![json!({"role": "system", "content": system_prompt})];
        full_messages.extend(messages.iter().cloned());

        let mut body = json!({
            "model": model,
            "messages": full_messages,
            "max_tokens": self.max_tokens_for(model),
            "temperature": self.temperature_for(model),
            "stream": true,
        });
        if let Some(tools) = tools {
            body["tools"] = json!(tools);
        }
        if let Some(tool_choice) = tool_choice {
            body["tool_choice"] = tool_choice.clone();
        }
        apply_thinking_mode(&mut body, thinking_mode);

        if tools.is_some_and(|tools| !tools.is_empty()) && !self.api_type.supports_streaming_tools()
        {
            return Err(crate::AppError::Unsupported("Native API tool calls use the complete-message planner to preserve provider signatures".into()));
        }
        let resp = self.send_chat(body, "Streaming chat").await?;

        let source = Box::pin(resp.bytes_stream());
        let stream = stream::unfold(
            (
                source,
                Decoder::new(self.api_type),
                VecDeque::<Result<ChatStreamEvent>>::new(),
                false,
            ),
            |(mut source, mut decoder, mut ready, mut terminal)| async move {
                loop {
                    if let Some(item) = ready.pop_front() {
                        return Some((item, (source, decoder, ready, terminal)));
                    }
                    if terminal {
                        return None;
                    }

                    match source.next().await {
                        Some(Ok(bytes)) => match decoder.push(&bytes) {
                            Ok(tokens) => {
                                ready.extend(tokens.into_iter().map(Ok));
                                terminal = decoder.is_done();
                            }
                            Err(error) => {
                                terminal = true;
                                return Some((Err(error), (source, decoder, ready, terminal)));
                            }
                        },
                        Some(Err(error)) => {
                            terminal = true;
                            let error =
                                crate::AppError::Api(format!("Stream connection error: {error}"));
                            return Some((Err(error), (source, decoder, ready, terminal)));
                        }
                        None => {
                            terminal = true;
                            match decoder.finish() {
                                Ok(tokens) => ready.extend(tokens.into_iter().map(Ok)),
                                Err(error) => {
                                    return Some((Err(error), (source, decoder, ready, terminal)));
                                }
                            }
                        }
                    }
                }
            },
        );

        Ok(Box::pin(stream))
    }

    // ── Vision chat ────────────────────────────────────────────

    pub async fn chat_vision(
        &self,
        model: &str,
        system_prompt: &str,
        user_text: &str,
        image_paths: &[String],
    ) -> Result<String> {
        let mut content: Vec<Value> = vec![json!({"type": "text", "text": user_text})];
        for path in image_paths {
            let mime = mime_from_path(path);
            let data = encode_image(path)?;
            content.push(json!({
                "type": "image_url",
                "image_url": {
                    "url": format!("data:image/{};base64,{}", mime, data)
                }
            }));
        }

        let body = json!({
            "model": model,
            "messages": [
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": content}
            ],
            "max_tokens": self.max_tokens_for(model),
            "temperature": self.temperature_for(model),
        });

        let resp = self.send_chat(body, "Vision").await?;
        let data = protocol::response(self.api_type, resp.json().await?)?;
        Ok(extract_text(&data))
    }

    // ── Embeddings ─────────────────────────────────────────────

    pub async fn embeddings(&self, model: &str, input: &str) -> Result<Vec<f32>> {
        if matches!(
            self.api_type,
            ProviderApiType::Gemini | ProviderApiType::Ollama | ProviderApiType::Anthropic
        ) {
            return Ok(self.embeddings_batch(model, &[input]).await?.remove(0));
        }
        let (endpoint, mut body) =
            protocol::embeddings_request(self.api_type, &self.base_url, model, &[input])?;
        // Preserve the scalar request shape used by existing compatible services.
        body["input"] = json!(input);
        let response = protocol::authenticate(
            self.api_type,
            self.request_for_model(endpoint, model),
            &self.api_key,
        )
        .json(&body)
        .send()
        .await?;
        let response = self
            .response_or_provider_error(response, "Embeddings")
            .await?;
        Ok(parse_embeddings_batch_response(&response.json().await?, 1)?.remove(0))
    }

    /// Embed inputs using the selected API, retaining strict ordering checks.
    pub async fn embeddings_batch(&self, model: &str, inputs: &[&str]) -> Result<Vec<Vec<f32>>> {
        if inputs.is_empty() {
            return Ok(Vec::new());
        }
        let (endpoint, body) =
            protocol::embeddings_request(self.api_type, &self.base_url, model, inputs)?;
        let response = protocol::authenticate(
            self.api_type,
            self.request_for_model(endpoint, model),
            &self.api_key,
        )
        .json(&body)
        .send()
        .await?;
        let response = self
            .response_or_provider_error(response, "Embeddings")
            .await?;
        let data = protocol::embeddings_response(self.api_type, response.json().await?)?;
        parse_embeddings_batch_response(&data, inputs.len())
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }
    pub fn api_key(&self) -> &str {
        &self.api_key
    }
    pub fn temperature(&self) -> f64 {
        self.temperature
    }
}

// ── Helpers ─────────────────────────────────────────────────────

fn apply_thinking_mode(body: &mut Value, thinking_mode: Option<&str>) {
    if let Some(mode @ ("enabled" | "disabled")) = thinking_mode {
        body["thinking"] = json!({ "type": mode });
    }
}

fn parse_embeddings_batch_response(data: &Value, expected_len: usize) -> Result<Vec<Vec<f32>>> {
    let items = data["data"].as_array().ok_or_else(|| {
        crate::AppError::Api("Batch embeddings response has no data array".into())
    })?;
    if items.len() != expected_len {
        return Err(crate::AppError::Api(format!(
            "Batch embeddings response count mismatch: expected {expected_len}, got {}",
            items.len()
        )));
    }

    let mut ordered: Vec<Option<Vec<f32>>> = vec![None; expected_len];
    for (position, item) in items.iter().enumerate() {
        let index = match item["index"].as_u64() {
            Some(raw) => usize::try_from(raw).map_err(|_| {
                crate::AppError::Api(format!(
                    "Batch embeddings response index {raw} does not fit this platform"
                ))
            })?,
            None => position,
        };
        if index >= expected_len {
            return Err(crate::AppError::Api(format!(
                "Batch embeddings response index {index} is outside 0..{expected_len}"
            )));
        }

        let values = item["embedding"].as_array().ok_or_else(|| {
            crate::AppError::Api(format!(
                "Batch embeddings response item {position} has no embedding array"
            ))
        })?;
        if values.is_empty() {
            return Err(crate::AppError::Api(format!(
                "Batch embeddings response item {position} has an empty embedding"
            )));
        }
        let mut embedding = Vec::with_capacity(values.len());
        for value in values {
            let component = value.as_f64().ok_or_else(|| {
                crate::AppError::Api(format!(
                    "Batch embeddings response item {position} contains a non-numeric component"
                ))
            })? as f32;
            if !component.is_finite() {
                return Err(crate::AppError::Api(format!(
                    "Batch embeddings response item {position} contains a non-finite component"
                )));
            }
            embedding.push(component);
        }

        if ordered[index].replace(embedding).is_some() {
            return Err(crate::AppError::Api(format!(
                "Batch embeddings response contains duplicate index {index}"
            )));
        }
    }

    ordered
        .into_iter()
        .enumerate()
        .map(|(index, embedding)| {
            embedding.ok_or_else(|| {
                crate::AppError::Api(format!(
                    "Batch embeddings response is missing index {index}"
                ))
            })
        })
        .collect()
}

fn extract_text(data: &Value) -> String {
    if let Some(content) = data["choices"][0]["message"]["content"].as_str() {
        return content.trim().to_string();
    }
    if let Some(content) = data["choices"][0]["message"]["content"].as_array() {
        return content
            .iter()
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("");
    }
    if data["choices"].as_array().map_or(true, |a| a.is_empty()) {
        return "[empty response]".to_string();
    }
    "[no final answer returned]".to_string()
}

fn mime_from_path(path: &str) -> &str {
    let lower = path.to_lowercase();
    if lower.ends_with(".png") {
        "png"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "jpeg"
    } else if lower.ends_with(".gif") {
        "gif"
    } else if lower.ends_with(".webp") {
        "webp"
    } else if lower.ends_with(".bmp") {
        "bmp"
    } else {
        "png"
    }
}

fn encode_image(path: &str) -> Result<String> {
    let data = std::fs::read(path)?;
    Ok(base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        &data,
    ))
}

#[cfg(test)]
mod tests {
    use super::{apply_thinking_mode, parse_embeddings_batch_response, OpenAiCompatClient};
    use futures::StreamExt;
    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn spawn_capture_server(
        status: &str,
        content_type: &str,
        response_body: &str,
    ) -> (String, tokio::task::JoinHandle<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock server");
        let address = listener.local_addr().expect("mock server address");
        let status = status.to_string();
        let content_type = content_type.to_string();
        let response_body = response_body.to_string();
        let task = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("accept request");
            let mut request = Vec::new();
            let mut chunk = [0_u8; 4096];
            loop {
                let read = socket.read(&mut chunk).await.expect("read request");
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&chunk[..read]);
                let Some(header_end) = request.windows(4).position(|window| window == b"\r\n\r\n")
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
                    break;
                }
            }

            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response_body}",
                response_body.len()
            );
            socket
                .write_all(response.as_bytes())
                .await
                .expect("write response");
            String::from_utf8(request).expect("request must be UTF-8")
        });
        (format!("http://{address}"), task)
    }

    async fn spawn_chunked_stream_server(
        response_chunks: Vec<Vec<u8>>,
    ) -> (String, tokio::task::JoinHandle<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind chunked mock server");
        let address = listener.local_addr().expect("chunked mock server address");
        let task = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("accept request");
            let mut request = Vec::new();
            let mut buffer = [0_u8; 4096];
            loop {
                let read = socket.read(&mut buffer).await.expect("read request");
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..read]);
                if request.windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }

            socket
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
                )
                .await
                .expect("write chunked response headers");
            for chunk in response_chunks {
                socket
                    .write_all(format!("{:X}\r\n", chunk.len()).as_bytes())
                    .await
                    .expect("write chunk length");
                socket
                    .write_all(&chunk)
                    .await
                    .expect("write response chunk");
                socket
                    .write_all(b"\r\n")
                    .await
                    .expect("finish response chunk");
                socket.flush().await.expect("flush response chunk");
                tokio::task::yield_now().await;
            }
            socket
                .write_all(b"0\r\n\r\n")
                .await
                .expect("finish chunked response");
            String::from_utf8(request).expect("request must be UTF-8")
        });
        (format!("http://{address}"), task)
    }

    fn captured_json_body(request: &str) -> serde_json::Value {
        let (_, body) = request
            .split_once("\r\n\r\n")
            .expect("captured request must contain a body");
        serde_json::from_str(body).expect("captured request body must be JSON")
    }

    #[tokio::test]
    async fn vision_request_uses_image_url_and_preserves_sanitized_provider_error() {
        let provider_error =
            r#"{"error":{"message":"model does not support image input"},"echo":"secret-key"}"#;
        let (url, server) =
            spawn_capture_server("400 Bad Request", "application/json", provider_error).await;
        let client = OpenAiCompatClient::new(url, "secret-key".into(), 5, 128, 0.2);
        let image_path =
            std::env::temp_dir().join(format!("elaina_vision_request_{}.png", std::process::id()));
        std::fs::write(&image_path, [0x89, b'P', b'N', b'G']).expect("write image fixture");

        let error = client
            .chat_vision(
                "qwen3.7-max-2026-06-08",
                "system",
                "describe",
                &[image_path.to_string_lossy().to_string()],
            )
            .await
            .unwrap_err();
        let message = error.to_string();
        assert!(message.contains("400 Bad Request"));
        assert!(message.contains("does not support image input"));
        assert!(!message.contains("secret-key"));

        let request = server.await.expect("vision server");
        let body = captured_json_body(&request);
        assert_eq!(body["model"], "qwen3.7-max-2026-06-08");
        assert!(body["messages"][1]["content"][1]["image_url"]["url"]
            .as_str()
            .expect("image data URL")
            .starts_with("data:image/png;base64,"));
        let _ = std::fs::remove_file(image_path);
    }

    #[tokio::test]
    async fn production_stream_preserves_byte_sized_http_chunks() {
        let payload = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"中文流\"}}]}\n\n",
            "data: [DONE]\n\n"
        )
        .as_bytes();
        let response_chunks = payload.iter().map(|byte| vec![*byte]).collect();
        let (url, server) = spawn_chunked_stream_server(response_chunks).await;
        let client = OpenAiCompatClient::new(url, "key".into(), 5, 128, 0.2);

        let tokens = client
            .chat_agent_stream("model", "system", &[])
            .await
            .expect("stream request")
            .collect::<Vec<_>>()
            .await;

        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].as_ref().expect("stream token"), "中文流");
        server.await.expect("chunked server");
    }

    #[test]
    fn batch_embeddings_are_reordered_by_response_index() {
        let response = json!({
            "data": [
                {"index": 1, "embedding": [2.0, 2.5]},
                {"index": 0, "embedding": [1.0, 1.5]}
            ]
        });

        let parsed = parse_embeddings_batch_response(&response, 2).expect("valid response");
        assert_eq!(parsed, vec![vec![1.0, 1.5], vec![2.0, 2.5]]);
    }

    #[test]
    fn batch_embeddings_reject_count_mismatch() {
        let response = json!({
            "data": [{"index": 0, "embedding": [1.0]}]
        });

        let error = parse_embeddings_batch_response(&response, 2).unwrap_err();
        assert!(error.to_string().contains("count mismatch"));
    }

    #[test]
    fn batch_embeddings_reject_duplicate_indices() {
        let response = json!({
            "data": [
                {"index": 0, "embedding": [1.0]},
                {"index": 0, "embedding": [2.0]}
            ]
        });

        let error = parse_embeddings_batch_response(&response, 2).unwrap_err();
        assert!(error.to_string().contains("duplicate index"));
    }

    #[test]
    fn batch_embeddings_reject_malformed_vectors() {
        let response = json!({
            "data": [{"index": 0, "embedding": [1.0, "bad"]}]
        });

        let error = parse_embeddings_batch_response(&response, 1).unwrap_err();
        assert!(error.to_string().contains("non-numeric"));
    }

    #[test]
    fn thinking_mode_is_emitted_only_when_explicit_and_valid() {
        let mut absent = json!({"model": "example"});
        apply_thinking_mode(&mut absent, None);
        assert!(absent.get("thinking").is_none());

        let mut disabled = json!({"model": "example"});
        apply_thinking_mode(&mut disabled, Some("disabled"));
        assert_eq!(disabled["thinking"], json!({"type": "disabled"}));

        let mut enabled = json!({"model": "example"});
        apply_thinking_mode(&mut enabled, Some("enabled"));
        assert_eq!(enabled["thinking"], json!({"type": "enabled"}));

        let mut invalid = json!({"model": "example"});
        apply_thinking_mode(&mut invalid, Some("fast"));
        assert!(invalid.get("thinking").is_none());
    }

    #[tokio::test]
    async fn explicit_thinking_mode_reaches_chat_agent_and_stream_request_bodies() {
        let chat_response = r#"{"choices":[{"message":{"content":"ok"}}]}"#;
        let (chat_url, chat_server) =
            spawn_capture_server("200 OK", "application/json", chat_response).await;
        let chat_client = OpenAiCompatClient::new(chat_url, "key".into(), 5, 128, 0.2);
        chat_client
            .chat_with_thinking("model", "system", "user", Some("disabled"))
            .await
            .expect("chat request");
        let chat_body = captured_json_body(&chat_server.await.expect("chat server"));
        assert_eq!(chat_body["thinking"], json!({"type": "disabled"}));

        let (agent_url, agent_server) =
            spawn_capture_server("200 OK", "application/json", chat_response).await;
        let agent_client = OpenAiCompatClient::new(agent_url, "key".into(), 5, 128, 0.2);
        agent_client
            .chat_agent_with_tool_choice_and_thinking(
                "model",
                "system",
                &[json!({"role": "user", "content": "hello"})],
                None,
                None,
                None,
                Some("enabled"),
            )
            .await
            .expect("agent request");
        let agent_body = captured_json_body(&agent_server.await.expect("agent server"));
        assert_eq!(agent_body["thinking"], json!({"type": "enabled"}));

        let stream_response =
            "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n";
        let (stream_url, stream_server) =
            spawn_capture_server("200 OK", "text/event-stream", stream_response).await;
        let stream_client = OpenAiCompatClient::new(stream_url, "key".into(), 5, 128, 0.2);
        let tokens = stream_client
            .chat_agent_stream_with_thinking(
                "model",
                "system",
                &[json!({"role": "user", "content": "hello"})],
                Some("disabled"),
            )
            .await
            .expect("stream request")
            .collect::<Vec<_>>()
            .await;
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].as_ref().expect("stream token"), "ok");
        let stream_body = captured_json_body(&stream_server.await.expect("stream server"));
        assert_eq!(stream_body["thinking"], json!({"type": "disabled"}));
    }

    #[tokio::test]
    async fn streaming_http_error_is_rejected_before_sse_parsing() {
        let (url, server) =
            spawn_capture_server("400 Bad Request", "application/json", r#"{"error":"bad"}"#).await;
        let client = OpenAiCompatClient::new(url, "key".into(), 5, 128, 0.2);
        let error = client
            .chat_agent_stream_with_thinking("model", "system", &[], Some("disabled"))
            .await
            .err()
            .expect("HTTP 400 must fail before returning a stream");
        server.await.expect("error server");
        assert!(error.to_string().contains("400"));
    }
}
