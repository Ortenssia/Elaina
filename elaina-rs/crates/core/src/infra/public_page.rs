//! Public, DNS-pinned page transport. No owner cache, credentials, redirects,
//! ambient proxy, browser state or executable content is involved.
use crate::{AppError, Result};
use futures::StreamExt;
use reqwest::Url;
use serde::Serialize;
use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};

const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
const MAX_TEXT_BYTES: usize = 32 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicPage {
    pub url: String,
    pub title: String,
    pub text: String,
    pub truncated: bool,
}

fn error(text: &str) -> AppError {
    AppError::Api(text.into())
}

fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            !ip.is_private()
                && !ip.is_loopback()
                && !ip.is_link_local()
                && !ip.is_unspecified()
                && !ip.is_broadcast()
                && !ip.is_documentation()
                && a != 0
                && a < 224
                && !(a == 100 && (64..=127).contains(&b))
                && !(a == 192 && b == 0 && c == 0)
                && !(a == 192 && b == 88 && c == 99)
                && !(a == 198 && (b == 18 || b == 19))
        }
        IpAddr::V6(ip) => {
            if let Some(v4) = ip.to_ipv4() {
                return is_public_ip(IpAddr::V4(v4));
            }
            let segments = ip.segments();
            (segments[0] & 0xe000) == 0x2000
                && !(segments[0] == 0x2001 && segments[1] < 0x0200)
                && !(segments[0] == 0x2001 && segments[1] == 0x0db8)
                && segments[0] != 0x2002
                && !(segments[0] == 0x3fff && segments[1] < 0x1000)
        }
    }
}

fn page_url(raw: &str) -> Result<Url> {
    if raw.len() > 2048 || raw.chars().any(char::is_control) {
        return Err(error("Page URL exceeds the supported bound"));
    }
    let url = Url::parse(raw).map_err(|_| error("Invalid public page URL"))?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || !matches!(url.port_or_known_default(), Some(80 | 443))
    {
        return Err(error(
            "Public page URL must use HTTP(S), port 80 or 443, without credentials or fragment",
        ));
    }
    let host = url
        .host_str()
        .ok_or_else(|| error("Page URL requires a host"))?;
    let unbracketed = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = unbracketed.parse::<IpAddr>() {
        if !is_public_ip(ip) {
            return Err(error("Page address is not public"));
        }
    } else if !host.contains('.') || host.ends_with(".localhost") || host.ends_with(".local") {
        return Err(error("Page host is not public"));
    }
    Ok(url)
}

pub async fn read_public_page(raw: &str) -> Result<PublicPage> {
    let url = page_url(raw)?;
    let host = url
        .host_str()
        .ok_or_else(|| error("Page URL requires a host"))?
        .trim_start_matches('[')
        .trim_end_matches(']');
    // Every returned address is validated before constructing the pinned client;
    // do not retain only a public first answer from a mixed DNS response.
    let addresses: Vec<SocketAddr> = tokio::time::timeout(
        Duration::from_secs(5),
        tokio::net::lookup_host((host, url.port_or_known_default().unwrap())),
    )
    .await
    .map_err(|_| error("Public page DNS lookup timed out"))?
    .map_err(|_| error("Public page DNS lookup failed"))?
    .take(33)
    .collect();
    if addresses.is_empty()
        || addresses.len() > 32
        || addresses.iter().any(|address| !is_public_ip(address.ip()))
    {
        return Err(error(
            "Page DNS did not resolve exclusively to bounded public addresses",
        ));
    }
    fetch_pinned(url, &addresses).await
}

async fn fetch_pinned(url: Url, addresses: &[SocketAddr]) -> Result<PublicPage> {
    let host = url
        .host_str()
        .ok_or_else(|| error("Page URL requires a host"))?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(20))
        .resolve_to_addrs(host, addresses)
        .build()?;
    let response = client
        .get(url.clone())
        .header("Accept", "text/html,text/plain,application/xhtml+xml")
        .send()
        .await
        .map_err(|_| error("Public page request failed or timed out"))?;
    if !response.status().is_success() {
        return Err(error(&format!(
            "Public page returned HTTP {}",
            response.status().as_u16()
        )));
    }
    let mime = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !matches!(
        mime.as_str(),
        "text/html" | "text/plain" | "application/xhtml+xml"
    ) {
        return Err(error(
            "Page content type is unsupported; only HTML and plain text are accepted",
        ));
    }
    if response
        .content_length()
        .is_some_and(|n| n > MAX_BODY_BYTES as u64)
    {
        return Err(error("Public page body exceeds 2 MiB"));
    }
    let mut bytes = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| error("Public page body could not be read"))?;
        if bytes.len().saturating_add(chunk.len()) > MAX_BODY_BYTES {
            return Err(error("Public page body exceeds 2 MiB"));
        }
        bytes.extend_from_slice(&chunk);
    }
    let body = std::str::from_utf8(&bytes)
        .map_err(|_| error("Page requires unsupported text encoding; UTF-8 is supported"))?;
    extract_page(url.as_str(), &mime, body)
}

fn entities(text: &str) -> String {
    static ENTITY_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let pattern = ENTITY_RE.get_or_init(|| {
        regex::Regex::new(r"&(#x[0-9a-fA-F]+|#[0-9]+|amp|lt|gt|quot|apos|nbsp);").unwrap()
    });
    pattern
        .replace_all(text, |captures: &regex::Captures| {
            let key = &captures[1];
            let value = match key {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => key
                    .strip_prefix("#x")
                    .and_then(|v| u32::from_str_radix(v, 16).ok())
                    .or_else(|| key.strip_prefix('#').and_then(|v| v.parse::<u32>().ok()))
                    .and_then(char::from_u32),
            };
            value
                .filter(|ch| !ch.is_control() || ch.is_whitespace())
                .map(|ch| ch.to_string())
                .unwrap_or_else(|| captures[0].into())
        })
        .into_owned()
}

fn extract_page(url: &str, mime: &str, body: &str) -> Result<PublicPage> {
    let mut title = String::new();
    let text = if mime == "text/plain" {
        body.to_owned()
    } else {
        static TITLE_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        static HIDDEN_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        static TAGS_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let title_pattern = TITLE_RE
            .get_or_init(|| regex::Regex::new(r"(?is)<title\b[^>]*>(.*?)</title\s*>").unwrap());
        if let Some(captures) = title_pattern.captures(body) {
            title = entities(&captures[1])
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
        }
        let hidden = HIDDEN_RE.get_or_init(|| {
            regex::Regex::new(r"(?is)<!--.*?-->|<(script|style|noscript|template)\b[^>]*>.*?</(?:script|style|noscript|template)\s*>").unwrap()
        });
        let tags = TAGS_RE.get_or_init(|| regex::Regex::new(r"(?s)<[^>]*>").unwrap());
        entities(&tags.replace_all(&hidden.replace_all(body, " "), " "))
    };
    let mut text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return Err(error("Public page contains no readable text"));
    }
    let truncated = text.len() > MAX_TEXT_BYTES;
    if truncated {
        let mut end = MAX_TEXT_BYTES;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    title = title.chars().take(512).collect();
    Ok(PublicPage {
        url: url.into(),
        title,
        text,
        truncated,
    })
}

#[cfg(test)]
mod tests;
