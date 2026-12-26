use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use elaina_core::infra::media_disk_cache::{
    self, MediaDiskCache, MediaDiskCacheStats, MediaKind, PutOutcome,
};
use reqwest::Url;
use serde::Serialize;
use tauri::http::{header, Method, Request, Response, StatusCode};
use tauri::{AppHandle, Manager, State};

use crate::ManagedMobileState;

const BROWSER_PROXY_USER_AGENT: &str = "Mozilla/5.0 (Linux; Android 14; Mobile) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36";
const BROWSER_PROXY_ACCEPT: &str =
    "image/avif,image/webp,image/apng,image/svg+xml,image/*,audio/*,video/*,*/*;q=0.8";

pub const SANDBOX_SCHEME: &str = "elaina-sandbox";
pub const PROXY_TIMEOUT_SECS: u64 = 25;
pub const PROXY_MAX_PAYLOAD_BYTES: usize = 25 * 1024 * 1024;
const FONT_MAX_PAYLOAD_BYTES: usize = 32 * 1024 * 1024;
pub const PROXY_CACHE_MAX_BYTES: usize = 48 * 1024 * 1024;
const PROXY_MAX_REDIRECTS: usize = 5;
const PROXY_CACHE_TTL_SECS: u64 = 3600;

struct SsrfSafeDnsResolver;

impl reqwest::dns::Resolve for SsrfSafeDnsResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let host_lower = host.trim_end_matches('.').to_ascii_lowercase();
            if host_lower.is_empty()
                || host_lower == "localhost"
                || host_lower.ends_with(".localhost")
                || host_lower.ends_with(".local")
                || host_lower.ends_with(".internal")
            {
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!("Proxy blocked forbidden host: {host_lower}"),
                )) as Box<dyn std::error::Error + Send + Sync>);
            }
            let stripped_v6 = host_lower.trim_start_matches('[').trim_end_matches(']');
            if let Ok(ip) = stripped_v6.parse::<IpAddr>() {
                if !is_public_ip(ip) {
                    return Err(Box::new(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!("Proxy blocked non-public literal IP: {ip}"),
                    )) as Box<dyn std::error::Error + Send + Sync>);
                }
            }
            let addrs = tokio::net::lookup_host((host.as_str(), 0)).await?;
            let mut allowed: Vec<SocketAddr> = Vec::new();
            for addr in addrs {
                if !is_allowed_dns_resolved_ip(addr.ip()) {
                    return Err(Box::new(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!("Proxy blocked private/reserved IP: {}", addr.ip()),
                    )) as Box<dyn std::error::Error + Send + Sync>);
                }
                allowed.push(addr);
            }
            if allowed.is_empty() {
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("Proxy DNS returned no addresses for {host}"),
                )) as Box<dyn std::error::Error + Send + Sync>);
            }
            let iter: reqwest::dns::Addrs = Box::new(allowed.into_iter());
            Ok(iter)
        })
    }
}

fn shared_direct_proxy_http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .dns_resolver(Arc::new(SsrfSafeDnsResolver))
            .timeout(Duration::from_secs(PROXY_TIMEOUT_SECS))
            .connect_timeout(Duration::from_secs(12))
            .pool_idle_timeout(Duration::from_secs(90))
            .tcp_keepalive(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(BROWSER_PROXY_USER_AGENT)
            .build()
            .expect("Failed to initialize direct sandbox proxy HTTP client")
    })
}

fn shared_env_proxy_http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(PROXY_TIMEOUT_SECS))
            .connect_timeout(Duration::from_secs(12))
            .pool_idle_timeout(Duration::from_secs(90))
            .tcp_keepalive(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(BROWSER_PROXY_USER_AGENT)
            .build()
            .expect("Failed to initialize env-proxy sandbox HTTP client")
    })
}

fn shared_proxy_http_client(use_env_proxy: bool) -> &'static reqwest::Client {
    if use_env_proxy {
        shared_env_proxy_http_client()
    } else {
        shared_direct_proxy_http_client()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheHitTier {
    Ram,
    Disk,
}

impl CacheHitTier {
    pub fn header_value(self) -> &'static str {
        match self {
            Self::Ram => "HIT-RAM",
            Self::Disk => "HIT-DISK",
        }
    }
}

#[derive(Debug, Clone)]
pub struct CachedProxyEntry {
    pub bytes: Arc<[u8]>,
    pub content_type: String,
    pub media_kind: MediaKind,
    pub inserted_at: Instant,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyCacheStats {
    pub ram_bytes: usize,
    pub ram_entries: usize,
    pub disk: MediaDiskCacheStats,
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
enum SingleflightState {
    Pending,
    Cached,
    DirectOk {
        content_type: String,
        body: Arc<[u8]>,
    },
    Error {
        status: StatusCode,
        content_type: String,
        body: Arc<[u8]>,
    },
    Aborted,
}

#[derive(Debug, Clone)]
pub struct SandboxProxyCache {
    inner: Arc<Mutex<ProxyLruInner>>,
    disk: MediaDiskCache,
    in_flight:
        Arc<tokio::sync::Mutex<HashMap<String, Arc<tokio::sync::watch::Sender<SingleflightState>>>>>,
}

impl Default for SandboxProxyCache {
    fn default() -> Self {
        Self {
            inner: Arc::new(Mutex::new(ProxyLruInner {
                entries: HashMap::new(),
                order: VecDeque::new(),
                total_bytes: 0,
                max_bytes: PROXY_CACHE_MAX_BYTES,
                ttl: Duration::from_secs(PROXY_CACHE_TTL_SECS),
            })),
            disk: MediaDiskCache::android_default(),
            in_flight: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
        }
    }
}

impl SandboxProxyCache {
    fn normalize_key(key: &str) -> String {
        media_disk_cache::canonicalize_url(key).unwrap_or_else(|_| key.to_string())
    }

    fn get_memory_only(&self, key: &str) -> Option<CachedProxyEntry> {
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

    pub async fn get_async(&self, key: &str) -> Option<(CachedProxyEntry, CacheHitTier)> {
        let canon = Self::normalize_key(key);
        if let Some(hit) = self.get_memory_only(&canon) {
            return Some((hit, CacheHitTier::Ram));
        }
        let disk = self.disk.clone();
        let key_owned = canon.clone();
        let disk_entry = tokio::task::spawn_blocking(move || disk.get(&key_owned))
            .await
            .ok()
            .flatten()?;
        let shared: Arc<[u8]> = Arc::from(disk_entry.bytes);
        self.insert_memory_only(
            canon,
            Arc::clone(&shared),
            disk_entry.content_type.clone(),
            disk_entry.media_kind,
        );
        Some((
            CachedProxyEntry {
                bytes: shared,
                content_type: disk_entry.content_type,
                media_kind: disk_entry.media_kind,
                inserted_at: Instant::now(),
            },
            CacheHitTier::Disk,
        ))
    }

    fn insert_memory_only(
        &self,
        key: String,
        bytes: Arc<[u8]>,
        content_type: String,
        media_kind: MediaKind,
    ) {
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
                media_kind,
                inserted_at: Instant::now(),
            },
        );
        guard.order.push_back(key);
    }

    pub fn insert_async(
        &self,
        key: String,
        bytes: impl Into<Arc<[u8]>>,
        content_type: String,
        media_kind: MediaKind,
        card_id: Option<String>,
    ) {
        let canon = Self::normalize_key(&key);
        let bytes: Arc<[u8]> = bytes.into();
        self.insert_memory_only(
            canon.clone(),
            Arc::clone(&bytes),
            content_type.clone(),
            media_kind,
        );
        let disk = self.disk.clone();
        tokio::task::spawn_blocking(move || {
            let _ = disk.put(&canon, &bytes, Some(&content_type), card_id.as_deref());
        });
    }

    /// Clears only in-RAM LRU entries while preserving persistent `proxy_cache/` disk blobs.
    pub fn purge_memory(&self) -> usize {
        if let Ok(mut guard) = self.inner.lock() {
            let f = guard.total_bytes;
            guard.entries.clear();
            guard.order.clear();
            guard.total_bytes = 0;
            f
        } else {
            0
        }
    }

    /// Clears both RAM LRU and persistent disk cache (explicit user wipe only).
    pub fn purge(&self) -> usize {
        let freed = self.purge_memory();
        let _ = self.disk.purge_disk();
        freed
    }

    pub fn stats(&self) -> ProxyCacheStats {
        let (ram_bytes, ram_entries) = self
            .inner
            .lock()
            .map(|g| (g.total_bytes, g.entries.len()))
            .unwrap_or((0, 0));
        ProxyCacheStats {
            ram_bytes,
            ram_entries,
            disk: self.disk.stats(),
        }
    }
}

#[tauri::command]
pub fn sandbox_proxy_cache_stats(cache: State<'_, SandboxProxyCache>) -> ProxyCacheStats {
    cache.stats()
}

#[tauri::command]
pub fn sandbox_purge_proxy_cache(
    cache: State<'_, SandboxProxyCache>,
    include_disk: Option<bool>,
) -> usize {
    if include_disk.unwrap_or(false) {
        cache.purge()
    } else {
        cache.purge_memory()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ByteRangeSpec {
    Full,
    Partial { start: usize, end: usize },
    Unsatisfiable,
}

fn parse_http_byte_range(header_val: &str, total_len: usize) -> ByteRangeSpec {
    let trimmed = header_val.trim();
    let Some(rest) = trimmed
        .strip_prefix("bytes=")
        .or_else(|| trimmed.strip_prefix("BYTES="))
    else {
        return ByteRangeSpec::Full;
    };
    let first_spec = rest.split(',').next().unwrap_or("").trim();
    if first_spec.is_empty() {
        return ByteRangeSpec::Full;
    }
    if total_len == 0 {
        return ByteRangeSpec::Unsatisfiable;
    }
    let Some((start_str, end_str)) = first_spec.split_once('-') else {
        return ByteRangeSpec::Full;
    };
    let start_s = start_str.trim();
    let end_s = end_str.trim();
    if start_s.is_empty() {
        let Ok(suffix) = end_s.parse::<usize>() else {
            return ByteRangeSpec::Unsatisfiable;
        };
        if suffix == 0 {
            return ByteRangeSpec::Unsatisfiable;
        }
        let len = suffix.min(total_len);
        return ByteRangeSpec::Partial {
            start: total_len - len,
            end: total_len - 1,
        };
    }
    let Ok(start) = start_s.parse::<usize>() else {
        return ByteRangeSpec::Unsatisfiable;
    };
    if start >= total_len {
        return ByteRangeSpec::Unsatisfiable;
    }
    let end = if end_s.is_empty() {
        total_len - 1
    } else {
        let Ok(parsed_end) = end_s.parse::<usize>() else {
            return ByteRangeSpec::Unsatisfiable;
        };
        if parsed_end < start {
            return ByteRangeSpec::Unsatisfiable;
        }
        parsed_end.min(total_len - 1)
    };
    ByteRangeSpec::Partial { start, end }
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

fn build_file_response(
    status: StatusCode,
    content_type: &str,
    cache_control: &str,
    content_length: u64,
    body: Vec<u8>,
) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, cache_control)
        .header(header::CONTENT_LENGTH, content_length.to_string())
        .header("X-Content-Type-Options", "nosniff")
        .header("Cross-Origin-Resource-Policy", "same-origin")
        .body(body)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

fn proxy_cache_control_for_media(media_kind: MediaKind) -> &'static str {
    if media_kind.is_permanent() {
        "public, max-age=31536000, immutable"
    } else {
        "public, max-age=300"
    }
}

fn with_cache_header(mut resp: Response<Vec<u8>>, cache_status: &'static str) -> Response<Vec<u8>> {
    if let Ok(val) = header::HeaderValue::from_str(cache_status) {
        resp.headers_mut().insert("X-Elaina-Cache", val);
    }
    resp
}

fn build_proxy_error_response(
    status: StatusCode,
    content_type: &str,
    body: Vec<u8>,
) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .header("Cross-Origin-Resource-Policy", "cross-origin")
        .header("X-Elaina-Cache", "BYPASS")
        .body(body)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

fn request_accept_expects_media(accept: Option<&str>) -> bool {
    let Some(raw) = accept else {
        return false;
    };
    let lower = raw.to_ascii_lowercase();
    if lower.contains("text/html") {
        return false;
    }
    lower.contains("image/")
        || lower.contains("audio/")
        || lower.contains("video/")
        || lower.contains("font/")
}

fn host_specific_referer(host: &str) -> Option<&'static str> {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    if h == "i.pximg.net" || h.ends_with(".pximg.net") {
        Some("https://www.pixiv.net/")
    } else if h.ends_with(".sinaimg.cn") || h == "sinaimg.cn" {
        Some("https://weibo.com/")
    } else if h.ends_with(".nga.178.com") {
        Some("https://bbs.nga.cn/")
    } else {
        None
    }
}

fn build_media_or_ranged_response(
    bytes: &[u8],
    content_type: &str,
    cache_control: &str,
    range_header: Option<&str>,
    is_head: bool,
) -> Response<Vec<u8>> {
    let total = bytes.len();
    if let Some(rh) = range_header {
        match parse_http_byte_range(rh, total) {
            ByteRangeSpec::Partial { start, end } => {
                let slice_len = end - start + 1;
                let body = if is_head {
                    Vec::new()
                } else {
                    bytes[start..=end].to_vec()
                };
                return Response::builder()
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_TYPE, content_type)
                    .header(header::CACHE_CONTROL, cache_control)
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{total}"))
                    .header(header::CONTENT_LENGTH, slice_len.to_string())
                    .header("X-Content-Type-Options", "nosniff")
                    .header("Cross-Origin-Resource-Policy", "cross-origin")
                    .body(body)
                    .unwrap_or_else(|_| Response::new(Vec::new()));
            }
            ByteRangeSpec::Unsatisfiable => {
                return Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
                    .header(header::CACHE_CONTROL, "no-store")
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(header::CONTENT_RANGE, format!("bytes */{total}"))
                    .header(header::CONTENT_LENGTH, "0")
                    .header("X-Content-Type-Options", "nosniff")
                    .header("Cross-Origin-Resource-Policy", "cross-origin")
                    .body(Vec::new())
                    .unwrap_or_else(|_| Response::new(Vec::new()));
            }
            ByteRangeSpec::Full => {}
        }
    }
    let body = if is_head { Vec::new() } else { bytes.to_vec() };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, cache_control)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, total.to_string())
        .header("X-Content-Type-Options", "nosniff")
        .header("Cross-Origin-Resource-Policy", "cross-origin")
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

fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    let is_cgnat = o[0] == 100 && (o[1] & 0b1100_0000) == 64;
    let is_benchmark = o[0] == 198 && (o[1] == 18 || o[1] == 19);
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

fn is_public_ip(ip: IpAddr) -> bool {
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
            let is_unique_local = (seg0 & 0xfe00) == 0xfc00;
            let is_link_local = (seg0 & 0xffc0) == 0xfe80;
            let is_site_local = (seg0 & 0xffc0) == 0xfec0;
            !(is_unique_local || is_link_local || is_site_local)
        }
    }
}

fn is_tun_fake_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 198 && (o[1] == 18 || o[1] == 19)
}

fn is_allowed_dns_resolved_ip(ip: IpAddr) -> bool {
    if is_public_ip(ip) {
        return true;
    }
    match ip {
        IpAddr::V4(v4) => is_tun_fake_ipv4(v4),
        IpAddr::V6(v6) => v6.to_ipv4_mapped().is_some_and(is_tun_fake_ipv4),
    }
}

fn has_explicit_env_proxy() -> bool {
    [
        "HTTPS_PROXY",
        "https_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "ALL_PROXY",
        "all_proxy",
    ]
    .iter()
    .any(|key| std::env::var(key).is_ok_and(|v| !v.trim().is_empty()))
}

enum ProxyValidationError {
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

fn validate_proxy_url_static(raw_url: &str) -> Result<Url, ProxyValidationError> {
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
        return Err(ProxyValidationError::BadUrl(
            "embedded credentials disallowed".into(),
        ));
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

async fn resolve_and_validate_proxy_target(url: &Url) -> Result<SocketAddr, ProxyValidationError> {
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
        if !is_allowed_dns_resolved_ip(addr.ip()) {
            return Err(ProxyValidationError::ForbiddenIp(addr.ip().to_string()));
        }
    }
    Ok(addrs[0])
}

fn resolve_redirect_url(current: &Url, location: &str) -> Result<Url, ProxyValidationError> {
    let joined = current
        .join(location.trim())
        .map_err(|e| ProxyValidationError::BadUrl(e.to_string()))?;
    validate_proxy_url_static(joined.as_str())
}

fn percent_decode_with_plus(input: &str, plus_as_space: bool) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' if plus_as_space => {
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

fn extract_query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return percent_decode_with_plus(v, true);
        }
    }
    None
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
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else if lower.ends_with(".avif") {
        "image/avif"
    } else if lower.ends_with(".mp3") {
        "audio/mpeg"
    } else if lower.ends_with(".ogg") || lower.ends_with(".oga") || lower.ends_with(".opus") {
        "audio/ogg"
    } else if lower.ends_with(".wav") {
        "audio/wav"
    } else if lower.ends_with(".m4a") {
        "audio/mp4"
    } else if lower.ends_with(".mp4") || lower.ends_with(".m4v") {
        "video/mp4"
    } else if lower.ends_with(".webm") {
        "video/webm"
    } else if lower.ends_with(".woff2") {
        "font/woff2"
    } else if lower.ends_with(".woff") {
        "font/woff"
    } else if lower.ends_with(".ttf") {
        "font/ttf"
    } else if lower.ends_with(".otf") {
        "font/otf"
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

fn normalize_proxy_content_type(upstream_ct: Option<&str>, url_path: &str) -> String {
    let raw = upstream_ct.map(str::trim).unwrap_or("");
    let lower = raw.to_ascii_lowercase();
    if !raw.is_empty() && !lower.starts_with("application/octet-stream") {
        return raw.to_string();
    }
    let guessed = guess_mime_type(url_path, raw);
    if guessed != "application/octet-stream" {
        guessed.to_string()
    } else if !raw.is_empty() {
        raw.to_string()
    } else {
        "application/octet-stream".to_string()
    }
}

async fn fetch_proxy_url(
    raw_url: &str,
    cache: &SandboxProxyCache,
    range_header: Option<&str>,
    is_head: bool,
    bypass_cache: bool,
    card_id: Option<&str>,
    request_accept: Option<&str>,
) -> Response<Vec<u8>> {
    let canonical_raw =
        media_disk_cache::canonicalize_url(raw_url).unwrap_or_else(|_| raw_url.trim().to_string());
    let mut current_url = match validate_proxy_url_static(&canonical_raw) {
        Ok(u) => u,
        Err(err) => {
            return build_proxy_error_response(
                StatusCode::FORBIDDEN,
                "text/plain; charset=utf-8",
                err.to_string().into_bytes(),
            );
        }
    };

    let cache_key = current_url.as_str().to_string();
    if !bypass_cache {
        if let Some((hit, tier)) = cache.get_async(&cache_key).await {
            let ct = normalize_proxy_content_type(Some(&hit.content_type), current_url.path());
            let resp = build_media_or_ranged_response(
                &hit.bytes,
                &ct,
                proxy_cache_control_for_media(hit.media_kind),
                range_header,
                is_head,
            );
            return with_cache_header(resp, tier.header_value());
        }
    }

    let use_env_proxy = has_explicit_env_proxy();
    let sf_key = if bypass_cache {
        format!("bypass:{cache_key}")
    } else {
        cache_key.clone()
    };

    struct InFlightGuard {
        map: Arc<
            tokio::sync::Mutex<HashMap<String, Arc<tokio::sync::watch::Sender<SingleflightState>>>>,
        >,
        key: String,
        tx: Arc<tokio::sync::watch::Sender<SingleflightState>>,
        completed: bool,
    }
    impl InFlightGuard {
        fn finish_cached(&mut self) {
            self.completed = true;
            let _ = self.tx.send(SingleflightState::Cached);
        }

        fn finish_direct_ok(
            &mut self,
            content_type: &str,
            body: Vec<u8>,
            range_header: Option<&str>,
            is_head: bool,
        ) -> Response<Vec<u8>> {
            self.completed = true;
            let shared_body: Arc<[u8]> = Arc::from(body.as_slice());
            let _ = self.tx.send(SingleflightState::DirectOk {
                content_type: content_type.to_string(),
                body: shared_body,
            });
            with_cache_header(
                build_media_or_ranged_response(
                    &body,
                    content_type,
                    "no-store",
                    range_header,
                    is_head,
                ),
                "BYPASS",
            )
        }

        fn finish_error_response(
            &mut self,
            status: StatusCode,
            content_type: &str,
            body: Vec<u8>,
            is_head: bool,
        ) -> Response<Vec<u8>> {
            self.completed = true;
            let shared_body: Arc<[u8]> = Arc::from(body.as_slice());
            let _ = self.tx.send(SingleflightState::Error {
                status,
                content_type: content_type.to_string(),
                body: shared_body,
            });
            build_proxy_error_response(
                status,
                content_type,
                if is_head { Vec::new() } else { body },
            )
        }

        fn finish_text_error(
            &mut self,
            status: StatusCode,
            message: impl Into<String>,
            is_head: bool,
        ) -> Response<Vec<u8>> {
            self.finish_error_response(
                status,
                "text/plain; charset=utf-8",
                message.into().into_bytes(),
                is_head,
            )
        }
    }
    impl Drop for InFlightGuard {
        fn drop(&mut self) {
            if !self.completed {
                let _ = self.tx.send(SingleflightState::Aborted);
            }
            if let Ok(mut guard) = self.map.try_lock() {
                if guard
                    .get(&self.key)
                    .is_some_and(|existing| Arc::ptr_eq(existing, &self.tx))
                {
                    guard.remove(&self.key);
                }
            } else {
                let map = Arc::clone(&self.map);
                let key = self.key.clone();
                let tx = Arc::clone(&self.tx);
                tokio::spawn(async move {
                    let mut guard = map.lock().await;
                    if guard
                        .get(&key)
                        .is_some_and(|existing| Arc::ptr_eq(existing, &tx))
                    {
                        guard.remove(&key);
                    }
                });
            }
        }
    }

    let mut in_flight_guard = loop {
        let state = {
            let mut map = cache.in_flight.lock().await;
            if let Some(tx) = map
                .get(&sf_key)
                .filter(|tx| matches!(*tx.borrow(), SingleflightState::Pending))
            {
                Ok(tx.subscribe())
            } else {
                let (tx, _rx) = tokio::sync::watch::channel(SingleflightState::Pending);
                let tx = Arc::new(tx);
                map.insert(sf_key.clone(), Arc::clone(&tx));
                Err(tx)
            }
        };
        match state {
            Ok(mut rx) => {
                let outcome = match tokio::time::timeout(
                    Duration::from_secs(PROXY_TIMEOUT_SECS + 2),
                    rx.wait_for(|s| !matches!(s, SingleflightState::Pending)),
                )
                .await
                {
                    Ok(Ok(guard)) => guard.clone(),
                    _ => SingleflightState::Aborted,
                };
                match outcome {
                    SingleflightState::Cached => {
                        if let Some((hit, tier)) = cache.get_async(&cache_key).await {
                            let ct = normalize_proxy_content_type(
                                Some(&hit.content_type),
                                current_url.path(),
                            );
                            let resp = build_media_or_ranged_response(
                                &hit.bytes,
                                &ct,
                                proxy_cache_control_for_media(hit.media_kind),
                                range_header,
                                is_head,
                            );
                            return with_cache_header(resp, tier.header_value());
                        }
                        continue;
                    }
                    SingleflightState::DirectOk { content_type, body } => {
                        return with_cache_header(
                            build_media_or_ranged_response(
                                &body,
                                &content_type,
                                "no-store",
                                range_header,
                                is_head,
                            ),
                            "BYPASS",
                        );
                    }
                    SingleflightState::Error {
                        status,
                        content_type,
                        body,
                    } => {
                        return build_proxy_error_response(
                            status,
                            &content_type,
                            if is_head { Vec::new() } else { body.to_vec() },
                        );
                    }
                    SingleflightState::Pending | SingleflightState::Aborted => continue,
                }
            }
            Err(tx) => {
                break InFlightGuard {
                    map: Arc::clone(&cache.in_flight),
                    key: sf_key.clone(),
                    tx,
                    completed: false,
                };
            }
        }
    };

    let client = shared_proxy_http_client(use_env_proxy);
    let mut retried_with_referer = false;
    for hop in 0..=PROXY_MAX_REDIRECTS {
        if !use_env_proxy {
            if let Err(err) = resolve_and_validate_proxy_target(&current_url).await {
                return match err {
                    ProxyValidationError::DnsFailure(e) => in_flight_guard.finish_text_error(
                        StatusCode::BAD_GATEWAY,
                        format!("Proxy DNS error: {e}"),
                        is_head,
                    ),
                    other => in_flight_guard.finish_text_error(
                        StatusCode::FORBIDDEN,
                        other.to_string(),
                        is_head,
                    ),
                };
            }
        }

        let mut req_builder = client
            .get(current_url.clone())
            .header(reqwest::header::ACCEPT, BROWSER_PROXY_ACCEPT)
            .header(reqwest::header::ACCEPT_LANGUAGE, "zh-CN,zh;q=0.9,en;q=0.8");
        if retried_with_referer {
            if let Some(referer) = current_url.host_str().and_then(host_specific_referer) {
                req_builder = req_builder.header(reqwest::header::REFERER, referer);
            }
        }

        let mut resp = match req_builder.send().await {
            Ok(r) => r,
            Err(e) if e.is_timeout() => {
                return in_flight_guard.finish_text_error(
                    StatusCode::GATEWAY_TIMEOUT,
                    "Proxy upstream timed out",
                    is_head,
                );
            }
            Err(e) => {
                return in_flight_guard.finish_text_error(
                    StatusCode::BAD_GATEWAY,
                    format!("Proxy upstream error: {e}"),
                    is_head,
                );
            }
        };

        if resp.status() == reqwest::StatusCode::FORBIDDEN && !retried_with_referer {
            if let Some(referer) = current_url.host_str().and_then(host_specific_referer) {
                retried_with_referer = true;
                resp = match client
                    .get(current_url.clone())
                    .header(reqwest::header::ACCEPT, BROWSER_PROXY_ACCEPT)
                    .header(reqwest::header::ACCEPT_LANGUAGE, "zh-CN,zh;q=0.9,en;q=0.8")
                    .header(reqwest::header::REFERER, referer)
                    .send()
                    .await
                {
                    Ok(r) => r,
                    Err(e) if e.is_timeout() => {
                        return in_flight_guard.finish_text_error(
                            StatusCode::GATEWAY_TIMEOUT,
                            "Proxy upstream timed out",
                            is_head,
                        );
                    }
                    Err(e) => {
                        return in_flight_guard.finish_text_error(
                            StatusCode::BAD_GATEWAY,
                            format!("Proxy upstream error: {e}"),
                            is_head,
                        );
                    }
                };
            }
        }

        let status = resp.status();
        if status.is_redirection() {
            if hop >= PROXY_MAX_REDIRECTS {
                return in_flight_guard.finish_text_error(
                    StatusCode::BAD_GATEWAY,
                    "Too many redirects",
                    is_head,
                );
            }
            let Some(loc) = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
            else {
                return in_flight_guard.finish_text_error(
                    StatusCode::BAD_GATEWAY,
                    "Redirect missing Location",
                    is_head,
                );
            };
            match resolve_redirect_url(&current_url, loc) {
                Ok(next) => {
                    current_url = next;
                    continue;
                }
                Err(err) => {
                    return in_flight_guard.finish_text_error(
                        StatusCode::FORBIDDEN,
                        err.to_string(),
                        is_head,
                    );
                }
            }
        }

        if let Some(len) = resp.content_length() {
            if len as usize > PROXY_MAX_PAYLOAD_BYTES {
                return in_flight_guard.finish_text_error(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "Proxy payload exceeds 25 MiB cap",
                    is_head,
                );
            }
        }

        let raw_upstream_ct = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let fallback_content_type =
            normalize_proxy_content_type(raw_upstream_ct.as_deref(), current_url.path());

        let mut body = Vec::new();
        while let Some(chunk) = match resp.chunk().await {
            Ok(c) => c,
            Err(e) if e.is_timeout() => {
                return in_flight_guard.finish_text_error(
                    StatusCode::GATEWAY_TIMEOUT,
                    "Proxy body read timed out",
                    is_head,
                );
            }
            Err(e) => {
                return in_flight_guard.finish_text_error(
                    StatusCode::BAD_GATEWAY,
                    format!("Proxy stream read error: {e}"),
                    is_head,
                );
            }
        } {
            if body.len().saturating_add(chunk.len()) > PROXY_MAX_PAYLOAD_BYTES {
                return in_flight_guard.finish_text_error(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "Proxy payload exceeds 25 MiB cap",
                    is_head,
                );
            }
            body.extend_from_slice(&chunk);
        }

        let status_code =
            StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
        if status_code == StatusCode::OK {
            match media_disk_cache::classify_payload_for_cache(
                &body,
                raw_upstream_ct.as_deref(),
                current_url.path(),
            ) {
                Ok((normalized_ct, media_kind)) => {
                    let shared: Arc<[u8]> = Arc::from(body.as_slice());
                    cache.insert_async(
                        cache_key,
                        shared,
                        normalized_ct.clone(),
                        media_kind,
                        card_id.map(str::to_string),
                    );
                    in_flight_guard.finish_cached();
                    let resp = build_media_or_ranged_response(
                        &body,
                        &normalized_ct,
                        proxy_cache_control_for_media(media_kind),
                        range_header,
                        is_head,
                    );
                    return with_cache_header(resp, "MISS");
                }
                Err(PutOutcome::RejectedHtml) => {
                    let expects_media = request_accept_expects_media(request_accept)
                        || media_disk_cache::url_or_mime_expects_media(current_url.path(), None)
                        || media_disk_cache::looks_like_error_or_challenge_html(&body);
                    if expects_media {
                        return in_flight_guard.finish_text_error(
                            StatusCode::BAD_GATEWAY,
                            "Upstream returned HTML/challenge error page instead of media",
                            is_head,
                        );
                    }
                    return in_flight_guard.finish_direct_ok(
                        &fallback_content_type,
                        body,
                        range_header,
                        is_head,
                    );
                }
                Err(PutOutcome::RejectedInvalidMedia) => {
                    return in_flight_guard.finish_text_error(
                        StatusCode::BAD_GATEWAY,
                        "Upstream returned invalid or corrupted media payload",
                        is_head,
                    );
                }
                Err(PutOutcome::RejectedEmptyOrOversized) => {
                    return in_flight_guard.finish_text_error(
                        StatusCode::BAD_GATEWAY,
                        "Upstream returned empty or oversized payload",
                        is_head,
                    );
                }
                Err(PutOutcome::Stored { .. }) => unreachable!(),
            }
        }
        return in_flight_guard.finish_error_response(
            status_code,
            &fallback_content_type,
            body,
            is_head,
        );
    }

    in_flight_guard.finish_text_error(
        StatusCode::BAD_GATEWAY,
        "Proxy redirect resolution failed",
        is_head,
    )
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

fn serve_embedded_sandbox_asset(app: &AppHandle, rel_path: &str) -> Response<Vec<u8>> {
    let Some(clean) = sanitize_asset_rel_path(rel_path) else {
        return text_error_response(StatusCode::BAD_REQUEST, "Invalid sandbox asset path");
    };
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

async fn serve_local_gallery_image(
    app: &AppHandle,
    card_id: &str,
    rel_path: &str,
    is_head: bool,
) -> Response<Vec<u8>> {
    let Some(state) = app.try_state::<ManagedMobileState>() else {
        return text_error_response(StatusCode::SERVICE_UNAVAILABLE, "App state not ready");
    };
    let runtime = state.lock().ok().and_then(|guard| guard.runtime.clone());
    let Some(runtime) = runtime else {
        return text_error_response(StatusCode::SERVICE_UNAVAILABLE, "Runtime not ready");
    };
    let card_id = card_id.to_string();
    let rel_path = rel_path.to_string();
    let result = tokio::task::spawn_blocking(move || {
        let Some(file_path) = runtime.resolve_theater_gallery_image_file(&card_id, &rel_path)
        else {
            return Err((StatusCode::NOT_FOUND, "Gallery image not found"));
        };
        let Ok(meta) = std::fs::metadata(&file_path) else {
            return Err((StatusCode::NOT_FOUND, "Gallery image unreadable"));
        };
        let content_len = meta.len();
        if content_len as usize > PROXY_MAX_PAYLOAD_BYTES {
            return Err((
                StatusCode::PAYLOAD_TOO_LARGE,
                "Gallery image exceeds 25 MiB cap",
            ));
        }
        let mime = guess_mime_type(&file_path.to_string_lossy(), "application/octet-stream");
        if is_head {
            return Ok((Vec::new(), mime, content_len));
        }
        let Ok(bytes) = std::fs::read(&file_path) else {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to read gallery image",
            ));
        };
        let actual_len = bytes.len() as u64;
        Ok((bytes, mime, actual_len))
    })
    .await;

    match result {
        Ok(Ok((bytes, mime, content_len))) => {
            build_file_response(StatusCode::OK, mime, "public, max-age=300", content_len, bytes)
        }
        Ok(Err((status, msg))) => text_error_response(status, msg),
        Err(_) => text_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Gallery image read task failed",
        ),
    }
}

fn font_mime_for_extension(ext: &str) -> Option<&'static str> {
    match ext.to_ascii_lowercase().as_str() {
        "woff2" => Some("font/woff2"),
        "woff" => Some("font/woff"),
        "ttf" => Some("font/ttf"),
        "otf" => Some("font/otf"),
        _ => None,
    }
}

async fn serve_local_font(raw_filename: &str, is_head: bool) -> Response<Vec<u8>> {
    let fonts_dir = elaina_core::infra::loader::paths::get_project_root()
        .join("Data")
        .join("Fonts");
    let raw_filename = raw_filename.to_string();
    let result = tokio::task::spawn_blocking(move || {
        let decoded = percent_decode_with_plus(&raw_filename, false)
            .ok_or((StatusCode::BAD_REQUEST, "Invalid font filename encoding"))?;
        let name = decoded.trim();
        if name.is_empty()
            || name == "."
            || name == ".."
            || name.contains("..")
            || name.contains('/')
            || name.contains('\\')
            || name.contains(':')
            || name.contains('\0')
        {
            return Err((StatusCode::BAD_REQUEST, "Invalid font filename"));
        }
        let ext = Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        let mime = font_mime_for_extension(ext)
            .ok_or((StatusCode::FORBIDDEN, "Unsupported font extension"))?;
        let canonical_dir = std::fs::canonicalize(&fonts_dir)
            .map_err(|_| (StatusCode::NOT_FOUND, "Fonts directory not found"))?;
        let canonical_file = std::fs::canonicalize(canonical_dir.join(name))
            .map_err(|_| (StatusCode::NOT_FOUND, "Font file not found"))?;
        if !canonical_file.starts_with(&canonical_dir) || !canonical_file.is_file() {
            return Err((StatusCode::FORBIDDEN, "Font path escapes Data/Fonts"));
        }
        let meta = std::fs::metadata(&canonical_file)
            .map_err(|_| (StatusCode::NOT_FOUND, "Font file unreadable"))?;
        let content_len = meta.len();
        if content_len as usize > FONT_MAX_PAYLOAD_BYTES {
            return Err((StatusCode::PAYLOAD_TOO_LARGE, "Font file exceeds 32 MiB cap"));
        }
        if is_head {
            return Ok((Vec::new(), mime, content_len));
        }
        let bytes = std::fs::read(&canonical_file)
            .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Failed to read font file"))?;
        let actual_len = bytes.len() as u64;
        Ok((bytes, mime, actual_len))
    })
    .await;

    match result {
        Ok(Ok((bytes, mime, content_len))) => {
            build_file_response(StatusCode::OK, mime, "public, max-age=86400", content_len, bytes)
        }
        Ok(Err((status, msg))) => text_error_response(status, msg),
        Err(_) => text_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Font read task failed"),
    }
}

pub async fn handle_sandbox_request(
    app: &AppHandle,
    cache: &SandboxProxyCache,
    request: Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let is_head = match *request.method() {
        Method::GET => false,
        Method::HEAD => true,
        _ => {
            return Response::builder()
                .status(StatusCode::METHOD_NOT_ALLOWED)
                .header(header::ALLOW, "GET, HEAD")
                .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
                .body(b"elaina-sandbox protocol accepts GET and HEAD requests only".to_vec())
                .unwrap_or_else(|_| Response::new(Vec::new()));
        }
    };
    let range_header = request
        .headers()
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .map(ToOwned::to_owned);
    let accept_header = request
        .headers()
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .map(ToOwned::to_owned);

    let uri = request.uri();
    let path = uri.path();
    if path == "/proxy" {
        let Some(query) = uri.query() else {
            return build_proxy_error_response(
                StatusCode::BAD_REQUEST,
                "text/plain; charset=utf-8",
                b"Missing ?url= query parameter".to_vec(),
            );
        };
        let Some(target) = extract_query_param(query, "url") else {
            return build_proxy_error_response(
                StatusCode::BAD_REQUEST,
                "text/plain; charset=utf-8",
                b"Invalid or missing url parameter".to_vec(),
            );
        };
        let bypass_cache = extract_query_param(query, "bypass_cache")
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
        let card_id = extract_query_param(query, "card").filter(|s| !s.trim().is_empty());
        return fetch_proxy_url(
            &target,
            cache,
            range_header.as_deref(),
            is_head,
            bypass_cache,
            card_id.as_deref(),
            accept_header.as_deref(),
        )
        .await;
    }

    if path == "/gallery" {
        let Some(query) = uri.query() else {
            return text_error_response(StatusCode::BAD_REQUEST, "Missing gallery query parameters");
        };
        let (Some(card_id), Some(rel_path)) = (
            extract_query_param(query, "card"),
            extract_query_param(query, "path"),
        ) else {
            return text_error_response(StatusCode::BAD_REQUEST, "Missing card or path parameter");
        };
        let mut resp = serve_local_gallery_image(app, &card_id, &rel_path, is_head).await;
        if is_head {
            resp.body_mut().clear();
        }
        return resp;
    }

    if let Some(font_name) = path.strip_prefix("/fonts/") {
        let mut resp = serve_local_font(font_name, is_head).await;
        if is_head {
            resp.body_mut().clear();
        }
        return resp;
    }

    let mut resp = serve_embedded_sandbox_asset(app, path);
    if is_head {
        resp.body_mut().clear();
    }
    resp
}
