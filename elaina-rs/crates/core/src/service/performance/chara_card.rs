//! SillyTavern Chara Card v2 (PNG `tEXt`/`iTXt` + JSON v1/v2) importer.
//!
//! Imported cards ALWAYS default to `MemoryScope::Isolated` so RP worlds never
//! pollute main desktop companion memory.

use base64::Engine;
use serde_json::Value;

use crate::domain::memory::semantic::stable_text_hash;
use crate::domain::stage::{
    CharacterCard, CharacterVisualKind, LorebookEntry, MemoryScope,
};
use crate::{AppError, Result};

const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const MAX_CARD_JSON_BYTES: usize = 2 * 1024 * 1024;

/// Auto-detect PNG vs JSON card bytes and parse into a unified `CharacterCard`.
pub fn parse_chara_card_bytes(bytes: &[u8], avatar_path: Option<String>) -> Result<CharacterCard> {
    if bytes.starts_with(PNG_SIGNATURE) {
        parse_chara_card_png(bytes, avatar_path)
    } else {
        let text = std::str::from_utf8(bytes)
            .map_err(|e| AppError::Parse(format!("Chara card is neither PNG nor UTF-8 JSON: {e}")))?;
        parse_chara_card_json(text, avatar_path)
    }
}

/// Extract base64 `chara` (or `ccv3`) payload from PNG `tEXt` or uncompressed `iTXt` chunks.
pub fn parse_chara_card_png(bytes: &[u8], avatar_path: Option<String>) -> Result<CharacterCard> {
    if bytes.len() < PNG_SIGNATURE.len() || !bytes.starts_with(PNG_SIGNATURE) {
        return Err(AppError::Parse("Invalid PNG header for Chara Card".into()));
    }
    let mut cursor = PNG_SIGNATURE.len();
    let mut ccv3_b64: Option<String> = None;
    let mut chara_b64: Option<String> = None;

    while cursor + 12 <= bytes.len() {
        let length = u32::from_be_bytes([
            bytes[cursor],
            bytes[cursor + 1],
            bytes[cursor + 2],
            bytes[cursor + 3],
        ]) as usize;
        let chunk_type = &bytes[cursor + 4..cursor + 8];
        let data_start = cursor + 8;
        let data_end = data_start
            .checked_add(length)
            .ok_or_else(|| AppError::Parse("PNG chunk length overflow".into()))?;
        let crc_end = data_end
            .checked_add(4)
            .ok_or_else(|| AppError::Parse("PNG chunk CRC overflow".into()))?;
        if crc_end > bytes.len() {
            return Err(AppError::Parse("Truncated PNG chunk in Chara Card".into()));
        }

        let data = &bytes[data_start..data_end];
        if chunk_type == b"tEXt" {
            if let Some(nul) = data.iter().position(|&b| b == 0) {
                let key = std::str::from_utf8(&data[..nul]).unwrap_or("");
                if key.eq_ignore_ascii_case("ccv3") || key.eq_ignore_ascii_case("chara") {
                    let val = std::str::from_utf8(&data[nul + 1..])
                        .map_err(|e| AppError::Parse(format!("Invalid UTF-8 in PNG {key} chunk: {e}")))?
                        .trim()
                        .to_string();
                    if key.eq_ignore_ascii_case("ccv3") {
                        ccv3_b64 = Some(val);
                    } else {
                        chara_b64 = Some(val);
                    }
                }
            }
        } else if chunk_type == b"iTXt" {
            if let Some((key, val)) = parse_uncompressed_itxt(data) {
                if key.eq_ignore_ascii_case("ccv3") {
                    ccv3_b64 = Some(val);
                } else if key.eq_ignore_ascii_case("chara") {
                    chara_b64 = Some(val);
                }
            }
        } else if chunk_type == b"IEND" {
            break;
        }
        cursor = crc_end;
    }

    let b64 = ccv3_b64.or(chara_b64).ok_or_else(|| {
        AppError::Parse("PNG does not contain a SillyTavern 'chara' or 'ccv3' metadata chunk".into())
    })?;
    if b64.len() > MAX_CARD_JSON_BYTES * 2 {
        return Err(AppError::Parse("Chara Card metadata exceeds 2 MiB limit".into()));
    }
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(b64.as_bytes())
        .map_err(|e| AppError::Parse(format!("Failed to base64-decode Chara Card chunk: {e}")))?;
    if decoded.len() > MAX_CARD_JSON_BYTES {
        return Err(AppError::Parse("Decoded Chara Card JSON exceeds 2 MiB limit".into()));
    }
    let json_text = String::from_utf8(decoded)
        .map_err(|e| AppError::Parse(format!("Decoded Chara Card JSON is not valid UTF-8: {e}")))?;
    parse_chara_card_json(&json_text, avatar_path)
}

fn parse_uncompressed_itxt(data: &[u8]) -> Option<(String, String)> {
    // Format: keyword\0 compression_flag(1) compression_method(1) language_tag\0 translated_keyword\0 text
    let kw_end = data.iter().position(|&b| b == 0)?;
    let keyword = std::str::from_utf8(&data[..kw_end]).ok()?.to_string();
    let rest = data.get(kw_end + 1..)?;
    if rest.len() < 2 {
        return None;
    }
    let compression_flag = rest[0];
    if compression_flag != 0 {
        return None; // Only uncompressed iTXt handled directly here.
    }
    let after_flags = &rest[2..];
    let lang_end = after_flags.iter().position(|&b| b == 0)?;
    let after_lang = after_flags.get(lang_end + 1..)?;
    let trans_end = after_lang.iter().position(|&b| b == 0)?;
    let text_bytes = after_lang.get(trans_end + 1..)?;
    let text = std::str::from_utf8(text_bytes).ok()?.trim().to_string();
    Some((keyword, text))
}

/// Parse SillyTavern Chara Card v2 (`{ spec, data }`) or legacy v1 flat JSON.
pub fn parse_chara_card_json(json_str: &str, avatar_path: Option<String>) -> Result<CharacterCard> {
    if json_str.len() > MAX_CARD_JSON_BYTES {
        return Err(AppError::Parse("Chara Card JSON exceeds 2 MiB limit".into()));
    }
    let root: Value = serde_json::from_str(json_str)
        .map_err(|e| AppError::Parse(format!("Invalid Chara Card JSON: {e}")))?;
    let data = root
        .get("data")
        .filter(|v| v.is_object())
        .unwrap_or(&root);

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
        description,
        personality,
        scenario,
        first_mes,
        mes_example,
        system_prompt,
        creator_notes,
        tags,
        visual_kind: CharacterVisualKind::CardAvatar,
        avatar_path,
        expression_sprites: Default::default(),
        voice_binding: None,
        // Memory Firewall invariant: imported cards always start isolated.
        memory_scope: MemoryScope::Isolated,
        lorebook,
    })
}

fn str_field(obj: &Value, key: &str) -> String {
    obj.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

fn extract_character_book(data: &Value) -> Vec<LorebookEntry> {
    let Some(book) = data.get("character_book") else {
        return Vec::new();
    };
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
            let keys = string_list(item.get("keys").or_else(|| item.get("key")));
            let secondary_keys = string_list(
                item.get("secondary_keys")
                    .or_else(|| item.get("keysecondary")),
            );
            let priority = item
                .get("priority")
                .or_else(|| item.get("insertion_order"))
                .and_then(Value::as_i64)
                .unwrap_or(10) as i32;
            let enabled = item.get("enabled").and_then(Value::as_bool).unwrap_or(true);
            let constant = item.get("constant").and_then(Value::as_bool).unwrap_or(false);
            let selective = item.get("selective").and_then(Value::as_bool).unwrap_or(false);
            Some(LorebookEntry {
                id,
                keys,
                secondary_keys,
                content,
                priority,
                enabled,
                constant,
                selective,
            })
        })
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    fn build_png_with_text_chunk(keyword: &str, text: &str) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(PNG_SIGNATURE);

        // Minimal valid IHDR chunk (1x1 RGB).
        let ihdr_data: [u8; 13] = [0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0];
        push_chunk(&mut out, b"IHDR", &ihdr_data);

        let mut text_data = Vec::new();
        text_data.extend_from_slice(keyword.as_bytes());
        text_data.push(0);
        text_data.extend_from_slice(text.as_bytes());
        push_chunk(&mut out, b"tEXt", &text_data);

        push_chunk(&mut out, b"IEND", &[]);
        out
    }

    fn push_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(chunk_type);
        out.extend_from_slice(data);
        let mut crc_input = Vec::with_capacity(4 + data.len());
        crc_input.extend_from_slice(chunk_type);
        crc_input.extend_from_slice(data);
        let crc = crc32fast::hash(&crc_input);
        out.extend_from_slice(&crc.to_be_bytes());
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
        let png = build_png_with_text_chunk("chara", &b64);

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
    fn rejects_png_without_chara_metadata() {
        let mut png = Vec::new();
        png.extend_from_slice(PNG_SIGNATURE);
        push_chunk(&mut png, b"IEND", &[]);
        let err = parse_chara_card_png(&png, None).unwrap_err();
        assert!(err.to_string().contains("chara"));
    }
}
