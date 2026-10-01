use crate::{AppError, Result};
use serde_json::Value;
pub(crate) fn complete_json_object_len(value: &str) -> Result<Option<usize>> {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (index, ch) in value.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' => depth = depth.saturating_add(1),
            '}' => {
                if depth == 0 {
                    return Err(AppError::Parse(
                        "NDJSON response contains an unmatched closing brace".into(),
                    ));
                }
                depth -= 1;
                if depth == 0 {
                    return Ok(Some(index + ch.len_utf8()));
                }
            }
            _ => {}
        }
    }
    Ok(None)
}

pub(crate) fn reject_unknown_fields<'a>(
    fields: impl Iterator<Item = &'a str>,
    allowed: &[&str],
) -> Result<()> {
    let unknown = fields
        .filter(|field| !allowed.contains(field))
        .collect::<Vec<_>>();
    if unknown.is_empty() {
        Ok(())
    } else {
        Err(AppError::Parse(format!(
            "Dialogue NDJSON object contains unknown fields: {}",
            unknown.join(", ")
        )))
    }
}

pub(crate) fn require_fields(
    object: &serde_json::Map<String, Value>,
    required: &[&str],
) -> Result<()> {
    let missing = required
        .iter()
        .copied()
        .filter(|field| !object.contains_key(*field))
        .collect::<Vec<_>>();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(AppError::Parse(format!(
            "Dialogue NDJSON object is missing required fields: {}",
            missing.join(", ")
        )))
    }
}

pub(crate) fn valid_motion(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
}

pub(crate) fn contains_han(value: &str) -> bool {
    value.chars().any(|ch| {
        matches!(
            ch as u32,
            0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF
        )
    })
}

pub(crate) fn normalize_voice_language(value: &str) -> Option<&'static str> {
    match value.trim().to_ascii_lowercase().as_str() {
        "zh" => Some("zh"),
        "ja" => Some("ja"),
        "en" => Some("en"),
        _ => None,
    }
}
