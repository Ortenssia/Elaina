//! Embedded LAN / Tailscale HTTP/1.1 sync server for PC ↔ Android 《妮可冒险谭》 story-tree sync.
//!
//! Pure `tokio::net::TcpListener` server with zero extra HTTP server dependencies:
//! - Up to 32 MiB JSON / PNG request bodies (`Content-Length` and chunked transfer encoding)
//! - Constant-time `Authorization: Bearer <token>` authentication on all routes except `OPTIONS`
//! - Local LAN (`192.168/10/172.16-31`) and Tailscale (`100.64-127`) IPv4 discovery + `elaina-sync://pair` URI

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{watch, Semaphore};

use elaina_core::domain::stage::CharacterCard;
use elaina_core::infra::loader::config::{load_runtime_config, RuntimeConfig};
use elaina_core::infra::loader::paths::{get_config_dir, get_project_root};
use elaina_core::interface::{new_protocol_id, AppCommand, CommandKind};
use elaina_core::runtime::theater::sync::{
    sanitize_sync_asset_rel_path, sync_asset_mime_for_path, TheaterSyncConfig,
    TheaterSyncConfigBundle, DEFAULT_SYNC_LAN_PORT, MAX_SYNC_ASSET_BYTES,
};
use elaina_core::runtime::theater::{TheaterManager, TheaterSession};
use elaina_core::runtime::AppRuntime;
use elaina_core::AppError;

pub const DEFAULT_LAN_SYNC_PORT: u16 = DEFAULT_SYNC_LAN_PORT;
pub const MAX_SYNC_HEADER_BYTES: usize = 64 * 1024;
pub const MAX_SYNC_BODY_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_SYNC_CHUNK_LINE_BYTES: usize = 1024;
const MAX_CONCURRENT_SYNC_CONNECTIONS: usize = 32;
const MAX_CONCURRENT_REMOTE_TTS: usize = 2;
const REMOTE_TTS_SEMAPHORE_WAIT_TIMEOUT: Duration = Duration::from_secs(15);
const REMOTE_TTS_SYNTH_TIMEOUT: Duration = Duration::from_secs(60);
const CONNECTION_IO_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LanSyncServerStatus {
    pub running: bool,
    pub port: u16,
    pub pairing_token: String,
    pub urls: Vec<String>,
    pub pairing_uri: String,
}

impl LanSyncServerStatus {
    pub fn stopped(port: u16, pairing_token: &str) -> Self {
        Self {
            running: false,
            port: if port == 0 {
                DEFAULT_LAN_SYNC_PORT
            } else {
                port
            },
            pairing_token: pairing_token.to_string(),
            urls: Vec::new(),
            pairing_uri: String::new(),
        }
    }
}

#[derive(Clone)]
struct SyncBackend {
    theater: Arc<TheaterManager>,
    runtime: Option<Arc<AppRuntime>>,
    runtime_config: Option<Arc<RwLock<RuntimeConfig>>>,
    config_dir: Option<PathBuf>,
    tts_semaphore: Arc<Semaphore>,
}

impl SyncBackend {
    fn from_runtime(runtime: Arc<AppRuntime>) -> Self {
        Self {
            theater: runtime.theater(),
            runtime_config: Some(Arc::clone(&runtime.config)),
            runtime: Some(runtime),
            config_dir: Some(get_config_dir()),
            tts_semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_REMOTE_TTS)),
        }
    }

    #[cfg(test)]
    fn for_test_theater(
        theater: Arc<TheaterManager>,
        runtime_config: Option<Arc<RwLock<RuntimeConfig>>>,
        config_dir: Option<PathBuf>,
    ) -> Self {
        Self {
            theater,
            runtime: None,
            runtime_config,
            config_dir,
            tts_semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_REMOTE_TTS)),
        }
    }

    fn reload_runtime_config(&self) {
        let cfg_dir = self.config_dir.clone().unwrap_or_else(get_config_dir);
        if let Some(runtime) = &self.runtime {
            if let Err(err) = runtime.reload_runtime_config_from_disk(&cfg_dir) {
                tracing::warn!(
                    config_dir = %cfg_dir.display(),
                    "Failed to reload AppRuntime config after LAN sync provider import: {err}"
                );
            }
            return;
        }
        let Some(runtime_config) = &self.runtime_config else {
            return;
        };
        match load_runtime_config(&cfg_dir) {
            Ok(mut reloaded) => {
                reloaded.resolve();
                match runtime_config.write() {
                    Ok(mut guard) => *guard = reloaded,
                    Err(poisoned) => *poisoned.into_inner() = reloaded,
                }
            }
            Err(err) => {
                tracing::warn!(
                    config_dir = %cfg_dir.display(),
                    "Failed to reload in-memory RuntimeConfig after LAN sync provider import: {err}"
                );
            }
        }
    }
}

struct RunningServer {
    port: u16,
    pairing_token: String,
    shutdown_tx: watch::Sender<bool>,
}

#[derive(Default)]
pub struct LanSyncServerManager {
    inner: Mutex<Option<RunningServer>>,
}

impl LanSyncServerManager {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(None),
        }
    }

    pub fn is_running(&self) -> bool {
        self.inner
            .lock()
            .map(|guard| guard.is_some())
            .unwrap_or(false)
    }

    pub fn status(&self, fallback_port: u16, fallback_token: &str) -> LanSyncServerStatus {
        let running_snapshot = self
            .inner
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|s| (s.port, s.pairing_token.clone())));
        let Some((port, token)) = running_snapshot else {
            return LanSyncServerStatus::stopped(fallback_port, fallback_token);
        };
        let urls = build_sync_urls(port);
        let pairing_uri = urls
            .first()
            .map(|primary| build_pairing_uri(primary, &token))
            .unwrap_or_default();
        LanSyncServerStatus {
            running: true,
            port,
            pairing_token: token,
            urls,
            pairing_uri,
        }
    }

    pub fn stop(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            if let Some(running) = guard.take() {
                let _ = running.shutdown_tx.send(true);
                tracing::info!(port = running.port, "Stopped LAN Theater sync server");
            }
        }
    }

    pub async fn start(
        &self,
        port: u16,
        token: String,
        runtime: Arc<AppRuntime>,
    ) -> Result<LanSyncServerStatus, String> {
        let effective_port = if port == 0 {
            DEFAULT_LAN_SYNC_PORT
        } else {
            port
        };
        let bind_addr = SocketAddr::from(([0, 0, 0, 0], effective_port));
        let backend = SyncBackend::from_runtime(runtime);
        self.start_with_backend(bind_addr, token, backend).await
    }

    pub async fn reconcile_with_config(
        &self,
        runtime: &Arc<AppRuntime>,
        cfg: &TheaterSyncConfig,
    ) -> Result<LanSyncServerStatus, String> {
        if cfg.lan_enabled {
            let token = cfg.lan_token.trim().to_string();
            if token.is_empty() {
                self.stop();
                return Err("LAN sync pairing token cannot be empty".to_string());
            }
            self.start(cfg.lan_port, token, Arc::clone(runtime)).await
        } else {
            self.stop();
            Ok(LanSyncServerStatus::stopped(cfg.lan_port, &cfg.lan_token))
        }
    }

    async fn start_with_backend(
        &self,
        bind_addr: SocketAddr,
        token: String,
        backend: SyncBackend,
    ) -> Result<LanSyncServerStatus, String> {
        let token = token.trim().to_string();
        if token.is_empty() {
            return Err("LAN sync pairing token cannot be empty".to_string());
        }

        // Reuse existing server if port and token are unchanged.
        if bind_addr.port() != 0 {
            if let Ok(guard) = self.inner.lock() {
                if let Some(existing) = guard.as_ref() {
                    if existing.port == bind_addr.port() && existing.pairing_token == token {
                        drop(guard);
                        return Ok(self.status(bind_addr.port(), &token));
                    }
                }
            }
        }

        // Stop previous instance before rebinding.
        self.stop();

        let listener = TcpListener::bind(bind_addr)
            .await
            .map_err(|err| format!("Failed to bind LAN sync server on {bind_addr}: {err}"))?;
        let bound_port = listener
            .local_addr()
            .map_err(|err| format!("Failed to inspect bound LAN sync port: {err}"))?
            .port();

        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
        let token_for_loop = Arc::new(token.clone());
        let conn_semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT_SYNC_CONNECTIONS));

        tokio::spawn(async move {
            tracing::info!(port = bound_port, "LAN Theater sync server listening");
            loop {
                tokio::select! {
                    changed = shutdown_rx.changed() => {
                        if changed.is_err() || *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    accepted = listener.accept() => {
                        match accepted {
                            Ok((mut stream, _peer)) => {
                                let Ok(permit) = Arc::clone(&conn_semaphore).try_acquire_owned() else {
                                    tracing::warn!(
                                        max = MAX_CONCURRENT_SYNC_CONNECTIONS,
                                        "LAN sync connection limit reached; rejecting client"
                                    );
                                    let resp = HttpResponse::error(
                                        503,
                                        "Service Unavailable",
                                        "Too many concurrent LAN sync connections",
                                    );
                                    let wire = resp.into_wire_bytes();
                                    let _ = tokio::time::timeout(
                                        Duration::from_secs(2),
                                        stream.write_all(&wire),
                                    )
                                    .await;
                                    let _ = stream.shutdown().await;
                                    continue;
                                };
                                let backend = backend.clone();
                                let token = Arc::clone(&token_for_loop);
                                tokio::spawn(async move {
                                    let _permit = permit;
                                    handle_connection(stream, backend, &token).await;
                                });
                            }
                            Err(err) => {
                                tracing::warn!("LAN sync accept error: {err}");
                                tokio::time::sleep(Duration::from_millis(50)).await;
                            }
                        }
                    }
                }
            }
            tracing::info!(port = bound_port, "LAN Theater sync server accept loop exited");
        });

        if let Ok(mut guard) = self.inner.lock() {
            *guard = Some(RunningServer {
                port: bound_port,
                pairing_token: token.clone(),
                shutdown_tx,
            });
        }

        Ok(self.status(bound_port, &token))
    }
}

/// Constant-time byte slice equality check (avoids early-exit timing side channels).
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let len_diff = a.len() ^ b.len();
    let max_len = a.len().max(b.len());
    let mut acc = len_diff;
    for i in 0..max_len {
        let ba = a.get(i).copied().unwrap_or(0);
        let bb = b.get(i).copied().unwrap_or(0);
        acc |= (ba ^ bb) as usize;
    }
    acc == 0
}

fn verify_bearer_token(auth_header: Option<&str>, expected_token: &str) -> bool {
    if expected_token.is_empty() {
        return false;
    }
    let Some(raw) = auth_header else {
        return false;
    };
    let trimmed = raw.trim();
    let Some(rest) = trimmed
        .strip_prefix("Bearer ")
        .or_else(|| trimmed.strip_prefix("bearer "))
    else {
        return false;
    };
    constant_time_eq(rest.trim().as_bytes(), expected_token.as_bytes())
}

fn is_rfc1918_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 10
        || (o[0] == 172 && (16..=31).contains(&o[1]))
        || (o[0] == 192 && o[1] == 168)
}

fn is_tailscale_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 100 && (64..=127).contains(&o[1])
}

fn ipv4_priority(ip: Ipv4Addr) -> u8 {
    if is_rfc1918_ipv4(ip) {
        0
    } else if is_tailscale_ipv4(ip) {
        1
    } else {
        2
    }
}

/// Portable non-loopback IPv4 discovery via OS routing-table UDP connect probes
/// (sends zero packets; works across Windows, Linux, and macOS with zero subprocesses).
pub fn discover_local_ipv4_addresses() -> Vec<Ipv4Addr> {
    const PROBE_TARGETS: &[&str] = &[
        "192.168.1.1:80",
        "192.168.0.1:80",
        "10.0.0.1:80",
        "172.16.0.1:80",
        "100.100.100.100:80", // Tailscale CGNAT / MagicDNS route
        "8.8.8.8:80",
        "1.1.1.1:80",
    ];

    let mut found: Vec<Ipv4Addr> = Vec::new();
    for target in PROBE_TARGETS {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(target).is_ok() {
                if let Ok(SocketAddr::V4(v4_addr)) = sock.local_addr() {
                    let ip = *v4_addr.ip();
                    if !ip.is_loopback()
                        && !ip.is_unspecified()
                        && !ip.is_link_local()
                        && !found.contains(&ip)
                    {
                        found.push(ip);
                    }
                }
            }
        }
    }

    found.sort_by_key(|ip| (ipv4_priority(*ip), ip.octets()));
    found
}

pub fn build_sync_urls(port: u16) -> Vec<String> {
    let ips = discover_local_ipv4_addresses();
    if ips.is_empty() {
        vec![format!("http://127.0.0.1:{port}")]
    } else {
        ips.into_iter()
            .map(|ip| format!("http://{ip}:{port}"))
            .collect()
    }
}

fn percent_encode_query_value(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn build_pairing_uri(primary_url: &str, token: &str) -> String {
    format!(
        "elaina-sync://pair?url={}&token={}",
        percent_encode_query_value(primary_url),
        percent_encode_query_value(token)
    )
}

fn percent_decode_segment(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h1 = (bytes[i + 1] as char).to_digit(16)?;
            let h2 = (bytes[i + 2] as char).to_digit(16)?;
            out.push(((h1 << 4) | h2) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let decoded = String::from_utf8(out).ok()?;
    let trimmed = decoded.trim();
    if trimmed.is_empty()
        || trimmed.contains("..")
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
    {
        return None;
    }
    Some(trimmed.to_string())
}

fn percent_decode_raw(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h1 = (bytes[i + 1] as char).to_digit(16)?;
            let h2 = (bytes[i + 2] as char).to_digit(16)?;
            out.push(((h1 << 4) | h2) as u8);
            i += 3;
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn extract_query_param(query: Option<&str>, key: &str) -> Option<String> {
    let query = query?;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return percent_decode_raw(v);
        }
    }
    None
}

/// Validates optional `ref_audio_path` for `/api/sync/tts/synthesize`, rejecting traversal
/// (`..`, NUL) and any path outside `<project_root>/Characters/` or `<project_root>/Data/`.
fn sanitize_remote_tts_ref_audio_path(raw: &str, project_root: &std::path::Path) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.contains('\0') {
        return Err("ref_audio_path contains NUL byte".into());
    }
    let norm = trimmed.replace('\\', "/");
    if norm.split('/').any(|seg| seg == "..") {
        return Err("ref_audio_path must not contain '..' traversal segments".into());
    }

    let raw_path = std::path::Path::new(trimmed);
    let candidate = if raw_path.is_absolute() {
        raw_path.to_path_buf()
    } else {
        project_root.join(trimmed)
    };

    let canon_root = std::fs::canonicalize(project_root)
        .unwrap_or_else(|_| project_root.to_path_buf());
    let allowed_roots: Vec<PathBuf> = [canon_root.join("Characters"), canon_root.join("Data")]
        .into_iter()
        .map(|dir| std::fs::canonicalize(&dir).unwrap_or(dir))
        .collect();

    if candidate.exists() {
        let canon_target = std::fs::canonicalize(&candidate)
            .map_err(|_| "ref_audio_path could not be canonicalized".to_string())?;
        if !canon_target.is_file() {
            return Err("ref_audio_path must reference a regular file".into());
        }
        if !allowed_roots.iter().any(|root| canon_target.starts_with(root)) {
            return Err("ref_audio_path must reside inside Characters/ or Data/".into());
        }
        return Ok(canon_target.to_string_lossy().to_string());
    }

    // Even if file does not exist yet, strictly reject external absolute paths or roots outside
    // Characters/ and Data/.
    if raw_path.is_absolute() {
        if !allowed_roots.iter().any(|root| candidate.starts_with(root)) {
            return Err("ref_audio_path must reside inside Characters/ or Data/".into());
        }
        return Ok(candidate.to_string_lossy().to_string());
    }
    let stripped = norm.trim_start_matches("./").trim_start_matches('/');
    let lower = stripped.to_ascii_lowercase();
    if !lower.starts_with("characters/") && !lower.starts_with("data/") {
        return Err("ref_audio_path must start with Characters/ or Data/".into());
    }
    Ok(project_root.join(stripped).to_string_lossy().to_string())
}

fn extract_query_bool(query: Option<&str>, key: &str) -> Option<bool> {
    let query = query?;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return match v.trim().to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" => Some(true),
                "0" | "false" | "no" => Some(false),
                _ => None,
            };
        }
    }
    None
}

fn parse_include_api_keys_query(query: Option<&str>) -> Option<bool> {
    extract_query_bool(query, "include_api_keys")
        .or_else(|| extract_query_bool(query, "includeApiKeys"))
}

fn should_export_api_keys(server_opt_in: bool, requested: Option<bool>) -> bool {
    server_opt_in && requested == Some(true)
}

#[derive(Debug)]
struct HttpRequest {
    method: String,
    target: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

struct HttpResponse {
    status: u16,
    reason: &'static str,
    content_type: &'static str,
    body: Vec<u8>,
}

impl HttpResponse {
    fn json(status: u16, reason: &'static str, value: &Value) -> Self {
        let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
        Self {
            status,
            reason,
            content_type: "application/json; charset=utf-8",
            body,
        }
    }

    fn json_ok<T: Serialize>(value: &T) -> Self {
        match serde_json::to_vec(value) {
            Ok(body) => Self {
                status: 200,
                reason: "OK",
                content_type: "application/json; charset=utf-8",
                body,
            },
            Err(err) => Self::error(500, "Internal Server Error", format!("Serialization failed: {err}")),
        }
    }

    fn png(body: Vec<u8>) -> Self {
        Self::binary("image/png", body)
    }

    fn wav(body: Vec<u8>) -> Self {
        Self::binary("audio/wav", body)
    }

    fn binary(content_type: &'static str, body: Vec<u8>) -> Self {
        Self {
            status: 200,
            reason: "OK",
            content_type,
            body,
        }
    }

    fn no_content() -> Self {
        Self {
            status: 204,
            reason: "No Content",
            content_type: "text/plain; charset=utf-8",
            body: Vec::new(),
        }
    }

    fn error(status: u16, reason: &'static str, message: impl Into<String>) -> Self {
        Self::json(
            status,
            reason,
            &json!({
                "ok": false,
                "error": message.into(),
            }),
        )
    }

    fn into_wire_bytes(self) -> Vec<u8> {
        let head = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Authorization, Content-Type\r\nAccess-Control-Allow-Methods: GET, POST, PUT, OPTIONS\r\n\r\n",
            self.status,
            self.reason,
            self.content_type,
            self.body.len()
        );
        let mut out = Vec::with_capacity(head.len() + self.body.len());
        out.extend_from_slice(head.as_bytes());
        out.extend_from_slice(&self.body);
        out
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

async fn read_http_request(
    stream: &mut TcpStream,
    expected_token: &str,
) -> Result<HttpRequest, HttpResponse> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 8192];

    let header_end = loop {
        if let Some(pos) = find_header_end(&buf) {
            break pos;
        }
        if buf.len() > MAX_SYNC_HEADER_BYTES {
            return Err(HttpResponse::error(
                431,
                "Request Header Fields Too Large",
                "HTTP headers exceed 64 KiB cap",
            ));
        }
        let n = match tokio::time::timeout(CONNECTION_IO_TIMEOUT, stream.read(&mut chunk)).await {
            Ok(Ok(0)) => {
                return Err(HttpResponse::error(
                    400,
                    "Bad Request",
                    "Connection closed before complete HTTP headers",
                ));
            }
            Ok(Ok(n)) => n,
            Ok(Err(err)) => {
                return Err(HttpResponse::error(
                    400,
                    "Bad Request",
                    format!("Socket read error: {err}"),
                ));
            }
            Err(_) => {
                return Err(HttpResponse::error(
                    408,
                    "Request Timeout",
                    "Timed out reading HTTP headers",
                ));
            }
        };
        buf.extend_from_slice(&chunk[..n]);
    };

    let head_str = std::str::from_utf8(&buf[..header_end]).map_err(|_| {
        HttpResponse::error(400, "Bad Request", "HTTP request headers are not valid UTF-8")
    })?;
    let mut lines = head_str.split("\r\n");
    let request_line = lines
        .next()
        .ok_or_else(|| HttpResponse::error(400, "Bad Request", "Missing HTTP request line"))?;
    let mut req_parts = request_line.split_whitespace();
    let method = req_parts
        .next()
        .ok_or_else(|| HttpResponse::error(400, "Bad Request", "Missing HTTP method"))?
        .to_ascii_uppercase();
    let target = req_parts
        .next()
        .ok_or_else(|| HttpResponse::error(400, "Bad Request", "Missing HTTP target"))?
        .to_string();

    let mut headers = HashMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    // Handle preflight without reading any body, and verify Bearer token BEFORE sending
    // `100 Continue` or buffering up to 32 MiB of request payload.
    if method == "OPTIONS" {
        return Ok(HttpRequest {
            method,
            target,
            headers,
            body: Vec::new(),
        });
    }
    let auth_header = headers.get("authorization").map(String::as_str);
    if !verify_bearer_token(auth_header, expected_token) {
        return Err(HttpResponse::error(
            401,
            "Unauthorized",
            "Invalid or missing Bearer pairing token",
        ));
    }

    if headers
        .get("expect")
        .is_some_and(|v| v.eq_ignore_ascii_case("100-continue"))
    {
        let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").await;
    }

    let mut body_buf = buf[header_end + 4..].to_vec();
    let is_chunked = headers
        .get("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));

    let body = if is_chunked {
        read_chunked_body(stream, &mut body_buf).await?
    } else if let Some(raw_len) = headers.get("content-length") {
        let content_len: usize = raw_len.parse().map_err(|_| {
            HttpResponse::error(400, "Bad Request", "Invalid Content-Length header")
        })?;
        if content_len > MAX_SYNC_BODY_BYTES {
            return Err(HttpResponse::error(
                413,
                "Payload Too Large",
                format!(
                    "Request body exceeds {} MiB limit",
                    MAX_SYNC_BODY_BYTES / (1024 * 1024)
                ),
            ));
        }
        while body_buf.len() < content_len {
            let n = match tokio::time::timeout(CONNECTION_IO_TIMEOUT, stream.read(&mut chunk)).await
            {
                Ok(Ok(0)) => {
                    return Err(HttpResponse::error(
                        400,
                        "Bad Request",
                        "Unexpected EOF while reading request body",
                    ));
                }
                Ok(Ok(n)) => n,
                Ok(Err(err)) => {
                    return Err(HttpResponse::error(
                        400,
                        "Bad Request",
                        format!("Body read error: {err}"),
                    ));
                }
                Err(_) => {
                    return Err(HttpResponse::error(
                        408,
                        "Request Timeout",
                        "Timed out reading request body",
                    ));
                }
            };
            body_buf.extend_from_slice(&chunk[..n]);
            if body_buf.len() > MAX_SYNC_BODY_BYTES + 65536 {
                return Err(HttpResponse::error(
                    413,
                    "Payload Too Large",
                    "Request body exceeded maximum limit",
                ));
            }
        }
        body_buf.truncate(content_len);
        body_buf
    } else {
        Vec::new()
    };

    Ok(HttpRequest {
        method,
        target,
        headers,
        body,
    })
}

async fn read_chunked_body(
    stream: &mut TcpStream,
    buf: &mut Vec<u8>,
) -> Result<Vec<u8>, HttpResponse> {
    let mut out = Vec::new();
    let mut tmp = [0u8; 8192];
    let mut cursor = 0usize;

    loop {
        // Ensure we have the chunk-size line ending with \r\n (unconditionally capped at 1 KiB).
        let line_end = loop {
            if let Some(rel) = buf[cursor..].windows(2).position(|w| w == b"\r\n") {
                if rel > MAX_SYNC_CHUNK_LINE_BYTES {
                    return Err(HttpResponse::error(
                        400,
                        "Bad Request",
                        "Chunk size header line exceeds 1 KiB limit",
                    ));
                }
                break cursor + rel;
            }
            if buf.len().saturating_sub(cursor) > MAX_SYNC_CHUNK_LINE_BYTES {
                return Err(HttpResponse::error(
                    400,
                    "Bad Request",
                    "Chunk size header line exceeds 1 KiB limit",
                ));
            }
            let n = match tokio::time::timeout(CONNECTION_IO_TIMEOUT, stream.read(&mut tmp)).await {
                Ok(Ok(0)) => {
                    return Err(HttpResponse::error(
                        400,
                        "Bad Request",
                        "Unexpected EOF in chunked body",
                    ));
                }
                Ok(Ok(n)) => n,
                Ok(Err(err)) => {
                    return Err(HttpResponse::error(
                        400,
                        "Bad Request",
                        format!("Chunked read error: {err}"),
                    ));
                }
                Err(_) => {
                    return Err(HttpResponse::error(
                        408,
                        "Request Timeout",
                        "Timed out reading chunked body",
                    ));
                }
            };
            buf.extend_from_slice(&tmp[..n]);
        };

        let size_line = std::str::from_utf8(&buf[cursor..line_end])
            .map_err(|_| HttpResponse::error(400, "Bad Request", "Invalid chunk size encoding"))?;
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let chunk_size = usize::from_str_radix(size_hex, 16)
            .map_err(|_| HttpResponse::error(400, "Bad Request", "Malformed chunk size"))?;
        cursor = line_end + 2;

        if chunk_size == 0 {
            break;
        }
        if out.len().saturating_add(chunk_size) > MAX_SYNC_BODY_BYTES {
            return Err(HttpResponse::error(
                413,
                "Payload Too Large",
                "Chunked body exceeded 32 MiB limit",
            ));
        }

        while buf.len() < cursor + chunk_size + 2 {
            let n = match tokio::time::timeout(CONNECTION_IO_TIMEOUT, stream.read(&mut tmp)).await {
                Ok(Ok(0)) => {
                    return Err(HttpResponse::error(
                        400,
                        "Bad Request",
                        "Unexpected EOF inside chunk data",
                    ));
                }
                Ok(Ok(n)) => n,
                Ok(Err(err)) => {
                    return Err(HttpResponse::error(
                        400,
                        "Bad Request",
                        format!("Chunk data read error: {err}"),
                    ));
                }
                Err(_) => {
                    return Err(HttpResponse::error(
                        408,
                        "Request Timeout",
                        "Timed out reading chunk data",
                    ));
                }
            };
            buf.extend_from_slice(&tmp[..n]);
        }

        out.extend_from_slice(&buf[cursor..cursor + chunk_size]);
        cursor += chunk_size + 2;

        // Compact consumed bytes periodically to keep memory flat on large streams.
        if cursor > 65536 {
            buf.drain(..cursor);
            cursor = 0;
        }
    }

    Ok(out)
}

async fn handle_connection(mut stream: TcpStream, backend: SyncBackend, expected_token: &str) {
    let response = match read_http_request(&mut stream, expected_token).await {
        Ok(req) => route_request(req, backend, expected_token).await,
        Err(err_resp) => err_resp,
    };
    let wire = response.into_wire_bytes();
    let _ = tokio::time::timeout(CONNECTION_IO_TIMEOUT, stream.write_all(&wire)).await;
    let _ = stream.shutdown().await;
}

async fn route_request(
    req: HttpRequest,
    backend: SyncBackend,
    expected_token: &str,
) -> HttpResponse {
    if req.method == "OPTIONS" {
        return HttpResponse::no_content();
    }

    let auth_header = req.headers.get("authorization").map(String::as_str);
    if !verify_bearer_token(auth_header, expected_token) {
        return HttpResponse::error(401, "Unauthorized", "Invalid or missing Bearer pairing token");
    }

    let (path, query) = match req.target.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (req.target.as_str(), None),
    };

    if path == "/api/sync/ping" && req.method == "GET" {
        let remote_tts = backend.runtime.is_some();
        return tokio::task::spawn_blocking(move || {
            let sync_cfg = backend.theater.load_sync_config().unwrap_or_default();
            let counts = backend.theater.sync_local_counts();
            HttpResponse::json(
                200,
                "OK",
                &json!({
                    "ok": true,
                    "deviceId": sync_cfg.device_id,
                    "deviceName": "PC",
                    "counts": counts,
                    "capabilities": {
                        "remoteTts": remote_tts,
                        "assets": true,
                    },
                }),
            )
        })
        .await
        .unwrap_or_else(|e| HttpResponse::error(500, "Internal Server Error", e.to_string()));
    }

    if path == "/api/sync/tts/voices" {
        if req.method != "GET" {
            return HttpResponse::error(405, "Method Not Allowed", "Use GET");
        }
        return tokio::task::spawn_blocking(move || {
            let payload = AppRuntime::theater_tts_voices_payload();
            HttpResponse::json_ok(&payload)
        })
        .await
        .unwrap_or_else(|e| HttpResponse::error(500, "Internal Server Error", e.to_string()));
    }

    if path == "/api/sync/tts/synthesize" {
        if req.method != "POST" {
            return HttpResponse::error(405, "Method Not Allowed", "Use POST");
        }
        let raw_val: Value = match serde_json::from_slice(&req.body) {
            Ok(v) => v,
            Err(err) => {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    format!("Invalid TTS synthesize JSON: {err}"),
                );
            }
        };
        let Some(obj) = raw_val.as_object() else {
            return HttpResponse::error(400, "Bad Request", "TTS synthesize body must be a JSON object");
        };
        let text = obj
            .get("text")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let char_count = text.chars().count();
        if char_count == 0 || char_count > 2000 {
            return HttpResponse::error(
                400,
                "Bad Request",
                "TTS 'text' must be 1..=2000 characters",
            );
        }
        if let Some(speed_val) = obj.get("speed").filter(|v| !v.is_null()) {
            let valid_speed = speed_val
                .as_f64()
                .is_some_and(|s| s.is_finite() && (0.5..=2.0).contains(&s));
            if !valid_speed {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "TTS 'speed' must be a finite number between 0.5 and 2.0",
                );
            }
        }

        let project_root = backend
            .config_dir
            .as_deref()
            .and_then(|d| d.parent().map(PathBuf::from))
            .unwrap_or_else(get_project_root);

        let mut sanitized_payload = serde_json::Map::new();
        sanitized_payload.insert("text".into(), json!(text));
        let mood = obj
            .get("mood")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 64)
            .unwrap_or("Normal");
        sanitized_payload.insert("mood".into(), json!(mood));

        for key in [
            "provider",
            "model",
            "language",
            "speed",
            "speaker",
            "style",
            "voice",
            "emo_vector",
            "emo_alpha",
        ] {
            if let Some(v) = obj.get(key).filter(|v| !v.is_null()) {
                sanitized_payload.insert(key.into(), v.clone());
            }
        }

        if let Some(raw_ref) = obj
            .get("ref_audio_path")
            .or_else(|| obj.get("refAudioPath"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            match sanitize_remote_tts_ref_audio_path(raw_ref, &project_root) {
                Ok(safe_path) => {
                    if !safe_path.is_empty() {
                        sanitized_payload.insert("ref_audio_path".into(), json!(safe_path));
                    }
                }
                Err(msg) => {
                    return HttpResponse::error(400, "Bad Request", msg);
                }
            }
        }
        if let Some(raw_emo) = obj
            .get("emo_audio_path")
            .or_else(|| obj.get("emoAudioPath"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            match sanitize_remote_tts_ref_audio_path(raw_emo, &project_root) {
                Ok(safe_path) => {
                    if !safe_path.is_empty() {
                        sanitized_payload.insert("emo_audio_path".into(), json!(safe_path));
                    }
                }
                Err(msg) => {
                    return HttpResponse::error(400, "Bad Request", msg);
                }
            }
        }

        let Some(runtime) = backend.runtime.clone() else {
            return HttpResponse::error(
                503,
                "Service Unavailable",
                "PC remote TTS runtime is not attached",
            );
        };

        let _tts_permit = match tokio::time::timeout(
            REMOTE_TTS_SEMAPHORE_WAIT_TIMEOUT,
            Arc::clone(&backend.tts_semaphore).acquire_owned(),
        )
        .await
        {
            Ok(Ok(permit)) => permit,
            _ => {
                return HttpResponse::error(
                    503,
                    "Service Unavailable",
                    "PC remote TTS service is busy; retry shortly",
                );
            }
        };

        let cmd = AppCommand::new(
            new_protocol_id("cmd_remote_tts"),
            "sync.remote_tts",
            "service.tts",
            CommandKind::SpeechSynthesize,
        )
        .with_payload(Value::Object(sanitized_payload));

        let cmd_res = match tokio::time::timeout(REMOTE_TTS_SYNTH_TIMEOUT, runtime.dispatch(cmd))
            .await
        {
            Ok(Ok(res)) => res,
            Ok(Err(err)) => {
                return HttpResponse::error(500, "Internal Server Error", err.to_string());
            }
            Err(_) => {
                return HttpResponse::error(
                    504,
                    "Gateway Timeout",
                    "PC remote TTS synthesis timed out after 60s",
                );
            }
        };

        if !cmd_res.ok {
            let msg = cmd_res
                .error
                .map(|e| e.message)
                .unwrap_or_else(|| "PC TTS synthesis failed".into());
            return HttpResponse::error(502, "Bad Gateway", msg);
        }

        let wav_path = cmd_res
            .payload
            .get("wav_path")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        if wav_path.is_empty() {
            return HttpResponse::no_content();
        }

        return tokio::task::spawn_blocking(move || match std::fs::read(&wav_path) {
            Ok(bytes) if !bytes.is_empty() => HttpResponse::wav(bytes),
            Ok(_) => HttpResponse::no_content(),
            Err(err) => HttpResponse::error(
                500,
                "Internal Server Error",
                format!("Failed to read synthesized WAV: {err}"),
            ),
        })
        .await
        .unwrap_or_else(|e| HttpResponse::error(500, "Internal Server Error", e.to_string()));
    }

    if path == "/api/sync/asset" {
        let Some(raw_rel_path) = extract_query_param(query, "path") else {
            return HttpResponse::error(400, "Bad Request", "Missing 'path' query parameter");
        };
        let Some(clean_rel) = sanitize_sync_asset_rel_path(&raw_rel_path) else {
            return HttpResponse::error(
                400,
                "Bad Request",
                "Invalid or disallowed sync asset path (must be under Data/Theater/ or Characters/)",
            );
        };
        match req.method.as_str() {
            "GET" => {
                return tokio::task::spawn_blocking(move || {
                    match backend.theater.export_sync_asset(&clean_rel) {
                        Ok((bytes, mime)) => HttpResponse::binary(mime, bytes),
                        Err(AppError::NotFound(msg)) => HttpResponse::error(404, "Not Found", msg),
                        Err(AppError::Parse(msg)) => HttpResponse::error(400, "Bad Request", msg),
                        Err(err) => {
                            HttpResponse::error(500, "Internal Server Error", err.to_string())
                        }
                    }
                })
                .await
                .unwrap_or_else(|e| {
                    HttpResponse::error(500, "Internal Server Error", e.to_string())
                });
            }
            "PUT" => {
                let body = req.body;
                if body.is_empty() {
                    return HttpResponse::error(400, "Bad Request", "Empty sync asset payload");
                }
                if body.len() as u64 > MAX_SYNC_ASSET_BYTES {
                    return HttpResponse::error(
                        413,
                        "Payload Too Large",
                        format!(
                            "Sync asset exceeds {} MiB limit",
                            MAX_SYNC_ASSET_BYTES / (1024 * 1024)
                        ),
                    );
                }
                let len = body.len();
                let mime = sync_asset_mime_for_path(&clean_rel);
                return tokio::task::spawn_blocking(move || {
                    match backend.theater.import_sync_asset(&clean_rel, &body) {
                        Ok(_) => HttpResponse::json(
                            200,
                            "OK",
                            &json!({ "ok": true, "path": clean_rel, "bytes": len, "mime": mime }),
                        ),
                        Err(err) => HttpResponse::error(400, "Bad Request", err.to_string()),
                    }
                })
                .await
                .unwrap_or_else(|e| {
                    HttpResponse::error(500, "Internal Server Error", e.to_string())
                });
            }
            _ => return HttpResponse::error(405, "Method Not Allowed", "Use GET or PUT"),
        }
    }

    if path == "/api/sync/manifest" && req.method == "GET" {
        return tokio::task::spawn_blocking(move || match backend.theater.build_sync_manifest() {
            Ok(manifest) => HttpResponse::json_ok(&manifest),
            Err(err) => HttpResponse::error(500, "Internal Server Error", err.to_string()),
        })
        .await
        .unwrap_or_else(|e| HttpResponse::error(500, "Internal Server Error", e.to_string()));
    }

    if let Some(raw_id) = path.strip_prefix("/api/sync/card/") {
        let Some(card_id) = percent_decode_segment(raw_id) else {
            return HttpResponse::error(400, "Bad Request", "Invalid card id");
        };
        match req.method.as_str() {
            "GET" => {
                return tokio::task::spawn_blocking(move || {
                    match backend.theater.export_sync_card(&card_id) {
                        Ok(card) => HttpResponse::json_ok(&card),
                        Err(AppError::NotFound(msg)) => HttpResponse::error(404, "Not Found", msg),
                        Err(err) => {
                            HttpResponse::error(500, "Internal Server Error", err.to_string())
                        }
                    }
                })
                .await
                .unwrap_or_else(|e| {
                    HttpResponse::error(500, "Internal Server Error", e.to_string())
                });
            }
            "PUT" => {
                let mut card: CharacterCard = match serde_json::from_slice(&req.body) {
                    Ok(c) => c,
                    Err(err) => {
                        return HttpResponse::error(
                            400,
                            "Bad Request",
                            format!("Invalid CharacterCard JSON: {err}"),
                        );
                    }
                };
                if card.id.trim().is_empty() {
                    card.id = card_id.clone();
                }
                return tokio::task::spawn_blocking(move || {
                    match backend.theater.upsert_sync_card(card) {
                        Ok(changed) => HttpResponse::json(
                            200,
                            "OK",
                            &json!({ "ok": true, "id": card_id, "changed": changed }),
                        ),
                        Err(err) => {
                            HttpResponse::error(500, "Internal Server Error", err.to_string())
                        }
                    }
                })
                .await
                .unwrap_or_else(|e| {
                    HttpResponse::error(500, "Internal Server Error", e.to_string())
                });
            }
            _ => return HttpResponse::error(405, "Method Not Allowed", "Use GET or PUT"),
        }
    }

    if let Some(raw_id) = path.strip_prefix("/api/sync/avatar/") {
        let Some(card_id) = percent_decode_segment(raw_id) else {
            return HttpResponse::error(400, "Bad Request", "Invalid card id");
        };
        match req.method.as_str() {
            "GET" => {
                return tokio::task::spawn_blocking(move || {
                    match backend.theater.export_stripped_avatar(&card_id) {
                        Ok(png_bytes) => HttpResponse::png(png_bytes),
                        Err(AppError::NotFound(msg)) => HttpResponse::error(404, "Not Found", msg),
                        Err(err) => {
                            HttpResponse::error(500, "Internal Server Error", err.to_string())
                        }
                    }
                })
                .await
                .unwrap_or_else(|e| {
                    HttpResponse::error(500, "Internal Server Error", e.to_string())
                });
            }
            "PUT" => {
                let body = req.body;
                if body.is_empty() {
                    return HttpResponse::error(400, "Bad Request", "Empty avatar payload");
                }
                let len = body.len();
                return tokio::task::spawn_blocking(move || {
                    match backend.theater.import_sync_avatar(&card_id, &body) {
                        Ok(()) => HttpResponse::json(
                            200,
                            "OK",
                            &json!({ "ok": true, "id": card_id, "bytes": len }),
                        ),
                        Err(err) => HttpResponse::error(400, "Bad Request", err.to_string()),
                    }
                })
                .await
                .unwrap_or_else(|e| {
                    HttpResponse::error(500, "Internal Server Error", e.to_string())
                });
            }
            _ => return HttpResponse::error(405, "Method Not Allowed", "Use GET or PUT"),
        }
    }

    if let Some(rest) = path.strip_prefix("/api/sync/session/") {
        if let Some(raw_id) = rest.strip_suffix("/merge") {
            if req.method != "POST" {
                return HttpResponse::error(405, "Method Not Allowed", "Use POST");
            }
            let Some(session_id) = percent_decode_segment(raw_id) else {
                return HttpResponse::error(400, "Bad Request", "Invalid session id");
            };
            let mut incoming: TheaterSession = match serde_json::from_slice(&req.body) {
                Ok(s) => s,
                Err(err) => {
                    return HttpResponse::error(
                        400,
                        "Bad Request",
                        format!("Invalid TheaterSession JSON: {err}"),
                    );
                }
            };
            if incoming.id.trim().is_empty() {
                incoming.id = session_id;
            }
            return tokio::task::spawn_blocking(move || {
                match backend.theater.merge_and_save_sync_session(incoming) {
                    Ok((merged, preserved_branch)) => HttpResponse::json(
                        200,
                        "OK",
                        &json!({
                            "ok": true,
                            "session": merged,
                            "preservedBranch": preserved_branch,
                        }),
                    ),
                    Err(err) => HttpResponse::error(500, "Internal Server Error", err.to_string()),
                }
            })
            .await
            .unwrap_or_else(|e| HttpResponse::error(500, "Internal Server Error", e.to_string()));
        }

        let Some(session_id) = percent_decode_segment(rest) else {
            return HttpResponse::error(400, "Bad Request", "Invalid session id");
        };
        if req.method != "GET" {
            return HttpResponse::error(405, "Method Not Allowed", "Use GET");
        }
        return tokio::task::spawn_blocking(move || {
            match backend.theater.export_sync_session(&session_id) {
                Ok(session) => HttpResponse::json_ok(&session),
                Err(AppError::NotFound(msg)) => HttpResponse::error(404, "Not Found", msg),
                Err(err) => HttpResponse::error(500, "Internal Server Error", err.to_string()),
            }
        })
        .await
        .unwrap_or_else(|e| HttpResponse::error(500, "Internal Server Error", e.to_string()));
    }

    if path == "/api/sync/bundle/config" {
        match req.method.as_str() {
            "GET" => {
                let requested = parse_include_api_keys_query(query);
                return tokio::task::spawn_blocking(move || {
                    let sync_cfg = backend.theater.load_sync_config().unwrap_or_default();
                    let include_keys = should_export_api_keys(sync_cfg.sync_api_keys, requested);
                    match backend.theater.export_sync_config_bundle(include_keys) {
                        Ok(bundle) => HttpResponse::json_ok(&bundle),
                        Err(err) => {
                            HttpResponse::error(500, "Internal Server Error", err.to_string())
                        }
                    }
                })
                .await
                .unwrap_or_else(|e| {
                    HttpResponse::error(500, "Internal Server Error", e.to_string())
                });
            }
            "POST" => {
                let mut bundle: TheaterSyncConfigBundle = match serde_json::from_slice(&req.body) {
                    Ok(b) => b,
                    Err(err) => {
                        return HttpResponse::error(
                            400,
                            "Bad Request",
                            format!("Invalid TheaterSyncConfigBundle JSON: {err}"),
                        );
                    }
                };
                let sync_cfg = backend.theater.load_sync_config().unwrap_or_default();
                if !sync_cfg.sync_api_keys {
                    bundle.provider_configs = None;
                }
                let imported_runtime_cfg = bundle
                    .provider_configs
                    .as_ref()
                    .is_some_and(|providers| !providers.is_empty())
                    || bundle.runtime_routes.is_some();
                return match backend.theater.import_sync_config_bundle_async(bundle).await {
                    Ok(changed) => {
                        if imported_runtime_cfg {
                            backend.reload_runtime_config();
                        }
                        HttpResponse::json(200, "OK", &json!({ "ok": true, "changed": changed }))
                    }
                    Err(err) => HttpResponse::error(500, "Internal Server Error", err.to_string()),
                };
            }
            _ => return HttpResponse::error(405, "Method Not Allowed", "Use GET or POST"),
        }
    }

    HttpResponse::error(404, "Not Found", format!("Unknown sync route: {path}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempRoot {
        path: PathBuf,
    }

    impl TempRoot {
        fn new(label: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(1);
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "elaina_sync_server_test_{}_{}_{}",
                label,
                std::process::id(),
                n
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("Data").join("Theater")).unwrap();
            std::fs::create_dir_all(dir.join("Config")).unwrap();
            Self { path: dir }
        }
    }

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn constant_time_token_verification_and_pairing_uri_work() {
        assert!(constant_time_eq(b"secret-123", b"secret-123"));
        assert!(!constant_time_eq(b"secret-123", b"secret-124"));
        assert!(!constant_time_eq(b"secret", b"secret-longer"));
        assert!(verify_bearer_token(Some("Bearer abc123"), "abc123"));
        assert!(verify_bearer_token(Some("bearer abc123"), "abc123"));
        assert!(!verify_bearer_token(Some("Bearer wrong"), "abc123"));
        assert!(!verify_bearer_token(None, "abc123"));
        assert!(!verify_bearer_token(Some("Bearer "), ""));

        let uri = build_pairing_uri("http://192.168.1.50:17865", "tok+1/2");
        assert_eq!(
            uri,
            "elaina-sync://pair?url=http%3A%2F%2F192.168.1.50%3A17865&token=tok%2B1%2F2"
        );
    }

    #[tokio::test]
    async fn lan_sync_server_rejects_unauthorized_and_merges_diverging_branches() {
        let root_a = TempRoot::new("server_a");
        let root_b = TempRoot::new("client_b");

        let manager_a = Arc::new(TheaterManager::new(&root_a.path));
        let manager_b = Arc::new(TheaterManager::new(&root_b.path));

        // Seed shared card + diverging offline branches on the same session ID.
        let card: CharacterCard = serde_json::from_value(json!({
            "id": "card_sync_test",
            "name": "Sync Heroine"
        }))
        .unwrap();
        manager_a.upsert_sync_card(card.clone()).unwrap();
        manager_b.upsert_sync_card(card).unwrap();

        let make_node = |id: &str, parent_id: Option<&str>, turn_id: &str, text: &str, ts: &str| {
            json!({
                "id": id,
                "parentId": parent_id,
                "stageTurn": {
                    "id": turn_id,
                    "role": "assistant",
                    "rawOutput": text,
                    "createdAt": ts
                },
                "createdAt": ts
            })
        };

        let root_node = make_node(
            "node_root",
            None,
            "turn_root",
            "Opening scene",
            "2026-12-26T09:55:00Z",
        );
        let node_a = make_node(
            "node_pc_branch",
            Some("node_root"),
            "turn_pc",
            "PC branch reply",
            "2026-12-26T10:00:00Z",
        );
        let node_b = make_node(
            "node_android_branch",
            Some("node_root"),
            "turn_android",
            "Android offline branch reply",
            "2026-12-26T10:05:00Z",
        );

        let session_a: TheaterSession = serde_json::from_value(json!({
            "id": "sess_diverge_1",
            "title": "Diverging Story",
            "cardId": "card_sync_test",
            "memoryScope": "isolated",
            "storyNodes": [root_node.clone(), node_a],
            "activeLeafId": "node_pc_branch",
            "updatedAt": "2026-12-26T10:00:00Z"
        }))
        .unwrap();

        let session_b: TheaterSession = serde_json::from_value(json!({
            "id": "sess_diverge_1",
            "title": "Diverging Story",
            "cardId": "card_sync_test",
            "memoryScope": "isolated",
            "storyNodes": [root_node, node_b],
            "activeLeafId": "node_android_branch",
            "updatedAt": "2026-12-26T10:05:00Z"
        }))
        .unwrap();

        let _ = manager_a.merge_and_save_sync_session(session_a).unwrap();
        let _ = manager_b.merge_and_save_sync_session(session_b).unwrap();

        let server = LanSyncServerManager::new();
        let token = "test-pairing-token-999".to_string();
        let status = server
            .start_with_backend(
                SocketAddr::from(([127, 0, 0, 1], 0)),
                token.clone(),
                SyncBackend::for_test_theater(Arc::clone(&manager_a), None, None),
            )
            .await
            .expect("server should bind ephemeral localhost port");
        assert!(status.running);
        let base_url = format!("http://127.0.0.1:{}", status.port);

        // Unauthorized request must fail with 401.
        let client = reqwest::Client::new();
        let unauth = client
            .get(format!("{base_url}/api/sync/ping"))
            .send()
            .await
            .unwrap();
        assert_eq!(unauth.status(), reqwest::StatusCode::UNAUTHORIZED);

        // OPTIONS preflight must succeed without auth.
        let preflight = client
            .request(reqwest::Method::OPTIONS, format!("{base_url}/api/sync/ping"))
            .send()
            .await
            .unwrap();
        assert_eq!(preflight.status(), reqwest::StatusCode::NO_CONTENT);

        // Full bidirectional LAN sync from B -> A.
        let report = manager_b
            .sync_with_lan_peer(&base_url, &token, false, false)
            .await
            .expect("sync_with_lan_peer should succeed");
        assert!(report.ok, "sync report should succeed: {report:?}");
        assert!(
            report.preserved_branches >= 1,
            "diverging offline branches must be preserved: {report:?}"
        );

        let merged_a = manager_a
            .export_sync_session("sess_diverge_1")
            .expect("session on A");
        let merged_b = manager_b
            .export_sync_session("sess_diverge_1")
            .expect("session on B");

        for (label, sess) in [("A", merged_a), ("B", merged_b)] {
            let ids: Vec<&str> = sess.story_nodes.iter().map(|n| n.id.as_str()).collect();
            assert!(
                ids.contains(&"node_root")
                    && ids.contains(&"node_pc_branch")
                    && ids.contains(&"node_android_branch"),
                "peer {label} missing expected story nodes: {ids:?}"
            );
        }

        server.stop();
        assert!(!server.is_running());
    }

    #[test]
    fn include_api_keys_query_parsing_requires_server_opt_in_and_client_true() {
        assert_eq!(parse_include_api_keys_query(Some("include_api_keys=true")), Some(true));
        assert_eq!(parse_include_api_keys_query(Some("include_api_keys=false")), Some(false));
        assert_eq!(parse_include_api_keys_query(Some("includeApiKeys=true")), Some(true));
        assert_eq!(parse_include_api_keys_query(Some("includeApiKeys=false")), Some(false));
        assert_eq!(parse_include_api_keys_query(Some("foo=bar")), None);
        assert_eq!(parse_include_api_keys_query(None), None);

        assert!(should_export_api_keys(true, Some(true)));
        assert!(!should_export_api_keys(true, Some(false)));
        assert!(!should_export_api_keys(true, None));
        assert!(!should_export_api_keys(false, Some(true)));
        assert!(!should_export_api_keys(false, Some(false)));
        assert!(!should_export_api_keys(false, None));
    }

    #[tokio::test]
    async fn sync_server_gates_api_keys_and_enforces_pre_body_auth_and_chunk_line_cap() {
        let root = TempRoot::new("auth_and_keys");
        // Seed minimal runtime config with a provider API key so export_sync_config_bundle(true) returns Some.
        elaina_core::infra::loader::config::load_or_create_runtime_config(&root.path.join("Config"))
            .unwrap();
        let manager = Arc::new(TheaterManager::new(&root.path));

        let server = LanSyncServerManager::new();
        let token = "tok-security-check".to_string();
        let status = server
            .start_with_backend(
                SocketAddr::from(([127, 0, 0, 1], 0)),
                token.clone(),
                SyncBackend::for_test_theater(Arc::clone(&manager), None, None),
            )
            .await
            .expect("server should bind");
        let base_url = format!("http://127.0.0.1:{}", status.port);
        let client = reqwest::Client::new();

        // 1. Server opt-in disabled (default): even ?include_api_keys=true must NOT export providerConfigs.
        let b1: Value = client
            .get(format!("{base_url}/api/sync/bundle/config?include_api_keys=true"))
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(b1.get("providerConfigs").is_none());

        // 2. Enable server sync_api_keys = true:
        manager
            .save_sync_config(serde_json::from_value(json!({ "syncApiKeys": true })).unwrap())
            .unwrap();

        // 2a. Client sends include_api_keys=false -> must NOT export providerConfigs.
        let b2: Value = client
            .get(format!("{base_url}/api/sync/bundle/config?include_api_keys=false"))
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(b2.get("providerConfigs").is_none());

        // 2b. Client omits query param -> must NOT export providerConfigs.
        let b3: Value = client
            .get(format!("{base_url}/api/sync/bundle/config"))
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(b3.get("providerConfigs").is_none());

        // 2c. Client sends include_api_keys=true -> exports providerConfigs.
        let b4: Value = client
            .get(format!("{base_url}/api/sync/bundle/config?include_api_keys=true"))
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(b4.get("providerConfigs").is_some());

        // 2d. Client sends includeApiKeys=true -> also exports providerConfigs.
        let b5: Value = client
            .get(format!("{base_url}/api/sync/bundle/config?includeApiKeys=true"))
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(b5.get("providerConfigs").is_some());

        // 3. Unauthenticated request with Expect: 100-continue + huge Content-Length MUST return 401
        // immediately without sending `100 Continue` or reading body.
        {
            let mut stream = TcpStream::connect(format!("127.0.0.1:{}", status.port))
                .await
                .unwrap();
            let raw_req = "PUT /api/sync/card/test HTTP/1.1\r\nHost: 127.0.0.1\r\nExpect: 100-continue\r\nContent-Length: 10485760\r\n\r\n";
            stream.write_all(raw_req.as_bytes()).await.unwrap();
            let mut resp_buf = Vec::new();
            tokio::time::timeout(Duration::from_secs(3), stream.read_to_end(&mut resp_buf))
                .await
                .expect("unauthenticated request must not block waiting for body")
                .unwrap();
            let resp_str = String::from_utf8_lossy(&resp_buf);
            assert!(
                !resp_str.contains("100 Continue"),
                "must NOT send 100 Continue before Bearer verification: {resp_str}"
            );
            assert!(
                resp_str.starts_with("HTTP/1.1 401"),
                "expected 401 Unauthorized, got: {resp_str}"
            );
        }

        // 4. Oversized chunk-size header line (> 1 KiB without \r\n) MUST return 400 Bad Request
        // unconditionally even when out.len() == 0.
        {
            let mut stream = TcpStream::connect(format!("127.0.0.1:{}", status.port))
                .await
                .unwrap();
            let oversized_line = "a".repeat(MAX_SYNC_CHUNK_LINE_BYTES + 64);
            let raw_req = format!(
                "POST /api/sync/bundle/config HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nTransfer-Encoding: chunked\r\n\r\n{oversized_line}"
            );
            stream.write_all(raw_req.as_bytes()).await.unwrap();
            let mut resp_buf = Vec::new();
            tokio::time::timeout(Duration::from_secs(3), stream.read_to_end(&mut resp_buf))
                .await
                .expect("oversized chunk line must be rejected promptly")
                .unwrap();
            let resp_str = String::from_utf8_lossy(&resp_buf);
            assert!(
                resp_str.starts_with("HTTP/1.1 400"),
                "expected 400 Bad Request for >1 KiB chunk line, got: {resp_str}"
            );
        }

        server.stop();
    }

    #[tokio::test]
    async fn post_config_bundle_drops_provider_configs_unless_sync_api_keys_enabled_and_reloads_runtime_config()
    {
        let root = TempRoot::new("post_bundle_auth");
        let cfg_dir = root.path.join("Config");
        let initial_cfg =
            elaina_core::infra::loader::config::load_or_create_runtime_config(&cfg_dir).unwrap();
        let runtime_config = Arc::new(RwLock::new(initial_cfg));
        let manager = Arc::new(TheaterManager::new(&root.path));

        let server = LanSyncServerManager::new();
        let token = "tok-post-config-guard".to_string();
        let status = server
            .start_with_backend(
                SocketAddr::from(([127, 0, 0, 1], 0)),
                token.clone(),
                SyncBackend::for_test_theater(
                    Arc::clone(&manager),
                    Some(Arc::clone(&runtime_config)),
                    Some(cfg_dir.clone()),
                ),
            )
            .await
            .expect("server should bind");
        let base_url = format!("http://127.0.0.1:{}", status.port);
        let client = reqwest::Client::new();

        // 1. Server sync_api_keys == false (default): POST with providerConfigs must drop them.
        let blocked_bundle = json!({
            "presets": [],
            "worldbooks": [],
            "globalRegexScripts": [],
            "personas": [],
            "providerConfigs": {
                "synced_test_provider": {
                    "base_url": "https://example.invalid/v1",
                    "api_key": "sk-should-be-dropped"
                }
            }
        });
        let resp_blocked: Value = client
            .post(format!("{base_url}/api/sync/bundle/config"))
            .header("Authorization", format!("Bearer {token}"))
            .json(&blocked_bundle)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(resp_blocked["ok"], json!(true));
        assert_eq!(resp_blocked["changed"], json!(false));

        let disk_after_blocked = load_runtime_config(&cfg_dir).unwrap();
        assert!(
            !disk_after_blocked.providers.contains_key("synced_test_provider"),
            "providerConfigs must NOT be written to disk when sync_api_keys == false"
        );
        assert!(
            !runtime_config
                .read()
                .unwrap()
                .providers
                .contains_key("synced_test_provider"),
            "in-memory RuntimeConfig must NOT contain dropped provider"
        );

        // 2. Enable sync_api_keys == true: POST imports providerConfigs and reloads in-memory RuntimeConfig.
        manager
            .save_sync_config(serde_json::from_value(json!({ "syncApiKeys": true })).unwrap())
            .unwrap();

        let allowed_bundle = json!({
            "presets": [],
            "worldbooks": [],
            "globalRegexScripts": [],
            "personas": [],
            "providerConfigs": {
                "synced_test_provider": {
                    "base_url": "https://example.invalid/v1",
                    "api_key": "sk-should-be-imported"
                }
            }
        });
        let resp_allowed: Value = client
            .post(format!("{base_url}/api/sync/bundle/config"))
            .header("Authorization", format!("Bearer {token}"))
            .json(&allowed_bundle)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(resp_allowed["ok"], json!(true));
        assert_eq!(resp_allowed["changed"], json!(true));

        let disk_after_allowed = load_runtime_config(&cfg_dir).unwrap();
        assert_eq!(
            disk_after_allowed
                .providers
                .get("synced_test_provider")
                .map(|p| p.api_key.as_str()),
            Some("sk-should-be-imported")
        );
        assert_eq!(
            runtime_config
                .read()
                .unwrap()
                .providers
                .get("synced_test_provider")
                .map(|p| p.api_key.as_str()),
            Some("sk-should-be-imported"),
            "in-memory RuntimeConfig must reload after providerConfigs import"
        );

        server.stop();
    }

    #[tokio::test]
    async fn sync_server_remote_tts_endpoints_and_binary_assets_enforce_auth_validation_and_roundtrip()
    {
        use elaina_core::infra::database::sqlite_memory::SqliteMemoryRepository;
        use elaina_core::infra::database::MemoryRepo;
        use elaina_core::infra::vfs::{LocalFsBackend, VfsMount};
        use elaina_core::interface::bus::EventBus;
        use elaina_core::interface::{
            AppObject, CommandHandler, CommandResult, ObjectMetadata, ObjectType,
        };
        use std::future::Future;
        use std::pin::Pin;

        struct MockTtsObject {
            meta: ObjectMetadata,
            wav_path: PathBuf,
        }

        impl AppObject for MockTtsObject {
            fn metadata(&self) -> &ObjectMetadata {
                &self.meta
            }
            fn as_command_handler(&self) -> Option<&dyn CommandHandler> {
                Some(self)
            }
        }

        impl CommandHandler for MockTtsObject {
            fn handle_command<'a>(
                &'a self,
                command: AppCommand,
            ) -> Pin<Box<dyn Future<Output = elaina_core::Result<CommandResult>> + Send + 'a>> {
                let wav_path = self.wav_path.clone();
                Box::pin(async move {
                    let text = command
                        .payload
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if text == "..." {
                        return Ok(CommandResult::finished(&command, json!({ "wav_path": "" })));
                    }
                    Ok(CommandResult::finished(
                        &command,
                        json!({ "wav_path": wav_path.to_string_lossy().to_string() }),
                    ))
                })
            }
        }

        let root = TempRoot::new("remote_tts_and_assets");
        let cfg_dir = root.path.join("Config");
        let cfg =
            elaina_core::infra::loader::config::load_or_create_runtime_config(&cfg_dir).unwrap();
        let vfs = Arc::new(VfsMount::new());
        vfs.mount("/sys", Arc::new(LocalFsBackend::new(cfg_dir.clone())));
        vfs.mount(
            "/shared",
            Arc::new(LocalFsBackend::new(root.path.join("Data"))),
        );
        let repo: Arc<dyn MemoryRepo> = Arc::new(
            SqliteMemoryRepository::open(&root.path.join("Data").join("test_sync_tts.sqlite"))
                .unwrap(),
        );
        let runtime = Arc::new(AppRuntime::new_with_root(
            cfg,
            repo,
            EventBus::detached(64),
            vfs,
            &root.path,
        ));

        let sample_wav_path = root.path.join("Data").join("mock_tts_out.wav");
        let sample_wav_bytes: Vec<u8> = b"RIFF\x24\x00\x00\x00WAVEfmt mock-pcm-audio".to_vec();
        std::fs::write(&sample_wav_path, &sample_wav_bytes).unwrap();
        runtime
            .registry
            .register_object(Arc::new(MockTtsObject {
                meta: ObjectMetadata::new("service.tts", ObjectType::Service, "Mock TTS"),
                wav_path: sample_wav_path,
            }))
            .unwrap();

        let server = LanSyncServerManager::new();
        let token = "tok-remote-tts-check".to_string();
        let status = server
            .start_with_backend(
                SocketAddr::from(([127, 0, 0, 1], 0)),
                token.clone(),
                SyncBackend {
                    theater: runtime.theater(),
                    runtime_config: Some(Arc::clone(&runtime.config)),
                    runtime: Some(Arc::clone(&runtime)),
                    config_dir: Some(cfg_dir.clone()),
                    tts_semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_REMOTE_TTS)),
                },
            )
            .await
            .expect("server should bind");
        let base_url = format!("http://127.0.0.1:{}", status.port);
        let client = reqwest::Client::new();

        // 1. GET /api/sync/ping advertises capabilities.remoteTts == true.
        let ping: Value = client
            .get(format!("{base_url}/api/sync/ping"))
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(ping["ok"], json!(true));
        assert_eq!(ping["capabilities"]["remoteTts"], json!(true));
        assert_eq!(ping["capabilities"]["assets"], json!(true));

        // 2. GET /api/sync/tts/voices enforces Bearer auth and returns canonical voices schema.
        let unauth_voices = client
            .get(format!("{base_url}/api/sync/tts/voices"))
            .send()
            .await
            .unwrap();
        assert_eq!(unauth_voices.status(), reqwest::StatusCode::UNAUTHORIZED);

        let voices: Value = client
            .get(format!("{base_url}/api/sync/tts/voices"))
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(voices.get("indexTts25").is_some());
        assert!(voices.get("curatedPresets").is_some() || voices.get("voices").is_some());

        // 3. POST /api/sync/tts/synthesize enforces auth, text bounds, and ref_audio_path safety.
        let unauth_synth = client
            .post(format!("{base_url}/api/sync/tts/synthesize"))
            .json(&json!({ "text": "你好" }))
            .send()
            .await
            .unwrap();
        assert_eq!(unauth_synth.status(), reqwest::StatusCode::UNAUTHORIZED);

        let empty_text = client
            .post(format!("{base_url}/api/sync/tts/synthesize"))
            .header("Authorization", format!("Bearer {token}"))
            .json(&json!({ "text": "   " }))
            .send()
            .await
            .unwrap();
        assert_eq!(empty_text.status(), reqwest::StatusCode::BAD_REQUEST);

        let overlong_text = client
            .post(format!("{base_url}/api/sync/tts/synthesize"))
            .header("Authorization", format!("Bearer {token}"))
            .json(&json!({ "text": "啊".repeat(2001) }))
            .send()
            .await
            .unwrap();
        assert_eq!(overlong_text.status(), reqwest::StatusCode::BAD_REQUEST);

        let traversal_ref = client
            .post(format!("{base_url}/api/sync/tts/synthesize"))
            .header("Authorization", format!("Bearer {token}"))
            .json(&json!({ "text": "测试", "ref_audio_path": "../Config/setting.yaml" }))
            .send()
            .await
            .unwrap();
        assert_eq!(traversal_ref.status(), reqwest::StatusCode::BAD_REQUEST);

        let external_abs_ref = client
            .post(format!("{base_url}/api/sync/tts/synthesize"))
            .header("Authorization", format!("Bearer {token}"))
            .json(&json!({ "text": "测试", "ref_audio_path": "C:\\Windows\\System32\\drivers\\etc\\hosts" }))
            .send()
            .await
            .unwrap();
        assert_eq!(external_abs_ref.status(), reqwest::StatusCode::BAD_REQUEST);

        // 4. Valid POST /api/sync/tts/synthesize returns 200 audio/wav bytes, and un-speakable returns 204.
        let ok_synth = client
            .post(format!("{base_url}/api/sync/tts/synthesize"))
            .header("Authorization", format!("Bearer {token}"))
            .json(&json!({ "text": "红茶还热着呢。", "mood": "gentle", "speed": 1.0 }))
            .send()
            .await
            .unwrap();
        assert_eq!(ok_synth.status(), reqwest::StatusCode::OK);
        assert_eq!(
            ok_synth
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok()),
            Some("audio/wav")
        );
        assert_eq!(ok_synth.bytes().await.unwrap().as_ref(), sample_wav_bytes.as_slice());

        let skipped_synth = client
            .post(format!("{base_url}/api/sync/tts/synthesize"))
            .header("Authorization", format!("Bearer {token}"))
            .json(&json!({ "text": "..." }))
            .send()
            .await
            .unwrap();
        assert_eq!(skipped_synth.status(), reqwest::StatusCode::NO_CONTENT);

        // 5. GET/PUT /api/sync/asset rejects traversal and roundtrips valid gallery PNG.
        let bad_asset = client
            .get(format!(
                "{base_url}/api/sync/asset?path=..%2FConfig%2Fsetting.yaml"
            ))
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .unwrap();
        assert_eq!(bad_asset.status(), reqwest::StatusCode::BAD_REQUEST);

        let png_bytes = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4];
        let asset_q = "Data%2FTheater%2Fgallery%2Fcard_1%2Fsample.png";
        let put_asset = client
            .put(format!("{base_url}/api/sync/asset?path={asset_q}"))
            .header("Authorization", format!("Bearer {token}"))
            .header("Content-Type", "image/png")
            .body(png_bytes.clone())
            .send()
            .await
            .unwrap();
        assert_eq!(put_asset.status(), reqwest::StatusCode::OK);

        let get_asset = client
            .get(format!("{base_url}/api/sync/asset?path={asset_q}"))
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .unwrap();
        assert_eq!(get_asset.status(), reqwest::StatusCode::OK);
        assert_eq!(get_asset.bytes().await.unwrap().as_ref(), png_bytes.as_slice());

        server.stop();
    }
}
