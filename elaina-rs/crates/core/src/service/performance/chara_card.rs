//! Unified SillyTavern Chara Card v2/v3 (PNG/APNG/JPEG/WebP/JSON + `.charx` ZIP) importer.
//!
//! Delegates image/JSON metadata decoding to `infra::loader::character_card`
//! (supporting `tEXt`, `zTXt`, compressed `iTXt`, JPEG EXIF, and WebP) and adds
//! hardened bounded `.charx` archive extraction for CCv3 multi-expression packages.
//! Imported cards ALWAYS default to `MemoryScope::Isolated`.

use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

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
    let card = parse_chara_card_bytes(bytes, None)?;
    let avatar_bytes = detect_container_extension(bytes).map(|ext| (ext.to_string(), bytes.to_vec()));
    Ok(ParsedImportedCard {
        card,
        avatar_bytes,
        expression_assets: Vec::new(),
    })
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
    let root: Value = serde_json::from_str(json_str)
        .map_err(|e| AppError::Parse(format!("Invalid Chara Card JSON: {e}")))?;
    parse_chara_card_value(&root, avatar_path)
}

fn parse_chara_card_value(root: &Value, avatar_path: Option<String>) -> Result<CharacterCard> {
    let data = root
        .get("data")
        .filter(|v| v.is_object())
        .unwrap_or(root);

    let name = str_field(data, "name");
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

/// Extract SillyTavern primary (`extensions.world`) and auxiliary (`extensions.extra_worlds`)
/// external worldbook links declared by a character card.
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

/// Auto-discover a card's declared HTTP(S) update URL from standard SillyTavern/community extensions.
fn extract_source_update_url(data: &Value) -> Option<String> {
    let ext = data.get("extensions")?;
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
            if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
                return Some(trimmed.to_string());
            }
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
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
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
                .and_then(Value::as_i64)
                .unwrap_or(10) as i32;
            let order = item
                .get("insertion_order")
                .or_else(|| item.get("order"))
                .and_then(Value::as_i64)
                .unwrap_or(100) as i32;
            let position = parse_lore_position(item);
            let depth = item
                .get("extensions")
                .and_then(|e| e.get("depth"))
                .filter(|v| !v.is_null())
                .or_else(|| item.get("depth").filter(|v| !v.is_null()))
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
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
                .and_then(Value::as_u64)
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
                .and_then(Value::as_u64)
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
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
                .filter(|&v| v > 0)
                .or(book_scan_depth);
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
                extensions,
            })
        })
        .collect()
}

pub(crate) fn parse_lore_position(item: &Value) -> LorebookPosition {
    // In SillyTavern CCv2/v3 character_book entries, top-level `position` is constrained to
    // `"before_char"` / `"after_char"` while the real ST position (`4` = AtDepth) lives in
    // `extensions.position`. Prefer non-null `extensions.position` first, falling back to top-level.
    let pos = item
        .get("extensions")
        .and_then(|e| e.get("position"))
        .filter(|v| !v.is_null())
        .or_else(|| item.get("position").filter(|v| !v.is_null()));
    match pos {
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "before_char" | "beforechar" | "0" => LorebookPosition::BeforeChar,
            "at_depth" | "in_chat" | "4" => LorebookPosition::AtDepth,
            _ => LorebookPosition::AfterChar,
        },
        Some(Value::Number(n)) => match n.as_u64() {
            Some(0) => LorebookPosition::BeforeChar,
            Some(4) => LorebookPosition::AtDepth,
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

pub(crate) fn parse_opt_usize_positive(val: Option<&Value>) -> Option<usize> {
    val.and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
        .filter(|&v| v > 0)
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
                    Some(5) => placement.push(RegexPlacement::WorldInfo),
                    Some(6) => placement.push(RegexPlacement::Reasoning),
                    _ => {}
                },
                Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
                    "user_input" | "user" => placement.push(RegexPlacement::UserInput),
                    "ai_output" | "ai" | "assistant" => placement.push(RegexPlacement::AiOutput),
                    "world_info" | "worldinfo" | "lorebook" => {
                        placement.push(RegexPlacement::WorldInfo)
                    }
                    "reasoning" | "thinking" => placement.push(RegexPlacement::Reasoning),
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
        .and_then(Value::as_u64)
        .map(|v| v as usize);
    let max_depth = item
        .get("maxDepth")
        .or_else(|| item.get("max_depth"))
        .and_then(Value::as_u64)
        .map(|v| v as usize);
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
    let root: Value = serde_json::from_slice(&card_entry.bytes)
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
            let Some(rel_path) = resolve_charx_asset_uri(uri) else {
                continue;
            };
            let Some((matched_path, file_bytes)) = lookup_zip_entry(&by_path, &rel_path) else {
                continue;
            };
            let Some(ext) = allowed_image_ext(matched_path, asset.get("ext").and_then(Value::as_str)) else {
                continue;
            };
            if asset_type == "icon" {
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
            || lower_path.contains("/icon/")
            || lower_path.starts_with("icon/")
            || lower_path.ends_with(&format!("/icon.{ext}"));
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
    let raw = trimmed
        .strip_prefix("embeded://")
        .or_else(|| trimmed.strip_prefix("embedded://"))?;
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
}
