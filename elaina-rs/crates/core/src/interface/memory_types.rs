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
