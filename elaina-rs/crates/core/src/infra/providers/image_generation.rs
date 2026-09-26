//! OpenAI-compatible Images API. Provider selection belongs to RuntimeConfig.
use super::auxiliary_http::{bounded_body, client, http_url};
use crate::infra::loader::config::{ProviderApiType, RuntimeConfig};
use crate::{AppError, Result};
use base64::Engine;
use reqwest::Url;
use serde_json::{json, Value};
use std::{net::IpAddr, time::Duration};

const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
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

pub async fn generate(config: &RuntimeConfig, prompt: &str) -> Result<GeneratedImage> {
    let route = &config.image_primary;
    if !route.is_enabled() {
        return Err(AppError::Config(
            "绘图未启用，请在魔力回路中选择图片生成模型。".into(),
        ));
    }
    let provider = config
        .providers
        .get(&route.provider)
        .ok_or_else(|| AppError::Config("绘图供应商不存在，请重新选择模型。".into()))?;
    if !matches!(
        provider.api_type,
        ProviderApiType::OpenaiChat | ProviderApiType::OpenaiResponses
    ) {
        return Err(AppError::Unsupported(
            "图片生成目前需要 OpenAI 兼容接口。".into(),
        ));
    }
    let prompt = prompt.trim();
    if prompt.is_empty() || prompt.chars().count() > 12000 {
        return Err(AppError::Config("绘图描述需要 1–12000 个字符".into()));
    }
    let url = endpoint(&provider.base_url)?;
    let timeout = provider
        .model_parameters
        .get(&route.model)
        .and_then(|parameters| parameters.timeout_seconds)
        .unwrap_or(provider.timeout_seconds);
    let mut request = client(timeout.into())?
        .post(url.clone())
        .json(&json!({"model":route.model,"prompt":prompt,"n":1}));
    if !provider.api_key.trim().is_empty() {
        request = request.bearer_auth(&provider.api_key);
    }
    // One request only: automatic retries can generate/bill duplicate images.
    let response = request
        .send()
        .await
        .map_err(|_| AppError::Api("图片生成请求失败或超时，请检查接口后再试。".into()))?;
    let raw = bounded_body(response, 24 * 1024 * 1024).await?;
    let value: Value = serde_json::from_slice(&raw)?;
    let item = value["data"]
        .as_array()
        .and_then(|items| items.first())
        .ok_or_else(|| AppError::Api("图片接口没有返回图片".into()))?;
    let bytes = if let Some(encoded) = item["b64_json"].as_str() {
        base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .map_err(|_| AppError::Api("图片接口返回了无效的 Base64 图片".into()))?
    } else if let Some(raw_url) = item["url"].as_str() {
        download(&url, raw_url).await?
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

fn raster_extension(bytes: &[u8]) -> Result<&'static str> {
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
