use serde::{Deserialize, Serialize};

/// A single lore/world-book entry — shared across database, memory, dialogue, and event layers.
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
