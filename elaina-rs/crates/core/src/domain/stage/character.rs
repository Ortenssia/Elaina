//! Unified character, voice binding, Lorebook entry, and Memory Firewall scope models.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::codex::{LorebookPosition, PromptRole, RegexScript, TavernHelperScript};
use super::persona_analyzer::TheaterPersonaAnalyzerConfig;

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

/// SillyTavern secondary-key boolean logic when `selective == true`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LorebookSelectiveLogic {
    /// Primary hit AND at least one secondary key hits (ST code `0`).
    #[default]
    AndAny,
    /// Primary hit AND NOT all secondary keys hit (ST code `1`).
    NotAll,
    /// Primary hit AND zero secondary keys hit (ST code `2`).
    NotAny,
    /// Primary hit AND every secondary key hits (ST code `3`).
    AndAll,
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
    #[serde(default)]
    pub selective_logic: LorebookSelectiveLogic,
    /// If true, this entry cannot be triggered by recursion from other entries (ST `excludeRecursion`).
    #[serde(default)]
    pub exclude_recursion: bool,
    /// Keep entry active for N subsequent turns after activation (ST `sticky`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sticky: Option<usize>,
    /// Prevent re-triggering for N turns after activation / sticky expiry (ST `cooldown`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cooldown: Option<usize>,
    /// Prevent triggering until branch turn count reaches at least `delay` (ST `delay`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay: Option<usize>,
    /// Gate activation on `probability` percentage (ST `useProbability`).
    #[serde(default)]
    pub use_probability: bool,
    /// Activation probability 0..=100 when `use_probability` is enabled (ST `probability`).
    #[serde(default = "default_lore_probability")]
    pub probability: u8,
    /// Mutual-exclusion inclusion group name; at most one entry per group activates (ST `group`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    /// Relative weight within `group` (ST `groupWeight`, default 100).
    #[serde(default = "default_lore_group_weight")]
    pub group_weight: u32,
    /// Optional named outlet target when `position == LorebookPosition::Outlet` (ST `outletName`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outlet_name: Option<String>,
    /// Delay triggering until recursion level N (ST `delayUntilRecursion`: bool `true` -> `Some(1)` or number `N`).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_delay_until_recursion"
    )]
    pub delay_until_recursion: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extensions: Option<serde_json::Value>,
}

fn deserialize_delay_until_recursion<'de, D>(deserializer: D) -> Result<Option<u32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(match val {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::Bool(true)) => Some(1),
        Some(serde_json::Value::Bool(false)) => None,
        Some(serde_json::Value::Number(n)) => n
            .as_u64()
            .and_then(|v| (v > 0).then(|| v.min(u32::MAX as u64) as u32)),
        Some(serde_json::Value::String(s)) => {
            let t = s.trim();
            if t.eq_ignore_ascii_case("true") {
                Some(1)
            } else if t.eq_ignore_ascii_case("false") || t.is_empty() {
                None
            } else {
                t.parse::<u32>().ok().filter(|&v| v > 0)
            }
        }
        _ => None,
    })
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

fn default_lore_probability() -> u8 {
    100
}

fn default_lore_group_weight() -> u32 {
    100
}

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterCard {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub character_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_update_url: Option<String>,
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
    pub linked_worldbooks: Vec<String>,
    #[serde(default)]
    pub regex_scripts: Vec<RegexScript>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tavern_helper_scripts: Vec<TavernHelperScript>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ruby_analyzer_config: Option<TheaterPersonaAnalyzerConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth_prompt: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extensions: Option<serde_json::Map<String, serde_json::Value>>,
    /// Transient flag deserialized from slim IPC summaries (`isSummary: true`).
    /// Never serialized to disk when false; used to reject slim-card overwrites on save.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_summary: bool,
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
