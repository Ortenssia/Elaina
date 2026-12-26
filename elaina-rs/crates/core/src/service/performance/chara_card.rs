//! Unified SillyTavern Chara Card v2/v3 (PNG/APNG/JPEG/WebP/JSON + `.charx` ZIP) importer.
//!
//! Delegates image/JSON metadata decoding to `infra::loader::character_card`
//! (supporting `tEXt`, `zTXt`, compressed `iTXt`, JPEG EXIF, and WebP) and adds
//! hardened bounded `.charx` archive extraction for CCv3 multi-expression packages.
//! Imported cards ALWAYS default to `MemoryScope::Isolated`.

use base64::Engine;
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use crate::domain::memory::semantic::stable_text_hash;
use crate::domain::stage::{
    CharacterCard, CharacterVisualKind, LorebookEntry, LorebookPosition, MemoryScope, PromptRole,
    RegexPlacement, RegexScript,
};
use crate::infra::loader::character_card::decode_character_card_file;
use crate::{AppError, Result};

const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const JPEG_SIGNATURE: &[u8; 2] = b"\xff\xd8";
const ZIP_LOCAL_HEADER: &[u8; 4] = b"PK\x03\x04";

const MAX_CARD_JSON_BYTES: usize = 32 * 1024 * 1024;
const MAX_CHARX_ARCHIVE_BYTES: usize = 96 * 1024 * 1024;
const MAX_CHARX_ENTRIES: usize = 256;
const MAX_CHARX_ENTRY_BYTES: usize = 32 * 1024 * 1024;
const MAX_CHARX_TOTAL_BYTES: usize = 96 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ParsedImportedCard {
    pub card: CharacterCard,
    /// Optional primary avatar image (`(extension, bytes)`) when not separately overridden.
    pub avatar_bytes: Option<(String, Vec<u8>)>,
    /// Extracted CCv3 expression sprite images (`(emotion_key, extension, bytes)`).
    pub expression_assets: Vec<(String, String, Vec<u8>)>,
}

/// Auto-detect `.charx`, image containers (PNG/JPEG/WebP), or UTF-8 JSON and return
/// both the normalized `CharacterCard` and any extracted binary image assets.
pub fn parse_imported_card_bytes(bytes: &[u8]) -> Result<ParsedImportedCard> {
    if bytes.starts_with(ZIP_LOCAL_HEADER) {
        return parse_charx_archive(bytes);
    }
    let root = decode_character_card_file(bytes)
        .map_err(|e| AppError::Parse(format!("Failed to decode Chara Card container: {e}")))?;
    let card = parse_chara_card_value(&root, None)?;
    let avatar_bytes = detect_container_extension(bytes)
        .map(|ext| (ext.to_string(), bytes.to_vec()))
        .or_else(|| extract_embedded_data_uri_avatar(&root));
    Ok(ParsedImportedCard {
        card,
        avatar_bytes,
        expression_assets: Vec::new(),
    })
}

fn decode_image_data_uri(uri: &str) -> Option<(String, Vec<u8>)> {
    let trimmed = uri.trim();
    let rest = trimmed.strip_prefix("data:image/")?;
    let (meta, b64) = rest.split_once(',')?;
    if !meta.to_ascii_lowercase().contains(";base64") {
        return None;
    }
    let raw_ext = meta.split(';').next()?.trim().to_ascii_lowercase();
    let ext = match raw_ext.as_str() {
        "png" => "png",
        "jpeg" | "jpg" => "jpg",
        "webp" => "webp",
        "gif" => "gif",
        _ => return None,
    };
    let compact: String = b64.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    if compact.is_empty() || compact.len() > 24 * 1024 * 1024 * 4 / 3 {
        return None;
    }
    let decoded = base64::engine::general_purpose::STANDARD.decode(compact).ok()?;
    if decoded.is_empty() {
        return None;
    }
    Some((ext.to_string(), decoded))
}

fn extract_embedded_data_uri_avatar(root: &Value) -> Option<(String, Vec<u8>)> {
    let data = root.get("data").filter(|v| v.is_object()).unwrap_or(root);
    for candidate in [
        data.get("avatar").and_then(Value::as_str),
        root.get("avatar").and_then(Value::as_str),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(decoded) = decode_image_data_uri(candidate) {
            return Some(decoded);
        }
    }
    if let Some(assets) = data.get("assets").and_then(Value::as_array) {
        let mut fallback: Option<(String, Vec<u8>)> = None;
        for asset in assets {
            let asset_type = asset
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if asset_type != "icon" && asset_type != "avatar" && asset_type != "cover" {
                continue;
            }
            let Some(uri) = asset.get("uri").and_then(Value::as_str) else {
                continue;
            };
            if let Some(decoded) = decode_image_data_uri(uri) {
                let is_main = asset
                    .get("name")
                    .and_then(Value::as_str)
                    .is_some_and(|n| n.trim().eq_ignore_ascii_case("main"));
                if is_main {
                    return Some(decoded);
                }
                if fallback.is_none() {
                    fallback = Some(decoded);
                }
            }
        }
        if fallback.is_some() {
            return fallback;
        }
    }
    None
}

/// Auto-detect PNG/JPEG/WebP vs JSON card bytes and parse into a unified `CharacterCard`.
pub fn parse_chara_card_bytes(bytes: &[u8], avatar_path: Option<String>) -> Result<CharacterCard> {
    if bytes.starts_with(ZIP_LOCAL_HEADER) {
        return Ok(parse_charx_archive(bytes)?.card);
    }
    let root = decode_character_card_file(bytes)
        .map_err(|e| AppError::Parse(format!("Failed to decode Chara Card container: {e}")))?;
    parse_chara_card_value(&root, avatar_path)
}

/// Extract Chara Card JSON metadata from PNG chunks (via shared container decoder).
pub fn parse_chara_card_png(bytes: &[u8], avatar_path: Option<String>) -> Result<CharacterCard> {
    if bytes.len() < PNG_SIGNATURE.len() || !bytes.starts_with(PNG_SIGNATURE) {
        return Err(AppError::Parse("Invalid PNG header for Chara Card".into()));
    }
    parse_chara_card_bytes(bytes, avatar_path)
}

/// Parse SillyTavern Chara Card v2/v3 (`{ spec, data }`) or legacy v1 flat JSON.
pub fn parse_chara_card_json(json_str: &str, avatar_path: Option<String>) -> Result<CharacterCard> {
    if json_str.len() > MAX_CARD_JSON_BYTES {
        return Err(AppError::Parse("Chara Card JSON exceeds 32 MiB limit".into()));
    }
    let trimmed = json_str.strip_prefix('\u{feff}').unwrap_or(json_str);
    let root: Value = serde_json::from_str(trimmed)
        .map_err(|e| AppError::Parse(format!("Invalid Chara Card JSON: {e}")))?;
    parse_chara_card_value(&root, avatar_path)
}

fn parse_chara_card_value(root: &Value, avatar_path: Option<String>) -> Result<CharacterCard> {
    let data = root
        .get("data")
        .filter(|v| v.is_object())
        .unwrap_or(root);

    let name = {
        let primary = str_field(data, "name");
        if !primary.is_empty() {
            primary
        } else {
            str_field(root, "name")
        }
    };
    if name.is_empty() {
        return Err(AppError::Parse("Chara Card is missing a non-empty 'name'".into()));
    }
    let description = str_field(data, "description");
    let personality = str_field(data, "personality");
    let scenario = str_field(data, "scenario");
    let first_mes = str_field(data, "first_mes");
    let mes_example = str_field(data, "mes_example");
    let system_prompt = str_field(data, "system_prompt");
    let creator_notes = str_field(data, "creator_notes");
    let post_history_instructions = str_field(data, "post_history_instructions");
    let alternate_greetings = data
        .get("alternate_greetings")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let tags = data
        .get("tags")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let lorebook = extract_character_book(data);
    let linked_worldbooks = extract_linked_worldbooks(data);
    let regex_scripts = extract_card_regex_scripts(data);
    let tavern_helper_scripts =
        crate::domain::stage::extract_tavern_helper_scripts(data.get("extensions"));
    let ruby_analyzer_config = crate::domain::stage::extract_ruby_analyzer_from_card_data(data);
    let creator = {
        let primary = str_field(data, "creator");
        if !primary.is_empty() {
            Some(primary)
        } else {
            let fallback = str_field(root, "creator");
            (!fallback.is_empty()).then_some(fallback)
        }
    };
    let depth_prompt = data
        .get("extensions")
        .and_then(|e| e.get("depth_prompt"))
        .or_else(|| data.get("depth_prompt"))
        .filter(|v| !v.is_null())
        .cloned();
    let extensions = data
        .get("extensions")
        .and_then(Value::as_object)
        .filter(|m| !m.is_empty())
        .cloned();
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .take(24)
        .collect();
    let id = format!(
        "card_{}_{}",
        slug.trim_matches('_'),
        &stable_text_hash(&format!("{name}|{description}|{scenario}"))[..10]
    );

    Ok(CharacterCard {
        id,
        name,
        character_version: str_field(data, "character_version"),
        source_update_url: extract_source_update_url(data),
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
        visual_kind: CharacterVisualKind::CardAvatar,
        avatar_path,
        expression_sprites: BTreeMap::new(),
        voice_binding: None,
        // Memory Firewall invariant: imported cards always start isolated.
        memory_scope: MemoryScope::Isolated,
        lorebook,
        linked_worldbooks,
        regex_scripts,
        tavern_helper_scripts,
        ruby_analyzer_config,
        creator,
        depth_prompt,
        extensions,
        is_summary: false,
    })
}

fn detect_container_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(PNG_SIGNATURE) {
        Some("png")
    } else if bytes.starts_with(JPEG_SIGNATURE) {
        Some("jpg")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("webp")
    } else {
        None
    }
}

/// Extract SillyTavern primary (`extensions.world`), auxiliary (`extensions.extra_worlds`),
/// and MVU (`extensions.mvu_worldbook_name`) external worldbook links declared by a character card.
fn extract_linked_worldbooks(data: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut push_unique = |raw: &str| {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return;
        }
        if !out
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(trimmed))
        {
            out.push(trimmed.to_string());
        }
    };
    if let Some(ext) = data.get("extensions") {
        if let Some(primary) = ext.get("world").and_then(Value::as_str) {
            push_unique(primary);
        }
        if let Some(mvu_wb) = ext.get("mvu_worldbook_name") {
            match mvu_wb {
                Value::String(s) => push_unique(s),
                Value::Array(arr) => {
                    for item in arr {
                        if let Some(s) = item.as_str() {
                            push_unique(s);
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some(extra) = ext.get("extra_worlds").and_then(Value::as_array) {
            for item in extra {
                if let Some(s) = item.as_str() {
                    push_unique(s);
                }
            }
        }
    }
    out
}

/// Auto-discover a card's declared HTTP(S) update URL from standard SillyTavern/community
/// extensions, CCv3 `data.source`, `extensions.chub.full_path`, or explicit manifest/release
/// URLs in `creator_notes`, strictly excluding media/image/audio/font/Discord/MVU-lib CDNs.
fn extract_source_update_url(data: &Value) -> Option<String> {
    use crate::service::performance::asset_updater::{
        is_excluded_explicit_update_url, is_excluded_update_candidate_url,
    };

    // 1. Explicit SillyTavern / Elaina update URL extensions
    if let Some(ext) = data.get("extensions") {
        let candidates = [
            ext.get("elaina_update_url"),
            ext.get("update_url"),
            ext.get("updateUrl"),
            ext.get("tavern_helper").and_then(|t| t.get("update_url")),
            ext.get("tavern_helper").and_then(|t| t.get("updateUrl")),
            ext.get("source_url"),
        ];
        for cand in candidates.into_iter().flatten() {
            if let Some(raw) = cand.as_str() {
                let trimmed = raw.trim();
                if is_safe_http_update_candidate(trimmed)
                    && !is_excluded_explicit_update_url(trimmed)
                {
                    return Some(trimmed.to_string());
                }
            }
        }
    }

    // 2. CCv3 `data.source` (string or array of strings)
    if let Some(src) = data.get("source") {
        let mut raw_sources: Vec<&str> = Vec::new();
        match src {
            Value::String(s) => raw_sources.push(s),
            Value::Array(arr) => {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        raw_sources.push(s);
                    }
                }
            }
            _ => {}
        }
        for raw in raw_sources {
            let trimmed = raw.trim();
            if is_safe_http_update_candidate(trimmed) && !is_excluded_update_candidate_url(trimmed)
            {
                return Some(trimmed.to_string());
            }
        }
    }

    // 3. `extensions.chub.full_path` normalized to safe HTTPS
    if let Some(full_path) = data
        .get("extensions")
        .and_then(|e| e.get("chub"))
        .and_then(|c| c.get("full_path"))
        .and_then(Value::as_str)
    {
        if let Some(normalized) = normalize_chub_full_path(full_path) {
            return Some(normalized);
        }
    }

    // 4. Explicit `manifest.json` / `update.json` / `/releases` URLs in `creator_notes`
    if let Some(notes) = data.get("creator_notes").and_then(Value::as_str) {
        if let Some(found) = extract_explicit_update_url_from_notes(notes) {
            return Some(found);
        }
    }

    None
}

fn is_safe_http_update_candidate(url: &str) -> bool {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return false;
    }
    crate::service::performance::asset_updater::validate_public_http_url(trimmed).is_ok()
}

fn normalize_chub_full_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        let parsed = crate::service::performance::asset_updater::validate_public_http_url(trimmed).ok()?;
        let host = parsed.host_str()?.to_ascii_lowercase();
        if host == "chub.ai" || host.ends_with(".chub.ai") || host == "characterhub.org" {
            let mut normalized = parsed;
            let _ = normalized.set_scheme("https");
            return Some(normalized.to_string());
        }
        return None;
    }
    let clean = trimmed
        .trim_start_matches('/')
        .trim_start_matches("characters/")
        .trim_matches('/');
    let parts: Vec<&str> = clean.split('/').filter(|s| !s.is_empty()).collect();
    if parts.len() != 2 {
        return None;
    }
    let valid_seg = |s: &str| {
        !s.is_empty()
            && s != "."
            && s != ".."
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if !valid_seg(parts[0]) || !valid_seg(parts[1]) {
        return None;
    }
    Some(format!("https://chub.ai/characters/{}/{}", parts[0], parts[1]))
}

fn extract_explicit_update_url_from_notes(notes: &str) -> Option<String> {
    use crate::service::performance::asset_updater::is_excluded_update_candidate_url;
    static URL_RE: OnceLock<Regex> = OnceLock::new();
    let re = URL_RE.get_or_init(|| {
        Regex::new(r#"https?://[^\s"'<>\\`\]\)]+"#).expect("valid url regex")
    });
    for m in re.find_iter(notes) {
        let cleaned = m
            .as_str()
            .trim_end_matches(|c: char| {
                matches!(
                    c,
                    '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '>' | '"' | '\''
                        | '）' | '】' | '》' | '。' | '，' | '；' | '！' | '？'
                )
            });
        if !is_safe_http_update_candidate(cleaned) || is_excluded_update_candidate_url(cleaned) {
            continue;
        }
        let lower = cleaned.to_ascii_lowercase();
        let path_part = lower.split(['?', '#']).next().unwrap_or(&lower);
        let is_manifest = path_part.ends_with("/manifest.json")
            || path_part.ends_with("/update.json");
        let is_releases = (lower.contains("github.com/") || lower.contains("gitlab.com/") || lower.contains("codeberg.org/"))
            && (path_part.contains("/releases") || path_part.ends_with("/releases"));
        if is_manifest || is_releases {
            return Some(cleaned.to_string());
        }
    }
    None
}

fn extract_character_book(data: &Value) -> Vec<LorebookEntry> {
    let Some(book) = data.get("character_book") else {
        return Vec::new();
    };
    let book_scan_depth = book
        .get("scan_depth")
        .and_then(value_as_usize_lenient)
        .filter(|&v| v > 0);
    let Some(entries_val) = book.get("entries") else {
        return Vec::new();
    };
    let raw_items: Vec<&Value> = match entries_val {
        Value::Array(arr) => arr.iter().collect(),
        Value::Object(map) => map.values().collect(),
        _ => return Vec::new(),
    };

    raw_items
        .into_iter()
        .enumerate()
        .filter_map(|(idx, item)| {
            let content = str_field(item, "content");
            if content.is_empty() {
                return None;
            }
            let id = item
                .get("id")
                .map(|v| match v {
                    Value::String(s) if !s.trim().is_empty() => s.trim().to_string(),
                    Value::Number(n) => format!("lore_{n}"),
                    _ => format!("lore_{idx}"),
                })
                .unwrap_or_else(|| format!("lore_{idx}"));
            let name = str_field(item, "comment");
            let name = if name.is_empty() {
                str_field(item, "name")
            } else {
                name
            };
            let keys = string_list(item.get("keys").or_else(|| item.get("key")));
            let secondary_keys = string_list(
                item.get("secondary_keys")
                    .or_else(|| item.get("keysecondary")),
            );
            let priority = item
                .get("priority")
                .and_then(value_as_i64_lenient)
                .unwrap_or(10) as i32;
            let order = item
                .get("insertion_order")
                .or_else(|| item.get("order"))
                .and_then(value_as_i64_lenient)
                .unwrap_or(100) as i32;
            let position = parse_lore_position(item);
            let depth = item
                .get("extensions")
                .and_then(|e| e.get("depth"))
                .filter(|v| !v.is_null())
                .or_else(|| item.get("depth").filter(|v| !v.is_null()))
                .and_then(value_as_usize_lenient)
                .unwrap_or(4);
            let role = parse_lore_role(item);
            let enabled = item
                .get("enabled")
                .and_then(Value::as_bool)
                .or_else(|| item.get("disable").and_then(Value::as_bool).map(|d| !d))
                .unwrap_or(true);
            let constant = item.get("constant").and_then(Value::as_bool).unwrap_or(false);
            let selective = item.get("selective").and_then(Value::as_bool).unwrap_or(false);
            let use_regex = item.get("use_regex").and_then(Value::as_bool).unwrap_or(false);
            let prevent_recursion = item
                .get("preventRecursion")
                .or_else(|| item.get("prevent_recursion"))
                .or_else(|| item.get("extensions").and_then(|e| e.get("prevent_recursion")))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let exclude_recursion = item
                .get("excludeRecursion")
                .or_else(|| item.get("exclude_recursion"))
                .or_else(|| item.get("extensions").and_then(|e| e.get("exclude_recursion")))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let recursive = !prevent_recursion;
            let selective_logic = parse_lore_selective_logic(item);
            let sticky = parse_opt_usize_positive(
                item.get("sticky")
                    .or_else(|| item.get("extensions").and_then(|e| e.get("sticky"))),
            );
            let cooldown = parse_opt_usize_positive(
                item.get("cooldown")
                    .or_else(|| item.get("extensions").and_then(|e| e.get("cooldown"))),
            );
            let delay = parse_opt_usize_positive(
                item.get("delay")
                    .or_else(|| item.get("extensions").and_then(|e| e.get("delay"))),
            );
            let use_probability = item
                .get("useProbability")
                .or_else(|| item.get("use_probability"))
                .or_else(|| item.get("extensions").and_then(|e| e.get("useProbability")))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let probability = item
                .get("probability")
                .or_else(|| item.get("extensions").and_then(|e| e.get("probability")))
                .and_then(value_as_u64_lenient)
                .map(|v| v.min(100) as u8)
                .unwrap_or(100);
            let group = item
                .get("group")
                .or_else(|| item.get("extensions").and_then(|e| e.get("group")))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let group_weight = item
                .get("groupWeight")
                .or_else(|| item.get("group_weight"))
                .or_else(|| item.get("extensions").and_then(|e| e.get("group_weight")))
                .and_then(value_as_u64_lenient)
                .map(|v| v.min(u32::MAX as u64) as u32)
                .unwrap_or(100);
            let case_sensitive = item
                .get("case_sensitive")
                .or_else(|| item.get("caseSensitive"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let match_whole_words = item
                .get("match_whole_words")
                .or_else(|| item.get("matchWholeWords"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let scan_depth = item
                .get("scan_depth")
                .or_else(|| item.get("scanDepth"))
                .and_then(value_as_usize_lenient)
                .filter(|&v| v > 0)
                .or(book_scan_depth);
            let outlet_name = parse_lore_outlet_name(item);
            let delay_until_recursion = parse_lore_delay_until_recursion(item);
            let extensions = item
                .get("extensions")
                .filter(|v| !v.is_null())
                .cloned();
            Some(LorebookEntry {
                id,
                name,
                keys,
                secondary_keys,
                content,
                priority,
                order,
                position,
                depth,
                role,
                enabled,
                constant,
                selective,
                use_regex,
                recursive,
                prevent_recursion,
                case_sensitive,
                match_whole_words,
                scan_depth,
                selective_logic,
                exclude_recursion,
                sticky,
                cooldown,
                delay,
                use_probability,
                probability,
                group,
                group_weight,
                outlet_name,
                delay_until_recursion,
                extensions,
            })
        })
        .collect()
}

pub(crate) fn parse_lore_outlet_name(item: &Value) -> Option<String> {
    item.get("outletName")
        .or_else(|| item.get("outlet_name"))
        .or_else(|| item.get("extensions").and_then(|e| e.get("outletName")))
        .or_else(|| item.get("extensions").and_then(|e| e.get("outlet_name")))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

pub(crate) fn parse_lore_delay_until_recursion(item: &Value) -> Option<u32> {
    let val = item
        .get("delayUntilRecursion")
        .or_else(|| item.get("delay_until_recursion"))
        .or_else(|| {
            item.get("extensions")
                .and_then(|e| e.get("delay_until_recursion"))
        })
        .or_else(|| {
            item.get("extensions")
                .and_then(|e| e.get("delayUntilRecursion"))
        })?;
    match val {
        Value::Bool(true) => Some(1),
        Value::Bool(false) | Value::Null => None,
        Value::Number(_) => value_as_u64_lenient(val)
            .filter(|&v| v > 0)
            .map(|v| v.min(u32::MAX as u64) as u32),
        Value::String(s) => {
            let t = s.trim();
            if t.eq_ignore_ascii_case("true") {
                Some(1)
            } else if t.eq_ignore_ascii_case("false") || t.is_empty() {
                None
            } else {
                t.parse::<u32>().ok().filter(|&v| v > 0)
            }
        }
        _ => None,
    }
}

pub(crate) fn parse_lore_position(item: &Value) -> LorebookPosition {
    // In SillyTavern CCv2/v3 character_book entries, top-level `position` is constrained to
    // `"before_char"` / `"after_char"` while the real ST position (`0..=7`) lives in
    // `extensions.position`. Prefer non-null `extensions.position` first, falling back to top-level.
    let pos = item
        .get("extensions")
        .and_then(|e| e.get("position"))
        .filter(|v| !v.is_null())
        .or_else(|| item.get("position").filter(|v| !v.is_null()));
    match pos {
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "before_char" | "beforechar" | "0" => LorebookPosition::BeforeChar,
            "after_char" | "afterchar" | "1" => LorebookPosition::AfterChar,
            "an_top" | "antop" | "before_an" | "2" => LorebookPosition::ANTop,
            "an_bottom" | "anbottom" | "after_an" | "3" => LorebookPosition::ANBottom,
            "at_depth" | "in_chat" | "4" => LorebookPosition::AtDepth,
            "em_top" | "emtop" | "before_em" | "5" => LorebookPosition::EMTop,
            "em_bottom" | "embottom" | "after_em" | "6" => LorebookPosition::EMBottom,
            "outlet" | "7" => LorebookPosition::Outlet,
            _ => LorebookPosition::AfterChar,
        },
        Some(Value::Number(n)) => match n.as_u64() {
            Some(0) => LorebookPosition::BeforeChar,
            Some(1) => LorebookPosition::AfterChar,
            Some(2) => LorebookPosition::ANTop,
            Some(3) => LorebookPosition::ANBottom,
            Some(4) => LorebookPosition::AtDepth,
            Some(5) => LorebookPosition::EMTop,
            Some(6) => LorebookPosition::EMBottom,
            Some(7) => LorebookPosition::Outlet,
            _ => LorebookPosition::AfterChar,
        },
        _ => LorebookPosition::AfterChar,
    }
}

pub(crate) fn parse_lore_role(item: &Value) -> PromptRole {
    let role = item
        .get("extensions")
        .and_then(|e| e.get("role"))
        .filter(|v| !v.is_null())
        .or_else(|| item.get("role").filter(|v| !v.is_null()));
    match role {
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "user" | "1" => PromptRole::User,
            "assistant" | "2" => PromptRole::Assistant,
            _ => PromptRole::System,
        },
        Some(Value::Number(n)) => match n.as_u64() {
            Some(1) => PromptRole::User,
            Some(2) => PromptRole::Assistant,
            _ => PromptRole::System,
        },
        _ => PromptRole::System,
    }
}

pub(crate) fn parse_lore_selective_logic(
    item: &Value,
) -> crate::domain::stage::LorebookSelectiveLogic {
    use crate::domain::stage::LorebookSelectiveLogic;
    let val = item
        .get("selectiveLogic")
        .or_else(|| item.get("selective_logic"))
        .or_else(|| item.get("extensions").and_then(|e| e.get("selectiveLogic")));
    match val {
        Some(Value::Number(n)) => match n.as_u64() {
            Some(1) => LorebookSelectiveLogic::NotAll,
            Some(2) => LorebookSelectiveLogic::NotAny,
            Some(3) => LorebookSelectiveLogic::AndAll,
            _ => LorebookSelectiveLogic::AndAny,
        },
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "not_all" | "notall" | "1" => LorebookSelectiveLogic::NotAll,
            "not_any" | "notany" | "2" => LorebookSelectiveLogic::NotAny,
            "and_all" | "andall" | "3" => LorebookSelectiveLogic::AndAll,
            _ => LorebookSelectiveLogic::AndAny,
        },
        _ => LorebookSelectiveLogic::AndAny,
    }
}

/// Parse an unsigned integer from either a JSON number or a stringified integer (e.g. `"1"`, `"100001"`).
pub(crate) fn value_as_u64_lenient(val: &Value) -> Option<u64> {
    match val {
        Value::Number(n) => n
            .as_u64()
            .or_else(|| n.as_i64().and_then(|i| u64::try_from(i).ok()))
            .or_else(|| {
                n.as_f64()
                    .filter(|f| f.is_finite() && *f >= 0.0 && f.fract() == 0.0)
                    .map(|f| f as u64)
            }),
        Value::String(s) => s.trim().parse::<u64>().ok(),
        _ => None,
    }
}

/// Parse a signed integer from either a JSON number or a stringified integer (e.g. `"-1"`, `"100"`).
pub(crate) fn value_as_i64_lenient(val: &Value) -> Option<i64> {
    match val {
        Value::Number(n) => n
            .as_i64()
            .or_else(|| n.as_u64().and_then(|u| i64::try_from(u).ok()))
            .or_else(|| {
                n.as_f64()
                    .filter(|f| f.is_finite() && f.fract() == 0.0)
                    .map(|f| f as i64)
            }),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

/// Parse a `usize` from either a JSON number or a stringified non-negative integer.
pub(crate) fn value_as_usize_lenient(val: &Value) -> Option<usize> {
    value_as_u64_lenient(val).and_then(|v| usize::try_from(v).ok())
}

/// Parse a finite `f64` from either a JSON number or a stringified float.
pub(crate) fn value_as_f64_lenient(val: &Value) -> Option<f64> {
    match val {
        Value::Number(n) => n.as_f64().filter(|f| f.is_finite()),
        Value::String(s) => s.trim().parse::<f64>().ok().filter(|f| f.is_finite()),
        _ => None,
    }
}

pub(crate) fn parse_opt_usize_positive(val: Option<&Value>) -> Option<usize> {
    val.and_then(value_as_usize_lenient).filter(|&v| v > 0)
}

pub(crate) fn extract_card_regex_scripts(data: &Value) -> Vec<RegexScript> {
    let Some(arr) = data
        .get("extensions")
        .and_then(|e| e.get("regex_scripts"))
        .or_else(|| data.get("regex_scripts"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    arr.iter()
        .enumerate()
        .filter_map(|(idx, item)| parse_regex_script_value(item, idx))
        .collect()
}

pub(crate) fn parse_regex_script_value(item: &Value, idx: usize) -> Option<RegexScript> {
    let find_regex = str_field(item, "findRegex");
    let find_regex = if find_regex.is_empty() {
        str_field(item, "find_regex")
    } else {
        find_regex
    };
    if find_regex.is_empty() {
        return None;
    }
    let id = str_field(item, "id");
    let id = if id.is_empty() {
        format!("rx_{idx}")
    } else {
        id
    };
    let name = str_field(item, "scriptName");
    let name = if name.is_empty() {
        let alt = str_field(item, "name");
        if alt.is_empty() {
            format!("正则脚本 #{}", idx + 1)
        } else {
            alt
        }
    } else {
        name
    };
    let enabled = item
        .get("disabled")
        .and_then(Value::as_bool)
        .map(|d| !d)
        .or_else(|| item.get("enabled").and_then(Value::as_bool))
        .unwrap_or(true);
    let replace_string = item
        .get("replaceString")
        .or_else(|| item.get("replace_string"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut placement = Vec::new();
    if let Some(arr) = item.get("placement").and_then(Value::as_array) {
        for p in arr {
            match p {
                Value::Number(n) => match n.as_u64() {
                    Some(1) => placement.push(RegexPlacement::UserInput),
                    Some(2) => placement.push(RegexPlacement::AiOutput),
                    Some(3) => placement.push(RegexPlacement::SlashCommand),
                    Some(5) => placement.push(RegexPlacement::WorldInfo),
                    Some(6) => placement.push(RegexPlacement::Reasoning),
                    _ => {}
                },
                Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
                    "1" | "user_input" | "user" => placement.push(RegexPlacement::UserInput),
                    "2" | "ai_output" | "ai" | "assistant" => {
                        placement.push(RegexPlacement::AiOutput)
                    }
                    "3" | "slash" | "slash_command" | "slashcommand" => {
                        placement.push(RegexPlacement::SlashCommand)
                    }
                    "5" | "world_info" | "worldinfo" | "lorebook" => {
                        placement.push(RegexPlacement::WorldInfo)
                    }
                    "6" | "reasoning" | "thinking" => placement.push(RegexPlacement::Reasoning),
                    "prompt_only" | "prompt" => placement.push(RegexPlacement::PromptOnly),
                    _ => {}
                },
                _ => {}
            }
        }
    }
    if placement.is_empty() {
        placement.push(RegexPlacement::AiOutput);
    }
    let markdown_only = item
        .get("markdownOnly")
        .or_else(|| item.get("markdown_only"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let prompt_only = item
        .get("promptOnly")
        .or_else(|| item.get("prompt_only"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let run_on_edit = item
        .get("runOnEdit")
        .or_else(|| item.get("run_on_edit"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let min_depth = item
        .get("minDepth")
        .or_else(|| item.get("min_depth"))
        .and_then(value_as_usize_lenient);
    let max_depth = item
        .get("maxDepth")
        .or_else(|| item.get("max_depth"))
        .and_then(value_as_usize_lenient);
    let trim_strings = string_list(
        item.get("trimStrings")
            .or_else(|| item.get("trim_strings")),
    );
    let substitute_regex = item
        .get("substituteRegex")
        .or_else(|| item.get("substitute_regex"))
        .and_then(|v| match v {
            Value::Number(n) => n.as_u64().map(|x| x.min(2) as u8),
            Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
                "1" | "raw" => Some(1),
                "2" | "escaped" => Some(2),
                _ => Some(0),
            },
            Value::Bool(b) => Some(if *b { 1 } else { 0 }),
            _ => None,
        })
        .unwrap_or(0);
    Some(RegexScript {
        id,
        name,
        enabled,
        find_regex,
        replace_string,
        placement,
        markdown_only,
        prompt_only,
        run_on_edit,
        min_depth,
        max_depth,
        trim_strings,
        substitute_regex,
    })
}

fn string_list(val: Option<&Value>) -> Vec<String> {
    match val {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Some(Value::String(s)) => s
            .split(',')
            .map(|part| part.trim().to_string())
            .filter(|part| !part.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

fn str_field(obj: &Value, key: &str) -> String {
    obj.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

// ── Hardened Pure-Rust `.charx` (CCv3 ZIP) Reader ────────────────────────────

struct ZipEntryData {
    normalized_path: String,
    bytes: Vec<u8>,
}

fn parse_charx_archive(bytes: &[u8]) -> Result<ParsedImportedCard> {
    if bytes.len() > MAX_CHARX_ARCHIVE_BYTES {
        return Err(AppError::Parse("CHARX archive exceeds the 96 MiB limit".into()));
    }
    let entries = read_zip_entries_bounded(bytes)?;
    let card_entry = find_charx_card_json(&entries).ok_or_else(|| {
        AppError::Parse("CHARX archive is missing root card.json".into())
    })?;
    if card_entry.bytes.len() > MAX_CARD_JSON_BYTES {
        return Err(AppError::Parse("CHARX card.json exceeds 32 MiB limit".into()));
    }
    let card_bytes = card_entry
        .bytes
        .strip_prefix(b"\xef\xbb\xbf")
        .unwrap_or(&card_entry.bytes);
    let root: Value = serde_json::from_slice(card_bytes)
        .map_err(|e| AppError::Parse(format!("Invalid CHARX card.json: {e}")))?;
    let mut card = parse_chara_card_value(&root, None)?;

    let mut by_path: HashMap<String, &[u8]> = HashMap::new();
    for entry in &entries {
        by_path.insert(entry.normalized_path.clone(), &entry.bytes);
    }

    let data = root.get("data").filter(|v| v.is_object()).unwrap_or(&root);
    let mut avatar_bytes: Option<(String, Vec<u8>)> = None;
    let mut expression_assets: Vec<(String, String, Vec<u8>)> = Vec::new();
    let mut seen_emotions = std::collections::HashSet::new();
    let mut seen_paths = std::collections::HashSet::new();

    if let Some(assets) = data.get("assets").and_then(Value::as_array) {
        for asset in assets {
            let Some(uri) = asset.get("uri").and_then(Value::as_str) else {
                continue;
            };
            let asset_type = asset
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let asset_name = asset
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if let Some((ext, decoded)) = decode_image_data_uri(uri) {
                if matches!(asset_type.as_str(), "icon" | "avatar" | "cover") {
                    if avatar_bytes.is_none() || asset_name.eq_ignore_ascii_case("main") {
                        avatar_bytes = Some((ext, decoded));
                    }
                }
                continue;
            }
            let Some(rel_path) = resolve_charx_asset_uri(uri) else {
                continue;
            };
            let Some((matched_path, file_bytes)) = lookup_zip_entry(&by_path, &rel_path) else {
                continue;
            };
            let Some(ext) = allowed_image_ext(matched_path, asset.get("ext").and_then(Value::as_str)) else {
                continue;
            };
            if matches!(asset_type.as_str(), "icon" | "avatar" | "cover") {
                seen_paths.insert(matched_path.to_ascii_lowercase());
                if avatar_bytes.is_none() || asset_name.eq_ignore_ascii_case("main") {
                    avatar_bytes = Some((ext.clone(), file_bytes.to_vec()));
                }
                continue;
            }
            if asset_type == "emotion" || matched_path.contains("assets/") {
                seen_paths.insert(matched_path.to_ascii_lowercase());
                let key = normalize_emotion_key(&asset_name, matched_path);
                if !key.is_empty() && seen_emotions.insert(key.clone()) {
                    expression_assets.push((key, ext, file_bytes.to_vec()));
                }
            }
        }
    }

    // Fallback scan under `assets/` for expression sprites or icon not explicitly listed.
    for entry in &entries {
        if seen_paths.contains(&entry.normalized_path.to_ascii_lowercase()) {
            continue;
        }
        let Some(ext) = allowed_image_ext(&entry.normalized_path, None) else {
            continue;
        };
        let lower_path = entry.normalized_path.to_ascii_lowercase();
        let is_icon_path = lower_path == format!("icon.{ext}")
            || lower_path == format!("avatar.{ext}")
            || lower_path == format!("cover.{ext}")
            || lower_path == format!("card.{ext}")
            || lower_path.contains("/icon/")
            || lower_path.starts_with("icon/")
            || lower_path.ends_with(&format!("/icon.{ext}"))
            || lower_path.ends_with(&format!("/avatar.{ext}"))
            || lower_path.ends_with(&format!("/cover.{ext}"));
        if is_icon_path {
            if avatar_bytes.is_none() {
                avatar_bytes = Some((ext.clone(), entry.bytes.clone()));
            }
            continue;
        }
        if lower_path.starts_with("assets/") || lower_path.contains("/assets/") {
            let stem = entry
                .normalized_path
                .rsplit('/')
                .next()
                .and_then(|file| file.rsplit_once('.').map(|(s, _)| s))
                .unwrap_or("");
            let key = normalize_emotion_key(stem, &entry.normalized_path);
            if !key.is_empty() && seen_emotions.insert(key.clone()) {
                expression_assets.push((key, ext, entry.bytes.clone()));
            }
        }
    }

    if avatar_bytes.is_none() {
        avatar_bytes = extract_embedded_data_uri_avatar(&root);
    }

    if avatar_bytes.is_none() {
        // Fallback: pick any root-level image file in the archive if no explicit icon was declared.
        for entry in &entries {
            if entry.normalized_path.contains('/') {
                continue;
            }
            if let Some(ext) = allowed_image_ext(&entry.normalized_path, None) {
                avatar_bytes = Some((ext, entry.bytes.clone()));
                break;
            }
        }
    }

    if avatar_bytes.is_none() {
        if let Some((_, ext, bytes)) = expression_assets
            .iter()
            .find(|(k, _, _)| matches!(k.as_str(), "neutral" | "normal" | "calm" | "gentle"))
            .or_else(|| expression_assets.first())
        {
            avatar_bytes = Some((ext.clone(), bytes.clone()));
        }
    }

    if !expression_assets.is_empty() {
        card.visual_kind = CharacterVisualKind::PortraitSprites;
    }

    Ok(ParsedImportedCard {
        card,
        avatar_bytes,
        expression_assets,
    })
}

fn find_charx_card_json(entries: &[ZipEntryData]) -> Option<&ZipEntryData> {
    entries
        .iter()
        .find(|e| e.normalized_path == "card.json")
        .or_else(|| {
            entries
                .iter()
                .find(|e| e.normalized_path.ends_with("/card.json") && e.normalized_path.matches('/').count() == 1)
        })
}

fn resolve_charx_asset_uri(uri: &str) -> Option<String> {
    let trimmed = uri.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("data:")
        || trimmed.starts_with("ccdefault:")
    {
        return None;
    }
    let raw = trimmed
        .strip_prefix("embeded://")
        .or_else(|| trimmed.strip_prefix("embedded://"))
        .or_else(|| trimmed.strip_prefix("file://"))
        .unwrap_or(trimmed);
    sanitize_zip_path(raw).ok()
}

fn lookup_zip_entry<'a, 'b>(
    by_path: &'b HashMap<String, &'a [u8]>,
    rel_path: &str,
) -> Option<(&'b str, &'a [u8])> {
    let lower = rel_path.to_ascii_lowercase();
    by_path
        .iter()
        .find(|(k, _)| {
            let kl = k.to_ascii_lowercase();
            kl == lower || kl.ends_with(&format!("/{lower}"))
        })
        .map(|(k, v)| (k.as_str(), *v))
}

fn allowed_image_ext(path: &str, hinted_ext: Option<&str>) -> Option<String> {
    let ext = path
        .rsplit('.')
        .next()
        .filter(|s| !s.is_empty() && s.len() <= 5)
        .or(hinted_ext)
        .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())?;
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" => Some(ext),
        _ => None,
    }
}

fn normalize_emotion_key(name: &str, path: &str) -> String {
    let candidate = if !name.trim().is_empty() {
        name.trim()
    } else {
        path.rsplit('/')
            .next()
            .and_then(|f| f.rsplit_once('.').map(|(s, _)| s))
            .unwrap_or("")
    };
    let lower = candidate.trim().to_ascii_lowercase();
    match lower.as_str() {
        "joy" | "smile" => "happy".into(),
        "blush" | "embarrassed" => "shy".into(),
        "sorrow" | "cry" => "sad".into(),
        "annoyed" | "mad" => "angry".into(),
        "shock" | "shocked" => "surprised".into(),
        "default" => "neutral".into(),
        _ => lower
            .chars()
            .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '-')
            .collect(),
    }
}

fn sanitize_zip_path(raw: &str) -> Result<String> {
    if raw.contains('\0') {
        return Err(AppError::Parse("CHARX archive entry contains NUL byte".into()));
    }
    let replaced = raw.replace('\\', "/");
    let trimmed = replaced.trim_start_matches("./");
    if trimmed.starts_with('/') || trimmed.chars().nth(1) == Some(':') {
        return Err(AppError::Parse(format!(
            "CHARX archive entry uses forbidden absolute path: {raw}"
        )));
    }
    let mut clean_parts = Vec::new();
    for part in trimmed.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err(AppError::Parse(format!(
                "CHARX archive entry escapes root via '..': {raw}"
            )));
        }
        clean_parts.push(part);
    }
    if clean_parts.is_empty() {
        return Err(AppError::Parse("CHARX archive contains empty path".into()));
    }
    Ok(clean_parts.join("/"))
}

fn read_le_u16(bytes: &[u8], offset: usize) -> Result<u16> {
    let slice = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| AppError::Parse("Truncated ZIP u16 header".into()))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_le_u32(bytes: &[u8], offset: usize) -> Result<u32> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| AppError::Parse("Truncated ZIP u32 header".into()))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_zip_entries_bounded(bytes: &[u8]) -> Result<Vec<ZipEntryData>> {
    // Prefer Central Directory at the end of the archive so sizes with data descriptors (flag bit 3) work reliably.
    if let Some(entries) = try_read_central_directory(bytes)? {
        return Ok(entries);
    }
    read_local_headers_linear(bytes)
}

fn try_read_central_directory(bytes: &[u8]) -> Result<Option<Vec<ZipEntryData>>> {
    if bytes.len() < 22 {
        return Ok(None);
    }
    let min_search = bytes.len().saturating_sub(22 + 65_535);
    let mut eocd_pos = None;
    for idx in (min_search..=bytes.len() - 22).rev() {
        if &bytes[idx..idx + 4] == b"PK\x05\x06" {
            let comment_len = read_le_u16(bytes, idx + 20)? as usize;
            if idx + 22 + comment_len == bytes.len() {
                eocd_pos = Some(idx);
                break;
            }
        }
    }
    let Some(eocd) = eocd_pos else {
        return Ok(None);
    };
    let entry_count = read_le_u16(bytes, eocd + 10)? as usize;
    if entry_count > MAX_CHARX_ENTRIES {
        return Err(AppError::Parse("CHARX archive exceeds 256-entry limit".into()));
    }
    let cd_size = read_le_u32(bytes, eocd + 12)? as usize;
    let cd_offset = read_le_u32(bytes, eocd + 16)? as usize;
    if cd_offset.saturating_add(cd_size) > eocd {
        return Err(AppError::Parse("CHARX central directory out of bounds".into()));
    }

    let mut out = Vec::new();
    let mut cursor = cd_offset;
    let mut total_uncompressed = 0usize;
    for _ in 0..entry_count {
        if cursor + 46 > cd_offset + cd_size || &bytes[cursor..cursor + 4] != b"PK\x01\x02" {
            return Err(AppError::Parse("Corrupt CHARX central directory header".into()));
        }
        let method = read_le_u16(bytes, cursor + 10)?;
        let expected_crc = read_le_u32(bytes, cursor + 16)?;
        let comp_size = read_le_u32(bytes, cursor + 20)? as usize;
        let uncomp_size = read_le_u32(bytes, cursor + 24)? as usize;
        let name_len = read_le_u16(bytes, cursor + 28)? as usize;
        let extra_len = read_le_u16(bytes, cursor + 30)? as usize;
        let comment_len = read_le_u16(bytes, cursor + 32)? as usize;
        let local_offset = read_le_u32(bytes, cursor + 42)? as usize;

        let name_start = cursor + 46;
        let name_end = name_start + name_len;
        let next = name_end + extra_len + comment_len;
        if next > cd_offset + cd_size {
            return Err(AppError::Parse("Truncated CHARX central directory entry".into()));
        }
        let raw_name = std::str::from_utf8(&bytes[name_start..name_end])
            .map_err(|_| AppError::Parse("CHARX filename is not valid UTF-8".into()))?;
        cursor = next;

        if raw_name.ends_with('/') {
            continue;
        }
        let normalized_path = sanitize_zip_path(raw_name)?;
        if uncomp_size > MAX_CHARX_ENTRY_BYTES {
            return Err(AppError::Parse("CHARX entry exceeds 32 MiB size cap".into()));
        }
        total_uncompressed = total_uncompressed.saturating_add(uncomp_size);
        if total_uncompressed > MAX_CHARX_TOTAL_BYTES {
            return Err(AppError::Parse("CHARX total uncompressed size exceeds 48 MiB".into()));
        }

        if local_offset + 30 > bytes.len() || &bytes[local_offset..local_offset + 4] != ZIP_LOCAL_HEADER {
            return Err(AppError::Parse("Invalid CHARX local file header offset".into()));
        }
        let l_name_len = read_le_u16(bytes, local_offset + 26)? as usize;
        let l_extra_len = read_le_u16(bytes, local_offset + 28)? as usize;
        let data_start = local_offset + 30 + l_name_len + l_extra_len;
        let data_end = data_start
            .checked_add(comp_size)
            .ok_or_else(|| AppError::Parse("CHARX compressed offset overflow".into()))?;
        if data_end > bytes.len() {
            return Err(AppError::Parse("Truncated CHARX entry payload".into()));
        }

        let extracted = decompress_zip_payload(method, &bytes[data_start..data_end], uncomp_size)?;
        if crc32fast::hash(&extracted) != expected_crc {
            return Err(AppError::Parse(format!(
                "CHARX entry CRC mismatch: {normalized_path}"
            )));
        }
        out.push(ZipEntryData {
            normalized_path,
            bytes: extracted,
        });
    }
    Ok(Some(out))
}

fn read_local_headers_linear(bytes: &[u8]) -> Result<Vec<ZipEntryData>> {
    let mut cursor = 0usize;
    let mut out = Vec::new();
    let mut total_uncompressed = 0usize;
    while cursor + 30 <= bytes.len() && &bytes[cursor..cursor + 4] == ZIP_LOCAL_HEADER {
        if out.len() >= MAX_CHARX_ENTRIES {
            return Err(AppError::Parse("CHARX archive exceeds 256-entry limit".into()));
        }
        let flags = read_le_u16(bytes, cursor + 6)?;
        if flags & 0x0008 != 0 {
            return Err(AppError::Parse(
                "CHARX entry uses data descriptor without central directory".into(),
            ));
        }
        let method = read_le_u16(bytes, cursor + 8)?;
        let expected_crc = read_le_u32(bytes, cursor + 14)?;
        let comp_size = read_le_u32(bytes, cursor + 18)? as usize;
        let uncomp_size = read_le_u32(bytes, cursor + 22)? as usize;
        let name_len = read_le_u16(bytes, cursor + 26)? as usize;
        let extra_len = read_le_u16(bytes, cursor + 28)? as usize;
        let name_start = cursor + 30;
        let data_start = name_start + name_len + extra_len;
        let data_end = data_start + comp_size;
        if data_end > bytes.len() {
            return Err(AppError::Parse("Truncated CHARX local entry".into()));
        }
        let raw_name = std::str::from_utf8(&bytes[name_start..name_start + name_len])
            .map_err(|_| AppError::Parse("CHARX filename is not valid UTF-8".into()))?;
        cursor = data_end;

        if raw_name.ends_with('/') {
            continue;
        }
        let normalized_path = sanitize_zip_path(raw_name)?;
        if uncomp_size > MAX_CHARX_ENTRY_BYTES {
            return Err(AppError::Parse("CHARX entry exceeds 32 MiB size cap".into()));
        }
        total_uncompressed = total_uncompressed.saturating_add(uncomp_size);
        if total_uncompressed > MAX_CHARX_TOTAL_BYTES {
            return Err(AppError::Parse("CHARX total uncompressed size exceeds 48 MiB".into()));
        }
        let extracted = decompress_zip_payload(method, &bytes[data_start..data_end], uncomp_size)?;
        if crc32fast::hash(&extracted) != expected_crc {
            return Err(AppError::Parse(format!(
                "CHARX entry CRC mismatch: {normalized_path}"
            )));
        }
        out.push(ZipEntryData {
            normalized_path,
            bytes: extracted,
        });
    }
    Ok(out)
}

fn decompress_zip_payload(method: u16, compressed: &[u8], expected_len: usize) -> Result<Vec<u8>> {
    match method {
        0 => Ok(compressed.to_vec()),
        8 => {
            let mut decoder = flate2::Decompress::new(false);
            let mut out = Vec::with_capacity(expected_len.min(MAX_CHARX_ENTRY_BYTES));
            let mut buf = [0u8; 8192];
            loop {
                let in_before = decoder.total_in();
                let out_before = decoder.total_out();
                let status = decoder
                    .decompress(
                        &compressed[in_before as usize..],
                        &mut buf,
                        flate2::FlushDecompress::None,
                    )
                    .map_err(|e| AppError::Parse(format!("Invalid CHARX deflate stream: {e}")))?;
                let produced = (decoder.total_out() - out_before) as usize;
                if out.len() + produced > MAX_CHARX_ENTRY_BYTES {
                    return Err(AppError::Parse("CHARX decompressed entry exceeds 32 MiB limit".into()));
                }
                out.extend_from_slice(&buf[..produced]);
                if status == flate2::Status::StreamEnd {
                    return Ok(out);
                }
                if decoder.total_in() == in_before && produced == 0 {
                    return Err(AppError::Parse("Truncated CHARX deflate stream".into()));
                }
            }
        }
        other => Err(AppError::Parse(format!(
            "Unsupported CHARX ZIP compression method {other}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::Write;

    fn minimal_valid_idat() -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&[0, 255, 0, 0]).unwrap();
        encoder.finish().unwrap()
    }

    fn build_png_with_chunk(keyword: &str, text: &str, compressed_ztxt: bool) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(PNG_SIGNATURE);

        // Valid 1x1 RGB IHDR + minimal IDAT so strict container decoder succeeds.
        let ihdr_data: [u8; 13] = [0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0];
        push_png_chunk(&mut out, b"IHDR", &ihdr_data);
        push_png_chunk(&mut out, b"IDAT", &minimal_valid_idat());

        let mut text_data = Vec::new();
        text_data.extend_from_slice(keyword.as_bytes());
        text_data.push(0);
        if compressed_ztxt {
            text_data.push(0); // compression method = zlib
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(text.as_bytes()).unwrap();
            text_data.extend_from_slice(&encoder.finish().unwrap());
            push_png_chunk(&mut out, b"zTXt", &text_data);
        } else {
            text_data.extend_from_slice(text.as_bytes());
            push_png_chunk(&mut out, b"tEXt", &text_data);
        }

        push_png_chunk(&mut out, b"IEND", &[]);
        out
    }

    fn push_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(chunk_type);
        out.extend_from_slice(data);
        let mut crc_input = Vec::with_capacity(4 + data.len());
        crc_input.extend_from_slice(chunk_type);
        crc_input.extend_from_slice(data);
        let crc = crc32fast::hash(&crc_input);
        out.extend_from_slice(&crc.to_be_bytes());
    }

    fn build_stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut archive = Vec::new();
        let mut central = Vec::new();
        for (name, data) in entries {
            let offset = archive.len() as u32;
            let crc = crc32fast::hash(data);
            let name_bytes = name.as_bytes();
            let size = data.len() as u32;

            // Local file header
            archive.extend_from_slice(ZIP_LOCAL_HEADER);
            archive.extend_from_slice(&20u16.to_le_bytes()); // version needed
            archive.extend_from_slice(&0u16.to_le_bytes()); // flags
            archive.extend_from_slice(&0u16.to_le_bytes()); // method = STORE
            archive.extend_from_slice(&0u16.to_le_bytes()); // mod time
            archive.extend_from_slice(&0u16.to_le_bytes()); // mod date
            archive.extend_from_slice(&crc.to_le_bytes());
            archive.extend_from_slice(&size.to_le_bytes());
            archive.extend_from_slice(&size.to_le_bytes());
            archive.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            archive.extend_from_slice(&0u16.to_le_bytes()); // extra len
            archive.extend_from_slice(name_bytes);
            archive.extend_from_slice(data);

            // Central directory header
            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&size.to_le_bytes());
            central.extend_from_slice(&size.to_le_bytes());
            central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name_bytes);
        }

        let cd_offset = archive.len() as u32;
        let cd_size = central.len() as u32;
        archive.extend_from_slice(&central);

        // End of central directory
        archive.extend_from_slice(b"PK\x05\x06");
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        archive.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        archive.extend_from_slice(&cd_size.to_le_bytes());
        archive.extend_from_slice(&cd_offset.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive
    }

    #[test]
    fn imports_sillytavern_v2_png_card_with_lorebook_and_isolated_memory() {
        let card_json = serde_json::json!({
            "spec": "chara_card_v2",
            "spec_version": "2.0",
            "data": {
                "name": "Saya",
                "description": "A cheerful witch apprentice from the East.",
                "personality": "Warm, enthusiastic, devoted to Elaina.",
                "scenario": "A rainy harbor inn at dusk.",
                "first_mes": "伊蕾娜！我就知道会在这里遇见你！",
                "tags": ["witch", "travel"],
                "character_book": {
                    "entries": [
                        {
                            "id": 1,
                            "keys": ["煤炭魔女", "Saya"],
                            "content": "沙耶是炭之魔女，佩戴着伊蕾娜送的帽子。",
                            "priority": 25,
                            "enabled": true
                        }
                    ]
                }
            }
        })
        .to_string();
        let b64 = base64::engine::general_purpose::STANDARD.encode(card_json.as_bytes());
        let png = build_png_with_chunk("chara", &b64, false);

        let card = parse_chara_card_bytes(&png, Some("cards/saya.png".into())).unwrap();
        assert_eq!(card.name, "Saya");
        assert_eq!(card.memory_scope, MemoryScope::Isolated);
        assert_eq!(card.visual_kind, CharacterVisualKind::CardAvatar);
        assert_eq!(card.avatar_path.as_deref(), Some("cards/saya.png"));
        assert_eq!(card.lorebook.len(), 1);
        assert_eq!(card.lorebook[0].priority, 25);
        assert!(card.lorebook[0].keys.contains(&"煤炭魔女".to_string()));
    }

    #[test]
    fn imports_compressed_ztxt_png_with_v3_instructions_and_alternate_greetings() {
        let card_json = serde_json::json!({
            "spec": "chara_card_v3",
            "spec_version": "3.0",
            "data": {
                "name": "Fran",
                "description": "Stardust Witch.",
                "first_mes": "Greeting 1",
                "alternate_greetings": ["Greeting 2", "Greeting 3"],
                "post_history_instructions": "Keep a calm mentor tone for {{char}}.",
                "character_book": {
                    "scan_depth": 4,
                    "entries": [
                        {
                            "id": 7,
                            "keys": ["/stardust\\s+teacher/i"],
                            "use_regex": true,
                            "content": "Fran mentored Elaina.",
                            "extensions": { "role": "system", "depth": 2 }
                        }
                    ]
                }
            }
        })
        .to_string();
        let b64 = base64::engine::general_purpose::STANDARD.encode(card_json.as_bytes());
        let png = build_png_with_chunk("ccv3", &b64, true);

        let card = parse_chara_card_bytes(&png, None).unwrap();
        assert_eq!(card.name, "Fran");
        assert_eq!(card.alternate_greetings, vec!["Greeting 2", "Greeting 3"]);
        assert_eq!(card.post_history_instructions, "Keep a calm mentor tone for {{char}}.");
        assert_eq!(card.lorebook.len(), 1);
        assert!(card.lorebook[0].use_regex);
        assert_eq!(card.lorebook[0].scan_depth, Some(4));
        assert_eq!(card.lorebook[0].extensions.as_ref().unwrap()["depth"], 2);
    }

    #[test]
    fn imports_charx_zip_with_expression_sprites_and_rejects_traversal() {
        let card_json = serde_json::json!({
            "spec": "chara_card_v3",
            "data": {
                "name": "Amnesia",
                "description": "Traveling swordswoman.",
                "first_mes": "早上好，旅伴。",
                "assets": [
                    { "type": "icon", "name": "main", "uri": "embeded://assets/icon/main.png", "ext": "png" },
                    { "type": "emotion", "name": "happy", "uri": "embeded://assets/happy.png", "ext": "png" },
                    { "type": "emotion", "name": "blush", "uri": "embedded://assets/blush.png", "ext": "png" }
                ]
            }
        })
        .to_string();
        let icon_png = build_png_with_chunk("tEXt_ignore", "unused", false);
        let happy_png = icon_png.clone();
        let blush_png = icon_png.clone();
        let zip = build_stored_zip(&[
            ("card.json", card_json.as_bytes()),
            ("assets/icon/main.png", &icon_png),
            ("assets/happy.png", &happy_png),
            ("assets/blush.png", &blush_png),
        ]);

        let parsed = parse_imported_card_bytes(&zip).unwrap();
        assert_eq!(parsed.card.name, "Amnesia");
        assert_eq!(parsed.card.visual_kind, CharacterVisualKind::PortraitSprites);
        assert!(parsed.avatar_bytes.is_some());
        assert_eq!(parsed.expression_assets.len(), 2);
        let keys: Vec<&str> = parsed
            .expression_assets
            .iter()
            .map(|(k, _, _)| k.as_str())
            .collect();
        assert!(keys.contains(&"happy"));
        assert!(keys.contains(&"shy"));

        let bad_zip = build_stored_zip(&[("../../evil.png", b"bad")]);
        assert!(parse_imported_card_bytes(&bad_zip).is_err());
    }

    #[test]
    fn rejects_png_without_chara_metadata() {
        let mut png = Vec::new();
        png.extend_from_slice(PNG_SIGNATURE);
        push_png_chunk(&mut png, b"IEND", &[]);
        let err = parse_chara_card_png(&png, None).unwrap_err();
        assert!(!err.to_string().is_empty());
    }

    #[test]
    fn extracts_primary_and_extra_linked_worldbooks_from_card_extensions() {
        let card_json = serde_json::json!({
            "spec": "chara_card_v2",
            "data": {
                "name": "艾莉",
                "first_mes": "欢迎来到灯塔。",
                "extensions": {
                    "world": "HarborLore",
                    "extra_worlds": ["harborlore", "MagicGuildRules", "  "]
                }
            }
        })
        .to_string();
        let parsed = parse_imported_card_bytes(card_json.as_bytes()).unwrap();
        assert_eq!(
            parsed.card.linked_worldbooks,
            vec!["HarborLore".to_string(), "MagicGuildRules".to_string()]
        );
    }

    #[test]
    fn prefers_extensions_position_depth_and_role_for_ccv2_at_depth_lorebook_entries() {
        let card_json = serde_json::json!({
            "spec": "chara_card_v2",
            "data": {
                "name": "授孕伴侣匹配",
                "first_mes": "开场白。",
                "character_book": {
                    "entries": [
                        {
                            "id": 10,
                            "comment": "[mvu_update]变量更新规则",
                            "keys": [],
                            "constant": true,
                            "content": "输出 <UpdateVariable> JSONPatch。",
                            "position": "after_char",
                            "depth": 4,
                            "extensions": {
                                "position": 4,
                                "depth": 0,
                                "role": 1
                            }
                        },
                        {
                            "id": 11,
                            "comment": "普通世界书前置",
                            "keys": ["灯塔"],
                            "content": "灯塔位于港口东侧。",
                            "position": "before_char"
                        }
                    ]
                }
            }
        })
        .to_string();
        let parsed = parse_imported_card_bytes(card_json.as_bytes()).unwrap();
        assert_eq!(parsed.card.lorebook.len(), 2);
        let mvu = &parsed.card.lorebook[0];
        assert_eq!(mvu.position, LorebookPosition::AtDepth);
        assert_eq!(mvu.depth, 0);
        assert_eq!(mvu.role, PromptRole::User);
        let normal = &parsed.card.lorebook[1];
        assert_eq!(normal.position, LorebookPosition::BeforeChar);
        assert_eq!(normal.depth, 4);
    }

    #[test]
    fn parses_stringified_st_numbers_in_regex_and_lorebook() {
        let card_json = serde_json::json!({
            "spec": "chara_card_v2",
            "data": {
                "name": "StringNumberCard",
                "first_mes": "Hello.",
                "character_book": {
                    "scan_depth": "6",
                    "entries": [
                        {
                            "id": 1,
                            "keys": ["tower"],
                            "content": "Tall spire.",
                            "priority": "25",
                            "insertion_order": "150",
                            "depth": "2",
                            "sticky": "3",
                            "probability": "85",
                            "extensions": { "position": "4", "depth": "1", "role": "2" }
                        }
                    ]
                },
                "extensions": {
                    "regex_scripts": [
                        {
                            "id": "rx_str_depth",
                            "scriptName": "Hide Old Summary",
                            "findRegex": "/<small>[\\s\\S]*?<\\/small>/g",
                            "replaceString": "",
                            "placement": ["1", "2", "5", "6"],
                            "minDepth": "1",
                            "maxDepth": "12",
                            "promptOnly": true,
                            "disabled": false
                        }
                    ]
                }
            }
        })
        .to_string();
        let card = parse_chara_card_json(&card_json, None).expect("parse stringified card");
        assert_eq!(card.lorebook.len(), 1);
        let entry = &card.lorebook[0];
        assert_eq!(entry.position, LorebookPosition::AtDepth);
        assert_eq!(entry.depth, 1);
        assert_eq!(entry.role, PromptRole::Assistant);
        assert_eq!(entry.priority, 25);
        assert_eq!(entry.order, 150);
        assert_eq!(entry.sticky, Some(3));
        assert_eq!(entry.probability, 85);
        assert_eq!(entry.scan_depth, Some(6));

        assert_eq!(card.regex_scripts.len(), 1);
        let rx = &card.regex_scripts[0];
        assert_eq!(rx.min_depth, Some(1));
        assert_eq!(rx.max_depth, Some(12));
        assert_eq!(
            rx.placement,
            vec![
                RegexPlacement::UserInput,
                RegexPlacement::AiOutput,
                RegexPlacement::WorldInfo,
                RegexPlacement::Reasoning,
            ]
        );
    }

    #[test]
    fn extracts_embedded_data_uri_and_root_cover_avatars_on_json_and_charx() {
        let png = build_png_with_chunk("tEXt_ignore", "unused", false);
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
        let json_card = serde_json::json!({
            "spec": "chara_card_v2",
            "data": {
                "name": "JsonEmbeddedAvatar",
                "first_mes": "你好。",
                "avatar": format!("data:image/png;base64,{b64}")
            }
        })
        .to_string();
        let parsed_json = parse_imported_card_bytes(json_card.as_bytes()).unwrap();
        assert_eq!(parsed_json.avatar_bytes.as_ref().map(|(e, _)| e.as_str()), Some("png"));
        assert_eq!(parsed_json.avatar_bytes.as_ref().map(|(_, b)| b.as_slice()), Some(png.as_slice()));

        let charx_card_json = serde_json::json!({
            "spec": "chara_card_v3",
            "data": {
                "name": "BareCoverCharx",
                "first_mes": "开场。",
                "assets": [
                    { "type": "icon", "name": "main", "uri": "assets/main_cover.png", "ext": "png" }
                ]
            }
        })
        .to_string();
        let zip = build_stored_zip(&[
            ("card.json", charx_card_json.as_bytes()),
            ("assets/main_cover.png", &png),
        ]);
        let parsed_charx = parse_imported_card_bytes(&zip).unwrap();
        assert_eq!(parsed_charx.avatar_bytes.as_ref().map(|(e, _)| e.as_str()), Some("png"));
        assert_eq!(parsed_charx.avatar_bytes.as_ref().map(|(_, b)| b.as_slice()), Some(png.as_slice()));
    }

    #[test]
    fn preserves_mvu_worldbook_name_and_extracts_broadened_card_update_urls() {
        // 1. mvu_worldbook_name + CCv3 data.source array (skipping discord/image noise)
        let card_source_arr = serde_json::json!({
            "spec": "chara_card_v3",
            "data": {
                "name": "MVU Source Card",
                "first_mes": "hi",
                "source": [
                    "https://discord.com/channels/1/2",
                    "https://files.catbox.moe/portrait.png",
                    "https://raw.githubusercontent.com/org/card-repo/main/manifest.json"
                ],
                "extensions": {
                    "world": "PrimaryLore",
                    "mvu_worldbook_name": "MVU_State_Book",
                    "extra_worlds": ["mvu_state_book", "ExtraLore"]
                }
            }
        })
        .to_string();
        let c1 = parse_chara_card_json(&card_source_arr, None).unwrap();
        assert_eq!(
            c1.linked_worldbooks,
            vec![
                "PrimaryLore".to_string(),
                "MVU_State_Book".to_string(),
                "ExtraLore".to_string()
            ]
        );
        assert_eq!(
            c1.source_update_url.as_deref(),
            Some("https://raw.githubusercontent.com/org/card-repo/main/manifest.json")
        );

        // 2. extensions.chub.full_path normalized to https://chub.ai/characters/...
        let card_chub = serde_json::json!({
            "spec": "chara_card_v2",
            "data": {
                "name": "Chub Card",
                "first_mes": "hi",
                "extensions": {
                    "chub": { "full_path": "alice/witch-elaina" }
                }
            }
        })
        .to_string();
        let c2 = parse_chara_card_json(&card_chub, None).unwrap();
        assert_eq!(
            c2.source_update_url.as_deref(),
            Some("https://chub.ai/characters/alice/witch-elaina")
        );

        // 3. creator_notes with manifest.json / releases, rejecting media & MVU CDNs
        let card_notes = serde_json::json!({
            "spec": "chara_card_v2",
            "data": {
                "name": "Notes Release Card",
                "first_mes": "hi",
                "creator_notes": "立绘来自 https://i.postimg.cc/abc/pic.png 与 https://testingcf.jsdelivr.net/gh/MagicalAstrogy/MagVarUpdate/artifact/bundle.js ，最新更新请见 https://github.com/author/my-card/releases。"
            }
        })
        .to_string();
        let c3 = parse_chara_card_json(&card_notes, None).unwrap();
        assert_eq!(
            c3.source_update_url.as_deref(),
            Some("https://github.com/author/my-card/releases")
        );

        // 4. creator_notes with ONLY media / Discord / MVU URLs must return None
        let card_noise = serde_json::json!({
            "spec": "chara_card_v2",
            "data": {
                "name": "Noise Only Card",
                "first_mes": "hi",
                "creator_notes": "讨论区 https://discord.gg/abc123 ，图床 https://files.catbox.moe/a.png ，MVU https://testingcf.jsdelivr.net/gh/StageDog/tavern_resource/dist/util/mvu_zod.js"
            }
        })
        .to_string();
        let c4 = parse_chara_card_json(&card_noise, None).unwrap();
        assert_eq!(c4.source_update_url, None);
    }

    fn build_png_with_chunks(chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(PNG_SIGNATURE);
        let ihdr_data: [u8; 13] = [0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0];
        push_png_chunk(&mut out, b"IHDR", &ihdr_data);
        push_png_chunk(&mut out, b"IDAT", &minimal_valid_idat());
        for (kind, data) in chunks {
            push_png_chunk(&mut out, kind, data);
        }
        push_png_chunk(&mut out, b"IEND", &[]);
        out
    }

    fn make_text_chunk_data(keyword: &str, text: &[u8]) -> Vec<u8> {
        let mut data = keyword.as_bytes().to_vec();
        data.push(0);
        data.extend_from_slice(text);
        data
    }

    fn make_itxt_chunk_data(keyword: &str, text: &[u8], compressed: bool) -> Vec<u8> {
        let mut data = keyword.as_bytes().to_vec();
        data.push(0);
        data.push(u8::from(compressed));
        data.push(0); // zlib method
        data.extend_from_slice(b"en\0");
        data.extend_from_slice(b"\0");
        if compressed {
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(text).unwrap();
            data.extend_from_slice(&encoder.finish().unwrap());
        } else {
            data.extend_from_slice(text);
        }
        data
    }

    #[test]
    fn imports_chara_chunk_with_v3_json_and_ccv3_chunk_with_v2_or_v1_json() {
        // 1. `chara` chunk carrying `chara_card_v3` JSON (very common in real SillyTavern exports)
        let v3_json = serde_json::json!({
            "spec": "chara_card_v3",
            "spec_version": "3.0",
            "data": {
                "name": "ElainaV3InChara",
                "description": "Ashen Witch in chara chunk.",
                "first_mes": "你好。"
            }
        })
        .to_string();
        let v3_b64 = base64::engine::general_purpose::STANDARD.encode(v3_json.as_bytes());
        let png_v3_in_chara = build_png_with_chunk("ChArA", &v3_b64, false);
        let parsed = parse_imported_card_bytes(&png_v3_in_chara).unwrap();
        assert_eq!(parsed.card.name, "ElainaV3InChara");
        assert_eq!(parsed.card.memory_scope, MemoryScope::Isolated);

        // 2. `ccv3` chunk carrying `chara_card_v2` JSON
        let v2_json = serde_json::json!({
            "spec": "chara_card_v2",
            "spec_version": "2.0",
            "data": {
                "name": "SayaV2InCcv3",
                "description": "V2 payload stored under ccv3 keyword.",
                "first_mes": "早安！"
            }
        })
        .to_string();
        let v2_b64 = base64::engine::general_purpose::STANDARD.encode(v2_json.as_bytes());
        let png_v2_in_ccv3 = build_png_with_chunk("CCV3", &v2_b64, false);
        let parsed = parse_imported_card_bytes(&png_v2_in_ccv3).unwrap();
        assert_eq!(parsed.card.name, "SayaV2InCcv3");

        // 3. `ccv3` chunk carrying legacy V1 flat JSON (no `spec` / `spec_version` / `data`)
        let v1_flat = serde_json::json!({
            "name": "FlatV1InCcv3",
            "description": "Legacy flat card without spec wrapper.",
            "personality": "Calm",
            "first_mes": "旅途愉快。"
        })
        .to_string();
        let v1_b64 = base64::engine::general_purpose::STANDARD.encode(v1_flat.as_bytes());
        let png_v1_in_ccv3 = build_png_with_chunk("ccv3", &v1_b64, false);
        let parsed = parse_imported_card_bytes(&png_v1_in_ccv3).unwrap();
        assert_eq!(parsed.card.name, "FlatV1InCcv3");
        assert_eq!(parsed.card.personality, "Calm");

        // 4. `chara` chunk with `data` object but omitted `spec`/`spec_version`
        let missing_spec = serde_json::json!({
            "data": {
                "name": "NoSpecWrapper",
                "first_mes": "Hello."
            }
        })
        .to_string();
        let ms_b64 = base64::engine::general_purpose::STANDARD.encode(missing_spec.as_bytes());
        let png_no_spec = build_png_with_chunk("chara", &ms_b64, false);
        let parsed = parse_imported_card_bytes(&png_no_spec).unwrap();
        assert_eq!(parsed.card.name, "NoSpecWrapper");
    }

    #[test]
    fn dual_chunks_prefer_ccv3_and_fallback_to_chara_when_ccv3_is_corrupt_or_non_card() {
        let chara_json = serde_json::json!({
            "spec": "chara_card_v2",
            "spec_version": "2.0",
            "data": { "name": "FallbackChara", "first_mes": "From chara." }
        })
        .to_string();
        let ccv3_valid_json = serde_json::json!({
            "spec": "chara_card_v3",
            "spec_version": "3.0",
            "data": { "name": "PreferredCcv3", "first_mes": "From ccv3." }
        })
        .to_string();
        let chara_b64 = base64::engine::general_purpose::STANDARD.encode(chara_json.as_bytes());
        let ccv3_b64 = base64::engine::general_purpose::STANDARD.encode(ccv3_valid_json.as_bytes());

        // Both valid -> prefer `ccv3`
        let both_valid = build_png_with_chunks(&[
            (b"tEXt", make_text_chunk_data("chara", chara_b64.as_bytes())),
            (b"tEXt", make_text_chunk_data("ccv3", ccv3_b64.as_bytes())),
        ]);
        assert_eq!(parse_chara_card_bytes(&both_valid, None).unwrap().name, "PreferredCcv3");

        // Corrupt base64 / invalid JSON / empty object / unsupported spec in `ccv3` -> fallback to `chara`
        let bad_payloads: Vec<Vec<u8>> = vec![
            b"%%%not-valid-base64%%%".to_vec(),
            base64::engine::general_purpose::STANDARD.encode(b"{broken json").into_bytes(),
            base64::engine::general_purpose::STANDARD.encode(b"{}").into_bytes(),
            base64::engine::general_purpose::STANDARD
                .encode(br#"{"spec":"unknown_spec","data":{"name":"Bad"}}"#)
                .into_bytes(),
        ];
        for bad in bad_payloads {
            let png = build_png_with_chunks(&[
                (b"tEXt", make_text_chunk_data("chara", chara_b64.as_bytes())),
                (b"tEXt", make_text_chunk_data("ccv3", &bad)),
            ]);
            let card = parse_chara_card_bytes(&png, None).unwrap();
            assert_eq!(card.name, "FallbackChara");
        }

        // Both corrupt -> must fail
        let both_bad = build_png_with_chunks(&[
            (b"tEXt", make_text_chunk_data("chara", b"%%%")),
            (b"tEXt", make_text_chunk_data("ccv3", b"%%%")),
        ]);
        assert!(parse_chara_card_bytes(&both_bad, None).is_err());
    }

    #[test]
    fn tolerates_itxt_ztxt_bom_whitespace_and_unpadded_base64_in_png_cards() {
        let raw_json = format!(
            "\u{feff}{}",
            serde_json::json!({
                "spec": "chara_card_v3",
                "spec_version": "3.0",
                "data": {
                    "name": "LenientBase64Card",
                    "description": "Tests BOM, whitespace, and stripped padding.",
                    "first_mes": "你好！"
                }
            })
        );
        // Strip trailing `=` padding and inject UTF-8 BOM + CRLF/spaces into base64
        let unpadded = base64::engine::general_purpose::STANDARD_NO_PAD.encode(raw_json.as_bytes());
        let mut messy_b64 = Vec::from(b"\xef\xbb\xbf  \r\n".as_slice());
        for (i, ch) in unpadded.bytes().enumerate() {
            if i > 0 && i % 37 == 0 {
                messy_b64.extend_from_slice(b"\r\n ");
            }
            messy_b64.push(ch);
        }
        messy_b64.extend_from_slice(b"\n\0");

        // Uncompressed iTXt
        let png_itxt_raw = build_png_with_chunks(&[(
            b"iTXt",
            make_itxt_chunk_data("chara", &messy_b64, false),
        )]);
        assert_eq!(
            parse_chara_card_bytes(&png_itxt_raw, None).unwrap().name,
            "LenientBase64Card"
        );

        // Compressed iTXt
        let png_itxt_zip = build_png_with_chunks(&[(
            b"iTXt",
            make_itxt_chunk_data("ccv3", &messy_b64, true),
        )]);
        assert_eq!(
            parse_chara_card_bytes(&png_itxt_zip, None).unwrap().name,
            "LenientBase64Card"
        );

        // Compressed zTXt with V3 JSON under `chara` keyword
        let messy_str = String::from_utf8(messy_b64.clone()).unwrap();
        let png_ztxt = build_png_with_chunk("chara", &messy_str, true);
        assert_eq!(
            parse_chara_card_bytes(&png_ztxt, None).unwrap().name,
            "LenientBase64Card"
        );
    }

    #[test]
    fn preserves_creator_depth_prompt_and_raw_extensions_on_st_v2_v3_import() {
        let v3_json = serde_json::json!({
            "spec": "chara_card_v3",
            "spec_version": "3.0",
            "data": {
                "name": "FidelityWitch",
                "description": "Keeps all ST metadata.",
                "first_mes": "Welcome.",
                "creator": "WanderingAuthor",
                "extensions": {
                    "talkativeness": "0.7",
                    "fav": true,
                    "depth_prompt": {
                        "prompt": "Stay strictly in character.",
                        "depth": 3,
                        "role": "system"
                    },
                    "custom_ext": { "version": 2, "flags": ["alpha"] }
                }
            }
        })
        .to_string();

        let card = parse_chara_card_json(&v3_json, None).expect("parse v3 card");
        assert_eq!(card.creator.as_deref(), Some("WanderingAuthor"));
        assert_eq!(
            card.depth_prompt.as_ref().and_then(|v| v.get("depth")),
            Some(&serde_json::json!(3))
        );
        let ext = card.extensions.as_ref().expect("extensions preserved");
        assert_eq!(ext.get("talkativeness"), Some(&serde_json::json!("0.7")));
        assert_eq!(ext.get("fav"), Some(&serde_json::json!(true)));
        assert_eq!(
            ext.get("custom_ext").and_then(|v| v.get("version")),
            Some(&serde_json::json!(2))
        );
        assert!(!card.is_summary);
    }
}
