use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SettingsState {
    pub tab: String,
    pub skins: Vec<SkinInfo>,
    pub current_skin: String,
    pub memory_counts: MemoryCounts,
    pub clear_scopes: ClearScopes,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkinInfo {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MemoryCounts {
    pub dialogue_history: i64,
    pub user_facts: i64,
    pub episodic_milestones: i64,
    pub world_book_custom: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClearScopes {
    pub dialogue_history: bool,
    pub user_facts: bool,
    pub episodic_milestones: bool,
    pub custom_lore: bool,
    pub reset_character_state: bool,
}

impl Default for ClearScopes {
    fn default() -> Self {
        Self {
            dialogue_history: true,
            user_facts: true,
            episodic_milestones: true,
            custom_lore: true,
            reset_character_state: true,
        }
    }
}
