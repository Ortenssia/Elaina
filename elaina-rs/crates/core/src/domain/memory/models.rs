use std::collections::HashMap;

use crate::infra::database::models::{CharacterState, DialogueTurn, LoreEntry, UserFact};

/// Assembled memory context for injection into the dialogue prompt.
#[derive(Debug, Clone)]
pub struct MemoryContext {
    pub short_term_history: Vec<DialogueTurn>,
    pub user_facts: Vec<UserFact>,
    pub character_states: HashMap<String, CharacterState>,
    pub relevant_history: Vec<DialogueTurn>,
    pub lore_entries: Vec<LoreEntry>,
}
