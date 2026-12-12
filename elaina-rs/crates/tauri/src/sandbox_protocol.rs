use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::Url;
use tauri::http::{header, Method, Request, Response, StatusCode};
use tauri::{AppHandle, State};

pub const SANDBOX_SCHEME: &str = "elaina-sandbox";
pub const PROXY_TIMEOUT_SECS: u64 = 8;
pub const PROXY_MAX_PAYLOAD_BYTES: usize = 5 * 1024 * 1024; // 5 MiB
pub const PROXY_CACHE_MAX_BYTES: usize = 32 * 1024 * 1024; // 32 MiB
const PROXY_MAX_REDIRECTS: usize = 5;
const PROXY_CACHE_TTL_SECS: u64 = 300;

/// Maps the custom `elaina-sandbox` URI scheme to the exact browser origin for every target OS.
/// Aligning `use_https` with the Tauri app origin prevents mixed-content blocking on Android WebView.
pub fn sandbox_origin_for_platform(os: &str, use_https: bool) -> String {
    match os {
        "linux" | "macos" | "ios" => format!("{SANDBOX_SCHEME}://localhost"),
        // Windows WebView2 and Android WebView map custom schemes to `http(s)://<scheme>.localhost`
        _ => {
            let scheme = if use_https { "https" } else { "http" };
            format!("{scheme}://{SANDBOX_SCHEME}.localhost")
        }
    }
}

pub fn current_sandbox_origin(use_https: bool) -> String {
    sandbox_origin_for_platform(std::env::consts::OS, use_https)
}

#[derive(Debug, Clone)]
pub struct CachedProxyEntry {
    pub bytes: Arc<[u8]>,
    pub content_type: String,
    pub inserted_at: Instant,
}

#[derive(Debug)]
struct ProxyLruInner {
    entries: HashMap<String, CachedProxyEntry>,
    order: VecDeque<String>,
    total_bytes: usize,
    max_bytes: usize,
    ttl: Duration,
}

#[derive(Debug, Clone)]
pub struct SandboxProxyCache {
    inner: Arc<Mutex<ProxyLruInner>>,
}

impl Default for SandboxProxyCache {
    fn default() -> Self {
        Self::with_capacity(PROXY_CACHE_MAX_BYTES, Duration::from_secs(PROXY_CACHE_TTL_SECS))
    }
}

impl SandboxProxyCache {
    pub fn with_capacity(max_bytes: usize, ttl: Duration) -> Self {
        Self {
            inner: Arc::new(Mutex::new(ProxyLruInner {
                entries: HashMap::new(),
                order: VecDeque::new(),
                total_bytes: 0,
                max_bytes,
                ttl,
            })),
        }
    }

    pub fn get(&self, key: &str) -> Option<CachedProxyEntry> {
        let mut guard = self.inner.lock().ok()?;
        let expired = guard
            .entries
            .get(key)
            .map(|e| e.inserted_at.elapsed() > guard.ttl)
            .unwrap_or(false);
        if expired {
            if let Some(removed) = guard.entries.remove(key) {
                guard.total_bytes = guard.total_bytes.saturating_sub(removed.bytes.len());
            }
            guard.order.retain(|k| k != key);
            return None;
        }
        let found = guard.entries.get(key).cloned()?;
        guard.order.retain(|k| k != key);
        guard.order.push_back(key.to_string());
        Some(found)
    }

    pub fn insert(&self, key: String, bytes: impl Into<Arc<[u8]>>, content_type: String) {
        let bytes: Arc<[u8]> = bytes.into();
        let entry_len = bytes.len();
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        if entry_len > guard.max_bytes {
            return;
        }
        if let Some(prev) = guard.entries.remove(&key) {
            guard.total_bytes = guard.total_bytes.saturating_sub(prev.bytes.len());
            guard.order.retain(|k| k != &key);
        }
        while guard.total_bytes + entry_len > guard.max_bytes {
            let Some(oldest_key) = guard.order.pop_front() else {
                break;
            };
            if let Some(removed) = guard.entries.remove(&oldest_key) {
                guard.total_bytes = guard.total_bytes.saturating_sub(removed.bytes.len());
            }
        }
        guard.total_bytes += entry_len;
        guard.entries.insert(
            key.clone(),
            CachedProxyEntry {
                bytes,
                content_type,
                inserted_at: Instant::now(),
            },
        );
        guard.order.push_back(key);
    }

    pub fn purge(&self) -> usize {
        let Ok(mut guard) = self.inner.lock() else {
            return 0;
        };
        let freed = guard.total_bytes;
        guard.entries.clear();
        guard.order.clear();
        guard.total_bytes = 0;
        freed
    }

    pub fn total_bytes(&self) -> usize {
        self.inner.lock().map(|g| g.total_bytes).unwrap_or(0)
    }
}

#[tauri::command]
pub fn sandbox_purge_proxy_cache(cache: State<'_, SandboxProxyCache>) -> usize {
    let freed = cache.purge();
    if freed > 0 {
        tracing::info!(freed_bytes = freed, "Purged elaina-sandbox proxy LRU cache");
    }
    freed
}

fn build_response(
    status: StatusCode,
    content_type: &str,
    cache_control: &str,
    body: Vec<u8>,
) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, cache_control)
        .header("X-Content-Type-Options", "nosniff")
        .header("Cross-Origin-Resource-Policy", "same-origin")
        .body(body)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

fn text_error_response(status: StatusCode, message: impl Into<String>) -> Response<Vec<u8>> {
    build_response(
        status,
        "text/plain; charset=utf-8",
        "no-store",
        message.into().into_bytes(),
    )
}

pub fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    let is_cgnat = o[0] == 100 && (o[1] & 0b1100_0000) == 64; // 100.64.0.0/10
    let is_benchmark = o[0] == 198 && (o[1] == 18 || o[1] == 19); // 198.18.0.0/15
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        || o[0] == 0
        || is_cgnat
        || is_benchmark)
}

pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_ipv4(v4),
        IpAddr::V6(v6) => {
            if let Some(mapped_v4) = v6.to_ipv4_mapped() {
                return is_public_ipv4(mapped_v4);
            }
            if v6 == Ipv6Addr::LOCALHOST || v6.is_unspecified() || v6.is_multicast() {
                return false;
            }
            let seg0 = v6.segments()[0];
            let is_unique_local = (seg0 & 0xfe00) == 0xfc00; // fc00::/7
            let is_link_local = (seg0 & 0xffc0) == 0xfe80; // fe80::/10
            let is_site_local = (seg0 & 0xffc0) == 0xfec0; // fec0::/10
            !(is_unique_local || is_link_local || is_site_local)
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ProxyValidationError {
    BadUrl(String),
    ForbiddenScheme(String),
    ForbiddenHost(String),
    ForbiddenIp(String),
    DnsFailure(String),
}

impl std::fmt::Display for ProxyValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadUrl(m) => write!(f, "Invalid proxy URL: {m}"),
            Self::ForbiddenScheme(s) => write!(f, "Blocked non-HTTP(S) scheme: {s}"),
            Self::ForbiddenHost(h) => write!(f, "Blocked forbidden host: {h}"),
            Self::ForbiddenIp(ip) => write!(f, "Blocked non-public IP address: {ip}"),
            Self::DnsFailure(e) => write!(f, "DNS lookup failed: {e}"),
        }
    }
}

/// Validates syntax, scheme (`http`/`https` only), hostname allowlist rules, and literal IP checks.
pub fn validate_proxy_url_static(raw_url: &str) -> Result<Url, ProxyValidationError> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return Err(ProxyValidationError::BadUrl("empty url".into()));
    }
    let parsed = Url::parse(trimmed).map_err(|e| ProxyValidationError::BadUrl(e.to_string()))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => return Err(ProxyValidationError::ForbiddenScheme(other.to_string())),
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(ProxyValidationError::BadUrl("embedded credentials disallowed".into()));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| ProxyValidationError::BadUrl("missing host".into()))?;
    let host_lower = host.trim_end_matches('.').to_ascii_lowercase();
    if host_lower.is_empty()
        || host_lower == "localhost"
        || host_lower.ends_with(".localhost")
        || host_lower.ends_with(".local")
        || host_lower.ends_with(".internal")
    {
        return Err(ProxyValidationError::ForbiddenHost(host_lower));
    }
    let stripped_v6 = host_lower.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = stripped_v6.parse::<IpAddr>() {
        if !is_public_ip(ip) {
            return Err(ProxyValidationError::ForbiddenIp(ip.to_string()));
        }
    }
    Ok(parsed)
}

/// Performs connect-time DNS resolution and verifies every resolved IP is public (defeating DNS rebinding).
pub async fn resolve_and_validate_proxy_target(
    url: &Url,
) -> Result<SocketAddr, ProxyValidationError> {
    let host = url
        .host_str()
        .ok_or_else(|| ProxyValidationError::BadUrl("missing host".into()))?;
    let port = url
        .port_or_known_default()
        .ok_or_else(|| ProxyValidationError::BadUrl("unknown port".into()))?;

    let stripped_v6 = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = stripped_v6.parse::<IpAddr>() {
        if !is_public_ip(ip) {
            return Err(ProxyValidationError::ForbiddenIp(ip.to_string()));
        }
        return Ok(SocketAddr::new(ip, port));
    }

    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| ProxyValidationError::DnsFailure(e.to_string()))?
        .collect();
    if addrs.is_empty() {
        return Err(ProxyValidationError::DnsFailure("no records returned".into()));
    }
    for addr in &addrs {
        if !is_public_ip(addr.ip()) {
            return Err(ProxyValidationError::ForbiddenIp(addr.ip().to_string()));
        }
    }
    Ok(addrs[0])
}

/// Validates a redirect `Location` target against the same static SSRF policy.
pub fn resolve_redirect_url(current: &Url, location: &str) -> Result<Url, ProxyValidationError> {
    let joined = current
        .join(location.trim())
        .map_err(|e| ProxyValidationError::BadUrl(e.to_string()))?;
    validate_proxy_url_static(joined.as_str())
}

fn extract_query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return percent_decode(v);
        }
    }
    None
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let h1 = (bytes[i + 1] as char).to_digit(16)?;
                let h2 = (bytes[i + 2] as char).to_digit(16)?;
                out.push(((h1 << 4) | h2) as u8);
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

pub fn read_bounded_body(chunks: &[&[u8]], max_bytes: usize) -> Result<Vec<u8>, StatusCode> {
    let mut buf = Vec::new();
    for chunk in chunks {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(StatusCode::PAYLOAD_TOO_LARGE);
        }
        buf.extend_from_slice(chunk);
    }
    Ok(buf)
}

async fn fetch_proxy_url(
    raw_url: &str,
    cache: &SandboxProxyCache,
) -> Response<Vec<u8>> {
    let mut current_url = match validate_proxy_url_static(raw_url) {
        Ok(u) => u,
        Err(err) => return text_error_response(StatusCode::FORBIDDEN, err.to_string()),
    };

    let cache_key = current_url.as_str().to_string();
    if let Some(hit) = cache.get(&cache_key) {
        return build_response(
            StatusCode::OK,
            &hit.content_type,
            "public, max-age=300",
            hit.bytes.to_vec(),
        );
    }

    for hop in 0..=PROXY_MAX_REDIRECTS {
        let pinned_addr = match resolve_and_validate_proxy_target(&current_url).await {
            Ok(addr) => addr,
            Err(ProxyValidationError::DnsFailure(e)) => {
                return text_error_response(StatusCode::BAD_GATEWAY, format!("Proxy DNS error: {e}"));
            }
            Err(err) => {
                return text_error_response(StatusCode::FORBIDDEN, err.to_string());
            }
        };

        let host = current_url.host_str().unwrap_or_default().to_string();
        let client = match reqwest::Client::builder()
            .timeout(Duration::from_secs(PROXY_TIMEOUT_SECS))
            .redirect(reqwest::redirect::Policy::none())
            .resolve(&host, pinned_addr)
            .user_agent("ElainaSandboxProxy/1.0")
            .build()
        {
            Ok(c) => c,
            Err(e) => {
                return text_error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Proxy client build error: {e}"),
                );
            }
        };

        let mut resp = match client.get(current_url.clone()).send().await {
            Ok(r) => r,
            Err(e) if e.is_timeout() => {
                return text_error_response(StatusCode::GATEWAY_TIMEOUT, "Proxy upstream timed out");
            }
            Err(e) => {
                return text_error_response(
                    StatusCode::BAD_GATEWAY,
                    format!("Proxy upstream error: {e}"),
                );
            }
        };

        let status = resp.status();
        if status.is_redirection() {
            if hop >= PROXY_MAX_REDIRECTS {
                return text_error_response(StatusCode::BAD_GATEWAY, "Too many redirects");
            }
            let Some(loc) = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
            else {
                return text_error_response(StatusCode::BAD_GATEWAY, "Redirect missing Location");
            };
            match resolve_redirect_url(&current_url, loc) {
                Ok(next) => {
                    current_url = next;
                    continue;
                }
                Err(err) => {
                    return text_error_response(StatusCode::FORBIDDEN, err.to_string());
                }
            }
        }

        if let Some(len) = resp.content_length() {
            if len as usize > PROXY_MAX_PAYLOAD_BYTES {
                return text_error_response(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    format!("Proxy payload exceeds {} MiB cap", PROXY_MAX_PAYLOAD_BYTES / (1024 * 1024)),
                );
            }
        }

        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("application/octet-stream")
            .to_string();

        let mut body = Vec::new();
        while let Some(chunk) = match resp.chunk().await {
            Ok(c) => c,
            Err(e) if e.is_timeout() => {
                return text_error_response(StatusCode::GATEWAY_TIMEOUT, "Proxy body read timed out");
            }
            Err(e) => {
                return text_error_response(
                    StatusCode::BAD_GATEWAY,
                    format!("Proxy stream read error: {e}"),
                );
            }
        } {
            if body.len().saturating_add(chunk.len()) > PROXY_MAX_PAYLOAD_BYTES {
                return text_error_response(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    format!("Proxy payload exceeds {} MiB cap", PROXY_MAX_PAYLOAD_BYTES / (1024 * 1024)),
                );
            }
            body.extend_from_slice(&chunk);
        }

        let status_code =
            StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
        if status_code == StatusCode::OK {
            let shared: Arc<[u8]> = Arc::from(body.as_slice());
            cache.insert(cache_key, shared, content_type.clone());
        }
        return build_response(status_code, &content_type, "public, max-age=300", body);
    }

    text_error_response(StatusCode::BAD_GATEWAY, "Proxy redirect resolution failed")
}

fn sanitize_asset_rel_path(raw_path: &str) -> Option<String> {
    let trimmed = raw_path.trim_start_matches('/');
    let clean = if trimmed.is_empty() {
        "host.html"
    } else {
        trimmed
    };
    if clean.contains("..") || clean.contains('\\') || clean.contains('\0') {
        return None;
    }
    Some(clean.to_string())
}

fn guess_mime_type(path: &str, fallback: &str) -> &'static str {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".html") || lower.ends_with(".htm") {
        "text/html; charset=utf-8"
    } else if lower.ends_with(".js") || lower.ends_with(".mjs") {
        "text/javascript; charset=utf-8"
    } else if lower.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if lower.ends_with(".json") {
        "application/json; charset=utf-8"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if fallback.contains("javascript") {
        "text/javascript; charset=utf-8"
    } else if fallback.contains("css") {
        "text/css; charset=utf-8"
    } else if fallback.contains("html") {
        "text/html; charset=utf-8"
    } else {
        "application/octet-stream"
    }
}

/// Resolves embedded sandbox static assets strictly through Tauri's `AssetResolver`
/// (shared code path across Windows/Linux/macOS binaries and Android APK asset bundles).
fn serve_embedded_sandbox_asset(app: &AppHandle, rel_path: &str) -> Response<Vec<u8>> {
    let Some(clean) = sanitize_asset_rel_path(rel_path) else {
        return text_error_response(StatusCode::BAD_REQUEST, "Invalid sandbox asset path");
    };

    // Map protocol root paths cleanly onto `Web/dist/sandbox/*` (or Vite `assets/*` chunks).
    let candidate_keys: Vec<String> = if clean.starts_with("sandbox/") || clean.starts_with("assets/") {
        vec![clean.clone()]
    } else {
        vec![format!("sandbox/{clean}"), clean.clone()]
    };

    let resolver = app.asset_resolver();
    for key in candidate_keys {
        if let Some(asset) = resolver.get(key.clone()) {
            let mime = guess_mime_type(&key, &asset.mime_type);
            let cache_control = if clean.starts_with("vendor/")
                || clean.starts_with("sandbox/vendor/")
                || clean.starts_with("assets/")
            {
                "public, max-age=31536000, immutable"
            } else {
                "no-cache"
            };
            return build_response(StatusCode::OK, mime, cache_control, asset.bytes.to_vec());
        }
    }

    text_error_response(
        StatusCode::NOT_FOUND,
        format!("Sandbox asset not found: {clean}"),
    )
}

/// Asynchronous `GET`-only handler for the `elaina-sandbox` custom URI scheme.
pub async fn handle_sandbox_request(
    app: &AppHandle,
    cache: &SandboxProxyCache,
    request: Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    // Hard GET-only contract (Android WebView shouldInterceptRequest does not forward POST bodies).
    if request.method() != Method::GET {
        return Response::builder()
            .status(StatusCode::METHOD_NOT_ALLOWED)
            .header(header::ALLOW, "GET")
            .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
            .body(b"elaina-sandbox protocol accepts GET requests only".to_vec())
            .unwrap_or_else(|_| Response::new(Vec::new()));
    }

    let uri = request.uri();
    let path = uri.path();
    if path == "/proxy" {
        let Some(query) = uri.query() else {
            return text_error_response(StatusCode::BAD_REQUEST, "Missing ?url= query parameter");
        };
        let Some(target) = extract_query_param(query, "url") else {
            return text_error_response(StatusCode::BAD_REQUEST, "Invalid or missing url parameter");
        };
        return fetch_proxy_url(&target, cache).await;
    }

    serve_embedded_sandbox_asset(app, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sandbox_origin_maps_all_platforms_with_scheme_alignment() {
        assert_eq!(
            sandbox_origin_for_platform("windows", false),
            "http://elaina-sandbox.localhost"
        );
        assert_eq!(
            sandbox_origin_for_platform("windows", true),
            "https://elaina-sandbox.localhost"
        );
        assert_eq!(
            sandbox_origin_for_platform("android", false),
            "http://elaina-sandbox.localhost"
        );
        assert_eq!(
            sandbox_origin_for_platform("android", true),
            "https://elaina-sandbox.localhost"
        );
        assert_eq!(
            sandbox_origin_for_platform("linux", false),
            "elaina-sandbox://localhost"
        );
        assert_eq!(
            sandbox_origin_for_platform("macos", true),
            "elaina-sandbox://localhost"
        );
    }

    #[test]
    fn ssrf_guard_blocks_private_loopback_link_local_and_non_http_schemes() {
        let blocked = [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,<h1>x</h1>",
            "http://localhost/secret",
            "http://sub.localhost:8080/a",
            "http://127.0.0.1:1420/index.html",
            "http://127.255.255.254/",
            "http://10.0.0.1/admin",
            "http://172.16.0.5/internal",
            "http://192.168.1.1/router",
            "http://169.254.169.254/latest/meta-data/",
            "http://[::1]:8080/",
            "http://[::ffff:127.0.0.1]/",
            "http://[fe80::1]/",
            "http://[fc00::1]/",
            "http://user:pass@example.com/a",
        ];
        for url in blocked {
            assert!(
                validate_proxy_url_static(url).is_err(),
                "expected SSRF guard to block {url}"
            );
        }

        assert!(validate_proxy_url_static("https://cdn.jsdelivr.net/npm/vue@3/dist/vue.global.prod.js").is_ok());
        assert!(validate_proxy_url_static("https://93.184.216.34/template.html").is_ok());
    }

    #[test]
    fn proxy_redirect_hop_to_loopback_is_blocked() {
        let origin = Url::parse("https://example.com/card/template.html").unwrap();
        assert!(resolve_redirect_url(&origin, "http://127.0.0.1:1420/secret").is_err());
        assert!(resolve_redirect_url(&origin, "http://localhost/internal").is_err());
        assert!(resolve_redirect_url(&origin, "file:///C:/Windows/win.ini").is_err());
        assert!(resolve_redirect_url(&origin, "/card/v2/template.html").is_ok());
    }

    #[test]
    fn proxy_lru_cache_evicts_oldest_over_budget_and_purges_cleanly() {
        let cache = SandboxProxyCache::with_capacity(10, Duration::from_secs(60));
        cache.insert("k1".into(), vec![1; 4], "text/plain".into());
        cache.insert("k2".into(), vec![2; 4], "text/plain".into());
        assert_eq!(cache.total_bytes(), 8);

        // Touch k1 so k2 becomes the oldest LRU entry.
        assert!(cache.get("k1").is_some());

        // Inserting 4 more bytes exceeds 10 -> evicts k2 (4 bytes), leaving k1 + k3 = 8 bytes.
        cache.insert("k3".into(), vec![3; 4], "text/plain".into());
        assert!(cache.get("k2").is_none());
        assert!(cache.get("k1").is_some());
        assert!(cache.get("k3").is_some());
        assert_eq!(cache.total_bytes(), 8);

        // Oversized entry (> max_bytes) is silently rejected without evicting valid entries.
        cache.insert("huge".into(), vec![9; 16], "text/plain".into());
        assert!(cache.get("huge").is_none());
        assert_eq!(cache.total_bytes(), 8);

        // Purge clears all resident bytes (low_memory_sleep / window close).
        let freed = cache.purge();
        assert_eq!(freed, 8);
        assert_eq!(cache.total_bytes(), 0);
        assert!(cache.get("k1").is_none());
    }

    #[test]
    fn proxy_payload_cap_rejects_oversized_body_and_sanitizes_paths() {
        assert!(read_bounded_body(&[&[0u8; 4], &[0u8; 4]], 8).is_ok());
        assert_eq!(
            read_bounded_body(&[&[0u8; 5], &[0u8; 4]], 8),
            Err(StatusCode::PAYLOAD_TOO_LARGE)
        );
        assert_eq!(sanitize_asset_rel_path("/host.html").as_deref(), Some("host.html"));
        assert_eq!(sanitize_asset_rel_path("/vendor/vue.global.prod.js").as_deref(), Some("vendor/vue.global.prod.js"));
        assert!(sanitize_asset_rel_path("/../Cargo.toml").is_none());
        assert!(sanitize_asset_rel_path("/vendor\\secret").is_none());
    }
}
