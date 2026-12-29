use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use reqwest::Url;
use serde::Serialize;

use crate::infra::media_disk_cache::{
    self, MediaDiskCache, MediaDiskCacheStats, MediaKind, PutOutcome, DEFAULT_ANDROID_MAX_BYTES,
    DEFAULT_DESKTOP_MAX_BYTES,
};
use crate::infra::net_ssrf::{self, SsrfSafeDnsResolver};

pub use crate::infra::net_ssrf::{
    has_explicit_env_proxy, is_allowed_dns_resolved_ip, is_public_ip, is_public_ipv4,
    resolve_redirect_url, validate_public_http_url as validate_proxy_url_static,
    SsrfValidationError as ProxyValidationError,
};

pub const SANDBOX_SCHEME: &str = "elaina-sandbox";
pub const PROXY_TIMEOUT_SECS: u64 = 25;
pub const PROXY_MAX_PAYLOAD_BYTES: usize = 25 * 1024 * 1024; // 25 MiB
pub const FONT_MAX_PAYLOAD_BYTES: usize = 32 * 1024 * 1024; // 32 MiB local CJK font cap
pub const DESKTOP_PROXY_CACHE_MAX_BYTES: usize = 96 * 1024 * 1024; // 96 MiB in-memory LRU
pub const ANDROID_PROXY_CACHE_MAX_BYTES: usize = 48 * 1024 * 1024; // 48 MiB in-memory LRU
pub const PROXY_MAX_REDIRECTS: usize = 5;
pub const PROXY_CACHE_TTL_SECS: u64 = 3600;

pub const DESKTOP_PROXY_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
pub const ANDROID_PROXY_USER_AGENT: &str = "Mozilla/5.0 (Linux; Android 14; Mobile) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36";
pub const BROWSER_PROXY_ACCEPT: &str =
    "image/avif,image/webp,image/apng,image/svg+xml,image/*,audio/*,video/*,*/*;q=0.8";

/// Explicit platform profile separating Desktop vs Android cache limits, User-Agent,
/// CORP/CORS headers, and protocol capabilities while sharing the core protocol engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxPlatformProfile {
    pub platform_name: &'static str,
    pub user_agent: &'static str,
    pub ram_cache_max_bytes: usize,
    pub disk_cache_max_bytes: u64,
    pub proxy_cache_ttl: Duration,
    pub proxy_corp_policy: &'static str,
    pub static_asset_corp_policy: &'static str,
    pub proxy_cors_allow_origin: Option<&'static str>,
    pub enable_head_probe: bool,
}

impl SandboxPlatformProfile {
    /// Desktop profile: 96 MiB RAM LRU, 2 GiB persistent disk cache, Desktop Chrome UA.
    pub fn desktop() -> Self {
        Self {
            platform_name: "desktop",
            user_agent: DESKTOP_PROXY_USER_AGENT,
            ram_cache_max_bytes: DESKTOP_PROXY_CACHE_MAX_BYTES,
            disk_cache_max_bytes: DEFAULT_DESKTOP_MAX_BYTES,
            proxy_cache_ttl: Duration::from_secs(PROXY_CACHE_TTL_SECS),
            proxy_corp_policy: "cross-origin",
            static_asset_corp_policy: "same-origin",
            proxy_cors_allow_origin: None,
            enable_head_probe: true,
        }
    }

    /// Android profile: 48 MiB RAM LRU, 512 MiB persistent disk cache, Android Mobile Chrome UA.
    pub fn android() -> Self {
        Self {
            platform_name: "android",
            user_agent: ANDROID_PROXY_USER_AGENT,
            ram_cache_max_bytes: ANDROID_PROXY_CACHE_MAX_BYTES,
            disk_cache_max_bytes: DEFAULT_ANDROID_MAX_BYTES,
            proxy_cache_ttl: Duration::from_secs(PROXY_CACHE_TTL_SECS),
            proxy_corp_policy: "cross-origin",
            static_asset_corp_policy: "same-origin",
            proxy_cors_allow_origin: None,
            enable_head_probe: true,
        }
    }
}

/// Framework-agnostic HTTP request payload accepted by `handle_sandbox_http_request`.
#[derive(Debug, Clone)]
pub struct SandboxHttpRequest {
    pub method: String,
    pub path: String,
    pub query: Option<String>,
    pub range_header: Option<String>,
    pub accept_header: Option<String>,
}

/// Framework-agnostic HTTP response returned by `elaina-core::infra::sandbox_protocol`.
/// Desktop and Android Tauri adapters convert this directly into `tauri::http::Response<Vec<u8>>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxHttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl SandboxHttpResponse {
    pub fn new(status: u16, headers: Vec<(String, String)>, body: Vec<u8>) -> Self {
        Self {
            status,
            headers,
            body,
        }
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .rev()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn set_header(&mut self, name: impl Into<String>, value: impl Into<String>) {
        let name = name.into();
        let value = value.into();
        if let Some((_, v)) = self
            .headers
            .iter_mut()
            .find(|(k, _)| k.eq_ignore_ascii_case(&name))
        {
            *v = value;
        } else {
            self.headers.push((name, value));
        }
    }
}

/// Platform-resolved static sandbox asset returned by the static asset resolver callback.
#[derive(Debug, Clone)]
pub struct ResolvedStaticAsset {
    pub bytes: Vec<u8>,
    pub mime_type: String,
}

/// Error returned by the platform gallery file resolver callback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GalleryResolveError {
    NotReady(&'static str),
    NotFound,
}

const PROXY_TRANSPORT_RETRY_DELAYS_MS: &[u64] = &[200, 600];

fn build_direct_proxy_http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .use_rustls_tls()
        .dns_resolver(Arc::new(SsrfSafeDnsResolver))
        .timeout(Duration::from_secs(PROXY_TIMEOUT_SECS))
        .connect_timeout(Duration::from_secs(12))
        .pool_idle_timeout(Duration::from_secs(30))
        .tcp_keepalive(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("Failed to initialize shared direct sandbox proxy HTTP client")
}

fn direct_proxy_client_cell() -> &'static std::sync::RwLock<reqwest::Client> {
    static CLIENT: OnceLock<std::sync::RwLock<reqwest::Client>> = OnceLock::new();
    CLIENT.get_or_init(|| std::sync::RwLock::new(build_direct_proxy_http_client()))
}

/// Dedicated HTTP client used only when an explicit `HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY`
/// environment variable is configured. Uses the OS DNS resolver so hostname-based local/LAN
/// proxies (e.g. `http://localhost:7890`, `http://proxy.local:7890`) are not rejected by
/// `SsrfSafeDnsResolver`, while `validate_proxy_url_static` still guards target & redirect URLs.
fn build_env_proxy_http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .use_rustls_tls()
        .timeout(Duration::from_secs(PROXY_TIMEOUT_SECS))
        .connect_timeout(Duration::from_secs(12))
        .pool_idle_timeout(Duration::from_secs(30))
        .tcp_keepalive(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("Failed to initialize shared env-proxy sandbox HTTP client")
}

fn env_proxy_client_cell() -> &'static std::sync::RwLock<reqwest::Client> {
    static CLIENT: OnceLock<std::sync::RwLock<reqwest::Client>> = OnceLock::new();
    CLIENT.get_or_init(|| std::sync::RwLock::new(build_env_proxy_http_client()))
}

fn shared_proxy_http_client(use_env_proxy: bool) -> reqwest::Client {
    let cell = if use_env_proxy {
        env_proxy_client_cell()
    } else {
        direct_proxy_client_cell()
    };
    cell.read().unwrap_or_else(|e| e.into_inner()).clone()
}

fn refresh_proxy_http_client(use_env_proxy: bool) -> reqwest::Client {
    let (cell, fresh) = if use_env_proxy {
        (env_proxy_client_cell(), build_env_proxy_http_client())
    } else {
        (direct_proxy_client_cell(), build_direct_proxy_http_client())
    };
    let mut guard = cell.write().unwrap_or_else(|e| e.into_inner());
    *guard = fresh.clone();
    fresh
}

fn is_retryable_proxy_transport_error(err: &reqwest::Error) -> bool {
    if err.is_connect() || err.is_timeout() || err.is_body() {
        return true;
    }
    if err.is_request() && err.status().is_none() {
        return true;
    }
    let mut source = std::error::Error::source(err);
    while let Some(cause) = source {
        if let Some(req_cause) = cause.downcast_ref::<reqwest::Error>() {
            if req_cause.is_connect() || req_cause.is_timeout() || req_cause.is_body() {
                return true;
            }
        }
        if let Some(io_cause) = cause.downcast_ref::<std::io::Error>() {
            if matches!(
                io_cause.kind(),
                std::io::ErrorKind::UnexpectedEof
                    | std::io::ErrorKind::ConnectionReset
                    | std::io::ErrorKind::ConnectionAborted
                    | std::io::ErrorKind::BrokenPipe
                    | std::io::ErrorKind::TimedOut
            ) {
                return true;
            }
        }
        source = cause.source();
    }
    let lower = crate::format_reqwest_error(err).to_ascii_lowercase();
    lower.contains("unexpected eof")
        || lower.contains("end of file before message length reached")
        || lower.contains("handshake")
        || lower.contains("connection reset")
        || lower.contains("broken pipe")
        || lower.contains("incomplete message")
        || lower.contains("incomplete body")
        || lower.contains("connection closed before message completed")
}

async fn send_proxy_request_with_retry<F>(
    client: &mut reqwest::Client,
    use_env_proxy: bool,
    build_req: F,
) -> Result<reqwest::Response, reqwest::Error>
where
    F: Fn(&reqwest::Client) -> reqwest::RequestBuilder,
{
    let mut attempt = 0usize;
    loop {
        match build_req(client).send().await {
            Ok(resp) => return Ok(resp),
            Err(err)
                if is_retryable_proxy_transport_error(&err)
                    && attempt < PROXY_TRANSPORT_RETRY_DELAYS_MS.len() =>
            {
                let delay_ms = PROXY_TRANSPORT_RETRY_DELAYS_MS[attempt];
                tracing::warn!(
                    attempt = attempt + 1,
                    delay_ms,
                    error = %crate::format_reqwest_error(&err),
                    "Sandbox proxy transport error; refreshing rustls client and retrying"
                );
                *client = refresh_proxy_http_client(use_env_proxy);
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                attempt += 1;
            }
            Err(err) => return Err(err),
        }
    }
}

#[derive(Debug)]
enum ProxyBodyReadError {
    TooLarge,
    Timeout,
    Transport(reqwest::Error),
}

async fn read_proxy_response_body_bounded(
    resp: &mut reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, ProxyBodyReadError> {
    let mut body = Vec::new();
    while let Some(chunk) = match resp.chunk().await {
        Ok(c) => c,
        Err(e) if e.is_timeout() => return Err(ProxyBodyReadError::Timeout),
        Err(e) => return Err(ProxyBodyReadError::Transport(e)),
    } {
        if body.len().saturating_add(chunk.len()) > max_bytes {
            return Err(ProxyBodyReadError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Fetches a URL body with 1 automatic retry when a `200 OK` response suffers a mid-stream
/// body EOF/reset/timeout error. Factored out so both `fetch_proxy_url` and local mock-server
/// tests exercise the exact same bounded body-read + retry logic.
#[cfg(test)]
async fn fetch_get_body_with_body_eof_retry<F>(
    client: &mut reqwest::Client,
    refresh_client: F,
    url: &Url,
    max_bytes: usize,
) -> Result<(reqwest::StatusCode, Vec<u8>), ProxyBodyReadError>
where
    F: Fn() -> reqwest::Client,
{
    let mut retried_body_eof = false;
    loop {
        let mut resp = client
            .get(url.clone())
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() {
                    ProxyBodyReadError::Timeout
                } else {
                    ProxyBodyReadError::Transport(e)
                }
            })?;
        let status = resp.status();
        match read_proxy_response_body_bounded(&mut resp, max_bytes).await {
            Ok(body) => return Ok((status, body)),
            Err(ProxyBodyReadError::TooLarge) => return Err(ProxyBodyReadError::TooLarge),
            Err(err) if status == reqwest::StatusCode::OK && !retried_body_eof => {
                let retryable = match &err {
                    ProxyBodyReadError::Timeout => true,
                    ProxyBodyReadError::Transport(e) => is_retryable_proxy_transport_error(e),
                    ProxyBodyReadError::TooLarge => false,
                };
                if retryable {
                    retried_body_eof = true;
                    *client = refresh_client();
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                }
                return Err(err);
            }
            Err(err) => return Err(err),
        }
    }
}

/// Builds a public `fastly.jsdelivr.net/gh/...` CDN fallback URL for a query-free
/// `raw.githubusercontent.com` URL. Rejects any URL containing a query string (such as
/// `?token=...` on private GitHub repos) so credentials are never leaked to a third-party CDN.
pub(crate) fn github_raw_to_jsdelivr_fallback(url: &Url) -> Option<Url> {
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    if url.query().is_some() {
        return None;
    }
    let host = url.host_str()?.trim_end_matches('.');
    if !host.eq_ignore_ascii_case("raw.githubusercontent.com") {
        return None;
    }
    let segments: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    if segments.len() < 4 {
        return None;
    }
    let owner = segments[0];
    let repo = segments[1];
    let (git_ref, path_parts): (&str, &[&str]) = if segments.len() >= 6
        && segments[2] == "refs"
        && (segments[3] == "heads" || segments[3] == "tags")
    {
        (segments[4], &segments[5..])
    } else {
        (segments[2], &segments[3..])
    };
    if owner.is_empty() || repo.is_empty() || git_ref.is_empty() || path_parts.is_empty() {
        return None;
    }
    let tail = path_parts.join("/");
    let candidate = format!("https://fastly.jsdelivr.net/gh/{owner}/{repo}@{git_ref}/{tail}");
    validate_proxy_url_static(&candidate).ok()
}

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
    pub disk: Option<MediaDiskCacheStats>,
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
        status: u16,
        content_type: String,
        body: Arc<[u8]>,
    },
    Aborted,
}

#[derive(Debug, Clone)]
pub struct SandboxProxyCache {
    inner: Arc<Mutex<ProxyLruInner>>,
    disk: Option<MediaDiskCache>,
    in_flight:
        Arc<tokio::sync::Mutex<HashMap<String, Arc<tokio::sync::watch::Sender<SingleflightState>>>>>,
}

impl Default for SandboxProxyCache {
    fn default() -> Self {
        Self::desktop_default()
    }
}

impl SandboxProxyCache {
    /// Creates a cache configured strictly from an explicit `SandboxPlatformProfile`.
    pub fn for_profile(profile: &SandboxPlatformProfile) -> Self {
        Self::new_inner(
            profile.ram_cache_max_bytes,
            profile.proxy_cache_ttl,
            Some(MediaDiskCache::new_lazy_default(profile.disk_cache_max_bytes)),
        )
    }

    /// Default Desktop cache (96 MiB RAM LRU + 2 GiB persistent disk cache).
    pub fn desktop_default() -> Self {
        Self::for_profile(&SandboxPlatformProfile::desktop())
    }

    /// Default Android cache (48 MiB RAM LRU + 512 MiB persistent disk cache).
    pub fn android_default() -> Self {
        Self::for_profile(&SandboxPlatformProfile::android())
    }

    pub fn with_capacity(max_bytes: usize, ttl: Duration) -> Self {
        Self::new_inner(max_bytes, ttl, None)
    }

    pub fn with_capacity_and_disk(
        max_bytes: usize,
        ttl: Duration,
        disk_dir: Option<PathBuf>,
    ) -> Self {
        Self::with_capacity_and_disk_limit(max_bytes, ttl, disk_dir, DEFAULT_DESKTOP_MAX_BYTES)
    }

    pub fn with_capacity_and_disk_limit(
        max_bytes: usize,
        ttl: Duration,
        disk_dir: Option<PathBuf>,
        disk_max_bytes: u64,
    ) -> Self {
        let disk = disk_dir.map(|dir| MediaDiskCache::new_at(dir, disk_max_bytes));
        Self::new_inner(max_bytes, ttl, disk)
    }

    fn new_inner(max_bytes: usize, ttl: Duration, disk: Option<MediaDiskCache>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(ProxyLruInner {
                entries: HashMap::new(),
                order: VecDeque::new(),
                total_bytes: 0,
                max_bytes,
                ttl,
            })),
            disk,
            in_flight: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
        }
    }

    fn normalize_key(key: &str) -> String {
        media_disk_cache::canonicalize_url(key).unwrap_or_else(|_| key.to_string())
    }

    pub fn resolve_disk_dir(&self) -> Option<PathBuf> {
        self.disk.as_ref().map(MediaDiskCache::resolve_root)
    }

    pub fn max_ram_bytes(&self) -> usize {
        self.inner.lock().map(|g| g.max_bytes).unwrap_or(0)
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

    pub fn get(&self, key: &str) -> Option<CachedProxyEntry> {
        let canon = Self::normalize_key(key);
        if let Some(hit) = self.get_memory_only(&canon) {
            return Some(hit);
        }
        let disk = self.disk.as_ref()?;
        let disk_entry = disk.get(&canon)?;
        let shared: Arc<[u8]> = Arc::from(disk_entry.bytes);
        self.insert_memory_only(
            canon,
            Arc::clone(&shared),
            disk_entry.content_type.clone(),
            disk_entry.media_kind,
        );
        Some(CachedProxyEntry {
            bytes: shared,
            content_type: disk_entry.content_type,
            media_kind: disk_entry.media_kind,
            inserted_at: Instant::now(),
        })
    }

    /// Non-blocking cache lookup: checks RAM LRU immediately, offloading disk hits to `spawn_blocking`.
    pub async fn get_async(&self, key: &str) -> Option<(CachedProxyEntry, CacheHitTier)> {
        let canon = Self::normalize_key(key);
        if let Some(hit) = self.get_memory_only(&canon) {
            return Some((hit, CacheHitTier::Ram));
        }
        let disk = self.disk.clone()?;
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

    pub fn insert(&self, key: String, bytes: impl Into<Arc<[u8]>>, content_type: String) {
        let canon = Self::normalize_key(&key);
        let bytes: Arc<[u8]> = bytes.into();
        let (final_ct, media_kind) = match media_disk_cache::sniff_media_magic(&bytes) {
            Some((ct, kind)) => (ct.to_string(), kind),
            None => (content_type.clone(), MediaKind::Other),
        };
        if let Some(disk) = &self.disk {
            let _ = disk.put(&canon, &bytes, Some(&final_ct), None);
        }
        self.insert_memory_only(canon, bytes, final_ct, media_kind);
    }

    /// Inserts into RAM LRU immediately and persists to disk asynchronously on a blocking worker.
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
        if let Some(disk) = self.disk.clone() {
            tokio::task::spawn_blocking(move || {
                let _ = disk.put(&canon, &bytes, Some(&content_type), card_id.as_deref());
            });
        }
    }

    /// Clear only in-RAM LRU entries while preserving the persistent `proxy_cache/` disk
    /// files so reopening Theater or waking from low-memory sleep serves cached media locally.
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
        if let Some(disk) = &self.disk {
            let _ = disk.purge_disk();
        }
        freed
    }

    pub fn stats(&self) -> ProxyCacheStats {
        let (ram_bytes, ram_entries) = self
            .inner
            .lock()
            .map(|g| (g.total_bytes, g.entries.len()))
            .unwrap_or((0, 0));
        let disk = self.disk.as_ref().map(MediaDiskCache::stats);
        ProxyCacheStats {
            ram_bytes,
            ram_entries,
            disk,
        }
    }

    pub fn total_bytes(&self) -> usize {
        self.inner.lock().map(|g| g.total_bytes).unwrap_or(0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteRangeSpec {
    Full,
    Partial { start: usize, end: usize },
    Unsatisfiable,
}

/// Parses an RFC 9110 `Range: bytes=...` header against a known `total_len`.
/// Supports `bytes=start-end`, `bytes=start-`, and suffix `bytes=-suffix`.
pub fn parse_http_byte_range(header_val: &str, total_len: usize) -> ByteRangeSpec {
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
        // Suffix-byte-range-spec: `bytes=-500`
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

pub fn build_response(
    status: u16,
    content_type: &str,
    cache_control: &str,
    corp_policy: &str,
    body: Vec<u8>,
) -> SandboxHttpResponse {
    SandboxHttpResponse::new(
        status,
        vec![
            ("Content-Type".into(), content_type.into()),
            ("Cache-Control".into(), cache_control.into()),
            ("X-Content-Type-Options".into(), "nosniff".into()),
            ("Cross-Origin-Resource-Policy".into(), corp_policy.into()),
        ],
        body,
    )
}

pub fn build_file_response(
    status: u16,
    content_type: &str,
    cache_control: &str,
    corp_policy: &str,
    content_length: u64,
    body: Vec<u8>,
) -> SandboxHttpResponse {
    SandboxHttpResponse::new(
        status,
        vec![
            ("Content-Type".into(), content_type.into()),
            ("Cache-Control".into(), cache_control.into()),
            ("Content-Length".into(), content_length.to_string()),
            ("X-Content-Type-Options".into(), "nosniff".into()),
            ("Cross-Origin-Resource-Policy".into(), corp_policy.into()),
        ],
        body,
    )
}

pub fn proxy_cache_control_for_status(status: u16) -> &'static str {
    if (200..300).contains(&status) {
        "public, max-age=300"
    } else {
        "no-store"
    }
}

pub fn proxy_cache_control_for_media(media_kind: MediaKind) -> &'static str {
    if media_kind.is_permanent() {
        "public, max-age=31536000, immutable"
    } else {
        "public, max-age=300"
    }
}

fn with_cache_header(mut resp: SandboxHttpResponse, cache_status: &'static str) -> SandboxHttpResponse {
    resp.set_header("X-Elaina-Cache", cache_status);
    resp
}

fn append_proxy_cors_header(headers: &mut Vec<(String, String)>, profile: &SandboxPlatformProfile) {
    if let Some(origin) = profile.proxy_cors_allow_origin {
        headers.push(("Access-Control-Allow-Origin".into(), origin.into()));
    }
}

pub fn build_proxy_error_response(
    status: u16,
    content_type: &str,
    body: Vec<u8>,
    profile: &SandboxPlatformProfile,
) -> SandboxHttpResponse {
    let mut headers = vec![
        ("Content-Type".into(), content_type.into()),
        ("Cache-Control".into(), "no-store".into()),
        ("X-Content-Type-Options".into(), "nosniff".into()),
        (
            "Cross-Origin-Resource-Policy".into(),
            profile.proxy_corp_policy.into(),
        ),
        ("X-Elaina-Cache".into(), "BYPASS".into()),
    ];
    append_proxy_cors_header(&mut headers, profile);
    SandboxHttpResponse::new(status, headers, body)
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

pub fn build_media_or_ranged_response(
    bytes: &[u8],
    content_type: &str,
    cache_control: &str,
    range_header: Option<&str>,
    is_head: bool,
) -> SandboxHttpResponse {
    build_media_or_ranged_response_with_profile(
        bytes,
        content_type,
        cache_control,
        range_header,
        is_head,
        &SandboxPlatformProfile::desktop(),
    )
}

pub fn build_media_or_ranged_response_with_profile(
    bytes: &[u8],
    content_type: &str,
    cache_control: &str,
    range_header: Option<&str>,
    is_head: bool,
    profile: &SandboxPlatformProfile,
) -> SandboxHttpResponse {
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
                let mut headers = vec![
                    ("Content-Type".into(), content_type.into()),
                    ("Cache-Control".into(), cache_control.into()),
                    ("Accept-Ranges".into(), "bytes".into()),
                    (
                        "Content-Range".into(),
                        format!("bytes {start}-{end}/{total}"),
                    ),
                    ("Content-Length".into(), slice_len.to_string()),
                    ("X-Content-Type-Options".into(), "nosniff".into()),
                    (
                        "Cross-Origin-Resource-Policy".into(),
                        profile.proxy_corp_policy.into(),
                    ),
                ];
                append_proxy_cors_header(&mut headers, profile);
                return SandboxHttpResponse::new(206, headers, body);
            }
            ByteRangeSpec::Unsatisfiable => {
                let mut headers = vec![
                    ("Content-Type".into(), "text/plain; charset=utf-8".into()),
                    ("Cache-Control".into(), "no-store".into()),
                    ("Accept-Ranges".into(), "bytes".into()),
                    ("Content-Range".into(), format!("bytes */{total}")),
                    ("Content-Length".into(), "0".into()),
                    ("X-Content-Type-Options".into(), "nosniff".into()),
                    (
                        "Cross-Origin-Resource-Policy".into(),
                        profile.proxy_corp_policy.into(),
                    ),
                ];
                append_proxy_cors_header(&mut headers, profile);
                return SandboxHttpResponse::new(416, headers, Vec::new());
            }
            ByteRangeSpec::Full => {}
        }
    }
    let body = if is_head { Vec::new() } else { bytes.to_vec() };
    let mut headers = vec![
        ("Content-Type".into(), content_type.into()),
        ("Cache-Control".into(), cache_control.into()),
        ("Accept-Ranges".into(), "bytes".into()),
        ("Content-Length".into(), total.to_string()),
        ("X-Content-Type-Options".into(), "nosniff".into()),
        (
            "Cross-Origin-Resource-Policy".into(),
            profile.proxy_corp_policy.into(),
        ),
    ];
    append_proxy_cors_header(&mut headers, profile);
    SandboxHttpResponse::new(200, headers, body)
}

pub fn normalize_proxy_content_type(upstream_ct: Option<&str>, url_path: &str) -> String {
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

fn text_error_response(
    status: u16,
    message: impl Into<String>,
    profile: &SandboxPlatformProfile,
) -> SandboxHttpResponse {
    build_response(
        status,
        "text/plain; charset=utf-8",
        "no-store",
        profile.static_asset_corp_policy,
        message.into().into_bytes(),
    )
}

/// Performs connect-time DNS resolution and verifies every resolved IP is public (defeating DNS rebinding).
pub async fn resolve_and_validate_proxy_target(
    url: &Url,
) -> Result<SocketAddr, ProxyValidationError> {
    let (_, addrs) = net_ssrf::resolve_and_validate_host_addrs(url, None).await?;
    Ok(addrs[0])
}

pub fn extract_query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return percent_decode_query(v);
        }
    }
    None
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

pub fn percent_decode_query(input: &str) -> Option<String> {
    percent_decode_with_plus(input, true)
}

pub fn percent_decode_path_segment(input: &str) -> Option<String> {
    percent_decode_with_plus(input, false)
}

pub fn read_bounded_body(chunks: &[&[u8]], max_bytes: usize) -> Result<Vec<u8>, u16> {
    let mut buf = Vec::new();
    for chunk in chunks {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(413);
        }
        buf.extend_from_slice(chunk);
    }
    Ok(buf)
}

async fn fetch_proxy_url(
    raw_url: &str,
    cache: &SandboxProxyCache,
    profile: &SandboxPlatformProfile,
    range_header: Option<&str>,
    is_head: bool,
    bypass_cache: bool,
    card_id: Option<&str>,
    request_accept: Option<&str>,
) -> SandboxHttpResponse {
    let canonical_raw =
        media_disk_cache::canonicalize_url(raw_url).unwrap_or_else(|_| raw_url.trim().to_string());
    let mut current_url = match validate_proxy_url_static(&canonical_raw) {
        Ok(u) => u,
        Err(err) => {
            return build_proxy_error_response(
                403,
                "text/plain; charset=utf-8",
                err.to_string().into_bytes(),
                profile,
            );
        }
    };

    let cache_key = current_url.as_str().to_string();
    if !bypass_cache {
        if let Some((hit, tier)) = cache.get_async(&cache_key).await {
            let ct = normalize_proxy_content_type(Some(&hit.content_type), current_url.path());
            let body_cow = maybe_rewrite_proxied_css_bytes(&hit.bytes, &ct, &current_url);
            let resp = build_media_or_ranged_response_with_profile(
                body_cow.as_ref(),
                &ct,
                proxy_cache_control_for_media(hit.media_kind),
                range_header,
                is_head,
                profile,
            );
            return with_cache_header(resp, tier.header_value());
        }
    }

    // Fast SSRF-guarded HEAD probe on uncached resources without downloading the full payload.
    // If upstream rejects HEAD (405/501), fall through cleanly to the cached GET path.
    let use_env_proxy = has_explicit_env_proxy();
    if profile.enable_head_probe && is_head && range_header.is_none() {
        let mut client = shared_proxy_http_client(use_env_proxy);
        let mut head_url = current_url.clone();
        let mut head_fallback_to_get = false;
        for hop in 0..=PROXY_MAX_REDIRECTS {
            if !use_env_proxy {
                if let Err(err) = resolve_and_validate_proxy_target(&head_url).await {
                    return match err {
                        ProxyValidationError::DnsFailure(e) => build_proxy_error_response(
                            502,
                            "text/plain; charset=utf-8",
                            format!("Proxy DNS error: {e}").into_bytes(),
                            profile,
                        ),
                        other => build_proxy_error_response(
                            403,
                            "text/plain; charset=utf-8",
                            other.to_string().into_bytes(),
                            profile,
                        ),
                    };
                }
            }
            let head_res = send_proxy_request_with_retry(&mut client, use_env_proxy, |http| {
                http.head(head_url.clone())
                    .header(reqwest::header::USER_AGENT, profile.user_agent)
                    .header(reqwest::header::ACCEPT, BROWSER_PROXY_ACCEPT)
                    .header(reqwest::header::ACCEPT_LANGUAGE, "zh-CN,zh;q=0.9,en;q=0.8")
            })
            .await;
            let resp = match head_res {
                Ok(r) => r,
                Err(e) if e.is_timeout() => {
                    return build_proxy_error_response(
                        504,
                        "text/plain; charset=utf-8",
                        b"Proxy upstream timed out".to_vec(),
                        profile,
                    );
                }
                Err(e) => {
                    return build_proxy_error_response(
                        502,
                        "text/plain; charset=utf-8",
                        format!("Proxy upstream error: {e}").into_bytes(),
                        profile,
                    );
                }
            };
            let st = resp.status();
            if st.is_redirection() {
                if hop >= PROXY_MAX_REDIRECTS {
                    return build_proxy_error_response(
                        502,
                        "text/plain; charset=utf-8",
                        b"Too many redirects".to_vec(),
                        profile,
                    );
                }
                let Some(loc) = resp
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|v| v.to_str().ok())
                else {
                    return build_proxy_error_response(
                        502,
                        "text/plain; charset=utf-8",
                        b"Redirect missing Location".to_vec(),
                        profile,
                    );
                };
                match resolve_redirect_url(&head_url, loc) {
                    Ok(next) => {
                        head_url = next;
                        continue;
                    }
                    Err(err) => {
                        return build_proxy_error_response(
                            403,
                            "text/plain; charset=utf-8",
                            err.to_string().into_bytes(),
                            profile,
                        );
                    }
                }
            }
            if st == reqwest::StatusCode::METHOD_NOT_ALLOWED
                || st == reqwest::StatusCode::NOT_IMPLEMENTED
            {
                head_fallback_to_get = true;
                break;
            }
            let ct = normalize_proxy_content_type(
                resp.headers()
                    .get(reqwest::header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok()),
                head_url.path(),
            );
            let status_code = st.as_u16();
            let mut headers = vec![
                ("Content-Type".into(), ct),
                (
                    "Cache-Control".into(),
                    proxy_cache_control_for_status(status_code).into(),
                ),
                ("Accept-Ranges".into(), "bytes".into()),
                ("X-Content-Type-Options".into(), "nosniff".into()),
                (
                    "Cross-Origin-Resource-Policy".into(),
                    profile.proxy_corp_policy.into(),
                ),
                ("X-Elaina-Cache".into(), "MISS".into()),
            ];
            if let Some(len) = resp.content_length() {
                headers.push(("Content-Length".into(), len.to_string()));
            }
            append_proxy_cors_header(&mut headers, profile);
            return SandboxHttpResponse::new(status_code, headers, Vec::new());
        }
        if !head_fallback_to_get {
            return build_proxy_error_response(
                502,
                "text/plain; charset=utf-8",
                b"Proxy redirect resolution failed".to_vec(),
                profile,
            );
        }
    }

    // Singleflight coalescing: when multiple widgets request the exact same uncached URL
    // simultaneously, only one task hits upstream while peers wait on a stateful watch channel
    // carrying the leader's terminal outcome (cache hit or error status), preventing both
    // lost wakeups and O(N * timeout) retry storms on upstream errors.
    let sf_key = if bypass_cache {
        format!("bypass:{cache_key}")
    } else {
        cache_key.clone()
    };

    struct InFlightGuard<'a> {
        map: Arc<
            tokio::sync::Mutex<HashMap<String, Arc<tokio::sync::watch::Sender<SingleflightState>>>>,
        >,
        key: String,
        tx: Arc<tokio::sync::watch::Sender<SingleflightState>>,
        completed: bool,
        profile: &'a SandboxPlatformProfile,
    }
    impl<'a> InFlightGuard<'a> {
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
        ) -> SandboxHttpResponse {
            self.completed = true;
            let shared_body: Arc<[u8]> = Arc::from(body.as_slice());
            let _ = self.tx.send(SingleflightState::DirectOk {
                content_type: content_type.to_string(),
                body: shared_body,
            });
            with_cache_header(
                build_media_or_ranged_response_with_profile(
                    &body,
                    content_type,
                    "no-store",
                    range_header,
                    is_head,
                    self.profile,
                ),
                "BYPASS",
            )
        }

        fn finish_error_response(
            &mut self,
            status: u16,
            content_type: &str,
            body: Vec<u8>,
            is_head: bool,
        ) -> SandboxHttpResponse {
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
                self.profile,
            )
        }

        fn finish_text_error(
            &mut self,
            status: u16,
            message: impl Into<String>,
            is_head: bool,
        ) -> SandboxHttpResponse {
            self.finish_error_response(
                status,
                "text/plain; charset=utf-8",
                message.into().into_bytes(),
                is_head,
            )
        }
    }
    impl Drop for InFlightGuard<'_> {
        fn drop(&mut self) {
            if !self.completed {
                let _ = self.tx.send(SingleflightState::Aborted);
            }
            let removed = if let Ok(mut guard) = self.map.try_lock() {
                if guard
                    .get(&self.key)
                    .is_some_and(|existing| Arc::ptr_eq(existing, &self.tx))
                {
                    guard.remove(&self.key);
                }
                true
            } else {
                false
            };
            if !removed {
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
                            let body_cow =
                                maybe_rewrite_proxied_css_bytes(&hit.bytes, &ct, &current_url);
                            let resp = build_media_or_ranged_response_with_profile(
                                body_cow.as_ref(),
                                &ct,
                                proxy_cache_control_for_media(hit.media_kind),
                                range_header,
                                is_head,
                                profile,
                            );
                            return with_cache_header(resp, tier.header_value());
                        }
                        continue;
                    }
                    SingleflightState::DirectOk { content_type, body } => {
                        return with_cache_header(
                            build_media_or_ranged_response_with_profile(
                                &body,
                                &content_type,
                                "no-store",
                                range_header,
                                is_head,
                                profile,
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
                            profile,
                        );
                    }
                    SingleflightState::Pending | SingleflightState::Aborted => {
                        continue;
                    }
                }
            }
            Err(tx) => {
                break InFlightGuard {
                    map: Arc::clone(&cache.in_flight),
                    key: sf_key.clone(),
                    tx,
                    completed: false,
                    profile,
                };
            }
        }
    };

    let mut client = shared_proxy_http_client(use_env_proxy);
    let mut retried_with_referer = false;
    let mut retried_body_eof = false;
    let mut used_jsdelivr_fallback = false;
    let mut redirect_hops = 0usize;

    loop {
        // Pre-validate DNS/IP before issuing request when connecting directly; when an explicit
        // env proxy is configured, `validate_proxy_url_static` already validated the public host
        // and the proxy performs remote DNS resolution.
        if !use_env_proxy {
            if let Err(err) = resolve_and_validate_proxy_target(&current_url).await {
                if matches!(err, ProxyValidationError::DnsFailure(_))
                    && !used_jsdelivr_fallback
                    && !is_head
                {
                    if let Some(fallback_url) = github_raw_to_jsdelivr_fallback(&current_url) {
                        tracing::warn!(
                            original = %current_url,
                            fallback = %fallback_url,
                            error = %err,
                            "raw.githubusercontent.com DNS failed; falling back to fastly.jsdelivr.net"
                        );
                        used_jsdelivr_fallback = true;
                        retried_body_eof = false;
                        retried_with_referer = false;
                        current_url = fallback_url;
                        client = refresh_proxy_http_client(use_env_proxy);
                        continue;
                    }
                }
                return match err {
                    ProxyValidationError::DnsFailure(e) => in_flight_guard.finish_text_error(
                        502,
                        format!("Proxy DNS error: {e}"),
                        is_head,
                    ),
                    other => in_flight_guard.finish_text_error(403, other.to_string(), is_head),
                };
            }
        }

        let build_get = |http: &reqwest::Client| {
            let mut rb = http
                .get(current_url.clone())
                .header(reqwest::header::USER_AGENT, profile.user_agent)
                .header(reqwest::header::ACCEPT, BROWSER_PROXY_ACCEPT)
                .header(reqwest::header::ACCEPT_LANGUAGE, "zh-CN,zh;q=0.9,en;q=0.8");
            if retried_with_referer {
                if let Some(referer) = current_url.host_str().and_then(host_specific_referer) {
                    rb = rb.header(reqwest::header::REFERER, referer);
                }
            }
            rb
        };

        let get_res = send_proxy_request_with_retry(&mut client, use_env_proxy, build_get).await;

        let mut resp = match get_res {
            Ok(r) => r,
            Err(e) => {
                if !used_jsdelivr_fallback && !is_head {
                    if let Some(fallback_url) = github_raw_to_jsdelivr_fallback(&current_url) {
                        tracing::warn!(
                            original = %current_url,
                            fallback = %fallback_url,
                            error = %crate::format_reqwest_error(&e),
                            "raw.githubusercontent.com transport exhausted; falling back to fastly.jsdelivr.net"
                        );
                        used_jsdelivr_fallback = true;
                        retried_body_eof = false;
                        retried_with_referer = false;
                        current_url = fallback_url;
                        client = refresh_proxy_http_client(use_env_proxy);
                        continue;
                    }
                }
                if e.is_timeout() {
                    return in_flight_guard.finish_text_error(
                        504,
                        "Proxy upstream timed out",
                        is_head,
                    );
                }
                return in_flight_guard.finish_text_error(
                    502,
                    format!("Proxy upstream error: {}", crate::format_reqwest_error(&e)),
                    is_head,
                );
            }
        };

        let status = resp.status();
        if status == reqwest::StatusCode::FORBIDDEN && !retried_with_referer {
            if let Some(referer) = current_url.host_str().and_then(host_specific_referer) {
                retried_with_referer = true;
                resp = match send_proxy_request_with_retry(&mut client, use_env_proxy, |http| {
                    http.get(current_url.clone())
                        .header(reqwest::header::USER_AGENT, profile.user_agent)
                        .header(reqwest::header::ACCEPT, BROWSER_PROXY_ACCEPT)
                        .header(reqwest::header::ACCEPT_LANGUAGE, "zh-CN,zh;q=0.9,en;q=0.8")
                        .header(reqwest::header::REFERER, referer)
                })
                .await
                {
                    Ok(r) => r,
                    Err(e) if e.is_timeout() => {
                        return in_flight_guard.finish_text_error(
                            504,
                            "Proxy upstream timed out",
                            is_head,
                        );
                    }
                    Err(e) => {
                        return in_flight_guard.finish_text_error(
                            502,
                            format!("Proxy upstream error: {}", crate::format_reqwest_error(&e)),
                            is_head,
                        );
                    }
                };
            }
        }

        let status = resp.status();
        if status.is_redirection() {
            if redirect_hops >= PROXY_MAX_REDIRECTS {
                return in_flight_guard.finish_text_error(502, "Too many redirects", is_head);
            }
            let Some(loc) = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
            else {
                return in_flight_guard.finish_text_error(
                    502,
                    "Redirect missing Location",
                    is_head,
                );
            };
            match resolve_redirect_url(&current_url, loc) {
                Ok(next) => {
                    redirect_hops += 1;
                    current_url = next;
                    continue;
                }
                Err(err) => {
                    return in_flight_guard.finish_text_error(403, err.to_string(), is_head);
                }
            }
        }

        if let Some(len) = resp.content_length() {
            if len as usize > PROXY_MAX_PAYLOAD_BYTES {
                return in_flight_guard.finish_text_error(
                    413,
                    format!(
                        "Proxy payload exceeds {} MiB cap",
                        PROXY_MAX_PAYLOAD_BYTES / (1024 * 1024)
                    ),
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

        let body = match read_proxy_response_body_bounded(&mut resp, PROXY_MAX_PAYLOAD_BYTES).await
        {
            Ok(bytes) => bytes,
            Err(ProxyBodyReadError::TooLarge) => {
                return in_flight_guard.finish_text_error(
                    413,
                    format!(
                        "Proxy payload exceeds {} MiB cap",
                        PROXY_MAX_PAYLOAD_BYTES / (1024 * 1024)
                    ),
                    is_head,
                );
            }
            Err(body_err) => {
                let retryable_body_err = match &body_err {
                    ProxyBodyReadError::Timeout => true,
                    ProxyBodyReadError::Transport(e) => is_retryable_proxy_transport_error(e),
                    ProxyBodyReadError::TooLarge => false,
                };
                if status == reqwest::StatusCode::OK && retryable_body_err && !retried_body_eof {
                    retried_body_eof = true;
                    tracing::warn!(
                        url = %current_url,
                        "Sandbox proxy 200 OK body read EOF/timeout; refreshing rustls client and retrying GET once"
                    );
                    client = refresh_proxy_http_client(use_env_proxy);
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                }
                if !used_jsdelivr_fallback && !is_head {
                    if let Some(fallback_url) = github_raw_to_jsdelivr_fallback(&current_url) {
                        tracing::warn!(
                            original = %current_url,
                            fallback = %fallback_url,
                            "raw.githubusercontent.com body read failed; falling back to fastly.jsdelivr.net"
                        );
                        used_jsdelivr_fallback = true;
                        retried_body_eof = false;
                        retried_with_referer = false;
                        current_url = fallback_url;
                        client = refresh_proxy_http_client(use_env_proxy);
                        continue;
                    }
                }
                return match body_err {
                    ProxyBodyReadError::Timeout => in_flight_guard.finish_text_error(
                        504,
                        "Proxy body read timed out",
                        is_head,
                    ),
                    ProxyBodyReadError::Transport(e) => in_flight_guard.finish_text_error(
                        502,
                        format!(
                            "Proxy stream read error: {}",
                            crate::format_reqwest_error(&e)
                        ),
                        is_head,
                    ),
                    ProxyBodyReadError::TooLarge => unreachable!(),
                };
            }
        };

        let status_code = status.as_u16();
        if status_code == 200 {
            match media_disk_cache::classify_payload_for_cache(
                &body,
                raw_upstream_ct.as_deref(),
                current_url.path(),
            ) {
                Ok((normalized_ct, media_kind)) => {
                    let body_cow =
                        maybe_rewrite_proxied_css_bytes(&body, &normalized_ct, &current_url);
                    let shared: Arc<[u8]> = Arc::from(body_cow.as_ref());
                    cache.insert_async(
                        cache_key,
                        shared,
                        normalized_ct.clone(),
                        media_kind,
                        card_id.map(str::to_string),
                    );
                    in_flight_guard.finish_cached();
                    let resp = build_media_or_ranged_response_with_profile(
                        body_cow.as_ref(),
                        &normalized_ct,
                        proxy_cache_control_for_media(media_kind),
                        range_header,
                        is_head,
                        profile,
                    );
                    return with_cache_header(resp, "MISS");
                }
                Err(PutOutcome::RejectedHtml) => {
                    let expects_media = request_accept_expects_media(request_accept)
                        || media_disk_cache::url_or_mime_expects_media(current_url.path(), None)
                        || media_disk_cache::looks_like_error_or_challenge_html(&body);
                    if expects_media {
                        return in_flight_guard.finish_text_error(
                            502,
                            "Upstream returned HTML/challenge error page instead of media",
                            is_head,
                        );
                    }
                    // Legitimate remote HTML fragment fetched via sandbox `$.load()` / `fetch()`:
                    // serve without persisting to disk cache.
                    return in_flight_guard.finish_direct_ok(
                        &fallback_content_type,
                        body,
                        range_header,
                        is_head,
                    );
                }
                Err(PutOutcome::RejectedInvalidMedia) => {
                    return in_flight_guard.finish_text_error(
                        502,
                        "Upstream returned invalid or corrupted media payload",
                        is_head,
                    );
                }
                Err(PutOutcome::RejectedEmptyOrOversized) => {
                    return in_flight_guard.finish_text_error(
                        502,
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
}

fn percent_encode_proxy_query_value(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for &b in input.as_bytes() {
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(b as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

fn resolve_proxied_css_target(raw: &str, base_url: &Url) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("data:")
        || lower.starts_with("blob:")
        || lower.starts_with("javascript:")
        || lower.starts_with('#')
        || lower.starts_with("/proxy?")
        || lower.starts_with("/vendor/")
        || lower.starts_with("/gallery?")
        || lower.starts_with("/fonts/")
    {
        return None;
    }
    let resolved = base_url.join(trimmed).ok()?;
    let validated = validate_proxy_url_static(resolved.as_str()).ok()?;
    Some(format!(
        "/proxy?url={}",
        percent_encode_proxy_query_value(validated.as_str())
    ))
}

/// Rewrites relative/remote `url(...)` and `@import "..."` references inside a proxied CSS
/// stylesheet against its upstream URL into `/proxy?url=<encoded>` so subresources such as
/// FontAwesome `../webfonts/fa-solid-900.woff2` or Google Fonts `.woff2` load through the
/// sandbox proxy instead of 404ing against `elaina-sandbox.localhost`.
pub fn rewrite_proxied_css_urls(css: &str, base_url: &Url) -> String {
    if !css.contains("url(") && !css.contains("URL(") && !css.contains("@import") && !css.contains("@IMPORT") {
        return css.to_string();
    }
    static CSS_URL_RE: OnceLock<regex::Regex> = OnceLock::new();
    static CSS_IMPORT_RE: OnceLock<regex::Regex> = OnceLock::new();

    let url_re = CSS_URL_RE.get_or_init(|| {
        regex::Regex::new(r#"(?i)url\(\s*(?:"([^"]+)"|'([^']+)'|([^)'"\s]+))\s*\)"#)
            .expect("valid css url regex")
    });
    let after_url = url_re.replace_all(css, |caps: &regex::Captures<'_>| {
        let raw = caps
            .get(1)
            .or_else(|| caps.get(2))
            .or_else(|| caps.get(3))
            .map(|m| m.as_str())
            .unwrap_or("");
        match resolve_proxied_css_target(raw, base_url) {
            Some(proxied) => format!("url(\"{proxied}\")"),
            None => caps.get(0).map(|m| m.as_str()).unwrap_or("").to_string(),
        }
    });

    let import_re = CSS_IMPORT_RE.get_or_init(|| {
        regex::Regex::new(r#"(?i)(@import\s+)(?:"([^"]+)"|'([^']+)')"#)
            .expect("valid css import regex")
    });
    import_re
        .replace_all(&after_url, |caps: &regex::Captures<'_>| {
            let prefix = caps.get(1).map(|m| m.as_str()).unwrap_or("@import ");
            let raw = caps
                .get(2)
                .or_else(|| caps.get(3))
                .map(|m| m.as_str())
                .unwrap_or("");
            match resolve_proxied_css_target(raw, base_url) {
                Some(proxied) => format!("{prefix}\"{proxied}\""),
                None => caps.get(0).map(|m| m.as_str()).unwrap_or("").to_string(),
            }
        })
        .into_owned()
}

fn maybe_rewrite_proxied_css_bytes<'a>(
    bytes: &'a [u8],
    content_type: &str,
    base_url: &Url,
) -> std::borrow::Cow<'a, [u8]> {
    if !content_type.to_ascii_lowercase().starts_with("text/css") {
        return std::borrow::Cow::Borrowed(bytes);
    }
    let text = String::from_utf8_lossy(bytes);
    let rewritten = rewrite_proxied_css_urls(&text, base_url);
    if rewritten.as_bytes() == bytes {
        std::borrow::Cow::Borrowed(bytes)
    } else {
        std::borrow::Cow::Owned(rewritten.into_bytes())
    }
}

pub fn sanitize_asset_rel_path(raw_path: &str) -> Option<String> {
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

pub fn guess_mime_type(path: &str, fallback: &str) -> &'static str {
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
    } else if lower.ends_with(".weba") {
        "audio/webm"
    } else if lower.ends_with(".aac") {
        "audio/aac"
    } else if lower.ends_with(".flac") {
        "audio/flac"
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

/// Resolves embedded sandbox static assets via the platform-supplied asset resolver callback
/// (shared across Desktop Tauri `AssetResolver` / `Web/dist` and Android APK asset bundles).
pub fn serve_embedded_sandbox_asset<F>(
    rel_path: &str,
    profile: &SandboxPlatformProfile,
    resolve_static_asset: F,
) -> SandboxHttpResponse
where
    F: Fn(&str) -> Option<ResolvedStaticAsset>,
{
    let Some(clean) = sanitize_asset_rel_path(rel_path) else {
        return text_error_response(400, "Invalid sandbox asset path", profile);
    };

    // Map protocol root paths cleanly onto `Web/dist/sandbox/*` (or Vite `assets/*` chunks).
    let candidate_keys: Vec<String> =
        if clean.starts_with("sandbox/") || clean.starts_with("assets/") {
            vec![clean.clone()]
        } else {
            vec![format!("sandbox/{clean}"), clean.clone()]
        };

    for key in candidate_keys {
        if let Some(asset) = resolve_static_asset(&key) {
            let mime = guess_mime_type(&key, &asset.mime_type);
            let cache_control = if clean.starts_with("vendor/")
                || clean.starts_with("sandbox/vendor/")
                || clean.starts_with("assets/")
            {
                "public, max-age=31536000, immutable"
            } else {
                "no-cache"
            };
            return build_response(
                200,
                mime,
                cache_control,
                profile.static_asset_corp_policy,
                asset.bytes,
            );
        }
    }

    text_error_response(404, format!("Sandbox asset not found: {clean}"), profile)
}

async fn serve_local_gallery_image<FGallery>(
    card_id: &str,
    rel_path: &str,
    is_head: bool,
    profile: &SandboxPlatformProfile,
    resolve_gallery_file: FGallery,
) -> SandboxHttpResponse
where
    FGallery: FnOnce(String, String) -> Result<PathBuf, GalleryResolveError> + Send + 'static,
{
    let card_id = card_id.to_string();
    let rel_path = rel_path.to_string();
    let result = tokio::task::spawn_blocking(move || {
        let file_path = match resolve_gallery_file(card_id, rel_path) {
            Ok(path) => path,
            Err(GalleryResolveError::NotReady(msg)) => return Err((503, msg)),
            Err(GalleryResolveError::NotFound) => return Err((404, "Gallery image not found")),
        };
        let Ok(meta) = std::fs::metadata(&file_path) else {
            return Err((404, "Gallery image unreadable"));
        };
        let content_len = meta.len();
        if content_len as usize > PROXY_MAX_PAYLOAD_BYTES {
            return Err((413, "Gallery image exceeds 25 MiB cap"));
        }
        let mime = guess_mime_type(&file_path.to_string_lossy(), "application/octet-stream");
        if is_head {
            return Ok((Vec::new(), mime, content_len));
        }
        let Ok(bytes) = std::fs::read(&file_path) else {
            return Err((500, "Failed to read gallery image"));
        };
        let actual_len = bytes.len() as u64;
        Ok((bytes, mime, actual_len))
    })
    .await;

    match result {
        Ok(Ok((bytes, mime, content_len))) => build_file_response(
            200,
            mime,
            "public, max-age=300",
            profile.static_asset_corp_policy,
            content_len,
            bytes,
        ),
        Ok(Err((status, msg))) => text_error_response(status, msg, profile),
        Err(_) => text_error_response(500, "Gallery image read task failed", profile),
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

/// Validates and resolves a read-only font file strictly inside `fonts_dir` (`project_root/Data/Fonts/`).
pub fn resolve_local_font_file(
    fonts_dir: &Path,
    raw_filename: &str,
) -> Result<(PathBuf, &'static str), (u16, &'static str)> {
    let Some(decoded) = percent_decode_path_segment(raw_filename) else {
        return Err((400, "Invalid font filename encoding"));
    };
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
        return Err((400, "Invalid font filename"));
    }
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let Some(mime) = font_mime_for_extension(ext) else {
        return Err((403, "Unsupported font file extension"));
    };

    let Ok(canonical_dir) = std::fs::canonicalize(fonts_dir) else {
        return Err((404, "Fonts directory not found"));
    };
    let candidate = canonical_dir.join(name);
    let Ok(canonical_file) = std::fs::canonicalize(&candidate) else {
        return Err((404, "Font file not found"));
    };
    if !canonical_file.starts_with(&canonical_dir) || !canonical_file.is_file() {
        return Err((403, "Font path escapes Data/Fonts"));
    }
    let Ok(meta) = std::fs::metadata(&canonical_file) else {
        return Err((404, "Font file unreadable"));
    };
    if meta.len() as usize > FONT_MAX_PAYLOAD_BYTES {
        return Err((413, "Font file exceeds 32 MiB cap"));
    }
    Ok((canonical_file, mime))
}

pub async fn serve_local_font_from_dir(
    fonts_dir: PathBuf,
    raw_filename: String,
    is_head: bool,
    profile: &SandboxPlatformProfile,
) -> SandboxHttpResponse {
    let result = tokio::task::spawn_blocking(move || {
        let (file_path, mime) = resolve_local_font_file(&fonts_dir, &raw_filename)?;
        let meta = std::fs::metadata(&file_path).map_err(|_| (404, "Font file unreadable"))?;
        let content_len = meta.len();
        if content_len as usize > FONT_MAX_PAYLOAD_BYTES {
            return Err((413, "Font file exceeds 32 MiB cap"));
        }
        if is_head {
            return Ok::<(Vec<u8>, &'static str, u64), (u16, &'static str)>((
                Vec::new(),
                mime,
                content_len,
            ));
        }
        let bytes =
            std::fs::read(&file_path).map_err(|_| (500, "Failed to read font file"))?;
        let actual_len = bytes.len() as u64;
        Ok((bytes, mime, actual_len))
    })
    .await;

    match result {
        Ok(Ok((bytes, mime, content_len))) => build_file_response(
            200,
            mime,
            "public, max-age=86400",
            profile.static_asset_corp_policy,
            content_len,
            bytes,
        ),
        Ok(Err((status, msg))) => text_error_response(status, msg, profile),
        Err(_) => text_error_response(500, "Font read task failed", profile),
    }
}

async fn serve_local_font(
    raw_filename: &str,
    is_head: bool,
    profile: &SandboxPlatformProfile,
) -> SandboxHttpResponse {
    let fonts_dir = crate::infra::loader::paths::get_project_root()
        .join("Data")
        .join("Fonts");
    serve_local_font_from_dir(fonts_dir, raw_filename.to_string(), is_head, profile).await
}

/// Asynchronous read-only (`GET` / `HEAD`) protocol engine for the `elaina-sandbox` custom URI scheme.
/// Shared by both Desktop (`crates/tauri`) and Android (`crates/theater-android`) adapters.
pub async fn handle_sandbox_http_request<FStatic, FGallery>(
    request: SandboxHttpRequest,
    cache: &SandboxProxyCache,
    profile: &SandboxPlatformProfile,
    resolve_static_asset: FStatic,
    resolve_gallery_file: FGallery,
) -> SandboxHttpResponse
where
    FStatic: Fn(&str) -> Option<ResolvedStaticAsset>,
    FGallery: FnOnce(String, String) -> Result<PathBuf, GalleryResolveError> + Send + 'static,
{
    // Hard read-only contract (Android WebView shouldInterceptRequest does not forward POST bodies).
    let is_head = if request.method.eq_ignore_ascii_case("GET") {
        false
    } else if request.method.eq_ignore_ascii_case("HEAD") {
        true
    } else {
        return SandboxHttpResponse::new(
            405,
            vec![
                ("Allow".into(), "GET, HEAD".into()),
                ("Content-Type".into(), "text/plain; charset=utf-8".into()),
            ],
            b"elaina-sandbox protocol accepts GET and HEAD requests only".to_vec(),
        );
    };

    let path = request.path.as_str();
    if path == "/proxy" {
        let Some(query) = request.query.as_deref() else {
            return build_proxy_error_response(
                400,
                "text/plain; charset=utf-8",
                b"Missing ?url= query parameter".to_vec(),
                profile,
            );
        };
        let Some(target) = extract_query_param(query, "url") else {
            return build_proxy_error_response(
                400,
                "text/plain; charset=utf-8",
                b"Invalid or missing url parameter".to_vec(),
                profile,
            );
        };
        let bypass_cache = extract_query_param(query, "bypass_cache")
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
        let card_id = extract_query_param(query, "card").filter(|s| !s.trim().is_empty());
        return fetch_proxy_url(
            &target,
            cache,
            profile,
            request.range_header.as_deref(),
            is_head,
            bypass_cache,
            card_id.as_deref(),
            request.accept_header.as_deref(),
        )
        .await;
    }

    if path == "/gallery" {
        let Some(query) = request.query.as_deref() else {
            return text_error_response(400, "Missing gallery query parameters", profile);
        };
        let (Some(card_id), Some(rel_path)) = (
            extract_query_param(query, "card"),
            extract_query_param(query, "path"),
        ) else {
            return text_error_response(400, "Missing card or path parameter", profile);
        };
        let mut resp =
            serve_local_gallery_image(&card_id, &rel_path, is_head, profile, resolve_gallery_file)
                .await;
        if is_head {
            resp.body.clear();
        }
        return resp;
    }

    if let Some(font_name) = path.strip_prefix("/fonts/") {
        let mut resp = serve_local_font(font_name, is_head, profile).await;
        if is_head {
            resp.body.clear();
        }
        return resp;
    }

    let mut resp = serve_embedded_sandbox_asset(path, profile, resolve_static_asset);
    if is_head {
        resp.body.clear();
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr};

    #[test]
    fn platform_profiles_preserve_desktop_and_android_cache_limits_and_headers() {
        let desktop = SandboxPlatformProfile::desktop();
        assert_eq!(desktop.platform_name, "desktop");
        assert_eq!(desktop.ram_cache_max_bytes, 96 * 1024 * 1024);
        assert_eq!(desktop.disk_cache_max_bytes, 2 * 1024 * 1024 * 1024);
        assert_eq!(desktop.proxy_corp_policy, "cross-origin");
        assert_eq!(desktop.static_asset_corp_policy, "same-origin");
        assert!(desktop.user_agent.contains("Windows"));

        let android = SandboxPlatformProfile::android();
        assert_eq!(android.platform_name, "android");
        assert_eq!(android.ram_cache_max_bytes, 48 * 1024 * 1024);
        assert_eq!(android.disk_cache_max_bytes, 512 * 1024 * 1024);
        assert_eq!(android.proxy_corp_policy, "cross-origin");
        assert_eq!(android.static_asset_corp_policy, "same-origin");
        assert!(android.user_agent.contains("Android"));
    }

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

        assert!(validate_proxy_url_static(
            "https://cdn.jsdelivr.net/npm/vue@3/dist/vue.global.prod.js"
        )
        .is_ok());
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
    fn rewrite_proxied_css_urls_resolves_fontawesome_relative_webfonts_and_is_idempotent() {
        let base = Url::parse(
            "https://cdnjs.cloudflare.com/ajax/libs/font-awesome/6.5.2/css/all.min.css",
        )
        .unwrap();
        let css = r#"
@import "extra.css";
@font-face {
  font-family: "Font Awesome 6 Free";
  src: url(../webfonts/fa-solid-900.woff2) format("woff2"),
       url('../webfonts/fa-solid-900.ttf?v=6.5.2#iefix') format("truetype"),
       url("https://fonts.gstatic.com/s/test.woff2") format("woff2"),
       url(data:font/woff2;base64,AAAA) format("woff2"),
       url(#local-filter);
}
"#;
        let rewritten = rewrite_proxied_css_urls(css, &base);
        assert!(
            rewritten.contains(
                r#"@import "/proxy?url=https%3A%2F%2Fcdnjs.cloudflare.com%2Fajax%2Flibs%2Ffont-awesome%2F6.5.2%2Fcss%2Fextra.css""#
            ),
            "expected @import rewrite, got: {rewritten}"
        );
        assert!(
            rewritten.contains(
                r#"url("/proxy?url=https%3A%2F%2Fcdnjs.cloudflare.com%2Fajax%2Flibs%2Ffont-awesome%2F6.5.2%2Fwebfonts%2Ffa-solid-900.woff2")"#
            ),
            "expected relative woff2 rewrite, got: {rewritten}"
        );
        assert!(
            rewritten.contains(
                r#"url("/proxy?url=https%3A%2F%2Fcdnjs.cloudflare.com%2Fajax%2Flibs%2Ffont-awesome%2F6.5.2%2Fwebfonts%2Ffa-solid-900.ttf%3Fv%3D6.5.2%23iefix")"#
            ),
            "expected query/hash relative ttf rewrite, got: {rewritten}"
        );
        assert!(
            rewritten.contains(
                r#"url("/proxy?url=https%3A%2F%2Ffonts.gstatic.com%2Fs%2Ftest.woff2")"#
            ),
            "expected absolute remote font rewrite, got: {rewritten}"
        );
        assert!(rewritten.contains("url(data:font/woff2;base64,AAAA)"));
        assert!(rewritten.contains("url(#local-filter)"));
        // Idempotent when serving already-rewritten disk-cached CSS
        assert_eq!(rewrite_proxied_css_urls(&rewritten, &base), rewritten);
    }

    #[test]
    fn proxy_payload_cap_rejects_oversized_body_and_sanitizes_paths() {
        assert!(read_bounded_body(&[&[0u8; 4], &[0u8; 4]], 8).is_ok());
        assert_eq!(read_bounded_body(&[&[0u8; 5], &[0u8; 4]], 8), Err(413));
        assert_eq!(
            sanitize_asset_rel_path("/host.html").as_deref(),
            Some("host.html")
        );
        assert_eq!(
            sanitize_asset_rel_path("/vendor/vue.global.prod.js").as_deref(),
            Some("vendor/vue.global.prod.js")
        );
        assert!(sanitize_asset_rel_path("/../Cargo.toml").is_none());
        assert!(sanitize_asset_rel_path("/vendor\\secret").is_none());
    }

    #[test]
    fn proxy_disk_cache_persists_across_restarts_and_purges_cleanly() {
        let dir = std::env::temp_dir().join(format!(
            "elaina_proxy_disk_cache_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let webp_payload = b"RIFF\x24\x00\x00\x00WEBPVP8 demo".to_vec();
        let c1 = SandboxProxyCache::with_capacity_and_disk(
            1024,
            Duration::from_secs(60),
            Some(dir.clone()),
        );
        c1.insert(
            "https://files.catbox.moe/demo.webp".into(),
            webp_payload.clone(),
            "image/webp".into(),
        );

        // Fresh instance simulates app restart with empty RAM LRU -> hits persistent disk cache.
        let c2 = SandboxProxyCache::with_capacity_and_disk(
            1024,
            Duration::from_secs(60),
            Some(dir.clone()),
        );
        let hit = c2
            .get("https://files.catbox.moe/demo.webp")
            .expect("disk cache hit");
        assert_eq!(&*hit.bytes, webp_payload.as_slice());
        assert_eq!(hit.content_type, "image/webp");
        assert_eq!(hit.media_kind, MediaKind::Image);
        assert_eq!(
            proxy_cache_control_for_media(hit.media_kind),
            "public, max-age=31536000, immutable"
        );

        c2.purge();
        assert!(c2.get("https://files.catbox.moe/demo.webp").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn singleflight_watch_does_not_lose_wakeup_if_leader_finishes_before_await() {
        let cache = SandboxProxyCache::with_capacity(1024, Duration::from_secs(60));
        let key = "https://files.catbox.moe/race.webp".to_string();

        let (tx, _rx) = tokio::sync::watch::channel(SingleflightState::Pending);
        let tx = Arc::new(tx);
        {
            let mut map = cache.in_flight.lock().await;
            map.insert(key.clone(), Arc::clone(&tx));
        }

        let mut peer_rx = {
            let map = cache.in_flight.lock().await;
            map.get(&key).expect("in_flight entry").subscribe()
        };

        let _ = tx.send(SingleflightState::Cached);
        {
            let mut map = cache.in_flight.lock().await;
            map.remove(&key);
        }

        let res = tokio::time::timeout(
            Duration::from_millis(100),
            peer_rx.wait_for(|state| !matches!(state, SingleflightState::Pending)),
        )
        .await;
        assert!(
            res.is_ok(),
            "watch channel must not lose wakeup when leader finishes first"
        );
    }

    #[tokio::test]
    async fn singleflight_coalesced_waiter_receives_terminal_error_immediately() {
        let cache = SandboxProxyCache::with_capacity(1024, Duration::from_secs(60));
        let key = "https://example.com/missing.png".to_string();

        let (tx, _rx) = tokio::sync::watch::channel(SingleflightState::Pending);
        let tx = Arc::new(tx);
        {
            let mut map = cache.in_flight.lock().await;
            map.insert(key.clone(), Arc::clone(&tx));
        }

        let mut peer_rx = {
            let map = cache.in_flight.lock().await;
            map.get(&key).expect("in_flight entry").subscribe()
        };

        let _ = tx.send(SingleflightState::Error {
            status: 404,
            content_type: "text/plain; charset=utf-8".into(),
            body: Arc::from(&b"not found"[..]),
        });

        let state = tokio::time::timeout(
            Duration::from_millis(100),
            peer_rx.wait_for(|s| !matches!(s, SingleflightState::Pending)),
        )
        .await
        .expect("waiter must wake immediately")
        .expect("channel open")
        .clone();
        match state {
            SingleflightState::Error { status, body, .. } => {
                assert_eq!(status, 404);
                assert_eq!(&*body, b"not found");
            }
            other => panic!("expected terminal error outcome, got {other:?}"),
        }
    }

    #[test]
    fn proxy_error_statuses_emit_no_store_cache_control() {
        assert_eq!(proxy_cache_control_for_status(200), "public, max-age=300");
        assert_eq!(proxy_cache_control_for_status(206), "public, max-age=300");
        for err_status in [404, 429, 500, 502, 503] {
            assert_eq!(proxy_cache_control_for_status(err_status), "no-store");
        }
    }

    #[test]
    fn sandbox_proxy_cache_default_resolves_disk_dir_lazily() {
        let cache = SandboxProxyCache::desktop_default();
        assert!(cache.disk.is_some());
        let resolved = cache.resolve_disk_dir().expect("lazy disk_dir");
        assert!(resolved.ends_with(Path::new("Data").join("Theater").join("proxy_cache")));
    }

    #[tokio::test]
    async fn local_font_head_sets_content_length_without_body_and_preserves_plus_in_path() {
        let root = std::env::temp_dir().join(format!(
            "elaina_sandbox_fonts_plus_head_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let fonts_dir = root.join("Fonts");
        std::fs::create_dir_all(&fonts_dir).unwrap();
        let payload = b"woff2-mplus-font-payload";
        std::fs::write(fonts_dir.join("M+PLUS+1p-Regular.woff2"), payload).unwrap();
        let profile = SandboxPlatformProfile::desktop();

        let head_resp = serve_local_font_from_dir(
            fonts_dir.clone(),
            "M+PLUS+1p-Regular.woff2".into(),
            true,
            &profile,
        )
        .await;
        assert_eq!(head_resp.status, 200);
        assert_eq!(head_resp.header("Content-Type"), Some("font/woff2"));
        assert_eq!(
            head_resp.header("Content-Length"),
            Some(payload.len().to_string().as_str())
        );
        assert!(head_resp.body.is_empty());

        let get_resp = serve_local_font_from_dir(
            fonts_dir.clone(),
            "M+PLUS+1p-Regular.woff2".into(),
            false,
            &profile,
        )
        .await;
        assert_eq!(get_resp.status, 200);
        assert_eq!(
            get_resp.header("Content-Length"),
            Some(payload.len().to_string().as_str())
        );
        assert_eq!(get_resp.body.as_slice(), payload);

        // Query decoding still converts `+` to space, while path segment decoding preserves `+`.
        assert_eq!(
            percent_decode_query("hello+world%21").as_deref(),
            Some("hello world!")
        );
        assert_eq!(
            percent_decode_path_segment("M+PLUS+1p%20Regular.woff2").as_deref(),
            Some("M+PLUS+1p Regular.woff2")
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn local_font_resolver_allows_valid_fonts_and_blocks_traversal_or_bad_extensions() {
        let root = std::env::temp_dir().join(format!(
            "elaina_sandbox_fonts_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let fonts_dir = root.join("Fonts");
        std::fs::create_dir_all(&fonts_dir).unwrap();
        std::fs::write(fonts_dir.join("LXGWWenKai-Regular.ttf"), b"ttf-bytes").unwrap();
        std::fs::write(fonts_dir.join("Cinzel.woff2"), b"woff2-bytes").unwrap();
        std::fs::write(fonts_dir.join("Demo.woff"), b"woff-bytes").unwrap();
        std::fs::write(fonts_dir.join("Serif.otf"), b"otf-bytes").unwrap();
        std::fs::write(fonts_dir.join("evil.js"), b"alert(1)").unwrap();
        std::fs::write(root.join("outside.ttf"), b"secret").unwrap();

        let (ttf_path, ttf_mime) =
            resolve_local_font_file(&fonts_dir, "LXGWWenKai-Regular.ttf").unwrap();
        assert_eq!(ttf_mime, "font/ttf");
        assert!(ttf_path.ends_with("LXGWWenKai-Regular.ttf"));
        assert_eq!(
            resolve_local_font_file(&fonts_dir, "Cinzel.woff2")
                .unwrap()
                .1,
            "font/woff2"
        );
        assert_eq!(
            resolve_local_font_file(&fonts_dir, "Demo.woff").unwrap().1,
            "font/woff"
        );
        assert_eq!(
            resolve_local_font_file(&fonts_dir, "Serif.otf").unwrap().1,
            "font/otf"
        );

        for traversal in [
            "",
            "../outside.ttf",
            "..%2Foutside.ttf",
            "..\\outside.ttf",
            "sub/LXGWWenKai-Regular.ttf",
            "C:LXGWWenKai-Regular.ttf",
            "LXGWWenKai-Regular.ttf:ads",
            "LXGWWenKai-Regular.ttf%00.ttf",
        ] {
            assert_eq!(
                resolve_local_font_file(&fonts_dir, traversal)
                    .unwrap_err()
                    .0,
                400,
                "expected 400 for {traversal}"
            );
        }

        for bad_ext in ["evil.js", "config.json", "noext"] {
            assert_eq!(
                resolve_local_font_file(&fonts_dir, bad_ext).unwrap_err().0,
                403,
                "expected 403 for {bad_ext}"
            );
        }

        assert_eq!(
            resolve_local_font_file(&fonts_dir, "missing.ttf")
                .unwrap_err()
                .0,
            404
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn tun_fake_ip_allowed_only_for_dns_resolution_while_literal_url_and_private_ips_stay_blocked()
    {
        assert!(matches!(
            validate_proxy_url_static("http://198.18.1.220/a.png"),
            Err(ProxyValidationError::ForbiddenIp(_))
        ));
        assert!(matches!(
            validate_proxy_url_static("https://198.19.0.5/a.png"),
            Err(ProxyValidationError::ForbiddenIp(_))
        ));
        assert!(matches!(
            validate_proxy_url_static("http://[::ffff:198.18.1.220]/a.png"),
            Err(ProxyValidationError::ForbiddenIp(_))
        ));

        assert!(is_allowed_dns_resolved_ip(IpAddr::V4(Ipv4Addr::new(
            198, 18, 1, 220
        ))));
        assert!(is_allowed_dns_resolved_ip(IpAddr::V4(Ipv4Addr::new(
            198, 19, 255, 1
        ))));
        assert!(is_allowed_dns_resolved_ip(
            "::ffff:198.18.1.220".parse::<IpAddr>().unwrap()
        ));
        assert!(is_allowed_dns_resolved_ip(IpAddr::V4(Ipv4Addr::new(
            93, 184, 216, 34
        ))));

        for blocked in [
            "127.0.0.1",
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "::ffff:127.0.0.1",
            "fc00::1",
            "fe80::1",
        ] {
            let ip: IpAddr = blocked.parse().unwrap();
            assert!(
                !is_allowed_dns_resolved_ip(ip),
                "expected DNS SSRF guard to keep blocking {blocked}"
            );
        }
    }

    #[test]
    fn proxy_purge_memory_clears_ram_while_preserving_disk_cache() {
        let dir = std::env::temp_dir().join(format!(
            "elaina_proxy_purge_mem_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let cache = SandboxProxyCache::with_capacity_and_disk(
            1024 * 1024,
            Duration::from_secs(3600),
            Some(dir.clone()),
        );
        let url = "https://cdn.example.com/font/lxgw.woff2";
        let woff2_bytes = b"wOF2\x00\x01\x00\x00font".to_vec();
        cache.insert(url.to_string(), woff2_bytes.clone(), "font/woff2".into());
        assert_eq!(cache.total_bytes(), woff2_bytes.len());

        let freed = cache.purge_memory();
        assert_eq!(freed, woff2_bytes.len());
        assert_eq!(cache.total_bytes(), 0);
        let stats = cache.stats();
        assert_eq!(stats.ram_bytes, 0);
        assert_eq!(
            stats.disk.as_ref().map(|d| d.entry_count),
            Some(1),
            "purge_memory must keep disk cache entries intact"
        );

        let reloaded = cache.get(url).expect("disk cache hit after purge_memory");
        assert_eq!(&*reloaded.bytes, woff2_bytes.as_slice());
        assert_eq!(reloaded.content_type, "font/woff2");
        assert_eq!(reloaded.media_kind, MediaKind::Font);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn http_byte_range_and_head_support_206_416_and_audio_video_mimes() {
        let payload = b"0123456789abcdef";

        let r206 = build_media_or_ranged_response(
            payload,
            "audio/mpeg",
            "public, max-age=300",
            Some("bytes=4-7"),
            false,
        );
        assert_eq!(r206.status, 206);
        assert_eq!(r206.header("Content-Type"), Some("audio/mpeg"));
        assert_eq!(r206.header("Accept-Ranges"), Some("bytes"));
        assert_eq!(r206.header("Content-Range"), Some("bytes 4-7/16"));
        assert_eq!(r206.header("Content-Length"), Some("4"));
        assert_eq!(r206.body.as_slice(), b"4567");

        let r_open = build_media_or_ranged_response(
            payload,
            "video/mp4",
            "public, max-age=300",
            Some("bytes=12-"),
            false,
        );
        assert_eq!(r_open.status, 206);
        assert_eq!(r_open.header("Content-Range"), Some("bytes 12-15/16"));
        assert_eq!(r_open.body.as_slice(), b"cdef");

        assert_eq!(
            parse_http_byte_range("bytes=-3", 16),
            ByteRangeSpec::Partial { start: 13, end: 15 }
        );

        let r_head = build_media_or_ranged_response(
            payload,
            "audio/ogg",
            "public, max-age=300",
            None,
            true,
        );
        assert_eq!(r_head.status, 200);
        assert_eq!(r_head.header("Content-Length"), Some("16"));
        assert_eq!(r_head.header("Accept-Ranges"), Some("bytes"));
        assert!(r_head.body.is_empty());

        let r416 = build_media_or_ranged_response(
            payload,
            "audio/wav",
            "public, max-age=300",
            Some("bytes=99-120"),
            false,
        );
        assert_eq!(r416.status, 416);
        assert_eq!(r416.header("Content-Range"), Some("bytes */16"));

        assert_eq!(
            normalize_proxy_content_type(Some("application/octet-stream"), "/bgm/theme.mp3"),
            "audio/mpeg"
        );
        assert_eq!(
            normalize_proxy_content_type(Some("application/octet-stream"), "/sfx/rain.ogg"),
            "audio/ogg"
        );
        assert_eq!(
            normalize_proxy_content_type(Some("application/octet-stream"), "/voice/line.wav"),
            "audio/wav"
        );
        assert_eq!(
            normalize_proxy_content_type(Some("application/octet-stream"), "/bgm/track.m4a"),
            "audio/mp4"
        );
        assert_eq!(
            normalize_proxy_content_type(Some("application/octet-stream"), "/bgm/loop.weba"),
            "audio/webm"
        );
        assert_eq!(
            normalize_proxy_content_type(Some("application/octet-stream"), "/vid/op.mp4"),
            "video/mp4"
        );
        assert_eq!(
            normalize_proxy_content_type(Some("application/octet-stream"), "/vid/op.webm"),
            "video/webm"
        );
        assert_eq!(
            normalize_proxy_content_type(Some("audio/mpeg"), "/cdn/download?id=123"),
            "audio/mpeg"
        );
    }

    #[test]
    fn proxy_responses_allow_cross_origin_while_sandbox_assets_stay_same_origin() {
        let proxy_ok = build_media_or_ranged_response(
            b"\x89PNG\r\n\x1a\n",
            "image/png",
            "public, max-age=300",
            None,
            false,
        );
        assert_eq!(
            proxy_ok.header("Cross-Origin-Resource-Policy"),
            Some("cross-origin")
        );

        let proxy_partial = build_media_or_ranged_response(
            b"0123456789",
            "image/png",
            "public, max-age=300",
            Some("bytes=0-3"),
            false,
        );
        assert_eq!(
            proxy_partial.header("Cross-Origin-Resource-Policy"),
            Some("cross-origin")
        );

        let sandbox_asset = build_response(
            200,
            "text/html; charset=utf-8",
            "no-cache",
            "same-origin",
            b"<!doctype html>".to_vec(),
        );
        assert_eq!(
            sandbox_asset.header("Cross-Origin-Resource-Policy"),
            Some("same-origin")
        );

        let local_file = build_file_response(
            200,
            "font/woff2",
            "public, max-age=86400",
            "same-origin",
            4,
            b"font".to_vec(),
        );
        assert_eq!(
            local_file.header("Cross-Origin-Resource-Policy"),
            Some("same-origin")
        );
    }

    #[tokio::test]
    async fn handle_sandbox_http_request_enforces_get_head_and_resolves_static_assets() {
        let cache = SandboxProxyCache::with_capacity(1024, Duration::from_secs(60));
        let profile = SandboxPlatformProfile::android();

        let post_resp = handle_sandbox_http_request(
            SandboxHttpRequest {
                method: "POST".into(),
                path: "/host.html".into(),
                query: None,
                range_header: None,
                accept_header: None,
            },
            &cache,
            &profile,
            |_| None,
            |_, _| Err(GalleryResolveError::NotFound),
        )
        .await;
        assert_eq!(post_resp.status, 405);
        assert_eq!(post_resp.header("Allow"), Some("GET, HEAD"));

        let asset_resp = handle_sandbox_http_request(
            SandboxHttpRequest {
                method: "GET".into(),
                path: "/host.html".into(),
                query: None,
                range_header: None,
                accept_header: None,
            },
            &cache,
            &profile,
            |key| {
                (key == "sandbox/host.html").then(|| ResolvedStaticAsset {
                    bytes: b"<!doctype html>".to_vec(),
                    mime_type: "text/html".into(),
                })
            },
            |_, _| Err(GalleryResolveError::NotFound),
        )
        .await;
        assert_eq!(asset_resp.status, 200);
        assert_eq!(
            asset_resp.header("Content-Type"),
            Some("text/html; charset=utf-8")
        );
        assert_eq!(
            asset_resp.header("Cross-Origin-Resource-Policy"),
            Some("same-origin")
        );
        assert_eq!(asset_resp.body, b"<!doctype html>");

        let missing_proxy_url = handle_sandbox_http_request(
            SandboxHttpRequest {
                method: "GET".into(),
                path: "/proxy".into(),
                query: None,
                range_header: None,
                accept_header: None,
            },
            &cache,
            &profile,
            |_| None,
            |_, _| Err(GalleryResolveError::NotFound),
        )
        .await;
        assert_eq!(missing_proxy_url.status, 400);
        assert_eq!(
            missing_proxy_url.header("Cross-Origin-Resource-Policy"),
            Some("cross-origin")
        );
    }

    #[test]
    fn github_raw_to_jsdelivr_fallback_maps_public_urls_and_rejects_tokens_and_other_hosts() {
        // 1. Standard `/<owner>/<repo>/<ref>/<path>`
        let u1 = Url::parse(
            "https://raw.githubusercontent.com/alice/repo/main/img/gu_haitang_naked.png",
        )
        .unwrap();
        assert_eq!(
            github_raw_to_jsdelivr_fallback(&u1).map(|u| u.to_string()),
            Some("https://fastly.jsdelivr.net/gh/alice/repo@main/img/gu_haitang_naked.png".into())
        );

        // 2. `/<owner>/<repo>/refs/heads/<branch>/<path>` (including percent-encoded CJK segments)
        let u2 = Url::parse(
            "https://raw.githubusercontent.com/alice/repo/refs/heads/master/%E6%B5%B7%E6%A3%A0/img%201.png",
        )
        .unwrap();
        assert_eq!(
            github_raw_to_jsdelivr_fallback(&u2).map(|u| u.to_string()),
            Some(
                "https://fastly.jsdelivr.net/gh/alice/repo@master/%E6%B5%B7%E6%A3%A0/img%201.png"
                    .into()
            )
        );

        // 3. `/<owner>/<repo>/refs/tags/<tag>/<path>`
        let u3 = Url::parse(
            "https://raw.githubusercontent.com/alice/repo/refs/tags/v1.2.3/assets/bg.webp",
        )
        .unwrap();
        assert_eq!(
            github_raw_to_jsdelivr_fallback(&u3).map(|u| u.to_string()),
            Some("https://fastly.jsdelivr.net/gh/alice/repo@v1.2.3/assets/bg.webp".into())
        );

        // 4. Query-string URLs (e.g. private repo `?token=...`) MUST be rejected
        let private_url = Url::parse(
            "https://raw.githubusercontent.com/alice/private-repo/main/secret.png?token=GHSAT0SECRET",
        )
        .unwrap();
        assert_eq!(github_raw_to_jsdelivr_fallback(&private_url), None);

        // 5. Non-GitHub hosts and incomplete paths MUST be rejected
        let other_host = Url::parse("https://cdn.example.com/alice/repo/main/a.png").unwrap();
        assert_eq!(github_raw_to_jsdelivr_fallback(&other_host), None);
        let too_short = Url::parse("https://raw.githubusercontent.com/alice/repo/main").unwrap();
        assert_eq!(github_raw_to_jsdelivr_fallback(&too_short), None);
    }

    #[tokio::test]
    async fn proxy_body_eof_retries_once_and_recovers_complete_payload() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let attempts = Arc::new(AtomicUsize::new(0));
        let attempts_srv = Arc::clone(&attempts);
        let full_payload = b"\x89PNG\r\n\x1a\nCOMPLETE_PAYLOAD_BYTES_1234567890".to_vec();
        let payload_srv = full_payload.clone();

        let srv = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut req_buf = [0u8; 2048];
                let _ = socket.read(&mut req_buf).await;
                let n = attempts_srv.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    // Send 200 OK claiming full Content-Length, write only first 8 bytes, then
                    // abruptly drop socket to simulate mid-stream unexpected EOF.
                    let headers = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload_srv.len()
                    );
                    let _ = socket.write_all(headers.as_bytes()).await;
                    let _ = socket.write_all(&payload_srv[..8]).await;
                    let _ = socket.flush().await;
                    drop(socket);
                } else {
                    let headers = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload_srv.len()
                    );
                    let _ = socket.write_all(headers.as_bytes()).await;
                    let _ = socket.write_all(&payload_srv).await;
                    let _ = socket.flush().await;
                }
            }
        });

        let make_client = || {
            reqwest::Client::builder()
                .use_rustls_tls()
                .no_proxy()
                .timeout(Duration::from_secs(5))
                .build()
                .unwrap()
        };
        let mut client = make_client();
        let url = Url::parse(&format!("http://{addr}/gu_haitang_naked.png")).unwrap();
        let (status, body) =
            fetch_get_body_with_body_eof_retry(&mut client, make_client, &url, 1024 * 1024)
                .await
                .unwrap_or_else(|e| panic!("body EOF retry should recover on 2nd attempt: {e:?}"));
        assert_eq!(status, reqwest::StatusCode::OK);
        assert_eq!(body, full_payload);
        assert_eq!(attempts.load(Ordering::SeqCst), 2);
        srv.await.unwrap();
    }
}
