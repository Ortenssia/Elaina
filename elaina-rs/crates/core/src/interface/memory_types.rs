use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

/// A single turn in a dialogue exchange between user and Elaina.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueTurn {
    pub sender: String,
    pub zh_text: String,
    pub ja_text: String,
    pub timestamp: NaiveDateTime,
    pub mood_state: String,
}

/// A known fact about the user, stored for future context injection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserFact {
    pub key: String,
    pub value: String,
    pub confidence: f64,
    pub updated_at: NaiveDateTime,
}

/// A character state key-value pair tracked over time (e.g. mood, intimacy).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterState {
    pub key: String,
    pub val_text: String,
    pub val_num: f64,
    pub updated_at: NaiveDateTime,
}

/// A leased, durable derivation task. A unique lease token fences stale workers.
#[derive(Debug, Clone)]
pub struct MemoryConsolidationJob {
    pub id: i64,
    pub attempt: i32,
    pub lease_token: String,
    pub user_input: String,
    pub ja_text: String,
    pub zh_text: String,
}

#[derive(Debug, Clone)]
pub struct MemoryFactUpdate {
    pub key: String,
    pub value: String,
    pub confidence: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HandbookAutoUpdate {
    pub kind: String,
    pub title: String,
    pub body: String,
    pub quantity_delta: i32,
}

#[derive(Debug, Clone, Default)]
pub struct MemoryDelta {
    pub intimacy_delta: f64,
    pub mood: Option<String>,
    pub facts: Vec<MemoryFactUpdate>,
    pub milestone: Option<String>,
    pub handbook_updates: Vec<HandbookAutoUpdate>,
}

#[derive(Debug, Default)]
pub struct MemoryConsolidationResult {
    pub mood: String,
    pub intimacy: f64,
    pub intimacy_level: String,
    pub facts_count: usize,
}
