use serde::{Deserialize, Serialize};
use serde_json::Value;

// Re-export cross-layer memory DTOs from interface (Phase 3 DTO strategy).
pub use crate::interface::lore::LoreEntry;
pub use crate::interface::memory_types::{CharacterState, DialogueTurn, UserFact};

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
