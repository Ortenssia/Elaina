use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use reqwest::Url;
use tauri::http::{header, Method, Request, Response, StatusCode};
use tauri::{AppHandle, Manager, State};

const BROWSER_PROXY_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const BROWSER_PROXY_ACCEPT: &str =
    "image/avif,image/webp,image/apng,image/svg+xml,image/*,audio/*,video/*,*/*;q=0.8";

/// Custom DNS resolver enforcing strict SSRF/DNS-rebinding IP checks inside a globally shared
/// HTTP/2 + Keep-Alive `reqwest::Client`.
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
            .expect("Failed to initialize shared direct sandbox proxy HTTP client")
    })
}

/// Dedicated HTTP client used only when an explicit `HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY`
/// environment variable is configured. Uses the OS DNS resolver so hostname-based local/LAN
/// proxies (e.g. `http://localhost:7890`, `http://proxy.local:7890`) are not rejected by
/// `SsrfSafeDnsResolver`, while `validate_proxy_url_static` still guards target & redirect URLs.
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
            .expect("Failed to initialize shared env-proxy sandbox HTTP client")
    })
}

fn shared_proxy_http_client(use_env_proxy: bool) -> &'static reqwest::Client {
    if use_env_proxy {
        shared_env_proxy_http_client()
    } else {
        shared_direct_proxy_http_client()
    }
}

pub const SANDBOX_SCHEME: &str = "elaina-sandbox";
pub const PROXY_TIMEOUT_SECS: u64 = 25;
pub const PROXY_MAX_PAYLOAD_BYTES: usize = 25 * 1024 * 1024; // 25 MiB
const FONT_MAX_PAYLOAD_BYTES: usize = 32 * 1024 * 1024; // 32 MiB local CJK font cap
pub const PROXY_CACHE_MAX_BYTES: usize = 96 * 1024 * 1024; // 96 MiB in-memory LRU
const PROXY_DISK_CACHE_MAX_BYTES: u64 = 256 * 1024 * 1024; // 256 MiB persistent disk cache
const PROXY_DISK_CACHE_TTL_SECS: u64 = 7 * 24 * 3600; // 7 days
const PROXY_MAX_REDIRECTS: usize = 5;
const PROXY_CACHE_TTL_SECS: u64 = 3600;

fn proxy_disk_cache_key(url: &str) -> String {
    // 128-bit dual-seed FNV-1a + length hex key (deterministic, collision-resistant, zero extra deps).
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;
    for &b in url.as_bytes() {
        h1 ^= b as u64;
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 ^= (b ^ 0x5a) as u64;
        h2 = h2.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}{:016x}_{}", h1, h2, url.len())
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
enum ProxyDiskDir {
    Disabled,
    Explicit(PathBuf),
    /// Resolved lazily on first disk access from `get_project_root()` so
    /// `SandboxProxyCache::default()` is safe before `.setup()` runs `configure_runtime_paths`.
    LazyProjectRoot,
}

#[derive(Debug, Clone)]
enum SingleflightState {
    Pending,
    Cached,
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
    disk_dir: ProxyDiskDir,
    disk_total_bytes: Arc<AtomicU64>,
    disk_initialized: Arc<AtomicBool>,
    write_nonce: Arc<AtomicU64>,
    disk_evict_lock: Arc<Mutex<()>>,
    in_flight:
        Arc<tokio::sync::Mutex<HashMap<String, Arc<tokio::sync::watch::Sender<SingleflightState>>>>>,
}

impl Default for SandboxProxyCache {
    fn default() -> Self {
        Self::new_inner(
            PROXY_CACHE_MAX_BYTES,
            Duration::from_secs(PROXY_CACHE_TTL_SECS),
            ProxyDiskDir::LazyProjectRoot,
        )
    }
}

impl SandboxProxyCache {
    pub fn with_capacity(max_bytes: usize, ttl: Duration) -> Self {
        Self::new_inner(max_bytes, ttl, ProxyDiskDir::Disabled)
    }

    pub fn with_capacity_and_disk(
        max_bytes: usize,
        ttl: Duration,
        disk_dir: Option<PathBuf>,
    ) -> Self {
        let mode = match disk_dir {
            Some(dir) => ProxyDiskDir::Explicit(dir),
            None => ProxyDiskDir::Disabled,
        };
        Self::new_inner(max_bytes, ttl, mode)
    }

    fn new_inner(max_bytes: usize, ttl: Duration, disk_dir: ProxyDiskDir) -> Self {
        Self {
            inner: Arc::new(Mutex::new(ProxyLruInner {
                entries: HashMap::new(),
                order: VecDeque::new(),
                total_bytes: 0,
                max_bytes,
                ttl,
            })),
            disk_dir,
            disk_total_bytes: Arc::new(AtomicU64::new(0)),
            disk_initialized: Arc::new(AtomicBool::new(false)),
            write_nonce: Arc::new(AtomicU64::new(1)),
            disk_evict_lock: Arc::new(Mutex::new(())),
            in_flight: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
        }
    }

    fn resolve_disk_dir(&self) -> Option<PathBuf> {
        match &self.disk_dir {
            ProxyDiskDir::Disabled => None,
            ProxyDiskDir::Explicit(dir) => Some(dir.clone()),
            ProxyDiskDir::LazyProjectRoot => Some(
                elaina_core::infra::loader::paths::get_project_root()
                    .join("Data")
                    .join("Theater")
                    .join("proxy_cache"),
            ),
        }
    }

    fn ensure_disk_size_initialized(&self, disk_dir: &Path) {
        if self.disk_initialized.load(Ordering::Acquire) {
            return;
        }
        let _guard = self.disk_evict_lock.lock().ok();
        if self.disk_initialized.load(Ordering::Acquire) {
            return;
        }
        let mut total: u64 = 0;
        if let Ok(rd) = std::fs::read_dir(disk_dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("bin") {
                    if let Ok(m) = entry.metadata() {
                        total = total.saturating_add(m.len());
                    }
                }
            }
        }
        self.disk_total_bytes.store(total, Ordering::Release);
        self.disk_initialized.store(true, Ordering::Release);
    }

    fn read_disk_entry(disk_dir: &Path, key: &str) -> Option<(Vec<u8>, String)> {
        let hash = proxy_disk_cache_key(key);
        let bin_path = disk_dir.join(format!("{hash}.bin"));
        let mime_path = disk_dir.join(format!("{hash}.mime"));
        let meta = std::fs::metadata(&bin_path).ok()?;
        if meta.len() as usize > PROXY_MAX_PAYLOAD_BYTES {
            return None;
        }
        if let Ok(modified) = meta.modified() {
            if let Ok(age) = SystemTime::now().duration_since(modified) {
                if age > Duration::from_secs(PROXY_DISK_CACHE_TTL_SECS) {
                    let _ = std::fs::remove_file(&bin_path);
                    let _ = std::fs::remove_file(&mime_path);
                    return None;
                }
            }
        }
        let bytes = std::fs::read(&bin_path).ok()?;
        let mime = std::fs::read_to_string(&mime_path)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "application/octet-stream".to_string());
        Some((bytes, mime))
    }

    fn write_disk_entry_tracked(
        &self,
        disk_dir: &Path,
        key: &str,
        bytes: &[u8],
        content_type: &str,
    ) {
        if bytes.is_empty() || bytes.len() > PROXY_MAX_PAYLOAD_BYTES {
            return;
        }
        if std::fs::create_dir_all(disk_dir).is_err() {
            return;
        }
        self.ensure_disk_size_initialized(disk_dir);
        let entry_len = bytes.len() as u64;

        // Only scan & evict when our atomic disk total actually approaches the 256 MiB cap.
        if self.disk_total_bytes.load(Ordering::Acquire).saturating_add(entry_len)
            > PROXY_DISK_CACHE_MAX_BYTES
        {
            let _guard = self.disk_evict_lock.lock().ok();
            if let Ok(rd) = std::fs::read_dir(disk_dir) {
                let mut items: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
                let mut total: u64 = 0;
                for entry in rd.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|e| e.to_str()) != Some("bin") {
                        continue;
                    }
                    if let Ok(m) = entry.metadata() {
                        let len = m.len();
                        total = total.saturating_add(len);
                        items.push((p, len, m.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
                    }
                }
                items.sort_by_key(|(_, _, t)| *t);
                for (p, len, _) in items {
                    if total.saturating_add(entry_len) <= PROXY_DISK_CACHE_MAX_BYTES {
                        break;
                    }
                    let _ = std::fs::remove_file(&p);
                    let _ = std::fs::remove_file(p.with_extension("mime"));
                    total = total.saturating_sub(len);
                }
                self.disk_total_bytes.store(total, Ordering::Release);
            }
        }

        let hash = proxy_disk_cache_key(key);
        let nonce = self.write_nonce.fetch_add(1, Ordering::Relaxed);
        let bin_path = disk_dir.join(format!("{hash}.bin"));
        let mime_path = disk_dir.join(format!("{hash}.mime"));
        let prev_len = std::fs::metadata(&bin_path).map(|m| m.len()).unwrap_or(0);
        // Unique per-write temp filename avoids Windows ERROR_SHARING_VIOLATION on concurrent writes.
        let tmp_bin = disk_dir.join(format!("{hash}.{nonce}.bin.tmp"));
        let tmp_mime = disk_dir.join(format!("{hash}.{nonce}.mime.tmp"));
        if std::fs::write(&tmp_bin, bytes).is_ok() {
            if std::fs::rename(&tmp_bin, &bin_path).is_ok() {
                if std::fs::write(&tmp_mime, content_type).is_ok() {
                    if std::fs::rename(&tmp_mime, &mime_path).is_err() {
                        let _ = std::fs::remove_file(&tmp_mime);
                    }
                }
                let prev_total = self.disk_total_bytes.load(Ordering::Acquire);
                let next_total = prev_total.saturating_sub(prev_len).saturating_add(entry_len);
                self.disk_total_bytes.store(next_total, Ordering::Release);
            } else {
                let _ = std::fs::remove_file(&tmp_bin);
            }
        }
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
        if let Some(hit) = self.get_memory_only(key) {
            return Some(hit);
        }
        let disk_dir = self.resolve_disk_dir()?;
        let (bytes, content_type) = Self::read_disk_entry(&disk_dir, key)?;
        let shared: Arc<[u8]> = Arc::from(bytes);
        self.insert_memory_only(key.to_string(), Arc::clone(&shared), content_type.clone());
        Some(CachedProxyEntry {
            bytes: shared,
            content_type,
            inserted_at: Instant::now(),
        })
    }

    /// Non-blocking cache lookup: checks RAM LRU immediately, offloading disk hits to `spawn_blocking`.
    pub async fn get_async(&self, key: &str) -> Option<CachedProxyEntry> {
        if let Some(hit) = self.get_memory_only(key) {
            return Some(hit);
        }
        let disk_dir = self.resolve_disk_dir()?;
        let key_owned = key.to_string();
        let disk_res = tokio::task::spawn_blocking(move || Self::read_disk_entry(&disk_dir, &key_owned))
            .await
            .ok()
            .flatten()?;
        let shared: Arc<[u8]> = Arc::from(disk_res.0);
        self.insert_memory_only(key.to_string(), Arc::clone(&shared), disk_res.1.clone());
        Some(CachedProxyEntry {
            bytes: shared,
            content_type: disk_res.1,
            inserted_at: Instant::now(),
        })
    }

    fn insert_memory_only(&self, key: String, bytes: Arc<[u8]>, content_type: String) {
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

    pub fn insert(&self, key: String, bytes: impl Into<Arc<[u8]>>, content_type: String) {
        let bytes: Arc<[u8]> = bytes.into();
        if let Some(disk_dir) = self.resolve_disk_dir() {
            self.write_disk_entry_tracked(&disk_dir, &key, &bytes, &content_type);
        }
        self.insert_memory_only(key, bytes, content_type);
    }

    /// Inserts into RAM LRU immediately and persists to disk asynchronously on a blocking worker.
    pub fn insert_async(&self, key: String, bytes: impl Into<Arc<[u8]>>, content_type: String) {
        let bytes: Arc<[u8]> = bytes.into();
        self.insert_memory_only(key.clone(), Arc::clone(&bytes), content_type.clone());
        if let Some(disk_dir) = self.resolve_disk_dir() {
            let cache_clone = self.clone();
            tokio::task::spawn_blocking(move || {
                cache_clone.write_disk_entry_tracked(&disk_dir, &key, &bytes, &content_type);
            });
        }
    }

    /// Clear only in-RAM LRU entries while preserving the persistent `proxy_cache/` disk
    /// files so reopening Theater serves external card fonts/images locally without cold fetches.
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

    pub fn purge(&self) -> usize {
        let freed = self.purge_memory();
        if let Some(disk_dir) = self.resolve_disk_dir() {
            let _guard = self.disk_evict_lock.lock().ok();
            if let Ok(rd) = std::fs::read_dir(&disk_dir) {
                for entry in rd.flatten() {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
            self.disk_total_bytes.store(0, Ordering::Release);
            self.disk_initialized.store(true, Ordering::Release);
        }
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

fn proxy_cache_control_for_status(status: StatusCode) -> &'static str {
    if status.is_success() {
        "public, max-age=300"
    } else {
        "no-store"
    }
}

pub fn build_media_or_ranged_response(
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
                    .header("Cross-Origin-Resource-Policy", "same-origin")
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
                    .header("Cross-Origin-Resource-Policy", "same-origin")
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
        .header("Cross-Origin-Resource-Policy", "same-origin")
        .body(body)
        .unwrap_or_else(|_| Response::new(Vec::new()))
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

fn is_tun_fake_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 198 && (o[1] == 18 || o[1] == 19) // RFC 2544 / Clash & Mihomo TUN Fake-IP (198.18.0.0/15)
}

/// Allows public IPs plus RFC 2544 TUN Fake-IP (`198.18.0.0/15`, including IPv4-mapped IPv6)
/// only for DNS-resolved public hostnames, while continuing to reject all loopback, RFC 1918,
/// link-local, CGNAT, and private IPv6 ranges.
pub fn is_allowed_dns_resolved_ip(ip: IpAddr) -> bool {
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
        if !is_allowed_dns_resolved_ip(addr.ip()) {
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

fn percent_decode_query(input: &str) -> Option<String> {
    percent_decode_with_plus(input, true)
}

fn percent_decode_path_segment(input: &str) -> Option<String> {
    percent_decode_with_plus(input, false)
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
    range_header: Option<&str>,
    is_head: bool,
) -> Response<Vec<u8>> {
    let mut current_url = match validate_proxy_url_static(raw_url) {
        Ok(u) => u,
        Err(err) => return text_error_response(StatusCode::FORBIDDEN, err.to_string()),
    };

    let cache_key = current_url.as_str().to_string();
    if let Some(hit) = cache.get_async(&cache_key).await {
        let ct = normalize_proxy_content_type(Some(&hit.content_type), current_url.path());
        return build_media_or_ranged_response(
            &hit.bytes,
            &ct,
            "public, max-age=300",
            range_header,
            is_head,
        );
    }

    // Fast SSRF-guarded HEAD probe on uncached resources without downloading the full payload.
    // If upstream rejects HEAD (405/501), fall through cleanly to the cached GET path.
    let use_env_proxy = has_explicit_env_proxy();
    if is_head && range_header.is_none() {
        let client = shared_proxy_http_client(use_env_proxy);
        let mut head_url = current_url.clone();
        let mut head_fallback_to_get = false;
        for hop in 0..=PROXY_MAX_REDIRECTS {
            if !use_env_proxy {
                if let Err(err) = resolve_and_validate_proxy_target(&head_url).await {
                    return match err {
                        ProxyValidationError::DnsFailure(e) => text_error_response(
                            StatusCode::BAD_GATEWAY,
                            format!("Proxy DNS error: {e}"),
                        ),
                        other => text_error_response(StatusCode::FORBIDDEN, other.to_string()),
                    };
                }
            }
            let resp = match client
                .head(head_url.clone())
                .header(reqwest::header::ACCEPT, BROWSER_PROXY_ACCEPT)
                .header(reqwest::header::ACCEPT_LANGUAGE, "zh-CN,zh;q=0.9,en;q=0.8")
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) if e.is_timeout() => {
                    return text_error_response(
                        StatusCode::GATEWAY_TIMEOUT,
                        "Proxy upstream timed out",
                    );
                }
                Err(e) => {
                    return text_error_response(
                        StatusCode::BAD_GATEWAY,
                        format!("Proxy upstream error: {e}"),
                    );
                }
            };
            let st = resp.status();
            if st.is_redirection() {
                if hop >= PROXY_MAX_REDIRECTS {
                    return text_error_response(StatusCode::BAD_GATEWAY, "Too many redirects");
                }
                let Some(loc) = resp
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|v| v.to_str().ok())
                else {
                    return text_error_response(
                        StatusCode::BAD_GATEWAY,
                        "Redirect missing Location",
                    );
                };
                match resolve_redirect_url(&head_url, loc) {
                    Ok(next) => {
                        head_url = next;
                        continue;
                    }
                    Err(err) => {
                        return text_error_response(StatusCode::FORBIDDEN, err.to_string());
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
            let status_code =
                StatusCode::from_u16(st.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
            let mut builder = Response::builder()
                .status(status_code)
                .header(header::CONTENT_TYPE, ct)
                .header(
                    header::CACHE_CONTROL,
                    proxy_cache_control_for_status(status_code),
                )
                .header(header::ACCEPT_RANGES, "bytes")
                .header("X-Content-Type-Options", "nosniff")
                .header("Cross-Origin-Resource-Policy", "same-origin");
            if let Some(len) = resp.content_length() {
                builder = builder.header(header::CONTENT_LENGTH, len.to_string());
            }
            return builder
                .body(Vec::new())
                .unwrap_or_else(|_| Response::new(Vec::new()));
        }
        if !head_fallback_to_get {
            return text_error_response(StatusCode::BAD_GATEWAY, "Proxy redirect resolution failed");
        }
    }

    // Singleflight coalescing: when multiple widgets request the exact same uncached URL
    // simultaneously, only one task hits upstream while peers wait on a stateful watch channel
    // carrying the leader's terminal outcome (cache hit or error status), preventing both
    // lost wakeups and O(N * timeout) retry storms on upstream errors.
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
            build_response(
                status,
                content_type,
                proxy_cache_control_for_status(status),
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
                .get(&cache_key)
                .filter(|tx| matches!(*tx.borrow(), SingleflightState::Pending))
            {
                Ok(tx.subscribe())
            } else {
                let (tx, _rx) = tokio::sync::watch::channel(SingleflightState::Pending);
                let tx = Arc::new(tx);
                map.insert(cache_key.clone(), Arc::clone(&tx));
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
                        if let Some(hit) = cache.get_async(&cache_key).await {
                            let ct = normalize_proxy_content_type(
                                Some(&hit.content_type),
                                current_url.path(),
                            );
                            return build_media_or_ranged_response(
                                &hit.bytes,
                                &ct,
                                "public, max-age=300",
                                range_header,
                                is_head,
                            );
                        }
                        continue;
                    }
                    SingleflightState::Error {
                        status,
                        content_type,
                        body,
                    } => {
                        return build_response(
                            status,
                            &content_type,
                            proxy_cache_control_for_status(status),
                            if is_head { Vec::new() } else { body.to_vec() },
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
                    key: cache_key.clone(),
                    tx,
                    completed: false,
                };
            }
        }
    };

    let client = shared_proxy_http_client(use_env_proxy);

    for hop in 0..=PROXY_MAX_REDIRECTS {
        // Pre-validate DNS/IP before issuing request when connecting directly; when an explicit
        // env proxy is configured, `validate_proxy_url_static` already validated the public host
        // and the proxy performs remote DNS resolution.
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

        let mut resp = match client
            .get(current_url.clone())
            .header(reqwest::header::ACCEPT, BROWSER_PROXY_ACCEPT)
            .header(reqwest::header::ACCEPT_LANGUAGE, "zh-CN,zh;q=0.9,en;q=0.8")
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
                    format!(
                        "Proxy payload exceeds {} MiB cap",
                        PROXY_MAX_PAYLOAD_BYTES / (1024 * 1024)
                    ),
                    is_head,
                );
            }
        }

        let content_type = normalize_proxy_content_type(
            resp.headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            current_url.path(),
        );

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
                    format!(
                        "Proxy payload exceeds {} MiB cap",
                        PROXY_MAX_PAYLOAD_BYTES / (1024 * 1024)
                    ),
                    is_head,
                );
            }
            body.extend_from_slice(&chunk);
        }

        let status_code =
            StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
        if status_code == StatusCode::OK {
            let shared: Arc<[u8]> = Arc::from(body.as_slice());
            cache.insert_async(cache_key, shared, content_type.clone());
            in_flight_guard.finish_cached();
            return build_media_or_ranged_response(
                &body,
                &content_type,
                "public, max-age=300",
                range_header,
                is_head,
            );
        }
        return in_flight_guard.finish_error_response(status_code, &content_type, body, is_head);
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

async fn serve_local_gallery_image(
    app: &AppHandle,
    card_id: &str,
    rel_path: &str,
    is_head: bool,
) -> Response<Vec<u8>> {
    let Some(state) = app.try_state::<crate::ManagedAppState>() else {
        return text_error_response(StatusCode::SERVICE_UNAVAILABLE, "App state not ready");
    };
    let app_context = state
        .lock()
        .ok()
        .and_then(|guard| guard.app_context.clone());
    let Some(ctx) = app_context else {
        return text_error_response(StatusCode::SERVICE_UNAVAILABLE, "Runtime not ready");
    };
    let card_id = card_id.to_string();
    let rel_path = rel_path.to_string();
    let result = tokio::task::spawn_blocking(move || {
        let Some(file_path) = ctx
            .runtime
            .resolve_theater_gallery_image_file(&card_id, &rel_path)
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

/// Validates and resolves a read-only font file strictly inside `fonts_dir` (`project_root/Data/Fonts/`).
pub fn resolve_local_font_file(
    fonts_dir: &Path,
    raw_filename: &str,
) -> Result<(PathBuf, &'static str), (StatusCode, &'static str)> {
    let Some(decoded) = percent_decode_path_segment(raw_filename) else {
        return Err((StatusCode::BAD_REQUEST, "Invalid font filename encoding"));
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
        return Err((StatusCode::BAD_REQUEST, "Invalid font filename"));
    }
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let Some(mime) = font_mime_for_extension(ext) else {
        return Err((StatusCode::FORBIDDEN, "Unsupported font file extension"));
    };

    let Ok(canonical_dir) = std::fs::canonicalize(fonts_dir) else {
        return Err((StatusCode::NOT_FOUND, "Fonts directory not found"));
    };
    let candidate = canonical_dir.join(name);
    let Ok(canonical_file) = std::fs::canonicalize(&candidate) else {
        return Err((StatusCode::NOT_FOUND, "Font file not found"));
    };
    if !canonical_file.starts_with(&canonical_dir) || !canonical_file.is_file() {
        return Err((StatusCode::FORBIDDEN, "Font path escapes Data/Fonts"));
    }
    let Ok(meta) = std::fs::metadata(&canonical_file) else {
        return Err((StatusCode::NOT_FOUND, "Font file unreadable"));
    };
    if meta.len() as usize > FONT_MAX_PAYLOAD_BYTES {
        return Err((StatusCode::PAYLOAD_TOO_LARGE, "Font file exceeds 32 MiB cap"));
    }
    Ok((canonical_file, mime))
}

async fn serve_local_font_from_dir(
    fonts_dir: PathBuf,
    raw_filename: String,
    is_head: bool,
) -> Response<Vec<u8>> {
    let result = tokio::task::spawn_blocking(move || {
        let (file_path, mime) = resolve_local_font_file(&fonts_dir, &raw_filename)?;
        let meta = std::fs::metadata(&file_path)
            .map_err(|_| (StatusCode::NOT_FOUND, "Font file unreadable"))?;
        let content_len = meta.len();
        if content_len as usize > FONT_MAX_PAYLOAD_BYTES {
            return Err((StatusCode::PAYLOAD_TOO_LARGE, "Font file exceeds 32 MiB cap"));
        }
        if is_head {
            return Ok::<(Vec<u8>, &'static str, u64), (StatusCode, &'static str)>((
                Vec::new(),
                mime,
                content_len,
            ));
        }
        let bytes = std::fs::read(&file_path)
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

async fn serve_local_font(raw_filename: &str, is_head: bool) -> Response<Vec<u8>> {
    let fonts_dir = elaina_core::infra::loader::paths::get_project_root()
        .join("Data")
        .join("Fonts");
    serve_local_font_from_dir(fonts_dir, raw_filename.to_string(), is_head).await
}

/// Asynchronous read-only (`GET` / `HEAD`) handler for the `elaina-sandbox` custom URI scheme.
pub async fn handle_sandbox_request(
    app: &AppHandle,
    cache: &SandboxProxyCache,
    request: Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    // Hard read-only contract (Android WebView shouldInterceptRequest does not forward POST bodies).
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

    let uri = request.uri();
    let path = uri.path();
    if path == "/proxy" {
        let Some(query) = uri.query() else {
            return text_error_response(StatusCode::BAD_REQUEST, "Missing ?url= query parameter");
        };
        let Some(target) = extract_query_param(query, "url") else {
            return text_error_response(StatusCode::BAD_REQUEST, "Invalid or missing url parameter");
        };
        return fetch_proxy_url(&target, cache, range_header.as_deref(), is_head).await;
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

    #[test]
    fn proxy_disk_cache_persists_across_restarts_and_purges_cleanly() {
        let dir = std::env::temp_dir().join(format!(
            "elaina_proxy_disk_cache_{}",
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let c1 = SandboxProxyCache::with_capacity_and_disk(
            1024,
            Duration::from_secs(60),
            Some(dir.clone()),
        );
        c1.insert(
            "https://files.catbox.moe/demo.webp".into(),
            vec![1, 2, 3, 4],
            "image/webp".into(),
        );

        // Fresh instance simulates app restart with empty RAM LRU -> hits persistent disk cache.
        let c2 = SandboxProxyCache::with_capacity_and_disk(
            1024,
            Duration::from_secs(60),
            Some(dir.clone()),
        );
        let hit = c2.get("https://files.catbox.moe/demo.webp").expect("disk cache hit");
        assert_eq!(&*hit.bytes, &[1, 2, 3, 4]);
        assert_eq!(hit.content_type, "image/webp");

        c2.purge();
        assert!(c2.get("https://files.catbox.moe/demo.webp").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn singleflight_watch_does_not_lose_wakeup_if_leader_finishes_before_await() {
        let cache = SandboxProxyCache::with_capacity(1024, Duration::from_secs(60));
        let key = "https://files.catbox.moe/race.webp".to_string();

        // Leader inserts watch channel into in_flight map.
        let (tx, _rx) = tokio::sync::watch::channel(SingleflightState::Pending);
        let tx = Arc::new(tx);
        {
            let mut map = cache.in_flight.lock().await;
            map.insert(key.clone(), Arc::clone(&tx));
        }

        // Peer subscribes while holding lock, then releases lock.
        let mut peer_rx = {
            let map = cache.in_flight.lock().await;
            map.get(&key).expect("in_flight entry").subscribe()
        };

        // Leader finishes and broadcasts BEFORE peer polls `wait_for` (exact Notify race window).
        let _ = tx.send(SingleflightState::Cached);
        {
            let mut map = cache.in_flight.lock().await;
            map.remove(&key);
        }

        // Peer must wake immediately without waiting for timeout.
        let res = tokio::time::timeout(
            Duration::from_millis(100),
            peer_rx.wait_for(|state| !matches!(state, SingleflightState::Pending)),
        )
        .await;
        assert!(res.is_ok(), "watch channel must not lose wakeup when leader finishes first");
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
            status: StatusCode::NOT_FOUND,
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
                assert_eq!(status, StatusCode::NOT_FOUND);
                assert_eq!(&*body, b"not found");
            }
            other => panic!("expected terminal error outcome, got {other:?}"),
        }
    }

    #[test]
    fn proxy_error_statuses_emit_no_store_cache_control() {
        assert_eq!(
            proxy_cache_control_for_status(StatusCode::OK),
            "public, max-age=300"
        );
        assert_eq!(
            proxy_cache_control_for_status(StatusCode::PARTIAL_CONTENT),
            "public, max-age=300"
        );
        for err_status in [
            StatusCode::NOT_FOUND,
            StatusCode::TOO_MANY_REQUESTS,
            StatusCode::INTERNAL_SERVER_ERROR,
            StatusCode::BAD_GATEWAY,
            StatusCode::SERVICE_UNAVAILABLE,
        ] {
            assert_eq!(proxy_cache_control_for_status(err_status), "no-store");
        }
    }

    #[test]
    fn sandbox_proxy_cache_default_resolves_disk_dir_lazily() {
        let cache = SandboxProxyCache::default();
        assert!(matches!(cache.disk_dir, ProxyDiskDir::LazyProjectRoot));
        let resolved = cache.resolve_disk_dir().expect("lazy disk_dir");
        assert!(resolved.ends_with(Path::new("Data").join("Theater").join("proxy_cache")));
    }

    #[tokio::test]
    async fn local_font_head_sets_content_length_without_body_and_preserves_plus_in_path() {
        let root = std::env::temp_dir().join(format!(
            "elaina_sandbox_fonts_plus_head_{}",
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let fonts_dir = root.join("Fonts");
        std::fs::create_dir_all(&fonts_dir).unwrap();
        let payload = b"woff2-mplus-font-payload";
        std::fs::write(fonts_dir.join("M+PLUS+1p-Regular.woff2"), payload).unwrap();

        let head_resp = serve_local_font_from_dir(
            fonts_dir.clone(),
            "M+PLUS+1p-Regular.woff2".into(),
            true,
        )
        .await;
        assert_eq!(head_resp.status(), StatusCode::OK);
        assert_eq!(
            head_resp.headers().get(header::CONTENT_TYPE).unwrap(),
            "font/woff2"
        );
        assert_eq!(
            head_resp.headers().get(header::CONTENT_LENGTH).unwrap(),
            &payload.len().to_string()
        );
        assert!(head_resp.body().is_empty());

        let get_resp = serve_local_font_from_dir(
            fonts_dir.clone(),
            "M+PLUS+1p-Regular.woff2".into(),
            false,
        )
        .await;
        assert_eq!(get_resp.status(), StatusCode::OK);
        assert_eq!(
            get_resp.headers().get(header::CONTENT_LENGTH).unwrap(),
            &payload.len().to_string()
        );
        assert_eq!(get_resp.body().as_slice(), payload);

        // Query decoding still converts `+` to space, while path segment decoding preserves `+`.
        assert_eq!(percent_decode_query("hello+world%21").as_deref(), Some("hello world!"));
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
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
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
            resolve_local_font_file(&fonts_dir, "Cinzel.woff2").unwrap().1,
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
                resolve_local_font_file(&fonts_dir, traversal).unwrap_err().0,
                StatusCode::BAD_REQUEST,
                "expected BAD_REQUEST for {traversal}"
            );
        }

        for bad_ext in ["evil.js", "config.json", "noext"] {
            assert_eq!(
                resolve_local_font_file(&fonts_dir, bad_ext).unwrap_err().0,
                StatusCode::FORBIDDEN,
                "expected FORBIDDEN for {bad_ext}"
            );
        }

        assert_eq!(
            resolve_local_font_file(&fonts_dir, "missing.ttf").unwrap_err().0,
            StatusCode::NOT_FOUND
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn tun_fake_ip_allowed_only_for_dns_resolution_while_literal_url_and_private_ips_stay_blocked() {
        // Literal 198.18.0.0/15 URLs must still be strictly rejected by static validation.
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

        // DNS-resolved TUN Fake-IP (198.18.0.0/15) is permitted for validated public hostnames.
        assert!(is_allowed_dns_resolved_ip(IpAddr::V4(Ipv4Addr::new(198, 18, 1, 220))));
        assert!(is_allowed_dns_resolved_ip(IpAddr::V4(Ipv4Addr::new(198, 19, 255, 1))));
        assert!(is_allowed_dns_resolved_ip(
            "::ffff:198.18.1.220".parse::<IpAddr>().unwrap()
        ));
        assert!(is_allowed_dns_resolved_ip(IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))));

        // All loopback, RFC 1918, link-local, CGNAT, and private IPv6 ranges remain strictly blocked.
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
        cache.insert(url.to_string(), vec![1u8, 2, 3, 4, 5], "font/woff2".into());
        assert_eq!(cache.total_bytes(), 5);

        let freed = cache.purge_memory();
        assert_eq!(freed, 5);
        assert_eq!(cache.total_bytes(), 0);
        let disk_files = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("bin"))
            .count();
        assert_eq!(disk_files, 1, "purge_memory must keep disk cache files intact");

        // Subsequent lookup reloads from persistent disk cache cleanly.
        let reloaded = cache.get(url).expect("disk cache hit after purge_memory");
        assert_eq!(&*reloaded.bytes, &[1u8, 2, 3, 4, 5]);
        assert_eq!(reloaded.content_type, "font/woff2");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn http_byte_range_and_head_support_206_416_and_audio_video_mimes() {
        let payload = b"0123456789abcdef";

        // Bounded range `bytes=4-7` -> 206 Partial Content
        let r206 = build_media_or_ranged_response(
            payload,
            "audio/mpeg",
            "public, max-age=300",
            Some("bytes=4-7"),
            false,
        );
        assert_eq!(r206.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(r206.headers().get(header::CONTENT_TYPE).unwrap(), "audio/mpeg");
        assert_eq!(r206.headers().get(header::ACCEPT_RANGES).unwrap(), "bytes");
        assert_eq!(
            r206.headers().get(header::CONTENT_RANGE).unwrap(),
            "bytes 4-7/16"
        );
        assert_eq!(r206.headers().get(header::CONTENT_LENGTH).unwrap(), "4");
        assert_eq!(r206.body().as_slice(), b"4567");

        // Open-ended range `bytes=12-` -> last 4 bytes
        let r_open = build_media_or_ranged_response(
            payload,
            "video/mp4",
            "public, max-age=300",
            Some("bytes=12-"),
            false,
        );
        assert_eq!(r_open.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            r_open.headers().get(header::CONTENT_RANGE).unwrap(),
            "bytes 12-15/16"
        );
        assert_eq!(r_open.body().as_slice(), b"cdef");

        // Suffix range `bytes=-3` -> last 3 bytes
        assert_eq!(
            parse_http_byte_range("bytes=-3", 16),
            ByteRangeSpec::Partial { start: 13, end: 15 }
        );

        // HEAD returns headers + Content-Length but empty body
        let r_head = build_media_or_ranged_response(
            payload,
            "audio/ogg",
            "public, max-age=300",
            None,
            true,
        );
        assert_eq!(r_head.status(), StatusCode::OK);
        assert_eq!(r_head.headers().get(header::CONTENT_LENGTH).unwrap(), "16");
        assert_eq!(r_head.headers().get(header::ACCEPT_RANGES).unwrap(), "bytes");
        assert!(r_head.body().is_empty());

        // Out-of-bounds range -> 416 Range Not Satisfiable
        let r416 = build_media_or_ranged_response(
            payload,
            "audio/wav",
            "public, max-age=300",
            Some("bytes=99-120"),
            false,
        );
        assert_eq!(r416.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(
            r416.headers().get(header::CONTENT_RANGE).unwrap(),
            "bytes */16"
        );

        // Media MIME normalization preserves explicit audio/video headers & infers from octet-stream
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
}
