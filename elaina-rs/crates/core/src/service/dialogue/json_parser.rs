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
        return Ok(serde_json::from_str(&trimmed[start..=end])?);
    }

    Err(crate::AppError::Parse(format!(
        "No JSON found in: {}",
        &trimmed[..trimmed.len().min(200)]
    )))
}
