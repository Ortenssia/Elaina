//! Dual-mode credential resolution for Google Cloud Vertex AI:
//! 1. Vertex AI Express API Key (`AQ.…` or general key) -> `x-goog-api-key`
//! 2. Explicit OAuth2 Access Token (`ya29.…` or `Bearer …`) -> `Authorization: Bearer`
//! 3. Google Service Account JSON (pasted inline JSON or local `.json` file path) ->
//!    RS256 JWT assertion exchanged for a cached, auto-refreshing OAuth2 Bearer token.

use crate::{AppError, Result};
use base64::{engine::general_purpose, Engine as _};
use ring::rand::SystemRandom;
use ring::signature::{RsaKeyPair, RSA_PKCS1_SHA256};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const DEFAULT_TOKEN_URI: &str = "https://oauth2.googleapis.com/token";
const CLOUD_PLATFORM_SCOPE: &str = "https://www.googleapis.com/auth/cloud-platform";
const TOKEN_REFRESH_MARGIN_SECS: u64 = 300;
const TOKEN_EXCHANGE_TIMEOUT_SECS: u64 = 15;
const MAX_SA_JSON_BYTES: u64 = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum VertexAuthHeader {
    None,
    ApiKey(String),
    Bearer(String),
}

impl VertexAuthHeader {
    pub(crate) fn secret_value(&self) -> Option<&str> {
        match self {
            Self::None => None,
            Self::ApiKey(v) | Self::Bearer(v) => Some(v.as_str()),
        }
    }
}

#[derive(Debug, Deserialize)]
struct ServiceAccountKey {
    client_email: String,
    private_key: String,
    #[serde(default)]
    token_uri: Option<String>,
}

#[derive(Clone)]
struct CachedAccessToken {
    token: String,
    expires_at: Instant,
}

fn token_cache() -> &'static Mutex<HashMap<String, CachedAccessToken>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CachedAccessToken>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cache_key_for_sa(sa: &ServiceAccountKey, token_uri: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(sa.client_email.as_bytes());
    hasher.update(b"\0");
    hasher.update(token_uri.as_bytes());
    hasher.update(b"\0");
    hasher.update(sa.private_key.as_bytes());
    format!("{:x}", hasher.finalize())
}

fn looks_like_json_file_path(raw: &str) -> bool {
    !raw.contains('\n')
        && !raw.contains('\r')
        && !raw.starts_with('{')
        && raw.to_ascii_lowercase().ends_with(".json")
}

fn strip_optional_quotes(raw: &str) -> &str {
    let trimmed = raw.trim();
    if (trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2)
        || (trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2)
    {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}

fn parse_service_account(raw: &str) -> Result<ServiceAccountKey> {
    let content = if raw.starts_with('{') {
        raw.to_string()
    } else {
        let path_str = strip_optional_quotes(raw);
        let path = std::path::Path::new(path_str);
        let meta = std::fs::metadata(path).map_err(|err| {
            AppError::Config(format!(
                "无法读取 Vertex AI Service Account JSON 文件（{path_str}）：{err}"
            ))
        })?;
        if meta.len() > MAX_SA_JSON_BYTES {
            return Err(AppError::Config(
                "Vertex AI Service Account JSON 文件体积超过 256 KiB 上限".into(),
            ));
        }
        std::fs::read_to_string(path).map_err(|err| {
            AppError::Config(format!(
                "读取 Vertex AI Service Account JSON 文件失败（{path_str}）：{err}"
            ))
        })?
    };
    let sa: ServiceAccountKey = serde_json::from_str(&content).map_err(|err| {
        AppError::Config(format!(
            "Vertex AI Service Account JSON 格式无效（需包含 client_email 与 private_key）：{err}"
        ))
    })?;
    if sa.client_email.trim().is_empty() || sa.private_key.trim().is_empty() {
        return Err(AppError::Config(
            "Vertex AI Service Account JSON 缺少 client_email 或 private_key 字段".into(),
        ));
    }
    Ok(sa)
}

pub(crate) fn decode_pkcs8_pem(pem: &str) -> Result<Vec<u8>> {
    // Support both literal newlines and pasted escaped `\n` sequences.
    let normalized = pem.replace("\\n", "\n");
    let mut in_block = false;
    let mut body = String::new();
    for line in normalized.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("-----BEGIN ") && trimmed.ends_with("PRIVATE KEY-----") {
            if trimmed.contains("RSA PRIVATE KEY") {
                return Err(AppError::Config(
                    "Service Account 私钥须为 PKCS#8 格式（-----BEGIN PRIVATE KEY-----），Google Cloud 导出的标准 JSON 默认即为该格式".into(),
                ));
            }
            in_block = true;
            continue;
        }
        if trimmed.starts_with("-----END ") && trimmed.ends_with("PRIVATE KEY-----") {
            break;
        }
        if in_block {
            body.push_str(trimmed);
        }
    }
    if body.is_empty() {
        return Err(AppError::Config(
            "Service Account JSON 中的 private_key 缺少有效的 PKCS#8 PEM 块".into(),
        ));
    }
    general_purpose::STANDARD
        .decode(body.as_bytes())
        .map_err(|err| AppError::Config(format!("Service Account private_key Base64 解码失败：{err}")))
}

pub(crate) fn sign_service_account_jwt(
    client_email: &str,
    private_key_pem: &str,
    token_uri: &str,
    now_unix: i64,
) -> Result<String> {
    let der = decode_pkcs8_pem(private_key_pem)?;
    let key_pair = RsaKeyPair::from_pkcs8(&der).map_err(|_| {
        AppError::Config("Service Account private_key 不是有效的 RSA PKCS#8 私钥".into())
    })?;

    let header = general_purpose::URL_SAFE_NO_PAD.encode(
        serde_json::to_vec(&json!({"alg": "RS256", "typ": "JWT"}))?,
    );
    let claims = general_purpose::URL_SAFE_NO_PAD.encode(serde_json::to_vec(&json!({
        "iss": client_email.trim(),
        "scope": CLOUD_PLATFORM_SCOPE,
        "aud": token_uri,
        "iat": now_unix,
        "exp": now_unix + 3600,
    }))?);
    let signing_input = format!("{header}.{claims}");

    let mut signature = vec![0u8; key_pair.public().modulus_len()];
    let rng = SystemRandom::new();
    key_pair
        .sign(
            &RSA_PKCS1_SHA256,
            &rng,
            signing_input.as_bytes(),
            &mut signature,
        )
        .map_err(|_| AppError::Config("Vertex AI Service Account JWT RS256 签名失败".into()))?;

    let sig_b64 = general_purpose::URL_SAFE_NO_PAD.encode(&signature);
    Ok(format!("{signing_input}.{sig_b64}"))
}

async fn exchange_service_account_token(
    http: &reqwest::Client,
    sa: &ServiceAccountKey,
) -> Result<String> {
    let token_uri = sa
        .token_uri
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_TOKEN_URI);
    let key = cache_key_for_sa(sa, token_uri);

    if let Ok(guard) = token_cache().lock() {
        if let Some(cached) = guard.get(&key) {
            if cached.expires_at > Instant::now() + Duration::from_secs(TOKEN_REFRESH_MARGIN_SECS) {
                return Ok(cached.token.clone());
            }
        }
    }

    let now_unix = chrono::Utc::now().timestamp();
    let assertion = sign_service_account_jwt(&sa.client_email, &sa.private_key, token_uri, now_unix)?;
    // JWT uses Base64URL-no-pad (`A-Za-z0-9._-`) which requires no percent-encoding.
    let form_body = format!(
        "grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer&assertion={assertion}"
    );

    let response = http
        .post(token_uri)
        .timeout(Duration::from_secs(TOKEN_EXCHANGE_TIMEOUT_SECS))
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(form_body)
        .send()
        .await
        .map_err(|err| {
            AppError::Api(format!(
                "Vertex AI OAuth2 令牌交换请求失败：{}",
                crate::format_reqwest_error(&err)
            ))
        })?;

    let status = response.status();
    let body_text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        let brief: String = body_text.chars().take(260).collect();
        return Err(AppError::Api(format!(
            "Vertex AI Service Account 换取 Access Token 失败（HTTP {status}）：{brief}"
        )));
    }

    let parsed: Value = serde_json::from_str(&body_text).map_err(|err| {
        AppError::Api(format!("Vertex AI OAuth2 令牌响应不是有效 JSON：{err}"))
    })?;
    let access_token = parsed["access_token"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::Api("Vertex AI OAuth2 响应缺少 access_token".into()))?
        .to_string();
    let expires_in = parsed["expires_in"].as_u64().unwrap_or(3600).clamp(60, 86400);

    if let Ok(mut guard) = token_cache().lock() {
        guard.insert(
            key,
            CachedAccessToken {
                token: access_token.clone(),
                expires_at: Instant::now() + Duration::from_secs(expires_in),
            },
        );
    }

    Ok(access_token)
}

/// Resolve the Vertex AI credential string into the appropriate HTTP auth header.
pub(crate) async fn resolve_vertex_auth(
    http: &reqwest::Client,
    credential: &str,
) -> Result<VertexAuthHeader> {
    let trimmed = credential.trim();
    if trimmed.is_empty() {
        return Ok(VertexAuthHeader::None);
    }
    if trimmed.starts_with('{') || looks_like_json_file_path(strip_optional_quotes(trimmed)) {
        let sa = parse_service_account(trimmed)?;
        let token = exchange_service_account_token(http, &sa).await?;
        return Ok(VertexAuthHeader::Bearer(token));
    }
    if let Some(rest) = trimmed
        .strip_prefix("Bearer ")
        .or_else(|| trimmed.strip_prefix("bearer "))
    {
        let token = rest.trim();
        if token.is_empty() {
            return Ok(VertexAuthHeader::None);
        }
        return Ok(VertexAuthHeader::Bearer(token.to_string()));
    }
    if trimmed.starts_with("ya29.") {
        return Ok(VertexAuthHeader::Bearer(trimmed.to_string()));
    }
    Ok(VertexAuthHeader::ApiKey(trimmed.to_string()))
}

pub(crate) fn redact_secrets(message: &str, raw_key: &str, resolved_secret: Option<&str>) -> String {
    let mut out = message.to_string();
    let raw_trimmed = raw_key.trim();
    if !raw_trimmed.is_empty() {
        out = out.replace(raw_trimmed, "[redacted]");
    }
    if let Some(secret) = resolved_secret.map(str::trim).filter(|s| !s.is_empty()) {
        out = out.replace(secret, "[redacted]");
    }
    out
}
