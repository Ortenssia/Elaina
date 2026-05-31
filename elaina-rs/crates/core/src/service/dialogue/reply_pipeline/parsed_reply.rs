use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParsedReply {
    pub display_zh: String, // UI bubble text
    pub display_ja: String, // Fallback display
    pub voice_text: String, // Cleaned text for TTS
    pub mood: String,
    pub action_labels: Vec<String>,
    pub raw: String, // Original LLM output
    pub metadata: HashMap<String, Value>,

    // Compatibility fields
    pub ja_text: String,
    pub zh_text: String,
    pub action_text: String,
}
