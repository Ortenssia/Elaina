//! Multi-provider Images API (OpenAI-compatible `/images/generations` & `/images/edits`,
//! plus native Google Gemini & Vertex AI `:generateContent` / Imagen `:predict`).
//! Provider selection belongs to RuntimeConfig (or explicit route override).
use super::auxiliary_http::{bounded_body, client, http_url};
use super::comfyui_image::{
    generate_comfyui_image, normalize_comfy_base_url, parse_comfy_size,
};
use super::key_pool;
use super::openai_compat_client::protocol;
use crate::infra::loader::config::{ProviderApiType, ProviderConfig, RuntimeConfig};
use crate::{AppError, Result};
use base64::Engine;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{net::IpAddr, time::Duration};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceImageInput {
    pub slot_id: String,
    pub file_name: String,
    pub mime_type: &'static str,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawingRoute {
    pub provider: String,
    pub model: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DrawingOptions {
    pub size: Option<String>,
    pub quality: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub negative_prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comfy_workflow_json: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
}

pub(super) const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
pub struct GeneratedImage {
    pub bytes: Vec<u8>,
    pub extension: &'static str,
}

pub fn endpoint(base: &str) -> Result<Url> {
    let mut url = http_url(base)?;
    if url.query().is_some() {
        return Err(AppError::Config("图片接口地址不能包含查询参数".into()));
    }
    let path = url.path().trim_end_matches('/');
    let path = if path.ends_with("/images/generations") {
        path.to_string()
    } else if path.is_empty() {
        "/v1/images/generations".into()
    } else {
        format!("{path}/images/generations")
    };
    url.set_path(&path);
    Ok(url)
}

/// Derive `/v1/images/edits` endpoint alongside `/v1/images/generations`.
pub fn edits_endpoint(base: &str) -> Result<Url> {
    let mut gen_url = endpoint(base)?;
    let edit_path = gen_url
        .path()
        .trim_end_matches('/')
        .strip_suffix("/images/generations")
        .map(|prefix| format!("{prefix}/images/edits"))
        .unwrap_or_else(|| "/v1/images/edits".to_string());
    gen_url.set_path(&edit_path);
    Ok(gen_url)
}

fn prepare_primary_snapshot(config: &RuntimeConfig) -> Result<(RuntimeConfig, DrawingRoute)> {
    let route = &config.image_primary;
    if !route.is_enabled() {
        return Err(AppError::Config(
            "绘图未启用，请在魔力回路中选择图片生成模型。".into(),
        ));
    }
    // Keep the established character caller's trimmed input and auxiliary
    // client's historical 10..180-second timeout behavior.
    let mut snapshot = config.clone();
    let provider = snapshot
        .providers
        .get_mut(&route.provider)
        .ok_or_else(|| AppError::Config("绘图供应商不存在，请重新选择模型。".into()))?;
    let timeout = route_timeout(provider, &route.model).clamp(10, 180);
    provider.timeout_seconds = timeout;
    if let Some(parameters) = provider.model_parameters.get_mut(&route.model) {
        parameters.timeout_seconds = Some(timeout);
    }
    Ok((
        snapshot,
        DrawingRoute {
            provider: route.provider.clone(),
            model: route.model.clone(),
        },
    ))
}

pub async fn generate(config: &RuntimeConfig, prompt: &str) -> Result<GeneratedImage> {
    let (snapshot, route) = prepare_primary_snapshot(config)?;
    generate_for_route(&snapshot, &route, &DrawingOptions::default(), prompt.trim()).await
}

pub async fn generate_primary_with_references(
    config: &RuntimeConfig,
    prompt: &str,
    references: &[ReferenceImageInput],
) -> Result<GeneratedImage> {
    let (snapshot, route) = prepare_primary_snapshot(config)?;
    generate_with_references(
        &snapshot,
        &route,
        &DrawingOptions::default(),
        prompt.trim(),
        references,
    )
    .await
}

/// Validate without network or persistence so the owned ledger can reject
/// malformed/unsupported routes before acknowledging a queued generation.
pub fn validate_request(
    config: &RuntimeConfig,
    route: &DrawingRoute,
    options: &DrawingOptions,
    prompt: &str,
) -> Result<()> {
    for (value, limit) in [(&route.provider, 128usize), (&route.model, 512usize)] {
        if value.trim().is_empty()
            || value.trim() != value
            || value.len() > limit
            || value.chars().any(char::is_control)
        {
            return Err(AppError::Config(
                "绘图需要完整的供应商和模型；长度上限分别为128与512字节".into(),
            ));
        }
    }
    if prompt.trim().is_empty() || prompt.chars().count() > 12000 || prompt.contains('\0') {
        return Err(AppError::Config(
            "绘图描述需要1–12000个字符，且不能包含NUL；内容未截断".into(),
        ));
    }
    let provider = config
        .providers
        .get(&route.provider)
        .ok_or_else(|| AppError::Config("绘图供应商不存在，请重新选择模型。".into()))?;
    validate_options_for_api(provider.api_type, options)?;
    if !matches!(
        provider.api_type,
        ProviderApiType::OpenaiChat
            | ProviderApiType::OpenaiResponses
            | ProviderApiType::Gemini
            | ProviderApiType::VertexAi
            | ProviderApiType::ComfyUi
    ) {
        return Err(AppError::Unsupported(
            "图片生成目前支持 OpenAI 兼容接口、Google Gemini、Vertex AI 与 ComfyUI 工作流接口。".into(),
        ));
    }
    if provider.api_type == ProviderApiType::ComfyUi {
        normalize_comfy_base_url(&provider.base_url)?;
        if options
            .comfy_workflow_json
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_none()
        {
            return Err(AppError::Config(
                "ComfyUI 出图需要指定工作流 JSON，请在「本幕插画工坊」导入或选择工作流模板。".into(),
            ));
        }
    } else if matches!(
        provider.api_type,
        ProviderApiType::Gemini | ProviderApiType::VertexAi
    ) {
        google_image_endpoint(provider.api_type, &provider.base_url, &route.model)?;
    } else {
        endpoint(&provider.base_url)?;
    }
    if !(1..=900).contains(&route_timeout(provider, &route.model)) {
        return Err(AppError::Config(
            "绘图模型有效超时须为1–900秒；请调整共享供应商或模型超时设置".into(),
        ));
    }
    Ok(())
}

/// One explicit Images API request using the admitted configuration snapshot.
/// Literal prompts/options never inherit image_primary or retry another route.
pub async fn generate_for_route(
    config: &RuntimeConfig,
    route: &DrawingRoute,
    options: &DrawingOptions,
    prompt: &str,
) -> Result<GeneratedImage> {
    validate_request(config, route, options, prompt)?;
    let provider = config
        .providers
        .get(&route.provider)
        .expect("validated provider");
    if provider.api_type == ProviderApiType::ComfyUi {
        let timeout = route_timeout(provider, &route.model);
        return generate_comfyui_image(provider, options, prompt, &[], timeout).await;
    }
    if matches!(
        provider.api_type,
        ProviderApiType::Gemini | ProviderApiType::VertexAi
    ) {
        return generate_google_image(provider, &route.model, options, prompt, &[]).await;
    }
    let url = endpoint(&provider.base_url)?;
    let timeout = route_timeout(provider, &route.model);
    let mut body = json!({"model":route.model,"prompt":prompt,"n":1});
    if let Some(size) = options.size.as_deref().filter(|value| *value != "auto") {
        body["size"] = json!(size);
    }
    if let Some(quality) = options.quality.as_deref().filter(|value| *value != "auto") {
        body["quality"] = json!(quality);
    }
    let pool = provider.effective_api_keys();
    let candidates = key_pool::ordered_candidates(&provider.base_url, &pool, provider.api_key_strategy);
    let total = candidates.len();
    let http_client = client(timeout.into())?;
    for (idx, (_slot, candidate_key)) in candidates.into_iter().enumerate() {
        let mut request = http_client
            .post(url.clone())
            .timeout(Duration::from_secs(timeout.into()))
            .json(&body);
        if !candidate_key.is_empty() {
            request = request.bearer_auth(&candidate_key);
        }
        // Only rotate on pre-execution key/rate-limit rejections (401/402/403/429);
        // never retry 5xx/timeouts so paid image generation cannot double-bill.
        let response = request
            .send()
            .await
            .map_err(|_| AppError::Api("图片生成请求失败或超时，请检查接口后再试。".into()))?;
        let status = response.status();
        if key_pool::is_key_failover_status(status, false) {
            key_pool::mark_key_failed(&provider.base_url, &candidate_key, Some(status.as_u16()));
            if idx + 1 < total {
                continue;
            }
        } else if status.is_success() {
            key_pool::mark_key_succeeded(&provider.base_url, &candidate_key);
        }
        return parse_image_response(&url, response).await;
    }
    Err(AppError::Api("图片生成在所有密钥上均失败，请检查密钥配额。".into()))
}

/// Generate with attached official Settei sheets via `/v1/images/edits` when supported;
/// transparently falls back to `generate_for_route` if `references` is empty, the model does
/// not accept image edits, or the gateway returns HTTP 404/405/501 for `/images/edits`.
pub async fn generate_with_references(
    config: &RuntimeConfig,
    route: &DrawingRoute,
    options: &DrawingOptions,
    prompt: &str,
    references: &[ReferenceImageInput],
) -> Result<GeneratedImage> {
    validate_request(config, route, options, prompt)?;
    let provider = config
        .providers
        .get(&route.provider)
        .expect("validated provider");
    if provider.api_type == ProviderApiType::ComfyUi {
        let timeout = route_timeout(provider, &route.model);
        return generate_comfyui_image(provider, options, prompt, references, timeout).await;
    }
    if matches!(
        provider.api_type,
        ProviderApiType::Gemini | ProviderApiType::VertexAi
    ) {
        return generate_google_image(provider, &route.model, options, prompt, references).await;
    }
    if references.is_empty() || !model_supports_reference_edits(&route.model) {
        return generate_for_route(config, route, options, prompt).await;
    }

    let url = edits_endpoint(&provider.base_url)?;
    let timeout = route_timeout(provider, &route.model);
    let (content_type, body) = build_rfc7578_edits_multipart(&route.model, options, prompt, references);
    let pool = provider.effective_api_keys();
    let candidates = key_pool::ordered_candidates(&provider.base_url, &pool, provider.api_key_strategy);
    let total = candidates.len();
    let http_client = client(timeout.into())?;
    for (idx, (_slot, candidate_key)) in candidates.into_iter().enumerate() {
        let mut request = http_client
            .post(url.clone())
            .timeout(Duration::from_secs(timeout.into()))
            .header(reqwest::header::CONTENT_TYPE, &content_type)
            .body(body.clone());
        if !candidate_key.is_empty() {
            request = request.bearer_auth(&candidate_key);
        }

        let response = request
            .send()
            .await
            .map_err(|_| AppError::Api("多参考图生图请求失败或超时，请检查接口后再试。".into()))?;
        let status = response.status();
        if key_pool::is_key_failover_status(status, false) {
            key_pool::mark_key_failed(&provider.base_url, &candidate_key, Some(status.as_u16()));
            if idx + 1 < total {
                continue;
            }
        } else if status.is_success() {
            key_pool::mark_key_succeeded(&provider.base_url, &candidate_key);
        }
        if matches!(
            status,
            reqwest::StatusCode::NOT_FOUND
                | reqwest::StatusCode::METHOD_NOT_ALLOWED
                | reqwest::StatusCode::NOT_IMPLEMENTED
        ) {
            return generate_for_route(config, route, options, prompt).await;
        }
        return parse_image_response(&url, response).await;
    }
    Err(AppError::Api("多参考图生图在所有密钥上均失败，请检查密钥配额。".into()))
}

async fn parse_image_response(request_url: &Url, response: reqwest::Response) -> Result<GeneratedImage> {
    let raw = bounded_body(response, 24 * 1024 * 1024).await?;
    let value: Value = serde_json::from_slice(&raw)?;
    let item = value["data"]
        .as_array()
        .and_then(|items| items.first())
        .ok_or_else(|| AppError::Api("图片接口没有返回图片".into()))?;
    let bytes = if let Some(encoded) = item["b64_json"].as_str() {
        if encoded.len() > MAX_IMAGE_BYTES.div_ceil(3) * 4 {
            return Err(AppError::Api("生成图片超过16 MiB限制".into()));
        }
        base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .map_err(|_| AppError::Api("图片接口返回了无效的 Base64 图片".into()))?
    } else if let Some(raw_url) = item["url"].as_str() {
        download(request_url, raw_url).await?
    } else {
        return Err(AppError::Api(
            "图片接口需返回 data[].b64_json 或 data[].url".into(),
        ));
    };
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(AppError::Api("生成图片超过 16 MiB 限制".into()));
    }
    let extension = raster_extension(&bytes)?;
    Ok(GeneratedImage { bytes, extension })
}

fn is_google_imagen_model(model: &str) -> bool {
    model.to_ascii_lowercase().contains("imagen")
}

pub fn google_image_endpoint(api: ProviderApiType, base_url: &str, model: &str) -> Result<Url> {
    let parsed = http_url(base_url)?;
    if parsed.query().is_some() {
        return Err(AppError::Config("图片接口地址不能包含查询参数".into()));
    }
    let normalized_base = protocol::base(api, base_url);
    let method = if is_google_imagen_model(model) {
        "predict"
    } else {
        "generateContent"
    };
    let raw = protocol::gemini_endpoint(&normalized_base, model, method)?;
    http_url(&raw)
}

fn map_size_to_gemini_aspect_ratio(size: Option<&str>) -> Option<&'static str> {
    match size? {
        "1024x1024" => Some("1:1"),
        "1536x1024" => Some("3:2"),
        "1024x1536" => Some("2:3"),
        "1792x1024" => Some("16:9"),
        "1024x1792" => Some("9:16"),
        _ => None,
    }
}

fn map_size_to_imagen_aspect_ratio(size: Option<&str>) -> Option<&'static str> {
    match size? {
        "1024x1024" => Some("1:1"),
        "1536x1024" => Some("4:3"),
        "1024x1536" => Some("3:4"),
        "1792x1024" => Some("16:9"),
        "1024x1792" => Some("9:16"),
        _ => None,
    }
}

async fn generate_google_image(
    provider: &ProviderConfig,
    model: &str,
    options: &DrawingOptions,
    prompt: &str,
    references: &[ReferenceImageInput],
) -> Result<GeneratedImage> {
    let url = google_image_endpoint(provider.api_type, &provider.base_url, model)?;
    let timeout = route_timeout(provider, model);
    let http = client(timeout.into())?;
    let is_imagen = is_google_imagen_model(model);

    let body = if is_imagen {
        let mut params = json!({ "sampleCount": 1 });
        if let Some(ar) = map_size_to_imagen_aspect_ratio(options.size.as_deref()) {
            params["aspectRatio"] = json!(ar);
        }
        json!({
            "instances": [{ "prompt": prompt }],
            "parameters": params,
        })
    } else {
        let mut parts = Vec::with_capacity(references.len().min(4) + 1);
        for reference in references.iter().take(4) {
            parts.push(json!({
                "inlineData": {
                    "mimeType": reference.mime_type,
                    "data": base64::engine::general_purpose::STANDARD.encode(&reference.bytes),
                }
            }));
        }
        parts.push(json!({ "text": prompt }));
        let mut gen_cfg = json!({
            "responseModalities": ["TEXT", "IMAGE"],
        });
        if let Some(ar) = map_size_to_gemini_aspect_ratio(options.size.as_deref()) {
            gen_cfg["imageConfig"] = json!({ "aspectRatio": ar });
        }
        json!({
            "contents": [{ "role": "user", "parts": parts }],
            "generationConfig": gen_cfg,
            "safetySettings": [
                { "category": "HARM_CATEGORY_HARASSMENT", "threshold": "OFF" },
                { "category": "HARM_CATEGORY_HATE_SPEECH", "threshold": "OFF" },
                { "category": "HARM_CATEGORY_SEXUALLY_EXPLICIT", "threshold": "OFF" },
                { "category": "HARM_CATEGORY_DANGEROUS_CONTENT", "threshold": "OFF" },
                { "category": "HARM_CATEGORY_CIVIC_INTEGRITY", "threshold": "OFF" },
            ],
        })
    };

    let pool = provider.effective_api_keys();
    let candidates = key_pool::ordered_candidates(&provider.base_url, &pool, provider.api_key_strategy);
    let total = candidates.len();
    for (idx, (_slot, candidate_key)) in candidates.into_iter().enumerate() {
        let builder = http
            .post(url.clone())
            .timeout(Duration::from_secs(timeout.into()))
            .json(&body);
        let (request, _dynamic_secret) =
            match protocol::apply_auth(&http, provider.api_type, builder, &candidate_key).await {
                Ok(pair) => pair,
                Err(err) => {
                    key_pool::mark_key_failed(&provider.base_url, &candidate_key, None);
                    if idx + 1 < total {
                        continue;
                    }
                    return Err(err);
                }
            };

        // Only rotate on pre-execution key/rate-limit rejections (401/402/403/429);
        // never auto-retry 5xx/timeouts on paid image generation.
        let response = request
            .send()
            .await
            .map_err(|_| AppError::Api("Google / Vertex 图片生成请求失败或超时，请检查接口后再试。".into()))?;
        let status = response.status();
        if key_pool::is_key_failover_status(status, false) {
            key_pool::mark_key_failed(&provider.base_url, &candidate_key, Some(status.as_u16()));
            if idx + 1 < total {
                continue;
            }
        } else if status.is_success() {
            key_pool::mark_key_succeeded(&provider.base_url, &candidate_key);
        }
        return parse_google_image_response(is_imagen, response).await;
    }
    Err(AppError::Api("Google / Vertex 图片生成在所有密钥上均失败，请检查密钥配额。".into()))
}

async fn parse_google_image_response(
    is_imagen: bool,
    response: reqwest::Response,
) -> Result<GeneratedImage> {
    let raw = bounded_body(response, 24 * 1024 * 1024).await?;
    let value: Value = serde_json::from_slice(&raw)?;

    let encoded = if is_imagen {
        value["predictions"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|item| item["bytesBase64Encoded"].as_str())
            .or_else(|| {
                value["generatedImages"]
                    .as_array()
                    .and_then(|arr| arr.first())
                    .and_then(|item| item["image"]["imageBytes"].as_str())
            })
    } else {
        value["candidates"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|cand| {
                cand["content"]["parts"]
                    .as_array()
                    .into_iter()
                    .flatten()
            })
            .find_map(|part| {
                let inline = part.get("inlineData").or_else(|| part.get("inline_data"))?;
                let mime = inline
                    .get("mimeType")
                    .or_else(|| inline.get("mime_type"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if !mime.is_empty() && !mime.to_ascii_lowercase().starts_with("image/") {
                    return None;
                }
                inline
                    .get("data")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
            })
    };

    let Some(encoded) = encoded else {
        let reason = value["promptFeedback"]["blockReason"]
            .as_str()
            .or_else(|| {
                value["candidates"]
                    .as_array()
                    .and_then(|arr| arr.first())
                    .and_then(|c| c["finishReason"].as_str())
            });
        return Err(AppError::Api(match reason {
            Some(r) => format!("Google / Vertex 图片接口未返回图片（原因：{r}）"),
            None => "Google / Vertex 图片接口没有返回图片数据，请确认所选模型支持生图".into(),
        }));
    };

    if encoded.len() > MAX_IMAGE_BYTES.div_ceil(3) * 4 {
        return Err(AppError::Api("生成图片超过16 MiB限制".into()));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| AppError::Api("Google / Vertex 图片接口返回了无效的 Base64 图片".into()))?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(AppError::Api("生成图片超过 16 MiB 限制".into()));
    }
    let extension = raster_extension(&bytes)?;
    Ok(GeneratedImage { bytes, extension })
}

fn model_supports_reference_edits(model: &str) -> bool {
    let m = model.to_ascii_lowercase();
    m.contains("gpt-image")
        || m.contains("kontext")
        || m.contains("gemini")
        || m.contains("seedream")
        || m.contains("qwen-image")
}

/// Zero-dependency RFC 7578 multipart builder (`image[]` array for multi-reference edits).
fn build_rfc7578_edits_multipart(
    model: &str,
    options: &DrawingOptions,
    prompt: &str,
    references: &[ReferenceImageInput],
) -> (String, Vec<u8>) {
    let mut seed = Sha256::new();
    seed.update(model.as_bytes());
    seed.update(prompt.as_bytes());
    let boundary = format!("----ElainaSetteiBoundary{:x}", seed.finalize());
    let mut buf = Vec::with_capacity(64 * 1024);

    let push_text = |buf: &mut Vec<u8>, name: &str, val: &str| {
        buf.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        buf.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{val}\r\n").as_bytes(),
        );
    };

    push_text(&mut buf, "model", model);
    push_text(&mut buf, "prompt", prompt);
    push_text(&mut buf, "n", "1");
    if let Some(size) = options.size.as_deref().filter(|v| *v != "auto") {
        push_text(&mut buf, "size", size);
    }
    if let Some(quality) = options.quality.as_deref().filter(|v| *v != "auto") {
        push_text(&mut buf, "quality", quality);
    }

    let field_name = if references.len() > 1 { "image[]" } else { "image" };
    for r in references.iter().take(4) {
        let safe_name: String = r
            .file_name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
            .collect();
        buf.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        buf.extend_from_slice(
            format!(
                "Content-Disposition: form-data; name=\"{field_name}\"; filename=\"{safe_name}\"\r\nContent-Type: {}\r\n\r\n",
                r.mime_type
            )
            .as_bytes(),
        );
        buf.extend_from_slice(&r.bytes);
        buf.extend_from_slice(b"\r\n");
    }
    buf.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), buf)
}

fn route_timeout(provider: &ProviderConfig, model: &str) -> u32 {
    provider
        .model_parameters
        .get(model)
        .and_then(|parameters| parameters.timeout_seconds)
        .unwrap_or(provider.timeout_seconds)
}

#[cfg(test)]
#[path = "image_generation_tests.rs"]
mod route_tests;

#[cfg(test)]
mod settei_ext_tests {
    use super::*;
    use base64::Engine;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn derives_edits_endpoint_from_v1_base() {
        assert_eq!(
            edits_endpoint("https://api.example.com/v1").unwrap().as_str(),
            "https://api.example.com/v1/images/edits"
        );
        assert_eq!(
            edits_endpoint("https://api.example.com/proxy/v1/images/generations")
                .unwrap()
                .as_str(),
            "https://api.example.com/proxy/v1/images/edits"
        );
    }

    #[tokio::test]
    async fn edits_endpoint_posts_multipart_and_falls_back_on_404() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let mut saw_edits = false;
            let mut saw_generations = false;
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut req = Vec::new();
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).await.unwrap();
                req.extend_from_slice(&buf[..n]);
                let head = String::from_utf8_lossy(&req);
                let resp = if head.starts_with("POST /v1/images/edits") {
                    saw_edits = true;
                    "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        .to_string()
                } else {
                    saw_generations = true;
                    let body = serde_json::json!({
                        "data": [{
                            "b64_json": base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x06\x00\x00\x00\x1f\x15c4")
                        }]
                    })
                    .to_string();
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                        body.len(),
                        body
                    )
                };
                stream.write_all(resp.as_bytes()).await.unwrap();
            }
            (saw_edits, saw_generations)
        });

        let mut config = RuntimeConfig::default();
        config.providers.insert(
            "fx".into(),
            ProviderConfig {
                base_url: format!("http://{addr}/v1"),
                api_key: String::new(),
                api_keys: Vec::new(),
                api_key_strategy: Default::default(),
                timeout_seconds: 5,
                model_parameters: Default::default(),
                enabled_models: Vec::new(),
                api_type: ProviderApiType::OpenaiChat,
                max_tokens: 1024,
                temperature: 0.0,
            },
        );
        let route = DrawingRoute {
            provider: "fx".into(),
            model: "gpt-image-1".into(),
        };
        let refs = vec![ReferenceImageInput {
            slot_id: "face_expression_anchor".into(),
            file_name: "ref.png".into(),
            mime_type: "image/png",
            bytes: b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR".to_vec(),
        }];
        let out = generate_with_references(
            &config,
            &route,
            &DrawingOptions::default(),
            "elaina portrait",
            &refs,
        )
        .await
        .unwrap();
        assert_eq!(out.extension, "png");
        let (saw_edits, saw_generations) = server.await.unwrap();
        assert!(saw_edits && saw_generations);
    }
}
fn validate_options_for_api(api_type: ProviderApiType, options: &DrawingOptions) -> Result<()> {
    if api_type == ProviderApiType::ComfyUi {
        parse_comfy_size(options.size.as_deref())?;
        return Ok(());
    }
    if options.size.as_deref().is_some_and(|value| {
        !matches!(
            value,
            "auto" | "1024x1024" | "1024x1536" | "1536x1024" | "1024x1792" | "1792x1024"
        )
    }) || options.quality.as_deref().is_some_and(|value| {
        !matches!(
            value,
            "auto" | "low" | "medium" | "high" | "standard" | "hd"
        )
    }) {
        return Err(AppError::Config("不支持的绘图尺寸或质量选项".into()));
    }
    Ok(())
}

// Cross-host image downloads are unauthenticated, public-only and DNS-pinned.
// An explicitly configured local image service may return a same-origin URL.
async fn download(provider: &Url, raw: &str) -> Result<Vec<u8>> {
    let url = http_url(raw)?;
    let client = if provider.origin() == url.origin() {
        client(60)?
    } else {
        if url.scheme() != "https" {
            return Err(AppError::Api("跨站图片下载需要 HTTPS".into()));
        }
        let host = url
            .host_str()
            .ok_or_else(|| AppError::Api("图片下载地址无效".into()))?;
        let addrs = tokio::time::timeout(
            Duration::from_secs(10),
            tokio::net::lookup_host((host, url.port_or_known_default().unwrap_or(443))),
        )
        .await
        .map_err(|_| AppError::Api("图片下载地址解析超时".into()))?
        .map_err(|_| AppError::Api("图片下载地址解析失败".into()))?
        .collect::<Vec<_>>();
        if addrs.is_empty() || addrs.iter().any(|addr| !public_ip(addr.ip())) {
            return Err(AppError::Api("图片下载地址必须指向公共网络".into()));
        }
        reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .resolve_to_addrs(host, &addrs)
            .build()?
    };
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|_| AppError::Api("生成图片下载失败".into()))?;
    bounded_body(response, MAX_IMAGE_BYTES).await
}

fn public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, _, _] = v4.octets();
            !v4.is_private()
                && !v4.is_loopback()
                && !v4.is_link_local()
                && !v4.is_broadcast()
                && !v4.is_documentation()
                && !v4.is_unspecified()
                && !v4.is_multicast()
                && a != 0
                && a < 240
                && !(a == 100 && (64..=127).contains(&b))
                && !(a == 198 && (b == 18 || b == 19))
                && !(a == 192 && b == 0)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return public_ip(IpAddr::V4(v4));
            }
            // Allow global unicast only; excludes local/unspecified/multicast.
            let s = v6.segments();
            (s[0] & 0xe000) == 0x2000
                && !(s[0] == 0x2001 && s[1] < 0x0200)
                && !(s[0] == 0x2001 && s[1] == 0x0db8)
                && s[0] != 0x2002
        }
    }
}

pub(super) fn raster_extension(bytes: &[u8]) -> Result<&'static str> {
    // Reject HTML, SVG and arbitrary files even when the service labels them image/*.
    if bytes.len() >= 33 && bytes.starts_with(b"\x89PNG\r\n\x1a\n") && &bytes[12..16] == b"IHDR" {
        return Ok("png");
    }
    if bytes.len() >= 4 && bytes.starts_with(&[0xff, 0xd8, 0xff]) && bytes.ends_with(&[0xff, 0xd9])
    {
        return Ok("jpg");
    }
    if bytes.len() >= 20 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Ok("webp");
    }
    Err(AppError::Api(
        "图片接口没有返回受支持的 PNG、JPEG 或 WebP 文件".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_and_download_validation() {
        assert_eq!(
            endpoint("https://example.com").unwrap().path(),
            "/v1/images/generations"
        );
        assert_eq!(
            endpoint("https://example.com/compatible/v1/")
                .unwrap()
                .path(),
            "/compatible/v1/images/generations"
        );
        assert_eq!(
            endpoint("https://example.com/v1/images/generations")
                .unwrap()
                .path(),
            "/v1/images/generations"
        );
        assert!(endpoint("https://key@example.com").is_err());
        assert!(raster_extension(b"<svg>not a raster image</svg>").is_err());
        for ip in [
            "127.0.0.1",
            "10.0.0.1",
            "169.254.169.254",
            "::1",
            "::ffff:127.0.0.1",
            "fc00::1",
            "100.64.0.1",
        ] {
            assert!(!public_ip(ip.parse().unwrap()));
        }
        assert!(public_ip("8.8.8.8".parse().unwrap()));
    }
}
