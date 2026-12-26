use serde_json::Value;

use crate::Result;

/// Extract a JSON object from model response text.
/// Handles markdown fenced code blocks, bare JSON, and partial text.
pub fn extract_json(text: &str) -> Result<Value> {
    let trimmed = text.trim();

    // Try ```json ... ``` fences
    if let Some(start) = trimmed.find("```json") {
        let after = &trimmed[start + 7..];
        if let Some(end) = after.find("```") {
            return Ok(serde_json::from_str(after[..end].trim())?);
        }
    }
    // Try ``` ... ``` fences
    if let Some(start) = trimmed.find("```") {
        let after = &trimmed[start + 3..];
        if let Some(end) = after.find("```") {
            return Ok(serde_json::from_str(after[..end].trim())?);
        }
    }
    // Try from content to end (remove leading backticks)
    let cleaned = trimmed.trim_start_matches('`').trim_end_matches('`');
    if let Ok(v) = serde_json::from_str(cleaned) {
        return Ok(v);
    }
    // Find first { and last }
    if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if start < end {
            return Ok(serde_json::from_str(&trimmed[start..=end])?);
        }
    }

    let preview: String = trimmed.chars().take(200).collect();
    Err(crate::AppError::Parse(format!(
        "No JSON found in: {preview}"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_json_handles_long_cjk_non_json_without_panicking() {
        let long_cjk = "这是一段不包含任何合法结构的长中文回复。".repeat(15);
        assert!(long_cjk.len() > 200);
        let err = extract_json(&long_cjk).expect_err("non-JSON prose should return Err");
        let msg = err.to_string();
        assert!(msg.contains("No JSON found in:"));
        assert!(msg.contains("这是一段"));
    }

    #[test]
    fn extract_json_handles_reversed_braces_without_panicking() {
        let reversed = "前面的文字 } 中间没有对象 { 后面的文字";
        let err = extract_json(reversed).expect_err("reversed braces should return Err");
        assert!(err.to_string().contains("No JSON found in:"));
    }

    #[test]
    fn extract_json_parses_surrounded_and_fenced_objects() {
        let surrounded = "说明：{\"ok\": true, \"count\": 2} 结束";
        let value = extract_json(surrounded).expect("surrounded JSON object");
        assert_eq!(value["ok"], true);
        assert_eq!(value["count"], 2);
    }
}
