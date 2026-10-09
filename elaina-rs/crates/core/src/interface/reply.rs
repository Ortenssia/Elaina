use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// Diagnostic origin for a dialogue turn.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TurnOrigin {
    Direct,
    Proactive,
    Vision,
    AgentAssisted,
    #[default]
    Unknown,
}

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
    #[serde(default)]
    pub origin: TurnOrigin,
    #[serde(default)]
    pub tool_executed: bool,
}
