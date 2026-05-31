use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueTurn {
    pub sender: String,
    pub zh_text: String,
    pub ja_text: String,
    pub timestamp: NaiveDateTime,
    pub mood_state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserFact {
    pub key: String,
    pub value: String,
    pub confidence: f64,
    pub updated_at: NaiveDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterState {
    pub key: String,
    pub val_text: String,
    pub val_num: f64,
    pub updated_at: NaiveDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoreEntry {
    pub key: String,
    pub value: String,
    pub is_active: bool,
    pub source: String,
    pub secondary_keys: String,
    pub priority: i32,
    pub insertion_position: String,
    pub scan_depth: i32,
    pub scope: String,
    #[serde(default = "default_match_mode")]
    pub match_mode: String,
    #[serde(default)]
    pub case_sensitive: bool,
}

fn default_match_mode() -> String {
    "substring".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityGrant {
    pub id: i64,
    pub source: String,
    pub target: String,
    pub kind: String,
    pub allowed: bool,
    pub reason: String,
    pub scope_json: Value,
    pub expires_at: Option<String>,
    pub granted_by: String,
    pub created_at: String,
    pub updated_at: String,
}
