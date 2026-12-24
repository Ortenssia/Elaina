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
use std::time::Duration;

use chrono::Utc;
use reqwest::header::{ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED, LOCATION, USER_AGENT};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::domain::stage::{CharacterCard, TheaterPreset, Worldbook};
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
    pub url: String,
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
    #[serde(default)]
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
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
    let has_any_asset = manifest.card.is_some()
        || !manifest.worldbooks.is_empty()
        || manifest.preset.is_some()
        || !manifest.regex_scripts.is_empty()
        || manifest
            .url
            .as_deref()
            .is_some_and(|u| !u.trim().is_empty());
    if !has_any_asset {
        return Err(AppError::Parse(
            "更新清单 Manifest 未声明任何 card / worldbooks / preset / url 资产".into(),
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
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || (v4.octets()[0] == 100 && (v4.octets()[1] & 0b1100_0000) == 64)
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (v6.segments()[0] & 0xfe00) == 0xfc00
                || (v6.segments()[0] & 0xffc0) == 0xfe80
                || v6.to_ipv4_mapped().is_some_and(|v4| is_forbidden_ip(IpAddr::V4(v4)))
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

async fn validate_resolved_host_ips(url: &reqwest::Url) -> Result<()> {
    let raw_host = url
        .host_str()
        .ok_or_else(|| AppError::Parse("更新地址缺少主机名".into()))?;
    let host = raw_host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = host.parse::<IpAddr>() {
        if is_forbidden_ip(ip) {
            return Err(AppError::PermissionDenied(format!(
                "安全拦截：禁止访问回环或私网 IP '{ip}'"
            )));
        }
        return Ok(());
    }
    let port = url.port_or_known_default().unwrap_or(443);
    let addrs = tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| AppError::Other(format!("DNS 解析更新主机 '{host}' 失败: {e}")))?;
    let mut checked_any = false;
    for addr in addrs {
        checked_any = true;
        if is_forbidden_ip(addr.ip()) {
            return Err(AppError::PermissionDenied(format!(
                "安全拦截：域名 '{host}' 解析到了内网/回环地址 {}",
                addr.ip()
            )));
        }
    }
    if !checked_any {
        return Err(AppError::Other(format!("DNS 未返回主机 '{host}' 的有效地址")));
    }
    Ok(())
}

/// SSRF-hardened HTTP(S) GET with per-redirect DNS IP validation, bounded size, and ETag/Last-Modified.
pub async fn fetch_remote_bytes_ssrf_safe(
    raw_url: &str,
    max_bytes: usize,
    etag: Option<&str>,
    last_modified: Option<&str>,
    extra_accept: Option<&str>,
) -> Result<FetchedPayload> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(REMOTE_TIMEOUT_SECS))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| AppError::Other(format!("构建更新 HTTP 客户端失败: {e}")))?;

    let mut current_url = validate_public_http_url(raw_url)?;
    for hop in 0..=MAX_REDIRECT_HOPS {
        validate_resolved_host_ips(&current_url).await?;
        let mut req = client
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
    incoming.updated_at = Utc::now().to_rfc3339();
    (incoming, diff)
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
        assert!(validate_public_http_url("https://raw.githubusercontent.com/org/repo/main/update.json").is_ok());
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
}
