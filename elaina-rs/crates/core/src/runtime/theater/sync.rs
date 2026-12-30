//! Conflict-free Story-Tree bidirectional sync engine for PC ↔ Android Theater.
//!
//! Three-layer delta synchronization:
//! 1. Config bundle: presets, worldbooks, global regex scripts, personas, and
//!    opt-in provider API configs (`include_api_keys == true`).
//! 2. Story-tree sessions: CRDT set-union over `story_nodes` by `node.id` so
//!    offline edits on both PC and Android preserve both branches without data loss.
//! 3. On-demand SHA-256 resources: cards and metadata-stripped PNG avatars
//!    (stripping dead `tEXt`/`zTXt`/`iTXt` Chara Card chunks without re-encoding pixels).
//!
//! Supports two pluggable transports:
//! - LAN / Tailscale direct PC HTTP peer (`sync_with_lan_peer`)
//! - Cloud WebDAV delta sync (`sync_with_webdav`, works when PC is powered off)

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Utc};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::*;
use crate::domain::stage::{
    merge_mind_journals, TavernHelperScript, TheaterCardWorldLawsCache,
    TheaterPersonaAnalyzerConfig, WorldCuratedRule,
};
use crate::infra::loader::config::{
    load_or_create_runtime_config, load_runtime_config, runtime_config_write_lock,
    save_runtime_config_to, ModelRoute, ProviderConfig, TravelerConfig,
};

pub const DEFAULT_SYNC_LAN_PORT: u16 = 17865;
pub const MAX_SYNC_ASSET_BYTES: u64 = 16 * 1024 * 1024;
const MAX_SYNC_GALLERY_FILES_PER_CARD: usize = 200;
const SYNC_CONFIG_FILE: &str = "sync_config.json";
const WEBDAV_SYNC_ROOT: &str = "elaina-theater-sync";

fn default_lan_port() -> u16 {
    DEFAULT_SYNC_LAN_PORT
}

fn random_hex(num_bytes: usize) -> String {
    let mut buf = vec![0u8; num_bytes];
    let rng = SystemRandom::new();
    if rng.fill(&mut buf).is_err() {
        // Fallback entropy using timestamp + protocol id if OS RNG fails.
        let fallback = format!("{}-{}", Utc::now().timestamp_nanos_opt().unwrap_or(0), new_protocol_id("sync"));
        let digest = Sha256::digest(fallback.as_bytes());
        buf.copy_from_slice(&digest[..num_bytes.min(digest.len())]);
    }
    let mut out = String::with_capacity(num_bytes * 2);
    for b in buf {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn generate_device_id() -> String {
    format!("dev_{}", random_hex(8))
}

fn generate_lan_token() -> String {
    random_hex(16)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Zero-heap-allocation streaming `std::io::Write` adapter over `Sha256` with a small
/// stack buffer to batch tiny JSON punctuation writes (`"`, `,`, `:`, `{`, `}`).
struct Sha256Writer {
    hasher: Sha256,
    buf: [u8; 4096],
    len: usize,
}

impl Sha256Writer {
    #[inline]
    fn new() -> Self {
        Self {
            hasher: Sha256::new(),
            buf: [0u8; 4096],
            len: 0,
        }
    }

    #[inline]
    fn flush_buf(&mut self) {
        if self.len > 0 {
            self.hasher.update(&self.buf[..self.len]);
            self.len = 0;
        }
    }

    fn finalize_hex(mut self) -> String {
        self.flush_buf();
        let digest = self.hasher.finalize();
        let mut out = String::with_capacity(64);
        for b in digest {
            use std::fmt::Write;
            let _ = write!(&mut out, "{b:02x}");
        }
        out
    }
}

impl std::io::Write for Sha256Writer {
    #[inline]
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if data.len() >= self.buf.len() {
            self.flush_buf();
            self.hasher.update(data);
        } else {
            if self.len + data.len() > self.buf.len() {
                self.flush_buf();
            }
            self.buf[self.len..self.len + data.len()].copy_from_slice(data);
            self.len += data.len();
        }
        Ok(data.len())
    }

    #[inline]
    fn flush(&mut self) -> std::io::Result<()> {
        self.flush_buf();
        Ok(())
    }
}

pub(super) fn sha256_json<T: Serialize>(value: &T) -> String {
    let mut writer = Sha256Writer::new();
    match serde_json::to_writer(&mut writer, value) {
        Ok(()) => writer.finalize_hex(),
        Err(_) => String::new(),
    }
}

fn is_false_flag(v: &bool) -> bool {
    !*v
}

/// Zero-clone serialization view of `CharacterCard` with `avatar_path` omitted (`None`).
///
/// Field order and `serde` attributes MUST remain 100% identical to `CharacterCard` so
/// `canonical_card_sha256` produces a byte-for-byte identical SHA-256 digest without
/// deep-cloning multi-MB cards.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CanonicalCardRef<'a> {
    id: &'a str,
    name: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    character_version: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_update_url: Option<&'a str>,
    description: &'a str,
    personality: &'a str,
    scenario: &'a str,
    first_mes: &'a str,
    mes_example: &'a str,
    system_prompt: &'a str,
    creator_notes: &'a str,
    post_history_instructions: &'a str,
    alternate_greetings: &'a [String],
    tags: &'a [String],
    visual_kind: CharacterVisualKind,
    // `avatar_path` intentionally omitted (matches `avatar_path: None` with `skip_serializing_if = "Option::is_none"`).
    expression_sprites: &'a BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    voice_binding: Option<&'a VoiceBinding>,
    memory_scope: MemoryScope,
    lorebook: &'a [LorebookEntry],
    linked_worldbooks: &'a [String],
    regex_scripts: &'a [RegexScript],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    tavern_helper_scripts: &'a [TavernHelperScript],
    #[serde(skip_serializing_if = "Option::is_none")]
    ruby_analyzer_config: Option<&'a TheaterPersonaAnalyzerConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    creator: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    depth_prompt: Option<&'a Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    extensions: Option<&'a serde_json::Map<String, Value>>,
    #[serde(skip_serializing_if = "is_false_flag")]
    is_summary: bool,
}

impl<'a> CanonicalCardRef<'a> {
    fn from_card(card: &'a CharacterCard) -> Self {
        // Exhaustive destructuring guarantees a compile error if `CharacterCard` adds or
        // renames any field without updating `CanonicalCardRef`.
        let CharacterCard {
            id,
            name,
            character_version,
            source_update_url,
            description,
            personality,
            scenario,
            first_mes,
            mes_example,
            system_prompt,
            creator_notes,
            post_history_instructions,
            alternate_greetings,
            tags,
            visual_kind,
            avatar_path: _,
            expression_sprites,
            voice_binding,
            memory_scope,
            lorebook,
            linked_worldbooks,
            regex_scripts,
            tavern_helper_scripts,
            ruby_analyzer_config,
            creator,
            depth_prompt,
            extensions,
            is_summary,
        } = card;

        Self {
            id,
            name,
            character_version,
            source_update_url: source_update_url.as_deref(),
            description,
            personality,
            scenario,
            first_mes,
            mes_example,
            system_prompt,
            creator_notes,
            post_history_instructions,
            alternate_greetings,
            tags,
            visual_kind: *visual_kind,
            expression_sprites,
            voice_binding: voice_binding.as_ref(),
            memory_scope: *memory_scope,
            lorebook,
            linked_worldbooks,
            regex_scripts,
            tavern_helper_scripts,
            ruby_analyzer_config: ruby_analyzer_config.as_ref(),
            creator: creator.as_deref(),
            depth_prompt: depth_prompt.as_ref(),
            extensions: extensions.as_ref(),
            is_summary: *is_summary,
        }
    }
}

pub(super) fn canonical_card_sha256(card: &CharacterCard) -> String {
    // Strip OS-specific local `avatar_path` before hashing so Windows and Android paths
    // for identical cards produce the exact same SHA-256 without cloning the card.
    let canonical = CanonicalCardRef::from_card(card);
    sha256_json(&canonical)
}

fn safe_sync_filename_stem(id: &str) -> String {
    let mut stem: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if stem.is_empty() || stem.starts_with('.') {
        stem = format!("id_{}", sha256_hex(id.as_bytes()));
    }
    if stem.len() > 80 {
        let short_hash = &sha256_hex(id.as_bytes())[..12];
        stem.truncate(64);
        stem.push('_');
        stem.push_str(short_hash);
    }
    stem
}

fn url_encode_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for b in segment.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            byte => {
                use std::fmt::Write;
                let _ = write!(&mut out, "%{byte:02X}");
            }
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterSyncConfig {
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub lan_enabled: bool,
    #[serde(default = "default_lan_port")]
    pub lan_port: u16,
    #[serde(default)]
    pub lan_url: String,
    #[serde(default)]
    pub lan_token: String,
    #[serde(default)]
    pub webdav_enabled: bool,
    #[serde(default)]
    pub webdav_url: String,
    #[serde(default)]
    pub webdav_username: String,
    #[serde(default)]
    pub webdav_password: String,
    #[serde(default)]
    pub sync_api_keys: bool,
    #[serde(default)]
    pub auto_sync_on_finish: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_sync_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_sync_summary: Option<String>,
}

impl Default for TheaterSyncConfig {
    fn default() -> Self {
        Self {
            device_id: generate_device_id(),
            lan_enabled: false,
            lan_port: DEFAULT_SYNC_LAN_PORT,
            lan_url: String::new(),
            lan_token: generate_lan_token(),
            webdav_enabled: false,
            webdav_url: String::new(),
            webdav_username: String::new(),
            webdav_password: String::new(),
            sync_api_keys: false,
            auto_sync_on_finish: false,
            last_sync_at: None,
            last_sync_summary: None,
        }
    }
}

impl TheaterSyncConfig {
    /// Returns a UI-safe JSON representation that NEVER leaks raw `webdavPassword`,
    /// exposing `webdavPasswordSet: bool` instead.
    pub fn to_public_json(&self) -> Value {
        json!({
            "deviceId": self.device_id,
            "lanEnabled": self.lan_enabled,
            "lanPort": self.lan_port,
            "lanUrl": self.lan_url,
            "lanToken": self.lan_token,
            "webdavEnabled": self.webdav_enabled,
            "webdavUrl": self.webdav_url,
            "webdavUsername": self.webdav_username,
            "webdavPasswordSet": !self.webdav_password.trim().is_empty(),
            "syncApiKeys": self.sync_api_keys,
            "autoSyncOnFinish": self.auto_sync_on_finish,
            "lastSyncAt": self.last_sync_at,
            "lastSyncSummary": self.last_sync_summary,
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterSyncConfigPatch {
    #[serde(default, alias = "lan_enabled")]
    pub lan_enabled: Option<bool>,
    #[serde(default, alias = "lan_port")]
    pub lan_port: Option<u16>,
    #[serde(default, alias = "lan_url")]
    pub lan_url: Option<String>,
    #[serde(default, alias = "lan_token", alias = "pairingToken", alias = "pairing_token")]
    pub lan_token: Option<String>,
    #[serde(
        default,
        alias = "regenerate_lan_token",
        alias = "regenerateToken",
        alias = "regenerate_token",
        alias = "rotateToken",
        alias = "rotate_token"
    )]
    pub regenerate_lan_token: Option<bool>,
    #[serde(default, alias = "webdav_enabled")]
    pub webdav_enabled: Option<bool>,
    #[serde(default, alias = "webdav_url")]
    pub webdav_url: Option<String>,
    #[serde(default, alias = "webdav_username")]
    pub webdav_username: Option<String>,
    #[serde(default, alias = "webdav_password")]
    pub webdav_password: Option<String>,
    #[serde(default, alias = "clear_webdav_password")]
    pub clear_webdav_password: Option<bool>,
    #[serde(default, alias = "sync_api_keys")]
    pub sync_api_keys: Option<bool>,
    #[serde(default, alias = "auto_sync_on_finish")]
    pub auto_sync_on_finish: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterSyncCardSummary {
    pub id: String,
    pub name: String,
    pub sha256: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterSyncSessionSummary {
    pub id: String,
    pub card_id: String,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_leaf_id: Option<String>,
    pub node_count: usize,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterSyncPresetSummary {
    pub id: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterSyncWorldbookSummary {
    pub id: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterSyncAssetSummary {
    pub rel_path: String,
    pub sha256: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterSyncManifest {
    pub device_id: String,
    pub generated_at: String,
    #[serde(default)]
    pub cards: Vec<TheaterSyncCardSummary>,
    #[serde(default)]
    pub sessions: Vec<TheaterSyncSessionSummary>,
    #[serde(default)]
    pub presets: Vec<TheaterSyncPresetSummary>,
    #[serde(default)]
    pub worldbooks: Vec<TheaterSyncWorldbookSummary>,
    #[serde(default)]
    pub global_regexes_sha256: String,
    #[serde(default)]
    pub personas_sha256: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assets: Vec<TheaterSyncAssetSummary>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterSyncRuntimeRoutes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason_primary: Option<ModelRoute>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason_backup: Option<ModelRoute>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vision_primary: Option<ModelRoute>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asr_primary: Option<ModelRoute>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_primary: Option<ModelRoute>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_primary: Option<ModelRoute>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_primary: Option<ModelRoute>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub narrative_primary: Option<ModelRoute>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_embedding_provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_embedding_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub traveler: Option<TravelerConfig>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterSyncConfigBundle {
    #[serde(default)]
    pub presets: Vec<TheaterPreset>,
    #[serde(default)]
    pub worldbooks: Vec<Worldbook>,
    #[serde(default)]
    pub global_regex_scripts: Vec<RegexScript>,
    #[serde(default)]
    pub personas: Vec<UserPersona>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_configs: Option<BTreeMap<String, ProviderConfig>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_routes: Option<TheaterSyncRuntimeRoutes>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_preset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_persona_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub model_profiles: Vec<TheaterModelProfile>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub card_preset_prefs: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub card_persona_prefs: BTreeMap<String, TheaterCardPersonaPref>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub card_worldbook_prefs: BTreeMap<String, Vec<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub card_render_mode_prefs: BTreeMap<String, TheaterRenderMode>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub card_consciousness_prefs: BTreeMap<String, TheaterCardConsciousnessPref>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub card_universal_status_prefs: BTreeMap<String, TheaterUniversalStatusConfig>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub card_world_inference_rules: BTreeMap<String, Vec<WorldCuratedRule>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub card_world_laws: BTreeMap<String, TheaterCardWorldLawsCache>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub card_play_mode_prefs: BTreeMap<String, TheaterPlayMode>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub card_budget_tier_prefs: BTreeMap<String, TheaterBudgetTier>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inject_typography_guide: Option<bool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub card_vars: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub global_vars: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subscriptions: Vec<TheaterAssetSubscription>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub preset_storage: BTreeMap<String, BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterSyncReport {
    pub ok: bool,
    pub target: String,
    pub pulled_cards: usize,
    pub pushed_cards: usize,
    pub pulled_avatars: usize,
    #[serde(default)]
    pub pulled_assets: usize,
    #[serde(default)]
    pub pushed_assets: usize,
    pub merged_sessions: usize,
    pub preserved_branches: usize,
    pub synced_config_bundle: bool,
    pub synced_at: String,
    pub message: String,
}

/// Validates and normalizes a portable binary asset relative path strictly under
/// `Data/Theater/` or `Characters/` with an allowlisted image extension.
pub fn sanitize_sync_asset_rel_path(raw: &str) -> Option<String> {
    let norm = raw.trim().replace('\\', "/");
    let stripped = norm.trim_start_matches("./").trim_start_matches('/');
    if stripped.is_empty()
        || stripped.contains('\0')
        || stripped.contains(':')
        || stripped.contains("//")
    {
        return None;
    }
    let parts: Vec<&str> = stripped.split('/').collect();
    if parts.len() < 3
        || parts
            .iter()
            .any(|seg| seg.is_empty() || *seg == "." || *seg == "..")
    {
        return None;
    }
    let allowed_prefix = (parts[0].eq_ignore_ascii_case("Data")
        && parts[1].eq_ignore_ascii_case("Theater"))
        || parts[0].eq_ignore_ascii_case("Characters");
    if !allowed_prefix {
        return None;
    }
    let canonical = if parts[0].eq_ignore_ascii_case("Data") {
        format!("Data/Theater/{}", parts[2..].join("/"))
    } else {
        format!("Characters/{}", parts[1..].join("/"))
    };
    let ext = Path::new(&canonical)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())?;
    if !matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif" | "svg"
    ) {
        return None;
    }
    Some(canonical)
}

pub fn sync_asset_mime_for_path(rel_path: &str) -> &'static str {
    match Path::new(rel_path)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("avif") => "image/avif",
        Some("svg") => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn extract_foreign_portable_asset_rel_path(raw: &str) -> Option<String> {
    let norm = raw.trim().replace('\\', "/");
    if norm.is_empty() || norm.contains('\0') {
        return None;
    }
    if let Some(clean) = sanitize_sync_asset_rel_path(&norm) {
        return Some(clean);
    }
    let lower = norm.to_ascii_lowercase();
    for (needle, prefix) in [
        ("/data/theater/", "Data/Theater/"),
        ("data/theater/", "Data/Theater/"),
        ("/characters/", "Characters/"),
        ("characters/", "Characters/"),
    ] {
        if let Some(idx) = lower.rfind(needle) {
            let tail = &norm[idx + needle.len()..];
            if let Some(clean) = sanitize_sync_asset_rel_path(&format!("{prefix}{tail}")) {
                return Some(clean);
            }
        }
    }
    None
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteSessionMergeResponse {
    session: TheaterSession,
    #[serde(default)]
    preserved_branch: bool,
}

/// Strip PNG `tEXt`, `zTXt`, and `iTXt` metadata chunks (such as multi-MB Chara Card `chara`
/// payloads) without re-encoding image pixels. Keeps the 8-byte PNG signature and all non-text
/// chunks (`IHDR`, `PLTE`, `tRNS`, `IDAT`, `IEND`, etc.) byte-for-byte with original CRCs intact.
/// Non-PNG inputs or malformed PNGs are returned unchanged.
pub fn strip_png_text_chunks(bytes: &[u8]) -> Vec<u8> {
    const PNG_SIGNATURE: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    if bytes.len() < 8 || bytes[..8] != PNG_SIGNATURE {
        return bytes.to_vec();
    }

    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&PNG_SIGNATURE);

    let mut offset = 8usize;
    let mut saw_ihdr = false;
    let mut saw_iend = false;

    while offset + 12 <= bytes.len() {
        let length = u32::from_be_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;
        let chunk_type = &bytes[offset + 4..offset + 8];
        let Some(chunk_end) = offset.checked_add(12).and_then(|v| v.checked_add(length)) else {
            return bytes.to_vec();
        };
        if chunk_end > bytes.len() {
            return bytes.to_vec();
        }

        if chunk_type == b"IHDR" {
            saw_ihdr = true;
        }
        let is_text_chunk =
            chunk_type == b"tEXt" || chunk_type == b"zTXt" || chunk_type == b"iTXt";
        if !is_text_chunk {
            out.extend_from_slice(&bytes[offset..chunk_end]);
        }

        offset = chunk_end;
        if chunk_type == b"IEND" {
            saw_iend = true;
            break;
        }
    }

    if saw_ihdr && saw_iend {
        out
    } else {
        bytes.to_vec()
    }
}

/// Read an avatar file from disk and strip PNG `tEXt`/`zTXt`/`iTXt` metadata chunks while
/// keeping pixels intact.
pub fn read_stripped_avatar_png(path: &Path) -> std::io::Result<Vec<u8>> {
    let bytes = std::fs::read(path)?;
    Ok(strip_png_text_chunks(&bytes))
}

fn is_ancestor_in_tree(
    ancestor: &str,
    descendant: &str,
    parent_map: &HashMap<&str, Option<&str>>,
) -> bool {
    if ancestor == descendant {
        return true;
    }
    let mut current = descendant;
    let mut visited: HashSet<&str> = HashSet::new();
    while visited.insert(current) {
        let Some(Some(parent)) = parent_map.get(current) else {
            return false;
        };
        if *parent == ancestor {
            return true;
        }
        current = parent;
    }
    false
}

fn merge_story_node_inplace(target: &mut TheaterStoryNode, incoming: &TheaterStoryNode) {
    // Prefer whichever copy has richer fields or newer timestamp, while never losing data.
    let incoming_newer = incoming.created_at > target.created_at;
    if target.stat_data.is_none() && incoming.stat_data.is_some() {
        target.stat_data = incoming.stat_data.clone();
    } else if incoming_newer && incoming.stat_data.is_some() {
        target.stat_data = incoming.stat_data.clone();
    }
    if target.memory_tables.is_none() && incoming.memory_tables.is_some() {
        target.memory_tables = incoming.memory_tables.clone();
    } else if incoming_newer && incoming.memory_tables.is_some() {
        target.memory_tables = incoming.memory_tables.clone();
    }
    if target.variables.is_none() && incoming.variables.is_some() {
        target.variables = incoming.variables.clone();
    }
    if target.lorebook_state.is_none() && incoming.lorebook_state.is_some() {
        target.lorebook_state = incoming.lorebook_state.clone();
    }
    if target.chat_metadata.is_none() && incoming.chat_metadata.is_some() {
        target.chat_metadata = incoming.chat_metadata.clone();
    }
    for (k, v) in &incoming.extra {
        target.extra.entry(k.clone()).or_insert_with(|| v.clone());
    }
    if target.stage_turn.raw_output.is_none() && incoming.stage_turn.raw_output.is_some() {
        target.stage_turn.raw_output = incoming.stage_turn.raw_output.clone();
    }
    if target.stage_turn.cg_path.is_none() && incoming.stage_turn.cg_path.is_some() {
        target.stage_turn.cg_path = incoming.stage_turn.cg_path.clone();
        target.stage_turn.cg_prompt = incoming.stage_turn.cg_prompt.clone();
    }
    if target.stage_turn.inline_illustrations.is_empty()
        && !incoming.stage_turn.inline_illustrations.is_empty()
    {
        target.stage_turn.inline_illustrations = incoming.stage_turn.inline_illustrations.clone();
    }
    for (k, v) in &incoming.stage_turn.extra {
        target
            .stage_turn
            .extra
            .entry(k.clone())
            .or_insert_with(|| v.clone());
    }
}

fn topological_sort_story_nodes(nodes: Vec<TheaterStoryNode>) -> Vec<TheaterStoryNode> {
    if nodes.len() <= 1 {
        return nodes;
    }
    let id_set: HashSet<String> = nodes.iter().map(|n| n.id.clone()).collect();
    let mut children: HashMap<Option<String>, Vec<usize>> = HashMap::new();
    for (idx, node) in nodes.iter().enumerate() {
        let key = node
            .parent_id
            .as_ref()
            .filter(|pid| id_set.contains(pid.as_str()))
            .cloned();
        children.entry(key).or_default().push(idx);
    }
    for list in children.values_mut() {
        list.sort_by(|&a, &b| {
            nodes[a]
                .created_at
                .cmp(&nodes[b].created_at)
                .then_with(|| a.cmp(&b))
        });
    }

    let mut ordered_indices = Vec::with_capacity(nodes.len());
    let mut visited = vec![false; nodes.len()];
    let mut queue = std::collections::VecDeque::new();
    if let Some(roots) = children.get(&None) {
        for &r in roots {
            queue.push_back(r);
        }
    }
    while let Some(idx) = queue.pop_front() {
        if visited[idx] {
            continue;
        }
        visited[idx] = true;
        ordered_indices.push(idx);
        if let Some(kids) = children.get(&Some(nodes[idx].id.clone())) {
            for &k in kids {
                if !visited[k] {
                    queue.push_back(k);
                }
            }
        }
    }
    // Append any unreachable / cyclic nodes deterministically.
    for idx in 0..nodes.len() {
        if !visited[idx] {
            ordered_indices.push(idx);
        }
    }

    let mut slots: Vec<Option<TheaterStoryNode>> = nodes.into_iter().map(Some).collect();
    ordered_indices
        .into_iter()
        .filter_map(|i| slots[i].take())
        .collect()
}

fn persona_state_freshness(state: &TheaterBranchPersonaState) -> u64 {
    let max_entry = state
        .entries
        .iter()
        .map(|e| e.updated_at)
        .max()
        .unwrap_or(0);
    state.last_run_at.unwrap_or(0).max(max_entry)
}

/// LWW timestamp comparison: returns `true` if `incoming_updated_at` is at least as new as
/// `existing_updated_at` (rejecting older or un-timestamped copies from overwriting newer edits).
fn is_incoming_not_older(existing_updated_at: &str, incoming_updated_at: &str) -> bool {
    let existing = existing_updated_at.trim();
    let incoming = incoming_updated_at.trim();
    if existing.is_empty() {
        return true;
    }
    if incoming.is_empty() {
        return false;
    }
    match (
        DateTime::parse_from_rfc3339(existing),
        DateTime::parse_from_rfc3339(incoming),
    ) {
        (Ok(ext), Ok(inc)) => inc >= ext,
        _ => incoming >= existing,
    }
}

/// Strict LWW timestamp comparison: returns `true` iff `lhs_updated_at` is strictly newer than
/// `rhs_updated_at`. Exact logical complement of `is_incoming_not_older(lhs, rhs)`.
fn is_strictly_newer(lhs_updated_at: &str, rhs_updated_at: &str) -> bool {
    !is_incoming_not_older(lhs_updated_at, rhs_updated_at)
}

fn should_pull_sync_avatar(
    local_card: Option<&TheaterSyncCardSummary>,
    remote_card: &TheaterSyncCardSummary,
) -> bool {
    let Some(r_av_sha) = remote_card.avatar_sha256.as_deref() else {
        return false;
    };
    match local_card {
        None => true,
        Some(l_card) => match l_card.avatar_sha256.as_deref() {
            None => true,
            Some(l_av_sha) => {
                l_av_sha != r_av_sha
                    && is_incoming_not_older(&l_card.updated_at, &remote_card.updated_at)
            }
        },
    }
}

fn should_push_sync_avatar(
    local_card: &TheaterSyncCardSummary,
    remote_card: Option<&TheaterSyncCardSummary>,
) -> bool {
    let Some(l_av_sha) = local_card.avatar_sha256.as_deref() else {
        return false;
    };
    match remote_card {
        None => true,
        Some(r_card) => match r_card.avatar_sha256.as_deref() {
            None => true,
            Some(r_av_sha) => {
                r_av_sha != l_av_sha
                    && is_strictly_newer(&local_card.updated_at, &r_card.updated_at)
            }
        },
    }
}

/// CRDT Story-Tree merge for a Theater session.
///
/// - Computes set-union of `story_nodes` by `node.id` (offline divergent branches are BOTH kept!).
/// - Returns `preserved_branch = true` when neither `local.active_leaf_id` nor
///   `remote.active_leaf_id` is an ancestor of the other, choosing the newer `updated_at`
///   leaf as the active leaf while keeping the sibling branch intact in `story_nodes`.
/// - Unions `chronicles` by `entry.id`.
/// - Merges `branch_summaries`, `branch_history_window_anchors`, `branch_persona_dossiers`,
///   and `branch_universal_states` per branch key (preferring newer `updated_at` / `last_run_at`
///   / `last_updated_at`), and backfills `universal_status_config` from `secondary` if `None`.
/// - Rebuilds linear `turns` from the active branch.
pub fn merge_theater_session(
    local: &TheaterSession,
    remote: &TheaterSession,
) -> (TheaterSession, bool) {
    let mut local_norm = local.clone();
    local_norm.ensure_story_tree();
    let mut remote_norm = remote.clone();
    remote_norm.ensure_story_tree();

    let remote_is_newer = remote_norm.updated_at > local_norm.updated_at;
    let (primary, secondary) = if remote_is_newer {
        (&remote_norm, &local_norm)
    } else {
        (&local_norm, &remote_norm)
    };

    let mut merged = primary.clone();

    // 1. Set-union of story_nodes by node.id.
    let mut node_index_by_id: HashMap<String, usize> = HashMap::with_capacity(
        primary.story_nodes.len() + secondary.story_nodes.len(),
    );
    let mut merged_nodes: Vec<TheaterStoryNode> =
        Vec::with_capacity(primary.story_nodes.len() + secondary.story_nodes.len());
    for node in &primary.story_nodes {
        node_index_by_id.insert(node.id.clone(), merged_nodes.len());
        merged_nodes.push(node.clone());
    }
    for node in &secondary.story_nodes {
        if let Some(&idx) = node_index_by_id.get(&node.id) {
            merge_story_node_inplace(&mut merged_nodes[idx], node);
        } else {
            node_index_by_id.insert(node.id.clone(), merged_nodes.len());
            merged_nodes.push(node.clone());
        }
    }
    merged.story_nodes = topological_sort_story_nodes(merged_nodes);

    // 2. Determine active_leaf_id and whether divergent offline branches were preserved.
    let parent_map: HashMap<&str, Option<&str>> = merged
        .story_nodes
        .iter()
        .map(|n| (n.id.as_str(), n.parent_id.as_deref()))
        .collect();
    let local_leaf = local_norm.active_leaf_id.as_deref();
    let remote_leaf = remote_norm.active_leaf_id.as_deref();

    let (chosen_leaf, preserved_branch) = match (local_leaf, remote_leaf) {
        (Some(l), Some(r)) if l == r => (Some(l.to_string()), false),
        (Some(l), Some(r)) => {
            if is_ancestor_in_tree(l, r, &parent_map) {
                (Some(r.to_string()), false)
            } else if is_ancestor_in_tree(r, l, &parent_map) {
                (Some(l.to_string()), false)
            } else {
                // Divergent offline edits on both sides: preserve both branches, pick newer leaf.
                let pick_remote = if remote_norm.updated_at != local_norm.updated_at {
                    remote_norm.updated_at > local_norm.updated_at
                } else {
                    let l_ts = merged
                        .story_nodes
                        .iter()
                        .find(|n| n.id == l)
                        .map(|n| n.created_at.as_str())
                        .unwrap_or("");
                    let r_ts = merged
                        .story_nodes
                        .iter()
                        .find(|n| n.id == r)
                        .map(|n| n.created_at.as_str())
                        .unwrap_or("");
                    r_ts > l_ts
                };
                let leaf = if pick_remote { r } else { l };
                (Some(leaf.to_string()), true)
            }
        }
        (Some(l), None) => (Some(l.to_string()), false),
        (None, Some(r)) => (Some(r.to_string()), false),
        (None, None) => (merged.story_nodes.last().map(|n| n.id.clone()), false),
    };
    merged.active_leaf_id = chosen_leaf;

    // 3. Union chronicles by entry.id.
    let mut chronicles_by_id: HashMap<String, usize> = HashMap::new();
    let mut merged_chronicles = primary.chronicles.clone();
    for (idx, entry) in merged_chronicles.iter().enumerate() {
        chronicles_by_id.insert(entry.id.clone(), idx);
    }
    for entry in &secondary.chronicles {
        if let Some(&idx) = chronicles_by_id.get(&entry.id) {
            if entry.created_at > merged_chronicles[idx].created_at {
                merged_chronicles[idx] = entry.clone();
            }
        } else {
            chronicles_by_id.insert(entry.id.clone(), merged_chronicles.len());
            merged_chronicles.push(entry.clone());
        }
    }
    merged_chronicles.sort_by(|a, b| {
        a.start_chapter
            .cmp(&b.start_chapter)
            .then_with(|| a.created_at.cmp(&b.created_at))
            .then_with(|| a.id.cmp(&b.id))
    });
    merged.chronicles = merged_chronicles;

    // 4. Merge branch_summaries, branch_history_window_anchors, branch_persona_dossiers,
    //    branch_universal_states, and universal_status_config.
    for (k, v) in &secondary.branch_summaries {
        match merged.branch_summaries.get(k) {
            Some(existing) if !existing.trim().is_empty() => {}
            _ => {
                if !v.trim().is_empty() {
                    merged.branch_summaries.insert(k.clone(), v.clone());
                }
            }
        }
    }
    for (k, v) in &secondary.branch_history_window_anchors {
        merged
            .branch_history_window_anchors
            .entry(k.clone())
            .or_insert_with(|| v.clone());
    }
    for (k, sec_state) in &secondary.branch_persona_dossiers {
        match merged.branch_persona_dossiers.get(k) {
            Some(existing) => {
                if persona_state_freshness(sec_state) > persona_state_freshness(existing) {
                    merged
                        .branch_persona_dossiers
                        .insert(k.clone(), sec_state.clone());
                }
            }
            None => {
                merged
                    .branch_persona_dossiers
                    .insert(k.clone(), sec_state.clone());
            }
        }
    }
    for (k, sec_state) in &secondary.branch_universal_states {
        match merged.branch_universal_states.get(k) {
            Some(existing) => {
                let sec_ts = sec_state.last_updated_at.unwrap_or(0);
                let existing_ts = existing.last_updated_at.unwrap_or(0);
                if sec_ts > existing_ts
                    || (sec_ts == existing_ts
                        && existing.is_empty_world()
                        && !sec_state.is_empty_world())
                {
                    merged
                        .branch_universal_states
                        .insert(k.clone(), sec_state.clone());
                }
            }
            None => {
                merged
                    .branch_universal_states
                    .insert(k.clone(), sec_state.clone());
            }
        }
    }
    if merged.universal_status_config.is_none() && secondary.universal_status_config.is_some() {
        merged.universal_status_config = secondary.universal_status_config.clone();
    }
    // Preserve and conflict-merge `mind_journal` independently of `branch_persona_dossiers` freshness.
    merged.mind_journal = merge_mind_journals(
        local_norm.mind_journal.as_ref(),
        remote_norm.mind_journal.as_ref(),
    );
    // Backfill `resource_ledger` and session-level `memory_tables` from `secondary` when `primary` is empty
    // (or when `secondary` holds a strictly richer ledger event history).
    if merged.resource_ledger.is_none() && secondary.resource_ledger.is_some() {
        merged.resource_ledger = secondary.resource_ledger.clone();
    } else if let (Some(prim_ledger), Some(sec_ledger)) =
        (&mut merged.resource_ledger, &secondary.resource_ledger)
    {
        if sec_ledger.entries.len() > prim_ledger.entries.len() {
            *prim_ledger = sec_ledger.clone();
        }
    }
    merged.memory_table_enabled = primary.memory_table_enabled || secondary.memory_table_enabled;

    // 5. Merge auxiliary sets (worldbook_ids, guest_card_ids, hidden_turn_ids, speaker_voice_map).
    for wb_id in &secondary.worldbook_ids {
        if !merged.worldbook_ids.iter().any(|id| id == wb_id) {
            merged.worldbook_ids.push(wb_id.clone());
        }
    }
    for guest_id in &secondary.guest_card_ids {
        if !merged.guest_card_ids.iter().any(|id| id == guest_id) {
            merged.guest_card_ids.push(guest_id.clone());
        }
    }
    for hidden_id in &secondary.hidden_turn_ids {
        if !merged.hidden_turn_ids.iter().any(|id| id == hidden_id) {
            merged.hidden_turn_ids.push(hidden_id.clone());
        }
    }
    for (speaker, voice) in &secondary.speaker_voice_map {
        merged
            .speaker_voice_map
            .entry(speaker.clone())
            .or_insert_with(|| voice.clone());
    }

    // 6. Keep newest timestamp and rebuild linear turns for active branch.
    merged.rebuild_active_turns();
    if merged.memory_tables.is_empty() && !secondary.memory_tables.is_empty() {
        merged.memory_tables = secondary.memory_tables.clone();
    }
    merged.updated_at = if local_norm.updated_at >= remote_norm.updated_at {
        local_norm.updated_at
    } else {
        remote_norm.updated_at
    };

    (merged, preserved_branch)
}

fn build_sync_http_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(AppError::from)
}

fn normalize_base_url(raw: &str) -> Result<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(AppError::Config("同步目标地址不能为空".into()));
    }
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err(AppError::Config(format!(
            "同步地址必须以 http:// 或 https:// 开头：{trimmed}"
        )));
    }
    Ok(trimmed.to_string())
}

fn file_mtime_rfc3339(path: &Path) -> String {
    std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(|t| DateTime::<Utc>::from(t).to_rfc3339())
        .unwrap_or_default()
}

impl TheaterManager {
    fn sync_config_path(&self) -> PathBuf {
        self.theater_dir.join(SYNC_CONFIG_FILE)
    }

    fn resolve_card_avatar_file(&self, card: &CharacterCard) -> Option<PathBuf> {
        self.resolve_card_avatar_file_by_parts(&card.id, card.avatar_path.as_deref())
    }

    fn resolve_card_avatar_file_by_parts(
        &self,
        card_id: &str,
        avatar_path: Option<&str>,
    ) -> Option<PathBuf> {
        if let Some(raw) = avatar_path.map(str::trim).filter(|s| !s.is_empty()) {
            let p = PathBuf::from(raw);
            if p.is_file() {
                return Some(p);
            }
            let under_root = self.project_root.join(&p);
            if under_root.is_file() {
                return Some(under_root);
            }
            let under_theater = self.theater_dir.join(&p);
            if under_theater.is_file() {
                return Some(under_theater);
            }
        }
        let stem = safe_sync_filename_stem(card_id);
        for dir_name in ["Avatars", "avatars"] {
            let dir = self.theater_dir.join(dir_name);
            for ext in ["png", "webp", "jpg", "jpeg"] {
                let by_id = dir.join(format!("{card_id}.{ext}"));
                if by_id.is_file() {
                    return Some(by_id);
                }
                let by_stem = dir.join(format!("{stem}.{ext}"));
                if by_stem.is_file() {
                    return Some(by_stem);
                }
            }
        }
        None
    }

    pub fn load_sync_config(&self) -> Result<TheaterSyncConfig> {
        let path = self.sync_config_path();
        let mut needs_write = false;
        let mut cfg = if path.is_file() {
            let bytes = std::fs::read(&path)?;
            serde_json::from_slice::<TheaterSyncConfig>(&bytes).unwrap_or_else(|_| {
                needs_write = true;
                TheaterSyncConfig::default()
            })
        } else {
            needs_write = true;
            TheaterSyncConfig::default()
        };

        if cfg.device_id.trim().is_empty() {
            cfg.device_id = generate_device_id();
            needs_write = true;
        }
        if cfg.lan_port == 0 {
            cfg.lan_port = DEFAULT_SYNC_LAN_PORT;
            needs_write = true;
        }
        if cfg.lan_token.trim().is_empty() {
            cfg.lan_token = generate_lan_token();
            needs_write = true;
        }

        if needs_write {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = write_atomic_compact_json(&path, &cfg);
        }
        Ok(cfg)
    }

    pub fn save_sync_config(&self, patch: TheaterSyncConfigPatch) -> Result<TheaterSyncConfig> {
        let mut cfg = self.load_sync_config()?;
        if let Some(v) = patch.lan_enabled {
            cfg.lan_enabled = v;
        }
        if let Some(port) = patch.lan_port {
            if port > 0 {
                cfg.lan_port = port;
            }
        }
        if let Some(url) = patch.lan_url {
            cfg.lan_url = url.trim().to_string();
        }
        if patch.regenerate_lan_token == Some(true) {
            cfg.lan_token = generate_lan_token();
        } else if let Some(tok) = patch.lan_token {
            let trimmed = tok.trim();
            if !trimmed.is_empty() {
                cfg.lan_token = trimmed.to_string();
            }
        }
        if let Some(v) = patch.webdav_enabled {
            cfg.webdav_enabled = v;
        }
        if let Some(url) = patch.webdav_url {
            cfg.webdav_url = url.trim().to_string();
        }
        if let Some(user) = patch.webdav_username {
            cfg.webdav_username = user.trim().to_string();
        }
        if patch.clear_webdav_password == Some(true) {
            cfg.webdav_password.clear();
        } else if let Some(pass) = patch.webdav_password {
            if !pass.is_empty() {
                cfg.webdav_password = pass;
            }
        }
        if let Some(v) = patch.sync_api_keys {
            cfg.sync_api_keys = v;
        }
        if let Some(v) = patch.auto_sync_on_finish {
            cfg.auto_sync_on_finish = v;
        }

        let path = self.sync_config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        write_atomic_compact_json(&path, &cfg)?;
        Ok(cfg)
    }

    fn record_sync_result(&self, synced_at: &str, summary: &str) {
        if let Ok(mut cfg) = self.load_sync_config() {
            cfg.last_sync_at = Some(synced_at.to_string());
            cfg.last_sync_summary = Some(summary.to_string());
            let path = self.sync_config_path();
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = write_atomic_compact_json(&path, &cfg);
        }
    }

    pub fn sync_local_counts(&self) -> Value {
        let catalog = self.lock_catalog();
        json!({
            "cards": catalog.cards.len(),
            "sessions": catalog.sessions.len(),
            "presets": catalog.presets.len(),
            "worldbooks": catalog.worldbooks.len(),
        })
    }

    fn resolve_local_sync_asset_path_to_rel(&self, raw: &str) -> Option<(String, PathBuf)> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let canon_root = std::fs::canonicalize(&self.project_root).ok()?;
        let canon_theater = std::fs::canonicalize(&self.theater_dir).ok();
        let canon_chars = std::fs::canonicalize(self.project_root.join("Characters")).ok();

        let candidates = [
            PathBuf::from(trimmed),
            self.project_root.join(trimmed),
            self.theater_dir.join(trimmed),
        ];
        for cand in candidates {
            if !cand.is_file() {
                continue;
            }
            let Ok(canon_file) = std::fs::canonicalize(&cand) else {
                continue;
            };
            let allowed = canon_theater
                .as_ref()
                .is_some_and(|dir| canon_file.starts_with(dir))
                || canon_chars
                    .as_ref()
                    .is_some_and(|dir| canon_file.starts_with(dir));
            if !allowed {
                continue;
            }
            let Ok(rel) = canon_file.strip_prefix(&canon_root) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if let Some(clean) = sanitize_sync_asset_rel_path(&rel_str) {
                return Some((clean, canon_file));
            }
        }
        None
    }

    fn rewrite_asset_path_for_local(&self, raw: &str) -> Option<String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || Path::new(trimmed).is_file() {
            return None;
        }
        let rel = extract_foreign_portable_asset_rel_path(trimmed)?;
        Some(self.project_root.join(&rel).to_string_lossy().to_string())
    }

    fn rewrite_card_asset_paths_for_local(&self, card: &mut CharacterCard) {
        for path_val in card.expression_sprites.values_mut() {
            if let Some(local) = self.rewrite_asset_path_for_local(path_val) {
                *path_val = local;
            }
        }
    }

    fn rewrite_turn_asset_paths_for_local(&self, turn: &mut TheaterTurn) {
        if let Some(p) = turn.background_path.as_deref() {
            if let Some(local) = self.rewrite_asset_path_for_local(p) {
                turn.background_path = Some(local);
            }
        }
        if let Some(p) = turn.cg_path.as_deref() {
            if let Some(local) = self.rewrite_asset_path_for_local(p) {
                turn.cg_path = Some(local);
            }
        }
        for ill in &mut turn.inline_illustrations {
            if let Some(p) = ill.image_path.as_deref() {
                if let Some(local) = self.rewrite_asset_path_for_local(p) {
                    ill.image_path = Some(local);
                }
            }
        }
    }

    fn rewrite_session_asset_paths_for_local(&self, session: &mut TheaterSession) {
        if let Some(p) = session.current_background_path.as_deref() {
            if let Some(local) = self.rewrite_asset_path_for_local(p) {
                session.current_background_path = Some(local);
            }
        }
        for node in &mut session.story_nodes {
            self.rewrite_turn_asset_paths_for_local(&mut node.stage_turn);
        }
        for turn in &mut session.turns {
            self.rewrite_turn_asset_paths_for_local(turn);
        }
    }

    fn collect_gallery_assets_for_card(
        &self,
        card_id: &str,
        custom_dir: Option<&str>,
        assets_map: &mut BTreeMap<String, PathBuf>,
    ) {
        let default_dir = self.default_card_gallery_dir(card_id);
        let slug = safe_entity_filename(card_id);
        let dir_name = slug.strip_suffix(".json").unwrap_or(&slug);
        let effective_dir = custom_dir
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .unwrap_or(default_dir);
        if !effective_dir.is_dir() {
            return;
        }
        fn walk(
            base: &Path,
            cur: &Path,
            depth: usize,
            dir_name: &str,
            count: &mut usize,
            out: &mut BTreeMap<String, PathBuf>,
        ) {
            if depth > 2 || *count >= MAX_SYNC_GALLERY_FILES_PER_CARD {
                return;
            }
            let Ok(rd) = std::fs::read_dir(cur) else {
                return;
            };
            for entry in rd.flatten() {
                if *count >= MAX_SYNC_GALLERY_FILES_PER_CARD {
                    break;
                }
                let path = entry.path();
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                if meta.is_dir() {
                    walk(base, &path, depth + 1, dir_name, count, out);
                } else if meta.is_file() && meta.len() > 0 && meta.len() <= MAX_SYNC_ASSET_BYTES {
                    let Ok(rel) = path.strip_prefix(base) else {
                        continue;
                    };
                    let rel_norm = rel.to_string_lossy().replace('\\', "/");
                    let candidate = format!("Data/Theater/gallery/{dir_name}/{rel_norm}");
                    if let Some(clean) = sanitize_sync_asset_rel_path(&candidate) {
                        out.entry(clean).or_insert(path);
                        *count += 1;
                    }
                }
            }
        }
        let mut count = 0usize;
        walk(&effective_dir, &effective_dir, 0, dir_name, &mut count, assets_map);
    }

    pub fn export_sync_asset(&self, raw_rel_path: &str) -> Result<(Vec<u8>, &'static str)> {
        let rel = sanitize_sync_asset_rel_path(raw_rel_path).ok_or_else(|| {
            AppError::Parse(format!("Invalid or disallowed sync asset path: '{raw_rel_path}'"))
        })?;
        let candidate = self.project_root.join(&rel);
        let target = if candidate.is_file() {
            candidate
        } else if let Some(gallery_rest) = rel.strip_prefix("Data/Theater/gallery/") {
            // Also support custom card_gallery_dirs mapped into Data/Theater/gallery/<slug>/<file>.
            let mut found = None;
            if let Some((dir_slug, file_rel)) = gallery_rest.split_once('/') {
                let catalog = self.lock_catalog();
                for (cid, custom_dir) in &catalog.card_gallery_dirs {
                    let slug = safe_entity_filename(cid);
                    let stem = slug.strip_suffix(".json").unwrap_or(&slug);
                    if stem == dir_slug {
                        let p = PathBuf::from(custom_dir).join(file_rel);
                        if p.is_file() {
                            found = Some(p);
                            break;
                        }
                    }
                }
            }
            found.ok_or_else(|| AppError::NotFound(format!("Sync asset '{rel}' not found")))?
        } else {
            return Err(AppError::NotFound(format!("Sync asset '{rel}' not found")));
        };

        let meta = std::fs::metadata(&target)?;
        if meta.len() > MAX_SYNC_ASSET_BYTES {
            return Err(AppError::Parse(format!(
                "Sync asset '{rel}' exceeds {} MiB limit",
                MAX_SYNC_ASSET_BYTES / (1024 * 1024)
            )));
        }
        let bytes = std::fs::read(&target)?;
        if bytes.len() as u64 > MAX_SYNC_ASSET_BYTES {
            return Err(AppError::Parse(format!(
                "Sync asset '{rel}' exceeds {} MiB limit",
                MAX_SYNC_ASSET_BYTES / (1024 * 1024)
            )));
        }
        Ok((bytes, sync_asset_mime_for_path(&rel)))
    }

    pub fn import_sync_asset(&self, raw_rel_path: &str, bytes: &[u8]) -> Result<PathBuf> {
        let rel = sanitize_sync_asset_rel_path(raw_rel_path).ok_or_else(|| {
            AppError::Parse(format!("Invalid or disallowed sync asset path: '{raw_rel_path}'"))
        })?;
        if bytes.is_empty() {
            return Err(AppError::Parse("Sync asset payload cannot be empty".into()));
        }
        if bytes.len() as u64 > MAX_SYNC_ASSET_BYTES {
            return Err(AppError::Parse(format!(
                "Sync asset '{rel}' exceeds {} MiB limit",
                MAX_SYNC_ASSET_BYTES / (1024 * 1024)
            )));
        }
        let dest = self.project_root.join(&rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp_name = format!(
            ".{}.tmp.{}",
            dest.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("asset"),
            new_protocol_id("sync")
        );
        let tmp_path = dest.with_file_name(tmp_name);
        std::fs::write(&tmp_path, bytes)?;
        if let Err(err) = std::fs::rename(&tmp_path, &dest) {
            let _ = std::fs::remove_file(&tmp_path);
            std::fs::write(&dest, bytes).map_err(|_| AppError::Io(err))?;
        }
        Ok(dest)
    }

    pub fn build_sync_manifest(&self) -> Result<TheaterSyncManifest> {
        let cfg = self.load_sync_config()?;

        // Snapshot all in-memory catalog metadata under the lock, then release the lock
        // BEFORE performing disk I/O (reading/stripping/hashing card avatars, assets & stat'ing files)
        // so unrelated Theater IPCs never stall during manifest generation.
        let (
            card_entries,
            sessions,
            presets,
            worldbooks,
            global_regexes_sha256,
            personas_sha256,
            asset_candidates,
            card_gallery_entries,
        ) = {
            let mut catalog = self.lock_catalog();
            let mut asset_candidates: Vec<String> = Vec::new();
            let mut card_gallery_entries: Vec<(String, Option<String>)> = Vec::new();

            let card_entries: Vec<(String, String, String, Option<String>, String)> = catalog
                .cards
                .order()
                .iter()
                .filter_map(|id| {
                    let (name, sha256, avatar_path) = if let Some(hot) = catalog.cards.get_hot(id) {
                        for sprite_path in hot.expression_sprites.values() {
                            if !sprite_path.trim().is_empty() {
                                asset_candidates.push(sprite_path.clone());
                            }
                        }
                        (
                            hot.name.clone(),
                            canonical_card_sha256(hot),
                            hot.avatar_path.clone(),
                        )
                    } else {
                        let sum = catalog.cards.summary(id)?;
                        for sprite_path in sum.expression_sprites.values() {
                            if !sprite_path.trim().is_empty() {
                                asset_candidates.push(sprite_path.clone());
                            }
                        }
                        (
                            sum.name.clone(),
                            sum.canonical_sha256.clone(),
                            sum.avatar_path.clone(),
                        )
                    };
                    card_gallery_entries
                        .push((id.clone(), catalog.card_gallery_dirs.get(id).cloned()));
                    let file_name = catalog
                        .cards
                        .file_name(id)
                        .map(ToOwned::to_owned)
                        .unwrap_or_else(|| safe_entity_filename(id));
                    Some((id.clone(), name, sha256, avatar_path, file_name))
                })
                .collect();

            let session_ids: Vec<String> = catalog.sessions.order().to_vec();
            let sessions: Vec<TheaterSyncSessionSummary> = session_ids
                .iter()
                .filter_map(|id| {
                    if let Some(hot) = catalog.sessions.get_hot(id) {
                        if let Some(bg) = hot.current_background_path.as_deref() {
                            asset_candidates.push(bg.to_string());
                        }
                        for node in &hot.story_nodes {
                            if let Some(bg) = node.stage_turn.background_path.as_deref() {
                                asset_candidates.push(bg.to_string());
                            }
                            if let Some(cg) = node.stage_turn.cg_path.as_deref() {
                                asset_candidates.push(cg.to_string());
                            }
                            for ill in &node.stage_turn.inline_illustrations {
                                if let Some(img) = ill.image_path.as_deref() {
                                    asset_candidates.push(img.to_string());
                                }
                            }
                        }
                        let disk_view = TheaterSessionDiskRef::from_session(hot);
                        Some(TheaterSyncSessionSummary {
                            id: hot.id.clone(),
                            card_id: hot.card_id.clone(),
                            updated_at: hot.updated_at.clone(),
                            active_leaf_id: hot.active_leaf_id.clone(),
                            node_count: hot.story_nodes.len(),
                            sha256: sha256_json(&disk_view),
                        })
                    } else {
                        let sum = catalog.sessions.summary(id)?.clone();
                        // Inspect cold session for CG/background/inline-illustration asset paths.
                        if let Some(cold) = catalog.sessions.get_cloned(id) {
                            if let Some(bg) = cold.current_background_path.as_deref() {
                                asset_candidates.push(bg.to_string());
                            }
                            for node in &cold.story_nodes {
                                if let Some(bg) = node.stage_turn.background_path.as_deref() {
                                    asset_candidates.push(bg.to_string());
                                }
                                if let Some(cg) = node.stage_turn.cg_path.as_deref() {
                                    asset_candidates.push(cg.to_string());
                                }
                                for ill in &node.stage_turn.inline_illustrations {
                                    if let Some(img) = ill.image_path.as_deref() {
                                        asset_candidates.push(img.to_string());
                                    }
                                }
                            }
                        }
                        Some(TheaterSyncSessionSummary {
                            id: sum.id,
                            card_id: sum.card_id,
                            updated_at: sum.updated_at,
                            active_leaf_id: sum.active_leaf_id,
                            node_count: sum.node_count,
                            sha256: sum.disk_sha256,
                        })
                    }
                })
                .collect();

            for persona in &catalog.personas {
                if let Some(av) = persona.avatar_path.as_deref() {
                    if !av.trim().is_empty() {
                        asset_candidates.push(av.to_string());
                    }
                }
            }

            let presets: Vec<TheaterSyncPresetSummary> = catalog
                .presets
                .iter()
                .map(|p| TheaterSyncPresetSummary {
                    id: p.id.clone(),
                    sha256: sha256_json(p),
                })
                .collect();

            let worldbooks: Vec<TheaterSyncWorldbookSummary> = catalog
                .worldbooks
                .iter()
                .map(|wb| TheaterSyncWorldbookSummary {
                    id: wb.id.clone(),
                    sha256: sha256_json(wb),
                })
                .collect();

            let global_regexes_sha256 = sha256_json(&catalog.regex_scripts);
            let personas_sha256 = sha256_json(&catalog.personas);

            (
                card_entries,
                sessions,
                presets,
                worldbooks,
                global_regexes_sha256,
                personas_sha256,
                asset_candidates,
                card_gallery_entries,
            )
        };

        let cards_dir = self.theater_dir.join(CATALOG_CARDS_DIR);
        let cards: Vec<TheaterSyncCardSummary> = card_entries
            .into_iter()
            .map(|(id, name, sha256, avatar_path, file_name)| {
                let avatar_sha256 = self
                    .resolve_card_avatar_file_by_parts(&id, avatar_path.as_deref())
                    .and_then(|p| read_stripped_avatar_png(&p).ok())
                    .map(|b| sha256_hex(&b));
                let card_file = cards_dir.join(file_name);
                TheaterSyncCardSummary {
                    id,
                    name,
                    sha256,
                    updated_at: file_mtime_rfc3339(&card_file),
                    avatar_sha256,
                }
            })
            .collect();

        let mut assets_by_rel: BTreeMap<String, PathBuf> = BTreeMap::new();
        for raw_path in asset_candidates {
            if let Some((rel, abs_file)) = self.resolve_local_sync_asset_path_to_rel(&raw_path) {
                assets_by_rel.entry(rel).or_insert(abs_file);
            }
        }
        for (card_id, custom_dir) in card_gallery_entries {
            self.collect_gallery_assets_for_card(
                &card_id,
                custom_dir.as_deref(),
                &mut assets_by_rel,
            );
        }

        let assets: Vec<TheaterSyncAssetSummary> = assets_by_rel
            .into_iter()
            .filter_map(|(rel_path, abs_file)| {
                let meta = std::fs::metadata(&abs_file).ok()?;
                if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_SYNC_ASSET_BYTES {
                    return None;
                }
                let bytes = std::fs::read(&abs_file).ok()?;
                Some(TheaterSyncAssetSummary {
                    rel_path,
                    sha256: sha256_hex(&bytes),
                    bytes: bytes.len() as u64,
                })
            })
            .collect();

        Ok(TheaterSyncManifest {
            device_id: cfg.device_id,
            generated_at: Utc::now().to_rfc3339(),
            cards,
            sessions,
            presets,
            worldbooks,
            global_regexes_sha256,
            personas_sha256,
            assets,
        })
    }

    pub fn export_sync_card(&self, card_id: &str) -> Result<CharacterCard> {
        let mut catalog = self.lock_catalog();
        catalog
            .cards
            .get_cloned(card_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater card '{card_id}' not found")))
    }

    pub fn upsert_sync_card(&self, mut card: CharacterCard) -> Result<bool> {
        self.rewrite_card_asset_paths_for_local(&mut card);
        let mut catalog = self.lock_catalog();
        let incoming_hash = canonical_card_sha256(&card);

        // Preserve local OS-valid avatar_path rather than blindly storing a foreign OS path.
        let existing_avatar = catalog
            .cards
            .get_hot(&card.id)
            .and_then(|c| c.avatar_path.clone())
            .or_else(|| catalog.cards.summary(&card.id).and_then(|s| s.avatar_path.clone()));
        let incoming_path_valid_locally = card
            .avatar_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some_and(|p| Path::new(p).is_file());
        if !incoming_path_valid_locally {
            if let Some(local_av) = existing_avatar.filter(|p| Path::new(p).is_file()) {
                card.avatar_path = Some(local_av);
            } else {
                let candidate = self
                    .theater_dir
                    .join("Avatars")
                    .join(format!("{}.png", safe_sync_filename_stem(&card.id)));
                card.avatar_path = if candidate.is_file() {
                    Some(candidate.to_string_lossy().to_string())
                } else {
                    None
                };
            }
        }

        let card_id = card.id.clone();
        if catalog.cards.contains_id(&card_id) {
            let existing_hash = catalog
                .cards
                .get_hot(&card_id)
                .map(canonical_card_sha256)
                .or_else(|| catalog.cards.summary(&card_id).map(|s| s.canonical_sha256.clone()));
            if existing_hash.as_deref() == Some(incoming_hash.as_str()) {
                return Ok(false);
            }
        }
        catalog.cards.upsert(card);
        self.save_single_card(&mut catalog, &card_id)?;
        self.invalidate_catgod_ledger_for_card(&mut catalog, &card_id)?;
        Ok(true)
    }

    pub fn export_stripped_avatar(&self, card_id: &str) -> Result<Vec<u8>> {
        let card = self.export_sync_card(card_id)?;
        let path = self.resolve_card_avatar_file(&card).ok_or_else(|| {
            AppError::NotFound(format!("Avatar file for card '{card_id}' not found"))
        })?;
        read_stripped_avatar_png(&path).map_err(AppError::from)
    }

    pub fn import_sync_avatar(&self, card_id: &str, png_bytes: &[u8]) -> Result<()> {
        if png_bytes.is_empty() {
            return Err(AppError::Parse("Avatar payload cannot be empty".into()));
        }
        let cleaned = strip_png_text_chunks(png_bytes);
        let ext = if cleaned.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
            "png"
        } else if cleaned.len() >= 12 && &cleaned[..4] == b"RIFF" && &cleaned[8..12] == b"WEBP" {
            "webp"
        } else if cleaned.starts_with(&[0xFF, 0xD8]) {
            "jpg"
        } else {
            "png"
        };
        let avatars_dir = self.theater_dir.join("Avatars");
        std::fs::create_dir_all(&avatars_dir)?;
        let file_path = avatars_dir.join(format!("{}.{ext}", safe_sync_filename_stem(card_id)));
        std::fs::write(&file_path, &cleaned)?;

        let mut catalog = self.lock_catalog();
        if let Some(card) = catalog.cards.get_mut(card_id) {
            card.avatar_path = Some(file_path.to_string_lossy().to_string());
            self.save_single_card(&mut catalog, card_id)?;
        }
        Ok(())
    }

    pub fn export_sync_session(&self, session_id: &str) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        catalog
            .sessions
            .get_cloned(session_id)
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })
    }

    pub fn merge_and_save_sync_session(
        &self,
        mut remote: TheaterSession,
    ) -> Result<(TheaterSession, bool)> {
        self.rewrite_session_asset_paths_for_local(&mut remote);
        remote.ensure_story_tree();
        let session_id = remote.id.clone();
        let mut catalog = self.lock_catalog();

        let (merged, preserved_branch) = if let Some(existing) = catalog.sessions.get_mut(&session_id)
        {
            let (m, preserved) = merge_theater_session(existing, &remote);
            *existing = m.clone();
            (m, preserved)
        } else {
            remote.rebuild_active_turns();
            let card_hint = catalog.cards.get_hot(&remote.card_id).cloned();
            catalog.sessions.push(remote.clone(), card_hint.as_ref());
            (remote, false)
        };

        self.save_single_session(&mut catalog, &session_id)?;
        Ok((merged, preserved_branch))
    }

    pub fn export_sync_config_bundle(
        &self,
        include_api_keys: bool,
    ) -> Result<TheaterSyncConfigBundle> {
        let cfg_dir = self.project_root.join("Config");
        let loaded_cfg = load_runtime_config(&cfg_dir).ok().map(|mut cfg| {
            if include_api_keys {
                // Resolve `${ENV_VAR}` placeholders so Android receives real usable API keys
                // without needing PC's local `.env` file. Never log plaintext secrets.
                cfg.resolve();
            }
            cfg
        });

        let provider_configs = if include_api_keys {
            loaded_cfg
                .as_ref()
                .map(|cfg| cfg.providers.clone().into_iter().collect::<BTreeMap<_, _>>())
        } else {
            None
        };

        let runtime_routes = loaded_cfg.as_ref().map(|cfg| TheaterSyncRuntimeRoutes {
            reason_primary: Some(cfg.reason_primary.clone()),
            reason_backup: Some(cfg.reason_backup.clone()),
            vision_primary: Some(cfg.vision_primary.clone()),
            asr_primary: Some(cfg.asr_primary.clone()),
            image_primary: Some(cfg.image_primary.clone()),
            agent_primary: Some(cfg.agent_primary.clone()),
            memory_primary: Some(cfg.memory_primary.clone()),
            narrative_primary: Some(cfg.narrative_primary.clone()),
            memory_embedding_provider: cfg.memory.embedding_provider.clone(),
            memory_embedding_model: Some(cfg.memory.embedding_model.clone()),
            traveler: Some(cfg.traveler.clone()),
        });

        let (
            presets,
            worldbooks,
            global_regex_scripts,
            personas,
            active_preset_id,
            default_persona_id,
            model_profiles,
            card_preset_prefs,
            card_persona_prefs,
            card_worldbook_prefs,
            card_render_mode_prefs,
            card_consciousness_prefs,
            card_universal_status_prefs,
            card_world_inference_rules,
            card_world_laws,
            card_play_mode_prefs,
            card_budget_tier_prefs,
            inject_typography_guide,
            card_vars,
            global_vars,
            subscriptions,
        ) = {
            let catalog = self.lock_catalog();
            (
                catalog.presets.clone(),
                catalog.worldbooks.clone(),
                catalog.regex_scripts.clone(),
                catalog.personas.clone(),
                catalog.active_preset_id.clone(),
                catalog.default_persona_id.clone(),
                catalog.model_profiles.clone(),
                catalog.card_preset_prefs.clone(),
                catalog.card_persona_prefs.clone(),
                catalog.card_worldbook_prefs.clone(),
                catalog.card_render_mode_prefs.clone(),
                catalog.card_consciousness_prefs.clone(),
                catalog.card_universal_status_prefs.clone(),
                catalog.card_world_inference_rules.clone(),
                catalog.card_world_laws.clone(),
                catalog.card_play_mode_prefs.clone(),
                catalog.card_budget_tier_prefs.clone(),
                Some(catalog.inject_typography_guide),
                catalog.card_vars.clone(),
                catalog.global_vars.clone(),
                catalog.subscriptions.clone(),
            )
        };

        let mut preset_storage: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for preset in &presets {
            if let Ok(entries) = self.get_preset_storage(&preset.id) {
                if !entries.is_empty() {
                    preset_storage.insert(preset.id.clone(), entries);
                }
            }
        }

        Ok(TheaterSyncConfigBundle {
            presets,
            worldbooks,
            global_regex_scripts,
            personas,
            provider_configs,
            runtime_routes,
            active_preset_id,
            default_persona_id,
            model_profiles,
            card_preset_prefs,
            card_persona_prefs,
            card_worldbook_prefs,
            card_render_mode_prefs,
            card_consciousness_prefs,
            card_universal_status_prefs,
            card_world_inference_rules,
            card_world_laws,
            card_play_mode_prefs,
            card_budget_tier_prefs,
            inject_typography_guide,
            card_vars,
            global_vars,
            subscriptions,
            preset_storage,
        })
    }

    fn apply_catalog_bundle_parts(&self, bundle: &mut TheaterSyncConfigBundle) -> Result<bool> {
        let mut changed = false;
        let mut dirty_presets: Vec<String> = Vec::new();
        let mut dirty_worldbooks: Vec<(Worldbook, bool)> = Vec::new();

        let presets = std::mem::take(&mut bundle.presets);
        let worldbooks = std::mem::take(&mut bundle.worldbooks);
        let global_regex_scripts = std::mem::take(&mut bundle.global_regex_scripts);
        let personas = std::mem::take(&mut bundle.personas);
        let model_profiles = std::mem::take(&mut bundle.model_profiles);
        let subscriptions = std::mem::take(&mut bundle.subscriptions);
        let preset_storage = std::mem::take(&mut bundle.preset_storage);

        {
            let mut catalog = self.lock_catalog();

            for preset in presets {
                if let Some(existing) = catalog.presets.iter_mut().find(|p| p.id == preset.id) {
                    if sha256_json(existing) != sha256_json(&preset)
                        && is_incoming_not_older(&existing.updated_at, &preset.updated_at)
                    {
                        *existing = preset.clone();
                        dirty_presets.push(preset.id);
                        changed = true;
                    }
                } else {
                    dirty_presets.push(preset.id.clone());
                    catalog.presets.push(preset);
                    changed = true;
                }
            }

            let mut meta_changed = false;
            for wb in worldbooks {
                if let Some(existing) = catalog.worldbooks.iter_mut().find(|w| w.id == wb.id) {
                    if sha256_json(existing) != sha256_json(&wb)
                        && is_incoming_not_older(&existing.updated_at, &wb.updated_at)
                    {
                        let was_global = existing.enabled_globally;
                        *existing = wb.clone();
                        dirty_worldbooks.push((wb, was_global));
                        meta_changed = true;
                    }
                } else {
                    let was_global = wb.enabled_globally;
                    dirty_worldbooks.push((wb.clone(), was_global));
                    catalog.worldbooks.push(wb);
                    meta_changed = true;
                }
            }

            for script in global_regex_scripts {
                if let Some(existing) = catalog
                    .regex_scripts
                    .iter_mut()
                    .find(|s| s.id == script.id)
                {
                    if sha256_json(existing) != sha256_json(&script) {
                        *existing = script;
                        meta_changed = true;
                    }
                } else {
                    catalog.regex_scripts.push(script);
                    meta_changed = true;
                }
            }

            for mut persona in personas {
                if let Some(av) = persona.avatar_path.as_deref() {
                    if let Some(local) = self.rewrite_asset_path_for_local(av) {
                        persona.avatar_path = Some(local);
                    }
                }
                if let Some(existing) = catalog.personas.iter_mut().find(|p| p.id == persona.id) {
                    if sha256_json(existing) != sha256_json(&persona)
                        && is_incoming_not_older(&existing.updated_at, &persona.updated_at)
                    {
                        *existing = persona;
                        meta_changed = true;
                    }
                } else {
                    catalog.personas.push(persona);
                    meta_changed = true;
                }
            }

            // Merge the 17 Theater catalog preference / metadata fields.
            if let Some(active_pid) = bundle
                .active_preset_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if catalog.active_preset_id.as_deref() != Some(active_pid) {
                    catalog.active_preset_id = Some(active_pid.to_string());
                    meta_changed = true;
                }
            }
            if let Some(default_persona) = bundle
                .default_persona_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if catalog.default_persona_id.as_deref() != Some(default_persona) {
                    catalog.default_persona_id = Some(default_persona.to_string());
                    meta_changed = true;
                }
            }
            for profile in model_profiles {
                if let Some(existing) = catalog
                    .model_profiles
                    .iter_mut()
                    .find(|p| p.id == profile.id)
                {
                    if sha256_json(existing) != sha256_json(&profile) {
                        *existing = profile;
                        meta_changed = true;
                    }
                } else {
                    catalog.model_profiles.push(profile);
                    meta_changed = true;
                }
            }
            for (k, v) in std::mem::take(&mut bundle.card_preset_prefs) {
                if catalog.card_preset_prefs.get(&k) != Some(&v) {
                    catalog.card_preset_prefs.insert(k, v);
                    meta_changed = true;
                }
            }
            for (k, v) in std::mem::take(&mut bundle.card_persona_prefs) {
                if catalog
                    .card_persona_prefs
                    .get(&k)
                    .map(sha256_json)
                    .as_deref()
                    != Some(sha256_json(&v).as_str())
                {
                    catalog.card_persona_prefs.insert(k, v);
                    meta_changed = true;
                }
            }
            for (k, v) in std::mem::take(&mut bundle.card_worldbook_prefs) {
                if catalog.card_worldbook_prefs.get(&k) != Some(&v) {
                    catalog.card_worldbook_prefs.insert(k, v);
                    meta_changed = true;
                }
            }
            for (k, v) in std::mem::take(&mut bundle.card_render_mode_prefs) {
                if catalog
                    .card_render_mode_prefs
                    .get(&k)
                    .map(sha256_json)
                    .as_deref()
                    != Some(sha256_json(&v).as_str())
                {
                    catalog.card_render_mode_prefs.insert(k, v);
                    meta_changed = true;
                }
            }
            for (k, v) in std::mem::take(&mut bundle.card_consciousness_prefs) {
                if catalog
                    .card_consciousness_prefs
                    .get(&k)
                    .map(sha256_json)
                    .as_deref()
                    != Some(sha256_json(&v).as_str())
                {
                    catalog.card_consciousness_prefs.insert(k, v);
                    meta_changed = true;
                }
            }
            for (k, v) in std::mem::take(&mut bundle.card_universal_status_prefs) {
                if catalog
                    .card_universal_status_prefs
                    .get(&k)
                    .map(sha256_json)
                    .as_deref()
                    != Some(sha256_json(&v).as_str())
                {
                    catalog.card_universal_status_prefs.insert(k, v);
                    meta_changed = true;
                }
            }
            for (k, v) in std::mem::take(&mut bundle.card_world_inference_rules) {
                if catalog
                    .card_world_inference_rules
                    .get(&k)
                    .map(sha256_json)
                    .as_deref()
                    != Some(sha256_json(&v).as_str())
                {
                    catalog.card_world_inference_rules.insert(k, v);
                    meta_changed = true;
                }
            }
            for (k, v) in std::mem::take(&mut bundle.card_world_laws) {
                let should_replace = match catalog.card_world_laws.get(&k) {
                    None => true,
                    Some(existing) => {
                        sha256_json(existing) != sha256_json(&v)
                            && v.generated_at >= existing.generated_at
                    }
                };
                if should_replace {
                    catalog.card_world_laws.insert(k, v);
                    meta_changed = true;
                }
            }
            for (k, v) in std::mem::take(&mut bundle.card_play_mode_prefs) {
                if catalog
                    .card_play_mode_prefs
                    .get(&k)
                    .map(sha256_json)
                    .as_deref()
                    != Some(sha256_json(&v).as_str())
                {
                    catalog.card_play_mode_prefs.insert(k, v);
                    meta_changed = true;
                }
            }
            for (k, v) in std::mem::take(&mut bundle.card_budget_tier_prefs) {
                if catalog
                    .card_budget_tier_prefs
                    .get(&k)
                    .map(sha256_json)
                    .as_deref()
                    != Some(sha256_json(&v).as_str())
                {
                    catalog.card_budget_tier_prefs.insert(k, v);
                    meta_changed = true;
                }
            }
            if let Some(flag) = bundle.inject_typography_guide {
                if catalog.inject_typography_guide != flag {
                    catalog.inject_typography_guide = flag;
                    meta_changed = true;
                }
            }
            for (card_id, vars) in std::mem::take(&mut bundle.card_vars) {
                let entry = catalog.card_vars.entry(card_id).or_default();
                for (vk, vv) in vars {
                    if entry.get(&vk) != Some(&vv) {
                        entry.insert(vk, vv);
                        meta_changed = true;
                    }
                }
            }
            for (vk, vv) in std::mem::take(&mut bundle.global_vars) {
                if catalog.global_vars.get(&vk) != Some(&vv) {
                    catalog.global_vars.insert(vk, vv);
                    meta_changed = true;
                }
            }
            for sub in subscriptions {
                if let Some(existing) = catalog.subscriptions.iter_mut().find(|s| s.id == sub.id) {
                    if sha256_json(existing) != sha256_json(&sub) {
                        *existing = sub;
                        meta_changed = true;
                    }
                } else {
                    catalog.subscriptions.push(sub);
                    meta_changed = true;
                }
            }

            for pid in &dirty_presets {
                self.save_single_preset(&mut catalog, pid)?;
            }
            for (wb, was_global) in &dirty_worldbooks {
                self.invalidate_catgod_ledger_for_worldbook(&mut catalog, wb, *was_global)?;
            }
            if meta_changed {
                self.save_meta_only(&mut catalog)?;
                changed = true;
            }
        }

        for (preset_id, incoming_entries) in preset_storage {
            if incoming_entries.is_empty() {
                continue;
            }
            let mut merged_entries = self.get_preset_storage(&preset_id).unwrap_or_default();
            let mut storage_changed = false;
            for (k, v) in incoming_entries {
                if merged_entries.get(&k) != Some(&v) {
                    merged_entries.insert(k, v);
                    storage_changed = true;
                }
            }
            if storage_changed {
                self.set_preset_storage(&preset_id, merged_entries)?;
                changed = true;
            }
        }

        Ok(changed)
    }

    fn apply_runtime_config_bundle_parts_unlocked(
        &self,
        provider_configs: Option<BTreeMap<String, ProviderConfig>>,
        runtime_routes: Option<TheaterSyncRuntimeRoutes>,
    ) -> Result<bool> {
        let has_providers = provider_configs
            .as_ref()
            .is_some_and(|providers| !providers.is_empty());
        if !has_providers && runtime_routes.is_none() {
            return Ok(false);
        }

        let cfg_dir = self.project_root.join("Config");
        let setting_path = cfg_dir.join("setting.yaml");
        let mut runtime_cfg = load_or_create_runtime_config(&cfg_dir)?;
        let before_hash = sha256_json(&runtime_cfg);

        if let Some(providers) = provider_configs {
            for (name, prov) in providers {
                runtime_cfg.providers.insert(name, prov);
            }
        }

        if let Some(routes) = runtime_routes {
            let can_apply_route =
                |route: &ModelRoute, providers: &HashMap<String, ProviderConfig>| -> bool {
                    let prov = route.provider.trim();
                    prov.is_empty() || providers.contains_key(prov)
                };
            if let Some(route) = routes.reason_primary {
                if route.is_enabled() && can_apply_route(&route, &runtime_cfg.providers) {
                    runtime_cfg.reason_primary = route;
                }
            }
            if let Some(route) = routes.reason_backup {
                if can_apply_route(&route, &runtime_cfg.providers) {
                    runtime_cfg.reason_backup = route;
                }
            }
            if let Some(route) = routes.vision_primary {
                if can_apply_route(&route, &runtime_cfg.providers) {
                    runtime_cfg.vision_primary = route;
                }
            }
            if let Some(route) = routes.asr_primary {
                if can_apply_route(&route, &runtime_cfg.providers) {
                    runtime_cfg.asr_primary = route;
                }
            }
            if let Some(route) = routes.image_primary {
                if can_apply_route(&route, &runtime_cfg.providers) {
                    runtime_cfg.image_primary = route;
                }
            }
            if let Some(route) = routes.agent_primary {
                if can_apply_route(&route, &runtime_cfg.providers) {
                    runtime_cfg.agent_primary = route;
                }
            }
            if let Some(route) = routes.memory_primary {
                if can_apply_route(&route, &runtime_cfg.providers) {
                    runtime_cfg.memory_primary = route;
                }
            }
            if let Some(route) = routes.narrative_primary {
                if can_apply_route(&route, &runtime_cfg.providers) {
                    runtime_cfg.narrative_primary = route;
                }
            }
            if let Some(emb_prov) = routes.memory_embedding_provider {
                let trimmed = emb_prov.trim();
                if trimmed.is_empty()
                    || trimmed == "local_e5_small"
                    || runtime_cfg.providers.contains_key(trimmed)
                {
                    runtime_cfg.memory.embedding_provider = if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_string())
                    };
                }
            }
            if let Some(emb_model) = routes.memory_embedding_model {
                if !emb_model.trim().is_empty() {
                    runtime_cfg.memory.embedding_model = emb_model;
                }
            }
            if let Some(traveler) = routes.traveler {
                if !traveler.name.trim().is_empty() || !traveler.persona.trim().is_empty() {
                    runtime_cfg.traveler = traveler;
                }
            }
        }

        if sha256_json(&runtime_cfg) == before_hash {
            return Ok(false);
        }
        save_runtime_config_to(&runtime_cfg, &setting_path)?;
        Ok(true)
    }

    /// Async-safe import that acquires `runtime_config_write_lock()` before persisting
    /// `Config/setting.yaml` and propagates write errors instead of silently ignoring them.
    pub async fn import_sync_config_bundle_async(
        &self,
        mut bundle: TheaterSyncConfigBundle,
    ) -> Result<bool> {
        let mut changed = self.apply_catalog_bundle_parts(&mut bundle)?;
        let provider_configs = bundle.provider_configs.take();
        let runtime_routes = bundle.runtime_routes.take();
        if provider_configs
            .as_ref()
            .is_some_and(|providers| !providers.is_empty())
            || runtime_routes.is_some()
        {
            let _guard = runtime_config_write_lock().lock().await;
            if self.apply_runtime_config_bundle_parts_unlocked(provider_configs, runtime_routes)? {
                changed = true;
            }
        }
        Ok(changed)
    }

    pub fn import_sync_config_bundle(&self, mut bundle: TheaterSyncConfigBundle) -> Result<bool> {
        let mut changed = self.apply_catalog_bundle_parts(&mut bundle)?;
        let provider_configs = bundle.provider_configs.take();
        let runtime_routes = bundle.runtime_routes.take();
        if provider_configs
            .as_ref()
            .is_some_and(|providers| !providers.is_empty())
            || runtime_routes.is_some()
        {
            let _guard = if tokio::runtime::Handle::try_current().is_err() {
                Some(runtime_config_write_lock().blocking_lock())
            } else {
                None
            };
            if self.apply_runtime_config_bundle_parts_unlocked(provider_configs, runtime_routes)? {
                changed = true;
            }
        }
        Ok(changed)
    }

    /// Bidirectional LAN / Tailscale direct peer sync against a PC `sync_server`.
    pub async fn sync_with_lan_peer(
        &self,
        base_url: &str,
        token: &str,
        include_avatars: bool,
        include_api_keys: bool,
    ) -> Result<TheaterSyncReport> {
        let base = normalize_base_url(base_url)?;
        let token = token.trim();
        let client = build_sync_http_client()?;

        let auth_header = format!("Bearer {token}");

        // 1. Fetch remote manifest & build local manifest.
        let remote_manifest: TheaterSyncManifest = client
            .get(format!("{base}/api/sync/manifest"))
            .header("Authorization", &auth_header)
            .send()
            .await?
            .error_for_status()
            .map_err(|e| AppError::Api(format!("拉取远端同步清单失败：{e}")))?
            .json()
            .await?;
        let local_manifest = self.build_sync_manifest()?;

        let local_cards: HashMap<&str, &TheaterSyncCardSummary> = local_manifest
            .cards
            .iter()
            .map(|c| (c.id.as_str(), c))
            .collect();
        let remote_cards: HashMap<&str, &TheaterSyncCardSummary> = remote_manifest
            .cards
            .iter()
            .map(|c| (c.id.as_str(), c))
            .collect();

        let mut pulled_cards = 0usize;
        let mut pushed_cards = 0usize;
        let mut pulled_avatars = 0usize;
        let mut pulled_assets = 0usize;
        let mut pushed_assets = 0usize;

        // 2. Pull missing / changed cards from remote.
        for r_card in &remote_manifest.cards {
            let needs_pull = match local_cards.get(r_card.id.as_str()) {
                None => true,
                Some(l_card) => {
                    l_card.sha256 != r_card.sha256 && r_card.updated_at >= l_card.updated_at
                }
            };
            if needs_pull {
                let enc_id = url_encode_segment(&r_card.id);
                let card: CharacterCard = client
                    .get(format!("{base}/api/sync/card/{enc_id}"))
                    .header("Authorization", &auth_header)
                    .send()
                    .await?
                    .error_for_status()?
                    .json()
                    .await?;
                if self.upsert_sync_card(card)? {
                    pulled_cards += 1;
                }
            }
        }

        // 3. Push local-only (or newer locally changed) cards to remote.
        for l_card in &local_manifest.cards {
            let needs_push = match remote_cards.get(l_card.id.as_str()) {
                None => true,
                Some(r_card) => {
                    l_card.sha256 != r_card.sha256 && l_card.updated_at > r_card.updated_at
                }
            };
            if needs_push {
                let card = self.export_sync_card(&l_card.id)?;
                let enc_id = url_encode_segment(&l_card.id);
                client
                    .put(format!("{base}/api/sync/card/{enc_id}"))
                    .header("Authorization", &auth_header)
                    .json(&card)
                    .send()
                    .await?
                    .error_for_status()?;
                pushed_cards += 1;
            }
        }

        // 4. Sync stripped PNG avatars on demand when enabled (respecting card updated_at LWW).
        if include_avatars {
            for r_card in &remote_manifest.cards {
                let local_card = local_cards.get(r_card.id.as_str()).copied();
                if should_pull_sync_avatar(local_card, r_card) {
                    let enc_id = url_encode_segment(&r_card.id);
                    let resp = client
                        .get(format!("{base}/api/sync/avatar/{enc_id}"))
                        .header("Authorization", &auth_header)
                        .send()
                        .await?;
                    if resp.status().is_success() {
                        let bytes = resp.bytes().await?;
                        if !bytes.is_empty() {
                            self.import_sync_avatar(&r_card.id, &bytes)?;
                            pulled_avatars += 1;
                        }
                    }
                }
            }
            for l_card in &local_manifest.cards {
                let remote_card = remote_cards.get(l_card.id.as_str()).copied();
                if should_push_sync_avatar(l_card, remote_card) {
                    if let Ok(bytes) = self.export_stripped_avatar(&l_card.id) {
                        let enc_id = url_encode_segment(&l_card.id);
                        let _ = client
                            .put(format!("{base}/api/sync/avatar/{enc_id}"))
                            .header("Authorization", &auth_header)
                            .header("Content-Type", "image/png")
                            .body(bytes)
                            .send()
                            .await;
                    }
                }
            }
        }

        // 4b. Deduplicated binary assets (expression sprites, gallery images, CGs, backdrops,
        //     inline illustrations, persona avatars) synced by SHA-256 under 16 MiB cap.
        if include_avatars {
            let local_assets: HashMap<&str, &TheaterSyncAssetSummary> = local_manifest
                .assets
                .iter()
                .map(|a| (a.rel_path.as_str(), a))
                .collect();
            let remote_assets: HashMap<&str, &TheaterSyncAssetSummary> = remote_manifest
                .assets
                .iter()
                .map(|a| (a.rel_path.as_str(), a))
                .collect();

            for r_asset in &remote_manifest.assets {
                if r_asset.bytes == 0 || r_asset.bytes > MAX_SYNC_ASSET_BYTES {
                    continue;
                }
                let needs_pull = match local_assets.get(r_asset.rel_path.as_str()) {
                    None => true,
                    Some(l_asset) => l_asset.sha256 != r_asset.sha256,
                };
                if needs_pull {
                    let enc_path = url_encode_segment(&r_asset.rel_path);
                    if let Ok(resp) = client
                        .get(format!("{base}/api/sync/asset?path={enc_path}"))
                        .header("Authorization", &auth_header)
                        .send()
                        .await
                    {
                        if resp.status().is_success() {
                            if let Ok(bytes) = resp.bytes().await {
                                if !bytes.is_empty()
                                    && (bytes.len() as u64) <= MAX_SYNC_ASSET_BYTES
                                    && self.import_sync_asset(&r_asset.rel_path, &bytes).is_ok()
                                {
                                    pulled_assets += 1;
                                }
                            }
                        }
                    }
                }
            }

            for l_asset in &local_manifest.assets {
                if l_asset.bytes == 0 || l_asset.bytes > MAX_SYNC_ASSET_BYTES {
                    continue;
                }
                if remote_assets.contains_key(l_asset.rel_path.as_str()) {
                    continue;
                }
                if let Ok((bytes, mime)) = self.export_sync_asset(&l_asset.rel_path) {
                    let enc_path = url_encode_segment(&l_asset.rel_path);
                    if let Ok(resp) = client
                        .put(format!("{base}/api/sync/asset?path={enc_path}"))
                        .header("Authorization", &auth_header)
                        .header("Content-Type", mime)
                        .body(bytes)
                        .send()
                        .await
                    {
                        if resp.status().is_success() {
                            pushed_assets += 1;
                        }
                    }
                }
            }
        }

        // 5. Bidirectional config bundle sync.
        let mut synced_config_bundle = false;
        let bundle_resp = client
            .get(format!(
                "{base}/api/sync/bundle/config?include_api_keys={}",
                if include_api_keys { "true" } else { "false" }
            ))
            .header("Authorization", &auth_header)
            .send()
            .await?;
        if bundle_resp.status().is_success() {
            let remote_bundle: TheaterSyncConfigBundle = bundle_resp.json().await?;
            self.import_sync_config_bundle_async(remote_bundle).await?;
            synced_config_bundle = true;
        }
        let local_bundle = self.export_sync_config_bundle(include_api_keys)?;
        let push_bundle_resp = client
            .post(format!("{base}/api/sync/bundle/config"))
            .header("Authorization", &auth_header)
            .json(&local_bundle)
            .send()
            .await?;
        if push_bundle_resp.status().is_success() {
            synced_config_bundle = true;
        }

        // 6. Conflict-free CRDT session merge for the union of session IDs.
        let local_sessions: HashMap<&str, &TheaterSyncSessionSummary> = local_manifest
            .sessions
            .iter()
            .map(|s| (s.id.as_str(), s))
            .collect();
        let remote_sessions: HashMap<&str, &TheaterSyncSessionSummary> = remote_manifest
            .sessions
            .iter()
            .map(|s| (s.id.as_str(), s))
            .collect();
        let mut all_session_ids: Vec<String> = local_sessions
            .keys()
            .chain(remote_sessions.keys())
            .map(|s| (*s).to_string())
            .collect();
        all_session_ids.sort();
        all_session_ids.dedup();

        let mut merged_sessions = 0usize;
        let mut preserved_branches = 0usize;

        for sid in all_session_ids {
            let l_sum = local_sessions.get(sid.as_str()).copied();
            let r_sum = remote_sessions.get(sid.as_str()).copied();
            if let (Some(l), Some(r)) = (l_sum, r_sum) {
                if l.sha256 == r.sha256 {
                    continue;
                }
            }
            let enc_id = url_encode_segment(&sid);
            match (l_sum, r_sum) {
                (Some(_), Some(_)) => {
                    let local_sess = self.export_sync_session(&sid)?;
                    let resp: RemoteSessionMergeResponse = client
                        .post(format!("{base}/api/sync/session/{enc_id}/merge"))
                        .header("Authorization", &auth_header)
                        .json(&local_sess)
                        .send()
                        .await?
                        .error_for_status()?
                        .json()
                        .await?;
                    let (_, local_preserved) = self.merge_and_save_sync_session(resp.session)?;
                    merged_sessions += 1;
                    if resp.preserved_branch || local_preserved {
                        preserved_branches += 1;
                    }
                }
                (None, Some(_)) => {
                    let remote_sess: TheaterSession = client
                        .get(format!("{base}/api/sync/session/{enc_id}"))
                        .header("Authorization", &auth_header)
                        .send()
                        .await?
                        .error_for_status()?
                        .json()
                        .await?;
                    let (_, preserved) = self.merge_and_save_sync_session(remote_sess)?;
                    merged_sessions += 1;
                    if preserved {
                        preserved_branches += 1;
                    }
                }
                (Some(_), None) => {
                    let local_sess = self.export_sync_session(&sid)?;
                    let resp = client
                        .post(format!("{base}/api/sync/session/{enc_id}/merge"))
                        .header("Authorization", &auth_header)
                        .json(&local_sess)
                        .send()
                        .await?
                        .error_for_status()?;
                    if let Ok(parsed) = resp.json::<RemoteSessionMergeResponse>().await {
                        let (_, local_preserved) =
                            self.merge_and_save_sync_session(parsed.session)?;
                        if parsed.preserved_branch || local_preserved {
                            preserved_branches += 1;
                        }
                    }
                    merged_sessions += 1;
                }
                (None, None) => {}
            }
        }

        let synced_at = Utc::now().to_rfc3339();
        let message = format!(
            "局域网双向同步完成：拉取卡片 {pulled_cards} 张、推送卡片 {pushed_cards} 张、拉取头像 {pulled_avatars} 张、同步素材 {pulled_assets}/{pushed_assets} 个、合并存档 {merged_sessions} 个（保留双端分支 {preserved_branches} 处）"
        );
        self.record_sync_result(&synced_at, &message);

        Ok(TheaterSyncReport {
            ok: true,
            target: "lan".into(),
            pulled_cards,
            pushed_cards,
            pulled_avatars,
            pulled_assets,
            pushed_assets,
            merged_sessions,
            preserved_branches,
            synced_config_bundle,
            synced_at,
            message,
        })
    }

    /// Cloud WebDAV incremental sync under `<url>/elaina-theater-sync/`.
    pub async fn sync_with_webdav(
        &self,
        url: &str,
        username: &str,
        password: &str,
        include_avatars: bool,
        include_api_keys: bool,
    ) -> Result<TheaterSyncReport> {
        let base = normalize_base_url(url)?;
        let client = build_sync_http_client()?;
        let root_url = format!("{base}/{WEBDAV_SYNC_ROOT}");

        let mkcol_method = reqwest::Method::from_bytes(b"MKCOL")
            .map_err(|e| AppError::Other(format!("Invalid MKCOL method: {e}")))?;

        // 1. Ensure remote WebDAV directory hierarchy exists (405/301/409 mean already exists).
        for sub in ["", "/cards", "/avatars", "/sessions"] {
            let dir_url = format!("{root_url}{sub}/");
            let mut req = client.request(mkcol_method.clone(), &dir_url);
            if !username.trim().is_empty() {
                req = req.basic_auth(username.trim(), Some(password));
            }
            let resp = req.send().await?;
            let status = resp.status().as_u16();
            if !matches!(status, 200 | 201 | 204 | 301 | 405 | 409) {
                return Err(AppError::Api(format!(
                    "WebDAV MKCOL {dir_url} 失败 (HTTP {status})"
                )));
            }
        }

        let attach_auth = |req: reqwest::RequestBuilder| -> reqwest::RequestBuilder {
            if !username.trim().is_empty() {
                req.basic_auth(username.trim(), Some(password))
            } else {
                req
            }
        };

        // 2. Load remote manifest if it exists.
        let manifest_url = format!("{root_url}/manifest.json");
        let manifest_resp = attach_auth(client.get(&manifest_url)).send().await?;
        let remote_manifest: TheaterSyncManifest = if manifest_resp.status().is_success() {
            manifest_resp.json().await.unwrap_or_default()
        } else if manifest_resp.status().as_u16() == 404 {
            TheaterSyncManifest::default()
        } else {
            return Err(AppError::Api(format!(
                "读取 WebDAV 清单失败 (HTTP {})",
                manifest_resp.status()
            )));
        };

        let local_manifest = self.build_sync_manifest()?;
        let local_cards: HashMap<&str, &TheaterSyncCardSummary> = local_manifest
            .cards
            .iter()
            .map(|c| (c.id.as_str(), c))
            .collect();
        let remote_cards: HashMap<&str, &TheaterSyncCardSummary> = remote_manifest
            .cards
            .iter()
            .map(|c| (c.id.as_str(), c))
            .collect();

        let mut pulled_cards = 0usize;
        let mut pushed_cards = 0usize;
        let mut pulled_avatars = 0usize;

        // 3. Pull missing / newer cards from WebDAV.
        for r_card in &remote_manifest.cards {
            let needs_pull = match local_cards.get(r_card.id.as_str()) {
                None => true,
                Some(l_card) => {
                    l_card.sha256 != r_card.sha256 && r_card.updated_at >= l_card.updated_at
                }
            };
            if needs_pull {
                let stem = safe_sync_filename_stem(&r_card.id);
                let resp = attach_auth(client.get(format!("{root_url}/cards/{stem}.json")))
                    .send()
                    .await?;
                if resp.status().is_success() {
                    let card: CharacterCard = resp.json().await?;
                    if self.upsert_sync_card(card)? {
                        pulled_cards += 1;
                    }
                }
            }
        }

        // 4. Push local-only / newer cards to WebDAV.
        for l_card in &local_manifest.cards {
            let needs_push = match remote_cards.get(l_card.id.as_str()) {
                None => true,
                Some(r_card) => {
                    l_card.sha256 != r_card.sha256 && l_card.updated_at > r_card.updated_at
                }
            };
            if needs_push {
                let card = self.export_sync_card(&l_card.id)?;
                let stem = safe_sync_filename_stem(&l_card.id);
                attach_auth(client.put(format!("{root_url}/cards/{stem}.json")))
                    .header("Content-Type", "application/json")
                    .json(&card)
                    .send()
                    .await?
                    .error_for_status()?;
                pushed_cards += 1;
            }
        }

        // 5. Sync stripped avatars on WebDAV when enabled (respecting card updated_at LWW).
        if include_avatars {
            for r_card in &remote_manifest.cards {
                let local_card = local_cards.get(r_card.id.as_str()).copied();
                if should_pull_sync_avatar(local_card, r_card) {
                    let stem = safe_sync_filename_stem(&r_card.id);
                    let resp = attach_auth(client.get(format!("{root_url}/avatars/{stem}.png")))
                        .send()
                        .await?;
                    if resp.status().is_success() {
                        let bytes = resp.bytes().await?;
                        if !bytes.is_empty() {
                            self.import_sync_avatar(&r_card.id, &bytes)?;
                            pulled_avatars += 1;
                        }
                    }
                }
            }
            for l_card in &local_manifest.cards {
                let remote_card = remote_cards.get(l_card.id.as_str()).copied();
                if should_push_sync_avatar(l_card, remote_card) {
                    if let Ok(bytes) = self.export_stripped_avatar(&l_card.id) {
                        let stem = safe_sync_filename_stem(&l_card.id);
                        let _ = attach_auth(client.put(format!("{root_url}/avatars/{stem}.png")))
                            .header("Content-Type", "image/png")
                            .body(bytes)
                            .send()
                            .await;
                    }
                }
            }
        }

        // 6. Config bundle pull + merge + push.
        let bundle_url = format!("{root_url}/config_bundle.json");
        let bundle_resp = attach_auth(client.get(&bundle_url)).send().await?;
        if bundle_resp.status().is_success() {
            if let Ok(remote_bundle) = bundle_resp.json::<TheaterSyncConfigBundle>().await {
                self.import_sync_config_bundle_async(remote_bundle).await?;
            }
        }
        let merged_bundle = self.export_sync_config_bundle(include_api_keys)?;
        attach_auth(client.put(&bundle_url))
            .header("Content-Type", "application/json")
            .json(&merged_bundle)
            .send()
            .await?
            .error_for_status()?;
        let synced_config_bundle = true;

        // 7. CRDT Story-Tree session sync over WebDAV.
        let local_sessions: HashMap<&str, &TheaterSyncSessionSummary> = local_manifest
            .sessions
            .iter()
            .map(|s| (s.id.as_str(), s))
            .collect();
        let remote_sessions: HashMap<&str, &TheaterSyncSessionSummary> = remote_manifest
            .sessions
            .iter()
            .map(|s| (s.id.as_str(), s))
            .collect();
        let mut all_session_ids: Vec<String> = local_sessions
            .keys()
            .chain(remote_sessions.keys())
            .map(|s| (*s).to_string())
            .collect();
        all_session_ids.sort();
        all_session_ids.dedup();

        let mut merged_sessions = 0usize;
        let mut preserved_branches = 0usize;

        for sid in all_session_ids {
            let l_sum = local_sessions.get(sid.as_str()).copied();
            let r_sum = remote_sessions.get(sid.as_str()).copied();
            if let (Some(l), Some(r)) = (l_sum, r_sum) {
                if l.sha256 == r.sha256 {
                    continue;
                }
            }
            let stem = safe_sync_filename_stem(&sid);
            let sess_url = format!("{root_url}/sessions/{stem}.json");
            match (l_sum, r_sum) {
                (Some(_), Some(_)) => {
                    let resp = attach_auth(client.get(&sess_url)).send().await?;
                    if resp.status().is_success() {
                        let remote_sess: TheaterSession = resp.json().await?;
                        let (merged, preserved) =
                            self.merge_and_save_sync_session(remote_sess)?;
                        attach_auth(client.put(&sess_url))
                            .header("Content-Type", "application/json")
                            .json(&merged)
                            .send()
                            .await?
                            .error_for_status()?;
                        merged_sessions += 1;
                        if preserved {
                            preserved_branches += 1;
                        }
                    }
                }
                (None, Some(_)) => {
                    let resp = attach_auth(client.get(&sess_url)).send().await?;
                    if resp.status().is_success() {
                        let remote_sess: TheaterSession = resp.json().await?;
                        let (_, preserved) = self.merge_and_save_sync_session(remote_sess)?;
                        merged_sessions += 1;
                        if preserved {
                            preserved_branches += 1;
                        }
                    }
                }
                (Some(_), None) => {
                    let local_sess = self.export_sync_session(&sid)?;
                    attach_auth(client.put(&sess_url))
                        .header("Content-Type", "application/json")
                        .json(&local_sess)
                        .send()
                        .await?
                        .error_for_status()?;
                    merged_sessions += 1;
                }
                (None, None) => {}
            }
        }

        // 8. Publish updated manifest back to WebDAV.
        let updated_manifest = self.build_sync_manifest()?;
        attach_auth(client.put(&manifest_url))
            .header("Content-Type", "application/json")
            .json(&updated_manifest)
            .send()
            .await?
            .error_for_status()?;

        let synced_at = Utc::now().to_rfc3339();
        let message = format!(
            "WebDAV 云端同步完成：拉取卡片 {pulled_cards} 张、推送卡片 {pushed_cards} 张、拉取头像 {pulled_avatars} 张、合并存档 {merged_sessions} 个（保留双端分支 {preserved_branches} 处）"
        );
        self.record_sync_result(&synced_at, &message);

        Ok(TheaterSyncReport {
            ok: true,
            target: "webdav".into(),
            pulled_cards,
            pushed_cards,
            pulled_avatars,
            pulled_assets: 0,
            pushed_assets: 0,
            merged_sessions,
            preserved_branches,
            synced_config_bundle,
            synced_at,
            message,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stage::{
        LorebookEntry, LorebookPosition, LorebookSelectiveLogic, PromptRole, RegexPlacement,
        RegexScript, TavernHelperScript, TheaterPersonaAnalyzerConfig, VoiceBinding,
    };

    fn legacy_reference_canonical_card_sha256(card: &CharacterCard) -> (Vec<u8>, String) {
        let mut normalized = card.clone();
        normalized.avatar_path = None;
        let bytes = serde_json::to_vec(&normalized).expect("serialize cloned normalized card");
        let digest = sha256_hex(&bytes);
        (bytes, digest)
    }

    #[test]
    fn streaming_canonical_card_sha256_matches_clone_to_vec_byte_for_byte() {
        let mut sprites = BTreeMap::new();
        sprites.insert("neutral".into(), "sprites/neutral.png".into());
        sprites.insert("happy".into(), "sprites/happy.png".into());

        let mut ext_map = serde_json::Map::new();
        ext_map.insert("fav".into(), json!(true));
        ext_map.insert("nested".into(), json!({ "ver": 2, "tags": ["a", "b"] }));

        let full_card = CharacterCard {
            id: "card_sha_parity_01".into(),
            name: "Parity Character".into(),
            character_version: "2.4.1".into(),
            source_update_url: Some("https://example.invalid/card.json".into()),
            description: "长文本描述内容，用于跨越 4096 字节流式缓冲区边界。".repeat(220),
            personality: "沉静克制".into(),
            scenario: "港口旅店雨夜".into(),
            first_mes: "欢迎来到异国旅店。".into(),
            mes_example: "<START>\n{{user}}: 你好\n{{char}}: 欢迎。".into(),
            system_prompt: "Keep narrative tone consistent.".into(),
            creator_notes: "Parity test notes.".into(),
            post_history_instructions: "Stay in character.".into(),
            alternate_greetings: vec!["第二开场白".into(), "第三开场白".into()],
            tags: vec!["奇幻".into(), "测试".into()],
            visual_kind: CharacterVisualKind::CardAvatar,
            avatar_path: Some("C:\\Users\\tester\\Elaina\\Data\\Theater\\avatars\\test.png".into()),
            expression_sprites: sprites,
            voice_binding: Some(VoiceBinding {
                provider: Some("gpt_sovits".into()),
                model: "elaina_zh".into(),
                language: "zh".into(),
                speaker: Some("elaina".into()),
                style: Some("calm".into()),
                ref_audio_path: None,
            }),
            memory_scope: MemoryScope::Isolated,
            lorebook: vec![LorebookEntry {
                id: "lore_1".into(),
                name: "红茶条目".into(),
                keys: vec!["红茶".into(), "旅店".into()],
                secondary_keys: vec!["雨夜".into()],
                content: "港镇旅店的红茶配方。".into(),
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
            linked_worldbooks: vec!["wb_01".into()],
            regex_scripts: vec![RegexScript {
                id: "rx_1".into(),
                name: "Strip test".into(),
                enabled: true,
                find_regex: "/foo/g".into(),
                replace_string: "bar".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: false,
                prompt_only: false,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            }],
            tavern_helper_scripts: vec![TavernHelperScript {
                id: "th_1".into(),
                name: "Helper".into(),
                content: "console.log('parity');".into(),
                info: String::new(),
                enabled: true,
                buttons: Vec::new(),
                data_json: Some("{\"v\":1}".into()),
            }],
            ruby_analyzer_config: Some(TheaterPersonaAnalyzerConfig::default()),
            creator: Some("Tester".into()),
            depth_prompt: Some(json!({ "prompt": "Depth hint", "depth": 4 })),
            extensions: Some(ext_map),
            is_summary: false,
        };

        let mut summary_flag_card = full_card.clone();
        summary_flag_card.is_summary = true;
        summary_flag_card.avatar_path = Some("/data/user/0/app/files/avatars/test.png".into());

        let mut minimal_card = CharacterCard::default();
        minimal_card.id = "card_minimal".into();
        minimal_card.name = "Minimal".into();

        for (label, card) in [
            ("minimal", minimal_card),
            ("full", full_card.clone()),
            ("summary_flag_and_android_path", summary_flag_card),
        ] {
            let (ref_bytes, ref_hash) = legacy_reference_canonical_card_sha256(&card);
            let canonical_bytes = serde_json::to_vec(&CanonicalCardRef::from_card(&card))
                .expect("serialize CanonicalCardRef");
            assert_eq!(
                canonical_bytes, ref_bytes,
                "CanonicalCardRef JSON bytes drifted for case '{label}'"
            );
            let fast_hash = canonical_card_sha256(&card);
            assert_eq!(
                fast_hash, ref_hash,
                "canonical_card_sha256 digest mismatch for case '{label}'"
            );
        }

        // Cross-OS avatar paths MUST yield identical canonical hashes.
        let mut android_same = full_card.clone();
        android_same.avatar_path = Some("/storage/emulated/0/elaina/avatar.png".into());
        assert_eq!(
            canonical_card_sha256(&full_card),
            canonical_card_sha256(&android_same),
            "different OS avatar_path must hash identically"
        );
    }

    #[test]
    fn streaming_sha256_json_matches_to_vec_across_buffer_boundaries() {
        for payload_len in [0usize, 1, 63, 64, 65, 4095, 4096, 4097, 16384] {
            let val = json!({
                "len": payload_len,
                "data": "x".repeat(payload_len),
                "arr": [1, 2, 3, true, null, "中文"],
            });
            let expected = sha256_hex(&serde_json::to_vec(&val).unwrap());
            let actual = sha256_json(&val);
            assert_eq!(
                actual, expected,
                "streaming sha256_json mismatch at payload_len={payload_len}"
            );
        }
    }

    #[test]
    fn merge_theater_session_preserves_branch_universal_states_and_config() {
        use crate::domain::stage::{
            TheaterUniversalSceneState, TheaterUniversalStatusConfig, TheaterUniversalTheme,
            TheaterUniversalWorldState,
        };

        let tmp = std::env::temp_dir().join(format!(
            "elaina_sync_univ_merge_{}",
            new_protocol_id("dir")
        ));
        let mgr = TheaterManager::new(&tmp);
        let mut base = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("Universal Merge"), None)
            .unwrap();
        let root_id = base.active_leaf_id.clone().unwrap();
        base.updated_at = "2026-12-26T07:00:00Z".into();

        let make_world = |loc: &str, ts: Option<u64>| TheaterUniversalWorldState {
            scene: TheaterUniversalSceneState {
                current_location_name: loc.into(),
                ..Default::default()
            },
            last_updated_at: ts,
            ..Default::default()
        };

        // PC is newer overall (`primary`), has `universal_status_config = None`,
        // an older root state (ts=100), and its own branch state `n_pc`.
        let mut pc = base.clone();
        let mut n_pc = pc.story_nodes[0].clone();
        n_pc.id = "n_pc".into();
        n_pc.parent_id = Some(root_id.clone());
        n_pc.stage_turn.id = "n_pc".into();
        n_pc.created_at = "2026-12-26T08:10:00Z".into();
        pc.story_nodes.push(n_pc);
        pc.active_leaf_id = Some("n_pc".into());
        pc.updated_at = "2026-12-26T08:10:00Z".into();
        pc.universal_status_config = None;
        pc.branch_universal_states
            .insert(root_id.clone(), make_world("旧港口", Some(100)));
        pc.branch_universal_states
            .insert("n_pc".into(), make_world("钟楼顶层", Some(150)));

        // Android is slightly older overall (`secondary`), has `universal_status_config = Some`,
        // a newer root state (ts=250), and its own divergent branch state `n_and`.
        let mut android = base.clone();
        let mut n_and = android.story_nodes[0].clone();
        n_and.id = "n_and".into();
        n_and.parent_id = Some(root_id.clone());
        n_and.stage_turn.id = "n_and".into();
        n_and.created_at = "2026-12-26T08:05:00Z".into();
        android.story_nodes.push(n_and);
        android.active_leaf_id = Some("n_and".into());
        android.updated_at = "2026-12-26T08:05:00Z".into();
        android.universal_status_config = Some(TheaterUniversalStatusConfig {
            enabled: true,
            theme: TheaterUniversalTheme::Fantasy,
            ..Default::default()
        });
        android
            .branch_universal_states
            .insert(root_id.clone(), make_world("雨夜港口", Some(250)));
        android
            .branch_universal_states
            .insert("n_and".into(), make_world("海港酒馆", Some(260)));

        let (merged, preserved) = merge_theater_session(&pc, &android);
        assert!(preserved, "divergent offline leaves must be preserved");
        assert_eq!(
            merged
                .universal_status_config
                .as_ref()
                .map(|c| (c.enabled, c.theme)),
            Some((true, TheaterUniversalTheme::Fantasy)),
            "secondary universal_status_config must backfill when primary is None"
        );
        assert_eq!(
            merged
                .branch_universal_states
                .get(&root_id)
                .map(|s| (s.scene.current_location_name.as_str(), s.last_updated_at)),
            Some(("雨夜港口", Some(250))),
            "shared branch key must keep newer last_updated_at"
        );
        assert_eq!(
            merged
                .branch_universal_states
                .get("n_pc")
                .map(|s| s.scene.current_location_name.as_str()),
            Some("钟楼顶层"),
            "primary branch universal state must be retained"
        );
        assert_eq!(
            merged
                .branch_universal_states
                .get("n_and")
                .map(|s| s.scene.current_location_name.as_str()),
            Some("海港酒馆"),
            "secondary divergent branch universal state must be preserved"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn import_sync_config_bundle_enforces_lww_and_avatar_direction() {
        let tmp = std::env::temp_dir().join(format!(
            "elaina_sync_lww_{}",
            new_protocol_id("dir")
        ));
        let mgr = TheaterManager::new(&tmp);

        // Seed newer local preset, worldbook, and persona.
        let mut local_preset = default_direct_narrative_preset();
        local_preset.id = "preset_lww_test".into();
        local_preset.name = "Local Newer Preset".into();
        local_preset.updated_at = "2026-12-26T10:00:00Z".into();

        let local_wb = Worldbook {
            id: "wb_lww_test".into(),
            name: "Local Newer WB".into(),
            description: String::new(),
            scope_tag: String::new(),
            tags: Vec::new(),
            enabled_globally: true,
            use_semantic: false,
            scan_depth: 8,
            max_entries: 32,
            max_chars: 24_000,
            entries: Vec::new(),
            updated_at: "2026-12-26T10:00:00Z".into(),
        };

        let local_persona = UserPersona {
            id: "persona_lww_test".into(),
            name: "Local Newer Persona".into(),
            description: "new bio".into(),
            avatar_path: None,
            updated_at: "2026-12-26T10:00:00Z".into(),
        };

        let initial_changed = mgr
            .import_sync_config_bundle(TheaterSyncConfigBundle {
                presets: vec![local_preset.clone()],
                worldbooks: vec![local_wb.clone()],
                global_regex_scripts: Vec::new(),
                personas: vec![local_persona.clone()],
                provider_configs: None,
                ..Default::default()
            })
            .unwrap();
        assert!(initial_changed);

        // Attempt to import an OLDER remote bundle -> must NOT overwrite local edits.
        let mut older_preset = local_preset.clone();
        older_preset.name = "Stale Remote Preset".into();
        older_preset.updated_at = "2026-12-26T09:00:00Z".into();

        let mut older_wb = local_wb.clone();
        older_wb.name = "Stale Remote WB".into();
        older_wb.updated_at = "2026-12-26T09:00:00Z".into();

        let mut older_persona = local_persona.clone();
        older_persona.name = "Stale Remote Persona".into();
        older_persona.updated_at = "2026-12-26T09:00:00Z".into();

        let stale_changed = mgr
            .import_sync_config_bundle(TheaterSyncConfigBundle {
                presets: vec![older_preset],
                worldbooks: vec![older_wb],
                global_regex_scripts: Vec::new(),
                personas: vec![older_persona],
                provider_configs: None,
                ..Default::default()
            })
            .unwrap();
        assert!(
            !stale_changed,
            "older remote config bundle must not overwrite newer local edits"
        );

        {
            let catalog = mgr.lock_catalog();
            assert_eq!(
                catalog
                    .presets
                    .iter()
                    .find(|p| p.id == "preset_lww_test")
                    .map(|p| p.name.as_str()),
                Some("Local Newer Preset")
            );
            assert_eq!(
                catalog
                    .worldbooks
                    .iter()
                    .find(|w| w.id == "wb_lww_test")
                    .map(|w| w.name.as_str()),
                Some("Local Newer WB")
            );
            assert_eq!(
                catalog
                    .personas
                    .iter()
                    .find(|p| p.id == "persona_lww_test")
                    .map(|p| p.name.as_str()),
                Some("Local Newer Persona")
            );
        }

        // Newer remote bundle MUST win.
        let mut newer_preset = local_preset;
        newer_preset.name = "Newer Remote Preset".into();
        newer_preset.updated_at = "2026-12-26T11:00:00Z".into();
        let newer_changed = mgr
            .import_sync_config_bundle(TheaterSyncConfigBundle {
                presets: vec![newer_preset],
                worldbooks: Vec::new(),
                global_regex_scripts: Vec::new(),
                personas: Vec::new(),
                provider_configs: None,
                ..Default::default()
            })
            .unwrap();
        assert!(newer_changed);
        assert_eq!(
            mgr.lock_catalog()
                .presets
                .iter()
                .find(|p| p.id == "preset_lww_test")
                .map(|p| p.name.as_str()),
            Some("Newer Remote Preset")
        );

        // Avatar direction LWW: newer local card pushes its avatar instead of being overwritten.
        let local_newer = TheaterSyncCardSummary {
            id: "c1".into(),
            name: "Card".into(),
            sha256: "sha_l".into(),
            updated_at: "2026-12-26T12:00:00Z".into(),
            avatar_sha256: Some("av_android_new".into()),
        };
        let remote_older = TheaterSyncCardSummary {
            id: "c1".into(),
            name: "Card".into(),
            sha256: "sha_r".into(),
            updated_at: "2026-12-26T10:00:00Z".into(),
            avatar_sha256: Some("av_pc_old".into()),
        };
        assert!(
            !should_pull_sync_avatar(Some(&local_newer), &remote_older),
            "must not overwrite newer local avatar with older remote avatar"
        );
        assert!(
            should_push_sync_avatar(&local_newer, Some(&remote_older)),
            "must push newer local avatar to peer"
        );
        assert!(
            should_pull_sync_avatar(Some(&remote_older), &local_newer),
            "must pull newer remote avatar over older local avatar"
        );
        assert!(
            !should_push_sync_avatar(&remote_older, Some(&local_newer)),
            "must not push older local avatar over newer remote avatar"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn merge_theater_session_merges_mind_journal_with_conflict_preservation_independently_of_dossiers() {
        use crate::domain::stage::{
            replay_mind_journal_for_path, TheaterBranchPersonaState, TheaterMindActorRef,
            TheaterMindAxis, TheaterMindDelta, TheaterMindDeltaOp, TheaterMindEvidenceRef,
            TheaterMindJournal, TheaterMindStabilityKind, THEATER_MIND_JOURNAL_SCHEMA_VERSION,
        };

        let tmp = std::env::temp_dir().join(format!(
            "elaina_sync_mind_merge_{}",
            new_protocol_id("dir")
        ));
        let mgr = TheaterManager::new(&tmp);
        let mut base = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("Mind Sync Merge"), None)
            .unwrap();
        let root_id = base.active_leaf_id.clone().unwrap();
        base.updated_at = "2026-12-26T07:00:00Z".into();

        let base_journal = TheaterMindJournal {
            schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
            actors: vec![TheaterMindActorRef {
                actor_id: "actor_elaina".into(),
                author_entity_id: None,
                canonical_name: "伊蕾娜".into(),
                aliases: vec![],
                source: "card".into(),
                first_seen_node_id: Some(root_id.clone()),
            }],
            evidence: vec![TheaterMindEvidenceRef {
                id: "ev_0".into(),
                kind: "scene".into(),
                source_id: format!("node:{root_id}"),
                source_revision: "1".into(),
                node_id: Some(root_id.clone()),
                scope: "scene".into(),
                owner: "actor_elaina".into(),
                excerpt: "旅店开场".into(),
                invalidated: false,
            }],
            deltas: vec![TheaterMindDelta {
                id: "d_common".into(),
                node_id: root_id.clone(),
                actor_id: "actor_elaina".into(),
                base_revision: 0,
                revision: 1,
                ops: vec![TheaterMindDeltaOp::RecordObservation {
                    claim_id: "c_core".into(),
                    axis: TheaterMindAxis::Ontology,
                    target_id: None,
                    conditions: None,
                    text: "共同确认版本".into(),
                    basis: "card".into(),
                    evidence_ids: vec!["ev_0".into()],
                    stability: TheaterMindStabilityKind::Habitual,
                    resistance_factors: vec![],
                }],
                request_id: "req_common".into(),
                origin: "analyzer".into(),
                source_fingerprint: None,
                created_at: 10,
            }],
            conflicts: Vec::new(),
            applied_request_ids: vec!["req_common".into()],
            settled_agenda_keys: Vec::new(),
            revision: 1,
            last_error: None,
        };

        let mut local = base.clone();
        local.updated_at = "2026-12-26T09:00:00Z".into();
        // Local has much newer legacy dossier timestamp — must NOT clobber remote mind_journal!
        local.branch_persona_dossiers.insert(
            root_id.clone(),
            TheaterBranchPersonaState {
                last_run_at: Some(9_999_999),
                ..Default::default()
            },
        );
        let mut local_j = base_journal.clone();
        local_j.deltas.push(TheaterMindDelta {
            id: "d_local_branch".into(),
            node_id: root_id.clone(),
            actor_id: "actor_elaina".into(),
            base_revision: 1,
            revision: 2,
            ops: vec![TheaterMindDeltaOp::RecordObservation {
                claim_id: "c_core".into(),
                axis: TheaterMindAxis::Ontology,
                target_id: None,
                conditions: None,
                text: "本地并发改写".into(),
                basis: "local".into(),
                evidence_ids: vec!["ev_0".into()],
                stability: TheaterMindStabilityKind::Habitual,
                resistance_factors: vec![],
            }],
            request_id: "req_local".into(),
            origin: "analyzer".into(),
            source_fingerprint: None,
            created_at: 20,
        });
        local_j.applied_request_ids.push("req_local".into());
        local_j.revision = 2;
        local.mind_journal = Some(local_j);

        let mut remote = base.clone();
        remote.updated_at = "2026-12-26T08:00:00Z".into();
        let mut remote_j = base_journal;
        remote_j.deltas.push(TheaterMindDelta {
            id: "d_remote_branch".into(),
            node_id: root_id.clone(),
            actor_id: "actor_elaina".into(),
            base_revision: 1,
            revision: 2,
            ops: vec![TheaterMindDeltaOp::RecordObservation {
                claim_id: "c_core".into(),
                axis: TheaterMindAxis::Ontology,
                target_id: None,
                conditions: None,
                text: "远端并发改写".into(),
                basis: "remote".into(),
                evidence_ids: vec!["ev_0".into()],
                stability: TheaterMindStabilityKind::Habitual,
                resistance_factors: vec![],
            }],
            request_id: "req_remote".into(),
            origin: "analyzer".into(),
            source_fingerprint: None,
            created_at: 21,
        });
        remote_j.applied_request_ids.push("req_remote".into());
        remote_j.revision = 2;
        remote.mind_journal = Some(remote_j);

        let (merged, _) = merge_theater_session(&local, &remote);
        let mj = merged.mind_journal.as_ref().expect("merged mind_journal");
        assert_eq!(mj.conflicts.len(), 1);
        assert_eq!(mj.conflicts[0].common_confirmed_revision, 1);
        assert!(mj.deltas.iter().any(|d| d.id == "d_local_branch"));
        assert!(mj.deltas.iter().any(|d| d.id == "d_remote_branch"));

        let view = &replay_mind_journal_for_path(mj, &[root_id], Some("actor_elaina"), true)[0];
        assert_eq!(view.revision, 1);
        assert_eq!(view.claims[0].text, "共同确认版本");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn full_config_bundle_routes_17_prefs_assets_and_session_backfill_roundtrip() {
        use crate::domain::stage::{
            TheaterCardWorldLawsCache, TheaterResourceLedgerJournal, TheaterUniversalStatusConfig,
            WorldCuratedRule, WorldLawItem,
        };
        use crate::infra::loader::config::{ProviderApiType, RuntimeConfig};

        let src_dir = std::env::temp_dir().join(format!(
            "elaina_sync_full_src_{}",
            new_protocol_id("dir")
        ));
        let dst_dir = std::env::temp_dir().join(format!(
            "elaina_sync_full_dst_{}",
            new_protocol_id("dir")
        ));
        std::fs::create_dir_all(src_dir.join("Config")).unwrap();
        std::fs::create_dir_all(dst_dir.join("Config")).unwrap();

        // Seed PC runtime config with an `${ENV_VAR}` placeholder API key + custom active routes.
        std::env::set_var("ELAINA_SYNC_TEST_API_KEY", "sk-resolved-for-android-123");
        let mut pc_cfg = load_or_create_runtime_config(&src_dir.join("Config")).unwrap();
        pc_cfg.providers.insert(
            "cloud_pc".into(),
            ProviderConfig {
                model_parameters: Default::default(),
                enabled_models: vec!["claude-sonnet-4".into()],
                api_type: ProviderApiType::OpenaiChat,
                base_url: "https://api.example.invalid/v1".into(),
                api_key: "${ELAINA_SYNC_TEST_API_KEY}".into(),
                api_keys: vec!["sk-pool-backup".into()],
                api_key_strategy: crate::infra::loader::config::ApiKeyRotationStrategy::Failover,
                auto_prune_exhausted_keys: true,
                timeout_seconds: 90,
                max_tokens: 4096,
                temperature: 0.7,
            },
        );
        pc_cfg.reason_primary = ModelRoute {
            provider: "cloud_pc".into(),
            model: "claude-sonnet-4".into(),
            ..Default::default()
        };
        pc_cfg.memory_primary = ModelRoute {
            provider: "cloud_pc".into(),
            model: "claude-sonnet-4".into(),
            ..Default::default()
        };
        pc_cfg.traveler = TravelerConfig {
            name: "异乡旅人".into(),
            persona: "随身携带旧怀表".into(),
        };
        save_runtime_config_to(&pc_cfg, &src_dir.join("Config").join("setting.yaml")).unwrap();

        let src_mgr = TheaterManager::new(&src_dir);
        let dst_mgr = TheaterManager::new(&dst_dir);

        // Seed Theater catalog 17 prefs + preset storage + gallery asset on PC.
        {
            let mut cat = src_mgr.lock_catalog();
            cat.active_preset_id = Some("preset_pc_main".into());
            cat.default_persona_id = Some("persona_pc_main".into());
            cat.card_preset_prefs
                .insert("card_x".into(), "preset_pc_main".into());
            cat.card_worldbook_prefs
                .insert("card_x".into(), vec!["wb_1".into()]);
            cat.card_universal_status_prefs
                .insert("card_x".into(), TheaterUniversalStatusConfig::default());
            cat.card_world_inference_rules.insert(
                "card_x".into(),
                vec![WorldCuratedRule {
                    id: "rule_1".into(),
                    title: "禁魔区不可施法".into(),
                    enabled: true,
                    ..Default::default()
                }],
            );
            cat.card_world_laws.insert(
                "card_x".into(),
                TheaterCardWorldLawsCache {
                    card_id: "card_x".into(),
                    source_fingerprint: "fp_1".into(),
                    generated_at: 42,
                    laws: vec![WorldLawItem {
                        id: "law_1".into(),
                        title: "契约制裁".into(),
                        premise: "签订契约后违约".into(),
                        consequence_pattern: "契约违约将受制裁".into(),
                        enabled: true,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            );
            cat.card_play_mode_prefs
                .insert("card_x".into(), TheaterPlayMode::Immersive);
            cat.card_budget_tier_prefs
                .insert("card_x".into(), TheaterBudgetTier::Standard);
            cat.inject_typography_guide = true;
            cat.card_vars
                .entry("card_x".into())
                .or_default()
                .insert("mood".into(), "calm".into());
            cat.global_vars.insert("chapter".into(), "3".into());
            src_mgr.save_meta_only(&mut cat).unwrap();
        }

        // Seed preset + preset_storage on PC.
        let mut preset = default_direct_narrative_preset();
        preset.id = "preset_pc_main".into();
        preset.updated_at = "2026-12-30T10:00:00Z".into();
        {
            let mut cat = src_mgr.lock_catalog();
            cat.presets.push(preset);
            src_mgr.save_single_preset(&mut cat, "preset_pc_main").unwrap();
        }
        let mut ps_map = BTreeMap::new();
        ps_map.insert("theme_var".into(), "vellum".into());
        src_mgr.set_preset_storage("preset_pc_main", ps_map).unwrap();

        // Export bundle with include_api_keys = true and import on fresh Android target.
        let bundle = src_mgr.export_sync_config_bundle(true).unwrap();
        assert_eq!(
            bundle
                .provider_configs
                .as_ref()
                .and_then(|p| p.get("cloud_pc"))
                .map(|p| p.api_key.as_str()),
            Some("sk-resolved-for-android-123"),
            "export_sync_config_bundle must resolve ${{ENV_VAR}} placeholders before export"
        );
        let changed = dst_mgr.import_sync_config_bundle(bundle).unwrap();
        assert!(changed);

        // Verify RuntimeConfig on Android received resolved key, pools, auto_prune, routes, and traveler.
        let dst_cfg: RuntimeConfig = load_runtime_config(&dst_dir.join("Config")).unwrap();
        let imported_prov = dst_cfg.providers.get("cloud_pc").expect("cloud_pc imported");
        assert_eq!(imported_prov.api_key, "sk-resolved-for-android-123");
        assert_eq!(imported_prov.api_keys, vec!["sk-pool-backup".to_string()]);
        assert!(imported_prov.auto_prune_exhausted_keys);
        assert_eq!(dst_cfg.reason_primary.provider, "cloud_pc");
        assert_eq!(dst_cfg.reason_primary.model, "claude-sonnet-4");
        assert_eq!(dst_cfg.memory_primary.model, "claude-sonnet-4");
        assert_eq!(dst_cfg.traveler.name, "异乡旅人");

        // Verify Theater catalog 17 prefs + preset_storage roundtripped.
        {
            let dst_cat = dst_mgr.lock_catalog();
            assert_eq!(dst_cat.active_preset_id.as_deref(), Some("preset_pc_main"));
            assert_eq!(dst_cat.default_persona_id.as_deref(), Some("persona_pc_main"));
            assert_eq!(
                dst_cat.card_preset_prefs.get("card_x").map(String::as_str),
                Some("preset_pc_main")
            );
            assert_eq!(
                dst_cat.card_world_laws.get("card_x").map(|c| c.laws.len()),
                Some(1)
            );
            assert!(dst_cat.inject_typography_guide);
            assert_eq!(
                dst_cat.global_vars.get("chapter").map(String::as_str),
                Some("3")
            );
        }
        assert_eq!(
            dst_mgr
                .get_preset_storage("preset_pc_main")
                .unwrap()
                .get("theme_var")
                .map(String::as_str),
            Some("vellum")
        );

        // Verify asset path sanitization rejects traversal/disallowed roots and allows Data/Theater + Characters.
        assert!(sanitize_sync_asset_rel_path("../Config/setting.yaml").is_none());
        assert!(sanitize_sync_asset_rel_path("Config/setting.yaml").is_none());
        assert!(sanitize_sync_asset_rel_path("Data/Theater/../../secret.png").is_none());
        assert_eq!(
            sanitize_sync_asset_rel_path(r"Data\Theater\gallery\card_x\cg01.png").as_deref(),
            Some("Data/Theater/gallery/card_x/cg01.png")
        );
        assert_eq!(
            sanitize_sync_asset_rel_path("Characters/Elaina/portrait.webp").as_deref(),
            Some("Characters/Elaina/portrait.webp")
        );

        // Verify session merge backfills missing resource_ledger & session-level memory_tables.
        let mut s_primary = src_mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("Backfill"), None)
            .unwrap();
        s_primary.updated_at = "2026-12-30T11:00:00Z".into();
        s_primary.resource_ledger = None;
        s_primary.memory_tables.clear();

        let mut s_secondary = s_primary.clone();
        s_secondary.updated_at = "2026-12-30T10:00:00Z".into();
        s_secondary.resource_ledger = Some(TheaterResourceLedgerJournal::default());
        s_secondary.memory_tables.push(TheaterMemoryTable {
            id: "tbl_1".into(),
            name: "背包".into(),
            columns: vec!["物品".into()],
            rows: vec![vec!["旧怀表".into()]],
            note: String::new(),
        });

        let (merged, _) = merge_theater_session(&s_primary, &s_secondary);
        assert!(merged.resource_ledger.is_some());
        assert_eq!(merged.memory_tables.len(), 1);
        assert_eq!(merged.memory_tables[0].name, "背包");

        std::env::remove_var("ELAINA_SYNC_TEST_API_KEY");
        let _ = std::fs::remove_dir_all(&src_dir);
        let _ = std::fs::remove_dir_all(&dst_dir);
    }
}
