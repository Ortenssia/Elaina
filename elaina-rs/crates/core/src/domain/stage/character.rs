//! Unified character, voice binding, Lorebook entry, and Memory Firewall scope models.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::codex::{LorebookPosition, PromptRole, RegexScript};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CharacterVisualKind {
    /// Layered PSD / multi-part live companion rig (e.g. Characters/Elaina).
    LayeredRig,
    /// Expression-indexed static portrait sprites (emotion -> image path).
    PortraitSprites,
    /// Single imported character card avatar image.
    CardAvatar,
}

impl Default for CharacterVisualKind {
    fn default() -> Self {
        Self::CardAvatar
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceBinding {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    pub model: String,
    pub language: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ref_audio_path: Option<String>,
}

/// Memory Firewall boundary between Desktop Companion Memora state and RP Theater sessions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryScope {
    /// Isolated to the current theater session; never reads or writes main companion memory.
    Isolated,
    /// Main companion shared memory (reading allowed; writeback still gated by explicit opt-in).
    CompanionShared,
}

impl Default for MemoryScope {
    fn default() -> Self {
        Self::Isolated
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LorebookEntry {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub keys: Vec<String>,
    #[serde(default)]
    pub secondary_keys: Vec<String>,
    pub content: String,
    #[serde(default = "default_lore_priority")]
    pub priority: i32,
    #[serde(default = "default_lore_order")]
    pub order: i32,
    #[serde(default)]
    pub position: LorebookPosition,
    #[serde(default = "default_lore_depth")]
    pub depth: usize,
    #[serde(default)]
    pub role: PromptRole,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub constant: bool,
    #[serde(default)]
    pub selective: bool,
    #[serde(default)]
    pub use_regex: bool,
    #[serde(default)]
    pub recursive: bool,
    #[serde(default)]
    pub prevent_recursion: bool,
    #[serde(default)]
    pub case_sensitive: bool,
    #[serde(default)]
    pub match_whole_words: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scan_depth: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extensions: Option<serde_json::Value>,
}

fn default_lore_priority() -> i32 {
    10
}

fn default_lore_order() -> i32 {
    100
}

fn default_lore_depth() -> usize {
    4
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterCard {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub personality: String,
    #[serde(default)]
    pub scenario: String,
    #[serde(default)]
    pub first_mes: String,
    #[serde(default)]
    pub mes_example: String,
    #[serde(default)]
    pub system_prompt: String,
    #[serde(default)]
    pub creator_notes: String,
    #[serde(default)]
    pub post_history_instructions: String,
    #[serde(default)]
    pub alternate_greetings: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub visual_kind: CharacterVisualKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_path: Option<String>,
    #[serde(default)]
    pub expression_sprites: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_binding: Option<VoiceBinding>,
    #[serde(default)]
    pub memory_scope: MemoryScope,
    #[serde(default)]
    pub lorebook: Vec<LorebookEntry>,
    #[serde(default)]
    pub regex_scripts: Vec<RegexScript>,
}

impl CharacterCard {
    pub fn resolve_expression_sprite(&self, emotion: &str) -> Option<&str> {
        let key = emotion.trim().to_ascii_lowercase();
        self.expression_sprites
            .get(&key)
            .or_else(|| self.expression_sprites.get("neutral"))
            .or_else(|| self.expression_sprites.get("normal"))
            .map(String::as_str)
            .or(self.avatar_path.as_deref())
    }
}
