use std::{collections::VecDeque, pin::Pin, sync::{OnceLock, RwLock}};

use futures::{stream, Stream, StreamExt};
use reqwest::Client as HttpClient;
use serde_json::{json, Value};

const PRE_SEND_CONNECT_RETRY_DELAYS_MS: &[u64] = &[250, 600, 1200];

fn build_shared_http_client() -> HttpClient {
    HttpClient::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(20))
        .pool_idle_timeout(std::time::Duration::from_secs(30))
        .tcp_keepalive(std::time::Duration::from_secs(30))
        .build()
        .expect("Failed to build shared HTTP client")
}

fn build_rustls_http_client() -> HttpClient {
    HttpClient::builder()
        .use_rustls_tls()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(20))
        .pool_idle_timeout(std::time::Duration::from_secs(30))
        .tcp_keepalive(std::time::Duration::from_secs(30))
        .build()
        .expect("Failed to build rustls fallback HTTP client")
}

fn shared_http_client_cell() -> &'static RwLock<HttpClient> {
    static CLIENT: OnceLock<RwLock<HttpClient>> = OnceLock::new();
    CLIENT.get_or_init(|| RwLock::new(build_shared_http_client()))
}

fn rustls_http_client_cell() -> &'static RwLock<HttpClient> {
    static CLIENT: OnceLock<RwLock<HttpClient>> = OnceLock::new();
    CLIENT.get_or_init(|| RwLock::new(build_rustls_http_client()))
}

fn shared_http_client() -> HttpClient {
    shared_http_client_cell()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

fn shared_rustls_http_client() -> HttpClient {
    rustls_http_client_cell()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Rebuild the shared process-wide HTTP client to drop stale TCP/TLS/HTTP2 pools and re-read
/// live OS system-proxy / TUN settings after an IP or proxy switch.
pub(crate) fn refresh_shared_http_client() -> HttpClient {
    let fresh = build_shared_http_client();
    let mut guard = shared_http_client_cell()
        .write()
        .unwrap_or_else(|e| e.into_inner());
    *guard = fresh.clone();
    fresh
}

fn refresh_rustls_http_client() -> HttpClient {
    let fresh = build_rustls_http_client();
    let mut guard = rustls_http_client_cell()
        .write()
        .unwrap_or_else(|e| e.into_inner());
    *guard = fresh.clone();
    fresh
}

/// Adaptive pre-send retry client ladder:
/// - Retry #1 (250ms): refreshed default client (drops stale sockets, preserves OS root CAs).
/// - Retry #2 (600ms): shared `rustls` client (bypasses Windows Schannel handshake EOF quirks).
/// - Retry #3 (1200ms): freshly rebuilt `rustls` client (recovers after brief proxy/TUN flaps).
fn next_pre_send_retry_client(connect_attempt: usize) -> (HttpClient, &'static str) {
    match connect_attempt {
        0 => (refresh_shared_http_client(), "default-refreshed"),
        1 => (shared_rustls_http_client(), "rustls"),
        _ => (refresh_rustls_http_client(), "rustls-refreshed"),
    }
}

fn is_transient_pre_send_connect_message(formatted_lower: &str) -> bool {
    formatted_lower.contains("unexpected eof during handshake")
        || formatted_lower.contains("during handshake")
        || formatted_lower.contains("connection refused")
        || formatted_lower.contains("connection reset")
        || formatted_lower.contains("broken pipe")
        || formatted_lower.contains("proxy")
        || formatted_lower.contains("tunnel")
        || formatted_lower.contains("tls")
        || formatted_lower.contains("handshake")
}

/// Strictly identifies pre-send connection / TLS handshake errors where NO HTTP request body
/// has been transmitted to the upstream API (0 billing, 0 duplicate generation).
fn is_transient_pre_send_connect_error(err: &reqwest::Error) -> bool {
    if err.is_connect() {
        return true;
    }
    if err.status().is_none() && !err.is_timeout() && !err.is_body() && !err.is_decode() {
        let formatted = crate::format_reqwest_error(err).to_ascii_lowercase();
        if is_transient_pre_send_connect_message(&formatted) {
            return true;
        }
    }
    false
}

use crate::infra::providers::openai_stream::ChatStreamEvent;
use crate::Result;

pub(crate) mod protocol;
mod request_budget;
use crate::infra::loader::config::{
    ApiKeyRotationStrategy, ModelRequestParameters, ProviderApiType,
};
use super::key_pool;
use protocol::streaming::Decoder;

fn is_false_bool(v: &bool) -> bool {
    !*v
}

/// Optional provider-level request overrides injected by Theater presets (e.g. SPreset
/// `FinalRequestProcessing` / `ToolBindings`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterRequestExtras {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_choice: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_config: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_format: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json_schema: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    /// True when SPreset explicitly deleted `request.reasoning_effort` or set it to null/empty,
    /// preventing `apply_sampling_params` from re-injecting `preset.sampling.reasoning_effort`.
    #[serde(default, skip_serializing_if = "is_false_bool")]
    pub reasoning_effort_cleared: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stop: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frequency_penalty: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence_penalty: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repetition_penalty: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_p: Option<f64>,
}

/// Non-streaming multi-turn completion reply preserving reasoning, tool calls & native usage metadata.
#[derive(Debug, Clone)]
pub struct OneShotChatReply {
    pub content: String,
    pub reasoning: Option<String>,
    pub usage: Option<Value>,
    pub tool_calls: Vec<Value>,
}

/// Shared model client; native wire formats are translated at the HTTP boundary.
#[derive(Clone)]
pub struct OpenAiCompatClient {
    default_timeout_seconds: u32,
    api_type: ProviderApiType,
    model_parameters: std::collections::HashMap<String, ModelRequestParameters>,
    base_url: String,
    api_key: String,
    api_keys: Vec<String>,
    api_key_strategy: ApiKeyRotationStrategy,
    auto_prune_exhausted_keys: bool,
    max_tokens: u32,
    temperature: f64,
    context_window_tokens: Option<u32>,
    reserved_output_tokens: u32,
    pre_budgeted_messages: Option<bool>,
}

impl OpenAiCompatClient {
    pub fn new(
        base_url: String,
        api_key: String,
        timeout_seconds: u32,
        max_tokens: u32,
        temperature: f64,
    ) -> Self {
        Self {
            default_timeout_seconds: timeout_seconds,
            api_type: ProviderApiType::default(),
            model_parameters: Default::default(),
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key: api_key.trim().to_string(),
            api_keys: Vec::new(),
            api_key_strategy: ApiKeyRotationStrategy::Failover,
            auto_prune_exhausted_keys: false,
            max_tokens,
            temperature,
            context_window_tokens: None,
            reserved_output_tokens: 0,
            pre_budgeted_messages: None,
        }
    }

    pub fn with_api_keys(
        mut self,
        api_keys: Vec<String>,
        strategy: ApiKeyRotationStrategy,
    ) -> Self {
        self.api_keys = api_keys;
        self.api_key_strategy = strategy;
        self
    }

    pub fn with_auto_prune_exhausted_keys(mut self, enabled: bool) -> Self {
        self.auto_prune_exhausted_keys = enabled;
        self
    }

    fn effective_keys(&self) -> Vec<String> {
        key_pool::normalize_key_pool(&self.api_key, &self.api_keys)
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

    fn timeout_seconds_for(&self, model: &str) -> u64 {
        u64::from(
            self.model_parameters
                .get(model)
                .and_then(|p| p.timeout_seconds)
                .unwrap_or(self.default_timeout_seconds)
                .max(1),
        )
    }

    fn request_for_model_with_client(
        &self,
        http_client: &HttpClient,
        endpoint: String,
        model: &str,
    ) -> reqwest::RequestBuilder {
        let timeout_secs = self.timeout_seconds_for(model);
        http_client
            .post(endpoint)
            .timeout(std::time::Duration::from_secs(timeout_secs))
    }

    fn request_for_streaming_model_with_client(
        &self,
        http_client: &HttpClient,
        endpoint: String,
        model: &str,
        header_timeout_secs: u64,
    ) -> reqwest::RequestBuilder {
        // Streaming responses enforce per-phase header + chunk-idle timeouts via tokio::time::timeout;
        // keep a generous outer socket cap so healthy long-form RP streams are not aborted mid-reply
        // even after a long thinking/prefill header wait.
        let total_cap_secs = self
            .timeout_seconds_for(model)
            .saturating_mul(6)
            .max(header_timeout_secs.saturating_add(300));
        http_client
            .post(endpoint)
            .timeout(std::time::Duration::from_secs(total_cap_secs))
    }

    pub fn with_api_type(mut self, api_type: ProviderApiType) -> Self {
        self.api_type = api_type;
        self
    }

    pub fn api_type(&self) -> ProviderApiType {
        self.api_type
    }

    async fn send_chat(&self, body: Value, operation: &str) -> Result<reqwest::Response> {
        let pre_budgeted = self.pre_budgeted_messages.unwrap_or(false);
        self.send_chat_with_budget_mode(body, operation, pre_budgeted)
            .await
    }

    async fn send_chat_with_budget_mode(
        &self,
        body: Value,
        operation: &str,
        pre_budgeted: bool,
    ) -> Result<reqwest::Response> {
        self.send_chat_with_header_timeout_override(body, operation, pre_budgeted, None)
            .await
    }

    async fn send_chat_with_header_timeout_override(
        &self,
        body: Value,
        operation: &str,
        pre_budgeted: bool,
        header_timeout_override: Option<std::time::Duration>,
    ) -> Result<reqwest::Response> {
        let body = self.prepare_chat_body(body, pre_budgeted).await?;
        let model = body["model"].as_str().unwrap_or_default().to_string();
        let streaming = body["stream"] == true;
        let (endpoint, body) = protocol::request(self.api_type, &self.base_url, &body)?;
        let timeout_secs = self.timeout_seconds_for(&model);
        let header_timeout = header_timeout_override.unwrap_or_else(|| {
            std::time::Duration::from_secs(streaming_header_timeout_secs(
                timeout_secs,
                operation,
                pre_budgeted,
            ))
        });
        let header_timeout_secs = header_timeout.as_secs();
        let pool = self.effective_keys();
        let candidates = key_pool::ordered_candidates(&self.base_url, &pool, self.api_key_strategy);
        let total = candidates.len();
        let mut last_err: Option<crate::AppError> = None;

        let mut http_client = shared_http_client();

        for (attempt_idx, (slot, candidate_key)) in candidates.into_iter().enumerate() {
            let has_next = attempt_idx + 1 < total;
            let mut resolved_secret: Option<String> = None;
            let mut send_result: Option<Result<reqwest::Response>> = None;

            for connect_attempt in 0..=PRE_SEND_CONNECT_RETRY_DELAYS_MS.len() {
                let builder = if streaming {
                    self.request_for_streaming_model_with_client(
                        &http_client,
                        endpoint.clone(),
                        &model,
                        header_timeout_secs,
                    )
                } else {
                    self.request_for_model_with_client(&http_client, endpoint.clone(), &model)
                };
                let (authed, secret) = match protocol::apply_auth(
                    &http_client,
                    self.api_type,
                    builder,
                    &candidate_key,
                )
                .await
                {
                    Ok(pair) => pair,
                    Err(err) => {
                        key_pool::mark_key_failed(&self.base_url, &candidate_key, None);
                        if has_next {
                            tracing::warn!(
                                slot,
                                total,
                                "{operation} auth failed for key #{slot}/{total}, rotating to next key"
                            );
                            last_err = Some(err);
                            send_result = None;
                            break;
                        }
                        return Err(err);
                    }
                };
                resolved_secret = secret;
                let req = authed.json(&body);
                let raw_result = if streaming {
                    match tokio::time::timeout(header_timeout, req.send()).await {
                        Ok(res) => res,
                        Err(_) => {
                            send_result = Some(Err(crate::AppError::Api(format!(
                                "[timeout] {operation} timed out waiting for response headers after {header_timeout_secs}s ({endpoint})"
                            ))));
                            break;
                        }
                    }
                } else {
                    req.send().await
                };
                match raw_result {
                    Ok(resp) => {
                        send_result = Some(Ok(resp));
                        break;
                    }
                    Err(req_err) => {
                        if is_transient_pre_send_connect_error(&req_err)
                            && connect_attempt < PRE_SEND_CONNECT_RETRY_DELAYS_MS.len()
                        {
                            let delay_ms = PRE_SEND_CONNECT_RETRY_DELAYS_MS[connect_attempt];
                            let (next_client, tls_backend) =
                                next_pre_send_retry_client(connect_attempt);
                            tracing::warn!(
                                slot,
                                connect_attempt = connect_attempt + 1,
                                delay_ms,
                                tls_backend,
                                error = %crate::format_reqwest_error(&req_err),
                                "{operation} pre-send connect/TLS handshake error ({endpoint}); switching HTTP client and retrying"
                            );
                            http_client = next_client;
                            tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                            continue;
                        }
                        send_result = Some(Err(crate::AppError::from(req_err)));
                        break;
                    }
                }
            }

            let Some(attempt_result) = send_result else {
                continue;
            };
            let response = match attempt_result {
                Ok(resp) => resp,
                Err(err) => {
                    key_pool::mark_key_failed(&self.base_url, &candidate_key, Some(504));
                    if has_next {
                        tracing::warn!(
                            slot,
                            total,
                            error = %err,
                            "{operation} transport/timeout error on key #{slot}/{total}, rotating to next key"
                        );
                        last_err = Some(err);
                        continue;
                    }
                    return Err(err);
                }
            };

            let status = response.status();
            if status.is_success() {
                key_pool::mark_key_succeeded(&self.base_url, &candidate_key);
                return Ok(response);
            }

            let err = self
                .response_or_provider_error(response, operation, &pool, resolved_secret.as_deref())
                .await
                .unwrap_err();
            if self.auto_prune_exhausted_keys {
                let err_text = err.to_string();
                if key_pool::is_quota_exhausted_error(Some(status.as_u16()), &err_text) {
                    let (strikes, pruned) = key_pool::record_quota_exhausted_strike(
                        &self.base_url,
                        &candidate_key,
                        key_pool::DEFAULT_EXHAUSTED_KEY_PRUNE_THRESHOLD,
                        &err_text,
                    );
                    if pruned {
                        tracing::warn!(
                            slot,
                            total,
                            strikes,
                            "{operation} key #{slot}/{total} reached quota exhaustion threshold; pruned from pool"
                        );
                    }
                }
            }
            if key_pool::is_key_failover_status(status, true) {
                key_pool::mark_key_failed(&self.base_url, &candidate_key, Some(status.as_u16()));
                if has_next {
                    tracing::warn!(
                        slot,
                        total,
                        status = status.as_u16(),
                        "{operation} key #{slot}/{total} returned HTTP {}, rotating to next key",
                        status.as_u16()
                    );
                    last_err = Some(err);
                    continue;
                }
            }
            return Err(err);
        }

        Err(last_err.unwrap_or_else(|| {
            crate::AppError::Api(format!("{operation} failed across all configured API keys"))
        }))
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

    /// Mark messages sent through this client as pre-budgeted by the caller (e.g. Theater
    /// `prompt_assembler`) so `request_budget` validates payload size, tool links, and media
    /// without silently pruning history or pre-history anchor turns.
    pub fn with_pre_budgeted_messages(mut self, pre_budgeted: bool) -> Self {
        self.pre_budgeted_messages = Some(pre_budgeted);
        self
    }

    async fn prepare_chat_body(&self, mut body: Value, pre_budgeted: bool) -> Result<Value> {
        static COUNTING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
        let permit = COUNTING
            .acquire()
            .await
            .map_err(|error| crate::AppError::Other(error.to_string()))?;
        let context = self.context_window_tokens;
        let reserved = self.reserved_output_tokens;
        let options = request_budget::BudgetOptions { pre_budgeted };
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let report = request_budget::enforce_with_options(&mut body, context, reserved, options)?;
            tracing::debug!(
                input_tokens = report.input,
                reserved_output_tokens = report.output,
                removed_messages = report.removed,
                counting = report.counting,
                context_window_tokens = ?context,
                pre_budgeted,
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
        pool_keys: &[String],
        extra_secret: Option<&str>,
    ) -> Result<reqwest::Response> {
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }

        let body = response.text().await.unwrap_or_default();
        let redacted = key_pool::redact_pool_secrets(&body, pool_keys, extra_secret);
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

    // ── Non-streaming multi-turn one-shot chat ────────────────

    pub async fn chat_raw_messages_once(
        &self,
        model: &str,
        full_messages: &[Value],
        sampling: Option<&crate::domain::stage::SamplingParams>,
        thinking_mode: Option<&str>,
    ) -> Result<OneShotChatReply> {
        self.chat_raw_messages_once_with_extras(model, full_messages, sampling, thinking_mode, None)
            .await
    }

    pub async fn chat_raw_messages_once_with_extras(
        &self,
        model: &str,
        full_messages: &[Value],
        sampling: Option<&crate::domain::stage::SamplingParams>,
        thinking_mode: Option<&str>,
        extras: Option<&TheaterRequestExtras>,
    ) -> Result<OneShotChatReply> {
        let max_tokens = sampling
            .and_then(|s| s.max_tokens)
            .unwrap_or_else(|| self.max_tokens_for(model));
        let temperature = sampling
            .and_then(|s| s.temperature)
            .map(|v| v as f64)
            .unwrap_or_else(|| self.temperature_for(model));

        let mut body = json!({
            "model": model,
            "messages": full_messages,
            "max_tokens": max_tokens,
            "temperature": temperature,
            "stream": false,
        });
        if let Some(s) = sampling {
            apply_sampling_params(&mut body, s);
        }
        let effective_thinking = sampling
            .and_then(|s| s.thinking_mode.as_deref())
            .filter(|s| !s.trim().is_empty())
            .or(thinking_mode);
        apply_thinking_mode(&mut body, effective_thinking);
        if let Some(ex) = extras {
            apply_theater_request_extras(&mut body, ex);
        }

        let pre_budgeted = self.pre_budgeted_messages.unwrap_or(true);
        let resp = self
            .send_chat_with_budget_mode(body, "One-shot theater chat", pre_budgeted)
            .await?;
        let data = protocol::response(self.api_type, resp.json().await?)?;
        let content = extract_text(&data);
        let reasoning = data["choices"][0]["message"]["reasoning_content"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                data["choices"][0]["message"]["reasoning"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .map(ToOwned::to_owned);
        let usage = if data["usage"].is_object() {
            Some(data["usage"].clone())
        } else {
            None
        };
        let tool_calls = data["choices"][0]["message"]["tool_calls"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        Ok(OneShotChatReply {
            content,
            reasoning,
            usage,
            tool_calls,
        })
    }

    // ── Streaming chat ─────────────────────────────────────────

    pub async fn chat_raw_messages_event_stream(
        &self,
        model: &str,
        full_messages: &[Value],
        sampling: Option<&crate::domain::stage::SamplingParams>,
        thinking_mode: Option<&str>,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<ChatStreamEvent>> + Send>>> {
        self.chat_raw_messages_event_stream_with_extras(
            model,
            full_messages,
            sampling,
            thinking_mode,
            None,
        )
        .await
    }

    pub async fn chat_raw_messages_event_stream_with_extras(
        &self,
        model: &str,
        full_messages: &[Value],
        sampling: Option<&crate::domain::stage::SamplingParams>,
        thinking_mode: Option<&str>,
        extras: Option<&TheaterRequestExtras>,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<ChatStreamEvent>> + Send>>> {
        let max_tokens = sampling
            .and_then(|s| s.max_tokens)
            .unwrap_or_else(|| self.max_tokens_for(model));
        let temperature = sampling
            .and_then(|s| s.temperature)
            .map(|v| v as f64)
            .unwrap_or_else(|| self.temperature_for(model));

        let mut body = json!({
            "model": model,
            "messages": full_messages,
            "max_tokens": max_tokens,
            "temperature": temperature,
            "stream": true,
        });
        let want_stream_usage = sampling
            .and_then(|s| s.include_stream_usage)
            .unwrap_or(true);
        let added_stream_options = want_stream_usage
            && matches!(
                self.api_type,
                ProviderApiType::OpenaiChat | ProviderApiType::AzureOpenai
            );
        if added_stream_options {
            body["stream_options"] = json!({ "include_usage": true });
        }
        if let Some(s) = sampling {
            apply_sampling_params(&mut body, s);
        }
        let effective_thinking = sampling
            .and_then(|s| s.thinking_mode.as_deref())
            .filter(|s| !s.trim().is_empty())
            .or(thinking_mode);
        apply_thinking_mode(&mut body, effective_thinking);
        if let Some(ex) = extras {
            apply_theater_request_extras(&mut body, ex);
        }

        let pre_budgeted = self.pre_budgeted_messages.unwrap_or(true);
        let resp = match self
            .send_chat_with_budget_mode(body.clone(), "Streaming theater chat", pre_budgeted)
            .await
        {
            Ok(r) => r,
            Err(err) if added_stream_options || body.get("tool_choice").is_some_and(|v| v != "auto") => {
                let err_lower = err.to_string().to_ascii_lowercase();
                let mut fallback_body = body;
                let mut changed = false;
                if added_stream_options && is_stream_options_fallback_error(&err_lower) {
                    if let Some(obj) = fallback_body.as_object_mut() {
                        obj.remove("stream_options");
                        changed = true;
                    }
                }
                if (err_lower.contains("http 400") || err_lower.contains("http 422"))
                    && err_lower.contains("tool_choice")
                    && fallback_body.get("tool_choice").is_some_and(|v| v != "auto")
                {
                    fallback_body["tool_choice"] = json!("auto");
                    changed = true;
                }
                if changed {
                    tracing::debug!("Retrying theater stream with compatibility fallback after error: {err}");
                    self.send_chat_with_budget_mode(
                        fallback_body,
                        "Streaming theater chat",
                        pre_budgeted,
                    )
                    .await?
                } else {
                    return Err(err);
                }
            }
            Err(err) => return Err(err),
        };
        let allow_tool_calls = extras
            .and_then(|ex| ex.tools.as_ref())
            .is_some_and(|t| !t.is_empty());
        let idle_timeout_secs = self.timeout_seconds_for(model).max(120);
        let source = Box::pin(resp.bytes_stream());
        let stream = stream::unfold(
            (
                source,
                Decoder::new_with_tools(self.api_type, allow_tool_calls),
                VecDeque::<Result<ChatStreamEvent>>::new(),
                false,
                idle_timeout_secs,
            ),
            |(mut source, mut decoder, mut ready, mut terminal, idle_timeout_secs)| async move {
                loop {
                    if let Some(item) = ready.pop_front() {
                        return Some((item, (source, decoder, ready, terminal, idle_timeout_secs)));
                    }
                    if terminal {
                        return None;
                    }
                    match tokio::time::timeout(
                        std::time::Duration::from_secs(idle_timeout_secs),
                        source.next(),
                    )
                    .await
                    {
                        Err(_) => {
                            terminal = true;
                            let error = crate::AppError::Api(format!(
                                "[timeout] Stream read timed out after {idle_timeout_secs}s without new data"
                            ));
                            return Some((
                                Err(error),
                                (source, decoder, ready, terminal, idle_timeout_secs),
                            ));
                        }
                        Ok(Some(Ok(bytes))) => match decoder.push(&bytes) {
                            Ok(tokens) => {
                                ready.extend(tokens.into_iter().map(Ok));
                                if let Some(err) = decoder.take_pending_error() {
                                    ready.push_back(Err(err));
                                    terminal = true;
                                } else {
                                    terminal = decoder.is_done();
                                }
                            }
                            Err(error) => {
                                terminal = true;
                                return Some((
                                    Err(error),
                                    (source, decoder, ready, terminal, idle_timeout_secs),
                                ));
                            }
                        },
                        Ok(Some(Err(error))) => {
                            terminal = true;
                            let error = crate::AppError::Api(format!(
                                "Stream connection error: {}",
                                crate::format_reqwest_error(&error)
                            ));
                            return Some((
                                Err(error),
                                (source, decoder, ready, terminal, idle_timeout_secs),
                            ));
                        }
                        Ok(None) => {
                            terminal = true;
                            match decoder.finish() {
                                Ok(tokens) => {
                                    ready.extend(tokens.into_iter().map(Ok));
                                    if let Some(err) = decoder.take_pending_error() {
                                        ready.push_back(Err(err));
                                    }
                                }
                                Err(error) => {
                                    return Some((
                                        Err(error),
                                        (source, decoder, ready, terminal, idle_timeout_secs),
                                    ));
                                }
                            }
                        }
                    }
                }
            },
        );
        Ok(Box::pin(stream))
    }

    pub async fn chat_raw_messages_stream(
        &self,
        model: &str,
        full_messages: &[Value],
        sampling: Option<&crate::domain::stage::SamplingParams>,
        thinking_mode: Option<&str>,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<String>> + Send>>> {
        let stream = self
            .chat_raw_messages_event_stream(model, full_messages, sampling, thinking_mode)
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

        let idle_timeout_secs = self.timeout_seconds_for(model).max(120);
        let source = Box::pin(resp.bytes_stream());
        let stream = stream::unfold(
            (
                source,
                Decoder::new(self.api_type),
                VecDeque::<Result<ChatStreamEvent>>::new(),
                false,
                idle_timeout_secs,
            ),
            |(mut source, mut decoder, mut ready, mut terminal, idle_timeout_secs)| async move {
                loop {
                    if let Some(item) = ready.pop_front() {
                        return Some((item, (source, decoder, ready, terminal, idle_timeout_secs)));
                    }
                    if terminal {
                        return None;
                    }

                    match tokio::time::timeout(
                        std::time::Duration::from_secs(idle_timeout_secs),
                        source.next(),
                    )
                    .await
                    {
                        Err(_) => {
                            terminal = true;
                            let error = crate::AppError::Api(format!(
                                "[timeout] Stream read timed out after {idle_timeout_secs}s without new data"
                            ));
                            return Some((
                                Err(error),
                                (source, decoder, ready, terminal, idle_timeout_secs),
                            ));
                        }
                        Ok(Some(Ok(bytes))) => match decoder.push(&bytes) {
                            Ok(tokens) => {
                                ready.extend(tokens.into_iter().map(Ok));
                                if let Some(err) = decoder.take_pending_error() {
                                    ready.push_back(Err(err));
                                    terminal = true;
                                } else {
                                    terminal = decoder.is_done();
                                }
                            }
                            Err(error) => {
                                terminal = true;
                                return Some((
                                    Err(error),
                                    (source, decoder, ready, terminal, idle_timeout_secs),
                                ));
                            }
                        },
                        Ok(Some(Err(error))) => {
                            terminal = true;
                            let error = crate::AppError::Api(format!(
                                "Stream connection error: {}",
                                crate::format_reqwest_error(&error)
                            ));
                            return Some((
                                Err(error),
                                (source, decoder, ready, terminal, idle_timeout_secs),
                            ));
                        }
                        Ok(None) => {
                            terminal = true;
                            match decoder.finish() {
                                Ok(tokens) => {
                                    ready.extend(tokens.into_iter().map(Ok));
                                    if let Some(err) = decoder.take_pending_error() {
                                        ready.push_back(Err(err));
                                    }
                                }
                                Err(error) => {
                                    return Some((
                                        Err(error),
                                        (source, decoder, ready, terminal, idle_timeout_secs),
                                    ));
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

    async fn send_json_with_pool(
        &self,
        endpoint: &str,
        model: &str,
        body: &Value,
        operation: &str,
    ) -> Result<reqwest::Response> {
        let pool = self.effective_keys();
        let candidates = key_pool::ordered_candidates(&self.base_url, &pool, self.api_key_strategy);
        let total = candidates.len();
        let mut last_err: Option<crate::AppError> = None;

        let mut http_client = shared_http_client();

        for (attempt_idx, (slot, candidate_key)) in candidates.into_iter().enumerate() {
            let has_next = attempt_idx + 1 < total;
            let mut resolved_secret: Option<String> = None;
            let mut send_result: Option<Result<reqwest::Response>> = None;

            for connect_attempt in 0..=PRE_SEND_CONNECT_RETRY_DELAYS_MS.len() {
                let (authed, secret) = match protocol::apply_auth(
                    &http_client,
                    self.api_type,
                    self.request_for_model_with_client(&http_client, endpoint.to_string(), model),
                    &candidate_key,
                )
                .await
                {
                    Ok(pair) => pair,
                    Err(err) => {
                        key_pool::mark_key_failed(&self.base_url, &candidate_key, None);
                        if has_next {
                            last_err = Some(err);
                            send_result = None;
                            break;
                        }
                        return Err(err);
                    }
                };
                resolved_secret = secret;
                match authed.json(body).send().await {
                    Ok(resp) => {
                        send_result = Some(Ok(resp));
                        break;
                    }
                    Err(req_err) => {
                        if is_transient_pre_send_connect_error(&req_err)
                            && connect_attempt < PRE_SEND_CONNECT_RETRY_DELAYS_MS.len()
                        {
                            let delay_ms = PRE_SEND_CONNECT_RETRY_DELAYS_MS[connect_attempt];
                            let (next_client, tls_backend) =
                                next_pre_send_retry_client(connect_attempt);
                            tracing::warn!(
                                slot,
                                connect_attempt = connect_attempt + 1,
                                delay_ms,
                                tls_backend,
                                error = %crate::format_reqwest_error(&req_err),
                                "{operation} pre-send connect/TLS handshake error ({endpoint}); switching HTTP client and retrying"
                            );
                            http_client = next_client;
                            tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                            continue;
                        }
                        send_result = Some(Err(crate::AppError::from(req_err)));
                        break;
                    }
                }
            }

            let Some(attempt_result) = send_result else {
                continue;
            };
            let response = match attempt_result {
                Ok(resp) => resp,
                Err(err) => {
                    key_pool::mark_key_failed(&self.base_url, &candidate_key, Some(504));
                    if has_next {
                        tracing::warn!(
                            slot,
                            total,
                            error = %err,
                            "{operation} transport/timeout error on key #{slot}/{total}, rotating to next key"
                        );
                        last_err = Some(err);
                        continue;
                    }
                    return Err(err);
                }
            };
            let status = response.status();
            if status.is_success() {
                key_pool::mark_key_succeeded(&self.base_url, &candidate_key);
                return Ok(response);
            }
            let err = self
                .response_or_provider_error(response, operation, &pool, resolved_secret.as_deref())
                .await
                .unwrap_err();
            if self.auto_prune_exhausted_keys {
                let err_text = err.to_string();
                if key_pool::is_quota_exhausted_error(Some(status.as_u16()), &err_text) {
                    let (strikes, pruned) = key_pool::record_quota_exhausted_strike(
                        &self.base_url,
                        &candidate_key,
                        key_pool::DEFAULT_EXHAUSTED_KEY_PRUNE_THRESHOLD,
                        &err_text,
                    );
                    if pruned {
                        tracing::warn!(
                            slot,
                            total,
                            strikes,
                            "{operation} key #{slot}/{total} reached quota exhaustion threshold; pruned from pool"
                        );
                    }
                }
            }
            if key_pool::is_key_failover_status(status, true) {
                key_pool::mark_key_failed(&self.base_url, &candidate_key, Some(status.as_u16()));
                if has_next {
                    tracing::warn!(slot, total, status = status.as_u16(), "{operation} rotating key");
                    last_err = Some(err);
                    continue;
                }
            }
            return Err(err);
        }
        Err(last_err.unwrap_or_else(|| {
            crate::AppError::Api(format!("{operation} failed across all configured API keys"))
        }))
    }

    pub async fn embeddings(&self, model: &str, input: &str) -> Result<Vec<f32>> {
        if matches!(
            self.api_type,
            ProviderApiType::Gemini
                | ProviderApiType::VertexAi
                | ProviderApiType::Ollama
                | ProviderApiType::Anthropic
        ) {
            return Ok(self.embeddings_batch(model, &[input]).await?.remove(0));
        }
        let (endpoint, mut body) =
            protocol::embeddings_request(self.api_type, &self.base_url, model, &[input])?;
        // Preserve the scalar request shape used by existing compatible services.
        body["input"] = json!(input);
        let response = self
            .send_json_with_pool(&endpoint, model, &body, "Embeddings")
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
        let response = self
            .send_json_with_pool(&endpoint, model, &body, "Embeddings")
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

/// Computes the response-header wait timeout for streaming chat requests.
/// Long-context Theater turns with thinking or anti-truncation relays frequently spend 45-120s+
/// in prefill/buffered reasoning before emitting HTTP headers, so Theater streams enforce a 180s
/// floor while standard streaming calls enforce a 60s floor. Higher user-configured timeouts are
/// always preserved.
fn streaming_header_timeout_secs(
    configured_timeout_secs: u64,
    operation: &str,
    pre_budgeted: bool,
) -> u64 {
    if pre_budgeted || operation.to_ascii_lowercase().contains("theater") {
        configured_timeout_secs.max(180)
    } else {
        configured_timeout_secs.max(60)
    }
}

fn is_stream_options_fallback_error(err_lower: &str) -> bool {
    let is_http_400_or_422 =
        err_lower.contains("http 400") || err_lower.contains("http 422");
    let mentions_unsupported_param = err_lower.contains("stream_options")
        || err_lower.contains("include_usage")
        || err_lower.contains("unsupported parameter")
        || err_lower.contains("unknown field")
        || err_lower.contains("unrecognized request argument")
        || err_lower.contains("extra inputs are not permitted")
        || err_lower.contains("additional properties are not allowed");
    if !(is_http_400_or_422 && mentions_unsupported_param) {
        return false;
    }
    let is_non_stream_options_error = err_lower.contains("tool_choice")
        || err_lower.contains("reasoning_content")
        || err_lower.contains("context_length")
        || err_lower.contains("maximum context")
        || err_lower.contains("insufficient_quota")
        || err_lower.contains("billing")
        || err_lower.contains("http 401")
        || err_lower.contains("http 403")
        || err_lower.contains("http 429")
        || err_lower.contains("http 5")
        || err_lower.contains("[timeout]");
    !is_non_stream_options_error
}

fn apply_sampling_params(body: &mut Value, s: &crate::domain::stage::SamplingParams) {
    if let Some(top_p) = s.top_p {
        body["top_p"] = json!(top_p);
    }
    if let Some(top_k) = s.top_k {
        if top_k > 0 {
            body["top_k"] = json!(top_k);
        }
    }
    if let Some(fp) = s.frequency_penalty {
        body["frequency_penalty"] = json!(fp);
    }
    if let Some(pp) = s.presence_penalty {
        body["presence_penalty"] = json!(pp);
    }
    if let Some(rp) = s.repetition_penalty.filter(|v| v.is_finite() && *v > 0.0) {
        body["repetition_penalty"] = json!(rp);
    }
    if let Some(mp) = s.min_p.filter(|v| v.is_finite() && *v > 0.0 && *v <= 1.0) {
        body["min_p"] = json!(mp);
    }
    if !s.stop.is_empty() {
        body["stop"] = json!(s.stop);
    }
    if let Some(ref effort) = s.reasoning_effort {
        let trimmed = effort.trim();
        if !trimmed.is_empty()
            && !trimmed.eq_ignore_ascii_case("auto")
            && !trimmed.eq_ignore_ascii_case("default")
        {
            body["reasoning_effort"] = json!(trimmed.to_ascii_lowercase());
        }
    }
}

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

fn apply_theater_request_extras(body: &mut Value, extras: &TheaterRequestExtras) {
    if let Some(temp) = extras.temperature.filter(|v| v.is_finite()) {
        body["temperature"] = json!(temp);
    }
    if let Some(top_p) = extras.top_p.filter(|v| v.is_finite()) {
        body["top_p"] = json!(top_p);
    }
    if let Some(top_k) = extras.top_k.filter(|v| *v > 0) {
        body["top_k"] = json!(top_k);
    }
    if let Some(max_tokens) = extras.max_tokens.filter(|v| *v > 0) {
        body["max_tokens"] = json!(max_tokens);
    }
    if let Some(fp) = extras.frequency_penalty.filter(|v| v.is_finite()) {
        body["frequency_penalty"] = json!(fp);
    }
    if let Some(pp) = extras.presence_penalty.filter(|v| v.is_finite()) {
        body["presence_penalty"] = json!(pp);
    }
    if let Some(rp) = extras.repetition_penalty.filter(|v| v.is_finite() && *v > 0.0) {
        body["repetition_penalty"] = json!(rp);
    }
    if let Some(mp) = extras
        .min_p
        .filter(|v| v.is_finite() && *v > 0.0 && *v <= 1.0)
    {
        body["min_p"] = json!(mp);
    }
    if let Some(ref tools) = extras.tools {
        if !tools.is_empty() {
            body["tools"] = json!(tools);
        }
    }
    if let Some(ref choice) = extras.tool_choice {
        if !choice.is_null() {
            body["tool_choice"] = choice.clone();
        }
    }
    if let Some(ref cfg) = extras.tool_config {
        if !cfg.is_null() {
            body["toolConfig"] = cfg.clone();
        }
    }
    if let Some(ref rf) = extras.response_format {
        if !rf.is_null() {
            body["response_format"] = rf.clone();
        }
    }
    if let Some(ref js) = extras.json_schema {
        if !js.is_null() {
            body["json_schema"] = js.clone();
        }
    }
    if extras.reasoning_effort_cleared {
        if let Some(obj) = body.as_object_mut() {
            obj.remove("reasoning_effort");
        }
    } else if let Some(ref effort) = extras.reasoning_effort {
        let trimmed = effort.trim();
        if !trimmed.is_empty() {
            body["reasoning_effort"] = json!(trimmed);
        }
    }
    if !extras.stop.is_empty() {
        let mut merged_stop = body["stop"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        for s in &extras.stop {
            if !s.is_empty() && !merged_stop.iter().any(|v| v.as_str() == Some(s.as_str())) {
                merged_stop.push(json!(s));
            }
        }
        if !merged_stop.is_empty() {
            body["stop"] = json!(merged_stop);
        }
    }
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

    #[test]
    fn protocol_maps_reasoning_effort_and_guards_anthropic_and_openai_reasoning_models() {
        use crate::infra::loader::config::ProviderApiType as Api;

        // 1. OpenAI Responses maps reasoning_effort instead of hardcoding "medium"
        let resp_in = json!({
            "model": "o3-mini",
            "max_tokens": 4096,
            "temperature": 2.0,
            "reasoning_effort": "high",
            "messages": [{"role": "user", "content": "hi"}]
        });
        let (_, resp_out) =
            super::protocol::request(Api::OpenaiResponses, "https://api.openai.com/v1", &resp_in)
                .unwrap();
        assert_eq!(resp_out["reasoning"]["effort"], json!("high"));
        assert!(resp_out.get("temperature").is_none());

        // 2. OpenAI Chat strips temperature: 2.0 / top_p for o1/o3/gpt-5 models
        for model in ["o1-preview", "o3-mini", "gpt-5", "openai/gpt-5-pro"] {
            let chat_in = json!({
                "model": model,
                "max_tokens": 4096,
                "temperature": 2.0,
                "top_p": 1.0,
                "messages": [{"role": "user", "content": "hi"}]
            });
            let (_, chat_out) = super::protocol::request(
                Api::OpenaiChat,
                "https://relay.example.invalid/v1",
                &chat_in,
            )
            .unwrap();
            assert!(
                chat_out.get("temperature").is_none(),
                "{model} must strip temperature"
            );
            assert!(
                chat_out.get("top_p").is_none(),
                "{model} must strip top_p"
            );
        }

        // 3. Native Anthropic never sends BOTH temperature and top_p together, and maps reasoning_effort
        let anth_conflict = json!({
            "model": "claude-sonnet-4-20250514",
            "max_tokens": 4096,
            "temperature": 2.0,
            "top_p": 1.0,
            "messages": [{"role": "user", "content": "hi"}]
        });
        let (_, anth_out) = super::protocol::request(
            Api::Anthropic,
            "https://api.anthropic.com",
            &anth_conflict,
        )
        .unwrap();
        assert_eq!(anth_out["temperature"], json!(1.0));
        assert!(
            anth_out.get("top_p").is_none(),
            "Anthropic must not send both temperature and top_p"
        );

        let anth_effort = json!({
            "model": "claude-sonnet-4-20250514",
            "max_tokens": 8000,
            "reasoning_effort": "high",
            "messages": [{"role": "user", "content": "hi"}]
        });
        let (_, anth_effort_out) = super::protocol::request(
            Api::Anthropic,
            "https://api.anthropic.com",
            &anth_effort,
        )
        .unwrap();
        assert_eq!(anth_effort_out["thinking"]["type"], json!("enabled"));
        assert_eq!(anth_effort_out["thinking"]["budget_tokens"], json!(6000));
        assert!(anth_effort_out.get("temperature").is_none());
        assert!(anth_effort_out.get("top_p").is_none());

        // 4. Gemini 3/4 & Gemini 2.5 map reasoning_effort to thinkingLevel / thinkingBudget
        let gem3_in = json!({
            "model": "gemini-3-pro",
            "max_tokens": 4096,
            "reasoning_effort": "low",
            "messages": [{"role": "user", "content": "hi"}]
        });
        let (_, gem3_out) = super::protocol::request(
            Api::Gemini,
            "https://generativelanguage.googleapis.com",
            &gem3_in,
        )
        .unwrap();
        assert_eq!(
            gem3_out["generationConfig"]["thinkingConfig"]["thinkingLevel"],
            json!("low")
        );

        let gem25_in = json!({
            "model": "gemini-2.5-flash",
            "max_tokens": 4096,
            "reasoning_effort": "medium",
            "messages": [{"role": "user", "content": "hi"}]
        });
        let (_, gem25_out) = super::protocol::request(
            Api::VertexAi,
            "https://us-central1-aiplatform.googleapis.com/v1/projects/p/locations/us-central1",
            &gem25_in,
        )
        .unwrap();
        assert_eq!(
            gem25_out["generationConfig"]["thinkingConfig"]["thinkingBudget"],
            json!(8192)
        );
    }

    #[tokio::test]
    async fn stream_options_fallback_never_retries_on_401_429_500_but_retries_on_400() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };

        // 1. On 401, 429, 500 -> MUST NOT retry (exactly 1 HTTP request).
        for status_line in [
            "401 Unauthorized",
            "429 Too Many Requests",
            "500 Internal Server Error",
        ] {
            let hits = Arc::new(AtomicUsize::new(0));
            let hits_srv = Arc::clone(&hits);
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let status_owned = status_line.to_string();
            let srv = tokio::spawn(async move {
                while let Ok((mut socket, _)) = listener.accept().await {
                    let mut buf = [0u8; 4096];
                    let _ = socket.read(&mut buf).await;
                    hits_srv.fetch_add(1, Ordering::SeqCst);
                    let body = r#"{"error":{"message":"upstream failure"}}"#;
                    let resp = format!(
                        "HTTP/1.1 {status_owned}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                }
            });

            let client = OpenAiCompatClient::new(format!("http://{addr}"), "k".into(), 5, 128, 0.2);
            let res = client
                .chat_raw_messages_event_stream(
                    "gpt-4o",
                    &[json!({"role":"user","content":"hi"})],
                    None,
                    None,
                )
                .await;
            assert!(res.is_err(), "{status_line} should return Err");
            assert_eq!(
                hits.load(Ordering::SeqCst),
                1,
                "{status_line} must NOT trigger stream_options fallback retry"
            );
            srv.abort();
        }

        // 2. On 400 rejecting `stream_options` -> MUST retry once without `stream_options`.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let mut seen_bodies: Vec<serde_json::Value> = Vec::new();
            for attempt in 0..2 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut req = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    let n = socket.read(&mut buf).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&buf[..n]);
                    if let Some(pos) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&req[..pos]).to_ascii_lowercase();
                        let cl = headers
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        if req.len() >= pos + 4 + cl {
                            break;
                        }
                    }
                }
                let text = String::from_utf8_lossy(&req);
                seen_bodies.push(captured_json_body(&text));
                if attempt == 0 {
                    let body = r#"{"error":{"message":"Unknown field: stream_options"}}"#;
                    let resp = format!(
                        "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    socket.write_all(resp.as_bytes()).await.unwrap();
                } else {
                    let sse = "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n";
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{sse}",
                        sse.len()
                    );
                    socket.write_all(resp.as_bytes()).await.unwrap();
                }
            }
            seen_bodies
        });

        let client = OpenAiCompatClient::new(format!("http://{addr}"), "k".into(), 5, 128, 0.2);
        let mut stream = client
            .chat_raw_messages_event_stream(
                "gpt-4o",
                &[json!({"role":"user","content":"hi"})],
                None,
                None,
            )
            .await
            .expect("400 unsupported stream_options should retry and succeed");
        let mut out = String::new();
        while let Some(ev) = stream.next().await {
            if let crate::infra::providers::openai_stream::ChatStreamEvent::ContentDelta {
                text,
                ..
            } = ev.unwrap()
            {
                out.push_str(&text);
            }
        }
        assert_eq!(out, "ok");
        let bodies = srv.await.unwrap();
        assert_eq!(bodies.len(), 2);
        assert!(bodies[0].get("stream_options").is_some());
        assert!(bodies[1].get("stream_options").is_none());
    }

    #[test]
    fn theater_request_extras_applies_sampling_overrides_and_honors_reasoning_effort_cleared() {
        let sampling = crate::domain::stage::SamplingParams {
            temperature: Some(0.9),
            top_p: Some(0.95),
            top_k: Some(40),
            frequency_penalty: Some(0.1),
            presence_penalty: Some(0.2),
            repetition_penalty: Some(1.05),
            min_p: Some(0.05),
            max_tokens: Some(4096),
            reasoning_effort: Some("high".into()),
            stop: vec!["<END>".into()],
            ..Default::default()
        };
        let mut body = json!({
            "model": "gemini-4-hydrogen",
            "max_tokens": 4096,
            "temperature": 0.9,
            "messages": [{"role": "user", "content": "hi"}]
        });
        super::apply_sampling_params(&mut body, &sampling);
        assert_eq!(body["reasoning_effort"], json!("high"));

        let extras_cleared = super::TheaterRequestExtras {
            temperature: Some(0.65),
            top_p: Some(0.85),
            top_k: Some(20),
            max_tokens: Some(8192),
            frequency_penalty: Some(0.35),
            presence_penalty: Some(0.45),
            repetition_penalty: Some(1.12),
            min_p: Some(0.08),
            stop: vec!["</game>".into()],
            reasoning_effort: None,
            reasoning_effort_cleared: true,
            ..Default::default()
        };
        super::apply_theater_request_extras(&mut body, &extras_cleared);

        assert!(
            body.get("reasoning_effort").is_none(),
            "explicitly cleared reasoning_effort must remove preset reasoning_effort"
        );
        assert_eq!(body["temperature"], json!(0.65));
        assert_eq!(body["top_p"], json!(0.85));
        assert_eq!(body["top_k"], json!(20));
        assert_eq!(body["max_tokens"], json!(8192));
        assert_eq!(body["frequency_penalty"], json!(0.35));
        assert_eq!(body["presence_penalty"], json!(0.45));
        assert_eq!(body["repetition_penalty"], json!(1.12));
        assert_eq!(body["min_p"], json!(0.08));
        assert_eq!(body["stop"], json!(["<END>", "</game>"]));

        // When NOT cleared and an explicit effort override is supplied, apply it.
        let mut body2 = json!({ "model": "o3-mini", "messages": [] });
        super::apply_sampling_params(&mut body2, &sampling);
        let extras_override = super::TheaterRequestExtras {
            reasoning_effort: Some("low".into()),
            reasoning_effort_cleared: false,
            ..Default::default()
        };
        super::apply_theater_request_extras(&mut body2, &extras_override);
        assert_eq!(body2["reasoning_effort"], json!("low"));
    }

    #[test]
    fn streaming_header_timeout_lifts_theater_floor_and_honors_higher_configs() {
        assert_eq!(
            super::streaming_header_timeout_secs(45, "Streaming theater chat", true),
            180
        );
        assert_eq!(
            super::streaming_header_timeout_secs(45, "Streaming theater chat", false),
            180
        );
        assert_eq!(
            super::streaming_header_timeout_secs(45, "Streaming chat", true),
            180
        );
        assert_eq!(
            super::streaming_header_timeout_secs(240, "Streaming theater chat", true),
            240
        );
        assert_eq!(
            super::streaming_header_timeout_secs(45, "Streaming chat", false),
            60
        );
        assert_eq!(
            super::streaming_header_timeout_secs(90, "Streaming chat", false),
            90
        );
    }

    #[tokio::test]
    async fn streaming_header_timeout_fails_over_to_next_key_in_pool() {
        use crate::infra::loader::config::ApiKeyRotationStrategy;
        use crate::infra::providers::key_pool;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{addr}");
        key_pool::clear_pool_state_for_test(&base_url);

        let srv = tokio::spawn(async move {
            let mut seen_auths = Vec::new();
            for attempt in 0..2 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut req = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    let n = socket.read(&mut buf).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&buf[..n]);
                    if req.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&req);
                let auth = text
                    .lines()
                    .find_map(|line| {
                        let (k, v) = line.split_once(':')?;
                        k.eq_ignore_ascii_case("authorization")
                            .then(|| v.trim().to_string())
                    })
                    .unwrap_or_default();
                seen_auths.push(auth);
                if attempt == 0 {
                    // Hold the first socket open in the background so the listener immediately
                    // accepts the failover attempt while key #1 stalls past the header timeout.
                    tokio::spawn(async move {
                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                        drop(socket);
                    });
                } else {
                    let sse = "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n";
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{sse}",
                        sse.len()
                    );
                    socket.write_all(resp.as_bytes()).await.unwrap();
                }
            }
            seen_auths
        });

        let client = OpenAiCompatClient::new(base_url.clone(), "sk-slow".into(), 45, 128, 0.2)
            .with_api_keys(vec!["sk-fast".into()], ApiKeyRotationStrategy::Failover);
        let body = json!({
            "model": "gemini-4-hydrogen",
            "messages": [{"role": "user", "content": "hi"}],
            "stream": true,
        });
        let resp = client
            .send_chat_with_header_timeout_override(
                body,
                "Streaming theater chat",
                true,
                Some(std::time::Duration::from_millis(120)),
            )
            .await
            .expect("header timeout on key #1 should fail over to key #2");
        assert!(resp.status().is_success());

        let seen_auths = srv.await.unwrap();
        assert_eq!(seen_auths, vec!["Bearer sk-slow", "Bearer sk-fast"]);

        // Key #1 must now be cooled down so subsequent candidate ordering prefers key #2.
        let ordered = key_pool::ordered_candidates(
            &base_url,
            &["sk-slow".into(), "sk-fast".into()],
            ApiKeyRotationStrategy::Failover,
        );
        assert_eq!(ordered[0].1, "sk-fast");
    }

    #[tokio::test]
    async fn non_streaming_transport_drop_fails_over_to_next_key_and_generic_400_does_not_retry() {
        use crate::infra::loader::config::ApiKeyRotationStrategy;
        use crate::infra::providers::key_pool;
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };

        // 1. Non-streaming TCP drop on key #1 rotates to key #2 and succeeds.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{addr}");
        key_pool::clear_pool_state_for_test(&base_url);

        let srv = tokio::spawn(async move {
            let mut seen_auths = Vec::new();
            for attempt in 0..2 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut req = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    let n = socket.read(&mut buf).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&buf[..n]);
                    if req.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&req);
                let auth = text
                    .lines()
                    .find_map(|line| {
                        let (k, v) = line.split_once(':')?;
                        k.eq_ignore_ascii_case("authorization")
                            .then(|| v.trim().to_string())
                    })
                    .unwrap_or_default();
                seen_auths.push(auth);
                if attempt == 0 {
                    // Close socket immediately without writing an HTTP response (transport error).
                    drop(socket);
                } else {
                    let body = r#"{"choices":[{"index":0,"message":{"role":"assistant","content":"ok","reasoning_content":"","reasoning":"fallback thought"}}]}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    socket.write_all(resp.as_bytes()).await.unwrap();
                }
            }
            seen_auths
        });

        let client = OpenAiCompatClient::new(base_url.clone(), "sk-drop".into(), 5, 128, 0.2)
            .with_api_keys(vec!["sk-good".into()], ApiKeyRotationStrategy::Failover);
        let reply = client
            .chat_raw_messages_once(
                "gpt-4o",
                &[json!({"role": "user", "content": "hi"})],
                None,
                None,
            )
            .await
            .expect("transport error on key #1 should rotate to key #2");
        assert_eq!(reply.content, "ok");
        assert_eq!(reply.reasoning.as_deref(), Some("fallback thought"));
        assert_eq!(srv.await.unwrap(), vec!["Bearer sk-drop", "Bearer sk-good"]);

        // 2. Generic HTTP 400 (e.g. bad model / safety) must NOT trigger stream_options fallback retry.
        assert!(!super::is_stream_options_fallback_error(
            "streaming theater chat provider returned http 400 bad request: model 'bad-model' not found"
        ));
        assert!(!super::is_stream_options_fallback_error(
            "streaming theater chat provider returned http 422 unprocessable entity: content safety policy"
        ));
        assert!(super::is_stream_options_fallback_error(
            "streaming theater chat provider returned http 400 bad request: unknown field: stream_options"
        ));

        let hits = Arc::new(AtomicUsize::new(0));
        let hits_srv = Arc::clone(&hits);
        let listener2 = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr2 = listener2.local_addr().unwrap();
        let srv2 = tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener2.accept().await {
                let mut buf = [0u8; 4096];
                let _ = socket.read(&mut buf).await;
                hits_srv.fetch_add(1, Ordering::SeqCst);
                let body = r#"{"error":{"message":"model 'missing-model' does not exist"}}"#;
                let resp = format!(
                    "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(resp.as_bytes()).await;
            }
        });
        let client2 = OpenAiCompatClient::new(format!("http://{addr2}"), "k".into(), 5, 128, 0.2);
        let err = client2
            .chat_raw_messages_event_stream(
                "missing-model",
                &[json!({"role":"user","content":"hi"})],
                None,
                None,
            )
            .await;
        assert!(err.is_err());
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "generic HTTP 400 must not waste a duplicate request"
        );
        srv2.abort();
    }

    #[tokio::test]
    async fn pre_send_tls_handshake_eof_refreshes_http_client_and_retries_twice() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };

        // Bind a raw TCP listener on localhost and speak HTTPS to it; dropping the socket
        // immediately on accept produces the exact `unexpected EOF during handshake` pre-send
        // connect error. The client MUST refresh/switch HTTP clients and retry 3 times
        // (total 4 handshake attempts: default -> default-refreshed -> rustls -> rustls-refreshed)
        // without leaking or hanging.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let accepted = Arc::new(AtomicUsize::new(0));
        let accepted_srv = Arc::clone(&accepted);
        let srv = tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                accepted_srv.fetch_add(1, Ordering::SeqCst);
                drop(socket);
            }
        });

        let client = OpenAiCompatClient::new(format!("https://{addr}"), "k".into(), 5, 64, 0.2);
        let err = client
            .chat_raw_messages_once(
                "gpt-4o",
                &[json!({"role": "user", "content": "ping"})],
                None,
                None,
            )
            .await
            .expect_err("raw TCP drop during TLS handshake must eventually return error");
        let err_str = err.to_string().to_ascii_lowercase();
        assert!(
            err_str.contains("connect") || err_str.contains("handshake") || err_str.contains("eof"),
            "unexpected error string: {err_str}"
        );
        assert_eq!(
            accepted.load(Ordering::SeqCst),
            1 + super::PRE_SEND_CONNECT_RETRY_DELAYS_MS.len(),
            "pre-send TLS handshake EOF must execute 1 initial attempt + 3 adaptive retries"
        );
        srv.abort();
    }

    #[test]
    fn transient_pre_send_connect_cause_chain_matcher_and_retry_ladder() {
        assert_eq!(super::PRE_SEND_CONNECT_RETRY_DELAYS_MS, &[250, 600, 1200]);

        let (_, b0) = super::next_pre_send_retry_client(0);
        let (_, b1) = super::next_pre_send_retry_client(1);
        let (_, b2) = super::next_pre_send_retry_client(2);
        assert_eq!(b0, "default-refreshed");
        assert_eq!(b1, "rustls");
        assert_eq!(b2, "rustls-refreshed");

        // Cause-chain strings surfaced via `format_reqwest_error` must match.
        for positive in [
            "[connect] error sending request (cause: unexpected eof during handshake)",
            "error sending request (cause: connection reset by peer)",
            "error sending request (cause: broken pipe)",
            "error sending request (cause: tls handshake eof)",
            "error sending request (cause: proxy tunnel failed)",
            "error sending request (cause: connection refused)",
        ] {
            assert!(
                super::is_transient_pre_send_connect_message(positive),
                "expected pre-send connect match for: {positive}"
            );
        }

        // Unrelated / post-send errors must not match.
        for negative in [
            "http 500 internal server error",
            "stream read timed out after 120s",
            "malformed json in sse data event",
            "http 429 too many requests",
        ] {
            assert!(
                !super::is_transient_pre_send_connect_message(negative),
                "unexpected pre-send connect match for: {negative}"
            );
        }
    }
}
