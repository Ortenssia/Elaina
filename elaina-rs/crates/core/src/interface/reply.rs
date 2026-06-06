use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// Parsed bilingual reply — shared across dialogue pipeline, semantic events, and frontend.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParsedReply {
    pub display_zh: String,
    pub display_ja: String,
    #[serde(default)]
    pub display_en: String,
    pub voice_text: String,
    #[serde(default)]
    pub voice_language: String,
    pub mood: String,
    pub action_labels: Vec<String>,
    pub raw: String,
    pub metadata: HashMap<String, Value>,
    pub ja_text: String,
    pub zh_text: String,
    pub action_text: String,
}
