use chrono::NaiveDateTime;
use std::collections::HashMap;

use crate::domain::life::state::OfflineTravelBridge;
use crate::interface::{CharacterState, DialogueTurn, LoreEntry, UserFact};

/// Assembled memory context for injection into the dialogue prompt.
#[derive(Debug, Clone, Default)]
pub struct MemoryContext {
    pub short_term_history: Vec<DialogueTurn>,
    /// Most recent stored exchange, even when its topic is too old for the prompt.
    pub last_interaction_at: Option<NaiveDateTime>,
    pub offline_travel_bridge: Option<OfflineTravelBridge>,
    pub user_facts: Vec<UserFact>,
    pub character_states: HashMap<String, CharacterState>,
    pub relevant_history: Vec<DialogueTurn>,
    pub lore_entries: Vec<LoreEntry>,
}
