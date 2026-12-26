//! Translate the internal chat contract at the HTTP boundary only.
use crate::infra::loader::config::ProviderApiType as Api;
use crate::{AppError, Result};
use reqwest::RequestBuilder;
use serde_json::{json, Value};

pub(super) mod streaming;
pub(crate) mod vertex_auth;
#[cfg(test)]
mod tests;

pub(crate) fn base(api: Api, url: &str) -> String {
    let url = url.trim().trim_end_matches('/');
    match api {
        Api::Anthropic
            if reqwest::Url::parse(url).is_ok_and(|u| u.path().is_empty() || u.path() == "/") =>
        {
            format!("{url}/v1")
        }
        Api::Gemini
            if reqwest::Url::parse(url).is_ok_and(|u| u.path().is_empty() || u.path() == "/") =>
        {
            format!("{url}/v1beta")
        }
        Api::VertexAi => {
            let trimmed = url.strip_suffix("/models").unwrap_or(url);
            if let Ok(parsed) = reqwest::Url::parse(trimmed) {
                let path = parsed.path().trim_end_matches('/');
                if path.is_empty() {
                    return format!("{trimmed}/v1/publishers/google");
                }
                if path == "/v1" || path == "/v1beta1" {
                    return format!("{trimmed}/publishers/google");
                }
                if path.contains("/locations/") && !path.contains("/publishers/") {
                    return format!("{trimmed}/publishers/google");
                }
            }
            trimmed.to_string()
        }
        Api::Ollama => url.strip_suffix("/api").unwrap_or(url).to_string(),
        Api::AzureOpenai
            if reqwest::Url::parse(url).is_ok_and(|u| u.path().is_empty() || u.path() == "/") =>
        {
            format!("{url}/openai/v1")
        }
        _ => url.to_string(),
    }
}

pub(crate) fn authenticate(api: Api, request: RequestBuilder, key: &str) -> RequestBuilder {
    let request = if api == Api::Anthropic {
        request.header("anthropic-version", "2023-06-01")
    } else {
        request
    };
    if key.trim().is_empty() {
        return request;
    }
    match api {
        Api::Anthropic => request.header("x-api-key", key.trim()),
        Api::Gemini => request.header("x-goog-api-key", key.trim()),
        Api::VertexAi => {
            let trimmed = key.trim();
            if let Some(rest) = trimmed
                .strip_prefix("Bearer ")
                .or_else(|| trimmed.strip_prefix("bearer "))
            {
                request.bearer_auth(rest.trim())
            } else if trimmed.starts_with("ya29.") {
                request.bearer_auth(trimmed)
            } else {
                request.header("x-goog-api-key", trimmed)
            }
        }
        _ => request.bearer_auth(key.trim()),
    }
}

/// Async authentication boundary that supports Vertex AI Service Account JSON
/// OAuth2 token exchange in addition to API keys and static Bearer tokens.
/// Returns the authenticated request builder and an optional dynamically minted
/// secret value so callers can redact it from error responses.
pub(crate) async fn apply_auth(
    http: &reqwest::Client,
    api: Api,
    request: RequestBuilder,
    key: &str,
) -> Result<(RequestBuilder, Option<String>)> {
    if api == Api::VertexAi {
        let resolved = vertex_auth::resolve_vertex_auth(http, key).await?;
        let secret = resolved.secret_value().map(str::to_string);
        let req = match resolved {
            vertex_auth::VertexAuthHeader::None => request,
            vertex_auth::VertexAuthHeader::ApiKey(k) => request.header("x-goog-api-key", k),
            vertex_auth::VertexAuthHeader::Bearer(t) => request.bearer_auth(t),
        };
        return Ok((req, secret));
    }
    Ok((authenticate(api, request, key), None))
}

fn invalid(message: &str) -> AppError {
    AppError::Api(message.into())
}
fn array(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or(&[])
}
fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}
fn arguments(value: &Value) -> Result<Value> {
    if let Some(raw) = value.as_str() {
        serde_json::from_str(raw).map_err(AppError::from)
    } else if value.is_object() {
        Ok(value.clone())
    } else {
        Err(invalid("Tool arguments must be a JSON object"))
    }
}
fn tool_name<'a>(messages: &'a [Value], id: &str) -> Result<&'a str> {
    messages
        .iter()
        .rev()
        .flat_map(|m| array(&m["tool_calls"]))
        .find(|call| call["id"] == id)
        .and_then(|call| call["function"]["name"].as_str())
        .ok_or_else(|| invalid("Tool result has no matching assistant call"))
}
fn image_data(url: &str) -> Result<(&str, &str)> {
    let (mime, data) = url
        .strip_prefix("data:")
        .and_then(|s| s.split_once(";base64,"))
        .ok_or_else(|| invalid("This API requires a base64 data URL for image input"))?;
    Ok((mime, data))
}
fn extract_text_content(content: &Value) -> String {
    if let Some(s) = content.as_str() {
        return s.to_string();
    }
    if let Some(arr) = content.as_array() {
        return arr
            .iter()
            .filter_map(|part| {
                if let Some(s) = part.as_str() {
                    Some(s)
                } else if part
                    .get("type")
                    .and_then(Value::as_str)
                    .is_none_or(|t| t == "text" || t == "input_text" || t == "output_text")
                {
                    part.get("text").and_then(Value::as_str)
                } else {
                    None
                }
            })
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
    }
    String::new()
}
fn parts(api: Api, role: &str, content: &Value) -> Result<Vec<Value>> {
    let responses_text_type = if role == "assistant" {
        "output_text"
    } else {
        "input_text"
    };
    if let Some(s) = content.as_str() {
        return Ok(if s.is_empty() {
            vec![]
        } else {
            vec![match api {
                Api::Gemini | Api::VertexAi => json!({"text":s}),
                Api::OpenaiResponses => {
                    json!({"type":responses_text_type,"text":s})
                }
                _ => json!({"type":"text","text":s}),
            }]
        });
    }
    array(content).iter().map(|part| match text(&part["type"]) {
        "text" => Ok(match api {
            Api::Gemini | Api::VertexAi => json!({"text":part["text"]}),
            Api::OpenaiResponses => json!({"type":responses_text_type,"text":part["text"]}),
            _ => part.clone(),
        }),
        "image_url" => {
            let url = text(&part["image_url"]["url"]);
            Ok(match api {
                Api::OpenaiResponses => json!({"type":"input_image","image_url":url}),
                Api::Anthropic if !url.starts_with("data:") => json!({"type":"image","source":{"type":"url","url":url}}),
                Api::Anthropic => { let (mime, data) = image_data(url)?; json!({"type":"image","source":{"type":"base64","media_type":mime,"data":data}}) },
                Api::Gemini | Api::VertexAi => { let (mime, data) = image_data(url)?; json!({"inlineData":{"mimeType":mime,"data":data}}) },
                _ => return Err(invalid("Unsupported image protocol")),
            })
        },
        _ => Err(invalid("Unsupported message content block")),
    }).collect()
}

/// The model occupies one path segment, never an arbitrary URL/query supplied by a model ID.
pub(crate) fn gemini_endpoint(base: &str, model: &str, method: &str) -> Result<String> {
    let name = model
        .strip_prefix("publishers/google/models/")
        .or_else(|| model.strip_prefix("models/"))
        .unwrap_or(model);
    if name.is_empty() || name.contains(['/', '?', '#', '\\']) || name == "." || name == ".." {
        return Err(invalid("Gemini model ID must be a single model name"));
    }
    let mut url = reqwest::Url::parse(&format!("{base}/models/"))
        .map_err(|_| invalid("Invalid Gemini Base URL"))?;
    url.path_segments_mut()
        .map_err(|_| invalid("Invalid Gemini Base URL"))?
        .pop_if_empty()
        .push(&format!("{name}:{method}"));
    Ok(url.to_string())
}

/// Compute a 4-message-quantized history anchor index with the same parity as `tail_idx`.
/// Keeping the same parity guarantees that every newly stepped `quantized_idx` was already
/// warmed as `tail_idx` 1–2 turns earlier, avoiding cache misses at bucket boundaries:
/// - odd  `tail_idx` (1, 3, 5, 7, 9, 11) -> `quantized_idx` (1, 1, 1, 5, 5, 9)
/// - even `tail_idx` (0, 2, 4, 6, 8, 10) -> `quantized_idx` (0, 0, 0, 4, 4, 8)
fn quantized_history_anchor_index(tail_idx: usize) -> usize {
    let parity = tail_idx % 2;
    let rel = tail_idx.saturating_sub(parity);
    if rel == 0 {
        parity
    } else {
        ((rel - 1) / 4) * 4 + parity
    }
}

fn select_history_breakpoint_indices(turns: &[Value], assistant_role: &str) -> Option<(usize, usize)> {
    if turns.len() < 3 {
        return None;
    }
    let candidate_tail = turns.len().saturating_sub(2);
    let tail_idx = if turns
        .get(candidate_tail)
        .and_then(|t| t["role"].as_str())
        == Some(assistant_role)
    {
        candidate_tail
    } else {
        turns.len().saturating_sub(3)
    };
    let quantized_idx = quantized_history_anchor_index(tail_idx).min(tail_idx);
    Some((quantized_idx, tail_idx))
}

fn message_has_cache_control(message: &Value) -> bool {
    if message
        .get("cache_control")
        .is_some_and(|v| !v.is_null())
    {
        return true;
    }
    message["content"]
        .as_array()
        .is_some_and(|blocks| {
            blocks
                .iter()
                .any(|b| b.get("cache_control").is_some_and(|v| !v.is_null()))
        })
}

fn upgrade_openai_string_message_cache_control(message: &mut Value) -> bool {
    let Some(text_str) = message["content"].as_str().map(str::to_owned) else {
        return false;
    };
    if text_str.is_empty() {
        return false;
    }
    message["content"] = json!([{
        "type": "text",
        "text": text_str,
        "cache_control": { "type": "ephemeral" }
    }]);
    true
}

fn attach_anthropic_cache_control(message: &mut Value) -> bool {
    if let Some(s) = message["content"].as_str().map(str::to_owned) {
        if s.is_empty() {
            return false;
        }
        message["content"] = json!([{
            "type": "text",
            "text": s,
            "cache_control": { "type": "ephemeral" }
        }]);
        return true;
    }
    if let Some(blocks) = message["content"].as_array_mut() {
        for block in blocks.iter_mut().rev() {
            let Some(obj) = block.as_object_mut() else {
                continue;
            };
            let block_type = obj.get("type").and_then(Value::as_str).unwrap_or("");
            if matches!(block_type, "thinking" | "redacted_thinking") {
                continue;
            }
            if obj.get("cache_control").is_some_and(|v| !v.is_null()) {
                return false;
            }
            obj.insert("cache_control".into(), json!({ "type": "ephemeral" }));
            return true;
        }
    }
    false
}

fn trim_anthropic_excess_cache_breakpoints(turns: &mut [Value], excess: usize) {
    let mut remaining = excess;
    for turn in turns.iter_mut() {
        if remaining == 0 {
            break;
        }
        if let Some(blocks) = turn["content"].as_array_mut() {
            for block in blocks.iter_mut() {
                if remaining == 0 {
                    break;
                }
                if let Some(obj) = block.as_object_mut() {
                    if obj.get("cache_control").is_some_and(|v| !v.is_null()) {
                        obj.remove("cache_control");
                        remaining -= 1;
                    }
                }
            }
        }
    }
}

pub(super) fn request(api: Api, url: &str, body: &Value) -> Result<(String, Value)> {
    let base = base(api, url);
    let streaming = body["stream"] == true;
    let messages = array(&body["messages"]);
    let model = text(&body["model"]);
    let leading_system_count = messages
        .iter()
        .take_while(|m| m["role"] == "system")
        .count();
    let system = messages[..leading_system_count]
        .iter()
        .map(|m| extract_text_content(&m["content"]))
        .filter(|s| !s.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    let conversation_messages = &messages[leading_system_count..];
    let tools = array(&body["tools"]);
    let choice = &body["tool_choice"];
    let thinking = body["thinking"]["type"].as_str();
    let reasoning_effort = body["reasoning_effort"]
        .as_str()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty() && s != "auto" && s != "default");
    match api {
        Api::OpenaiChat | Api::AzureOpenai => {
            let mut body = body.clone();
            let model_lower = model.to_ascii_lowercase();
            let url_lower = url.to_ascii_lowercase();
            let model_tail = model_lower.rsplit('/').next().unwrap_or(&model_lower);
            let is_openai_reasoning = model_tail.starts_with("o1")
                || model_tail.starts_with("o3")
                || model_tail.starts_with("o4")
                || model_tail.starts_with("gpt-5");
            let is_gemini_relay = model_lower.contains("gemini")
                || model_lower.contains("hydrogen")
                || model_lower.contains("argon")
                || model_lower.contains("carbon")
                || model_lower.contains("neon")
                || model_lower.contains("helium");
            let is_claude = model_lower.contains("claude");
            let is_deepseek = !is_gemini_relay
                && (model_lower.contains("deepseek") || url_lower.contains("deepseek"));
            let is_deepseek_reasoner =
                is_deepseek && (model_lower.contains("reasoner") || model_lower.contains("r1"));
            let is_strict_native_endpoint = api == Api::AzureOpenai
                || url_lower.contains("api.openai.com")
                || url_lower.contains("api.anthropic.com");
            let needs_deepseek_reasoning_compat =
                is_deepseek || (!is_gemini_relay && thinking == Some("enabled") && !tools.is_empty());

            if let Some(obj) = body.as_object_mut() {
                if !is_gemini_relay {
                    // OpenAI / DeepSeek Chat Completions reject Gemini-only `top_k`.
                    obj.remove("top_k");
                }
                if needs_deepseek_reasoning_compat {
                    // DeepSeek / non-Gemini OpenAI-compat APIs do not consume Gemini `toolConfig`.
                    obj.remove("toolConfig");
                }
                // Cross-model sampling & output budget guardrails on OpenAI-compat relays.
                if is_openai_reasoning {
                    // OpenAI o1/o3/o4 & gpt-5 reasoning models reject `temperature` (e.g. preset `temp: 2.0`)
                    // and standard nucleus/penalty sampling overrides.
                    obj.remove("temperature");
                    obj.remove("top_p");
                    obj.remove("frequency_penalty");
                    obj.remove("presence_penalty");
                } else if is_claude {
                    if let Some(temp) = obj.get("temperature").and_then(Value::as_f64) {
                        if !temp.is_finite() {
                            obj.remove("temperature");
                        } else if temp > 1.0 || temp < 0.0 {
                            obj.insert("temperature".into(), json!(temp.clamp(0.0, 1.0)));
                        }
                    }
                } else if is_deepseek {
                    if let Some(temp) = obj.get("temperature").and_then(Value::as_f64) {
                        if !temp.is_finite() {
                            obj.remove("temperature");
                        } else if temp > 1.5 || temp < 0.0 {
                            obj.insert("temperature".into(), json!(temp.clamp(0.0, 1.5)));
                        }
                    }
                    let max_cap: u64 = if is_deepseek_reasoner { 32_768 } else { 8_192 };
                    for key in ["max_tokens", "max_completion_tokens"] {
                        if let Some(limit) = obj.get(key).and_then(Value::as_u64) {
                            if limit > max_cap {
                                obj.insert(key.into(), json!(max_cap));
                            }
                        }
                    }
                }
                // Pass repetition_penalty / min_p only on OpenAI-compat relays when valid & non-zero.
                if is_strict_native_endpoint {
                    obj.remove("repetition_penalty");
                    obj.remove("min_p");
                } else {
                    if let Some(rp) = obj.get("repetition_penalty") {
                        let valid = rp.as_f64().is_some_and(|v| v.is_finite() && v > 0.0);
                        if !valid {
                            obj.remove("repetition_penalty");
                        }
                    }
                    if let Some(mp) = obj.get("min_p") {
                        let valid = mp
                            .as_f64()
                            .is_some_and(|v| v.is_finite() && v > 0.0 && v <= 1.0);
                        if !valid {
                            obj.remove("min_p");
                        }
                    }
                }
            }
            for message in body["messages"].as_array_mut().into_iter().flatten() {
                if let Some(m) = message.as_object_mut() {
                    m.remove("_native");
                    m.remove("_protected");
                    m.remove("_pre_history");
                    if needs_deepseek_reasoning_compat {
                        m.remove("thoughtSignature");
                        if let Some(tc_arr) = m.get_mut("tool_calls").and_then(Value::as_array_mut) {
                            for tc in tc_arr {
                                if let Some(tc_obj) = tc.as_object_mut() {
                                    tc_obj.remove("signature");
                                    tc_obj.remove("extra_content");
                                }
                            }
                        }
                        if m.get("role").and_then(Value::as_str) == Some("assistant") {
                            let has_tool_calls = m
                                .get("tool_calls")
                                .and_then(Value::as_array)
                                .is_some_and(|a| !a.is_empty());
                            if has_tool_calls
                                && m.get("content").map_or(true, |v| v.is_null())
                            {
                                m.insert("content".into(), json!(""));
                            }
                            let missing_reasoning = m
                                .get("reasoning_content")
                                .and_then(Value::as_str)
                                .map(|s| s.is_empty())
                                .unwrap_or(true);
                            if missing_reasoning && (!tools.is_empty() || has_tool_calls) {
                                m.insert("reasoning_content".into(), json!("…"));
                            }
                        }
                    }
                }
            }
            // OpenAI-compatible relay Claude KV cache passthrough (OpenRouter / NewAPI / OneAPI):
            // only inject when caller/SPreset has not already placed any `cache_control` markers.
            if api == Api::OpenaiChat && is_claude {
                if let Some(msgs) = body["messages"].as_array_mut() {
                    let already_cached = msgs.iter().any(message_has_cache_control);
                    if !already_cached {
                        // (a) First merged system message when >= 1024 chars (string content only).
                        if let Some(sys_msg) = msgs
                            .iter_mut()
                            .find(|m| m["role"].as_str() == Some("system"))
                        {
                            let long_enough = sys_msg["content"]
                                .as_str()
                                .is_some_and(|s| s.chars().count() >= 1024);
                            if long_enough {
                                upgrade_openai_string_message_cache_control(sys_msg);
                            }
                        }
                        // (b) Quantized history anchor on non-system conversation turns (>= 3 turns).
                        let conv_indices: Vec<usize> = msgs
                            .iter()
                            .enumerate()
                            .filter(|(_, m)| {
                                matches!(m["role"].as_str(), Some("user" | "assistant"))
                            })
                            .map(|(idx, _)| idx)
                            .collect();
                        if conv_indices.len() >= 3 {
                            let candidate_pos = conv_indices.len().saturating_sub(2);
                            let tail_pos = if msgs[conv_indices[candidate_pos]]["role"].as_str()
                                == Some("assistant")
                            {
                                candidate_pos
                            } else {
                                conv_indices.len().saturating_sub(3)
                            };
                            let q_pos = quantized_history_anchor_index(tail_pos).min(tail_pos);
                            let target_msg_idx = conv_indices[q_pos];
                            upgrade_openai_string_message_cache_control(&mut msgs[target_msg_idx]);
                        }
                    }
                }
            }
            Ok((format!("{base}/chat/completions"), body))
        }
        Api::OpenaiResponses => {
            let mut input = vec![];
            for m in conversation_messages {
                if m["role"] == "tool" {
                    input.push(json!({"type":"function_call_output","call_id":m["tool_call_id"],"output":m["content"]}));
                    continue;
                }
                if let Some(native) = m["_native"]["responses"].as_array() {
                    input.extend(native.iter().cloned());
                    continue;
                }
                let raw_role = text(&m["role"]);
                let role_str = if raw_role == "system" { "user" } else { raw_role };
                let content = parts(api, role_str, &m["content"])?;
                if !content.is_empty() {
                    let role = if m["role"] == "system" {
                        json!("user")
                    } else {
                        m["role"].clone()
                    };
                    input.push(json!({"role":role,"content":content}));
                }
                for call in array(&m["tool_calls"]) {
                    input.push(json!({"type":"function_call","call_id":call["id"],"name":call["function"]["name"],"arguments":call["function"]["arguments"]}));
                }
            }
            let mut out = json!({"model":model,"instructions":system,"input":input,"max_output_tokens":body["max_tokens"],"stream":streaming,"store":false,"include":["reasoning.encrypted_content"]});
            // Reasoning models reject temperature; leave sampling under their API defaults.
            let model_lower = model.to_ascii_lowercase();
            let model_tail = model_lower.rsplit('/').next().unwrap_or(&model_lower);
            let is_reasoning_model = model_tail.starts_with("o1")
                || model_tail.starts_with("o3")
                || model_tail.starts_with("o4")
                || model_tail.starts_with("gpt-5");
            if is_reasoning_model {
                if thinking == Some("disabled") {
                    out["reasoning"] = json!({"effort": "none"});
                } else if let Some(ref effort) = reasoning_effort {
                    let mapped = match effort.as_str() {
                        "none" | "off" | "disabled" => "none",
                        "minimal" => "minimal",
                        "low" => "low",
                        "medium" => "medium",
                        "high" | "max" | "xhigh" => "high",
                        _ => "medium",
                    };
                    out["reasoning"] = json!({"effort": mapped});
                } else if thinking.is_some() {
                    out["reasoning"] = json!({
                        "effort": if thinking == Some("enabled") { "medium" } else { "none" }
                    });
                }
            } else if !body["temperature"].is_null() {
                out["temperature"] = body["temperature"].clone();
            }
            if !tools.is_empty() {
                out["tools"] = json!(tools
                    .iter()
                    .map(|t| {
                        let mut f = t["function"].clone();
                        f["type"] = json!("function");
                        f["strict"] = json!(false);
                        f
                    })
                    .collect::<Vec<_>>());
            }
            if !choice.is_null() {
                out["tool_choice"] = if choice.is_object() {
                    json!({"type":"function","name":choice["function"]["name"]})
                } else {
                    choice.clone()
                };
            }
            Ok((format!("{base}/responses"), out))
        }
        Api::Anthropic => {
            let mut turns: Vec<Value> = vec![];
            for m in conversation_messages {
                let role = if m["role"] == "assistant" {
                    "assistant"
                } else {
                    "user"
                };
                let mut content = if m["role"] == "tool" {
                    vec![
                        json!({"type":"tool_result","tool_use_id":m["tool_call_id"],"content":m["content"]}),
                    ]
                } else if let Some(native) = m["_native"]["anthropic"].as_array() {
                    native.clone()
                } else {
                    let mut p = parts(api, role, &m["content"])?;
                    for call in array(&m["tool_calls"]) {
                        p.push(json!({"type":"tool_use","id":call["id"],"name":call["function"]["name"],"input":arguments(&call["function"]["arguments"])?}));
                    }
                    p
                };
                if content.is_empty() {
                    continue;
                }
                if let Some(last) = turns.last_mut().filter(|last| last["role"] == role) {
                    last["content"].as_array_mut().unwrap().append(&mut content);
                } else {
                    turns.push(json!({"role":role,"content":content}));
                }
            }
            let mut effective_system = system.clone();
            if turns.is_empty() {
                if !effective_system.trim().is_empty() {
                    turns.push(json!({
                        "role": "user",
                        "content": [{"type": "text", "text": effective_system}]
                    }));
                    effective_system.clear();
                } else {
                    turns.push(json!({
                        "role": "user",
                        "content": [{"type": "text", "text": "[Start]"}]
                    }));
                }
            } else if turns.first().is_some_and(|t| t["role"] == "assistant") {
                turns.insert(
                    0,
                    json!({
                        "role": "user",
                        "content": [{"type": "text", "text": "[Start]"}]
                    }),
                );
            }
            const MAX_ANTHROPIC_CACHE_BREAKPOINTS: usize = 4;
            let mut cache_breakpoints: usize = turns
                .iter()
                .flat_map(|t| array(&t["content"]))
                .filter(|block| block.get("cache_control").is_some_and(|v| !v.is_null()))
                .count();
            if cache_breakpoints > MAX_ANTHROPIC_CACHE_BREAKPOINTS {
                let excess = cache_breakpoints - MAX_ANTHROPIC_CACHE_BREAKPOINTS;
                trim_anthropic_excess_cache_breakpoints(&mut turns, excess);
                cache_breakpoints = MAX_ANTHROPIC_CACHE_BREAKPOINTS;
            }

            let mut out = json!({
                "model": model,
                "messages": [],
                "max_tokens": body["max_tokens"],
                "stream": streaming,
            });
            // Anthropic Messages API (Claude 4.x) rejects requests that specify BOTH `temperature`
            // and `top_p`. Prefer `temperature` (clamped to [0.0, 1.0]) whenever present or when
            // `top_p` is absent, and only emit `top_p` if caller omitted `temperature`.
            if let Some(temp) = body["temperature"].as_f64().filter(|v| v.is_finite()) {
                out["temperature"] = json!(temp.clamp(0.0, 1.0));
            } else if let Some(top_p) = body["top_p"].as_f64().filter(|v| v.is_finite()) {
                out["top_p"] = json!(top_p.clamp(0.0, 1.0));
            } else {
                out["temperature"] = json!(0.7);
            }
            if !effective_system.trim().is_empty() {
                let mut system_block = json!({"type": "text", "text": effective_system});
                if cache_breakpoints < MAX_ANTHROPIC_CACHE_BREAKPOINTS {
                    system_block["cache_control"] = json!({"type": "ephemeral"});
                    cache_breakpoints += 1;
                }
                out["system"] = json!([system_block]);
            }
            if let Some(top_k) = body["top_k"].as_u64().filter(|&v| v > 0) {
                out["top_k"] = json!(top_k);
            }
            if let Some(stop) = body["stop"].as_array().filter(|s| !s.is_empty()) {
                out["stop_sequences"] = json!(stop);
            }
            if !tools.is_empty() {
                let mut anthropic_tools: Vec<Value> = tools
                    .iter()
                    .map(|t| {
                        json!({
                            "name": t["function"]["name"],
                            "description": t["function"]["description"],
                            "input_schema": t["function"]["parameters"]
                        })
                    })
                    .collect();
                if cache_breakpoints < MAX_ANTHROPIC_CACHE_BREAKPOINTS {
                    if let Some(last_tool) = anthropic_tools.last_mut().and_then(Value::as_object_mut)
                    {
                        last_tool.insert("cache_control".into(), json!({"type": "ephemeral"}));
                        cache_breakpoints += 1;
                    }
                }
                out["tools"] = json!(anthropic_tools);
            }
            if let Some((quantized_idx, tail_idx)) =
                select_history_breakpoint_indices(&turns, "assistant")
            {
                let mut attached_anchor_idx = None;
                if cache_breakpoints < MAX_ANTHROPIC_CACHE_BREAKPOINTS {
                    for idx in (0..=quantized_idx).rev() {
                        if attach_anthropic_cache_control(&mut turns[idx]) {
                            cache_breakpoints += 1;
                            attached_anchor_idx = Some(idx);
                            break;
                        }
                    }
                }
                if tail_idx != quantized_idx
                    && attached_anchor_idx != Some(tail_idx)
                    && cache_breakpoints < MAX_ANTHROPIC_CACHE_BREAKPOINTS
                {
                    if attach_anthropic_cache_control(&mut turns[tail_idx]) {
                        cache_breakpoints += 1;
                    }
                }
            }
            let _ = cache_breakpoints;
            out["messages"] = json!(turns);
            if !choice.is_null() {
                out["tool_choice"] = if choice.is_object() {
                    json!({"type":"tool","name":choice["function"]["name"]})
                } else {
                    json!({"type":match text(choice) {"required"=>"any","none"=>"none",_=>"auto"}})
                };
            }
            let effort_requests_thinking = thinking.is_none()
                && reasoning_effort.as_deref().is_some_and(|e| {
                    matches!(e, "minimal" | "low" | "medium" | "high" | "max" | "xhigh")
                });
            let effort_disables_thinking = thinking.is_none()
                && reasoning_effort
                    .as_deref()
                    .is_some_and(|e| matches!(e, "none" | "off" | "disabled"));
            if (thinking == Some("enabled") || effort_requests_thinking)
                && (choice.is_null() || choice == "auto")
            {
                let max = body["max_tokens"].as_u64().unwrap_or(0);
                if max <= 1024 {
                    if thinking == Some("enabled") {
                        return Err(invalid(
                            "Claude extended thinking requires maximum output above 1024 tokens",
                        ));
                    }
                } else {
                    let budget = match reasoning_effort.as_deref() {
                        Some("minimal" | "low") => (max / 4).max(1024).min(max - 1),
                        Some("high" | "max" | "xhigh") => {
                            (max.saturating_mul(3) / 4).max(1024).min(max - 1)
                        }
                        _ => (max / 2).max(1024).min(max - 1),
                    };
                    out["thinking"] = json!({"type":"enabled","budget_tokens":budget});
                    if let Some(obj) = out.as_object_mut() {
                        obj.remove("temperature");
                        obj.remove("top_p");
                        obj.remove("top_k");
                    }
                }
            } else if thinking.is_some() || effort_disables_thinking {
                out["thinking"] = json!({"type":"disabled"});
            }
            Ok((format!("{base}/messages"), out))
        }
        Api::Gemini | Api::VertexAi => {
            let mut turns: Vec<Value> = vec![];
            for m in conversation_messages {
                let role = if m["role"] == "assistant" {
                    "model"
                } else {
                    "user"
                };
                let mut content = if m["role"] == "tool" {
                    {
                        let mut result = json!({"functionResponse":{"name":tool_name(messages,text(&m["tool_call_id"]))?,"response":{"result":m["content"]}}});
                        if messages
                            .iter()
                            .flat_map(|m| array(&m["_native"]["gemini"]))
                            .any(|p| p["functionCall"]["id"] == m["tool_call_id"])
                        {
                            result["functionResponse"]["id"] = m["tool_call_id"].clone();
                        }
                        vec![result]
                    }
                } else if let Some(native) = m["_native"]["gemini"].as_array() {
                    native.clone()
                } else {
                    let mut p = parts(api, role, &m["content"])?;
                    if let Some(sig) = m
                        .get("thoughtSignature")
                        .or_else(|| m.get("thought_signature"))
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                    {
                        if let Some(last_part) = p.last_mut().and_then(Value::as_object_mut) {
                            last_part.insert("thoughtSignature".into(), json!(sig));
                        }
                    }
                    for call in array(&m["tool_calls"]) {
                        let mut fc_part = json!({"functionCall":{"id":call["id"],"name":call["function"]["name"],"args":arguments(&call["function"]["arguments"])?}});
                        let sig = call
                            .pointer("/extra_content/google/thoughtSignature")
                            .or_else(|| call.pointer("/extra_content/google/thought_signature"))
                            .or_else(|| call.get("thoughtSignature"))
                            .or_else(|| call.get("signature"))
                            .or_else(|| m.get("thoughtSignature"))
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty());
                        if let Some(sig) = sig {
                            fc_part["thoughtSignature"] = json!(sig);
                        }
                        p.push(fc_part);
                    }
                    p
                };
                if content.is_empty() {
                    continue;
                }
                if let Some(last) = turns.last_mut().filter(|last| last["role"] == role) {
                    last["parts"].as_array_mut().unwrap().append(&mut content);
                } else {
                    turns.push(json!({"role":role,"parts":content}));
                }
            }
            let mut effective_system = system.clone();
            if turns.is_empty() {
                if !effective_system.trim().is_empty() {
                    turns.push(json!({
                        "role": "user",
                        "parts": [{"text": effective_system}]
                    }));
                    effective_system.clear();
                } else {
                    turns.push(json!({
                        "role": "user",
                        "parts": [{"text": "[Start]"}]
                    }));
                }
            } else if turns.first().is_some_and(|t| t["role"] == "model") {
                turns.insert(
                    0,
                    json!({
                        "role": "user",
                        "parts": [{"text": "[Start]"}]
                    }),
                );
            }
            let safety_threshold = if api == Api::VertexAi {
                "OFF"
            } else {
                "BLOCK_NONE"
            };
            let mut safety_settings = vec![
                json!({"category":"HARM_CATEGORY_HARASSMENT","threshold":safety_threshold}),
                json!({"category":"HARM_CATEGORY_HATE_SPEECH","threshold":safety_threshold}),
                json!({"category":"HARM_CATEGORY_SEXUALLY_EXPLICIT","threshold":safety_threshold}),
                json!({"category":"HARM_CATEGORY_DANGEROUS_CONTENT","threshold":safety_threshold}),
            ];
            if api == Api::VertexAi {
                safety_settings.push(json!({
                    "category": "HARM_CATEGORY_CIVIC_INTEGRITY",
                    "threshold": "OFF"
                }));
            }
            let mut generation_config = json!({
                "maxOutputTokens": body["max_tokens"],
                "temperature": body["temperature"]
            });
            if !body["top_p"].is_null() {
                generation_config["topP"] = body["top_p"].clone();
            }
            if !body["top_k"].is_null() {
                generation_config["topK"] = body["top_k"].clone();
            }
            if let Some(stop) = body["stop"].as_array().filter(|s| !s.is_empty()) {
                generation_config["stopSequences"] = json!(stop);
            }
            let mut out = json!({
                "contents": turns,
                "generationConfig": generation_config,
                "safetySettings": safety_settings,
            });
            if !effective_system.trim().is_empty() {
                out["systemInstruction"] = json!({"parts":[{"text":effective_system}]});
            }
            if !tools.is_empty() {
                out["tools"] = json!([{"functionDeclarations":tools.iter().map(|t| json!({"name":t["function"]["name"],"description":t["function"]["description"],"parametersJsonSchema":t["function"]["parameters"]})).collect::<Vec<_>>()}]);
            }
            if body["toolConfig"].is_object() {
                out["toolConfig"] = body["toolConfig"].clone();
            } else if !choice.is_null() {
                out["toolConfig"] = json!({"functionCallingConfig":{"mode":match text(choice) {"none"=>"NONE","auto"=>"AUTO",_=>"ANY"}}});
                if choice.is_object() {
                    out["toolConfig"]["functionCallingConfig"]["allowedFunctionNames"] =
                        json!([choice["function"]["name"]]);
                }
            }
            if thinking.is_some() || reasoning_effort.is_some() {
                let model_lower = model.to_ascii_lowercase();
                let is_gemini_3_or_4 =
                    model_lower.contains("gemini-3") || model_lower.contains("gemini-4");
                let is_gemini_25_pro = model_lower.contains("gemini-2.5-pro");
                let is_thinking_capable = is_gemini_3_or_4
                    || model_lower.contains("gemini-2.5")
                    || model_lower.contains("thinking");
                if is_thinking_capable {
                    let explicit_disabled = thinking == Some("disabled")
                        || (thinking.is_none()
                            && reasoning_effort
                                .as_deref()
                                .is_some_and(|e| matches!(e, "none" | "off" | "disabled")));
                    if thinking == Some("disabled") && (is_gemini_3_or_4 || is_gemini_25_pro) {
                        return Err(crate::AppError::Unsupported(
                            "该 Gemini 模型不支持关闭思考，请将思考模式设为跟随接口默认".into(),
                        ));
                    }
                    out["generationConfig"]["thinkingConfig"] = if is_gemini_3_or_4 {
                        if explicit_disabled {
                            json!({"thinkingLevel": "low"})
                        } else {
                            let level = match reasoning_effort.as_deref() {
                                Some("minimal") => "minimal",
                                Some("low") => "low",
                                Some("medium") => "medium",
                                Some("high" | "max" | "xhigh") => "high",
                                _ if thinking == Some("enabled") => "high",
                                _ => "low",
                            };
                            json!({"thinkingLevel": level, "includeThoughts": true})
                        }
                    } else if explicit_disabled {
                        if is_gemini_25_pro {
                            // Gemini 2.5 Pro rejects thinkingBudget: 0 (minimum valid budget is 128).
                            json!({"thinkingBudget": 128})
                        } else {
                            json!({"thinkingBudget": 0})
                        }
                    } else {
                        let budget: i64 = match reasoning_effort.as_deref() {
                            Some("minimal" | "low") => 2048,
                            Some("medium") => 8192,
                            Some("high" | "max" | "xhigh") => -1,
                            _ => -1,
                        };
                        json!({"thinkingBudget": budget, "includeThoughts": true})
                    };
                }
            }
            let mut endpoint = gemini_endpoint(
                &base,
                model,
                if streaming {
                    "streamGenerateContent"
                } else {
                    "generateContent"
                },
            )?;
            if streaming {
                endpoint.push_str("?alt=sse");
            }
            Ok((endpoint, out))
        }
        Api::Ollama => {
            let mut turns = vec![];
            for m in messages {
                let mut out =
                    json!({"role":m["role"],"content":m["content"].as_str().unwrap_or("")});
                if m["content"].is_array() {
                    let mut images = vec![];
                    let mut texts = vec![];
                    for p in array(&m["content"]) {
                        match text(&p["type"]) {
                            "text" => texts.push(text(&p["text"])),
                            "image_url" => images.push(image_data(text(&p["image_url"]["url"]))?.1),
                            _ => return Err(invalid("Unsupported Ollama content block")),
                        }
                    }
                    out["content"] = json!(texts.join("\n"));
                    out["images"] = json!(images);
                }
                if m["role"] == "tool" {
                    out["tool_name"] = json!(tool_name(messages, text(&m["tool_call_id"]))?);
                }
                if !m["reasoning_content"].is_null() {
                    out["thinking"] = m["reasoning_content"].clone();
                }
                if let Some(calls) = m["tool_calls"].as_array() {
                    out["tool_calls"]=json!(calls.iter().map(|c| Ok(json!({"function":{"name":c["function"]["name"],"arguments":arguments(&c["function"]["arguments"])?}}))).collect::<Result<Vec<_>>>()?);
                }
                turns.push(out);
            }
            let mut out = json!({"model":model,"messages":turns,"stream":streaming,"options":{"num_predict":body["max_tokens"],"temperature":body["temperature"]}});
            if choice.is_object() || choice == "required" {
                return Err(AppError::Unsupported("Ollama native API does not support forced tool selection; use automatic tools or an OpenAI-compatible endpoint".into()));
            }
            if !tools.is_empty() && choice != "none" {
                out["tools"] = json!(tools);
            }
            if let Some(mode) = thinking {
                out["think"] = json!(mode == "enabled");
            }
            Ok((format!("{base}/api/chat"), out))
        }
        Api::ComfyUi => Err(AppError::Unsupported(
            "ComfyUI 仅用于工作流图片生成，不支持文本对话请求".into(),
        )),
    }
}

pub(super) fn response(api: Api, data: Value) -> Result<Value> {
    if !data["error"].is_null() {
        return Err(invalid("Provider returned an API error"));
    }
    if matches!(api, Api::OpenaiChat | Api::AzureOpenai) {
        return Ok(data);
    }
    let mut content = String::new();
    let mut reasoning = String::new();
    let mut calls = vec![];
    let mut native = json!({});
    let mut add_call = |id: Value, name: Value, args: Value| {
        calls.push(json!({"id":id,"type":"function","function":{"name":name,"arguments":if args.is_string(){args}else{json!(args.to_string())}}}));
    };
    match api {
        Api::OpenaiResponses => {
            if matches!(text(&data["status"]), "failed" | "incomplete" | "cancelled") {
                return Err(invalid(
                    "Responses request did not complete; check maximum output and provider status",
                ));
            }
            let output = data["output"]
                .as_array()
                .ok_or_else(|| invalid("Responses payload has no output"))?;
            native["responses"] = json!(output);
            for item in output {
                match text(&item["type"]) {
                    "message" => {
                        for part in array(&item["content"]) {
                            if part["type"] == "output_text" {
                                content.push_str(text(&part["text"]));
                            } else if part["type"] == "refusal" {
                                content.push_str(text(&part["refusal"]));
                            }
                        }
                    }
                    "reasoning" => {
                        for summary in array(&item["summary"]) {
                            let s = text(&summary["text"]);
                            if !s.is_empty() {
                                if !reasoning.is_empty() {
                                    reasoning.push('\n');
                                }
                                reasoning.push_str(s);
                            }
                        }
                    }
                    "function_call" => add_call(
                        item["call_id"].clone(),
                        item["name"].clone(),
                        item["arguments"].clone(),
                    ),
                    _ => (),
                }
            }
        }
        Api::Anthropic => {
            let blocks = data["content"]
                .as_array()
                .ok_or_else(|| invalid("Messages payload has no content"))?;
            native["anthropic"] = json!(blocks);
            for item in blocks {
                match text(&item["type"]) {
                    "text" => content.push_str(text(&item["text"])),
                    "thinking" => reasoning.push_str(text(&item["thinking"])),
                    "tool_use" => add_call(
                        item["id"].clone(),
                        item["name"].clone(),
                        item["input"].clone(),
                    ),
                    _ => (),
                }
            }
            if data["stop_reason"] == "max_tokens" {
                return Err(invalid(
                    "Claude output reached maximum tokens before completion",
                ));
            }
        }
        Api::Gemini | Api::VertexAi => {
            if let Some(block_reason) = data["promptFeedback"]["blockReason"].as_str() {
                return Err(invalid(&format!(
                    "Gemini blocked the request (blockReason: {block_reason})"
                )));
            }
            let finish_reason = text(&data["candidates"][0]["finishReason"]);
            let blocks = data["candidates"][0]["content"]["parts"]
                .as_array()
                .ok_or_else(|| {
                    if !finish_reason.is_empty() {
                        invalid(&format!(
                            "Gemini returned no content (finishReason: {finish_reason})"
                        ))
                    } else {
                        invalid("Gemini returned no content (possibly blocked by the provider)")
                    }
                })?;
            native["gemini"] = json!(blocks);
            for item in blocks {
                if item["thought"] == true {
                    reasoning.push_str(text(&item["text"]));
                } else {
                    content.push_str(text(&item["text"]));
                }
                if item["functionCall"].is_object() {
                    let c = &item["functionCall"];
                    add_call(
                        c.get("id").cloned().unwrap_or_else(|| {
                            json!(crate::interface::new_protocol_id("gemini-call"))
                        }),
                        c["name"].clone(),
                        c["args"].clone(),
                    );
                }
            }
            if !matches!(finish_reason, "" | "STOP" | "TOOL_CALLS" | "FUNCTION_CALL") {
                return Err(invalid(&format!(
                    "Gemini response stopped before normal completion (finishReason: {finish_reason})"
                )));
            }
        }
        Api::Ollama => {
            let m = &data["message"];
            if !m.is_object() {
                return Err(invalid("Ollama payload has no message"));
            }
            content = text(&m["content"]).into();
            reasoning = text(&m["thinking"]).into();
            for c in array(&m["tool_calls"]) {
                add_call(
                    json!(crate::interface::new_protocol_id("ollama-call")),
                    c["function"]["name"].clone(),
                    c["function"]["arguments"].clone(),
                );
            }
        }
        _ => unreachable!(),
    }
    let reason = if calls.is_empty() {
        "stop"
    } else {
        "tool_calls"
    };
    let mut message = json!({"role":"assistant","content":content,"_native":native});
    if !calls.is_empty() {
        message["tool_calls"] = json!(calls);
    }
    if !reasoning.is_empty() {
        message["reasoning_content"] = json!(reasoning);
    }
    let normalized_usage = if matches!(api, Api::Gemini | Api::VertexAi)
        && data["usageMetadata"].is_object()
    {
        data["usageMetadata"].clone()
    } else if api == Api::Ollama
        && (data["prompt_eval_count"].is_u64() || data["eval_count"].is_u64())
    {
        json!({
            "prompt_tokens": data["prompt_eval_count"].as_u64().unwrap_or(0),
            "completion_tokens": data["eval_count"].as_u64().unwrap_or(0),
        })
    } else {
        data["usage"].clone()
    };
    Ok(json!({
        "choices": [{"index": 0, "message": message, "finish_reason": reason}],
        "usage": normalized_usage
    }))
}

pub(super) fn embeddings_request(
    api: Api,
    url: &str,
    model: &str,
    inputs: &[&str],
) -> Result<(String, Value)> {
    let base = base(api, url);
    match api {
        Api::Anthropic => Err(AppError::Unsupported(
            "Anthropic Messages does not provide embeddings; select a separate embedding provider"
                .into(),
        )),
        Api::Gemini => Ok((
            gemini_endpoint(&base, model, "batchEmbedContents")?,
            json!({"requests":inputs.iter().map(|s|json!({"model":format!("models/{}",model.trim_start_matches("models/")),"content":{"parts":[{"text":s}]}})).collect::<Vec<_>>()}),
        )),
        Api::VertexAi => Ok((
            gemini_endpoint(&base, model, "predict")?,
            json!({"instances":inputs.iter().map(|s|json!({"content":s})).collect::<Vec<_>>()}),
        )),
        Api::Ollama => Ok((
            format!("{base}/api/embed"),
            json!({"model":model,"input":inputs,"truncate":false}),
        )),
        _ => Ok((
            format!("{base}/embeddings"),
            json!({"model":model,"input":inputs}),
        )),
    }
}
pub(super) fn embeddings_response(api: Api, data: Value) -> Result<Value> {
    if api == Api::VertexAi {
        let predictions = data["predictions"]
            .as_array()
            .ok_or_else(|| invalid("Vertex AI returned no predictions array"))?;
        return Ok(json!({
            "data": predictions
                .iter()
                .enumerate()
                .map(|(i, v)| json!({"index": i, "embedding": &v["embeddings"]["values"]}))
                .collect::<Vec<_>>()
        }));
    }
    if !matches!(api, Api::Gemini | Api::Ollama) {
        return Ok(data);
    }
    let entries = data["embeddings"]
        .as_array()
        .ok_or_else(|| invalid("Provider returned no embeddings array"))?;
    Ok(
        json!({"data":entries.iter().enumerate().map(|(i,v)|json!({"index":i,"embedding":if api==Api::Gemini{&v["values"]}else{v}})).collect::<Vec<_>>()}),
    )
}

#[cfg(test)]
mod p0_protocol_tests {
    use super::*;

    #[test]
    fn openai_responses_emits_output_text_for_assistant_and_input_text_for_user() {
        let payload = json!({
            "model": "gpt-4o",
            "max_tokens": 1024,
            "temperature": 0.7,
            "messages": [
                {"role": "system", "content": "Sys"},
                {"role": "user", "content": "Hello"},
                {"role": "assistant", "content": "Hi there!"},
                {"role": "assistant", "content": [{"type": "text", "text": "Part 2"}]},
                {"role": "user", "content": [{"type": "text", "text": "Follow-up"}]}
            ]
        });
        let (_, out) = request(Api::OpenaiResponses, "https://api.openai.com/v1", &payload).unwrap();
        let input = out["input"].as_array().unwrap();
        assert_eq!(input[0]["role"], "user");
        assert_eq!(input[0]["content"][0]["type"], "input_text");
        assert_eq!(input[1]["role"], "assistant");
        assert_eq!(input[1]["content"][0]["type"], "output_text");
        assert_eq!(input[1]["content"][0]["text"], "Hi there!");
        assert_eq!(input[2]["role"], "assistant");
        assert_eq!(input[2]["content"][0]["type"], "output_text");
        assert_eq!(input[2]["content"][0]["text"], "Part 2");
        assert_eq!(input[3]["role"], "user");
        assert_eq!(input[3]["content"][0]["type"], "input_text");
    }

    #[test]
    fn openai_responses_tightens_reasoning_model_detection_and_omits_reasoning_on_non_reasoning() {
        // Non-reasoning model starting with 'o' (e.g. omni/orca) and gpt-4o must NOT get `reasoning`
        // when thinking == "disabled", and must preserve temperature.
        for model in ["gpt-4o", "orca-mini", "omni-chat"] {
            let payload = json!({
                "model": model,
                "max_tokens": 1024,
                "temperature": 0.6,
                "thinking": {"type": "disabled"},
                "messages": [{"role": "user", "content": "hi"}]
            });
            let (_, out) =
                request(Api::OpenaiResponses, "https://api.openai.com/v1", &payload).unwrap();
            assert!(
                out.get("reasoning").is_none(),
                "{model} must not emit reasoning block"
            );
            assert_eq!(out["temperature"], json!(0.6));
        }

        // Actual reasoning models (o1, o3, o4, gpt-5) emit `reasoning` and omit `temperature`.
        for model in ["o1-preview", "o3-mini", "o4-mini", "openai/gpt-5-mini"] {
            let payload = json!({
                "model": model,
                "max_tokens": 1024,
                "temperature": 0.8,
                "thinking": {"type": "disabled"},
                "messages": [{"role": "user", "content": "hi"}]
            });
            let (_, out) =
                request(Api::OpenaiResponses, "https://api.openai.com/v1", &payload).unwrap();
            assert_eq!(out["reasoning"]["effort"], json!("none"), "{model}");
            assert!(out.get("temperature").is_none(), "{model}");
        }
    }

    #[test]
    fn leading_array_system_message_is_preserved_across_native_apis() {
        let payload = json!({
            "model": "claude-sonnet-4-20250514",
            "max_tokens": 1024,
            "temperature": 0.7,
            "messages": [
                {
                    "role": "system",
                    "content": [
                        {"type": "text", "text": "BLOCK_ONE", "cache_control": {"type": "ephemeral"}},
                        {"type": "text", "text": "BLOCK_TWO"}
                    ]
                },
                {"role": "user", "content": "Hello"}
            ]
        });

        let (_, anth) = request(Api::Anthropic, "https://api.anthropic.com", &payload).unwrap();
        let anth_sys = anth["system"][0]["text"].as_str().unwrap();
        assert!(anth_sys.contains("BLOCK_ONE") && anth_sys.contains("BLOCK_TWO"));

        let (_, resp) =
            request(Api::OpenaiResponses, "https://api.openai.com/v1", &payload).unwrap();
        let resp_sys = resp["instructions"].as_str().unwrap();
        assert!(resp_sys.contains("BLOCK_ONE") && resp_sys.contains("BLOCK_TWO"));

        for api in [Api::Gemini, Api::VertexAi] {
            let mut p = payload.clone();
            p["model"] = json!("gemini-2.5-flash");
            let (_, gem) = request(api, "https://example.invalid", &p).unwrap();
            let gem_sys = gem["systemInstruction"]["parts"][0]["text"].as_str().unwrap();
            assert!(gem_sys.contains("BLOCK_ONE") && gem_sys.contains("BLOCK_TWO"), "{api:?}");
        }
    }

    #[test]
    fn anthropic_removes_top_k_when_thinking_is_enabled() {
        let payload = json!({
            "model": "claude-sonnet-4-20250514",
            "max_tokens": 4096,
            "temperature": 0.8,
            "top_p": 0.9,
            "top_k": 40,
            "thinking": {"type": "enabled"},
            "messages": [{"role": "user", "content": "hi"}]
        });
        let (_, out) = request(Api::Anthropic, "https://api.anthropic.com", &payload).unwrap();
        assert_eq!(out["thinking"]["type"], json!("enabled"));
        assert!(out.get("temperature").is_none());
        assert!(out.get("top_p").is_none());
        assert!(out.get("top_k").is_none(), "Anthropic must remove top_k when thinking is enabled");
    }

    #[test]
    fn gemini_thinking_config_handles_case_25_pro_disabled_guard_and_non_thinking_models() {
        // 1. Uppercase GEMINI-3-PRO still uses thinkingLevel, not thinkingBudget.
        let upper_g3 = json!({
            "model": "GEMINI-3-PRO",
            "max_tokens": 2048,
            "reasoning_effort": "high",
            "messages": [{"role": "user", "content": "hi"}]
        });
        let (_, out_g3) =
            request(Api::Gemini, "https://generativelanguage.googleapis.com", &upper_g3).unwrap();
        assert_eq!(
            out_g3["generationConfig"]["thinkingConfig"],
            json!({"thinkingLevel": "high", "includeThoughts": true})
        );

        // 2. GEMINI-2.5-PRO with reasoning_effort: none/off/disabled NEVER emits thinkingBudget: 0.
        for effort in ["none", "off", "disabled"] {
            let p = json!({
                "model": "GEMINI-2.5-PRO",
                "max_tokens": 2048,
                "reasoning_effort": effort,
                "messages": [{"role": "user", "content": "hi"}]
            });
            let (_, out) =
                request(Api::Gemini, "https://generativelanguage.googleapis.com", &p).unwrap();
            let budget = out["generationConfig"]["thinkingConfig"]["thinkingBudget"]
                .as_i64()
                .expect("2.5-pro thinkingBudget");
            assert!(
                budget > 0,
                "gemini-2.5-pro with reasoning_effort={effort} must never emit thinkingBudget: 0, got {budget}"
            );
        }

        // Explicit thinking: disabled on uppercase GEMINI-2.5-PRO returns Unsupported.
        let p_dis = json!({
            "model": "GEMINI-2.5-PRO",
            "max_tokens": 2048,
            "thinking": {"type": "disabled"},
            "messages": [{"role": "user", "content": "hi"}]
        });
        assert!(matches!(
            request(Api::Gemini, "https://generativelanguage.googleapis.com", &p_dis),
            Err(crate::AppError::Unsupported(_))
        ));

        // 3. Non-thinking Gemini 1.5 / 2.0 models must NOT receive thinkingConfig even when reasoning_effort is set.
        for non_think in ["gemini-1.5-pro", "gemini-2.0-flash", "GEMINI-2.0-PRO"] {
            let p = json!({
                "model": non_think,
                "max_tokens": 2048,
                "reasoning_effort": "medium",
                "messages": [{"role": "user", "content": "hi"}]
            });
            let (_, out) =
                request(Api::Gemini, "https://generativelanguage.googleapis.com", &p).unwrap();
            assert!(
                out["generationConfig"].get("thinkingConfig").is_none(),
                "{non_think} must not emit thinkingConfig"
            );
        }

        // Explicit thinking model (e.g. gemini-2.0-flash-thinking-exp) IS allowed to emit thinkingConfig.
        let think_exp = json!({
            "model": "gemini-2.0-flash-thinking-exp",
            "max_tokens": 2048,
            "reasoning_effort": "low",
            "messages": [{"role": "user", "content": "hi"}]
        });
        let (_, out_exp) =
            request(Api::Gemini, "https://generativelanguage.googleapis.com", &think_exp).unwrap();
        assert_eq!(
            out_exp["generationConfig"]["thinkingConfig"]["thinkingBudget"],
            json!(2048)
        );
    }
}
