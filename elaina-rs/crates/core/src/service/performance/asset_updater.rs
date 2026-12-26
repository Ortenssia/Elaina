//! Native Card / Worldbook / Preset Auto-Updater, Diff Preview & Rollback Engine.
//!
//! Supports 4 native update sources:
//! - `ManifestJson`: Elaina / generic bundle JSON declaring card + worldbooks + preset + regex scripts
//! - `GithubRelease`: `owner/repo` Releases API (with optional mirror prefix & filename filter)
//! - `DirectUrl`: single-file HTTP(S) URL with `ETag` / `Last-Modified` / SHA-256 change detection
//! - `LocalPath`: local file or watched sync folder (mtime / SHA-256 change detection)
//!
//! Security & data-safety invariants:
//! - Remote fetches validate every redirect hop's resolved IP addresses (rejecting `file://`,
//!   loopback, link-local, RFC1918/ULA private ranges, and unspecified addresses).
//! - All upgrades are strictly **in-place** (preserving local `card.id` / `wb.id` / `preset.id`,
//!   existing sessions, branch trees, memory tables, MVU snapshots, voice bindings, and optional
//!   user preset block toggles) and write a timestamped JSON backup before mutating.

use std::collections::{BTreeMap, HashMap};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use chrono::Utc;
use regex::Regex;
use reqwest::header::{ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED, LOCATION, USER_AGENT};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::domain::stage::{CharacterCard, TheaterPreset, Worldbook};
use crate::service::performance::preset_importer::{
    extract_embedded_github_manifest_url, extract_preset_source_update_url,
    extract_preset_version, extract_version_from_name,
};
use crate::{AppError, Result};

pub const MAX_REMOTE_CARD_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_REMOTE_JSON_BYTES: usize = 32 * 1024 * 1024;
const REMOTE_TIMEOUT_SECS: u64 = 15;
const MAX_REDIRECT_HOPS: usize = 5;
const MAX_BACKUPS_PER_ASSET: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    Card,
    Worldbook,
    Preset,
    Bundle,
}

impl AssetKind {
    pub fn dir_slug(self) -> &'static str {
        match self {
            Self::Card => "card",
            Self::Worldbook => "worldbook",
            Self::Preset => "preset",
            Self::Bundle => "bundle",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateSourceKind {
    ManifestJson,
    GithubRelease,
    DirectUrl,
    LocalPath,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresetMergePolicy {
    /// Keep user's enabled/disabled toggle states on matching prompt identifiers, plus sampling & role-merge settings.
    #[default]
    PreserveUserToggles,
    /// Replace all prompt blocks and sampling defaults from the incoming preset while keeping local `preset.id`.
    ReplaceAll,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterAssetSubscription {
    pub id: String,
    pub name: String,
    pub asset_kind: AssetKind,
    /// Local pinned target ID (`card.id`, `worldbook.id`, or `preset.id`; primary card ID for `Bundle`).
    pub target_id: String,
    #[serde(default)]
    pub linked_worldbook_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_preset_id: Option<String>,
    pub source_kind: UpdateSourceKind,
    /// Manifest URL, `owner/repo` (for GithubRelease), direct file URL, or local file/directory path.
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror_prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_pattern: Option<String>,
    #[serde(default)]
    pub installed_version: String,
    #[serde(default)]
    pub installed_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_modified: Option<String>,
    #[serde(default)]
    pub preset_merge_policy: PresetMergePolicy,
    #[serde(default = "default_true")]
    pub auto_check: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_checked_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_updated_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_changelog: Option<String>,
    #[serde(default)]
    pub has_update: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestAssetEntry {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetBundleManifest {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default, deserialize_with = "deserialize_changelog_lenient")]
    pub changelog: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<ManifestAssetEntry>,
    #[serde(default)]
    pub worldbooks: Vec<ManifestAssetEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<ManifestAssetEntry>,
    #[serde(default)]
    pub regex_scripts: Vec<ManifestAssetEntry>,
    /// Shorthand single-file manifest (`{ "version": "...", "url": "..." }`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Relative or direct filename shorthand (e.g. `Hemini` manifest `{ "version": "...", "file": "Hemini-1.1.6.json" }`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

fn deserialize_changelog_lenient<'de, D>(deserializer: D) -> std::result::Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<Value>::deserialize(deserializer)?;
    let Some(val) = val else {
        return Ok(String::new());
    };
    match val {
        Value::String(s) => Ok(s),
        Value::Array(items) => {
            let lines: Vec<String> = items
                .into_iter()
                .filter_map(|item| match item {
                    Value::String(s) => {
                        let t = s.trim();
                        (!t.is_empty()).then(|| t.to_string())
                    }
                    Value::Number(n) => Some(n.to_string()),
                    Value::Bool(b) => Some(b.to_string()),
                    _ => None,
                })
                .collect();
            Ok(lines.join("\n"))
        }
        Value::Null => Ok(String::new()),
        other => Ok(other.to_string()),
    }
}

/// Resolve an asset entry's `url` or relative `file` against the manifest URL's directory.
pub fn resolve_manifest_asset_url(
    manifest_url: &str,
    url: Option<&str>,
    file: Option<&str>,
) -> Option<String> {
    let candidate = url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| file.map(str::trim).filter(|s| !s.is_empty()))?;
    if candidate.starts_with("http://") || candidate.starts_with("https://") {
        return Some(candidate.to_string());
    }
    if let Ok(base) = reqwest::Url::parse(manifest_url.trim()) {
        if let Ok(joined) = base.join(candidate) {
            return Some(joined.to_string());
        }
    }
    // Fallback for local filesystem manifest paths
    let p = Path::new(candidate);
    if p.is_absolute() {
        Some(p.to_string_lossy().to_string())
    } else {
        let base_dir = Path::new(manifest_url.trim())
            .parent()
            .unwrap_or_else(|| Path::new("."));
        Some(base_dir.join(p).to_string_lossy().to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscoveryKind {
    Direct,
    Reference,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredUpdateSource {
    pub asset_kind: AssetKind,
    pub target_id: String,
    pub target_name: String,
    pub current_version: String,
    pub discovery_kind: DiscoveryKind,
    pub source_type: UpdateSourceKind,
    pub source_url: String,
    pub label: String,
    pub already_subscribed: bool,
}

fn default_schema_version() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleUpdatePreviewItem {
    pub kind: AssetKind,
    pub name: String,
    pub source_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetUpdateCheckResult {
    pub subscription_id: String,
    pub name: String,
    pub asset_kind: AssetKind,
    pub has_update: bool,
    pub current_version: String,
    pub latest_version: String,
    pub changelog: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_modified: Option<String>,
    #[serde(default)]
    pub summary_lines: Vec<String>,
    #[serde(default)]
    pub bundle_items: Vec<BundleUpdatePreviewItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetBackupEntry {
    pub backup_id: String,
    pub asset_kind: AssetKind,
    pub target_id: String,
    pub label: String,
    pub version: String,
    pub created_at: String,
    pub file_name: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AssetBackupEnvelope {
    pub backup_id: String,
    pub asset_kind: AssetKind,
    pub target_id: String,
    pub label: String,
    pub version: String,
    pub created_at: String,
    pub payload: Value,
}

#[derive(Debug, Clone)]
pub struct FetchedPayload {
    pub not_modified: bool,
    pub bytes: Vec<u8>,
    pub sha256: String,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubAssetPick {
    pub tag: String,
    pub changelog: String,
    pub items: Vec<(AssetKind, String, String)>,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

/// Apply optional mirror prefix (e.g. `https://ghfast.top/`) cleanly onto GitHub URLs.
pub fn apply_mirror_prefix(raw_url: &str, mirror_prefix: Option<&str>) -> String {
    let url = raw_url.trim();
    let Some(prefix) = mirror_prefix.map(str::trim).filter(|s| !s.is_empty()) else {
        return url.to_string();
    };
    if url.starts_with(prefix) {
        return url.to_string();
    }
    if prefix.ends_with('/') {
        format!("{prefix}{url}")
    } else {
        format!("{prefix}/{url}")
    }
}

pub fn parse_asset_manifest_json(raw_json: &str) -> Result<AssetBundleManifest> {
    let manifest: AssetBundleManifest = serde_json::from_str(raw_json)
        .map_err(|e| AppError::Parse(format!("更新清单 Manifest JSON 解析失败: {e}")))?;
    let entry_has_ref = |e: &ManifestAssetEntry| {
        !e.url.trim().is_empty()
            || e.file.as_deref().is_some_and(|f| !f.trim().is_empty())
    };
    let has_any_asset = manifest.card.as_ref().is_some_and(entry_has_ref)
        || manifest.worldbooks.iter().any(entry_has_ref)
        || manifest.preset.as_ref().is_some_and(entry_has_ref)
        || manifest.regex_scripts.iter().any(entry_has_ref)
        || manifest
            .url
            .as_deref()
            .is_some_and(|u| !u.trim().is_empty())
        || manifest
            .file
            .as_deref()
            .is_some_and(|f| !f.trim().is_empty());
    if !has_any_asset {
        return Err(AppError::Parse(
            "更新清单 Manifest 未声明任何 card / worldbooks / preset / url / file 资产".into(),
        ));
    }
    Ok(manifest)
}

/// Parse GitHub Release API JSON (`/repos/{owner}/{repo}/releases/latest`) into matched assets.
pub fn parse_github_release_assets(
    release_json: &Value,
    asset_kind: AssetKind,
    asset_pattern: Option<&str>,
) -> Result<GithubAssetPick> {
    let tag = release_json
        .get("tag_name")
        .or_else(|| release_json.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::Parse("GitHub Release 缺少 tag_name 字段".into()))?
        .to_string();
    let changelog = release_json
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .chars()
        .take(1500)
        .collect::<String>();
    let assets = release_json
        .get("assets")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let pat_lower = asset_pattern
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);

    let mut items: Vec<(AssetKind, String, String)> = Vec::new();
    for asset in assets {
        let name = asset
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let url = asset
            .get("browser_download_url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if name.is_empty() || url.is_empty() {
            continue;
        }
        let lower = name.to_lowercase();
        if let Some(pat) = &pat_lower {
            if !lower.contains(pat.as_str()) {
                continue;
            }
        }
        let inferred = if lower.ends_with(".charx") || lower.ends_with(".png") {
            Some(AssetKind::Card)
        } else if lower.ends_with(".json") {
            if lower.contains("manifest") || lower.contains("update") {
                None
            } else if lower.contains("preset") || lower.contains("预设") {
                Some(AssetKind::Preset)
            } else if lower.contains("world")
                || lower.contains("lore")
                || lower.contains("世界书")
                || lower.contains("gvu")
            {
                Some(AssetKind::Worldbook)
            } else if asset_kind != AssetKind::Bundle {
                Some(asset_kind)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(kind) = inferred {
            if asset_kind == AssetKind::Bundle || kind == asset_kind {
                items.push((kind, name.to_string(), url.to_string()));
            }
        }
    }
    Ok(GithubAssetPick {
        tag,
        changelog,
        items,
    })
}

fn is_forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, _, _] = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_documentation()
                || a == 0
                || a >= 240
                || (a == 100 && (64..=127).contains(&b))
                || (a == 198 && (b == 18 || b == 19))
                || (a == 192 && b == 0)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_forbidden_ip(IpAddr::V4(v4));
            }
            let s = v6.segments();
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || (s[0] & 0xe000) != 0x2000
                || (s[0] == 0x2001 && s[1] < 0x0200)
                || (s[0] == 0x2001 && s[1] == 0x0db8)
                || s[0] == 0x2002
        }
    }
}

/// Pure syntactic + host guard rejecting non-HTTP(S) schemes and obvious local/private hosts.
pub fn validate_public_http_url(raw_url: &str) -> Result<reqwest::Url> {
    let parsed = reqwest::Url::parse(raw_url.trim())
        .map_err(|e| AppError::Parse(format!("更新地址 URL 无效: {e}")))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(AppError::PermissionDenied(format!(
                "安全拦截：不允许的更新协议 '{other}://'（仅支持 http/https）"
            )));
        }
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| AppError::Parse("更新地址缺少主机名".into()))?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host.is_empty()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
    {
        return Err(AppError::PermissionDenied(format!(
            "安全拦截：禁止访问本地/内网主机 '{host}'"
        )));
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        if is_forbidden_ip(ip) {
            return Err(AppError::PermissionDenied(format!(
                "安全拦截：禁止访问回环或私网 IP '{ip}'"
            )));
        }
    }
    Ok(parsed)
}

async fn resolve_and_validate_host_addrs(
    url: &reqwest::Url,
) -> Result<(String, Vec<std::net::SocketAddr>)> {
    let raw_host = url
        .host_str()
        .ok_or_else(|| AppError::Parse("更新地址缺少主机名".into()))?;
    let host = raw_host.trim_start_matches('[').trim_end_matches(']');
    let port = url.port_or_known_default().unwrap_or(443);
    if let Ok(ip) = host.parse::<IpAddr>() {
        if is_forbidden_ip(ip) {
            return Err(AppError::PermissionDenied(format!(
                "安全拦截：禁止访问回环或私网 IP '{ip}'"
            )));
        }
        return Ok((host.to_string(), vec![std::net::SocketAddr::new(ip, port)]));
    }
    let addrs: Vec<std::net::SocketAddr> = tokio::time::timeout(
        Duration::from_secs(10),
        tokio::net::lookup_host((host, port)),
    )
    .await
    .map_err(|_| AppError::Other(format!("DNS 解析更新主机 '{host}' 超时")))?
    .map_err(|e| AppError::Other(format!("DNS 解析更新主机 '{host}' 失败: {e}")))?
    .collect();
    if addrs.is_empty() {
        return Err(AppError::Other(format!("DNS 未返回主机 '{host}' 的有效地址")));
    }
    for addr in &addrs {
        if is_forbidden_ip(addr.ip()) {
            return Err(AppError::PermissionDenied(format!(
                "安全拦截：域名 '{host}' 解析到了内网/回环地址 {}",
                addr.ip()
            )));
        }
    }
    Ok((host.to_string(), addrs))
}

fn build_pinned_hop_client(
    host: &str,
    addrs: &[std::net::SocketAddr],
) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(REMOTE_TIMEOUT_SECS))
        .redirect(reqwest::redirect::Policy::none())
        .resolve_to_addrs(host, addrs)
        .build()
        .map_err(|e| AppError::Other(format!("构建更新 HTTP 客户端失败: {e}")))
}

/// SSRF-hardened HTTP(S) GET with per-redirect DNS IP validation, DNS pinning + `.no_proxy()`,
/// bounded size, and ETag/Last-Modified.
pub async fn fetch_remote_bytes_ssrf_safe(
    raw_url: &str,
    max_bytes: usize,
    etag: Option<&str>,
    last_modified: Option<&str>,
    extra_accept: Option<&str>,
) -> Result<FetchedPayload> {
    let mut current_url = validate_public_http_url(raw_url)?;
    for hop in 0..=MAX_REDIRECT_HOPS {
        let (pinned_host, pinned_addrs) = resolve_and_validate_host_addrs(&current_url).await?;
        let hop_client = build_pinned_hop_client(&pinned_host, &pinned_addrs)?;
        let mut req = hop_client
            .get(current_url.clone())
            .header(USER_AGENT, "Elaina-Theater-Updater/0.2");
        if let Some(accept) = extra_accept {
            req = req.header("Accept", accept);
        }
        if hop == 0 {
            if let Some(tag) = etag.map(str::trim).filter(|s| !s.is_empty()) {
                req = req.header(IF_NONE_MATCH, tag);
            }
            if let Some(lm) = last_modified.map(str::trim).filter(|s| !s.is_empty()) {
                req = req.header(IF_MODIFIED_SINCE, lm);
            }
        }
        let resp = req
            .send()
            .await
            .map_err(|e| AppError::Other(format!("拉取更新失败: {e}")))?;
        let status = resp.status();
        if status == reqwest::StatusCode::NOT_MODIFIED {
            return Ok(FetchedPayload {
                not_modified: true,
                bytes: Vec::new(),
                sha256: String::new(),
                etag: etag.map(ToOwned::to_owned),
                last_modified: last_modified.map(ToOwned::to_owned),
            });
        }
        if status.is_redirection() {
            if hop == MAX_REDIRECT_HOPS {
                return Err(AppError::Other("更新请求重定向次数过多".into()));
            }
            let loc = resp
                .headers()
                .get(LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| AppError::Other("重定向响应缺少 Location 头".into()))?;
            let next_url = current_url
                .join(loc)
                .map_err(|e| AppError::Parse(format!("重定向地址无效: {e}")))?;
            current_url = validate_public_http_url(next_url.as_str())?;
            continue;
        }
        if !status.is_success() {
            return Err(AppError::Other(format!(
                "远端返回 HTTP {}（{}）",
                status.as_u16(),
                current_url.host_str().unwrap_or("")
            )));
        }
        if let Some(cl) = resp.content_length() {
            if cl as usize > max_bytes {
                return Err(AppError::Parse(format!(
                    "更新文件体积 {} 字节超出上限 {} 字节",
                    cl, max_bytes
                )));
            }
        }
        let next_etag = resp
            .headers()
            .get(ETAG)
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned);
        let next_lm = resp
            .headers()
            .get(LAST_MODIFIED)
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned);

        let mut resp = resp;
        let mut raw_vec = Vec::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| AppError::Other(format!("读取更新响应体失败: {e}")))?
        {
            if raw_vec.len().saturating_add(chunk.len()) > max_bytes {
                return Err(AppError::Parse(format!(
                    "更新文件体积超出上限 {} 字节",
                    max_bytes
                )));
            }
            raw_vec.extend_from_slice(&chunk);
        }
        let sha = sha256_hex(&raw_vec);
        return Ok(FetchedPayload {
            not_modified: false,
            bytes: raw_vec,
            sha256: sha,
            etag: next_etag,
            last_modified: next_lm,
        });
    }
    Err(AppError::Other("更新请求意外终止".into()))
}

/// Read a local file (or newest matching file inside a watched directory) with bounded size.
pub fn read_local_source_bytes(
    source_path: &str,
    asset_kind: AssetKind,
    asset_pattern: Option<&str>,
    max_bytes: usize,
) -> Result<(PathBuf, Vec<u8>, String)> {
    let trimmed = source_path.trim();
    if trimmed.is_empty() {
        return Err(AppError::Parse("本地更新路径不能为空".into()));
    }
    let path = PathBuf::from(trimmed);
    if !path.exists() {
        return Err(AppError::NotFound(format!(
            "本地更新路径不存在：{}",
            path.display()
        )));
    }
    let resolved = if path.is_dir() {
        pick_newest_local_file(&path, asset_kind, asset_pattern)?
    } else {
        path
    };
    let meta = std::fs::metadata(&resolved)?;
    if meta.len() as usize > max_bytes {
        return Err(AppError::Parse(format!(
            "本地更新文件 {} 超出体积上限 {} 字节",
            resolved.display(),
            max_bytes
        )));
    }
    let bytes = std::fs::read(&resolved)?;
    let sha = sha256_hex(&bytes);
    Ok((resolved, bytes, sha))
}

fn pick_newest_local_file(
    dir: &Path,
    asset_kind: AssetKind,
    asset_pattern: Option<&str>,
) -> Result<PathBuf> {
    let pat_lower = asset_pattern
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_lowercase();
        if let Some(pat) = &pat_lower {
            if !name.contains(pat.as_str()) {
                continue;
            }
        }
        let ext_ok = match asset_kind {
            AssetKind::Card => name.ends_with(".png") || name.ends_with(".charx") || name.ends_with(".json"),
            AssetKind::Worldbook | AssetKind::Preset | AssetKind::Bundle => name.ends_with(".json"),
        };
        if !ext_ok {
            continue;
        }
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        if best.as_ref().is_none_or(|(bt, _)| mtime > *bt) {
            best = Some((mtime, p));
        }
    }
    best.map(|(_, p)| p).ok_or_else(|| {
        AppError::NotFound(format!(
            "目录 {} 中未找到匹配的更新文件",
            dir.display()
        ))
    })
}

/// In-place card merge preserving `existing.id`, `voice_binding`, `memory_scope`, and existing
/// visual assets when the update does not replace them.
pub fn merge_card_in_place(
    existing: &CharacterCard,
    mut incoming: CharacterCard,
) -> (CharacterCard, Vec<String>) {
    let mut diff = Vec::new();
    if existing.character_version != incoming.character_version
        && (!existing.character_version.is_empty() || !incoming.character_version.is_empty())
    {
        diff.push(format!(
            "角色卡版本：{} → {}",
            if existing.character_version.is_empty() {
                "未标注"
            } else {
                &existing.character_version
            },
            if incoming.character_version.is_empty() {
                "未标注"
            } else {
                &incoming.character_version
            }
        ));
    }
    let (lore_add, lore_mod, lore_del) = diff_keyed_contents(
        existing
            .lorebook
            .iter()
            .map(|e| (lore_key(e), e.content.as_str())),
        incoming
            .lorebook
            .iter()
            .map(|e| (lore_key(e), e.content.as_str())),
    );
    if lore_add + lore_mod + lore_del > 0 {
        diff.push(format!(
            "内嵌世界书：+{lore_add} 新增 / ~{lore_mod} 修订 / -{lore_del} 移除"
        ));
    }
    let (rx_add, rx_mod, rx_del) = diff_keyed_contents(
        existing
            .regex_scripts
            .iter()
            .map(|r| (r.name.clone(), r.find_regex.as_str())),
        incoming
            .regex_scripts
            .iter()
            .map(|r| (r.name.clone(), r.find_regex.as_str())),
    );
    if rx_add + rx_mod + rx_del > 0 {
        diff.push(format!(
            "卡片正则：+{rx_add} 新增 / ~{rx_mod} 修订 / -{rx_del} 移除"
        ));
    }
    if existing.first_mes != incoming.first_mes
        || existing.alternate_greetings.len() != incoming.alternate_greetings.len()
    {
        diff.push(format!(
            "开场白：共 {} 个版本（已保留旧存档）",
            1 + incoming.alternate_greetings.len()
        ));
    }
    if existing.description != incoming.description
        || existing.system_prompt != incoming.system_prompt
        || existing.post_history_instructions != incoming.post_history_instructions
    {
        diff.push("角色核心设定/后置指令已更新".into());
    }
    if diff.is_empty() {
        diff.push("角色卡内容校验完成（已原位同步）".into());
    }

    // Preserve local identity & user preferences so no session or voice binding breaks.
    incoming.id = existing.id.clone();
    incoming.voice_binding = existing.voice_binding.clone();
    incoming.memory_scope = existing.memory_scope;
    if incoming.avatar_path.is_none() {
        incoming.avatar_path = existing.avatar_path.clone();
    }
    if incoming.expression_sprites.is_empty() && !existing.expression_sprites.is_empty() {
        incoming.expression_sprites = existing.expression_sprites.clone();
        incoming.visual_kind = existing.visual_kind;
    }
    if incoming.source_update_url.is_none() {
        incoming.source_update_url = existing.source_update_url.clone();
    }

    (incoming, diff)
}

/// In-place worldbook merge preserving local `existing.id` and user tuning (`enabled_globally`,
/// `use_semantic`, `scan_depth`, `max_entries`, `max_chars`).
pub fn merge_worldbook_in_place(
    existing: &Worldbook,
    mut incoming: Worldbook,
) -> (Worldbook, Vec<String>) {
    let (add, modi, del) = diff_keyed_contents(
        existing
            .entries
            .iter()
            .map(|e| (lore_key(e), e.content.as_str())),
        incoming
            .entries
            .iter()
            .map(|e| (lore_key(e), e.content.as_str())),
    );
    let mut diff = Vec::new();
    if add + modi + del > 0 {
        diff.push(format!(
            "世界书「{}」：+{add} 新增 / ~{modi} 修订 / -{del} 移除（共 {} 条）",
            existing.name,
            incoming.entries.len()
        ));
    } else {
        diff.push(format!(
            "世界书「{}」条目结构已原位同步（共 {} 条）",
            existing.name,
            incoming.entries.len()
        ));
    }

    incoming.id = existing.id.clone();
    incoming.enabled_globally = existing.enabled_globally;
    incoming.use_semantic = existing.use_semantic;
    incoming.scan_depth = existing.scan_depth;
    incoming.max_entries = existing.max_entries;
    incoming.max_chars = existing.max_chars;
    incoming.updated_at = Utc::now().to_rfc3339();
    (incoming, diff)
}

/// In-place preset merge preserving `existing.id` and optionally preserving user-customized
/// block toggle states & sampling settings (`PresetMergePolicy::PreserveUserToggles`).
pub fn merge_preset_in_place(
    existing: &TheaterPreset,
    mut incoming: TheaterPreset,
    policy: PresetMergePolicy,
) -> (TheaterPreset, Vec<String>) {
    let existing_toggles: HashMap<&str, bool> = existing
        .prompts
        .iter()
        .map(|b| (b.identifier.as_str(), b.enabled))
        .collect();
    let (add, modi, del) = diff_keyed_contents(
        existing
            .prompts
            .iter()
            .map(|b| (b.identifier.clone(), b.content.as_str())),
        incoming
            .prompts
            .iter()
            .map(|b| (b.identifier.clone(), b.content.as_str())),
    );

    let mut preserved_toggles = 0usize;
    if policy == PresetMergePolicy::PreserveUserToggles {
        for block in &mut incoming.prompts {
            if let Some(&prev_enabled) = existing_toggles.get(block.identifier.as_str()) {
                if block.enabled != prev_enabled {
                    block.enabled = prev_enabled;
                    preserved_toggles += 1;
                }
            }
        }
        incoming.role_merge = existing.role_merge;
        incoming.prefill_mode = existing.prefill_mode;
        incoming.sampling = existing.sampling.clone();
        incoming.lorebook_scan_depth = existing.lorebook_scan_depth;
    }

    let mut diff = Vec::new();
    if existing.version != incoming.version
        && (!existing.version.is_empty() || !incoming.version.is_empty())
    {
        diff.push(format!(
            "预设版本：{} → {}",
            if existing.version.is_empty() {
                "未标注"
            } else {
                &existing.version
            },
            if incoming.version.is_empty() {
                "未标注"
            } else {
                &incoming.version
            }
        ));
    }
    diff.push(format!(
        "预设「{}」提示词块：+{add} 新增 / ~{modi} 修订 / -{del} 移除",
        existing.name
    ));
    if policy == PresetMergePolicy::PreserveUserToggles {
        diff.push(format!(
            "已保留本地采样/角色合并策略与 {preserved_toggles} 处自定义开关差异"
        ));
    } else {
        diff.push("已按新版全量重置提示词开关与采样参数".into());
    }

    incoming.id = existing.id.clone();
    incoming.builtin = false;
    if incoming.source_update_url.is_none() {
        incoming.source_update_url = existing.source_update_url.clone();
    }
    if incoming.version.is_empty() {
        incoming.version = existing.version.clone();
    }
    incoming.updated_at = Utc::now().to_rfc3339();
    (incoming, diff)
}

// ── Read-Only Auto-Update Discovery Engine ──────────────────────────────────

/// Returns `true` if `raw_url` belongs to a media/image/audio/font host, Discord,
/// MVU/vendor runtime library CDN, or non-public/invalid host and must NEVER be treated
/// as an asset update source.
pub(crate) fn is_excluded_update_candidate_url(raw_url: &str) -> bool {
    is_excluded_update_url_inner(raw_url, true)
}

/// Variant for explicit author-declared update fields (`elaina_update_url`, `update_url`,
/// `card.source_update_url`) where a direct `.png` card URL on a non-image-host domain is valid.
pub(crate) fn is_excluded_explicit_update_url(raw_url: &str) -> bool {
    is_excluded_update_url_inner(raw_url, false)
}

fn is_excluded_update_url_inner(raw_url: &str, reject_images: bool) -> bool {
    let trimmed = raw_url.trim();
    if trimmed.is_empty()
        || trimmed.contains("${")
        || trimmed.contains('{')
        || trimmed.contains('}')
        || trimmed.contains('…')
        || trimmed.contains("...")
    {
        return true;
    }
    let Ok(parsed) = validate_public_http_url(trimmed) else {
        return true;
    };
    let host = parsed
        .host_str()
        .unwrap_or("")
        .to_ascii_lowercase();
    let lower = trimmed.to_ascii_lowercase();
    let path_lower = parsed.path().to_ascii_lowercase();

    // Excluded hosts: Discord CDN/invites, image/file hosts, font/vendor CDNs, XML/license namespaces, LLM APIs
    const EXCLUDED_HOSTS: &[&str] = &[
        "discord.com",
        "discord.gg",
        "discordapp.com",
        "cdn.discordapp.com",
        "discordapp.net",
        "media.discordapp.net",
        "images-ext-1.discordapp.net",
        "images-ext-2.discordapp.net",
        "i.postimg.cc",
        "postimg.cc",
        "files.catbox.moe",
        "catbox.moe",
        "litter.catbox.moe",
        "imgur.com",
        "i.imgur.com",
        "images.weserv.nl",
        "sm.ms",
        "s2.loli.net",
        "picgo.net",
        "imgbb.com",
        "ibb.co",
        "i.ibb.co",
        "fonts.googleapis.com",
        "fonts.gstatic.com",
        "cdnjs.cloudflare.com",
        "unpkg.com",
        "www.w3.org",
        "w3.org",
        "www.adobe.com",
        "creativecommons.org",
        "api.openai.com",
        "api.siliconflow.cn",
        "cloud.siliconflow.cn",
    ];
    if EXCLUDED_HOSTS
        .iter()
        .any(|h| host == *h || host.ends_with(&format!(".{h}")))
    {
        return true;
    }

    // Excluded MVU / Tavern runtime libraries & font/credit repos
    if is_excluded_library_or_media_slug(&lower) {
        return true;
    }

    // Excluded non-updatable audio / video / font / stylesheet file extensions
    const ALWAYS_EXCLUDED_EXTS: &[&str] = &[
        ".svg", ".ico", ".mp3", ".wav", ".ogg", ".m4a", ".flac", ".aac", ".mp4", ".webm", ".mov",
        ".woff", ".woff2", ".ttf", ".otf", ".eot", ".css",
    ];
    if ALWAYS_EXCLUDED_EXTS.iter().any(|ext| path_lower.ends_with(ext)) {
        return true;
    }
    if reject_images {
        const IMAGE_EXTS: &[&str] = &[
            ".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp", ".avif",
        ];
        if IMAGE_EXTS.iter().any(|ext| path_lower.ends_with(ext)) {
            return true;
        }
    }

    false
}

fn is_excluded_library_or_media_slug(lower: &str) -> bool {
    const EXCLUDED_PATTERNS: &[&str] = &[
        "magvarupdate",
        "magicalastrogy/magvarupdate",
        "stagedog/tavern_resource",
        "nlkashei/mvu-offline",
        "mvu_zod",
        "mvu-zod",
        "js-slash-runner",
        "sillytavern/sillytavern",
        "indestructible-type/",
        "font-awesome",
        "fontawesome",
        "/jquery",
        "/lodash",
        "lodash/",
        "/tailwindcss",
        "/iconify",
        "/pinia",
        "/async-wait-until",
        "/npm/vue",
        "/npm/zod",
        "/npm/klona",
        "/npm/marked",
        "/npm/js-yaml",
        "/npm/toastr",
        // Common bundled JS / TypeScript npm dependency repos (never card update sources)
        "vuejs/",
        "colinhacks/zod",
        "anthropics/",
        "openai/",
        "googleapis/",
        "lukeed/klona",
        "eemeli/yaml",
        "json5/",
        "josdejong/mathjs",
        "webpack-contrib/",
        "sindresorhus/",
        "starcounter-jack/",
        "intlify/",
        "omichelsen/",
        "promplate/",
        "tim-kos/",
        "earendil-works/pi",
    ];
    EXCLUDED_PATTERNS.iter().any(|pat| lower.contains(pat))
}

fn is_pure_media_repo_path(repo: &str, url_lower: &str) -> bool {
    let repo_lower = repo.to_ascii_lowercase();
    let repo_name = repo_lower.split('/').nth(1).unwrap_or("");
    if matches!(
        repo_name,
        "image" | "images" | "img" | "imgs" | "music" | "audio" | "bgm" | "sprites" | "avatars"
            | "assets" | "media" | "pic" | "pics" | "-" | "-002"
    ) || repo_name.contains("lihui")
        || repo_name.contains("li-hui")
        || repo_name.contains("sprite")
    {
        return true;
    }
    const MEDIA_EXTS: &[&str] = &[
        ".png", ".jpg", ".jpeg", ".webp", ".gif", ".svg", ".mp3", ".wav", ".ogg", ".m4a", ".flac",
        ".mp4", ".webm", ".ttf", ".woff", ".woff2", ".css",
    ];
    let path_part = url_lower.split(['?', '#']).next().unwrap_or(url_lower);
    if MEDIA_EXTS.iter().any(|ext| path_part.ends_with(ext)) {
        return true;
    }
    path_part.contains("/sprites/")
        || path_part.contains("/images/")
        || path_part.contains("/media/images")
        || path_part.contains("/music/")
        || path_part.contains("/audio/")
        || path_part.contains("/bgm/")
}

fn clean_extracted_url(raw: &str) -> &str {
    raw.trim().trim_end_matches(|c: char| {
        matches!(
            c,
            '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '>' | '"' | '\'' | '`'
                | '）' | '】' | '》' | '。' | '，' | '；' | '！' | '？'
        )
    })
}

fn is_reference_page_host(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return false;
    };
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    matches!(
        host.as_str(),
        "rentry.org" | "rentry.co" | "chub.ai" | "www.chub.ai" | "characterhub.org" | "www.characterhub.org"
    )
}

fn classify_explicit_source_url(url: &str) -> (DiscoveryKind, UpdateSourceKind, String) {
    let lower = url.to_ascii_lowercase();
    let path_part = lower.split(['?', '#']).next().unwrap_or(&lower);
    if path_part.ends_with("/manifest.json")
        || path_part.ends_with("/update.json")
        || path_part.ends_with("/version.json")
    {
        return (
            DiscoveryKind::Direct,
            UpdateSourceKind::ManifestJson,
            "声明的更新清单 (manifest.json)".into(),
        );
    }
    if lower.contains("github.com/") && path_part.contains("/releases") {
        return (
            DiscoveryKind::Direct,
            UpdateSourceKind::GithubRelease,
            "GitHub Releases 发布页".into(),
        );
    }
    if (lower.contains("gitlab.com/")
        || lower.contains("gitgud.io/")
        || lower.contains("gitee.com/"))
        && path_part.contains("/releases")
    {
        let host_label = if lower.contains("gitgud.io/") {
            "GitGud"
        } else if lower.contains("gitee.com/") {
            "Gitee"
        } else {
            "GitLab"
        };
        return (
            DiscoveryKind::Reference,
            UpdateSourceKind::DirectUrl,
            format!("{host_label} Releases 发布页"),
        );
    }
    if is_reference_page_host(url) {
        let label = if lower.contains("chub.ai") || lower.contains("characterhub.org") {
            "Chub 角色卡主页".into()
        } else {
            "官方发布/说明页 (Rentry)".into()
        };
        return (DiscoveryKind::Reference, UpdateSourceKind::DirectUrl, label);
    }
    (
        DiscoveryKind::Direct,
        UpdateSourceKind::DirectUrl,
        "声明的直链更新源".into(),
    )
}

fn normalize_subscription_match_key(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/').to_ascii_lowercase();
    let no_gh = trimmed
        .strip_prefix("https://github.com/")
        .or_else(|| trimmed.strip_prefix("http://github.com/"))
        .map(|rest| {
            let parts: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
            if parts.len() >= 2 {
                format!("gh:{}/{}", parts[0], parts[1].trim_end_matches(".git"))
            } else {
                rest.to_string()
            }
        });
    if let Some(gh) = no_gh {
        return gh;
    }
    // Check bare `owner/repo` stored by GithubRelease subscriptions
    if !trimmed.contains("://") && !trimmed.contains('\\') {
        let parts: Vec<&str> = trimmed.split('/').filter(|s| !s.is_empty()).collect();
        if parts.len() == 2
            && parts.iter().all(|p| {
                p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            })
        {
            return format!("gh:{}/{}", parts[0], parts[1].trim_end_matches(".git"));
        }
    }
    trimmed
}

fn is_already_subscribed(
    subscriptions: &[TheaterAssetSubscription],
    target_id: &str,
    source_url: &str,
) -> bool {
    let cand_key = normalize_subscription_match_key(source_url);
    subscriptions.iter().any(|sub| {
        sub.target_id == target_id && normalize_subscription_match_key(&sub.source) == cand_key
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScanSurface {
    /// Human-authored metadata / markdown / lore (`creator_notes`, `personality`, `description`,
    /// `first_mes`, `alternate_greetings`, `script.info`, `prompts`, `lorebook`, `worldbook`).
    HumanMetadata,
    /// HTML / regex template strings that may combine human links with inline `<script>` blocks.
    HtmlOrRegex,
    /// Raw JS payload (`tavern_helper_scripts.content`) that may embed minified/bundled npm libs.
    ScriptPayload,
}

fn find_script_tag_spans(text: &str) -> Vec<(usize, usize)> {
    // `to_ascii_lowercase` preserves exact UTF-8 byte offsets for every character.
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut spans = Vec::new();
    let mut cursor = 0usize;
    while let Some(rel_open) = lower[cursor..].find("<script") {
        let start = cursor + rel_open;
        let after_tag = start + "<script".len();
        let next_b = bytes.get(after_tag).copied();
        let valid_tag = matches!(next_b, Some(b'>' | b' ' | b'\t' | b'\r' | b'\n' | b'/'));
        if !valid_tag {
            cursor = after_tag;
            continue;
        }
        if let Some(rel_close) = lower[after_tag..].find("</script>") {
            let end = after_tag + rel_close + "</script>".len();
            spans.push((start, end));
            cursor = end;
        } else {
            spans.push((start, text.len()));
            break;
        }
    }
    spans
}

fn is_in_script_context(surface: ScanSurface, byte_pos: usize, script_spans: &[(usize, usize)]) -> bool {
    if surface == ScanSurface::ScriptPayload {
        return true;
    }
    script_spans
        .iter()
        .any(|&(start, end)| byte_pos >= start && byte_pos < end)
}

fn is_minified_js_blob(text: &str) -> bool {
    text.len() > 65_536 && text.lines().any(|line| line.len() > 8_000)
}

fn slice_utf8_window(text: &str, start: usize, end: usize, before: usize, after: usize) -> &str {
    let mut lo = start.saturating_sub(before).min(text.len());
    while lo > 0 && !text.is_char_boundary(lo) {
        lo -= 1;
    }
    let mut hi = end.saturating_add(after).min(text.len());
    while hi < text.len() && !text.is_char_boundary(hi) {
        hi += 1;
    }
    &text[lo..hi]
}

fn scan_text_for_update_candidates(
    text: &str,
    surface: ScanSurface,
    out: &mut Vec<(DiscoveryKind, UpdateSourceKind, String, String)>,
) {
    if text.trim().is_empty() {
        return;
    }

    let script_spans = if surface == ScanSurface::ScriptPayload {
        Vec::new()
    } else {
        find_script_tag_spans(text)
    };
    let minified_blob = is_minified_js_blob(text);

    // 1. Embedded UPDATE_REPO + UPDATE_BRANCH + manifest.json pattern (Direct)
    if let Some(manifest_url) = extract_embedded_github_manifest_url(text) {
        let repo_label = manifest_url
            .strip_prefix("https://raw.githubusercontent.com/")
            .map(|r| r.split('/').take(2).collect::<Vec<_>>().join("/"))
            .unwrap_or_default();
        out.push((
            DiscoveryKind::Direct,
            UpdateSourceKind::ManifestJson,
            manifest_url,
            if repo_label.is_empty() {
                "内置 GitHub 清单自动更新".into()
            } else {
                format!("内置 GitHub 清单自动更新 ({repo_label})")
            },
        ));
    }

    static URL_RE: OnceLock<Regex> = OnceLock::new();
    static JSDELIVR_GH_RE: OnceLock<Regex> = OnceLock::new();
    static RAW_GH_RE: OnceLock<Regex> = OnceLock::new();
    static GH_API_COMMITS_RE: OnceLock<Regex> = OnceLock::new();
    static GH_REPO_RE: OnceLock<Regex> = OnceLock::new();
    static GITGUD_RE: OnceLock<Regex> = OnceLock::new();
    static GITEE_RE: OnceLock<Regex> = OnceLock::new();
    static DISCORD_THREAD_RE: OnceLock<Regex> = OnceLock::new();
    static ROOTS_ARRAY_RE: OnceLock<Regex> = OnceLock::new();
    static VERSION_FIELD_RE: OnceLock<Regex> = OnceLock::new();
    static POEM_CDN_RE: OnceLock<Regex> = OnceLock::new();
    static PAGES_BASE_VAR_RE: OnceLock<Regex> = OnceLock::new();
    static PAGES_INLINE_CONCAT_RE: OnceLock<Regex> = OnceLock::new();
    static MANIFEST_CONCAT_RE: OnceLock<Regex> = OnceLock::new();

    let url_re = URL_RE.get_or_init(|| {
        Regex::new(r#"https?://[^\s"'<>\\`\]\)]+"#).expect("valid url scan regex")
    });
    let jsdelivr_re = JSDELIVR_GH_RE.get_or_init(|| {
        Regex::new(
            r#"(?i)^https?://(?:cdn|fastly|gcore|testingcf)\.jsdelivr\.net/gh/([A-Za-z0-9_.\-]+/[A-Za-z0-9_.\-]+)(@[^/]+)?(/.*)?$"#,
        )
        .expect("valid jsdelivr gh regex")
    });
    let raw_gh_re = RAW_GH_RE.get_or_init(|| {
        Regex::new(
            r#"(?i)^https?://raw\.githubusercontent\.com/([A-Za-z0-9_.\-]+/[A-Za-z0-9_.\-]+)/[^/]+(/.*)$"#,
        )
        .expect("valid raw gh regex")
    });
    let gh_api_re = GH_API_COMMITS_RE.get_or_init(|| {
        Regex::new(
            r#"(?i)^https?://api\.github\.com/repos/([A-Za-z0-9_.\-]+/[A-Za-z0-9_.\-]+)/(commits|releases)"#,
        )
        .expect("valid gh api regex")
    });
    let gh_repo_re = GH_REPO_RE.get_or_init(|| {
        Regex::new(
            r#"(?i)^https?://github\.com/([A-Za-z0-9_.\-]+/[A-Za-z0-9_.\-]+)(/releases(?:/.*)?)?/?$"#,
        )
        .expect("valid gh repo regex")
    });
    let gitgud_re = GITGUD_RE.get_or_init(|| {
        Regex::new(
            r#"(?i)^https?://gitgud\.io/([A-Za-z0-9_.\-]+/[A-Za-z0-9_.\-]+)(/(?:-/)?(releases|raw)(?:/.*)?)?/?$"#,
        )
        .expect("valid gitgud regex")
    });
    let gitee_re = GITEE_RE.get_or_init(|| {
        Regex::new(
            r#"(?i)^https?://gitee\.com/([A-Za-z0-9_.\-]+/[A-Za-z0-9_.\-]+)(/(releases|raw)(?:/.*)?)?/?$"#,
        )
        .expect("valid gitee regex")
    });
    let discord_thread_re = DISCORD_THREAD_RE.get_or_init(|| {
        Regex::new(
            r#"(?i)^https?://(?:(?:www|ptb|canary)\.)?discord\.com/channels/(\d{15,22})/(\d{15,22})(?:/(\d{15,22}))?/?$"#,
        )
        .expect("valid discord thread regex")
    });
    let roots_array_re = ROOTS_ARRAY_RE.get_or_init(|| {
        Regex::new(r#"(?i)["']roots["']\s*:\s*\[([^\]]{1,2048})\]"#)
            .expect("valid roots array regex")
    });
    let version_field_re = VERSION_FIELD_RE.get_or_init(|| {
        Regex::new(r#"(?i)["']version["']\s*:\s*["']([0-9A-Za-z_.\-]{1,64})["']"#)
            .expect("valid version field regex")
    });
    let poem_cdn_re = POEM_CDN_RE.get_or_init(|| {
        Regex::new(
            r#"(?i)https?://cdn\.poem-of-destiny\.com(?:/assets/(?:\{version\}|[0-9A-Za-z_.\-]+))?"#,
        )
        .expect("valid poem cdn regex")
    });
    let pages_base_var_re = PAGES_BASE_VAR_RE.get_or_init(|| {
        Regex::new(
            r#"(?i)(?:var|let|const)\s+([A-Za-z_$][A-Za-z0-9_$]*)\s*=\s*['"](https?://[A-Za-z0-9_.\-]+\.pages\.dev/[^'"\s]*/?)['"]"#,
        )
        .expect("valid pages.dev base var regex")
    });
    let pages_inline_concat_re = PAGES_INLINE_CONCAT_RE.get_or_init(|| {
        Regex::new(
            r#"(?i)['"](https?://[A-Za-z0-9_.\-]+\.pages\.dev/[^'"\s]*/?)['"]\s*\+\s*['"]([^'"\s]*(?:%E7%AB%8B%E7%BB%98%E7%89%88%E6%9C%AC%E8%A1%A8|立绘版本表|version|manifest)[^'"\s]*\.txt)['"]"#,
        )
        .expect("valid pages.dev inline concat regex")
    });
    let manifest_concat_re = MANIFEST_CONCAT_RE.get_or_init(|| {
        Regex::new(
            r#"(?i)\b([A-Za-z_$][A-Za-z0-9_$]*)\s*\+\s*['"]([^'"\s]*(?:%E7%AB%8B%E7%BB%98%E7%89%88%E6%9C%AC%E8%A1%A8|立绘版本表|version|manifest)[^'"\s]*\.txt)['"]"#,
        )
        .expect("valid manifest concat regex")
    });

    // 2. Remote CDN `roots` template configs (e.g. 命定之诗v4.3 `cdn.poem-of-destiny.com/assets/{version}`)
    let mut matched_poem_cdn = false;
    for caps in roots_array_re.captures_iter(text) {
        let Some(full_m) = caps.get(0) else { continue };
        let Some(arr_m) = caps.get(1) else { continue };
        let nearby = slice_utf8_window(text, full_m.start(), full_m.end(), 128, 256);
        let version_opt = version_field_re
            .captures(nearby)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().trim());
        for url_m in url_re.find_iter(arr_m.as_str()) {
            // Do not call `clean_extracted_url` before `{version}` substitution because
            // `clean_extracted_url` trims trailing `}`.
            let raw = url_m.as_str().trim().trim_end_matches([',', ';']);
            let raw_lower = raw.to_ascii_lowercase();
            // jsDelivr GitHub roots are already classified cleanly by `jsdelivr_re` below.
            if raw_lower.contains("jsdelivr.net/gh/") {
                continue;
            }
            if !raw_lower.contains("{version}") && !raw_lower.contains("cdn.poem-of-destiny.com") {
                continue;
            }
            let normalized = if raw.contains("{version}") {
                if let Some(ver) = version_opt.filter(|v| !v.is_empty()) {
                    raw.replace("{version}", ver)
                } else {
                    raw.replace("/{version}", "")
                        .replace("{version}", "")
                        .trim_end_matches('/')
                        .to_string()
                }
            } else {
                raw.trim_end_matches('/').to_string()
            };
            let normalized = clean_extracted_url(&normalized).to_string();
            if is_excluded_update_candidate_url(&normalized) {
                continue;
            }
            if normalized.to_ascii_lowercase().contains("cdn.poem-of-destiny.com") {
                matched_poem_cdn = true;
            }
            out.push((
                DiscoveryKind::Reference,
                UpdateSourceKind::DirectUrl,
                normalized,
                "远端前端与脚本源（自动热载）".into(),
            ));
        }
    }
    if !matched_poem_cdn {
        for m in poem_cdn_re.find_iter(text) {
            let raw = m.as_str();
            let nearby = slice_utf8_window(text, m.start(), m.end(), 128, 256);
            let version_opt = version_field_re
                .captures(nearby)
                .and_then(|c| c.get(1))
                .map(|v| v.as_str().trim());
            let normalized = if raw.contains("{version}") {
                if let Some(ver) = version_opt.filter(|v| !v.is_empty()) {
                    raw.replace("{version}", ver)
                } else {
                    "https://cdn.poem-of-destiny.com".to_string()
                }
            } else {
                raw.trim_end_matches('/').to_string()
            };
            if !is_excluded_update_candidate_url(&normalized) {
                out.push((
                    DiscoveryKind::Reference,
                    UpdateSourceKind::DirectUrl,
                    normalized,
                    "远端前端与脚本源（自动热载）".into(),
                ));
            }
        }
    }

    // 3. JS-concatenated `pages.dev` remote portrait version manifests (e.g. 魅魔牢狱 `PC_BASE_ML + '...txt'`)
    {
        let mut base_vars: HashMap<String, String> = HashMap::new();
        for caps in pages_base_var_re.captures_iter(text) {
            if let (Some(var_m), Some(url_m)) = (caps.get(1), caps.get(2)) {
                base_vars.insert(var_m.as_str().to_string(), url_m.as_str().to_string());
            }
        }
        if !base_vars.is_empty() {
            for caps in manifest_concat_re.captures_iter(text) {
                if let (Some(var_m), Some(suffix_m)) = (caps.get(1), caps.get(2)) {
                    if let Some(base_url) = base_vars.get(var_m.as_str()) {
                        let joined = format!(
                            "{}/{}",
                            base_url.trim_end_matches('/'),
                            suffix_m.as_str().trim_start_matches('/')
                        );
                        if !is_excluded_update_candidate_url(&joined) {
                            out.push((
                                DiscoveryKind::Reference,
                                UpdateSourceKind::DirectUrl,
                                joined,
                                "远端立绘版本表".into(),
                            ));
                        }
                    }
                }
            }
        }
        for caps in pages_inline_concat_re.captures_iter(text) {
            if let (Some(base_m), Some(suffix_m)) = (caps.get(1), caps.get(2)) {
                let joined = format!(
                    "{}/{}",
                    base_m.as_str().trim_end_matches('/'),
                    suffix_m.as_str().trim_start_matches('/')
                );
                if !is_excluded_update_candidate_url(&joined) {
                    out.push((
                        DiscoveryKind::Reference,
                        UpdateSourceKind::DirectUrl,
                        joined,
                        "远端立绘版本表".into(),
                    ));
                }
            }
        }
    }

    let text_mentions_workshop =
        text.contains("创意工坊") || text.to_ascii_lowercase().contains("workshop");

    for m in url_re.find_iter(text) {
        let cleaned = clean_extracted_url(m.as_str());
        if cleaned.is_empty() {
            continue;
        }
        let lower = cleaned.to_ascii_lowercase();
        if is_excluded_library_or_media_slug(&lower) {
            continue;
        }
        let in_script = is_in_script_context(surface, m.start(), &script_spans);

        // 0. Discord release/update channel threads (`discord.com/channels/<guild>/<channel>`)
        // Strictly excludes `cdn.discordapp.com/attachments/...`, `media.discordapp.net/...`, etc.
        if let Some(caps) = discord_thread_re.captures(cleaned) {
            let guild = caps.get(1).map(|g| g.as_str()).unwrap_or("");
            let channel = caps.get(2).map(|c| c.as_str()).unwrap_or("");
            let canonical = match caps.get(3) {
                Some(msg) => format!(
                    "https://discord.com/channels/{guild}/{channel}/{}",
                    msg.as_str()
                ),
                None => format!("https://discord.com/channels/{guild}/{channel}"),
            };
            out.push((
                DiscoveryKind::Reference,
                UpdateSourceKind::DirectUrl,
                canonical,
                "类脑 / Discord 原帖（需手动查看）".into(),
            ));
            continue;
        }

        // A. Versioned jsDelivr GitHub companion script / web app loader -> Reference GithubRelease
        if let Some(caps) = jsdelivr_re.captures(cleaned) {
            let repo = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let tag_opt = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let path_opt = caps.get(3).map(|m| m.as_str()).unwrap_or("");
            if repo.is_empty() || is_pure_media_repo_path(repo, &lower) {
                continue;
            }
            let tag_lower = tag_opt.to_ascii_lowercase();
            let path_lower = path_opt.to_ascii_lowercase();
            let is_versioned_tag = !tag_lower.is_empty()
                && tag_lower != "@main"
                && tag_lower != "@master"
                && (tag_lower.starts_with("@v")
                    || tag_lower.contains("version")
                    || tag_lower
                        .trim_start_matches('@')
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_digit()));
            let is_script_or_html = path_lower.ends_with(".js")
                || path_lower.ends_with(".mjs")
                || path_lower.ends_with(".html");
            if is_versioned_tag || is_script_or_html {
                let label = if path_lower.ends_with(".html") {
                    format!("远端前端页面仓库 ({repo})")
                } else {
                    format!("配套组件仓库 ({repo})")
                };
                out.push((
                    DiscoveryKind::Reference,
                    UpdateSourceKind::GithubRelease,
                    format!("https://github.com/{repo}"),
                    label,
                ));
            }
            continue;
        }

        // Skip templated / invalid / excluded URLs for all remaining rules
        if is_excluded_update_candidate_url(cleaned) {
            continue;
        }

        // B. Explicit manifest.json / update.json / version.json -> Direct ManifestJson
        let path_part = lower.split(['?', '#']).next().unwrap_or(&lower);
        if path_part.ends_with("/manifest.json")
            || path_part.ends_with("/update.json")
            || path_part.ends_with("/version.json")
        {
            let label = if path_part.ends_with("/version.json") {
                "更新清单 (version.json)".into()
            } else {
                "更新清单 (manifest.json)".into()
            };
            out.push((
                DiscoveryKind::Direct,
                UpdateSourceKind::ManifestJson,
                cleaned.to_string(),
                label,
            ));
            continue;
        }

        // B2. Explicit raw.githubusercontent.com remote script/HTML loader -> Reference GithubRelease
        if let Some(caps) = raw_gh_re.captures(cleaned) {
            let repo = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let sub_path = caps
                .get(2)
                .map(|m| m.as_str().split(['?', '#']).next().unwrap_or(""))
                .unwrap_or("")
                .to_ascii_lowercase();
            let is_script_or_html = sub_path.ends_with(".js")
                || sub_path.ends_with(".mjs")
                || sub_path.ends_with(".html");
            if is_script_or_html && !repo.is_empty() && !is_pure_media_repo_path(repo, &lower) {
                let label = if sub_path.ends_with(".html") {
                    format!("远端前端页面仓库 ({repo})")
                } else {
                    format!("配套组件仓库 ({repo})")
                };
                out.push((
                    DiscoveryKind::Reference,
                    UpdateSourceKind::GithubRelease,
                    format!("https://github.com/{repo}"),
                    label,
                ));
            }
            continue;
        }

        // C. GitHub API commits / releases checker (e.g. tanuki-phone)
        if let Some(caps) = gh_api_re.captures(cleaned) {
            let repo = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let endpoint = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            if !repo.is_empty() && !is_pure_media_repo_path(repo, &lower) {
                let is_rel = endpoint.eq_ignore_ascii_case("releases");
                out.push((
                    if is_rel {
                        DiscoveryKind::Direct
                    } else {
                        DiscoveryKind::Reference
                    },
                    UpdateSourceKind::GithubRelease,
                    format!("https://github.com/{repo}"),
                    if is_rel {
                        format!("GitHub Releases ({repo})")
                    } else {
                        format!("配套组件仓库 ({repo})")
                    },
                ));
            }
            continue;
        }

        // D. GitHub repo or /releases page
        // Never run bare `https://github.com/owner/repo` inside script payloads or `<script>` blocks
        // (prevents false positives from bundled offline npm library URLs).
        if let Some(caps) = gh_repo_re.captures(cleaned) {
            let repo = caps
                .get(1)
                .map(|m| m.as_str().trim_end_matches(".git"))
                .unwrap_or("");
            let is_releases = caps.get(2).is_some();
            if !repo.is_empty() && !is_pure_media_repo_path(repo, &lower) {
                if is_releases && !(in_script && minified_blob) {
                    out.push((
                        DiscoveryKind::Direct,
                        UpdateSourceKind::GithubRelease,
                        format!("https://github.com/{repo}"),
                        format!("GitHub Releases ({repo})"),
                    ));
                } else if !is_releases && !in_script {
                    out.push((
                        DiscoveryKind::Reference,
                        UpdateSourceKind::GithubRelease,
                        format!("https://github.com/{repo}"),
                        format!("配套组件/项目仓库 ({repo})"),
                    ));
                }
            }
            continue;
        }

        // D2. GitGud / Gitee release, raw script/HTML, or human-metadata repo URLs
        if let Some(caps) = gitgud_re.captures(cleaned) {
            let repo = caps
                .get(1)
                .map(|m| m.as_str().trim_end_matches(".git"))
                .unwrap_or("");
            let kind = caps.get(3).map(|m| m.as_str().to_ascii_lowercase());
            if !repo.is_empty() && !is_pure_media_repo_path(repo, &lower) {
                match kind.as_deref() {
                    Some("releases") if !(in_script && minified_blob) => {
                        out.push((
                            DiscoveryKind::Reference,
                            UpdateSourceKind::DirectUrl,
                            format!("https://gitgud.io/{repo}/-/releases"),
                            format!("GitGud 发布页 ({repo})"),
                        ));
                    }
                    Some("raw")
                        if path_part.ends_with(".js")
                            || path_part.ends_with(".mjs")
                            || path_part.ends_with(".html") =>
                    {
                        out.push((
                            DiscoveryKind::Reference,
                            UpdateSourceKind::DirectUrl,
                            format!("https://gitgud.io/{repo}"),
                            format!("远端组件仓库 (GitGud: {repo})"),
                        ));
                    }
                    None if !in_script => {
                        out.push((
                            DiscoveryKind::Reference,
                            UpdateSourceKind::DirectUrl,
                            format!("https://gitgud.io/{repo}"),
                            format!("项目仓库 (GitGud: {repo})"),
                        ));
                    }
                    _ => {}
                }
            }
            continue;
        }
        if let Some(caps) = gitee_re.captures(cleaned) {
            let repo = caps
                .get(1)
                .map(|m| m.as_str().trim_end_matches(".git"))
                .unwrap_or("");
            let kind = caps.get(3).map(|m| m.as_str().to_ascii_lowercase());
            if !repo.is_empty() && !is_pure_media_repo_path(repo, &lower) {
                match kind.as_deref() {
                    Some("releases") if !(in_script && minified_blob) => {
                        out.push((
                            DiscoveryKind::Reference,
                            UpdateSourceKind::DirectUrl,
                            format!("https://gitee.com/{repo}/releases"),
                            format!("Gitee 发布页 ({repo})"),
                        ));
                    }
                    Some("raw")
                        if path_part.ends_with(".js")
                            || path_part.ends_with(".mjs")
                            || path_part.ends_with(".html") =>
                    {
                        out.push((
                            DiscoveryKind::Reference,
                            UpdateSourceKind::DirectUrl,
                            format!("https://gitee.com/{repo}"),
                            format!("远端组件仓库 (Gitee: {repo})"),
                        ));
                    }
                    None if !in_script => {
                        out.push((
                            DiscoveryKind::Reference,
                            UpdateSourceKind::DirectUrl,
                            format!("https://gitee.com/{repo}"),
                            format!("项目仓库 (Gitee: {repo})"),
                        ));
                    }
                    _ => {}
                }
            }
            continue;
        }

        // E. Official release / info pages (Rentry, Chub)
        if is_reference_page_host(cleaned) {
            let label = if lower.contains("rentry.") {
                "官方发布/说明页 (Rentry)".into()
            } else {
                "Chub 角色卡主页".into()
            };
            out.push((
                DiscoveryKind::Reference,
                UpdateSourceKind::DirectUrl,
                cleaned.to_string(),
                label,
            ));
            continue;
        }

        // F. Remote version table / manifest text files (e.g. 立绘版本表.txt)
        if path_part.ends_with(".txt")
            && (path_part.contains("version")
                || path_part.contains("manifest")
                || path_part.contains("changelog")
                || path_part.contains("版本表")
                || path_part.contains("%e7%89%88%e6%9c%ac%e8%a1%a8"))
        {
            let label = if path_part.contains("立绘") || path_part.contains("%e7%ab%8b%e7%bb%98") {
                "远端立绘版本表".into()
            } else {
                "远端立绘/资源版本清单".into()
            };
            out.push((
                DiscoveryKind::Reference,
                UpdateSourceKind::DirectUrl,
                cleaned.to_string(),
                label,
            ));
            continue;
        }

        // G. In-card online creative workshop backends (`*.workers.dev` with `workshop`, or
        // explicitly workshop-labeled `*.supabase.co`)
        if let Ok(parsed) = reqwest::Url::parse(cleaned) {
            let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
            let p_lower = parsed.path().to_ascii_lowercase();
            if host.ends_with(".workers.dev")
                && (host.contains("workshop") || p_lower.contains("workshop"))
            {
                let before_ctx = slice_utf8_window(text, m.start(), m.start(), 48, 0)
                    .to_ascii_lowercase();
                let is_placeholder_or_dead = host.contains(".xxx.")
                    || host.contains(".example.")
                    || host.contains("placeholder")
                    || before_ctx.contains("legacy_dead")
                    || before_ctx.contains("dead_gateway")
                    || before_ctx.contains("placeholder=");
                if !is_placeholder_or_dead {
                    out.push((
                        DiscoveryKind::Reference,
                        UpdateSourceKind::DirectUrl,
                        format!("{}://{host}", parsed.scheme()),
                        "内置创意工坊后端（在线同步）".into(),
                    ));
                }
                continue;
            }
            if host.ends_with(".supabase.co") && text_mentions_workshop {
                let near_ctx = slice_utf8_window(text, m.start(), m.end(), 120, 80);
                let near_lower = near_ctx.to_ascii_lowercase();
                let explicitly_workshop = near_ctx.contains("创意工坊")
                    || near_lower.contains("workshop")
                    || near_lower.contains("ws_api_url")
                    || near_lower.contains("ws_url");
                if explicitly_workshop {
                    out.push((
                        DiscoveryKind::Reference,
                        UpdateSourceKind::DirectUrl,
                        format!("{}://{host}", parsed.scheme()),
                        "内置创意工坊后端（在线同步）".into(),
                    ));
                }
            }
        }
    }
}

/// Read-only scan of all existing on-disk cards, standalone worldbooks & presets (requiring NO
/// re-import) to discover directly subscribable auto-update sources (`Direct`) and inspectable
/// reference/companion/release sources (`Reference`), strictly excluding pure media/image/audio
/// repos, Discord media CDNs, and bundled JS/MVU runtime library URLs.
pub fn discover_updatable_assets(
    cards: &[CharacterCard],
    worldbooks: &[Worldbook],
    presets: &[TheaterPreset],
    subscriptions: &[TheaterAssetSubscription],
) -> Vec<DiscoveredUpdateSource> {
    let mut results: Vec<DiscoveredUpdateSource> = Vec::new();
    // Dedup map: (asset_kind, target_id, normalized_url) -> index in `results`
    let mut seen: HashMap<(AssetKind, String, String), usize> = HashMap::new();

    let mut push_item = |item: DiscoveredUpdateSource| {
        let key = (
            item.asset_kind,
            item.target_id.clone(),
            normalize_subscription_match_key(&item.source_url),
        );
        if let Some(&idx) = seen.get(&key) {
            // Upgrade Reference -> Direct if both matched the same target & source URL
            if results[idx].discovery_kind == DiscoveryKind::Reference
                && item.discovery_kind == DiscoveryKind::Direct
            {
                results[idx] = item;
            }
            return;
        }
        seen.insert(key, results.len());
        results.push(item);
    };

    // 1. Scan non-builtin presets
    for preset in presets {
        if preset.builtin {
            continue;
        }
        let current_version = if !preset.version.trim().is_empty() {
            preset.version.trim().to_string()
        } else {
            extract_preset_version(&preset.name, &preset.tavern_helper_scripts, None)
        };
        let mut candidates: Vec<(DiscoveryKind, UpdateSourceKind, String, String)> = Vec::new();

        if let Some(url) = preset
            .source_update_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if !is_excluded_update_candidate_url(url) {
                let (dk, st, label) = classify_explicit_source_url(url);
                candidates.push((dk, st, url.to_string(), label));
            }
        } else if let Some(url) = extract_preset_source_update_url(
            None,
            &preset.tavern_helper_scripts,
            &preset.prompts,
        ) {
            let (dk, st, label) = classify_explicit_source_url(&url);
            candidates.push((dk, st, url, label));
        }

        for script in &preset.tavern_helper_scripts {
            scan_text_for_update_candidates(&script.content, ScanSurface::ScriptPayload, &mut candidates);
            scan_text_for_update_candidates(&script.info, ScanSurface::HumanMetadata, &mut candidates);
        }
        for prompt in &preset.prompts {
            scan_text_for_update_candidates(&prompt.content, ScanSurface::HumanMetadata, &mut candidates);
        }
        for rx in &preset.regex_scripts {
            scan_text_for_update_candidates(&rx.replace_string, ScanSurface::HtmlOrRegex, &mut candidates);
        }

        for (discovery_kind, source_type, source_url, label) in candidates {
            let already_subscribed = is_already_subscribed(subscriptions, &preset.id, &source_url);
            push_item(DiscoveredUpdateSource {
                asset_kind: AssetKind::Preset,
                target_id: preset.id.clone(),
                target_name: preset.name.clone(),
                current_version: current_version.clone(),
                discovery_kind,
                source_type,
                source_url,
                label,
                already_subscribed,
            });
        }
    }

    // 2. Scan cards
    for card in cards {
        let current_version = if !card.character_version.trim().is_empty() {
            card.character_version.trim().to_string()
        } else {
            extract_version_from_name(&card.name)
        };
        let mut candidates: Vec<(DiscoveryKind, UpdateSourceKind, String, String)> = Vec::new();

        if let Some(url) = card
            .source_update_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if !is_excluded_explicit_update_url(url) {
                let (dk, st, label) = classify_explicit_source_url(url);
                candidates.push((dk, st, url.to_string(), label));
            }
        }

        scan_text_for_update_candidates(&card.creator_notes, ScanSurface::HumanMetadata, &mut candidates);
        scan_text_for_update_candidates(&card.personality, ScanSurface::HumanMetadata, &mut candidates);
        scan_text_for_update_candidates(&card.description, ScanSurface::HumanMetadata, &mut candidates);
        scan_text_for_update_candidates(&card.first_mes, ScanSurface::HumanMetadata, &mut candidates);
        for greeting in &card.alternate_greetings {
            scan_text_for_update_candidates(greeting, ScanSurface::HumanMetadata, &mut candidates);
        }
        for script in &card.tavern_helper_scripts {
            scan_text_for_update_candidates(&script.content, ScanSurface::ScriptPayload, &mut candidates);
            scan_text_for_update_candidates(&script.info, ScanSurface::HumanMetadata, &mut candidates);
        }
        for rx in &card.regex_scripts {
            scan_text_for_update_candidates(&rx.replace_string, ScanSurface::HtmlOrRegex, &mut candidates);
        }
        for entry in &card.lorebook {
            scan_text_for_update_candidates(&entry.content, ScanSurface::HumanMetadata, &mut candidates);
        }

        for (discovery_kind, source_type, source_url, label) in candidates {
            let already_subscribed = is_already_subscribed(subscriptions, &card.id, &source_url);
            push_item(DiscoveredUpdateSource {
                asset_kind: AssetKind::Card,
                target_id: card.id.clone(),
                target_name: card.name.clone(),
                current_version: current_version.clone(),
                discovery_kind,
                source_type,
                source_url,
                label,
                already_subscribed,
            });
        }
    }

    // 3. Scan standalone worldbooks (future-proof for manifest.json / version.json / repo / Discord links)
    for wb in worldbooks {
        let current_version = extract_version_from_name(&wb.name);
        let mut candidates: Vec<(DiscoveryKind, UpdateSourceKind, String, String)> = Vec::new();

        scan_text_for_update_candidates(&wb.description, ScanSurface::HumanMetadata, &mut candidates);
        for entry in &wb.entries {
            scan_text_for_update_candidates(&entry.content, ScanSurface::HumanMetadata, &mut candidates);
        }

        for (discovery_kind, source_type, source_url, label) in candidates {
            let already_subscribed = is_already_subscribed(subscriptions, &wb.id, &source_url);
            push_item(DiscoveredUpdateSource {
                asset_kind: AssetKind::Worldbook,
                target_id: wb.id.clone(),
                target_name: wb.name.clone(),
                current_version: current_version.clone(),
                discovery_kind,
                source_type,
                source_url,
                label,
                already_subscribed,
            });
        }
    }

    // Deterministic ordering: Direct before Reference, Presets before Cards, then by name & URL.
    results.sort_by(|a, b| {
        let kind_rank = |k: AssetKind| match k {
            AssetKind::Preset => 0u8,
            AssetKind::Card => 1u8,
            AssetKind::Worldbook => 2u8,
            AssetKind::Bundle => 3u8,
        };
        (
            a.discovery_kind,
            kind_rank(a.asset_kind),
            a.target_name.as_str(),
            a.source_url.as_str(),
        )
            .cmp(&(
                b.discovery_kind,
                kind_rank(b.asset_kind),
                b.target_name.as_str(),
                b.source_url.as_str(),
            ))
    });
    results
}

fn lore_key(entry: &crate::domain::stage::LorebookEntry) -> String {
    if !entry.name.trim().is_empty() {
        entry.name.trim().to_string()
    } else if !entry.keys.is_empty() {
        entry.keys.join(",")
    } else {
        entry.id.clone()
    }
}

fn diff_keyed_contents<'a>(
    old_iter: impl Iterator<Item = (String, &'a str)>,
    new_iter: impl Iterator<Item = (String, &'a str)>,
) -> (usize, usize, usize) {
    let old_map: BTreeMap<String, &str> = old_iter.collect();
    let new_map: BTreeMap<String, &str> = new_iter.collect();
    let mut added = 0usize;
    let mut modified = 0usize;
    let mut removed = 0usize;
    for (k, nv) in &new_map {
        match old_map.get(k) {
            None => added += 1,
            Some(ov) if ov != nv => modified += 1,
            _ => {}
        }
    }
    for k in old_map.keys() {
        if !new_map.contains_key(k) {
            removed += 1;
        }
    }
    (added, modified, removed)
}

fn sanitize_path_segment(raw: &str) -> String {
    let mut out: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.is_empty() {
        out.push_str("asset");
    }
    out.truncate(64);
    out
}

fn backup_dir_for(theater_dir: &Path, kind: AssetKind, target_id: &str) -> PathBuf {
    theater_dir
        .join("Backups")
        .join(kind.dir_slug())
        .join(sanitize_path_segment(target_id))
}

/// Write a timestamped pre-update JSON backup and prune older backups beyond `MAX_BACKUPS_PER_ASSET`.
pub fn write_asset_backup(
    theater_dir: &Path,
    kind: AssetKind,
    target_id: &str,
    label: &str,
    version: &str,
    payload: Value,
) -> Result<AssetBackupEntry> {
    let dir = backup_dir_for(theater_dir, kind, target_id);
    std::fs::create_dir_all(&dir)?;
    let now = Utc::now();
    let ts_slug = now.format("%Y%m%d_%H%M%S_%3f").to_string();
    let backup_id = format!("bak_{}_{}", kind.dir_slug(), ts_slug);
    let file_name = format!("{ts_slug}.json");
    let file_path = dir.join(&file_name);
    let envelope = AssetBackupEnvelope {
        backup_id: backup_id.clone(),
        asset_kind: kind,
        target_id: target_id.to_string(),
        label: label.to_string(),
        version: version.to_string(),
        created_at: now.to_rfc3339(),
        payload,
    };
    let bytes = serde_json::to_vec_pretty(&envelope)?;
    std::fs::write(&file_path, &bytes)?;

    // Prune oldest backups beyond ceiling.
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    files.sort();
    while files.len() > MAX_BACKUPS_PER_ASSET {
        if let Some(oldest) = files.first().cloned() {
            let _ = std::fs::remove_file(oldest);
            files.remove(0);
        }
    }

    Ok(AssetBackupEntry {
        backup_id,
        asset_kind: kind,
        target_id: target_id.to_string(),
        label: label.to_string(),
        version: version.to_string(),
        created_at: envelope.created_at,
        file_name,
        size_bytes: bytes.len() as u64,
    })
}

pub fn list_asset_backups(
    theater_dir: &Path,
    kind: AssetKind,
    target_id: &str,
) -> Vec<AssetBackupEntry> {
    let dir = backup_dir_for(theater_dir, kind, target_id);
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for item in rd.flatten() {
        let p = item.path();
        if p.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = std::fs::read(&p) else {
            continue;
        };
        let Ok(env) = serde_json::from_slice::<AssetBackupEnvelope>(&raw) else {
            continue;
        };
        entries.push(AssetBackupEntry {
            backup_id: env.backup_id,
            asset_kind: env.asset_kind,
            target_id: env.target_id,
            label: env.label,
            version: env.version,
            created_at: env.created_at,
            file_name: p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string(),
            size_bytes: raw.len() as u64,
        });
    }
    entries.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    entries
}

pub fn read_asset_backup_payload(
    theater_dir: &Path,
    kind: AssetKind,
    target_id: &str,
    backup_id: &str,
) -> Result<(String, Value)> {
    let dir = backup_dir_for(theater_dir, kind, target_id);
    let rd = std::fs::read_dir(&dir)
        .map_err(|_| AppError::NotFound("该资产暂无可用回滚备份".into()))?;
    for item in rd.flatten() {
        let p = item.path();
        if p.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(raw) = std::fs::read(&p) {
            if let Ok(env) = serde_json::from_slice::<AssetBackupEnvelope>(&raw) {
                if env.backup_id == backup_id {
                    return Ok((env.version, env.payload));
                }
            }
        }
    }
    Err(AppError::NotFound(format!("未找到备份快照 '{backup_id}'")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stage::{
        default_direct_narrative_preset, CharacterVisualKind, LorebookEntry, LorebookPosition,
        LorebookSelectiveLogic, MemoryScope, PromptRole, VoiceBinding,
    };
    use serde_json::json;

    #[test]
    fn manifest_json_parser_supports_bundle_and_single_asset_forms() {
        let bundle_json = r#"{
            "schemaVersion": 1,
            "name": "灰之魔女全家桶",
            "version": "2.1.0",
            "changelog": "新增第 3 章世界书与优化正则",
            "card": { "url": "https://example.com/elaina.png", "version": "2.1.0" },
            "worldbooks": [{ "name": "魔女世界书", "url": "https://example.com/wb.json" }],
            "preset": { "name": "专属预设", "url": "https://example.com/preset.json" }
        }"#;
        let bundle = parse_asset_manifest_json(bundle_json).unwrap();
        assert_eq!(bundle.version, "2.1.0");
        assert!(bundle.card.is_some());
        assert_eq!(bundle.worldbooks.len(), 1);
        assert!(bundle.preset.is_some());

        let single_json = r#"{ "version": "1.4", "url": "https://example.com/wb.json" }"#;
        let single = parse_asset_manifest_json(single_json).unwrap();
        assert_eq!(single.version, "1.4");
        assert_eq!(single.url.as_deref(), Some("https://example.com/wb.json"));
    }

    #[test]
    fn github_release_asset_parser_matches_cards_worldbooks_and_presets() {
        let release = json!({
            "tag_name": "v1.8.0",
            "body": "Bug fixes and new lore entries.",
            "assets": [
                { "name": "heroine_v1.8.png", "browser_download_url": "https://github.com/a/b/releases/download/v1.8.0/heroine_v1.8.png" },
                { "name": "heroine_worldbook.json", "browser_download_url": "https://github.com/a/b/releases/download/v1.8.0/heroine_worldbook.json" },
                { "name": "heroine_preset.json", "browser_download_url": "https://github.com/a/b/releases/download/v1.8.0/heroine_preset.json" }
            ]
        });
        let pick = parse_github_release_assets(&release, AssetKind::Bundle, None).unwrap();
        assert_eq!(pick.tag, "v1.8.0");
        assert_eq!(pick.items.len(), 3);
        assert!(pick.items.iter().any(|(k, _, _)| *k == AssetKind::Card));
        assert!(pick.items.iter().any(|(k, _, _)| *k == AssetKind::Worldbook));
        assert!(pick.items.iter().any(|(k, _, _)| *k == AssetKind::Preset));
    }

    #[test]
    fn in_place_merges_preserve_ids_voice_bindings_and_user_preset_toggles() {
        let existing_card = CharacterCard {
            id: "card_pinned_id".into(),
            name: "艾莉".into(),
            character_version: "1.0".into(),
            source_update_url: Some("https://example.com/manifest.json".into()),
            description: "v1 desc".into(),
            personality: "".into(),
            scenario: "".into(),
            first_mes: "hi v1".into(),
            mes_example: "".into(),
            system_prompt: "".into(),
            creator_notes: "".into(),
            post_history_instructions: "".into(),
            alternate_greetings: vec![],
            tags: vec![],
            visual_kind: CharacterVisualKind::CardAvatar,
            avatar_path: Some("old_avatar.png".into()),
            expression_sprites: BTreeMap::new(),
            voice_binding: Some(VoiceBinding {
                provider: None,
                model: "sbv2_custom".into(),
                language: "ja".into(),
                speaker: Some("0".into()),
                style: None,
                ref_audio_path: None,
            }),
            memory_scope: MemoryScope::CompanionShared,
            lorebook: vec![],
            linked_worldbooks: vec![],
            regex_scripts: vec![],
            tavern_helper_scripts: vec![],
            ruby_analyzer_config: None,
            ..Default::default()
        };
        let mut incoming_card = existing_card.clone();
        incoming_card.id = "card_different_hash".into();
        incoming_card.character_version = "1.1".into();
        incoming_card.description = "v2 desc".into();
        incoming_card.voice_binding = None;
        incoming_card.avatar_path = None;
        incoming_card.memory_scope = MemoryScope::Isolated;

        let (merged_card, card_diff) = merge_card_in_place(&existing_card, incoming_card);
        assert_eq!(merged_card.id, "card_pinned_id");
        assert_eq!(merged_card.character_version, "1.1");
        assert_eq!(merged_card.description, "v2 desc");
        assert!(merged_card.voice_binding.is_some());
        assert_eq!(merged_card.avatar_path.as_deref(), Some("old_avatar.png"));
        assert_eq!(merged_card.memory_scope, MemoryScope::CompanionShared);
        assert!(card_diff.iter().any(|l| l.contains("1.0 → 1.1")));

        let mut existing_preset = default_direct_narrative_preset();
        existing_preset.id = "preset_pinned".into();
        existing_preset.builtin = false;
        existing_preset.prompts[1].enabled = false; // user toggled off typography guide
        existing_preset.sampling.temperature = Some(1.35);

        let mut incoming_preset = default_direct_narrative_preset();
        incoming_preset.id = "preset_new_hash".into();
        incoming_preset.prompts[0].content = "Updated main prompt v2".into();
        incoming_preset.prompts[1].enabled = true;
        incoming_preset.sampling.temperature = Some(0.8);

        let (merged_preset, preset_diff) = merge_preset_in_place(
            &existing_preset,
            incoming_preset,
            PresetMergePolicy::PreserveUserToggles,
        );
        assert_eq!(merged_preset.id, "preset_pinned");
        assert_eq!(merged_preset.prompts[0].content, "Updated main prompt v2");
        assert!(!merged_preset.prompts[1].enabled, "user toggle must be preserved");
        assert_eq!(merged_preset.sampling.temperature, Some(1.35));
        assert!(preset_diff.iter().any(|l| l.contains("1 处自定义开关差异")));

        let wb_old = Worldbook {
            id: "wb_pinned".into(),
            name: "测试世界书".into(),
            description: "".into(),
            scope_tag: String::new(),
            tags: Vec::new(),
            enabled_globally: true,
            use_semantic: false,
            scan_depth: 6,
            max_entries: 16,
            max_chars: 12_000,
            entries: vec![],
            updated_at: "".into(),
        };
        let mut wb_new = wb_old.clone();
        wb_new.id = "wb_new_hash".into();
        wb_new.enabled_globally = false;
        wb_new.entries.push(LorebookEntry {
            id: "e1".into(),
            name: "新词条".into(),
            keys: vec!["k".into()],
            secondary_keys: vec![],
            content: "新设定".into(),
            priority: 10,
            order: 100,
            position: LorebookPosition::AfterChar,
            depth: 4,
            role: PromptRole::System,
            enabled: true,
            constant: false,
            selective: false,
            use_regex: false,
            recursive: true,
            prevent_recursion: false,
            case_sensitive: false,
            match_whole_words: false,
            scan_depth: None,
            selective_logic: LorebookSelectiveLogic::AndAny,
            exclude_recursion: false,
            sticky: None,
            cooldown: None,
            delay: None,
            use_probability: false,
            probability: 100,
            group: String::new(),
            group_weight: 100,
            outlet_name: None,
            delay_until_recursion: None,
            extensions: None,
        });
        let (merged_wb, wb_diff) = merge_worldbook_in_place(&wb_old, wb_new);
        assert_eq!(merged_wb.id, "wb_pinned");
        assert!(merged_wb.enabled_globally);
        assert_eq!(merged_wb.scan_depth, 6);
        assert_eq!(merged_wb.entries.len(), 1);
        assert!(wb_diff.iter().any(|l| l.contains("+1 新增")));
    }

    #[test]
    fn ssrf_guard_rejects_local_private_and_file_urls() {
        assert!(validate_public_http_url("file:///C:/Windows/win.ini").is_err());
        assert!(validate_public_http_url("http://127.0.0.1:8080/card.png").is_err());
        assert!(validate_public_http_url("http://localhost/manifest.json").is_err());
        assert!(validate_public_http_url("http://192.168.1.10/wb.json").is_err());
        assert!(validate_public_http_url("http://169.254.169.254/latest/meta-data").is_err());
        assert!(validate_public_http_url("http://100.64.0.1/cgnat.json").is_err());
        assert!(validate_public_http_url("http://198.18.0.1/bench.json").is_err());
        assert!(validate_public_http_url("http://[::ffff:127.0.0.1]/v6mapped.json").is_err());
        assert!(validate_public_http_url("https://raw.githubusercontent.com/org/repo/main/update.json").is_ok());

        // Verify pinned hop client builder accepts validated public SocketAddr list
        let pinned = [std::net::SocketAddr::new(
            IpAddr::V4(std::net::Ipv4Addr::new(93, 184, 216, 34)),
            443,
        )];
        assert!(build_pinned_hop_client("example.com", &pinned).is_ok());
    }

    #[test]
    fn backups_write_list_prune_and_read_roundtrip() {
        let dir = std::env::temp_dir().join(format!("elaina_updater_bak_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bak = write_asset_backup(
            &dir,
            AssetKind::Worldbook,
            "wb_test",
            "测试世界书",
            "1.0",
            json!({ "id": "wb_test", "name": "测试世界书" }),
        )
        .unwrap();
        let list = list_asset_backups(&dir, AssetKind::Worldbook, "wb_test");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].backup_id, bak.backup_id);

        let (ver, payload) =
            read_asset_backup_payload(&dir, AssetKind::Worldbook, "wb_test", &bak.backup_id)
                .unwrap();
        assert_eq!(ver, "1.0");
        assert_eq!(payload["id"], "wb_test");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn manifest_json_parser_supports_hemini_relative_file_and_array_changelog() {
        let hemini_manifest = r#"{
            "name": "Hemini",
            "version": "1.1.6",
            "file": "Hemini-1.1.6.json",
            "sha256": "deadbeef",
            "changelog": [
                "优化思维链防闪屏规则",
                "修复流式正则在长段落中的边界匹配"
            ],
            "releaseUrl": "https://github.com/360478712scy-gif/Hemini/releases/tag/v1.1.6"
        }"#;
        let parsed = parse_asset_manifest_json(hemini_manifest).expect("hemini manifest parses");
        assert_eq!(parsed.version, "1.1.6");
        assert_eq!(parsed.url, None);
        assert_eq!(parsed.file.as_deref(), Some("Hemini-1.1.6.json"));
        assert_eq!(
            parsed.changelog,
            "优化思维链防闪屏规则\n修复流式正则在长段落中的边界匹配"
        );

        let resolved = resolve_manifest_asset_url(
            "https://raw.githubusercontent.com/360478712scy-gif/Hemini/main/manifest.json",
            parsed.url.as_deref(),
            parsed.file.as_deref(),
        );
        assert_eq!(
            resolved.as_deref(),
            Some("https://raw.githubusercontent.com/360478712scy-gif/Hemini/main/Hemini-1.1.6.json")
        );
    }

    #[test]
    fn discover_updatable_assets_classifies_direct_reference_and_excludes_media_cdns() {
        use crate::domain::stage::{PromptBlock, RegexScript, TavernHelperScript};

        // Preset 1: Hemini-1.1.5 (Direct ManifestJson via embedded UPDATE_REPO + font credit excluded)
        let mut hemini = default_direct_narrative_preset();
        hemini.id = "preset_hemini".into();
        hemini.name = "Hemini-1.1.5".into();
        hemini.builtin = false;
        hemini.tavern_helper_scripts.push(TavernHelperScript {
            id: "s1".into(),
            name: "Hemini Panel".into(),
            content: "const PRESET_VER = '1.1.5';\nconst UPDATE_REPO = '360478712scy-gif/Hemini';\nconst UPDATE_BRANCH = 'main';\n// font https://github.com/indestructible-type/Bodoni\nfetch('manifest.json');".into(),
            info: String::new(),
            enabled: false,
            buttons: vec![],
            data_json: None,
        });

        // Preset 2: 命定之诗 Prime-1.18 (Reference companion repo via versioned jsDelivr)
        let mut mingding = default_direct_narrative_preset();
        mingding.id = "preset_mingding".into();
        mingding.name = "命定之诗 Prime-1.18".into();
        mingding.builtin = false;
        mingding.tavern_helper_scripts.push(TavernHelperScript {
            id: "s2".into(),
            name: "预设助手".into(),
            content: "const url = `https://cdn.jsdelivr.net/gh/rhys-3/destined-journey-assistant@v${version}/dist/destined-journey-assistant.js`;".into(),
            info: String::new(),
            enabled: false,
            buttons: vec![],
            data_json: None,
        });

        // Preset 3: Ny-Gemini (Reference Rentry page)
        let mut ny = default_direct_narrative_preset();
        ny.id = "preset_ny".into();
        ny.name = "Ny-Gemini-1.4.6_SogonSigon".into();
        ny.builtin = false;
        ny.prompts.push(PromptBlock {
            id: "p_ny".into(),
            name: "使用介绍".into(),
            identifier: "ny_info".into(),
            role: PromptRole::System,
            content: "官方说明与发布页：https://rentry.org/ny-jailbreak".into(),
            enabled: false,
            marker: false,
            injection_position: crate::domain::stage::InjectionPosition::Relative,
            injection_depth: 0,
            injection_order: 100,
            forbid_overrides: false,
        });

        // Card 1: Direct manifest card (already subscribed)
        let make_card = |id: &str, name: &str| CharacterCard {
            id: id.into(),
            name: name.into(),
            character_version: String::new(),
            source_update_url: None,
            description: String::new(),
            personality: String::new(),
            scenario: String::new(),
            first_mes: String::new(),
            mes_example: String::new(),
            system_prompt: String::new(),
            creator_notes: String::new(),
            post_history_instructions: String::new(),
            alternate_greetings: vec![],
            tags: vec![],
            visual_kind: CharacterVisualKind::CardAvatar,
            avatar_path: None,
            expression_sprites: BTreeMap::new(),
            voice_binding: None,
            memory_scope: MemoryScope::Isolated,
            lorebook: vec![],
            linked_worldbooks: vec![],
            regex_scripts: vec![],
            tavern_helper_scripts: vec![],
            ruby_analyzer_config: None,
            ..Default::default()
        };

        let mut direct_card = make_card("card_direct", "魔女测试卡");
        direct_card.character_version = "2.0".into();
        direct_card.source_update_url = Some("https://example.com/witch/manifest.json".into());

        // Card 2: 海棠重置复仇版 (Reference tanuki-phone + excluded sprite CDN)
        let mut haitang = make_card("card_haitang", "海棠重置复仇版·状态栏版");
        haitang.character_version = "1.0".into();
        haitang.tavern_helper_scripts.push(TavernHelperScript {
            id: "th_phone".into(),
            name: "狸猫机".into(),
            content: "fetch('https://api.github.com/repos/fannnnnnn5822/tanuki-phone/commits/main'); const img = 'https://testingcf.jsdelivr.net/gh/a602734118-oss/haitang@main/ava_gu_haitang.png';".into(),
            info: String::new(),
            enabled: true,
            buttons: vec![],
            data_json: None,
        });

        // Card 3: 绝望世界魅魔 (Reference version list txt + excluded portrait PNGs)
        let mut succubus = make_card("card_succubus", "在堕落世界中我能找到自己的魅魔吗");
        succubus.regex_scripts.push(RegexScript {
            id: "rx1".into(),
            name: "立绘".into(),
            enabled: true,
            find_regex: "x".into(),
            replace_string: "https://st-card-images-3sl.pages.dev/%E7%BB%9D%E6%9C%9B%E4%B8%96%E7%95%8C%E9%AD%85%E9%AD%94/%E7%AB%8B%E7%BB%98%E7%89%88%E6%9C%AC%E8%A1%A8.txt https://st-card-images-3sl.pages.dev/绝望世界魅魔/pic1.png".into(),
            placement: vec![],
            markdown_only: true,
            prompt_only: false,
            run_on_edit: false,
            min_depth: None,
            max_depth: None,
            trim_strings: vec![],
            substitute_regex: 0,
        });

        // Card 4: Pure media & MVU-lib noise card (MUST yield 0 matches)
        let mut media_only = make_card("card_media_noise", "放开那女妖");
        media_only.creator_notes = "https://discord.com/channels/1/2 https://files.catbox.moe/a.png https://cdn.jsdelivr.net/gh/zhang7410852-ctrl/fangkainanvyao@main/ https://raw.githubusercontent.com/xuanyuy2019-ops/Image/main/music https://testingcf.jsdelivr.net/gh/MagicalAstrogy/MagVarUpdate/artifact/bundle.js https://testingcf.jsdelivr.net/gh/StageDog/tavern_resource/dist/util/mvu_zod.js http://localhost:5500/index.html".into();

        let existing_sub = TheaterAssetSubscription {
            id: "sub_1".into(),
            name: "魔女测试卡".into(),
            asset_kind: AssetKind::Card,
            target_id: "card_direct".into(),
            linked_worldbook_ids: vec![],
            linked_preset_id: None,
            source_kind: UpdateSourceKind::ManifestJson,
            source: "https://example.com/witch/manifest.json".into(),
            mirror_prefix: None,
            asset_pattern: None,
            installed_version: "2.0".into(),
            installed_sha256: String::new(),
            etag: None,
            last_modified: None,
            preset_merge_policy: PresetMergePolicy::PreserveUserToggles,
            auto_check: true,
            last_checked_at: None,
            last_updated_at: None,
            latest_version: None,
            latest_changelog: None,
            has_update: false,
            last_error: None,
        };

        let items = discover_updatable_assets(
            &[direct_card, haitang, succubus, media_only],
            &[],
            &[default_direct_narrative_preset(), hemini, mingding, ny],
            &[existing_sub],
        );

        // Verify Hemini direct match
        let h_item = items
            .iter()
            .find(|i| i.target_id == "preset_hemini")
            .expect("Hemini discovered");
        assert_eq!(h_item.asset_kind, AssetKind::Preset);
        assert_eq!(h_item.discovery_kind, DiscoveryKind::Direct);
        assert_eq!(h_item.source_type, UpdateSourceKind::ManifestJson);
        assert_eq!(h_item.current_version, "1.1.5");
        assert_eq!(
            h_item.source_url,
            "https://raw.githubusercontent.com/360478712scy-gif/Hemini/main/manifest.json"
        );
        assert!(!h_item.already_subscribed);
        assert_eq!(
            items.iter().filter(|i| i.target_id == "preset_hemini").count(),
            1,
            "Bodoni font credit must be excluded"
        );

        // Verify direct card marked alreadySubscribed
        let c_direct = items
            .iter()
            .find(|i| i.target_id == "card_direct")
            .expect("direct card discovered");
        assert_eq!(c_direct.discovery_kind, DiscoveryKind::Direct);
        assert!(c_direct.already_subscribed);

        // Verify reference items
        let md_item = items
            .iter()
            .find(|i| i.target_id == "preset_mingding")
            .expect("命定之诗 discovered");
        assert_eq!(md_item.discovery_kind, DiscoveryKind::Reference);
        assert_eq!(md_item.source_type, UpdateSourceKind::GithubRelease);
        assert_eq!(md_item.source_url, "https://github.com/rhys-3/destined-journey-assistant");

        let ny_item = items
            .iter()
            .find(|i| i.target_id == "preset_ny")
            .expect("Ny-Gemini discovered");
        assert_eq!(ny_item.discovery_kind, DiscoveryKind::Reference);
        assert_eq!(ny_item.source_url, "https://rentry.org/ny-jailbreak");

        let ht_item = items
            .iter()
            .find(|i| i.target_id == "card_haitang")
            .expect("海棠 tanuki-phone discovered");
        assert_eq!(ht_item.discovery_kind, DiscoveryKind::Reference);
        assert_eq!(ht_item.source_url, "https://github.com/fannnnnnn5822/tanuki-phone");
        assert_eq!(items.iter().filter(|i| i.target_id == "card_haitang").count(), 1);

        let suc_item = items
            .iter()
            .find(|i| i.target_id == "card_succubus")
            .expect("绝望世界魅魔 manifest txt discovered");
        assert_eq!(suc_item.discovery_kind, DiscoveryKind::Reference);
        assert!(suc_item.source_url.ends_with("%E7%AB%8B%E7%BB%98%E7%89%88%E6%9C%AC%E8%A1%A8.txt"));

        // Verify media/MVU-only card produced ZERO results
        assert!(
            items.iter().all(|i| i.target_id != "card_media_noise"),
            "media/Discord/MVU-lib CDNs must be strictly excluded"
        );

        // Verify exact camelCase JSON wire format
        let wire = serde_json::to_value(h_item).unwrap();
        assert_eq!(wire["assetKind"], json!("preset"));
        assert_eq!(wire["targetId"], json!("preset_hemini"));
        assert_eq!(wire["targetName"], json!("Hemini-1.1.5"));
        assert_eq!(wire["currentVersion"], json!("1.1.5"));
        assert_eq!(wire["discoveryKind"], json!("direct"));
        assert_eq!(wire["sourceType"], json!("manifest_json"));
        assert_eq!(
            wire["sourceUrl"],
            json!("https://raw.githubusercontent.com/360478712scy-gif/Hemini/main/manifest.json")
        );
        assert!(wire["label"].is_string());
        assert_eq!(wire["alreadySubscribed"], json!(false));
    }

    #[test]
    fn discover_updatable_assets_suppresses_bundled_js_vendor_false_positives() {
        use crate::domain::stage::{RegexScript, TavernHelperScript};

        let make_card = |id: &str, name: &str| CharacterCard {
            id: id.into(),
            name: name.into(),
            character_version: String::new(),
            source_update_url: None,
            description: String::new(),
            personality: String::new(),
            scenario: String::new(),
            first_mes: String::new(),
            mes_example: String::new(),
            system_prompt: String::new(),
            creator_notes: String::new(),
            post_history_instructions: String::new(),
            alternate_greetings: vec![],
            tags: vec![],
            visual_kind: CharacterVisualKind::CardAvatar,
            avatar_path: None,
            expression_sprites: BTreeMap::new(),
            voice_binding: None,
            memory_scope: MemoryScope::Isolated,
            lorebook: vec![],
            linked_worldbooks: vec![],
            regex_scripts: vec![],
            tavern_helper_scripts: vec![],
            ruby_analyzer_config: None,
            ..Default::default()
        };

        // Simulates 肉炉鼎's offline MVU bundled JS + <script> block with npm URLs & NLKASHEI/MVU-offline
        let mut bundled_card = make_card("card_rouluding", "肉炉鼎");
        bundled_card.tavern_helper_scripts.push(TavernHelperScript {
            id: "th_mvu".into(),
            name: "MVU(肉炉鼎)".into(),
            content: r#"
                /*! vue https://github.com/vuejs/core */
                /*! zod https://github.com/colinhacks/zod */
                /*! anthropic https://github.com/anthropics/anthropic-sdk-typescript */
                /*! openai https://github.com/openai/openai-node */
                /*! google https://github.com/googleapis/js-genai */
                /*! lodash https://github.com/lodash/lodash */
                /*! klona https://github.com/lukeed/klona */
                /*! yaml https://github.com/eemeli/yaml */
                /*! json5 https://github.com/json5/json5 */
                /*! mathjs https://github.com/josdejong/mathjs */
                /*! random dep https://github.com/some-random-vendor/bundled-helper */
                const mvu = "https://cdn.jsdelivr.net/gh/NLKASHEI/MVU-offline@v1.0.1/mvu_bundle_full.js";
            "#
            .into(),
            info: String::new(),
            enabled: true,
            buttons: vec![],
            data_json: None,
        });
        bundled_card.regex_scripts.push(RegexScript {
            id: "rx_inline_js".into(),
            name: "内联脚本".into(),
            enabled: true,
            find_regex: "x".into(),
            replace_string: "<div>状态栏</div><script>/* https://github.com/vuejs/core https://github.com/unknown-vendor/inline-dep */</script>".into(),
            placement: vec![],
            markdown_only: true,
            prompt_only: false,
            run_on_edit: false,
            min_depth: None,
            max_depth: None,
            trim_strings: vec![],
            substitute_regex: 0,
        });

        let mut jiagui = make_card("card_jiagui", "家规");
        jiagui.tavern_helper_scripts.push(TavernHelperScript {
            id: "th_jg".into(),
            name: "MVU offline".into(),
            content: "import('https://testingcf.jsdelivr.net/gh/NLKASHEI/MVU-offline@v1.0.1/mvu_bundle_full.js');".into(),
            info: String::new(),
            enabled: true,
            buttons: vec![],
            data_json: None,
        });

        let items = discover_updatable_assets(&[bundled_card, jiagui], &[], &[], &[]);
        assert!(
            items.is_empty(),
            "bundled JS npm deps & NLKASHEI/MVU-offline must produce 0 hits, got: {items:#?}"
        );
    }

    #[test]
    fn discover_updatable_assets_detects_remote_cdn_concat_manifest_workshops_discord_and_worldbooks()
    {
        use crate::domain::stage::{
            LorebookEntry, LorebookPosition, LorebookSelectiveLogic, PromptRole, RegexScript,
            TavernHelperScript,
        };

        let make_card = |id: &str, name: &str| CharacterCard {
            id: id.into(),
            name: name.into(),
            character_version: String::new(),
            source_update_url: None,
            description: String::new(),
            personality: String::new(),
            scenario: String::new(),
            first_mes: String::new(),
            mes_example: String::new(),
            system_prompt: String::new(),
            creator_notes: String::new(),
            post_history_instructions: String::new(),
            alternate_greetings: vec![],
            tags: vec![],
            visual_kind: CharacterVisualKind::CardAvatar,
            avatar_path: None,
            expression_sprites: BTreeMap::new(),
            voice_binding: None,
            memory_scope: MemoryScope::Isolated,
            lorebook: vec![],
            linked_worldbooks: vec![],
            regex_scripts: vec![],
            tavern_helper_scripts: vec![],
            ruby_analyzer_config: None,
            ..Default::default()
        };

        // 1. 命定之诗与黄昏之歌v4.3: CDN roots template with `{version}`
        let mut poem = make_card("card_poem", "命定之诗与黄昏之歌v4.3");
        poem.tavern_helper_scripts.push(TavernHelperScript {
            id: "th_poem".into(),
            name: "【命定之诗】mvu zod".into(),
            content: r#"var config = {"key":"命定之诗","roots":["https://cdn.poem-of-destiny.com/assets/{version}"],"version":"1.2.2","variable":"资源版本"};"#.into(),
            info: String::new(),
            enabled: true,
            buttons: vec![],
            data_json: None,
        });

        // 2. 魅魔牢狱: JS-concatenated pages.dev + 立绘版本表.txt
        let mut prison = make_card("card_prison", "魅魔牢狱");
        prison.regex_scripts.push(RegexScript {
            id: "rx_prison".into(),
            name: "状态栏界面".into(),
            enabled: true,
            find_regex: "x".into(),
            replace_string: r#"
                <script>
                  var PC_BASE_ML = 'https://st-card-images-3sl.pages.dev/%E9%AD%85%E9%AD%94%E7%89%A2%E7%8B%B1/';
                  var PC_MANIFESTS = [
                    PC_BASE_ML + '%E7%AB%8B%E7%BB%98%E7%89%88%E6%9C%AC%E8%A1%A8.txt'
                  ];
                </script>
            "#
            .into(),
            placement: vec![],
            markdown_only: true,
            prompt_only: false,
            run_on_edit: false,
            min_depth: None,
            max_depth: None,
            trim_strings: vec![],
            substitute_regex: 0,
        });

        // 3. -玄牝学院1.01: active workers.dev workshop (skipping LEGACY_DEAD & placeholder xxx)
        let mut xuanpin = make_card("card_xuanpin", "-玄牝学院1.01");
        xuanpin.regex_scripts.push(RegexScript {
            id: "rx_xp".into(),
            name: "开局首页".into(),
            enabled: true,
            find_regex: "x".into(),
            replace_string: r#"
                const DEFAULT_GATEWAY = 'https://xuanpin-workshop-worker.hunmeng-wk.workers.dev';
                const LEGACY_DEAD_GATEWAY = 'https://xuanpin-workshop-worker.menghun.workers.dev';
                <input placeholder="https://xuanpin-workshop-worker.xxx.workers.dev">
            "#
            .into(),
            placement: vec![],
            markdown_only: true,
            prompt_only: false,
            run_on_edit: false,
            min_depth: None,
            max_depth: None,
            trim_strings: vec![],
            substitute_regex: 0,
        });

        // 4. 道家仙子美母: workshop Supabase + Discord thread
        let mut daojia = make_card("card_daojia", "道家仙子美母");
        daojia.regex_scripts.push(RegexScript {
            id: "rx_dj0".into(),
            name: "状态栏".into(),
            enabled: true,
            find_regex: "x".into(),
            replace_string: r#"<div>创意工坊</div><script>const WS_API_URL = "https://zcfqthrnbiwqqmwkjjfs.supabase.co";</script>"#.into(),
            placement: vec![],
            markdown_only: true,
            prompt_only: false,
            run_on_edit: false,
            min_depth: None,
            max_depth: None,
            trim_strings: vec![],
            substitute_regex: 0,
        });
        daojia.regex_scripts.push(RegexScript {
            id: "rx_dj1".into(),
            name: "开场白".into(),
            enabled: true,
            find_regex: "x".into(),
            replace_string: r#"<a href="https://discord.com/channels/1134557553011998840/1433817950590079027">大宝工坊频道</a>"#.into(),
            placement: vec![],
            markdown_only: true,
            prompt_only: false,
            run_on_edit: false,
            min_depth: None,
            max_depth: None,
            trim_strings: vec![],
            substitute_regex: 0,
        });

        // 5. 艳母的荒诞赌约V0.31: Discord thread inside `card.personality` + excluded Discord CDN attachments
        let mut yanmu = make_card("card_yanmu", "艳母的荒诞赌约V0.31");
        yanmu.personality = "写卡预设：https://discord.com/channels/1134557553011998840/1436581369558994974\n图床：https://cdn.discordapp.com/attachments/1134557553011998840/999999999999999999/pic.png https://media.discordapp.net/attachments/1134557553011998840/888888888888888888/bg.webp".into();

        // 6. Future-proof standalone Worldbook with version.json + gitgud.io + gitee.com
        let wb = Worldbook {
            id: "wb_future".into(),
            name: "星界词典 v2.0".into(),
            description: "自动清单：https://example.com/astral/version.json\n镜像发布：https://gitee.com/astral-team/lorebook/releases\n上游：https://gitgud.io/astral-team/lorebook/-/releases".into(),
            scope_tag: String::new(),
            tags: Vec::new(),
            enabled_globally: false,
            use_semantic: false,
            scan_depth: 4,
            max_entries: 16,
            max_chars: 12_000,
            entries: vec![LorebookEntry {
                id: "e1".into(),
                name: "meta".into(),
                keys: vec!["meta".into()],
                secondary_keys: vec![],
                content: "讨论帖：https://discord.com/channels/1134557553011998840/1454645469266444445".into(),
                priority: 10,
                order: 100,
                position: LorebookPosition::AfterChar,
                depth: 4,
                role: PromptRole::System,
                enabled: true,
                constant: false,
                selective: false,
                use_regex: false,
                recursive: false,
                prevent_recursion: false,
                case_sensitive: false,
                match_whole_words: false,
                scan_depth: None,
                selective_logic: LorebookSelectiveLogic::AndAny,
                exclude_recursion: false,
                sticky: None,
                cooldown: None,
                delay: None,
                use_probability: false,
                probability: 100,
                group: String::new(),
                group_weight: 100,
                outlet_name: None,
                delay_until_recursion: None,
                extensions: None,
            }],
            updated_at: String::new(),
        };

        let items = discover_updatable_assets(&[poem, prison, xuanpin, daojia, yanmu], &[wb], &[], &[]);

        // Poem CDN check
        let poem_hit = items
            .iter()
            .find(|i| i.target_id == "card_poem")
            .expect("命定之诗 CDN detected");
        assert_eq!(poem_hit.discovery_kind, DiscoveryKind::Reference);
        assert_eq!(poem_hit.source_url, "https://cdn.poem-of-destiny.com/assets/1.2.2");
        assert_eq!(poem_hit.label, "远端前端与脚本源（自动热载）");

        // 魅魔牢狱 concatenated pages.dev manifest check
        let prison_hit = items
            .iter()
            .find(|i| i.target_id == "card_prison")
            .expect("魅魔牢狱 manifest detected");
        assert_eq!(prison_hit.discovery_kind, DiscoveryKind::Reference);
        assert_eq!(
            prison_hit.source_url,
            "https://st-card-images-3sl.pages.dev/%E9%AD%85%E9%AD%94%E7%89%A2%E7%8B%B1/%E7%AB%8B%E7%BB%98%E7%89%88%E6%9C%AC%E8%A1%A8.txt"
        );
        assert_eq!(prison_hit.label, "远端立绘版本表");

        // -玄牝学院1.01 workers.dev check (exactly 1 active URL, dead & xxx excluded)
        let xp_hits: Vec<_> = items.iter().filter(|i| i.target_id == "card_xuanpin").collect();
        assert_eq!(xp_hits.len(), 1, "expected only active workshop worker, got: {xp_hits:#?}");
        assert_eq!(xp_hits[0].discovery_kind, DiscoveryKind::Reference);
        assert_eq!(
            xp_hits[0].source_url,
            "https://xuanpin-workshop-worker.hunmeng-wk.workers.dev"
        );

        // 道家仙子美母: Supabase workshop + Discord thread
        let dj_hits: Vec<_> = items.iter().filter(|i| i.target_id == "card_daojia").collect();
        assert_eq!(dj_hits.len(), 2, "expected workshop supabase + discord thread, got: {dj_hits:#?}");
        assert!(dj_hits.iter().any(|i| {
            i.discovery_kind == DiscoveryKind::Reference
                && i.source_url == "https://zcfqthrnbiwqqmwkjjfs.supabase.co"
        }));
        assert!(dj_hits.iter().any(|i| {
            i.discovery_kind == DiscoveryKind::Reference
                && i.source_url == "https://discord.com/channels/1134557553011998840/1433817950590079027"
                && i.label == "类脑 / Discord 原帖（需手动查看）"
        }));

        // 艳母的荒诞赌约V0.31: personality Discord thread detected, CDN attachments excluded
        let ym_hits: Vec<_> = items.iter().filter(|i| i.target_id == "card_yanmu").collect();
        assert_eq!(ym_hits.len(), 1, "Discord CDN attachments must stay excluded, got: {ym_hits:#?}");
        assert_eq!(ym_hits[0].discovery_kind, DiscoveryKind::Reference);
        assert_eq!(
            ym_hits[0].source_url,
            "https://discord.com/channels/1134557553011998840/1436581369558994974"
        );
        assert_eq!(ym_hits[0].label, "类脑 / Discord 原帖（需手动查看）");

        // Standalone worldbook future-proofing: version.json (Direct) + gitgud/gitee/discord (Reference)
        let wb_hits: Vec<_> = items.iter().filter(|i| i.target_id == "wb_future").collect();
        assert_eq!(wb_hits.len(), 4, "expected 4 worldbook hits, got: {wb_hits:#?}");
        assert!(wb_hits.iter().all(|i| i.asset_kind == AssetKind::Worldbook));
        assert!(wb_hits.iter().any(|i| {
            i.discovery_kind == DiscoveryKind::Direct
                && i.source_type == UpdateSourceKind::ManifestJson
                && i.source_url == "https://example.com/astral/version.json"
        }));
        assert!(wb_hits.iter().any(|i| {
            i.discovery_kind == DiscoveryKind::Reference
                && i.source_url == "https://gitee.com/astral-team/lorebook/releases"
        }));
        assert!(wb_hits.iter().any(|i| {
            i.discovery_kind == DiscoveryKind::Reference
                && i.source_url == "https://gitgud.io/astral-team/lorebook/-/releases"
        }));
        assert!(wb_hits.iter().any(|i| {
            i.discovery_kind == DiscoveryKind::Reference
                && i.source_url == "https://discord.com/channels/1134557553011998840/1454645469266444445"
        }));
    }
}
