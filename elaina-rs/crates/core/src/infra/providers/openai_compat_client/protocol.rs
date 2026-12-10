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
fn parts(api: Api, content: &Value) -> Result<Vec<Value>> {
    if let Some(s) = content.as_str() {
        return Ok(if s.is_empty() {
            vec![]
        } else {
            vec![match api {
                Api::Gemini | Api::VertexAi => json!({"text":s}),
                Api::OpenaiResponses => {
                    json!({"type":"input_text","text":s})
                }
                _ => json!({"type":"text","text":s}),
            }]
        });
    }
    array(content).iter().map(|part| match text(&part["type"]) {
        "text" => Ok(match api {
            Api::Gemini | Api::VertexAi => json!({"text":part["text"]}),
            Api::OpenaiResponses => json!({"type":"input_text","text":part["text"]}),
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
        .map(|m| text(&m["content"]))
        .filter(|s| !s.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    let conversation_messages = &messages[leading_system_count..];
    let tools = array(&body["tools"]);
    let choice = &body["tool_choice"];
    let thinking = body["thinking"]["type"].as_str();
    match api {
        Api::OpenaiChat | Api::AzureOpenai => {
            let mut body = body.clone();
            if let Some(obj) = body.as_object_mut() {
                // OpenAI / DeepSeek Chat Completions reject Gemini-only `top_k`.
                obj.remove("top_k");
            }
            for message in body["messages"].as_array_mut().into_iter().flatten() {
                message.as_object_mut().map(|m| m.remove("_native"));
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
                let content = parts(api, &m["content"])?;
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
            if thinking.is_some() {
                out["reasoning"] =
                    json!({"effort":if thinking == Some("enabled") {"medium"} else {"none"}});
            } else if !(model.starts_with('o') || model.starts_with("gpt-5")) {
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
                    let mut p = parts(api, &m["content"])?;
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
            let mut out = json!({"model":model,"system":system,"messages":turns,"max_tokens":body["max_tokens"],"temperature":body["temperature"].as_f64().unwrap_or(0.7).min(1.0),"stream":streaming});
            if !body["top_p"].is_null() {
                out["top_p"] = body["top_p"].clone();
            }
            if let Some(top_k) = body["top_k"].as_u64().filter(|&v| v > 0) {
                out["top_k"] = json!(top_k);
            }
            if let Some(stop) = body["stop"].as_array().filter(|s| !s.is_empty()) {
                out["stop_sequences"] = json!(stop);
            }
            if !tools.is_empty() {
                out["tools"] = json!(tools.iter().map(|t| json!({"name":t["function"]["name"],"description":t["function"]["description"],"input_schema":t["function"]["parameters"]})).collect::<Vec<_>>());
            }
            if !choice.is_null() {
                out["tool_choice"] = if choice.is_object() {
                    json!({"type":"tool","name":choice["function"]["name"]})
                } else {
                    json!({"type":match text(choice) {"required"=>"any","none"=>"none",_=>"auto"}})
                };
            }
            if thinking == Some("enabled") && (choice.is_null() || choice == "auto") {
                let max = body["max_tokens"].as_u64().unwrap_or(0);
                if max <= 1024 {
                    return Err(invalid(
                        "Claude extended thinking requires maximum output above 1024 tokens",
                    ));
                }
                out["thinking"] =
                    json!({"type":"enabled","budget_tokens":(max / 2).max(1024).min(max - 1)});
                if let Some(obj) = out.as_object_mut() {
                    obj.remove("temperature");
                    obj.remove("top_p");
                }
            } else if thinking.is_some() {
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
                    let mut p = parts(api, &m["content"])?;
                    for call in array(&m["tool_calls"]) {
                        p.push(json!({"functionCall":{"id":call["id"],"name":call["function"]["name"],"args":arguments(&call["function"]["arguments"])?}}));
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
            if !system.trim().is_empty() {
                out["systemInstruction"] = json!({"parts":[{"text":system}]});
            }
            if !tools.is_empty() {
                out["tools"] = json!([{"functionDeclarations":tools.iter().map(|t| json!({"name":t["function"]["name"],"description":t["function"]["description"],"parametersJsonSchema":t["function"]["parameters"]})).collect::<Vec<_>>()}]);
            }
            if !choice.is_null() {
                out["toolConfig"] = json!({"functionCallingConfig":{"mode":match text(choice) {"none"=>"NONE","auto"=>"AUTO",_=>"ANY"}}});
                if choice.is_object() {
                    out["toolConfig"]["functionCallingConfig"]["allowedFunctionNames"] =
                        json!([choice["function"]["name"]]);
                }
            }
            if let Some(mode) = thinking {
                let is_gemini_3_or_4 = model.contains("gemini-3") || model.contains("gemini-4");
                if mode == "disabled" && (is_gemini_3_or_4 || model.contains("gemini-2.5-pro")) {
                    return Err(crate::AppError::Unsupported(
                        "该 Gemini 模型不支持关闭思考，请将思考模式设为跟随接口默认".into(),
                    ));
                }
                out["generationConfig"]["thinkingConfig"] = if is_gemini_3_or_4 {
                    json!({"thinkingLevel":if mode == "enabled" {"high"} else {"low"}})
                } else {
                    json!({"thinkingBudget":if mode == "enabled" {-1} else {0}})
                };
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
            if !matches!(finish_reason, "" | "STOP") {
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
