//! Theater data models, session story-tree helpers, split-storage metadata, and turn-flight structs.

use super::*;
use crate::domain::stage::{
    build_mind_journal_summary as build_domain_mind_journal_summary,
    build_resource_ledger_summary as build_domain_resource_ledger_summary,
    sanitize_world_curated_rules, TheaterCardWorldLawsCache, TheaterMindJournal,
    TheaterMindJournalSummary, TheaterResourceLedgerJournal, TheaterResourceLedgerSummary,
    WorldCuratedRule,
};

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}

fn deserialize_capped_card_world_rules<'de, D>(
    deserializer: D,
) -> std::result::Result<BTreeMap<String, Vec<WorldCuratedRule>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = BTreeMap::<String, Vec<WorldCuratedRule>>::deserialize(deserializer)?;
    Ok(raw
        .into_iter()
        .filter_map(|(card_id, rules)| {
            let capped = sanitize_world_curated_rules(rules);
            (!capped.is_empty()).then_some((card_id, capped))
        })
        .collect())
}

pub(crate) const BUILTIN_ELAINA_CARD_ID: &str = "companion.elaina";
pub const PERSONA_CARD_NATIVE_ID: &str = "__card_native__";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterInlineIllustration {
    pub id: String,
    #[serde(default)]
    pub anchor_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_json: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_path: Option<String>,
    #[serde(default = "default_inline_cg_status")]
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn default_inline_cg_status() -> String {
    "planned".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterTurn {
    pub id: String,
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_input: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub user_attachments: Vec<String>,
    #[serde(default)]
    pub beats: Vec<StageBeat>,
    #[serde(default)]
    pub suggested_actions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cg_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cg_prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inline_illustrations: Vec<TheaterInlineIllustration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metrics: Option<TheaterTurnMetrics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stat_data: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_output: Option<String>,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub extra: serde_json::Map<String, Value>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterStoryNode {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_input: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub user_attachments: Vec<String>,
    pub stage_turn: TheaterTurn,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stat_data: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_tables: Option<Vec<TheaterMemoryTable>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variables: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lorebook_state: Option<LorebookTemporalState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_metadata: Option<serde_json::Map<String, Value>>,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub extra: serde_json::Map<String, Value>,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub content_revision: u64,
    pub created_at: String,
}

pub(super) fn default_author_note_depth() -> usize {
    4
}

pub(super) fn default_true() -> bool {
    true
}

pub(super) fn default_keep_recent_status_turns() -> usize {
    2
}

pub(super) fn default_keep_recent_raw_chapters() -> usize {
    6
}

pub(super) fn default_archive_batch_size() -> usize {
    10
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterChronicleEntry {
    pub id: String,
    pub title: String,
    /// `"small"` (batch episode summary) or `"grand"` (consolidated multi-batch arc summary).
    pub tier: String,
    /// Ordered story node IDs along a branch covered by this summary.
    #[serde(default)]
    pub covered_node_ids: Vec<String>,
    #[serde(default)]
    pub start_chapter: usize,
    #[serde(default)]
    pub end_chapter: usize,
    pub content: String,
    #[serde(default = "default_true")]
    pub hide_covered_turns: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub created_at: String,
}

pub(super) fn default_auto_consolidate_threshold() -> usize {
    4
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheaterMemoryTableUpdateMode {
    /// Zero-intrusion background sidecar LLM updates the ledger after each turn (recommended).
    #[default]
    Sidecar,
    /// Main RP LLM emits `<MemoryTableUpdate>` inline at the end of its reply (`@D0` protocol).
    Inline,
    /// Manual editing or manual "AI 梳理" button only.
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterCompactionSettings {
    #[serde(default = "default_true")]
    pub prune_old_status_blocks: bool,
    #[serde(default = "default_keep_recent_status_turns")]
    pub keep_recent_status_turns: usize,
    #[serde(default = "default_keep_recent_raw_chapters")]
    pub keep_recent_raw_chapters: usize,
    #[serde(default = "default_archive_batch_size")]
    pub archive_batch_size: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_model: Option<String>,
    #[serde(default)]
    pub auto_archive_enabled: bool,
    #[serde(default = "default_auto_consolidate_threshold")]
    pub auto_consolidate_threshold: usize,
    #[serde(default = "default_true")]
    pub history_rag_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_summary_prompt: Option<String>,
}

impl Default for TheaterCompactionSettings {
    fn default() -> Self {
        Self {
            prune_old_status_blocks: true,
            keep_recent_status_turns: default_keep_recent_status_turns(),
            keep_recent_raw_chapters: default_keep_recent_raw_chapters(),
            archive_batch_size: default_archive_batch_size(),
            summary_provider: None,
            summary_model: None,
            auto_archive_enabled: false,
            auto_consolidate_threshold: default_auto_consolidate_threshold(),
            history_rag_enabled: true,
            custom_summary_prompt: None,
        }
    }
}

pub(super) fn default_prompt_template() -> String {
    "natural_prose".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterDrawingConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<String>,
    #[serde(default)]
    pub style_prefix: String,
    #[serde(default = "default_prompt_template")]
    pub prompt_template: String,
    #[serde(default)]
    pub custom_distill_prompt: String,
    #[serde(default)]
    pub negative_prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comfy_workflow_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chatu8_preset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chatu8_image_count: Option<u32>,
    #[serde(default = "default_true")]
    pub distill_prompt_with_llm: bool,
    #[serde(default = "default_true")]
    pub use_card_reference: bool,
    #[serde(default = "default_true")]
    pub use_visual_continuity: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub visual_dna_map: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distill_provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distill_model: Option<String>,
    #[serde(default)]
    pub auto_backdrop: bool,
    #[serde(default)]
    pub auto_cg: bool,
}

impl Default for TheaterDrawingConfig {
    fn default() -> Self {
        Self {
            provider: None,
            model: None,
            size: Some("1536x1024".into()),
            quality: Some("auto".into()),
            style_prefix: String::new(),
            prompt_template: default_prompt_template(),
            custom_distill_prompt: String::new(),
            negative_prompt: String::new(),
            comfy_workflow_id: None,
            chatu8_preset_id: None,
            chatu8_image_count: Some(3),
            distill_prompt_with_llm: true,
            use_card_reference: true,
            use_visual_continuity: true,
            visual_dna_map: BTreeMap::new(),
            distill_provider: None,
            distill_model: None,
            auto_backdrop: false,
            auto_cg: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct TheaterGenerateCgOptions {
    pub prompt: Option<String>,
    pub negative_prompt: Option<String>,
    pub force: bool,
    pub size: Option<String>,
    pub quality: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub comfy_workflow_id: Option<String>,
    pub use_card_reference: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterSession {
    pub id: String,
    pub title: String,
    pub card_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub greeting_index: Option<usize>,
    pub memory_scope: MemoryScope,
    #[serde(default)]
    pub flowback_opt_in: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_scene_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_lighting: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_bgm_mood: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_background_path: Option<String>,
    #[serde(default)]
    pub turns: Vec<TheaterTurn>,
    #[serde(default)]
    pub story_nodes: Vec<TheaterStoryNode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_leaf_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_name_override: Option<String>,
    #[serde(default)]
    pub author_note: String,
    #[serde(default = "default_author_note_depth")]
    pub author_note_depth: usize,
    #[serde(default)]
    pub author_note_role: PromptRole,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scene_constraints: Vec<String>,
    #[serde(default)]
    pub story_summary: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub branch_summaries: BTreeMap<String, String>,
    #[serde(default)]
    pub chronicles: Vec<TheaterChronicleEntry>,
    #[serde(default)]
    pub memory_tables: Vec<TheaterMemoryTable>,
    #[serde(default)]
    pub memory_table_enabled: bool,
    #[serde(default = "default_true")]
    pub memory_table_auto_extract: bool,
    #[serde(default)]
    pub memory_table_update_mode: TheaterMemoryTableUpdateMode,
    #[serde(default)]
    pub compaction: TheaterCompactionSettings,
    #[serde(default = "default_true")]
    pub stream_output: bool,
    #[serde(default)]
    pub drawing: TheaterDrawingConfig,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_override: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_override: Option<String>,
    #[serde(default)]
    pub worldbook_ids: Vec<String>,
    #[serde(default)]
    pub variables: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub chat_metadata: serde_json::Map<String, Value>,
    #[serde(default)]
    pub hidden_turn_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_window_anchor_node_id: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub branch_history_window_anchors: BTreeMap<String, String>,
    #[serde(default)]
    pub persona_analyzer_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona_analyzer_config: Option<TheaterPersonaAnalyzerConfig>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub branch_persona_dossiers: BTreeMap<String, TheaterBranchPersonaState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mind_journal: Option<TheaterMindJournal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource_ledger: Option<TheaterResourceLedgerJournal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub universal_status_config: Option<TheaterUniversalStatusConfig>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub branch_universal_states: BTreeMap<String, TheaterUniversalWorldState>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub world_inference_enabled: bool,
    #[serde(default)]
    pub play_mode: TheaterPlayMode,
    #[serde(default)]
    pub budget_tier: TheaterBudgetTier,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guest_card_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub speaker_voice_map: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prompt_injections: Vec<crate::service::performance::slash_engine::SlashPromptInjection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_prompt_trace: Option<PromptAssemblyTrace>,
    pub updated_at: String,
}

/// Zero-copy persistence view of `TheaterTurn` inside a `TheaterStoryNode` that omits
/// `stat_data` because `TheaterStoryNode.stat_data` is the single persisted source of truth.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TheaterTurnDiskRef<'a> {
    pub id: &'a str,
    pub role: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_input: Option<&'a str>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub user_attachments: &'a [String],
    pub beats: &'a [StageBeat],
    pub suggested_actions: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_path: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cg_path: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cg_prompt: Option<&'a str>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub inline_illustrations: &'a [TheaterInlineIllustration],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking_text: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metrics: Option<&'a TheaterTurnMetrics>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_output: Option<&'a str>,
    #[serde(skip_serializing_if = "serde_json::Map::is_empty")]
    pub extra: &'a serde_json::Map<String, Value>,
    pub created_at: &'a str,
}

impl<'a> TheaterTurnDiskRef<'a> {
    fn from_turn_without_stat_data(t: &'a TheaterTurn) -> Self {
        Self {
            id: &t.id,
            role: &t.role,
            user_input: t.user_input.as_deref(),
            user_attachments: &t.user_attachments,
            beats: &t.beats,
            suggested_actions: &t.suggested_actions,
            background_path: t.background_path.as_deref(),
            cg_path: t.cg_path.as_deref(),
            cg_prompt: t.cg_prompt.as_deref(),
            inline_illustrations: &t.inline_illustrations,
            thinking_text: t.thinking_text.as_deref(),
            metrics: t.metrics.as_ref(),
            raw_output: t.raw_output.as_deref(),
            extra: &t.extra,
            created_at: &t.created_at,
        }
    }
}

/// Zero-copy persistence view of `TheaterStoryNode` that persists `stat_data` strictly once on
/// the node itself (never duplicated inside `stage_turn.stat_data`).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TheaterStoryNodeDiskRef<'a> {
    pub id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_input: Option<&'a str>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub user_attachments: &'a [String],
    pub stage_turn: TheaterTurnDiskRef<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stat_data: Option<&'a Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_tables: Option<&'a [TheaterMemoryTable]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variables: Option<&'a BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lorebook_state: Option<&'a LorebookTemporalState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat_metadata: Option<&'a serde_json::Map<String, Value>>,
    #[serde(skip_serializing_if = "serde_json::Map::is_empty")]
    pub extra: &'a serde_json::Map<String, Value>,
    #[serde(skip_serializing_if = "is_zero_u64")]
    pub content_revision: u64,
    pub created_at: &'a str,
}

impl<'a> TheaterStoryNodeDiskRef<'a> {
    fn from_node(n: &'a TheaterStoryNode) -> Self {
        Self {
            id: &n.id,
            parent_id: n.parent_id.as_deref(),
            user_input: n.user_input.as_deref(),
            user_attachments: &n.user_attachments,
            stage_turn: TheaterTurnDiskRef::from_turn_without_stat_data(&n.stage_turn),
            stat_data: n.stat_data.as_ref().or(n.stage_turn.stat_data.as_ref()),
            memory_tables: n.memory_tables.as_deref(),
            variables: n.variables.as_ref(),
            lorebook_state: n.lorebook_state.as_ref(),
            chat_metadata: n.chat_metadata.as_ref(),
            extra: &n.extra,
            content_revision: n.content_revision,
            created_at: &n.created_at,
        }
    }
}

/// Zero-copy persistence view of `TheaterSession` that omits derived `turns` (when
/// `story_nodes` is non-empty), deduplicates `stage_turn.stat_data` under `story_nodes`, and
/// omits transient in-memory `last_prompt_trace` so session files on disk shrink by ~45-50%
/// while staying 100% backward compatible on load.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TheaterSessionDiskRef<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub card_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub greeting_index: Option<usize>,
    pub memory_scope: MemoryScope,
    pub flowback_opt_in: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_scene_tag: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_lighting: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_bgm_mood: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_background_path: Option<&'a str>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub turns: &'a [TheaterTurn],
    pub story_nodes: Vec<TheaterStoryNodeDiskRef<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_leaf_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persona_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_name_override: Option<&'a str>,
    pub author_note: &'a str,
    pub author_note_depth: usize,
    pub author_note_role: PromptRole,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub scene_constraints: &'a [String],
    pub story_summary: &'a str,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub branch_summaries: &'a BTreeMap<String, String>,
    pub chronicles: &'a [TheaterChronicleEntry],
    pub memory_tables: &'a [TheaterMemoryTable],
    pub memory_table_enabled: bool,
    pub memory_table_auto_extract: bool,
    pub memory_table_update_mode: TheaterMemoryTableUpdateMode,
    pub compaction: &'a TheaterCompactionSettings,
    pub stream_output: bool,
    pub drawing: &'a TheaterDrawingConfig,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_override: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_override: Option<&'a str>,
    pub worldbook_ids: &'a [String],
    pub variables: &'a BTreeMap<String, String>,
    #[serde(skip_serializing_if = "serde_json::Map::is_empty")]
    pub chat_metadata: &'a serde_json::Map<String, Value>,
    pub hidden_turn_ids: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history_window_anchor_node_id: Option<&'a str>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub branch_history_window_anchors: &'a BTreeMap<String, String>,
    pub persona_analyzer_enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persona_analyzer_config: Option<&'a TheaterPersonaAnalyzerConfig>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub branch_persona_dossiers: &'a BTreeMap<String, TheaterBranchPersonaState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mind_journal: Option<&'a TheaterMindJournal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resource_ledger: Option<&'a TheaterResourceLedgerJournal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub universal_status_config: Option<&'a TheaterUniversalStatusConfig>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub branch_universal_states: &'a BTreeMap<String, TheaterUniversalWorldState>,
    #[serde(skip_serializing_if = "is_false")]
    pub world_inference_enabled: bool,
    pub play_mode: TheaterPlayMode,
    pub budget_tier: TheaterBudgetTier,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub guest_card_ids: &'a [String],
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub speaker_voice_map: &'a BTreeMap<String, String>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub prompt_injections: &'a [crate::service::performance::slash_engine::SlashPromptInjection],
    pub updated_at: &'a str,
}

impl<'a> TheaterSessionDiskRef<'a> {
    pub(super) fn from_session(s: &'a TheaterSession) -> Self {
        Self {
            id: &s.id,
            title: &s.title,
            card_id: &s.card_id,
            greeting_index: s.greeting_index,
            memory_scope: s.memory_scope,
            flowback_opt_in: s.flowback_opt_in,
            current_scene_tag: s.current_scene_tag.as_deref(),
            current_lighting: s.current_lighting.as_deref(),
            current_bgm_mood: s.current_bgm_mood.as_deref(),
            current_background_path: s.current_background_path.as_deref(),
            // Omit derived `turns` on disk whenever `story_nodes` is present; keep for legacy
            // sessions that only have `turns`.
            turns: if s.story_nodes.is_empty() {
                &s.turns
            } else {
                &[]
            },
            story_nodes: s
                .story_nodes
                .iter()
                .map(TheaterStoryNodeDiskRef::from_node)
                .collect(),
            active_leaf_id: s.active_leaf_id.as_deref(),
            preset_id: s.preset_id.as_deref(),
            persona_id: s.persona_id.as_deref(),
            user_name_override: s.user_name_override.as_deref(),
            author_note: &s.author_note,
            author_note_depth: s.author_note_depth,
            author_note_role: s.author_note_role,
            scene_constraints: &s.scene_constraints,
            story_summary: &s.story_summary,
            branch_summaries: &s.branch_summaries,
            chronicles: &s.chronicles,
            memory_tables: &s.memory_tables,
            memory_table_enabled: s.memory_table_enabled,
            memory_table_auto_extract: s.memory_table_auto_extract,
            memory_table_update_mode: s.memory_table_update_mode,
            compaction: &s.compaction,
            stream_output: s.stream_output,
            drawing: &s.drawing,
            provider_override: s.provider_override.as_deref(),
            model_override: s.model_override.as_deref(),
            worldbook_ids: &s.worldbook_ids,
            variables: &s.variables,
            chat_metadata: &s.chat_metadata,
            hidden_turn_ids: &s.hidden_turn_ids,
            history_window_anchor_node_id: s.history_window_anchor_node_id.as_deref(),
            branch_history_window_anchors: &s.branch_history_window_anchors,
            persona_analyzer_enabled: s.persona_analyzer_enabled,
            persona_analyzer_config: s.persona_analyzer_config.as_ref(),
            branch_persona_dossiers: &s.branch_persona_dossiers,
            mind_journal: s.mind_journal.as_ref(),
            resource_ledger: s.resource_ledger.as_ref(),
            universal_status_config: s.universal_status_config.as_ref(),
            branch_universal_states: &s.branch_universal_states,
            world_inference_enabled: s.world_inference_enabled,
            play_mode: s.play_mode,
            budget_tier: s.budget_tier,
            guest_card_ids: &s.guest_card_ids,
            speaker_voice_map: &s.speaker_voice_map,
            prompt_injections: &s.prompt_injections,
            updated_at: &s.updated_at,
        }
    }
}

const IPC_OMITTED_BACKEND_ONLY_KEY: &str = "catgod_oracle";

/// Zero-clone IPC view of a metadata/extra map that omits backend-only `catgod_oracle`
/// blobs on wire transport while leaving in-memory `TheaterSession` and disk JSON untouched.
#[derive(Debug)]
pub(super) struct FilteredIpcMapRef<'a>(&'a serde_json::Map<String, Value>);

impl<'a> FilteredIpcMapRef<'a> {
    fn is_empty_after_filter(&self) -> bool {
        self.0.keys().all(|k| k == IPC_OMITTED_BACKEND_ONLY_KEY)
    }
}

impl<'a> Serialize for FilteredIpcMapRef<'a> {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let len = self
            .0
            .keys()
            .filter(|k| k.as_str() != IPC_OMITTED_BACKEND_ONLY_KEY)
            .count();
        let mut map = serializer.serialize_map(Some(len))?;
        for (k, v) in self.0 {
            if k != IPC_OMITTED_BACKEND_ONLY_KEY {
                map.serialize_entry(k, v)?;
            }
        }
        map.end()
    }
}

/// Zero-copy IPC view of `TheaterTurn` inside a `TheaterStoryNode` that omits duplicated
/// `stat_data` and backend-only `catgod_oracle` entries from `extra`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TheaterTurnIpcRef<'a> {
    pub id: &'a str,
    pub role: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_input: Option<&'a str>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub user_attachments: &'a [String],
    pub beats: &'a [StageBeat],
    pub suggested_actions: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_path: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cg_path: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cg_prompt: Option<&'a str>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub inline_illustrations: &'a [TheaterInlineIllustration],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking_text: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metrics: Option<&'a TheaterTurnMetrics>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_output: Option<&'a str>,
    #[serde(skip_serializing_if = "FilteredIpcMapRef::is_empty_after_filter")]
    pub extra: FilteredIpcMapRef<'a>,
    pub created_at: &'a str,
}

impl<'a> TheaterTurnIpcRef<'a> {
    fn from_turn_without_stat_data(t: &'a TheaterTurn) -> Self {
        Self {
            id: &t.id,
            role: &t.role,
            user_input: t.user_input.as_deref(),
            user_attachments: &t.user_attachments,
            beats: &t.beats,
            suggested_actions: &t.suggested_actions,
            background_path: t.background_path.as_deref(),
            cg_path: t.cg_path.as_deref(),
            cg_prompt: t.cg_prompt.as_deref(),
            inline_illustrations: &t.inline_illustrations,
            thinking_text: t.thinking_text.as_deref(),
            metrics: t.metrics.as_ref(),
            raw_output: t.raw_output.as_deref(),
            extra: FilteredIpcMapRef(&t.extra),
            created_at: &t.created_at,
        }
    }
}

/// Zero-copy IPC view of `TheaterStoryNode` that deduplicates `stage_turn.stat_data` onto
/// `node.stat_data` and omits backend-only `catgod_oracle` entries from `chatMetadata` and
/// `extra` on transport only (in-memory `TheaterSession` and disk JSON remain intact).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TheaterStoryNodeIpcRef<'a> {
    pub id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_input: Option<&'a str>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub user_attachments: &'a [String],
    pub stage_turn: TheaterTurnIpcRef<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stat_data: Option<&'a Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_tables: Option<&'a [TheaterMemoryTable]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variables: Option<&'a BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lorebook_state: Option<&'a LorebookTemporalState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat_metadata: Option<FilteredIpcMapRef<'a>>,
    #[serde(skip_serializing_if = "FilteredIpcMapRef::is_empty_after_filter")]
    pub extra: FilteredIpcMapRef<'a>,
    #[serde(skip_serializing_if = "is_zero_u64")]
    pub content_revision: u64,
    pub created_at: &'a str,
}

impl<'a> TheaterStoryNodeIpcRef<'a> {
    fn from_node(n: &'a TheaterStoryNode) -> Self {
        Self {
            id: &n.id,
            parent_id: n.parent_id.as_deref(),
            user_input: n.user_input.as_deref(),
            user_attachments: &n.user_attachments,
            stage_turn: TheaterTurnIpcRef::from_turn_without_stat_data(&n.stage_turn),
            stat_data: n.stat_data.as_ref().or(n.stage_turn.stat_data.as_ref()),
            memory_tables: n.memory_tables.as_deref(),
            variables: n.variables.as_ref(),
            lorebook_state: n.lorebook_state.as_ref(),
            chat_metadata: n
                .chat_metadata
                .as_ref()
                .map(FilteredIpcMapRef)
                .filter(|m| !m.is_empty_after_filter()),
            extra: FilteredIpcMapRef(&n.extra),
            content_revision: n.content_revision,
            created_at: &n.created_at,
        }
    }
}

/// Zero-clone IPC view of `TheaterSession` that omits derived `turns` whenever
/// `story_nodes` is non-empty (emitting `"turns": []` + `"turnsDerivedFromStoryNodes": true`),
/// deduplicates `stage_turn.stat_data` onto `node.stat_data`, and omits backend-only
/// `catgod_oracle` metadata on IPC transport only without mutating in-memory `TheaterSession`
/// or disk JSON. Legacy tree-less sessions (`story_nodes.is_empty()`) emit `turns` verbatim
/// with `"turnsDerivedFromStoryNodes": false`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TheaterSessionIpcRef<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub card_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub greeting_index: Option<usize>,
    pub memory_scope: MemoryScope,
    pub flowback_opt_in: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_scene_tag: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_lighting: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_bgm_mood: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_background_path: Option<&'a str>,
    pub turns: &'a [TheaterTurn],
    pub turns_derived_from_story_nodes: bool,
    pub story_nodes: Vec<TheaterStoryNodeIpcRef<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_leaf_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persona_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_name_override: Option<&'a str>,
    pub author_note: &'a str,
    pub author_note_depth: usize,
    pub author_note_role: PromptRole,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub scene_constraints: &'a [String],
    pub story_summary: &'a str,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub branch_summaries: &'a BTreeMap<String, String>,
    pub chronicles: &'a [TheaterChronicleEntry],
    pub memory_tables: &'a [TheaterMemoryTable],
    pub memory_table_enabled: bool,
    pub memory_table_auto_extract: bool,
    pub memory_table_update_mode: TheaterMemoryTableUpdateMode,
    pub compaction: &'a TheaterCompactionSettings,
    pub stream_output: bool,
    pub drawing: &'a TheaterDrawingConfig,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_override: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_override: Option<&'a str>,
    pub worldbook_ids: &'a [String],
    pub variables: &'a BTreeMap<String, String>,
    #[serde(skip_serializing_if = "FilteredIpcMapRef::is_empty_after_filter")]
    pub chat_metadata: FilteredIpcMapRef<'a>,
    pub hidden_turn_ids: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history_window_anchor_node_id: Option<&'a str>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub branch_history_window_anchors: &'a BTreeMap<String, String>,
    pub persona_analyzer_enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persona_analyzer_config: Option<&'a TheaterPersonaAnalyzerConfig>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub branch_persona_dossiers: &'a BTreeMap<String, TheaterBranchPersonaState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mind_journal_summary: Option<TheaterMindJournalSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resource_ledger_summary: Option<TheaterResourceLedgerSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub universal_status_config: Option<&'a TheaterUniversalStatusConfig>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub branch_universal_states: &'a BTreeMap<String, TheaterUniversalWorldState>,
    #[serde(skip_serializing_if = "is_false")]
    pub world_inference_enabled: bool,
    pub play_mode: TheaterPlayMode,
    pub budget_tier: TheaterBudgetTier,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub guest_card_ids: &'a [String],
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub speaker_voice_map: &'a BTreeMap<String, String>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub prompt_injections: &'a [crate::service::performance::slash_engine::SlashPromptInjection],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_prompt_trace: Option<&'a PromptAssemblyTrace>,
    pub updated_at: &'a str,
}

impl<'a> TheaterSessionIpcRef<'a> {
    pub(super) fn from_session(s: &'a TheaterSession) -> Self {
        let turns_derived = !s.story_nodes.is_empty();
        Self {
            id: &s.id,
            title: &s.title,
            card_id: &s.card_id,
            greeting_index: s.greeting_index,
            memory_scope: s.memory_scope,
            flowback_opt_in: s.flowback_opt_in,
            current_scene_tag: s.current_scene_tag.as_deref(),
            current_lighting: s.current_lighting.as_deref(),
            current_bgm_mood: s.current_bgm_mood.as_deref(),
            current_background_path: s.current_background_path.as_deref(),
            turns: if turns_derived { &[] } else { &s.turns },
            turns_derived_from_story_nodes: turns_derived,
            story_nodes: s
                .story_nodes
                .iter()
                .map(TheaterStoryNodeIpcRef::from_node)
                .collect(),
            active_leaf_id: s.active_leaf_id.as_deref(),
            preset_id: s.preset_id.as_deref(),
            persona_id: s.persona_id.as_deref(),
            user_name_override: s.user_name_override.as_deref(),
            author_note: &s.author_note,
            author_note_depth: s.author_note_depth,
            author_note_role: s.author_note_role,
            scene_constraints: &s.scene_constraints,
            story_summary: &s.story_summary,
            branch_summaries: &s.branch_summaries,
            chronicles: &s.chronicles,
            memory_tables: &s.memory_tables,
            memory_table_enabled: s.memory_table_enabled,
            memory_table_auto_extract: s.memory_table_auto_extract,
            memory_table_update_mode: s.memory_table_update_mode,
            compaction: &s.compaction,
            stream_output: s.stream_output,
            drawing: &s.drawing,
            provider_override: s.provider_override.as_deref(),
            model_override: s.model_override.as_deref(),
            worldbook_ids: &s.worldbook_ids,
            variables: &s.variables,
            chat_metadata: FilteredIpcMapRef(&s.chat_metadata),
            hidden_turn_ids: &s.hidden_turn_ids,
            history_window_anchor_node_id: s.history_window_anchor_node_id.as_deref(),
            branch_history_window_anchors: &s.branch_history_window_anchors,
            persona_analyzer_enabled: s.persona_analyzer_enabled,
            persona_analyzer_config: s.persona_analyzer_config.as_ref(),
            branch_persona_dossiers: &s.branch_persona_dossiers,
            mind_journal_summary: s.build_mind_journal_summary(),
            resource_ledger_summary: s.build_resource_ledger_summary(),
            universal_status_config: s.universal_status_config.as_ref(),
            branch_universal_states: &s.branch_universal_states,
            world_inference_enabled: s.world_inference_enabled,
            play_mode: s.play_mode,
            budget_tier: s.budget_tier,
            guest_card_ids: &s.guest_card_ids,
            speaker_voice_map: &s.speaker_voice_map,
            prompt_injections: &s.prompt_injections,
            last_prompt_trace: s.last_prompt_trace.as_ref(),
            updated_at: &s.updated_at,
        }
    }
}

const IPC_BLOB_MIN_BYTES: usize = 512;
const IPC_BLOB_REF_KEY: &str = "$elainaBlobRef";
const IPC_DEDUP_BLOBS_KEY: &str = "ipcDedupBlobs";

struct JsonHashLenWriter {
    hash: u64,
    len: usize,
}

impl JsonHashLenWriter {
    fn new() -> Self {
        Self {
            hash: 0xcbf29ce484222325u64,
            len: 0,
        }
    }
}

impl std::io::Write for JsonHashLenWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        for &b in buf {
            self.hash ^= b as u64;
            self.hash = self.hash.wrapping_mul(0x100000001b3u64);
        }
        self.len += buf.len();
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn is_ipc_blob_ref_object(val: &Value) -> bool {
    val.as_object()
        .is_some_and(|m| m.len() == 1 && m.contains_key(IPC_BLOB_REF_KEY))
}

fn ipc_blob_fingerprint(val: &Value) -> Option<(u64, usize)> {
    match val {
        Value::Null | Value::Bool(_) | Value::Number(_) => return None,
        Value::String(s) if s.len() < IPC_BLOB_MIN_BYTES => return None,
        Value::Object(m) if m.len() == 1 && m.contains_key(IPC_BLOB_REF_KEY) => return None,
        _ => {}
    }
    let mut w = JsonHashLenWriter::new();
    if serde_json::to_writer(&mut w, val).is_err() || w.len < IPC_BLOB_MIN_BYTES {
        return None;
    }
    Some((w.hash, w.len))
}

#[derive(Clone, Copy)]
enum IpcMetaSlot {
    RootChatMeta,
    NodeChatMeta(usize),
    NodeExtra(usize),
}

fn for_each_session_ipc_metadata_slot<'a>(
    root: &'a Value,
    mut f: impl FnMut(IpcMetaSlot, &'a serde_json::Map<String, Value>),
) {
    if let Some(cm) = root.get("chatMetadata").and_then(Value::as_object) {
        f(IpcMetaSlot::RootChatMeta, cm);
    }
    if let Some(nodes) = root.get("storyNodes").and_then(Value::as_array) {
        for (idx, node) in nodes.iter().enumerate() {
            if let Some(cm) = node.get("chatMetadata").and_then(Value::as_object) {
                f(IpcMetaSlot::NodeChatMeta(idx), cm);
            }
            if let Some(ex) = node.get("extra").and_then(Value::as_object) {
                f(IpcMetaSlot::NodeExtra(idx), ex);
            }
        }
    }
}

fn get_session_ipc_metadata_slot_mut<'a>(
    root: &'a mut Value,
    slot: IpcMetaSlot,
) -> Option<&'a mut serde_json::Map<String, Value>> {
    let root_obj = root.as_object_mut()?;
    match slot {
        IpcMetaSlot::RootChatMeta => root_obj
            .get_mut("chatMetadata")
            .and_then(Value::as_object_mut),
        IpcMetaSlot::NodeChatMeta(idx) => root_obj
            .get_mut("storyNodes")
            .and_then(Value::as_array_mut)?
            .get_mut(idx)?
            .as_object_mut()?
            .get_mut("chatMetadata")
            .and_then(Value::as_object_mut),
        IpcMetaSlot::NodeExtra(idx) => root_obj
            .get_mut("storyNodes")
            .and_then(Value::as_array_mut)?
            .get_mut(idx)?
            .as_object_mut()?
            .get_mut("extra")
            .and_then(Value::as_object_mut),
    }
}

/// Transport-layer-only deduplication for repeated large JSON blobs (`>= 512` bytes, occurring
/// `>= 2` times) across `session.chatMetadata`, `storyNodes[*].chatMetadata`, and
/// `storyNodes[*].extra` (both top-level keys such as `catgod_oracle` and 1-level nested object
/// fields such as `catgod_oracle.ledger` or `extra.catgod_oracle.activePostHistBlocks`).
///
/// Never alters on-disk JSON or in-memory `TheaterSession`; frontend `hydrateDerivedSessionTurns`
/// transparently restores all `{ "$elainaBlobRef": "bN" }` markers before deriving turns.
fn dedup_session_ipc_blobs(root: &mut Value) {
    let has_nodes = root
        .get("storyNodes")
        .and_then(Value::as_array)
        .is_some_and(|n| !n.is_empty());
    if !has_nodes {
        return;
    }

    let mut blobs = serde_json::Map::new();
    let mut pass1_registered: std::collections::HashMap<(u64, usize), Vec<(String, Value)>> =
        std::collections::HashMap::new();
    let mut next_blob_idx = 0usize;

    // Pass 1: Top-level keys of `chatMetadata` and `extra`.
    // Records exact `(slot, key)` locations during counting so replacement never re-hashes.
    let pass1_replacements: Vec<(IpcMetaSlot, String, String)> = {
        let mut counts: std::collections::HashMap<
            (u64, usize),
            Vec<(&Value, Vec<(IpcMetaSlot, String)>, usize)>,
        > = std::collections::HashMap::new();
        let mut seq = 0usize;
        for_each_session_ipc_metadata_slot(root, |slot, map| {
            for (k, val) in map {
                let Some(fp) = ipc_blob_fingerprint(val) else {
                    continue;
                };
                let entry = counts.entry(fp).or_default();
                if let Some(existing) = entry.iter_mut().find(|(sample, _, _)| *sample == val) {
                    existing.1.push((slot, k.clone()));
                } else {
                    entry.push((val, vec![(slot, k.clone())], seq));
                    seq += 1;
                }
            }
        });

        let mut repeated: Vec<(usize, (u64, usize), Value, Vec<(IpcMetaSlot, String)>)> =
            Vec::new();
        for (fp, list) in counts {
            for (sample, locs, first_seq) in list {
                if locs.len() >= 2 {
                    repeated.push((first_seq, fp, sample.clone(), locs));
                }
            }
        }
        repeated.sort_by_key(|(first_seq, _, _, _)| *first_seq);
        let mut replacements = Vec::new();
        for (_, fp, val, locs) in repeated {
            let blob_id = format!("b{next_blob_idx}");
            next_blob_idx += 1;
            blobs.insert(blob_id.clone(), val.clone());
            pass1_registered
                .entry(fp)
                .or_default()
                .push((blob_id.clone(), val));
            for (slot, key) in locs {
                replacements.push((slot, key, blob_id.clone()));
            }
        }
        replacements
    };

    for (slot, key, blob_id) in pass1_replacements {
        if let Some(map) = get_session_ipc_metadata_slot_mut(root, slot) {
            if let Some(val) = map.get_mut(&key) {
                *val = json!({ IPC_BLOB_REF_KEY: blob_id });
            }
        }
    }

    // Pass 2: 1-level nested object fields (e.g. `catgod_oracle.ledger` or
    // `extra.catgod_oracle.{activeD0Chunks,activePostHistBlocks,activeRuleContents}`) inside any
    // parent object that wasn't already deduplicated as a whole in Pass 1.
    let pass2_replacements: Vec<(IpcMetaSlot, String, String, String)> = {
        let mut counts: std::collections::HashMap<
            (u64, usize),
            Vec<(&Value, Vec<(IpcMetaSlot, String, String)>, usize)>,
        > = std::collections::HashMap::new();
        let mut replacements = Vec::new();
        let mut seq = 0usize;
        for_each_session_ipc_metadata_slot(root, |slot, map| {
            for (parent_key, val) in map {
                if is_ipc_blob_ref_object(val) {
                    continue;
                }
                let Some(sub_map) = val.as_object() else {
                    continue;
                };
                for (sub_key, sub_val) in sub_map {
                    let Some(fp) = ipc_blob_fingerprint(sub_val) else {
                        continue;
                    };
                    if let Some(existing_blobs) = pass1_registered.get(&fp) {
                        if let Some((blob_id, _)) =
                            existing_blobs.iter().find(|(_, sample)| sample == sub_val)
                        {
                            replacements.push((
                                slot,
                                parent_key.clone(),
                                sub_key.clone(),
                                blob_id.clone(),
                            ));
                            continue;
                        }
                    }
                    let entry = counts.entry(fp).or_default();
                    if let Some(existing) =
                        entry.iter_mut().find(|(sample, _, _)| *sample == sub_val)
                    {
                        existing
                            .1
                            .push((slot, parent_key.clone(), sub_key.clone()));
                    } else {
                        entry.push((
                            sub_val,
                            vec![(slot, parent_key.clone(), sub_key.clone())],
                            seq,
                        ));
                        seq += 1;
                    }
                }
            }
        });

        let mut repeated: Vec<(usize, Value, Vec<(IpcMetaSlot, String, String)>)> = Vec::new();
        for list in counts.into_values() {
            for (sample, locs, first_seq) in list {
                if locs.len() >= 2 {
                    repeated.push((first_seq, sample.clone(), locs));
                }
            }
        }
        repeated.sort_by_key(|(first_seq, _, _)| *first_seq);
        for (_, val, locs) in repeated {
            let blob_id = format!("b{next_blob_idx}");
            next_blob_idx += 1;
            blobs.insert(blob_id.clone(), val);
            for (slot, parent_key, sub_key) in locs {
                replacements.push((slot, parent_key, sub_key, blob_id.clone()));
            }
        }
        replacements
    };

    for (slot, parent_key, sub_key, blob_id) in pass2_replacements {
        if let Some(map) = get_session_ipc_metadata_slot_mut(root, slot) {
            if let Some(sub_map) = map.get_mut(&parent_key).and_then(Value::as_object_mut) {
                if let Some(sub_val) = sub_map.get_mut(&sub_key) {
                    *sub_val = json!({ IPC_BLOB_REF_KEY: blob_id });
                }
            }
        }
    }

    if !blobs.is_empty() {
        if let Some(root_obj) = root.as_object_mut() {
            root_obj.insert(IPC_DEDUP_BLOBS_KEY.into(), Value::Object(blobs));
        }
    }
}

/// Zero-clone IPC serialization of `TheaterSession`: deduplicates derived `turns` when
/// `story_nodes` is non-empty (`"turns": []`, `"turnsDerivedFromStoryNodes": true`) while
/// preserving full `turns` for legacy empty-tree sessions (`"turnsDerivedFromStoryNodes": false`),
/// and shares repeated large transport blobs (`>= 512` bytes) inside `chatMetadata` / `extra` via
/// top-level `ipcDedupBlobs`.
pub fn serialize_session_for_ipc(session: &TheaterSession) -> Result<Value> {
    let mut val =
        serde_json::to_value(TheaterSessionIpcRef::from_session(session)).map_err(AppError::from)?;
    dedup_session_ipc_blobs(&mut val);
    Ok(val)
}

/// Serialize a `TheaterPreset` for IPC, either as a lightweight catalog summary (`slim == true`)
/// omitting heavy `prompts`, `regexScripts`, `tavernHelperScripts`, and `spreset` blobs, or as
/// the full preset payload (`slim == false`) annotated with accurate item counts.
pub fn serialize_preset_for_ipc(preset: &TheaterPreset, slim: bool) -> Value {
    let prompt_count = preset.prompts.len();
    let regex_count = preset.regex_scripts.len();
    let helper_script_count = preset.tavern_helper_scripts.len();
    let has_spreset = preset.spreset.is_some();

    if slim {
        let mut obj = serde_json::Map::new();
        obj.insert("id".into(), json!(preset.id));
        obj.insert("name".into(), json!(preset.name));
        if !preset.version.is_empty() {
            obj.insert("version".into(), json!(preset.version));
        }
        if let Some(ref url) = preset.source_update_url {
            obj.insert("sourceUpdateUrl".into(), json!(url));
        }
        obj.insert("description".into(), json!(preset.description));
        if !preset.scope_tag.is_empty() {
            obj.insert("scopeTag".into(), json!(preset.scope_tag));
        }
        if !preset.tags.is_empty() {
            obj.insert("tags".into(), json!(preset.tags));
        }
        obj.insert("builtin".into(), json!(preset.builtin));
        if let Some(ref caps) = preset.capabilities {
            obj.insert("capabilities".into(), json!(caps));
        }
        obj.insert("outputMode".into(), json!(preset.output_mode));
        obj.insert("roleMerge".into(), json!(preset.role_merge));
        obj.insert("prefillMode".into(), json!(preset.prefill_mode));
        obj.insert("assistantPrefill".into(), json!(""));
        obj.insert("sampling".into(), json!(preset.sampling));
        obj.insert(
            "lorebookMaxEntries".into(),
            json!(preset.lorebook_max_entries),
        );
        obj.insert("lorebookMaxChars".into(), json!(preset.lorebook_max_chars));
        obj.insert(
            "lorebookSemanticThreshold".into(),
            json!(preset.lorebook_semantic_threshold),
        );
        obj.insert(
            "lorebookRecursiveDepth".into(),
            json!(preset.lorebook_recursive_depth),
        );
        obj.insert(
            "lorebookScanDepth".into(),
            json!(preset.lorebook_scan_depth),
        );
        obj.insert("prompts".into(), json!([]));
        obj.insert("regexScripts".into(), json!([]));
        obj.insert("tavernHelperScripts".into(), json!([]));
        obj.insert("spresetEnabled".into(), json!(preset.spreset_enabled));
        obj.insert("updatedAt".into(), json!(preset.updated_at));
        obj.insert("slim".into(), json!(true));
        obj.insert("promptCount".into(), json!(prompt_count));
        obj.insert("regexCount".into(), json!(regex_count));
        obj.insert("helperScriptCount".into(), json!(helper_script_count));
        obj.insert("hasSpreset".into(), json!(has_spreset));
        return Value::Object(obj);
    }

    let mut val = serde_json::to_value(preset).unwrap_or_else(|_| json!({}));
    if let Some(obj) = val.as_object_mut() {
        obj.insert("slim".into(), json!(false));
        obj.insert("promptCount".into(), json!(prompt_count));
        obj.insert("regexCount".into(), json!(regex_count));
        obj.insert("helperScriptCount".into(), json!(helper_script_count));
        obj.insert("hasSpreset".into(), json!(has_spreset));
    }
    val
}

/// Serialize a `Worldbook` for IPC, either as a lightweight catalog summary (`slim == true`)
/// omitting heavy `entries` while preserving all list/filter metadata and `entryCount`, or as
/// the full worldbook payload (`slim == false`).
pub fn serialize_worldbook_for_ipc(wb: &Worldbook, slim: bool) -> Value {
    let entry_count = wb.entries.len();

    if slim {
        let mut obj = serde_json::Map::new();
        obj.insert("id".into(), json!(wb.id));
        obj.insert("name".into(), json!(wb.name));
        obj.insert("description".into(), json!(wb.description));
        if !wb.scope_tag.is_empty() {
            obj.insert("scopeTag".into(), json!(wb.scope_tag));
        }
        if !wb.tags.is_empty() {
            obj.insert("tags".into(), json!(wb.tags));
        }
        obj.insert("enabledGlobally".into(), json!(wb.enabled_globally));
        obj.insert("useSemantic".into(), json!(wb.use_semantic));
        obj.insert("scanDepth".into(), json!(wb.scan_depth));
        obj.insert("maxEntries".into(), json!(wb.max_entries));
        obj.insert("maxChars".into(), json!(wb.max_chars));
        obj.insert("entries".into(), json!([]));
        obj.insert("updatedAt".into(), json!(wb.updated_at));
        obj.insert("slim".into(), json!(true));
        obj.insert("entryCount".into(), json!(entry_count));
        return Value::Object(obj);
    }

    let mut val = serde_json::to_value(wb).unwrap_or_else(|_| json!({}));
    if let Some(obj) = val.as_object_mut() {
        obj.insert("slim".into(), json!(false));
        obj.insert("entryCount".into(), json!(entry_count));
    }
    val
}

impl TheaterSession {
    /// Build the lightweight branch-local `TheaterMindJournalSummary` for IPC transport.
    /// Returns `None` when the session has neither a `mind_journal` nor the opt-in
    /// `living_mind_four` template configured, keeping legacy IPC payloads untouched.
    pub fn build_mind_journal_summary(&self) -> Option<TheaterMindJournalSummary> {
        let template_id = self
            .persona_analyzer_config
            .as_ref()
            .and_then(|c| c.template_id.as_deref())
            .unwrap_or("universal");
        let is_four_template = template_id.eq_ignore_ascii_case("living_mind_four")
            || template_id.eq_ignore_ascii_case("living-mind-four")
            || template_id.eq_ignore_ascii_case("four");
        if self.mind_journal.is_none() && !is_four_template {
            return None;
        }
        let ancestor_ids: Vec<String> = self
            .path_node_refs(self.active_leaf_id.as_deref())
            .into_iter()
            .map(|n| n.id.clone())
            .collect();
        let enabled = self.persona_analyzer_enabled && is_four_template;
        Some(build_domain_mind_journal_summary(
            self.mind_journal.as_ref(),
            enabled,
            template_id,
            &ancestor_ids,
        ))
    }

    /// Build the lightweight branch-local `TheaterResourceLedgerSummary` for IPC transport.
    /// Returns `None` when the session has no `resource_ledger` journal yet so legacy IPC
    /// payloads remain unchanged and well below the 2.5 MiB ceiling.
    pub fn build_resource_ledger_summary(&self) -> Option<TheaterResourceLedgerSummary> {
        let journal = self.resource_ledger.as_ref()?;
        let ancestor_ids: Vec<String> = self
            .path_node_refs(self.active_leaf_id.as_deref())
            .into_iter()
            .map(|n| n.id.clone())
            .collect();
        Some(build_domain_resource_ledger_summary(journal, &ancestor_ids))
    }

    /// Canonicalize `stat_data` onto `TheaterStoryNode.stat_data` and strip redundant copies
    /// from `node.stage_turn.stat_data` so persisted story nodes store `stat_data` only once.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn strip_redundant_node_turn_stat_data(&mut self) {
        for node in &mut self.story_nodes {
            if node.stat_data.is_none() {
                node.stat_data = node.stage_turn.stat_data.take();
            } else {
                node.stage_turn.stat_data = None;
            }
        }
    }

    /// Prepare session state for compact storage (deduplicates `stage_turn.stat_data`).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn prepare_for_storage(&mut self) {
        self.strip_redundant_node_turn_stat_data();
    }

    /// Auto-hydrates legacy linear sessions into a linked Story Tree without losing history,
    /// backfills `node.stat_data` from legacy `stage_turn.stat_data` when needed,
    /// and hydrates derived `turns` from `story_nodes` when omitted on disk.
    pub fn ensure_story_tree(&mut self) {
        if !self.story_nodes.is_empty() {
            for node in &mut self.story_nodes {
                if node.stat_data.is_none() {
                    if let Some(legacy_stat) = node.stage_turn.stat_data.clone() {
                        node.stat_data = Some(legacy_stat);
                    }
                }
            }
            if self.active_leaf_id.is_none() {
                self.active_leaf_id = self.story_nodes.last().map(|n| n.id.clone());
            }
            if self.turns.is_empty() {
                self.turns = self.turns_for_node_path(self.active_leaf_id.as_deref());
            }
            self.compact_redundant_node_chat_metadata();
            return;
        }
        if self.turns.is_empty() {
            self.active_leaf_id = None;
            return;
        }
        let mut parent_id: Option<String> = None;
        let mut pending_user: Option<String> = None;
        let mut pending_user_attachments: Vec<String> = Vec::new();
        let mut pending_user_extra: serde_json::Map<String, Value> = serde_json::Map::new();
        for turn in &self.turns {
            if turn.role == "user" {
                pending_user = turn
                    .user_input
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned);
                pending_user_attachments = turn.user_attachments.clone();
                pending_user_extra = turn.extra.clone();
            } else if turn.role == "stage" {
                let node_id = turn.id.clone();
                let mut stage_turn = turn.clone();
                let stat_data = stage_turn.stat_data.take();
                self.story_nodes.push(TheaterStoryNode {
                    id: node_id.clone(),
                    parent_id: parent_id.clone(),
                    user_input: pending_user.take(),
                    user_attachments: std::mem::take(&mut pending_user_attachments),
                    stage_turn,
                    stat_data,
                    memory_tables: None,
                    variables: None,
                    lorebook_state: None,
                    chat_metadata: None,
                    extra: std::mem::take(&mut pending_user_extra),
                    content_revision: 0,
                    created_at: turn.created_at.clone(),
                });
                parent_id = Some(node_id);
            }
        }
        self.active_leaf_id = parent_id;
    }

    /// Resolve the root-to-leaf story node chain as borrowed references in `O(n)` time
    /// with zero `TheaterStoryNode` cloning. Preserves first-match duplicate-ID semantics
    /// and guards against parent cycles.
    pub fn path_node_refs<'a>(&'a self, leaf_id: Option<&str>) -> Vec<&'a TheaterStoryNode> {
        let Some(mut cursor) = leaf_id else {
            return Vec::new();
        };
        if self.story_nodes.is_empty() {
            return Vec::new();
        }
        // Zero-allocation fast path for small story trees (<= 16 nodes): avoids HashMap/HashSet.
        if self.story_nodes.len() <= 16 {
            let mut visited_mask: u16 = 0;
            let mut rev = Vec::new();
            while let Some((idx, node)) = self
                .story_nodes
                .iter()
                .enumerate()
                .find(|(_, n)| n.id == cursor)
            {
                let bit = 1u16 << idx;
                if (visited_mask & bit) != 0 {
                    break;
                }
                visited_mask |= bit;
                rev.push(node);
                match node.parent_id.as_deref() {
                    Some(pid) => cursor = pid,
                    None => break,
                }
            }
            rev.reverse();
            return rev;
        }

        let mut index_by_id: std::collections::HashMap<&str, usize> =
            std::collections::HashMap::with_capacity(self.story_nodes.len());
        for (idx, node) in self.story_nodes.iter().enumerate() {
            index_by_id.entry(node.id.as_str()).or_insert(idx);
        }

        let mut visited: std::collections::HashSet<usize> =
            std::collections::HashSet::with_capacity(self.story_nodes.len().min(64));
        let mut rev = Vec::new();
        while let Some(&idx) = index_by_id.get(cursor) {
            if !visited.insert(idx) {
                break;
            }
            let node = &self.story_nodes[idx];
            rev.push(node);
            match node.parent_id.as_deref() {
                Some(pid) => cursor = pid,
                None => break,
            }
        }
        rev.reverse();
        rev
    }

    pub fn path_to_node(&self, leaf_id: Option<&str>) -> Vec<TheaterStoryNode> {
        self.path_node_refs(leaf_id).into_iter().cloned().collect()
    }

    fn turns_for_node_refs(path: &[&TheaterStoryNode]) -> Vec<TheaterTurn> {
        let mut out = Vec::with_capacity(path.len() * 2);
        for &node in path {
            if node.user_input.is_some() || !node.user_attachments.is_empty() {
                out.push(TheaterTurn {
                    id: format!("user_{}", node.id),
                    role: "user".into(),
                    user_input: node.user_input.clone(),
                    user_attachments: node.user_attachments.clone(),
                    beats: Vec::new(),
                    suggested_actions: Vec::new(),
                    background_path: node.stage_turn.background_path.clone(),
                    cg_path: None,
                    cg_prompt: None,
                    inline_illustrations: Vec::new(),
                    thinking_text: None,
                    metrics: None,
                    stat_data: None,
                    raw_output: None,
                    extra: node.extra.clone(),
                    created_at: node.created_at.clone(),
                });
            }
            let mut stage = node.stage_turn.clone();
            if node.stat_data.is_some() {
                stage.stat_data = node.stat_data.clone();
            }
            if stage.extra.is_empty() && node.user_input.is_none() && !node.extra.is_empty() {
                stage.extra = node.extra.clone();
            }
            out.push(stage);
        }
        out
    }

    pub fn turns_for_node_path(&self, leaf_id: Option<&str>) -> Vec<TheaterTurn> {
        let path = self.path_node_refs(leaf_id);
        Self::turns_for_node_refs(&path)
    }

    /// Resolve the active branch's manual/AI story summary by walking ancestors from `leaf_id`.
    /// Falls back to legacy `session.story_summary` ONLY when `branch_summaries` is empty so
    /// rewinding/branching never leaks another timeline's summary.
    pub fn resolve_branch_story_summary(&self, leaf_id: Option<&str>) -> String {
        if self.branch_summaries.is_empty() {
            return self.story_summary.clone();
        }
        for node in self.path_node_refs(leaf_id).into_iter().rev() {
            if let Some(summary) = self.branch_summaries.get(&node.id) {
                return summary.clone();
            }
        }
        String::new()
    }

    /// Persist a story summary bound strictly to the current active branch leaf (with legacy
    /// mirror into `self.story_summary` for UI display).
    pub fn set_branch_story_summary(&mut self, summary: String) {
        if let Some(leaf_id) = self.active_leaf_id.clone() {
            self.branch_summaries.insert(leaf_id, summary.clone());
        }
        self.story_summary = summary;
    }

    /// Resolve the Stride Eviction history window anchor for the active branch path, ensuring
    /// the anchor node actually exists on `ordered_stage_node_ids` so divergent branches never
    /// inherit a foreign anchor. An explicit empty-string Reset Sentinel (`""`) stops ancestor
    /// traversal immediately so clearing an anchor never resurrects an older ancestor's anchor.
    pub fn resolve_history_window_anchor<'a>(
        &'a self,
        ordered_stage_node_ids: &[&str],
    ) -> Option<&'a str> {
        if ordered_stage_node_ids.is_empty() {
            return None;
        }
        for nid in ordered_stage_node_ids.iter().rev() {
            if let Some(anchor) = self.branch_history_window_anchors.get(*nid) {
                if anchor.trim().is_empty() {
                    return None;
                }
                if ordered_stage_node_ids.contains(&anchor.as_str()) {
                    return Some(anchor.as_str());
                }
            }
        }
        self.history_window_anchor_node_id
            .as_deref()
            .filter(|anchor| ordered_stage_node_ids.contains(anchor))
    }

    /// Persist a newly computed Stride Eviction anchor for the active branch leaf.
    /// Clearing (`None` / empty) records an empty-string Reset Sentinel when an ancestor or
    /// branch anchor would otherwise resurrect on future lookups, keeping
    /// `branch_history_window_anchors: BTreeMap<String, String>` 100% serde backward-compatible.
    pub fn set_branch_history_window_anchor(&mut self, anchor: Option<String>) {
        let normalized = anchor
            .map(|a| a.trim().to_string())
            .filter(|a| !a.is_empty());
        self.history_window_anchor_node_id = normalized.clone();
        if let Some(leaf_id) = self.active_leaf_id.clone() {
            match normalized {
                Some(a) => {
                    self.branch_history_window_anchors.insert(leaf_id, a);
                }
                None => {
                    self.branch_history_window_anchors.remove(&leaf_id);
                    let needs_sentinel = {
                        let path_nodes = self.path_node_refs(Some(leaf_id.as_str()));
                        let ordered_ids: Vec<&str> =
                            path_nodes.iter().map(|n| n.id.as_str()).collect();
                        if ordered_ids.is_empty() {
                            !self.branch_history_window_anchors.is_empty()
                        } else {
                            self.resolve_history_window_anchor(&ordered_ids).is_some()
                        }
                    };
                    if needs_sentinel {
                        self.branch_history_window_anchors
                            .insert(leaf_id, String::new());
                    }
                }
            }
        }
    }

    pub fn resolve_branch_memory_tables(&self, leaf_id: Option<&str>) -> Vec<TheaterMemoryTable> {
        if let Some(found) = self
            .path_node_refs(leaf_id)
            .into_iter()
            .rev()
            .find_map(|n| n.memory_tables.as_ref())
        {
            return found.clone();
        }
        // If branch-scoped snapshots exist anywhere in the story tree, an ancestor-less branch
        // must NOT inherit another branch's session-level `memory_tables`.
        if self.story_nodes.iter().any(|n| n.memory_tables.is_some()) {
            return if self.memory_table_enabled {
                default_theater_memory_tables()
            } else {
                Vec::new()
            };
        }
        self.memory_tables.clone()
    }

    pub fn resolve_branch_variables(&self, leaf_id: Option<&str>) -> BTreeMap<String, String> {
        if let Some(found) = self
            .path_node_refs(leaf_id)
            .into_iter()
            .rev()
            .find_map(|n| n.variables.as_ref())
        {
            return found.clone();
        }
        // If branch-scoped variable snapshots exist in the tree, switching to a fresh/root branch
        // with no ancestor snapshot must reset cleanly instead of leaking another branch's variables.
        if self.story_nodes.iter().any(|n| n.variables.is_some()) {
            return BTreeMap::new();
        }
        self.variables.clone()
    }

    pub fn resolve_branch_lorebook_state(&self, leaf_id: Option<&str>) -> LorebookTemporalState {
        self.path_node_refs(leaf_id)
            .into_iter()
            .rev()
            .find_map(|n| n.lorebook_state.as_ref())
            .cloned()
            .unwrap_or_default()
    }

    /// Resolve the active branch's `chat_metadata` snapshot by walking ancestry from `leaf_id`.
    /// When any story node carries a branch-scoped `chat_metadata` snapshot, an ancestor-less
    /// branch resets cleanly to an empty map instead of leaking another branch's metadata;
    /// otherwise falls back to legacy session-level `self.chat_metadata`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn resolve_branch_chat_metadata(
        &self,
        leaf_id: Option<&str>,
    ) -> serde_json::Map<String, Value> {
        if let Some(found) = self
            .path_node_refs(leaf_id)
            .into_iter()
            .rev()
            .find_map(|n| n.chat_metadata.as_ref())
        {
            return found.clone();
        }
        if self.story_nodes.iter().any(|n| n.chat_metadata.is_some()) {
            return serde_json::Map::new();
        }
        self.chat_metadata.clone()
    }

    /// Elide redundant per-node `chat_metadata` snapshots that are value-identical to their
    /// nearest ancestor node's `chat_metadata` snapshot.
    ///
    /// Because `resolve_branch_chat_metadata` and `rebuild_active_turns` walk up the ancestor
    /// chain to the nearest `Some(chat_metadata)`, clearing unchanged descendant copies is 100%
    /// lossless for every node and sibling fork while eliminating repeated multi-KB SPreset
    /// metadata snapshots (e.g., `catgod_oracle.ledger`) from RAM, clones, and disk JSON.
    /// Root / first-set nodes along any branch are never cleared so branch-isolation invariants
    /// (`story_nodes.iter().any(|n| n.chat_metadata.is_some())`) remain intact.
    pub(crate) fn compact_redundant_node_chat_metadata(&mut self) -> usize {
        if self.story_nodes.len() < 2 {
            return 0;
        }
        let id_to_idx: std::collections::HashMap<&str, usize> = self
            .story_nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.as_str(), i))
            .collect();
        let mut to_clear: Vec<usize> = Vec::new();
        let mut visited: std::collections::HashSet<usize> = std::collections::HashSet::new();
        for (idx, node) in self.story_nodes.iter().enumerate() {
            let Some(node_meta) = node.chat_metadata.as_ref() else {
                continue;
            };
            let Some(mut cursor_id) = node.parent_id.as_deref() else {
                continue;
            };
            visited.clear();
            visited.insert(idx);
            while let Some(&parent_idx) = id_to_idx.get(cursor_id) {
                if !visited.insert(parent_idx) {
                    break;
                }
                let parent = &self.story_nodes[parent_idx];
                if let Some(parent_meta) = parent.chat_metadata.as_ref() {
                    if parent_meta == node_meta {
                        to_clear.push(idx);
                    }
                    break;
                }
                match parent.parent_id.as_deref() {
                    Some(next_id) => cursor_id = next_id,
                    None => break,
                }
            }
        }
        let cleared = to_clear.len();
        for idx in to_clear {
            self.story_nodes[idx].chat_metadata = None;
        }
        cleared
    }

    /// Resolve the active branch's dynamic persona dossier state by walking ancestry from
    /// `leaf_id` back to root (nearest ancestor snapshot). Divergent branches never leak.
    pub fn resolve_branch_persona_state(&self, leaf_id: Option<&str>) -> TheaterBranchPersonaState {
        if self.branch_persona_dossiers.is_empty() {
            return TheaterBranchPersonaState::default();
        }
        if let Some(state) = leaf_id.and_then(|lid| self.branch_persona_dossiers.get(lid)) {
            return state.clone();
        }
        for node in self.path_node_refs(leaf_id).into_iter().rev() {
            if let Some(state) = self.branch_persona_dossiers.get(&node.id) {
                return state.clone();
            }
        }
        TheaterBranchPersonaState::default()
    }

    /// Persist a persona dossier state strictly on `node_id` (branch-isolated).
    pub fn set_branch_persona_state(&mut self, node_id: &str, state: TheaterBranchPersonaState) {
        self.branch_persona_dossiers
            .insert(node_id.to_string(), state);
    }

    /// Resolve the active branch's universal world state by walking ancestry from `leaf_id`
    /// back to root (nearest ancestor snapshot). Divergent branches never leak.
    pub fn resolve_branch_universal_state(&self, leaf_id: Option<&str>) -> TheaterUniversalWorldState {
        if self.branch_universal_states.is_empty() {
            return TheaterUniversalWorldState::default();
        }
        if let Some(state) = leaf_id.and_then(|lid| self.branch_universal_states.get(lid)) {
            return state.clone();
        }
        for node in self.path_node_refs(leaf_id).into_iter().rev() {
            if let Some(state) = self.branch_universal_states.get(&node.id) {
                return state.clone();
            }
        }
        TheaterUniversalWorldState::default()
    }

    /// Persist a universal world state strictly on `leaf_id` (branch-isolated).
    pub fn set_branch_universal_state(&mut self, leaf_id: &str, state: TheaterUniversalWorldState) {
        self.branch_universal_states
            .insert(leaf_id.to_string(), state);
    }
    pub fn effective_memory_table_mode(&self) -> TheaterMemoryTableUpdateMode {
        if !self.memory_table_auto_extract {
            TheaterMemoryTableUpdateMode::Manual
        } else {
            self.memory_table_update_mode
        }
    }

    pub fn rebuild_active_turns(&mut self) {
        let (
            next_turns,
            next_bg_path,
            next_memory_tables,
            next_variables,
            next_chat_metadata,
            next_story_summary,
            next_anchor,
        ) = {
            let path = self.path_node_refs(self.active_leaf_id.as_deref());
            let turns = Self::turns_for_node_refs(&path);
            let bg_path = turns.iter().rev().find_map(|t| t.background_path.clone());
            let memory_tables = if let Some(branch_tables) =
                path.iter().rev().find_map(|n| n.memory_tables.as_ref())
            {
                branch_tables.clone()
            } else if self.memory_table_enabled {
                default_theater_memory_tables()
            } else {
                Vec::new()
            };
            let variables = path
                .iter()
                .rev()
                .find_map(|n| n.variables.as_ref())
                .cloned();
            let chat_metadata = if self.story_nodes.iter().any(|n| n.chat_metadata.is_some()) {
                Some(
                    path.iter()
                        .rev()
                        .find_map(|n| n.chat_metadata.as_ref())
                        .cloned()
                        .unwrap_or_default(),
                )
            } else {
                None
            };
            let story_summary = path
                .iter()
                .rev()
                .find_map(|n| self.branch_summaries.get(&n.id))
                .cloned()
                .unwrap_or_default();
            let anchor = if !self.branch_history_window_anchors.is_empty()
                || self.history_window_anchor_node_id.is_some()
            {
                let ordered_ids: Vec<&str> = path.iter().map(|n| n.id.as_str()).collect();
                Some(
                    self.resolve_history_window_anchor(&ordered_ids)
                        .map(ToOwned::to_owned),
                )
            } else {
                None
            };
            (
                turns,
                bg_path,
                memory_tables,
                variables,
                chat_metadata,
                story_summary,
                anchor,
            )
        };

        self.turns = next_turns;
        self.current_background_path = next_bg_path;
        self.memory_tables = next_memory_tables;
        match next_variables {
            Some(branch_vars) => self.variables = branch_vars,
            None => self.variables.clear(),
        }
        if let Some(meta) = next_chat_metadata {
            self.chat_metadata = meta;
        }
        self.story_summary = next_story_summary;
        if let Some(anchor) = next_anchor {
            self.history_window_anchor_node_id = anchor;
        }
    }

    pub fn latest_descendant_of(&self, start_id: &str) -> String {
        if self.story_nodes.len() <= 16 {
            let mut current = start_id;
            let mut visited: std::collections::HashSet<&str> = std::collections::HashSet::new();
            visited.insert(current);
            while let Some(child) = self
                .story_nodes
                .iter()
                .rev()
                .find(|n| n.parent_id.as_deref() == Some(current))
            {
                if !visited.insert(child.id.as_str()) {
                    break;
                }
                current = child.id.as_str();
            }
            return current.to_string();
        }

        let mut latest_child: std::collections::HashMap<&str, &str> =
            std::collections::HashMap::with_capacity(self.story_nodes.len());
        for node in &self.story_nodes {
            if let Some(pid) = node.parent_id.as_deref() {
                latest_child.insert(pid, node.id.as_str());
            }
        }
        let mut current = start_id;
        let mut visited: std::collections::HashSet<&str> = std::collections::HashSet::new();
        visited.insert(current);
        while let Some(&child_id) = latest_child.get(current) {
            if !visited.insert(child_id) {
                break;
            }
            current = child_id;
        }
        current.to_string()
    }

    /// Collect all strict descendant node IDs of `root_id` in `O(n)` time (cycle-safe BFS).
    pub(super) fn descendant_ids_of(&self, root_id: &str) -> Vec<String> {
        if self.story_nodes.is_empty() {
            return Vec::new();
        }
        let mut children_by_parent: std::collections::HashMap<&str, Vec<&str>> =
            std::collections::HashMap::new();
        for node in &self.story_nodes {
            if let Some(pid) = node.parent_id.as_deref() {
                children_by_parent
                    .entry(pid)
                    .or_default()
                    .push(node.id.as_str());
            }
        }
        let mut visited: std::collections::HashSet<&str> = std::collections::HashSet::new();
        visited.insert(root_id);
        let mut queue: std::collections::VecDeque<&str> = std::collections::VecDeque::new();
        queue.push_back(root_id);
        let mut out = Vec::new();
        while let Some(pid) = queue.pop_front() {
            if let Some(children) = children_by_parent.get(pid) {
                for &cid in children {
                    if visited.insert(cid) {
                        out.push(cid.to_string());
                        queue.push_back(cid);
                    }
                }
            }
        }
        out
    }

    /// Return chronicles valid on the given branch node set (chronologically sorted:
    /// grand arcs first, then small summaries by `start_chapter`), ensuring zero
    /// cross-branch timeline leakage when rewinding/branching.
    pub fn active_chronicles_for_nodes(
        &self,
        branch_node_set: &std::collections::HashSet<&str>,
    ) -> Vec<&TheaterChronicleEntry> {
        let mut active: Vec<&TheaterChronicleEntry> = self
            .chronicles
            .iter()
            .filter(|c| {
                c.enabled
                    && !c.content.trim().is_empty()
                    && (c.covered_node_ids.is_empty()
                        || c.covered_node_ids
                            .iter()
                            .all(|id| branch_node_set.contains(id.as_str())))
            })
            .collect();
        active.sort_by(|a, b| {
            let tier_rank = |t: &str| if t == "grand" { 0u8 } else { 1u8 };
            tier_rank(&a.tier)
                .cmp(&tier_rank(&b.tier))
                .then_with(|| a.start_chapter.cmp(&b.start_chapter))
                .then_with(|| a.created_at.cmp(&b.created_at))
        });
        active
    }

    /// Node IDs on the active branch whose raw turns should be hidden from `chatHistory`
    /// because an active locked chronicle already covers them. Never hides the final node.
    pub fn hidden_node_ids_for_stage_order<'a>(
        &'a self,
        ordered_stage_node_ids: &[&'a str],
    ) -> std::collections::HashSet<&'a str> {
        let node_set: std::collections::HashSet<&str> =
            ordered_stage_node_ids.iter().copied().collect();
        let last_node = ordered_stage_node_ids.last().copied();
        let mut hidden = std::collections::HashSet::new();
        for c in self.active_chronicles_for_nodes(&node_set) {
            if !c.hide_covered_turns {
                continue;
            }
            for nid in &c.covered_node_ids {
                if Some(nid.as_str()) != last_node {
                    hidden.insert(nid.as_str());
                }
            }
        }
        hidden
    }

    /// Compose locked chronological chronicles + branch-isolated `story_summary` into a single
    /// cache-friendly prefix summary block for the active branch.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn compose_branch_summary(
        &self,
        branch_node_set: &std::collections::HashSet<&str>,
    ) -> String {
        self.compose_branch_summary_for_leaf(branch_node_set, self.active_leaf_id.as_deref())
    }

    pub fn compose_branch_summary_for_leaf(
        &self,
        branch_node_set: &std::collections::HashSet<&str>,
        leaf_id: Option<&str>,
    ) -> String {
        let mut sections: Vec<String> = Vec::new();
        for entry in self.active_chronicles_for_nodes(branch_node_set) {
            let badge = if entry.tier == "grand" {
                "阶段大总结"
            } else {
                "卷宗小结"
            };
            let range = if entry.start_chapter > 0 && entry.end_chapter >= entry.start_chapter {
                format!("第 {}–{} 幕", entry.start_chapter, entry.end_chapter)
            } else {
                entry.title.clone()
            };
            sections.push(format!(
                "## 【{badge} · {range}】{}\n{}",
                entry.title.trim(),
                entry.content.trim()
            ));
        }
        let branch_summary = self.resolve_branch_story_summary(leaf_id);
        if !branch_summary.trim().is_empty() {
            sections.push(format!("## 【自由手记】\n{}", branch_summary.trim()));
        }
        sections.join("\n\n")
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterCardPersonaPref {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_name_override: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterCardConsciousnessPref {
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<TheaterPersonaAnalyzerConfig>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheaterRenderMode {
    #[default]
    Auto,
    Grimoire,
    TavernCompat,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterGalleryFileEntry {
    pub file_name: String,
    pub relative_path: String,
    pub full_path: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterCardGalleryScan {
    pub card_id: String,
    pub default_dir: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_dir: Option<String>,
    pub effective_dir: String,
    pub exists: bool,
    pub files: Vec<TheaterGalleryFileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterGalleryDownloadFailure {
    pub url: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterGalleryDownloadReport {
    pub card_id: String,
    pub effective_dir: String,
    pub requested: usize,
    pub downloaded: usize,
    pub skipped: usize,
    pub failed: usize,
    #[serde(default)]
    pub failures: Vec<TheaterGalleryDownloadFailure>,
    pub scan: TheaterCardGalleryScan,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct TheaterCatalog {
    pub version: u32,
    pub cards: CardStore,
    pub sessions: SessionStore,
    pub presets: Vec<TheaterPreset>,
    pub active_preset_id: Option<String>,
    pub worldbooks: Vec<Worldbook>,
    pub regex_scripts: Vec<RegexScript>,
    pub model_profiles: Vec<TheaterModelProfile>,
    pub personas: Vec<UserPersona>,
    pub default_persona_id: Option<String>,
    pub card_persona_prefs: BTreeMap<String, TheaterCardPersonaPref>,
    pub card_worldbook_prefs: BTreeMap<String, Vec<String>>,
    pub card_preset_prefs: BTreeMap<String, String>,
    pub card_render_mode_prefs: BTreeMap<String, TheaterRenderMode>,
    pub card_consciousness_prefs: BTreeMap<String, TheaterCardConsciousnessPref>,
    pub card_universal_status_prefs: BTreeMap<String, TheaterUniversalStatusConfig>,
    pub card_world_inference_rules: BTreeMap<String, Vec<WorldCuratedRule>>,
    pub card_world_laws: BTreeMap<String, TheaterCardWorldLawsCache>,
    pub card_play_mode_prefs: BTreeMap<String, TheaterPlayMode>,
    pub card_budget_tier_prefs: BTreeMap<String, TheaterBudgetTier>,
    pub card_gallery_dirs: BTreeMap<String, String>,
    pub inject_typography_guide: bool,
    pub card_vars: BTreeMap<String, BTreeMap<String, String>>,
    pub global_vars: BTreeMap<String, String>,
    pub subscriptions: Vec<TheaterAssetSubscription>,
}

/// Legacy monolithic `Data/Theater/catalog.json` schema used solely for one-shot migration
/// into split storage (`catalog_meta.json` + `cards/*.json` + `sessions/*.json` + `presets/*.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LegacyTheaterCatalog {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub cards: Vec<CharacterCard>,
    #[serde(default)]
    pub sessions: Vec<TheaterSession>,
    #[serde(default)]
    pub presets: Vec<TheaterPreset>,
    #[serde(default)]
    pub active_preset_id: Option<String>,
    #[serde(default)]
    pub worldbooks: Vec<Worldbook>,
    #[serde(default)]
    pub regex_scripts: Vec<RegexScript>,
    #[serde(default)]
    pub model_profiles: Vec<TheaterModelProfile>,
    #[serde(default)]
    pub personas: Vec<UserPersona>,
    #[serde(default)]
    pub default_persona_id: Option<String>,
    #[serde(default)]
    pub card_persona_prefs: BTreeMap<String, TheaterCardPersonaPref>,
    #[serde(default)]
    pub card_worldbook_prefs: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub card_preset_prefs: BTreeMap<String, String>,
    #[serde(default)]
    pub card_render_mode_prefs: BTreeMap<String, TheaterRenderMode>,
    #[serde(default)]
    pub card_consciousness_prefs: BTreeMap<String, TheaterCardConsciousnessPref>,
    #[serde(default)]
    pub card_universal_status_prefs: BTreeMap<String, TheaterUniversalStatusConfig>,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "deserialize_capped_card_world_rules"
    )]
    pub card_world_inference_rules: BTreeMap<String, Vec<WorldCuratedRule>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub card_world_laws: BTreeMap<String, TheaterCardWorldLawsCache>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub card_play_mode_prefs: BTreeMap<String, TheaterPlayMode>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub card_budget_tier_prefs: BTreeMap<String, TheaterBudgetTier>,
    #[serde(default)]
    pub card_gallery_dirs: BTreeMap<String, String>,
    #[serde(default)]
    pub inject_typography_guide: bool,
    #[serde(default)]
    pub card_vars: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    pub global_vars: BTreeMap<String, String>,
    #[serde(default)]
    pub subscriptions: Vec<TheaterAssetSubscription>,
}

/// Auto-heal legacy lorebook entries whose `extensions.position: 4` (`AtDepth`) was previously
/// shadowed by top-level CCv2 `position: "after_char"` / `"before_char"`. Idempotent.
pub(super) fn heal_lorebook_entries_at_depth(entries: &mut [LorebookEntry]) -> usize {
    use crate::domain::stage::LorebookPosition;

    let mut repaired = 0usize;
    for entry in entries.iter_mut() {
        if entry.position == LorebookPosition::AtDepth {
            continue;
        }
        let Some(ext) = entry.extensions.as_ref().and_then(Value::as_object) else {
            continue;
        };
        let is_ext_at_depth = ext
            .get("position")
            .and_then(|v| {
                v.as_u64().map(|n| n == 4).or_else(|| {
                    v.as_str().map(|s| {
                        matches!(
                            s.trim().to_ascii_lowercase().as_str(),
                            "4" | "at_depth" | "in_chat"
                        )
                    })
                })
            })
            .unwrap_or(false);
        if !is_ext_at_depth {
            continue;
        }
        entry.position = LorebookPosition::AtDepth;
        if let Some(d) = ext.get("depth").and_then(Value::as_u64) {
            entry.depth = d as usize;
        }
        if let Some(r) = ext.get("role").and_then(Value::as_u64) {
            entry.role = match r {
                1 => PromptRole::User,
                2 => PromptRole::Assistant,
                _ => PromptRole::System,
            };
        }
        repaired += 1;
    }
    repaired
}

pub(super) const CATALOG_DEBOUNCE_IDLE_MS: u64 = 400;
pub(super) const CATALOG_META_FILE: &str = "catalog_meta.json";
pub(super) const CATALOG_CARDS_DIR: &str = "cards";
pub(super) const CATALOG_SESSIONS_DIR: &str = "sessions";
pub(super) const CATALOG_PRESETS_DIR: &str = "presets";
pub(super) const CATALOG_PRESET_STORAGE_DIR: &str = "preset_storage";

pub(super) struct Fnv1aWriter(pub(super) u64);

impl Fnv1aWriter {
    pub(super) fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl std::io::Write for Fnv1aWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        for &b in buf {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub(super) fn fnv1a_bytes(bytes: &[u8]) -> u64 {
    let mut w = Fnv1aWriter::new();
    let _ = std::io::Write::write_all(&mut w, bytes);
    w.0
}

pub(super) fn hash_json_streaming<T: Serialize>(value: &T) -> u64 {
    let mut w = Fnv1aWriter::new();
    let _ = serde_json::to_writer(&mut w, value);
    w.0
}

pub(super) fn is_windows_reserved_stem(stem: &str) -> bool {
    let base = stem.split('.').next().unwrap_or(stem);
    matches!(
        base.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

pub(super) fn safe_entity_filename(id: &str) -> String {
    let mut slug = String::with_capacity(id.len().min(48));
    let mut exact_safe = !id.is_empty() && id.len() <= 48;
    for ch in id.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '.' {
            if slug.len() < 48 {
                slug.push(ch);
            } else {
                exact_safe = false;
            }
        } else {
            exact_safe = false;
            if slug.len() < 48 {
                slug.push('_');
            }
        }
    }
    if slug.is_empty() || slug == "." || slug == ".." || slug.ends_with('.') {
        exact_safe = false;
        slug = "item".to_string();
    } else if is_windows_reserved_stem(&slug) {
        exact_safe = false;
        slug = format!("_{slug}");
    }
    if exact_safe {
        format!("{slug}.json")
    } else {
        let mut h = Fnv1aWriter::new();
        let _ = std::io::Write::write_all(&mut h, id.as_bytes());
        format!("{slug}_{:016x}.json", h.0)
    }
}

static ATOMIC_TMP_NONCE: AtomicU64 = AtomicU64::new(1);

fn unique_atomic_tmp_path(path: &Path) -> PathBuf {
    let pid = std::process::id();
    let nonce = ATOMIC_TMP_NONCE.fetch_add(1, Ordering::Relaxed);
    let mut file_name = path
        .file_name()
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| std::ffi::OsString::from("data.json"));
    file_name.push(format!(".{pid}.{nonce}.tmp"));
    path.with_file_name(file_name)
}

fn is_retryable_rename_error(err: &std::io::Error) -> bool {
    #[cfg(windows)]
    {
        matches!(err.raw_os_error(), Some(5 | 32))
    }
    #[cfg(not(windows))]
    {
        let _ = err;
        false
    }
}

fn write_atomic_bytes(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = unique_atomic_tmp_path(path);
    let write_res: std::io::Result<()> = (|| {
        let mut file = std::fs::File::create(&tmp)?;
        std::io::Write::write_all(&mut file, bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(err.into());
    }

    const RENAME_BACKOFF_MS: [u64; 5] = [15, 20, 30, 40, 50];
    let mut last_err = None;
    for (attempt, delay_ms) in std::iter::once(0u64)
        .chain(RENAME_BACKOFF_MS.iter().copied())
        .enumerate()
    {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(delay_ms));
        }
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(err) if attempt < RENAME_BACKOFF_MS.len() && is_retryable_rename_error(&err) => {
                last_err = Some(err);
            }
            Err(err) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(err.into());
            }
        }
    }

    let _ = std::fs::remove_file(&tmp);
    Err(last_err
        .unwrap_or_else(|| std::io::Error::new(std::io::ErrorKind::Other, "atomic rename failed"))
        .into())
}

pub(super) fn write_atomic_compact_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec(value)?;
    write_atomic_bytes(path, &bytes)
}

pub(super) fn write_atomic_compact_json_hashed<T: Serialize>(path: &Path, value: &T) -> Result<u64> {
    let bytes = serde_json::to_vec(value)?;
    let hash = fnv1a_bytes(&bytes);
    write_atomic_bytes(path, &bytes)?;
    Ok(hash)
}

#[derive(Debug, Default)]
pub(super) struct SplitStorageTracker {
    pub(super) migrated: bool,
    pub(super) meta_hash: Option<u64>,
    pub(super) card_files: std::collections::HashMap<String, (String, u64)>,
    pub(super) session_files: std::collections::HashMap<String, (String, u64)>,
    pub(super) preset_files: std::collections::HashMap<String, (String, u64)>,
}

#[derive(Debug, Default, Clone)]
pub(super) struct DirtyCatalogSet {
    pub(super) dirty_card_ids: std::collections::HashSet<String>,
    pub(super) dirty_session_ids: std::collections::HashSet<String>,
    pub(super) dirty_preset_ids: std::collections::HashSet<String>,
    pub(super) meta_dirty: bool,
    pub(super) full_rescan: bool,
}

impl DirtyCatalogSet {
    pub(super) fn is_empty(&self) -> bool {
        !self.full_rescan
            && !self.meta_dirty
            && self.dirty_card_ids.is_empty()
            && self.dirty_session_ids.is_empty()
            && self.dirty_preset_ids.is_empty()
    }

    pub(super) fn clear(&mut self) {
        self.dirty_card_ids.clear();
        self.dirty_session_ids.clear();
        self.dirty_preset_ids.clear();
        self.meta_dirty = false;
        self.full_rescan = false;
    }

    pub(super) fn merge_from(&mut self, other: DirtyCatalogSet) {
        self.dirty_card_ids.extend(other.dirty_card_ids);
        self.dirty_session_ids.extend(other.dirty_session_ids);
        self.dirty_preset_ids.extend(other.dirty_preset_ids);
        self.meta_dirty |= other.meta_dirty;
        self.full_rescan |= other.full_rescan;
    }
}

pub(super) struct DirtyCatalogSnapshot {
    /// `(card_id, Some((card, dirty_gen, summary)))` or `(card_id, None)` for deletion.
    pub(super) cards: Vec<(String, Option<(CharacterCard, u64, CardSummary)>)>,
    /// `(session_id, Some((session, dirty_gen, summary)))` or `(session_id, None)` for deletion.
    pub(super) sessions: Vec<(String, Option<(TheaterSession, u64, SessionSummary)>)>,
    pub(super) presets: Vec<(String, Option<TheaterPreset>)>,
    pub(super) meta: Option<TheaterCatalogMetaOwned>,
    pub(super) full_catalog: Option<TheaterCatalog>,
}

pub(super) struct FlushedEntityVersions {
    pub(super) cards: Vec<(String, String, u64)>,
    pub(super) sessions: Vec<(String, String, u64)>,
}

#[derive(Debug, Clone)]
pub(super) struct CachedSessionSummary {
    pub(super) fingerprint: (String, Option<usize>, usize, usize),
    pub(super) greeting_index: Option<usize>,
    pub(super) opening_preview: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TheaterCatalogMetaRef<'a> {
    pub(super) version: u32,
    pub(super) card_order: Vec<&'a str>,
    pub(super) session_order: Vec<&'a str>,
    pub(super) preset_order: Vec<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) active_preset_id: &'a Option<String>,
    pub(super) worldbooks: &'a [Worldbook],
    pub(super) regex_scripts: &'a [RegexScript],
    pub(super) model_profiles: &'a [TheaterModelProfile],
    pub(super) personas: &'a [UserPersona],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) default_persona_id: &'a Option<String>,
    pub(super) card_persona_prefs: &'a BTreeMap<String, TheaterCardPersonaPref>,
    pub(super) card_worldbook_prefs: &'a BTreeMap<String, Vec<String>>,
    pub(super) card_preset_prefs: &'a BTreeMap<String, String>,
    pub(super) card_render_mode_prefs: &'a BTreeMap<String, TheaterRenderMode>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) card_consciousness_prefs: &'a BTreeMap<String, TheaterCardConsciousnessPref>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) card_universal_status_prefs: &'a BTreeMap<String, TheaterUniversalStatusConfig>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) card_world_inference_rules: &'a BTreeMap<String, Vec<WorldCuratedRule>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) card_world_laws: &'a BTreeMap<String, TheaterCardWorldLawsCache>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) card_play_mode_prefs: &'a BTreeMap<String, TheaterPlayMode>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) card_budget_tier_prefs: &'a BTreeMap<String, TheaterBudgetTier>,
    pub(super) card_gallery_dirs: &'a BTreeMap<String, String>,
    pub(super) inject_typography_guide: bool,
    pub(super) card_vars: &'a BTreeMap<String, BTreeMap<String, String>>,
    pub(super) global_vars: &'a BTreeMap<String, String>,
    pub(super) subscriptions: &'a [TheaterAssetSubscription],
}

impl<'a> TheaterCatalogMetaRef<'a> {
    pub(super) fn from_catalog(catalog: &'a TheaterCatalog) -> Self {
        Self {
            version: catalog.version,
            card_order: catalog.cards.order().iter().map(String::as_str).collect(),
            session_order: catalog.sessions.order().iter().map(String::as_str).collect(),
            preset_order: catalog.presets.iter().map(|p| p.id.as_str()).collect(),
            active_preset_id: &catalog.active_preset_id,
            worldbooks: &catalog.worldbooks,
            regex_scripts: &catalog.regex_scripts,
            model_profiles: &catalog.model_profiles,
            personas: &catalog.personas,
            default_persona_id: &catalog.default_persona_id,
            card_persona_prefs: &catalog.card_persona_prefs,
            card_worldbook_prefs: &catalog.card_worldbook_prefs,
            card_preset_prefs: &catalog.card_preset_prefs,
            card_render_mode_prefs: &catalog.card_render_mode_prefs,
            card_consciousness_prefs: &catalog.card_consciousness_prefs,
            card_universal_status_prefs: &catalog.card_universal_status_prefs,
            card_world_inference_rules: &catalog.card_world_inference_rules,
            card_world_laws: &catalog.card_world_laws,
            card_play_mode_prefs: &catalog.card_play_mode_prefs,
            card_budget_tier_prefs: &catalog.card_budget_tier_prefs,
            card_gallery_dirs: &catalog.card_gallery_dirs,
            inject_typography_guide: catalog.inject_typography_guide,
            card_vars: &catalog.card_vars,
            global_vars: &catalog.global_vars,
            subscriptions: &catalog.subscriptions,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TheaterCatalogMetaOwned {
    #[serde(default)]
    pub(super) version: u32,
    #[serde(default)]
    pub(super) card_order: Vec<String>,
    #[serde(default)]
    pub(super) session_order: Vec<String>,
    #[serde(default)]
    pub(super) preset_order: Vec<String>,
    /// Legacy inline presets array kept for automatic one-shot migration into `presets/<id>.json`.
    #[serde(default, skip_serializing)]
    pub(super) presets: Vec<TheaterPreset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) active_preset_id: Option<String>,
    #[serde(default)]
    pub(super) worldbooks: Vec<Worldbook>,
    #[serde(default)]
    pub(super) regex_scripts: Vec<RegexScript>,
    #[serde(default)]
    pub(super) model_profiles: Vec<TheaterModelProfile>,
    #[serde(default)]
    pub(super) personas: Vec<UserPersona>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) default_persona_id: Option<String>,
    #[serde(default)]
    pub(super) card_persona_prefs: BTreeMap<String, TheaterCardPersonaPref>,
    #[serde(default)]
    pub(super) card_worldbook_prefs: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub(super) card_preset_prefs: BTreeMap<String, String>,
    #[serde(default)]
    pub(super) card_render_mode_prefs: BTreeMap<String, TheaterRenderMode>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) card_consciousness_prefs: BTreeMap<String, TheaterCardConsciousnessPref>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) card_universal_status_prefs: BTreeMap<String, TheaterUniversalStatusConfig>,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "deserialize_capped_card_world_rules"
    )]
    pub(super) card_world_inference_rules: BTreeMap<String, Vec<WorldCuratedRule>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) card_world_laws: BTreeMap<String, TheaterCardWorldLawsCache>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) card_play_mode_prefs: BTreeMap<String, TheaterPlayMode>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) card_budget_tier_prefs: BTreeMap<String, TheaterBudgetTier>,
    #[serde(default)]
    pub(super) card_gallery_dirs: BTreeMap<String, String>,
    #[serde(default)]
    pub(super) inject_typography_guide: bool,
    #[serde(default)]
    pub(super) card_vars: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    pub(super) global_vars: BTreeMap<String, String>,
    #[serde(default)]
    pub(super) subscriptions: Vec<TheaterAssetSubscription>,
}

impl TheaterCatalogMetaOwned {
    pub(super) fn from_catalog(catalog: &TheaterCatalog) -> Self {
        Self {
            version: catalog.version,
            card_order: catalog.cards.order().to_vec(),
            session_order: catalog.sessions.order().to_vec(),
            preset_order: catalog.presets.iter().map(|p| p.id.clone()).collect(),
            presets: Vec::new(),
            active_preset_id: catalog.active_preset_id.clone(),
            worldbooks: catalog.worldbooks.clone(),
            regex_scripts: catalog.regex_scripts.clone(),
            model_profiles: catalog.model_profiles.clone(),
            personas: catalog.personas.clone(),
            default_persona_id: catalog.default_persona_id.clone(),
            card_persona_prefs: catalog.card_persona_prefs.clone(),
            card_worldbook_prefs: catalog.card_worldbook_prefs.clone(),
            card_preset_prefs: catalog.card_preset_prefs.clone(),
            card_render_mode_prefs: catalog.card_render_mode_prefs.clone(),
            card_consciousness_prefs: catalog.card_consciousness_prefs.clone(),
            card_universal_status_prefs: catalog.card_universal_status_prefs.clone(),
            card_world_inference_rules: catalog
                .card_world_inference_rules
                .iter()
                .map(|(k, v)| (k.clone(), sanitize_world_curated_rules(v.clone())))
                .filter(|(_, v)| !v.is_empty())
                .collect(),
            card_world_laws: catalog.card_world_laws.clone(),
            card_play_mode_prefs: catalog.card_play_mode_prefs.clone(),
            card_budget_tier_prefs: catalog.card_budget_tier_prefs.clone(),
            card_gallery_dirs: catalog.card_gallery_dirs.clone(),
            inject_typography_guide: catalog.inject_typography_guide,
            card_vars: catalog.card_vars.clone(),
            global_vars: catalog.global_vars.clone(),
            subscriptions: catalog.subscriptions.clone(),
        }
    }
}

#[derive(Debug)]
struct BoundedManualEditInner<R> {
    map: std::collections::HashMap<(String, String), R>,
    order: std::collections::VecDeque<(String, String)>,
}

/// Per-`TheaterManager` bounded FIFO tracker for manual user edits on `(session_id, node_id)`.
/// Replaces process-global `OnceLock` maps so separate manager instances and parallel tests
/// never contaminate one another, and evicts the oldest entry on overflow instead of `.clear()`.
#[derive(Debug)]
pub(crate) struct BoundedManualEditTracker<R> {
    rev_seq: AtomicU64,
    inner: Mutex<BoundedManualEditInner<R>>,
    max_entries: usize,
}

impl<R> BoundedManualEditTracker<R> {
    pub(crate) fn new(max_entries: usize) -> Self {
        Self {
            rev_seq: AtomicU64::new(0),
            inner: Mutex::new(BoundedManualEditInner {
                map: std::collections::HashMap::new(),
                order: std::collections::VecDeque::new(),
            }),
            max_entries: max_entries.max(1),
        }
    }

    pub(crate) fn current_rev(&self) -> u64 {
        self.rev_seq.load(Ordering::Acquire)
    }

    pub(crate) fn snapshot(&self, session_id: &str, node_id: &str) -> Option<R>
    where
        R: Clone,
    {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner
            .map
            .get(&(session_id.to_string(), node_id.to_string()))
            .cloned()
    }

    pub(crate) fn record_with<F>(&self, session_id: &str, node_id: &str, f: F) -> u64
    where
        R: Default,
        F: FnOnce(&mut R, u64),
    {
        let rev = self.rev_seq.fetch_add(1, Ordering::AcqRel) + 1;
        let key = (session_id.to_string(), node_id.to_string());
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !inner.map.contains_key(&key) {
            while inner.map.len() >= self.max_entries {
                if let Some(evicted) = inner.order.pop_front() {
                    inner.map.remove(&evicted);
                } else {
                    break;
                }
            }
            inner.order.push_back(key.clone());
        }
        let rec = inner.map.entry(key).or_default();
        f(rec, rev);
        rev
    }
}

#[derive(Clone, Default)]
pub(crate) struct TheaterCancelToken {
    cancelled: Arc<AtomicBool>,
    notify: Arc<tokio::sync::Notify>,
}

impl TheaterCancelToken {
    pub(crate) fn new() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            notify: Arc::new(tokio::sync::Notify::new()),
        }
    }

    pub(crate) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.notify.notify_waiters();
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    pub(crate) async fn cancelled(&self) {
        if self.is_cancelled() {
            return;
        }
        let notified = self.notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if self.is_cancelled() {
            return;
        }
        notified.await;
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct StreamedToolCallAcc {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) arguments: String,
}

impl StreamedToolCallAcc {
    pub(super) fn to_spreset_value(&self) -> Value {
        json!({
            "id": self.id,
            "type": "function",
            "name": self.name,
            "arguments": self.arguments,
            "function": {
                "name": self.name,
                "arguments": self.arguments,
            },
        })
    }
}

pub(super) fn push_tool_call_delta(
    acc: &mut Vec<StreamedToolCallAcc>,
    tool_index: usize,
    id: Option<String>,
    name: Option<String>,
    arguments: Option<String>,
) {
    if acc.len() <= tool_index {
        acc.resize_with(tool_index + 1, StreamedToolCallAcc::default);
    }
    let slot = &mut acc[tool_index];
    if let Some(id_val) = id {
        if !id_val.is_empty() {
            slot.id = id_val;
        }
    }
    if let Some(name_val) = name {
        if !name_val.is_empty() {
            slot.name.push_str(&name_val);
        }
    }
    if let Some(args_val) = arguments {
        slot.arguments.push_str(&args_val);
    }
}

pub(super) fn normalize_tool_call_values(raw_calls: &[Value]) -> Vec<Value> {
    raw_calls
        .iter()
        .enumerate()
        .map(|(idx, call)| {
            let id = call
                .get("id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("call_{idx}"));
            let name = call
                .pointer("/function/name")
                .or_else(|| call.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let args_val = call
                .pointer("/function/arguments")
                .or_else(|| call.get("arguments"))
                .cloned()
                .unwrap_or(Value::String(String::new()));
            let arguments = match args_val {
                Value::String(s) => s,
                other => other.to_string(),
            };
            json!({
                "id": id,
                "type": "function",
                "name": name,
                "arguments": arguments,
                "function": {
                    "name": name,
                    "arguments": arguments,
                },
            })
        })
        .collect()
}

fn wrap_fallback_tool_field(val: &str, tag: Option<&str>) -> String {
    let trimmed = val.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let Some(tag) = tag else {
        return trimmed.to_string();
    };
    let lower = trimmed.to_ascii_lowercase();
    let open_prefix = format!("<{tag}");
    let close_tag = format!("</{tag}>");
    if lower.contains(&open_prefix) && lower.contains(&close_tag) {
        return trimmed.to_string();
    }
    format!("<{tag}>\n{trimmed}\n</{tag}>")
}

const FALLBACK_TOOL_CALL_FIELDS: &[(&str, Option<&str>)] = &[
    ("think_nya", Some("think_nya")),
    ("game_content", Some("game")),
    ("game", Some("game")),
    ("story_body", Some("game")),
    ("content", None),
    ("reply", None),
    ("text", None),
    ("extra", None),
    ("options", Some("options")),
    ("summary", Some("summary")),
    ("comment", Some("comment")),
];

/// Decode a JSON string literal starting immediately after its opening `"` quote,
/// stopping at either the closing unescaped `"` or EOF (for mid-stream truncated tool calls).
/// Returns `(decoded_string, next_byte_index_after_closing_quote_or_len)`.
fn decode_partial_json_string(raw: &str, start: usize) -> (String, usize) {
    let bytes = raw.as_bytes();
    let mut i = start;
    let mut out = String::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            return (out, i + 1);
        }
        if b == b'\\' {
            i += 1;
            if i >= bytes.len() {
                // Truncated mid-escape at EOF; drop dangling backslash cleanly.
                break;
            }
            match bytes[i] {
                b'"' => {
                    out.push('"');
                    i += 1;
                }
                b'\\' => {
                    out.push('\\');
                    i += 1;
                }
                b'/' => {
                    out.push('/');
                    i += 1;
                }
                b'b' => {
                    out.push('\u{0008}');
                    i += 1;
                }
                b'f' => {
                    out.push('\u{000C}');
                    i += 1;
                }
                b'n' => {
                    out.push('\n');
                    i += 1;
                }
                b'r' => {
                    out.push('\r');
                    i += 1;
                }
                b't' => {
                    out.push('\t');
                    i += 1;
                }
                b'u' => {
                    if i + 5 > bytes.len() {
                        // Truncated mid-\uXXXX at EOF; stop cleanly.
                        break;
                    }
                    let hex_str = &raw[i + 1..i + 5];
                    if let Ok(code) = u16::from_str_radix(hex_str, 16) {
                        i += 5;
                        if (0xD800..=0xDBFF).contains(&code) {
                            // High surrogate: look ahead for \uXXXX low surrogate.
                            if i + 6 <= bytes.len()
                                && bytes[i] == b'\\'
                                && bytes[i + 1] == b'u'
                            {
                                if let Ok(low) = u16::from_str_radix(&raw[i + 2..i + 6], 16) {
                                    if (0xDC00..=0xDFFF).contains(&low) {
                                        if let Some(Ok(ch)) =
                                            char::decode_utf16([code, low]).next()
                                        {
                                            out.push(ch);
                                        }
                                        i += 6;
                                        continue;
                                    }
                                }
                            } else {
                                // Truncated surrogate pair at EOF.
                                break;
                            }
                        } else if let Some(ch) = char::from_u32(u32::from(code)) {
                            out.push(ch);
                        }
                    } else {
                        i += 1;
                    }
                }
                _ => {
                    // Unknown escape: consume next full UTF-8 char.
                    let ch = raw[i..].chars().next().unwrap_or_default();
                    out.push(ch);
                    i += ch.len_utf8();
                }
            }
            continue;
        }
        let ch = raw[i..].chars().next().unwrap_or_default();
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, bytes.len())
}

/// Skip a non-string JSON value (object, array, number, bool, null) starting at `start`,
/// returning the byte index immediately after it (or `raw.len()` if truncated).
fn skip_partial_json_non_string_value(raw: &str, start: usize) -> usize {
    let bytes = raw.as_bytes();
    let mut i = start;
    if i >= bytes.len() {
        return bytes.len();
    }
    match bytes[i] {
        b'{' | b'[' => {
            let mut depth = 0usize;
            let mut in_str = false;
            let mut escaped = false;
            while i < bytes.len() {
                let b = bytes[i];
                if in_str {
                    if escaped {
                        escaped = false;
                    } else if b == b'\\' {
                        escaped = true;
                    } else if b == b'"' {
                        in_str = false;
                    }
                } else {
                    match b {
                        b'"' => in_str = true,
                        b'{' | b'[' => depth += 1,
                        b'}' | b']' => {
                            depth = depth.saturating_sub(1);
                            if depth == 0 {
                                return i + 1;
                            }
                        }
                        _ => {}
                    }
                }
                i += 1;
            }
            bytes.len()
        }
        _ => {
            while i < bytes.len() && !matches!(bytes[i], b',' | b'}' | b']') {
                i += 1;
            }
            i
        }
    }
}

/// Extract top-level string fields from a potentially truncated streaming JSON object
/// (e.g. `{"think_nya":"...","game_content":"prose...` interrupted mid-stream).
pub(super) fn extract_partial_json_string_fields(raw: &str) -> Vec<(String, String)> {
    let mut fields = Vec::new();
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b'{' {
        return fields;
    }
    i += 1;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] == b'}' {
            break;
        }
        if bytes[i] != b'"' {
            break;
        }
        let (key, after_key) = decode_partial_json_string(raw, i + 1);
        i = after_key;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b':' {
            // Key itself was truncated before `:`.
            break;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if bytes[i] == b'"' {
            let (val, after_val) = decode_partial_json_string(raw, i + 1);
            fields.push((key, val));
            i = after_val;
        } else {
            i = skip_partial_json_non_string_value(raw, i);
        }
    }
    fields
}

pub(super) fn fallback_extract_tool_call_text(calls: &[Value]) -> String {
    let mut parts = Vec::new();
    for call in calls {
        let raw_args = call
            .get("arguments")
            .or_else(|| call.pointer("/function/arguments"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(raw_args) {
            for &(key, tag) in FALLBACK_TOOL_CALL_FIELDS {
                if let Some(val) = map.get(key).and_then(Value::as_str) {
                    let wrapped = wrap_fallback_tool_field(val, tag);
                    if !wrapped.is_empty() {
                        parts.push(wrapped);
                    }
                }
            }
        } else {
            let trimmed = raw_args.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.starts_with('{') {
                // Mid-stream cancelled / truncated JSON tool-call arguments: extract decoded
                // string fields cleanly and never leak raw JSON syntax into raw_output/beats.
                let partial_fields = extract_partial_json_string_fields(trimmed);
                for &(key, tag) in FALLBACK_TOOL_CALL_FIELDS {
                    if let Some((_, val)) = partial_fields.iter().find(|(k, _)| k == key) {
                        let wrapped = wrap_fallback_tool_field(val, tag);
                        if !wrapped.is_empty() {
                            parts.push(wrapped);
                        }
                    }
                }
            } else {
                parts.push(trimmed.to_string());
            }
        }
    }
    parts.join("\n\n")
}

pub(super) fn api_type_to_st_completion_source(api: ProviderApiType) -> &'static str {
    match api {
        ProviderApiType::Gemini | ProviderApiType::VertexAi => "makersuite",
        ProviderApiType::Anthropic => "claude",
        _ => "openai",
    }
}

#[derive(Debug, Clone, Default)]
pub struct TheaterPreparedRequestOverride {
    pub messages: Option<Vec<Value>>,
    pub extras: Option<TheaterRequestExtras>,
    pub storage_mutations: BTreeMap<String, Option<String>>,
    pub chat_metadata_update: Option<serde_json::Map<String, Value>>,
    pub chat_extra_updates: BTreeMap<String, serde_json::Map<String, Value>>,
    pub defer_output_preprocess: bool,
    pub prepare_token: Option<String>,
    pub script_ms: Option<u64>,
    pub spreset_messages: Option<Vec<PromptTraceMessage>>,
}

pub(super) struct CachedPreparedTurn {
    pub session_id: String,
    pub mode: String,
    pub parent_id: Option<String>,
    pub context_fingerprint: String,
    pub assembled: crate::service::performance::AssembledPrompt,
    pub prompt_assemble_ms: u64,
    pub initial_local_vars: BTreeMap<String, String>,
    pub local_vars: BTreeMap<String, String>,
    pub initial_global_vars: BTreeMap<String, String>,
    pub global_vars: BTreeMap<String, String>,
    pub lorebook_state: LorebookTemporalState,
    pub created_at: std::time::Instant,
}

pub(super) fn parse_prepared_request_override(payload: &Value) -> Option<TheaterPreparedRequestOverride> {
    let prep = payload.get("prepared_request").and_then(Value::as_object);
    let defer = payload
        .get("defer_output_preprocess")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let storage_mutations: BTreeMap<String, Option<String>> = payload
        .get("storage_mutations")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    let mut chat_metadata_update = payload
        .get("chat_metadata")
        .and_then(Value::as_object)
        .cloned();
    let mut chat_extra_updates: BTreeMap<String, serde_json::Map<String, Value>> = payload
        .get("chat_extra_updates")
        .and_then(Value::as_object)
        .map(|obj| {
            obj.iter()
                .filter_map(|(k, v)| v.as_object().map(|m| (k.clone(), m.clone())))
                .collect()
        })
        .unwrap_or_default();
    if let Some(ref mut meta_map) = chat_metadata_update {
        if let Some(tunneled) = meta_map
            .remove("__elaina_chat_extra_updates__")
            .and_then(|v| v.as_object().cloned())
        {
            for (k, v) in tunneled {
                if let Some(extra_obj) = v.as_object() {
                    chat_extra_updates.entry(k).or_insert_with(|| extra_obj.clone());
                }
            }
        }
        let meta_unchanged = meta_map
            .remove("__elaina_meta_unchanged__")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if meta_unchanged {
            chat_metadata_update = None;
        }
    }
    let prepare_token = payload
        .get("prepare_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let script_ms = payload
        .get("script_ms")
        .or_else(|| payload.get("scriptMs"))
        .or_else(|| {
            prep.and_then(|p| p.get("script_ms").or_else(|| p.get("scriptMs")))
        })
        .and_then(Value::as_u64);
    let spreset_messages = payload
        .get("spreset_messages")
        .or_else(|| payload.get("spresetMessages"))
        .or_else(|| {
            prep.and_then(|p| {
                p.get("spreset_messages")
                    .or_else(|| p.get("spresetMessages"))
            })
        })
        .and_then(Value::as_array)
        .map(|arr| parse_trace_messages_from_value(arr, "spreset"))
        .filter(|v| !v.is_empty());

    if prep.is_none()
        && !defer
        && storage_mutations.is_empty()
        && chat_metadata_update.is_none()
        && chat_extra_updates.is_empty()
        && prepare_token.is_none()
        && script_ms.is_none()
        && spreset_messages.is_none()
    {
        return None;
    }

    let mut out = TheaterPreparedRequestOverride {
        messages: None,
        extras: None,
        storage_mutations,
        chat_metadata_update,
        chat_extra_updates,
        defer_output_preprocess: defer,
        prepare_token,
        script_ms,
        spreset_messages,
    };
    if let Some(obj) = prep {
        if let Some(arr) = obj.get("messages").and_then(Value::as_array) {
            if !arr.is_empty() {
                out.messages = Some(arr.clone());
            }
        }
        let tools = obj.get("tools").and_then(Value::as_array).cloned();
        let tool_choice = obj.get("tool_choice").cloned().filter(|v| !v.is_null());
        let tool_config = obj
            .get("toolConfig")
            .or_else(|| obj.get("tool_config"))
            .cloned()
            .filter(|v| !v.is_null());
        let response_format = obj.get("response_format").cloned().filter(|v| !v.is_null());
        let json_schema = obj.get("json_schema").cloned().filter(|v| !v.is_null());
        let explicit_effort_cleared = obj
            .get("reasoning_effort_cleared")
            .or_else(|| obj.get("__elaina_reasoning_effort_cleared"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let (reasoning_effort, reasoning_effort_cleared) = match obj.get("reasoning_effort") {
            Some(Value::String(s)) => {
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    (None, true)
                } else {
                    (Some(trimmed.to_string()), false)
                }
            }
            Some(Value::Null) => (None, true),
            Some(_) => (None, explicit_effort_cleared),
            None => {
                // `prepare_turn` populates `request.reasoning_effort` alongside `model` and
                // `chat_completion_source` whenever the preset defines `reasoning_effort`.
                // When a full prepared request comes back without `reasoning_effort` (e.g.
                // Meowssiah FRP executing `delete request.reasoning_effort`), treat it as
                // explicitly cleared so `apply_sampling_params` does not re-inject it.
                let is_full_prepared_request = obj.contains_key("chat_completion_source")
                    || obj.contains_key("model")
                    || out.prepare_token.is_some();
                (None, explicit_effort_cleared || is_full_prepared_request)
            }
        };
        let stop: Vec<String> = match obj.get("stop") {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect(),
            Some(Value::String(s)) if !s.is_empty() => vec![s.clone()],
            _ => Vec::new(),
        };
        let temperature = obj
            .get("temperature")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite());
        let top_p = obj
            .get("top_p")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite());
        let top_k = obj
            .get("top_k")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
            .filter(|&v| v > 0);
        let max_tokens = obj
            .get("max_tokens")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
            .filter(|&v| v > 0);
        let frequency_penalty = obj
            .get("frequency_penalty")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite());
        let presence_penalty = obj
            .get("presence_penalty")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite());
        let repetition_penalty = obj
            .get("repetition_penalty")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v > 0.0);
        let min_p = obj
            .get("min_p")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v > 0.0 && *v <= 1.0);
        if tools.is_some()
            || tool_choice.is_some()
            || tool_config.is_some()
            || response_format.is_some()
            || json_schema.is_some()
            || reasoning_effort.is_some()
            || reasoning_effort_cleared
            || !stop.is_empty()
            || temperature.is_some()
            || top_p.is_some()
            || top_k.is_some()
            || max_tokens.is_some()
            || frequency_penalty.is_some()
            || presence_penalty.is_some()
            || repetition_penalty.is_some()
            || min_p.is_some()
        {
            out.extras = Some(TheaterRequestExtras {
                tools,
                tool_choice,
                tool_config,
                response_format,
                json_schema,
                reasoning_effort,
                reasoning_effort_cleared,
                stop,
                temperature,
                top_p,
                top_k,
                max_tokens,
                frequency_penalty,
                presence_penalty,
                repetition_penalty,
                min_p,
            });
        }
    }
    Some(out)
}

pub(super) struct PendingSendFinalization {
    pub(super) session_id: String,
    pub(super) preset_id: String,
    pub(super) generation_type: String,
    pub(super) user_text: String,
    pub(super) user_attachments: Vec<String>,
    pub(super) turn_id: String,
    pub(super) session: TheaterSession,
    pub(super) card: CharacterCard,
    pub(super) preset: TheaterPreset,
    pub(super) model_profile: Option<TheaterModelProfile>,
    pub(super) effective_parent_id: Option<String>,
    pub(super) effective_provider: String,
    pub(super) effective_model: String,
    pub(super) voice_lang: String,
    pub(super) context_turns: Vec<TheaterTurn>,
    pub(super) branch_memory_tables: Vec<TheaterMemoryTable>,
    pub(super) initial_local_vars: BTreeMap<String, String>,
    pub(super) local_vars: BTreeMap<String, String>,
    pub(super) initial_global_vars: BTreeMap<String, String>,
    pub(super) global_vars: BTreeMap<String, String>,
    pub(super) chat_metadata_update: Option<serde_json::Map<String, Value>>,
    pub(super) chat_extra_updates: BTreeMap<String, serde_json::Map<String, Value>>,
    pub(super) pending_storage_mutations: BTreeMap<String, Option<String>>,
    pub(super) next_history_window_anchor_node_id: Option<String>,
    pub(super) lorebook_state: LorebookTemporalState,
    pub(super) merged_regex: Vec<RegexScript>,
    pub(super) final_trace: PromptAssemblyTrace,
    pub(super) lore_matched_count: usize,
    pub(super) prompt_chars: usize,
    pub(super) reasoning_raw: String,
    pub(super) latest_usage: Option<Value>,
    pub(super) ttft_ms: u64,
    pub(super) first_prose_ms: Option<u64>,
    pub(super) prompt_assemble_ms: Option<u64>,
    pub(super) script_ms: Option<u64>,
    pub(super) total_ms: u64,
    pub(super) gen_ms: u64,
    pub(super) stream_warning: Option<String>,
    pub(super) user_cancelled: bool,
    pub(super) emitted_beats: Vec<StageBeat>,
    pub(super) sparks: Vec<String>,
    pub(super) next_scene_tag: Option<String>,
    pub(super) next_lighting: Option<String>,
    pub(super) next_bgm_mood: Option<String>,
    pub(super) next_bg_path: Option<String>,
    pub(super) scene_status: Option<String>,
    pub(super) scene_task_triggered: bool,
    pub(super) forbidden_owned: Vec<String>,
    pub(super) fallback_tool_calls: Vec<Value>,
    pub(super) raw_fallback_text: String,
}

pub(super) struct PendingContinueFinalization {
    pub(super) session_id: String,
    pub(super) preset_id: String,
    pub(super) turn_id: String,
    pub(super) session: TheaterSession,
    pub(super) target_node: TheaterStoryNode,
    pub(super) card: CharacterCard,
    pub(super) model_profile: Option<TheaterModelProfile>,
    pub(super) effective_provider: String,
    pub(super) effective_model: String,
    pub(super) voice_lang: String,
    pub(super) existing_prose: String,
    pub(super) existing_thinking: Option<String>,
    pub(super) context_turns: Vec<TheaterTurn>,
    pub(super) branch_memory_tables: Vec<TheaterMemoryTable>,
    pub(super) initial_local_vars: BTreeMap<String, String>,
    pub(super) local_vars: BTreeMap<String, String>,
    pub(super) initial_global_vars: BTreeMap<String, String>,
    pub(super) global_vars: BTreeMap<String, String>,
    pub(super) chat_metadata_update: Option<serde_json::Map<String, Value>>,
    pub(super) chat_extra_updates: BTreeMap<String, serde_json::Map<String, Value>>,
    pub(super) pending_storage_mutations: BTreeMap<String, Option<String>>,
    pub(super) next_history_window_anchor_node_id: Option<String>,
    pub(super) lorebook_state: LorebookTemporalState,
    pub(super) merged_regex: Vec<RegexScript>,
    pub(super) final_trace: PromptAssemblyTrace,
    pub(super) prompt_chars: usize,
    pub(super) reasoning_raw: String,
    pub(super) latest_usage: Option<Value>,
    pub(super) ttft_ms: u64,
    pub(super) first_prose_ms: Option<u64>,
    pub(super) prompt_assemble_ms: Option<u64>,
    pub(super) script_ms: Option<u64>,
    pub(super) total_ms: u64,
    pub(super) gen_ms: u64,
    pub(super) continue_warning: Option<String>,
    pub(super) user_cancelled: bool,
    pub(super) fallback_tool_calls: Vec<Value>,
    pub(super) raw_fallback_text: String,
}

pub(super) enum PendingTurnFinalization {
    Send(Box<PendingSendFinalization>),
    Continue(Box<PendingContinueFinalization>),
}

pub(super) struct PendingFinalizationEntry {
    pub(super) session_id: String,
    pub(super) payload: PendingTurnFinalization,
    pub(super) _flight_guard: SessionInFlightGuard,
    pub(super) created_at: std::time::Instant,
}

#[cfg(test)]
mod disk_persistence_tests {
    use super::*;

    #[test]
    fn session_disk_ref_omits_derived_turns_and_prompt_trace_and_hydrates_on_load() {
        let now = Utc::now().to_rfc3339();
        let stage_turn = TheaterTurn {
            id: "node_1".into(),
            role: "stage".into(),
            user_input: None,
            user_attachments: Vec::new(),
            beats: vec![StageBeat {
                schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                sequence: 1,
                surface: StageSurface::Theater,
                speaker_id: "Elaina".into(),
                display_text: "夜风拂过石桥。".into(),
                speech_text: String::new(),
                speech_language: "zh".into(),
                emotion: "calm".into(),
                motion: "none".into(),
                posture: None,
                pause_after_ms: 0,
                presence_level: PresenceLevel::L3Dialogue,
                camera: None,
                scene_directive: None,
                final_beat: true,
            }],
            suggested_actions: Vec::new(),
            background_path: None,
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: None,
            metrics: None,
            stat_data: None,
            raw_output: Some("夜风拂过石桥。".into()),
            extra: serde_json::Map::new(),
            created_at: now.clone(),
        };
        let mut sess = TheaterSession {
            id: "sess_disk_1".into(),
            title: "磁盘精简测试".into(),
            card_id: "card_1".into(),
            greeting_index: None,
            memory_scope: MemoryScope::Isolated,
            flowback_opt_in: false,
            current_scene_tag: Some("bridge".into()),
            current_lighting: None,
            current_bgm_mood: None,
            current_background_path: None,
            turns: vec![stage_turn.clone()],
            story_nodes: vec![TheaterStoryNode {
                id: "node_1".into(),
                parent_id: None,
                user_input: Some("你好".into()),
                user_attachments: vec!["Data/Theater/Attachments/sess_disk_1/sample.png".into()],
                stage_turn,
                stat_data: None,
                memory_tables: None,
                variables: None,
                lorebook_state: None,
                chat_metadata: None,
                extra: serde_json::Map::new(),
                content_revision: 0,
                created_at: now.clone(),
            }],
            active_leaf_id: Some("node_1".into()),
            preset_id: None,
            persona_id: None,
            user_name_override: None,
            author_note: String::new(),
            author_note_depth: 4,
            author_note_role: PromptRole::System,
            scene_constraints: Vec::new(),
            story_summary: String::new(),
            branch_summaries: BTreeMap::new(),
            chronicles: Vec::new(),
            memory_tables: Vec::new(),
            memory_table_enabled: false,
            memory_table_auto_extract: true,
            memory_table_update_mode: TheaterMemoryTableUpdateMode::Sidecar,
            compaction: TheaterCompactionSettings::default(),
            stream_output: true,
            drawing: TheaterDrawingConfig::default(),
            provider_override: None,
            model_override: None,
            worldbook_ids: Vec::new(),
            variables: BTreeMap::new(),
            chat_metadata: serde_json::Map::new(),
            hidden_turn_ids: Vec::new(),
            history_window_anchor_node_id: None,
            branch_history_window_anchors: BTreeMap::new(),
            persona_analyzer_enabled: false,
            persona_analyzer_config: None,
            branch_persona_dossiers: BTreeMap::new(),
            mind_journal: None,
            resource_ledger: None,
            universal_status_config: None,
            branch_universal_states: BTreeMap::new(),
            world_inference_enabled: false,
            play_mode: TheaterPlayMode::default(),
            budget_tier: TheaterBudgetTier::default(),
            guest_card_ids: vec!["guest_1".into()],
            speaker_voice_map: BTreeMap::from([("酒保".into(), "zm_yunxi".into())]),
            prompt_injections: Vec::new(),
            last_prompt_trace: Some(PromptAssemblyTrace {
                preset_id: "p1".into(),
                preset_name: "P".into(),
                output_mode: OutputProtocolMode::DirectNarrative,
                total_chars: 100,
                estimated_tokens: 50,
                context_budget_tokens: 4000,
                output_reserve_tokens: None,
                history_turns_included: 1,
                lorebook_hits: Vec::new(),
                applied_regex_names: Vec::new(),
                warnings: Vec::new(),
                messages: Vec::new(),
                spreset_messages: None,
                dispatched_messages: Some(vec![PromptTraceMessage {
                    role: "user".into(),
                    source: "current_input".into(),
                    content: "你好".into(),
                }]),
                dispatched_meta: None,
                prefix_diff: None,
                world_inference_trace: None,
                runtime_status: None,
                episodic_continuity: None,
                memory_audit: None,
            }),
            updated_at: now,
        };
        sess.rebuild_active_turns();
        assert_eq!(sess.turns.len(), 2);

        let disk_json = serde_json::to_value(TheaterSessionDiskRef::from_session(&sess)).unwrap();
        assert!(disk_json.get("turns").is_none(), "derived turns must be omitted on disk");
        assert!(
            disk_json.get("lastPromptTrace").is_none(),
            "lastPromptTrace must be omitted on disk"
        );

        let mut loaded: TheaterSession = serde_json::from_value(disk_json).unwrap();
        assert!(loaded.turns.is_empty());
        loaded.ensure_story_tree();
        assert_eq!(loaded.turns.len(), 2);
        assert_eq!(loaded.turns[0].user_input.as_deref(), Some("你好"));
        assert_eq!(
            loaded.turns[0].user_attachments,
            vec!["Data/Theater/Attachments/sess_disk_1/sample.png".to_string()]
        );
        assert_eq!(loaded.guest_card_ids, vec!["guest_1".to_string()]);
        assert_eq!(
            loaded.speaker_voice_map.get("酒保").map(String::as_str),
            Some("zm_yunxi")
        );
        assert_eq!(loaded.turns[1].id, "node_1");
    }

    #[test]
    fn safe_entity_filename_avoids_truncation_collisions_and_windows_reserved_names() {
        let prefix = "a".repeat(48);
        let id_a = format!("{prefix}_alpha_suffix");
        let id_b = format!("{prefix}_beta_suffix");
        assert!(id_a.len() <= 64 && id_b.len() <= 64);
        let f_a = safe_entity_filename(&id_a);
        let f_b = safe_entity_filename(&id_b);
        assert_ne!(
            f_a, f_b,
            "IDs of length 49..=64 sharing a 48-char prefix must not collide: {f_a} vs {f_b}"
        );

        // Short exact-safe ID stays human-readable without hash suffix.
        assert_eq!(safe_entity_filename("card_elaina_01"), "card_elaina_01.json");

        // Windows reserved device stems must be prefixed and hashed regardless of case or extension.
        for reserved in ["CON", "con", "PRN", "aux", "NUL", "COM1", "com9", "LPT1", "lpt9", "CON.foo"] {
            let f = safe_entity_filename(reserved);
            assert!(
                f.starts_with('_') && f.ends_with(".json"),
                "reserved ID '{reserved}' must be safely prefixed & hashed, got '{f}'"
            );
            assert!(!is_windows_reserved_stem(f.strip_suffix(".json").unwrap()));
        }
    }

    #[test]
    fn rebuild_active_turns_resets_stale_branch_state_when_active_path_has_no_snapshots() {
        let now = Utc::now().to_rfc3339();
        let stage_turn = TheaterTurn {
            id: "root".into(),
            role: "stage".into(),
            user_input: None,
            user_attachments: Vec::new(),
            beats: Vec::new(),
            suggested_actions: Vec::new(),
            background_path: None,
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: None,
            metrics: None,
            stat_data: None,
            raw_output: None,
            extra: serde_json::Map::new(),
            created_at: now.clone(),
        };
        let mut stale_tables = default_theater_memory_tables();
        stale_tables[0].rows.push(vec!["deleted_branch_row".into()]);
        let mut stale_vars = BTreeMap::new();
        stale_vars.insert("branch_key".into(), "stale_value".into());

        let mut sess = TheaterSession {
            id: "sess_reset_test".into(),
            title: "t".into(),
            card_id: "c".into(),
            greeting_index: None,
            memory_scope: MemoryScope::Isolated,
            flowback_opt_in: false,
            current_scene_tag: None,
            current_lighting: None,
            current_bgm_mood: None,
            current_background_path: None,
            turns: Vec::new(),
            story_nodes: vec![TheaterStoryNode {
                id: "root".into(),
                parent_id: None,
                user_input: None,
                user_attachments: Vec::new(),
                stage_turn,
                stat_data: None,
                memory_tables: None,
                variables: None,
                lorebook_state: None,
                chat_metadata: None,
                extra: serde_json::Map::new(),
                content_revision: 0,
                created_at: now.clone(),
            }],
            active_leaf_id: Some("root".into()),
            preset_id: None,
            persona_id: None,
            user_name_override: None,
            author_note: String::new(),
            author_note_depth: 4,
            author_note_role: PromptRole::System,
            scene_constraints: Vec::new(),
            story_summary: "stale summary from deleted branch".into(),
            branch_summaries: BTreeMap::new(),
            chronicles: Vec::new(),
            memory_tables: stale_tables,
            memory_table_enabled: true,
            memory_table_auto_extract: true,
            memory_table_update_mode: TheaterMemoryTableUpdateMode::Sidecar,
            compaction: TheaterCompactionSettings::default(),
            stream_output: true,
            drawing: TheaterDrawingConfig::default(),
            provider_override: None,
            model_override: None,
            worldbook_ids: Vec::new(),
            variables: stale_vars,
            chat_metadata: serde_json::Map::new(),
            hidden_turn_ids: Vec::new(),
            history_window_anchor_node_id: None,
            branch_history_window_anchors: BTreeMap::new(),
            persona_analyzer_enabled: false,
            persona_analyzer_config: None,
            branch_persona_dossiers: BTreeMap::new(),
            mind_journal: None,
            resource_ledger: None,
            universal_status_config: None,
            branch_universal_states: BTreeMap::new(),
            world_inference_enabled: false,
            play_mode: TheaterPlayMode::default(),
            budget_tier: TheaterBudgetTier::default(),
            guest_card_ids: Vec::new(),
            speaker_voice_map: BTreeMap::new(),
            prompt_injections: Vec::new(),
            last_prompt_trace: None,
            updated_at: now,
        };

        sess.rebuild_active_turns();
        assert!(sess.story_summary.is_empty(), "stale story_summary must be cleared");
        assert!(sess.variables.is_empty(), "stale variables must be cleared");
        assert!(
            sess.memory_tables.iter().all(|t| t.rows.is_empty()),
            "stale memory_tables rows must be reset to clean defaults"
        );
    }

    #[test]
    fn fallback_extract_tool_call_text_recovers_partial_json_mid_stream() {
        // 1. Mid-stream truncated JSON with escaped quotes, newlines, and trailing backslash
        let truncated_call = json!({
            "id": "call_1",
            "name": "soliumbra_reply",
            "arguments": "{\"think_nya\":\"先想一想\\n下一步\",\"game_content\":\"夜风微凉，她轻声说：\\\"别回头。\\\"\\n接着推开门\\"
        });
        let extracted = fallback_extract_tool_call_text(&[truncated_call]);
        assert!(
            extracted.contains("<think_nya>\n先想一想\n下一步\n</think_nya>"),
            "decoded think_nya must be preserved: {extracted}"
        );
        assert!(
            extracted.contains("<game>\n夜风微凉，她轻声说：\"别回头。\"\n接着推开门\n</game>"),
            "truncated game_content must unescape cleanly without trailing backslash: {extracted}"
        );
        assert!(
            !extracted.contains("\"game_content\""),
            "must never leak raw truncated JSON syntax: {extracted}"
        );

        // 2. Truncated right inside the key name before any value -> returns empty, never raw JSON
        let early_truncated = json!({
            "id": "call_2",
            "arguments": "{\"think_"
        });
        assert!(
            fallback_extract_tool_call_text(&[early_truncated]).is_empty(),
            "early truncated JSON key must not leak raw JSON"
        );

        // 3. Truncated `reply` / `text` with \uXXXX escapes
        let reply_truncated = json!({
            "arguments": "{\"meta\":{\"k\":1},\"reply\":\"Hello \\u4e16\\u754c\\nline2"
        });
        assert_eq!(
            fallback_extract_tool_call_text(&[reply_truncated]),
            "Hello 世界\nline2"
        );
    }

    #[test]
    fn parse_prepared_request_override_preserves_sampling_and_reasoning_effort_deletion() {
        // 1. Meowssiah FRP deletes `request.reasoning_effort` and mutates sampling params
        let payload = json!({
            "prepare_token": "prep_123",
            "prepared_request": {
                "model": "gemini-4-hydrogen",
                "chat_completion_source": "makersuite",
                "messages": [{"role": "user", "content": "hi"}],
                "temperature": 0.72,
                "top_p": 0.88,
                "top_k": 32,
                "max_tokens": 6000,
                "frequency_penalty": 0.25,
                "presence_penalty": 0.3,
                "repetition_penalty": 1.08,
                "min_p": 0.04,
                "stop": ["</game>"]
            }
        });
        let ov = parse_prepared_request_override(&payload).expect("override parsed");
        let ex = ov.extras.expect("extras populated");
        assert!(
            ex.reasoning_effort_cleared,
            "missing reasoning_effort on full prepared_request must set reasoning_effort_cleared"
        );
        assert!(ex.reasoning_effort.is_none());
        assert_eq!(ex.temperature, Some(0.72));
        assert_eq!(ex.top_p, Some(0.88));
        assert_eq!(ex.top_k, Some(32));
        assert_eq!(ex.max_tokens, Some(6000));
        assert_eq!(ex.frequency_penalty, Some(0.25));
        assert_eq!(ex.presence_penalty, Some(0.3));
        assert_eq!(ex.repetition_penalty, Some(1.08));
        assert_eq!(ex.min_p, Some(0.04));
        assert_eq!(ex.stop, vec!["</game>".to_string()]);

        // 2. Explicit null or empty string clears reasoning_effort even on minimal payload
        let null_payload = json!({
            "prepared_request": {
                "messages": [{"role": "user", "content": "hi"}],
                "reasoning_effort": null
            }
        });
        let ov_null = parse_prepared_request_override(&null_payload).unwrap();
        assert!(ov_null.extras.unwrap().reasoning_effort_cleared);

        let empty_payload = json!({
            "prepared_request": {
                "messages": [{"role": "user", "content": "hi"}],
                "reasoning_effort": "  "
            }
        });
        let ov_empty = parse_prepared_request_override(&empty_payload).unwrap();
        assert!(ov_empty.extras.unwrap().reasoning_effort_cleared);

        // 3. Non-empty reasoning_effort stays intact and cleared == false
        let kept_payload = json!({
            "prepared_request": {
                "model": "o3-mini",
                "messages": [{"role": "user", "content": "hi"}],
                "reasoning_effort": "medium"
            }
        });
        let ov_kept = parse_prepared_request_override(&kept_payload).unwrap();
        let ex_kept = ov_kept.extras.unwrap();
        assert!(!ex_kept.reasoning_effort_cleared);
        assert_eq!(ex_kept.reasoning_effort.as_deref(), Some("medium"));
    }

    #[test]
    fn stat_data_deduplicated_on_disk_and_hydrated_on_projection_and_legacy_backfill() {
        let now = Utc::now().to_rfc3339();
        let mvu = json!({ "hp": 100, "location": "钟楼广场" });
        let stage_turn = TheaterTurn {
            id: "node_mvu".into(),
            role: "stage".into(),
            user_input: None,
            user_attachments: Vec::new(),
            beats: Vec::new(),
            suggested_actions: Vec::new(),
            background_path: None,
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: None,
            metrics: None,
            stat_data: Some(mvu.clone()),
            raw_output: Some("正文".into()),
            extra: serde_json::Map::new(),
            created_at: now.clone(),
        };
        let mut sess = TheaterSession {
            id: "sess_stat_dedup".into(),
            title: "stat_data dedup".into(),
            card_id: "card_1".into(),
            greeting_index: None,
            memory_scope: MemoryScope::Isolated,
            flowback_opt_in: false,
            current_scene_tag: None,
            current_lighting: None,
            current_bgm_mood: None,
            current_background_path: None,
            turns: Vec::new(),
            story_nodes: vec![TheaterStoryNode {
                id: "node_mvu".into(),
                parent_id: None,
                user_input: Some("查看状态".into()),
                user_attachments: Vec::new(),
                stage_turn,
                stat_data: Some(mvu.clone()),
                memory_tables: None,
                variables: None,
                lorebook_state: None,
                chat_metadata: None,
                extra: serde_json::Map::new(),
                content_revision: 0,
                created_at: now.clone(),
            }],
            active_leaf_id: Some("node_mvu".into()),
            preset_id: None,
            persona_id: None,
            user_name_override: None,
            author_note: String::new(),
            author_note_depth: 4,
            author_note_role: PromptRole::System,
            scene_constraints: Vec::new(),
            story_summary: String::new(),
            branch_summaries: BTreeMap::new(),
            chronicles: Vec::new(),
            memory_tables: Vec::new(),
            memory_table_enabled: false,
            memory_table_auto_extract: true,
            memory_table_update_mode: TheaterMemoryTableUpdateMode::Sidecar,
            compaction: TheaterCompactionSettings::default(),
            stream_output: true,
            drawing: TheaterDrawingConfig::default(),
            provider_override: None,
            model_override: None,
            worldbook_ids: Vec::new(),
            variables: BTreeMap::new(),
            chat_metadata: serde_json::Map::new(),
            hidden_turn_ids: Vec::new(),
            history_window_anchor_node_id: None,
            branch_history_window_anchors: BTreeMap::new(),
            persona_analyzer_enabled: false,
            persona_analyzer_config: None,
            branch_persona_dossiers: BTreeMap::new(),
            mind_journal: None,
            resource_ledger: None,
            universal_status_config: None,
            branch_universal_states: BTreeMap::new(),
            world_inference_enabled: false,
            play_mode: TheaterPlayMode::default(),
            budget_tier: TheaterBudgetTier::default(),
            guest_card_ids: Vec::new(),
            speaker_voice_map: BTreeMap::new(),
            prompt_injections: Vec::new(),
            last_prompt_trace: None,
            updated_at: now.clone(),
        };

        // 1. Disk view persists `statData` strictly on `storyNodes[0]`, never duplicated inside `stageTurn`.
        let disk_json = serde_json::to_value(TheaterSessionDiskRef::from_session(&sess)).unwrap();
        assert_eq!(disk_json["storyNodes"][0]["statData"], mvu);
        assert!(
            disk_json["storyNodes"][0]["stageTurn"].get("statData").is_none(),
            "stageTurn.statData must be omitted on disk when persisted via storyNodes"
        );

        // 2. Loading from deduplicated disk JSON hydrates `turns[1].stat_data` identically.
        let mut loaded: TheaterSession = serde_json::from_value(disk_json).unwrap();
        assert_eq!(loaded.story_nodes[0].stat_data, Some(mvu.clone()));
        assert_eq!(loaded.story_nodes[0].stage_turn.stat_data, None);
        loaded.ensure_story_tree();
        assert_eq!(loaded.turns.len(), 2);
        assert_eq!(loaded.turns[1].stat_data, Some(mvu.clone()));

        // 3. `prepare_for_storage()` strips redundant in-memory `stage_turn.stat_data` while projection still hydrates.
        sess.prepare_for_storage();
        assert_eq!(sess.story_nodes[0].stat_data, Some(mvu.clone()));
        assert_eq!(sess.story_nodes[0].stage_turn.stat_data, None);
        let projected = sess.turns_for_node_path(Some("node_mvu"));
        assert_eq!(projected[1].stat_data, Some(mvu.clone()));

        // 4. Legacy node with only `stage_turn.stat_data` backfills `node.stat_data` in `ensure_story_tree()`.
        let legacy_mvu = json!({ "gold": 42 });
        let mut legacy = sess.clone();
        legacy.turns.clear();
        legacy.story_nodes[0].stat_data = None;
        legacy.story_nodes[0].stage_turn.stat_data = Some(legacy_mvu.clone());
        legacy.ensure_story_tree();
        assert_eq!(legacy.story_nodes[0].stat_data, Some(legacy_mvu.clone()));
        assert_eq!(legacy.turns[1].stat_data, Some(legacy_mvu));
    }

    #[test]
    fn branch_chat_metadata_snapshot_isolation_and_roundtrip() {
        let now = Utc::now().to_rfc3339();
        let mk_node = |id: &str, parent: Option<&str>, meta: Option<serde_json::Map<String, Value>>| {
            TheaterStoryNode {
                id: id.into(),
                parent_id: parent.map(ToOwned::to_owned),
                user_input: None,
                user_attachments: Vec::new(),
                stage_turn: TheaterTurn {
                    id: id.into(),
                    role: "stage".into(),
                    user_input: None,
                    user_attachments: Vec::new(),
                    beats: Vec::new(),
                    suggested_actions: Vec::new(),
                    background_path: None,
                    cg_path: None,
                    cg_prompt: None,
                    inline_illustrations: Vec::new(),
                    thinking_text: None,
                    metrics: None,
                    stat_data: None,
                    raw_output: None,
                    extra: serde_json::Map::new(),
                    created_at: now.clone(),
                },
                stat_data: None,
                memory_tables: None,
                variables: None,
                lorebook_state: None,
                chat_metadata: meta,
                extra: serde_json::Map::new(),
                content_revision: 0,
                created_at: now.clone(),
            }
        };

        let meta_a = serde_json::Map::from_iter([("route".into(), json!("A"))]);
        let meta_b = serde_json::Map::from_iter([("route".into(), json!("B"))]);
        let mut sess = TheaterSession {
            id: "sess_meta_branch".into(),
            title: "meta".into(),
            card_id: "card_1".into(),
            greeting_index: None,
            memory_scope: MemoryScope::Isolated,
            flowback_opt_in: false,
            current_scene_tag: None,
            current_lighting: None,
            current_bgm_mood: None,
            current_background_path: None,
            turns: Vec::new(),
            story_nodes: vec![
                mk_node("root", None, None),
                mk_node("branch_a", Some("root"), Some(meta_a.clone())),
                mk_node("branch_b", Some("root"), Some(meta_b.clone())),
            ],
            active_leaf_id: Some("branch_a".into()),
            preset_id: None,
            persona_id: None,
            user_name_override: None,
            author_note: String::new(),
            author_note_depth: 4,
            author_note_role: PromptRole::System,
            scene_constraints: Vec::new(),
            story_summary: String::new(),
            branch_summaries: BTreeMap::new(),
            chronicles: Vec::new(),
            memory_tables: Vec::new(),
            memory_table_enabled: false,
            memory_table_auto_extract: true,
            memory_table_update_mode: TheaterMemoryTableUpdateMode::Sidecar,
            compaction: TheaterCompactionSettings::default(),
            stream_output: true,
            drawing: TheaterDrawingConfig::default(),
            provider_override: None,
            model_override: None,
            worldbook_ids: Vec::new(),
            variables: BTreeMap::new(),
            chat_metadata: serde_json::Map::new(),
            hidden_turn_ids: Vec::new(),
            history_window_anchor_node_id: None,
            branch_history_window_anchors: BTreeMap::new(),
            persona_analyzer_enabled: false,
            persona_analyzer_config: None,
            branch_persona_dossiers: BTreeMap::new(),
            mind_journal: None,
            resource_ledger: None,
            universal_status_config: None,
            branch_universal_states: BTreeMap::new(),
            world_inference_enabled: false,
            play_mode: TheaterPlayMode::default(),
            budget_tier: TheaterBudgetTier::default(),
            guest_card_ids: Vec::new(),
            speaker_voice_map: BTreeMap::new(),
            prompt_injections: Vec::new(),
            last_prompt_trace: None,
            updated_at: now,
        };

        sess.rebuild_active_turns();
        assert_eq!(sess.chat_metadata, meta_a);

        // Switching to branch B swaps metadata cleanly; switching back to root resets to empty.
        sess.active_leaf_id = Some("branch_b".into());
        sess.rebuild_active_turns();
        assert_eq!(sess.chat_metadata, meta_b);
        assert!(sess.resolve_branch_chat_metadata(Some("root")).is_empty());

        // Disk serialization preserves `chatMetadata` on nodes and roundtrips cleanly.
        let disk = serde_json::to_value(TheaterSessionDiskRef::from_session(&sess)).unwrap();
        assert!(disk["storyNodes"][0].get("chatMetadata").is_none());
        assert_eq!(disk["storyNodes"][1]["chatMetadata"]["route"], "A");
        assert_eq!(disk["storyNodes"][2]["chatMetadata"]["route"], "B");
        let reloaded: TheaterSession = serde_json::from_value(disk).unwrap();
        assert_eq!(reloaded.resolve_branch_chat_metadata(Some("branch_a")), meta_a);
        assert_eq!(reloaded.resolve_branch_chat_metadata(Some("branch_b")), meta_b);
    }

    #[test]
    fn path_node_refs_handles_small_large_cycles_missing_and_duplicate_ids() {
        let mk_node = |id: &str, parent_id: Option<&str>, text: &str| TheaterStoryNode {
            id: id.into(),
            parent_id: parent_id.map(ToOwned::to_owned),
            user_input: None,
            user_attachments: Vec::new(),
            stage_turn: TheaterTurn {
                id: id.into(),
                role: "stage".into(),
                user_input: None,
                user_attachments: Vec::new(),
                beats: vec![StageBeat {
                    schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                    sequence: 1,
                    surface: StageSurface::Theater,
                    speaker_id: "elaina".into(),
                    display_text: text.into(),
                    speech_text: String::new(),
                    speech_language: "zh".into(),
                    emotion: "calm".into(),
                    motion: "none".into(),
                    posture: None,
                    pause_after_ms: 0,
                    presence_level: Default::default(),
                    camera: None,
                    scene_directive: None,
                    final_beat: true,
                }],
                suggested_actions: Vec::new(),
                background_path: None,
                cg_path: None,
                cg_prompt: None,
                inline_illustrations: Vec::new(),
                thinking_text: None,
                metrics: None,
                stat_data: None,
                raw_output: None,
                extra: serde_json::Map::new(),
                created_at: "2026-12-26T00:00:00Z".into(),
            },
            stat_data: None,
            memory_tables: None,
            variables: None,
            lorebook_state: None,
            chat_metadata: None,
            extra: serde_json::Map::new(),
            content_revision: 0,
            created_at: "2026-12-26T00:00:00Z".into(),
        };

        let make_session = |nodes: Vec<TheaterStoryNode>| TheaterSession {
            id: "sess_path_refs".into(),
            title: "Path Refs Test".into(),
            card_id: "card_test".into(),
            greeting_index: Some(0),
            memory_scope: MemoryScope::Isolated,
            flowback_opt_in: false,
            current_scene_tag: None,
            current_lighting: None,
            current_bgm_mood: None,
            current_background_path: None,
            turns: Vec::new(),
            story_nodes: nodes,
            active_leaf_id: None,
            preset_id: None,
            persona_id: None,
            user_name_override: None,
            author_note: String::new(),
            author_note_depth: 4,
            author_note_role: PromptRole::System,
            scene_constraints: Vec::new(),
            story_summary: String::new(),
            branch_summaries: BTreeMap::new(),
            chronicles: Vec::new(),
            memory_tables: Vec::new(),
            memory_table_enabled: false,
            memory_table_auto_extract: true,
            memory_table_update_mode: TheaterMemoryTableUpdateMode::Sidecar,
            compaction: TheaterCompactionSettings::default(),
            stream_output: true,
            drawing: TheaterDrawingConfig::default(),
            provider_override: None,
            model_override: None,
            worldbook_ids: Vec::new(),
            variables: BTreeMap::new(),
            chat_metadata: serde_json::Map::new(),
            hidden_turn_ids: Vec::new(),
            history_window_anchor_node_id: None,
            branch_history_window_anchors: BTreeMap::new(),
            persona_analyzer_enabled: false,
            persona_analyzer_config: None,
            branch_persona_dossiers: BTreeMap::new(),
            mind_journal: None,
            resource_ledger: None,
            universal_status_config: None,
            branch_universal_states: BTreeMap::new(),
            world_inference_enabled: false,
            play_mode: TheaterPlayMode::default(),
            budget_tier: TheaterBudgetTier::default(),
            guest_card_ids: Vec::new(),
            speaker_voice_map: BTreeMap::new(),
            prompt_injections: Vec::new(),
            last_prompt_trace: None,
            updated_at: "2026-12-26T00:00:00Z".into(),
        };

        // 1. Small tree (<= 16): cycle guard, missing parent, duplicate-ID first-match.
        let small = make_session(vec![
            mk_node("cyc_a", Some("cyc_b"), "first_a"),
            mk_node("cyc_b", Some("cyc_a"), "b"),
            mk_node("dup", None, "first_dup"),
            mk_node("dup", Some("cyc_a"), "second_dup"),
            mk_node("orphan", Some("missing_parent"), "orphan"),
        ]);
        let cyc_ids: Vec<&str> = small
            .path_node_refs(Some("cyc_a"))
            .iter()
            .map(|n| n.id.as_str())
            .collect();
        assert_eq!(cyc_ids, vec!["cyc_b", "cyc_a"]);
        assert_eq!(
            small.path_node_refs(Some("dup"))[0].stage_turn.beats[0].display_text,
            "first_dup"
        );
        let orphan_ids: Vec<&str> = small
            .path_node_refs(Some("orphan"))
            .iter()
            .map(|n| n.id.as_str())
            .collect();
        assert_eq!(orphan_ids, vec!["orphan"]);
        assert!(small.path_node_refs(Some("nonexistent")).is_empty());
        assert!(small.path_node_refs(None).is_empty());

        // 2. Large tree (> 16 nodes): HashMap index path, branching, cycle guard, descendants.
        let mut nodes = Vec::new();
        for i in 0..32 {
            let pid = if i == 0 {
                None
            } else {
                Some(format!("n_{:02}", i - 1))
            };
            nodes.push(mk_node(&format!("n_{i:02}"), pid.as_deref(), "main"));
        }
        // Fork branch B at n_10 and add cycle nodes.
        nodes.push(mk_node("b_01", Some("n_10"), "branch_b_1"));
        nodes.push(mk_node("b_02", Some("b_01"), "branch_b_2"));
        nodes.push(mk_node("l_cyc_a", Some("l_cyc_b"), "la"));
        nodes.push(mk_node("l_cyc_b", Some("l_cyc_a"), "lb"));

        let large = make_session(nodes);
        let branch_b_refs = large.path_node_refs(Some("b_02"));
        let branch_b_owned = large.path_to_node(Some("b_02"));
        assert_eq!(branch_b_refs.len(), 13);
        assert_eq!(
            branch_b_refs.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(),
            branch_b_owned
                .iter()
                .map(|n| n.id.as_str())
                .collect::<Vec<_>>()
        );
        assert_eq!(branch_b_refs.first().map(|n| n.id.as_str()), Some("n_00"));
        assert_eq!(branch_b_refs.last().map(|n| n.id.as_str()), Some("b_02"));

        // Large-tree cycle guard
        let l_cyc_ids: Vec<&str> = large
            .path_node_refs(Some("l_cyc_a"))
            .iter()
            .map(|n| n.id.as_str())
            .collect();
        assert_eq!(l_cyc_ids, vec!["l_cyc_b", "l_cyc_a"]);

        // latest_descendant_of picks latest child appended (b_01 was appended after n_11 under n_10)
        assert_eq!(large.latest_descendant_of("n_10"), "b_02");
        assert_eq!(large.latest_descendant_of("n_11"), "n_31");

        // descendant_ids_of isolates branch_b from main sibling n_11..n_31
        let desc_b = large.descendant_ids_of("b_01");
        assert_eq!(desc_b, vec!["b_02".to_string()]);
    }

    #[test]
    fn serialize_preset_and_worldbook_for_ipc_slim_and_full_preserve_metadata_and_counts() {
        use crate::domain::stage::{
            LorebookPosition, PromptBlock, RegexPlacement, SPresetScriptHook, TavernHelperScript,
            TheaterSPresetConfig,
        };

        let mut preset = default_direct_narrative_preset();
        preset.id = "preset_heavy_test".into();
        preset.name = "重型社区预设".into();
        preset.version = "2.4.1".into();
        preset.scope_tag = "专卡配套".into();
        preset.tags = vec!["叙事".into(), "长文".into()];
        preset.builtin = false;
        preset.assistant_prefill = "PREFILL_TEXT".repeat(100);
        preset.prompts.push(PromptBlock {
            id: "blk_heavy".into(),
            name: "Heavy".into(),
            identifier: "heavy".into(),
            role: PromptRole::System,
            content: "很长的提示词正文".repeat(1500),
            enabled: true,
            marker: false,
            injection_position: crate::domain::stage::InjectionPosition::Relative,
            injection_depth: 0,
            injection_order: 200,
            forbid_overrides: false,
        });
        preset.regex_scripts.push(RegexScript {
            id: "rx_heavy".into(),
            name: "Heavy Regex".into(),
            enabled: true,
            find_regex: "/foo/g".into(),
            replace_string: "<div>skin</div>".repeat(500),
            placement: vec![RegexPlacement::AiOutput],
            markdown_only: true,
            prompt_only: false,
            run_on_edit: false,
            min_depth: None,
            max_depth: None,
            trim_strings: Vec::new(),
            substitute_regex: 0,
        });
        preset.tavern_helper_scripts.push(TavernHelperScript {
            id: "th_heavy".into(),
            name: "Helper".into(),
            content: "console.log('heavy');".repeat(400),
            info: String::new(),
            enabled: true,
            buttons: Vec::new(),
            data_json: None,
        });
        preset.spreset = Some(TheaterSPresetConfig {
            final_request_processing: SPresetScriptHook {
                enabled: true,
                script: "return request;".repeat(300),
            },
            ..Default::default()
        });

        let slim_preset = serialize_preset_for_ipc(&preset, true);
        let full_preset = serialize_preset_for_ipc(&preset, false);
        assert_eq!(slim_preset["slim"].as_bool(), Some(true));
        assert_eq!(full_preset["slim"].as_bool(), Some(false));
        assert_eq!(slim_preset["id"].as_str(), Some("preset_heavy_test"));
        assert_eq!(slim_preset["name"].as_str(), Some("重型社区预设"));
        assert_eq!(slim_preset["version"].as_str(), Some("2.4.1"));
        assert_eq!(slim_preset["scopeTag"].as_str(), Some("专卡配套"));
        assert_eq!(slim_preset["tags"].as_array().unwrap().len(), 2);
        assert_eq!(slim_preset["builtin"].as_bool(), Some(false));
        assert_eq!(
            slim_preset["promptCount"].as_u64(),
            Some(preset.prompts.len() as u64)
        );
        assert_eq!(slim_preset["regexCount"].as_u64(), Some(1));
        assert_eq!(slim_preset["helperScriptCount"].as_u64(), Some(1));
        assert_eq!(slim_preset["hasSpreset"].as_bool(), Some(true));
        assert!(slim_preset["prompts"].as_array().unwrap().is_empty());
        assert!(slim_preset["regexScripts"].as_array().unwrap().is_empty());
        assert!(slim_preset["tavernHelperScripts"].as_array().unwrap().is_empty());
        assert!(slim_preset.get("spreset").is_none());
        assert_eq!(
            full_preset["prompts"].as_array().unwrap().len(),
            preset.prompts.len()
        );
        assert_eq!(full_preset["regexScripts"].as_array().unwrap().len(), 1);
        assert_eq!(
            full_preset["tavernHelperScripts"].as_array().unwrap().len(),
            1
        );
        assert!(full_preset.get("spreset").is_some());
        assert!(
            serde_json::to_vec(&slim_preset).unwrap().len() * 10
                < serde_json::to_vec(&full_preset).unwrap().len()
        );

        let wb = Worldbook {
            id: "wb_heavy_test".into(),
            name: "重型世界书".into(),
            description: "世界观设定集".into(),
            scope_tag: "西幻".into(),
            tags: vec!["魔法".into()],
            enabled_globally: true,
            use_semantic: true,
            scan_depth: 12,
            max_entries: 16,
            max_chars: 18_000,
            entries: vec![
                LorebookEntry {
                    id: "e1".into(),
                    name: "条目一".into(),
                    keys: vec!["王都".into()],
                    secondary_keys: Vec::new(),
                    content: "王都历史设定正文".repeat(1200),
                    priority: 10,
                    order: 10,
                    position: LorebookPosition::AfterChar,
                    depth: 0,
                    role: PromptRole::System,
                    enabled: true,
                    constant: false,
                    selective: false,
                    use_regex: false,
                    recursive: false,
                    prevent_recursion: false,
                    case_sensitive: false,
                    match_whole_words: false,
                    scan_depth: None,
                    selective_logic: LorebookSelectiveLogic::AndAny,
                    exclude_recursion: false,
                    sticky: None,
                    cooldown: None,
                    delay: None,
                    use_probability: false,
                    probability: 100,
                    group: String::new(),
                    group_weight: 100,
                    outlet_name: None,
                    delay_until_recursion: None,
                    extensions: None,
                },
                LorebookEntry {
                    id: "e2".into(),
                    name: "条目二".into(),
                    keys: vec!["魔女".into()],
                    secondary_keys: Vec::new(),
                    content: "魔女协会规则".repeat(800),
                    priority: 20,
                    order: 20,
                    position: LorebookPosition::BeforeChar,
                    depth: 0,
                    role: PromptRole::System,
                    enabled: true,
                    constant: true,
                    selective: false,
                    use_regex: false,
                    recursive: false,
                    prevent_recursion: false,
                    case_sensitive: false,
                    match_whole_words: false,
                    scan_depth: None,
                    selective_logic: LorebookSelectiveLogic::AndAny,
                    exclude_recursion: false,
                    sticky: None,
                    cooldown: None,
                    delay: None,
                    use_probability: false,
                    probability: 100,
                    group: String::new(),
                    group_weight: 100,
                    outlet_name: None,
                    delay_until_recursion: None,
                    extensions: None,
                },
            ],
            updated_at: "2026-12-26T00:00:00Z".into(),
        };

        let slim_wb = serialize_worldbook_for_ipc(&wb, true);
        let full_wb = serialize_worldbook_for_ipc(&wb, false);
        assert_eq!(slim_wb["slim"].as_bool(), Some(true));
        assert_eq!(full_wb["slim"].as_bool(), Some(false));
        assert_eq!(slim_wb["id"].as_str(), Some("wb_heavy_test"));
        assert_eq!(slim_wb["name"].as_str(), Some("重型世界书"));
        assert_eq!(slim_wb["scopeTag"].as_str(), Some("西幻"));
        assert_eq!(slim_wb["enabledGlobally"].as_bool(), Some(true));
        assert_eq!(slim_wb["useSemantic"].as_bool(), Some(true));
        assert_eq!(slim_wb["scanDepth"].as_u64(), Some(12));
        assert_eq!(slim_wb["maxEntries"].as_u64(), Some(16));
        assert_eq!(slim_wb["maxChars"].as_u64(), Some(18_000));
        assert_eq!(slim_wb["entryCount"].as_u64(), Some(2));
        assert!(slim_wb["entries"].as_array().unwrap().is_empty());
        assert_eq!(full_wb["entryCount"].as_u64(), Some(2));
        assert_eq!(full_wb["entries"].as_array().unwrap().len(), 2);
        assert!(
            serde_json::to_vec(&slim_wb).unwrap().len() * 10
                < serde_json::to_vec(&full_wb).unwrap().len()
        );
    }

    #[test]
    fn serialize_session_for_ipc_deduplicates_tree_turns_and_preserves_legacy_turns() {
        let mk_stage_turn = |id: &str, text: &str| TheaterTurn {
            id: id.into(),
            role: "stage".into(),
            user_input: None,
            user_attachments: Vec::new(),
            beats: vec![StageBeat {
                schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                sequence: 1,
                surface: StageSurface::Theater,
                speaker_id: "elaina".into(),
                display_text: text.into(),
                speech_text: String::new(),
                speech_language: "zh".into(),
                emotion: "calm".into(),
                motion: "none".into(),
                posture: None,
                pause_after_ms: 0,
                presence_level: Default::default(),
                camera: None,
                scene_directive: None,
                final_beat: true,
            }],
            suggested_actions: Vec::new(),
            background_path: None,
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: None,
            metrics: None,
            stat_data: Some(json!({ "hp": 88, "stale": true })),
            raw_output: Some(text.into()),
            extra: serde_json::Map::new(),
            created_at: "2026-12-26T00:00:00Z".into(),
        };

        let mut tree_session = TheaterSession {
            id: "sess_tree".into(),
            title: "Tree Session".into(),
            card_id: BUILTIN_ELAINA_CARD_ID.into(),
            greeting_index: Some(0),
            memory_scope: MemoryScope::Isolated,
            flowback_opt_in: false,
            current_scene_tag: None,
            current_lighting: None,
            current_bgm_mood: None,
            current_background_path: None,
            turns: Vec::new(),
            story_nodes: vec![
                TheaterStoryNode {
                    id: "n0".into(),
                    parent_id: None,
                    user_input: None,
                    user_attachments: Vec::new(),
                    stage_turn: mk_stage_turn("n0", "开场白正文"),
                    stat_data: Some(json!({ "hp": 100 })),
                    memory_tables: None,
                    variables: None,
                    lorebook_state: None,
                    chat_metadata: None,
                    extra: serde_json::Map::new(),
                    content_revision: 0,
                    created_at: "2026-12-26T00:00:00Z".into(),
                },
                TheaterStoryNode {
                    id: "n1".into(),
                    parent_id: Some("n0".into()),
                    user_input: Some("你好".into()),
                    user_attachments: Vec::new(),
                    stage_turn: mk_stage_turn("n1", "第二幕回复"),
                    stat_data: None,
                    memory_tables: None,
                    variables: None,
                    lorebook_state: None,
                    chat_metadata: None,
                    extra: serde_json::Map::new(),
                    content_revision: 0,
                    created_at: "2026-12-26T00:01:00Z".into(),
                },
            ],
            active_leaf_id: Some("n1".into()),
            preset_id: None,
            persona_id: None,
            user_name_override: None,
            author_note: String::new(),
            author_note_depth: 4,
            author_note_role: PromptRole::System,
            scene_constraints: Vec::new(),
            story_summary: String::new(),
            branch_summaries: BTreeMap::new(),
            chronicles: Vec::new(),
            memory_tables: Vec::new(),
            memory_table_enabled: false,
            memory_table_auto_extract: true,
            memory_table_update_mode: TheaterMemoryTableUpdateMode::Sidecar,
            compaction: TheaterCompactionSettings::default(),
            stream_output: true,
            drawing: TheaterDrawingConfig::default(),
            provider_override: None,
            model_override: None,
            worldbook_ids: Vec::new(),
            variables: BTreeMap::new(),
            chat_metadata: serde_json::Map::new(),
            hidden_turn_ids: Vec::new(),
            history_window_anchor_node_id: None,
            branch_history_window_anchors: BTreeMap::new(),
            persona_analyzer_enabled: false,
            persona_analyzer_config: None,
            branch_persona_dossiers: BTreeMap::new(),
            mind_journal: None,
            resource_ledger: None,
            universal_status_config: None,
            branch_universal_states: BTreeMap::new(),
            world_inference_enabled: false,
            play_mode: TheaterPlayMode::default(),
            budget_tier: TheaterBudgetTier::default(),
            guest_card_ids: Vec::new(),
            speaker_voice_map: BTreeMap::new(),
            prompt_injections: Vec::new(),
            last_prompt_trace: None,
            updated_at: "2026-12-26T00:01:00Z".into(),
        };
        tree_session.rebuild_active_turns();
        assert_eq!(tree_session.turns.len(), 3);

        let ipc_tree = serialize_session_for_ipc(&tree_session).unwrap();
        assert_eq!(ipc_tree["turnsDerivedFromStoryNodes"].as_bool(), Some(true));
        assert!(ipc_tree["turns"].as_array().unwrap().is_empty());
        assert_eq!(ipc_tree["storyNodes"].as_array().unwrap().len(), 2);
        // Node 0 canonical stat_data kept on node and omitted from stageTurn.
        assert_eq!(ipc_tree["storyNodes"][0]["statData"], json!({ "hp": 100 }));
        assert!(ipc_tree["storyNodes"][0]["stageTurn"].get("statData").is_none());
        // Node 1 fallback stat_data lifted from stageTurn onto node.
        assert_eq!(
            ipc_tree["storyNodes"][1]["statData"],
            json!({ "hp": 88, "stale": true })
        );
        assert!(ipc_tree["storyNodes"][1]["stageTurn"].get("statData").is_none());

        // Legacy tree-less session must preserve turns verbatim with turnsDerivedFromStoryNodes = false.
        let mut legacy = tree_session.clone();
        legacy.id = "sess_legacy".into();
        legacy.story_nodes.clear();
        legacy.active_leaf_id = None;
        let ipc_legacy = serialize_session_for_ipc(&legacy).unwrap();
        assert_eq!(
            ipc_legacy["turnsDerivedFromStoryNodes"].as_bool(),
            Some(false)
        );
        assert_eq!(ipc_legacy["turns"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn serialize_session_for_ipc_strips_catgod_oracle_only_on_transport() {
        let shared_blob = json!({
            "kind": "shared_custom_meta",
            "payload": "y".repeat(700),
        });
        let oracle_blob = json!({
            "ledger": { "baseWiChunks": vec!["chunk".repeat(200); 8] },
            "updatedAt": 1_735_200_000,
        });

        let mut root_cm = serde_json::Map::new();
        root_cm.insert("catgod_oracle".into(), oracle_blob.clone());
        root_cm.insert("customRoot".into(), shared_blob.clone());

        let mut node0_cm = serde_json::Map::new();
        node0_cm.insert("catgod_oracle".into(), oracle_blob.clone());

        let mut node0_extra = serde_json::Map::new();
        node0_extra.insert("catgod_oracle".into(), oracle_blob.clone());
        node0_extra.insert("customExtra".into(), shared_blob.clone());

        let mut node0_turn_extra = serde_json::Map::new();
        node0_turn_extra.insert("catgod_oracle".into(), oracle_blob.clone());
        node0_turn_extra.insert("turnNote".into(), json!("keep-me"));

        let mut node1_cm = serde_json::Map::new();
        node1_cm.insert("catgod_oracle".into(), oracle_blob.clone());
        node1_cm.insert("nodeFlag".into(), json!(true));

        let mut node1_extra = serde_json::Map::new();
        node1_extra.insert("catgod_oracle".into(), oracle_blob.clone());

        let mk_turn = |id: &str, extra: serde_json::Map<String, Value>| TheaterTurn {
            id: id.into(),
            role: "stage".into(),
            user_input: None,
            user_attachments: Vec::new(),
            beats: vec![StageBeat {
                schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                sequence: 1,
                surface: StageSurface::Theater,
                speaker_id: "elaina".into(),
                display_text: format!("正文 {id}"),
                speech_text: String::new(),
                speech_language: "zh".into(),
                emotion: "calm".into(),
                motion: "none".into(),
                posture: None,
                pause_after_ms: 0,
                presence_level: Default::default(),
                camera: None,
                scene_directive: None,
                final_beat: true,
            }],
            suggested_actions: Vec::new(),
            background_path: None,
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: None,
            metrics: None,
            stat_data: None,
            raw_output: Some(format!("正文 {id}")),
            extra,
            created_at: "2026-12-26T00:00:00Z".into(),
        };

        let session = TheaterSession {
            id: "sess_catgod_ipc_strip".into(),
            title: "CatGod IPC Strip".into(),
            card_id: BUILTIN_ELAINA_CARD_ID.into(),
            greeting_index: Some(0),
            memory_scope: MemoryScope::Isolated,
            flowback_opt_in: false,
            current_scene_tag: None,
            current_lighting: None,
            current_bgm_mood: None,
            current_background_path: None,
            turns: Vec::new(),
            story_nodes: vec![
                TheaterStoryNode {
                    id: "n0".into(),
                    parent_id: None,
                    user_input: None,
                    user_attachments: Vec::new(),
                    stage_turn: mk_turn("n0", node0_turn_extra),
                    stat_data: Some(json!({ "hp": 100 })),
                    memory_tables: None,
                    variables: None,
                    lorebook_state: None,
                    chat_metadata: Some(node0_cm),
                    extra: node0_extra,
                    content_revision: 0,
                    created_at: "2026-12-26T00:00:00Z".into(),
                },
                TheaterStoryNode {
                    id: "n1".into(),
                    parent_id: Some("n0".into()),
                    user_input: Some("继续".into()),
                    user_attachments: Vec::new(),
                    stage_turn: mk_turn("n1", serde_json::Map::new()),
                    stat_data: Some(json!({ "hp": 95 })),
                    memory_tables: None,
                    variables: None,
                    lorebook_state: None,
                    chat_metadata: Some(node1_cm),
                    extra: node1_extra,
                    content_revision: 0,
                    created_at: "2026-12-26T00:01:00Z".into(),
                },
            ],
            active_leaf_id: Some("n1".into()),
            preset_id: None,
            persona_id: None,
            user_name_override: None,
            author_note: String::new(),
            author_note_depth: 4,
            author_note_role: PromptRole::System,
            scene_constraints: Vec::new(),
            story_summary: String::new(),
            branch_summaries: BTreeMap::new(),
            chronicles: Vec::new(),
            memory_tables: Vec::new(),
            memory_table_enabled: false,
            memory_table_auto_extract: true,
            memory_table_update_mode: TheaterMemoryTableUpdateMode::Sidecar,
            compaction: TheaterCompactionSettings::default(),
            stream_output: true,
            drawing: TheaterDrawingConfig::default(),
            provider_override: None,
            model_override: None,
            worldbook_ids: Vec::new(),
            variables: BTreeMap::new(),
            chat_metadata: root_cm,
            hidden_turn_ids: Vec::new(),
            history_window_anchor_node_id: None,
            branch_history_window_anchors: BTreeMap::new(),
            persona_analyzer_enabled: false,
            persona_analyzer_config: None,
            branch_persona_dossiers: BTreeMap::new(),
            mind_journal: None,
            resource_ledger: None,
            universal_status_config: None,
            branch_universal_states: BTreeMap::new(),
            world_inference_enabled: false,
            play_mode: TheaterPlayMode::default(),
            budget_tier: TheaterBudgetTier::default(),
            guest_card_ids: Vec::new(),
            speaker_voice_map: BTreeMap::new(),
            prompt_injections: Vec::new(),
            last_prompt_trace: None,
            updated_at: "2026-12-26T00:01:00Z".into(),
        };

        let ipc_val = serialize_session_for_ipc(&session).unwrap();
        // 1. `catgod_oracle` is omitted across root chatMetadata, storyNodes[*].chatMetadata,
        //    storyNodes[*].extra, and storyNodes[*].stageTurn.extra on IPC transport.
        assert!(ipc_val["chatMetadata"].get("catgod_oracle").is_none());
        assert!(ipc_val["storyNodes"][0].get("chatMetadata").is_none());
        assert!(ipc_val["storyNodes"][0]["extra"].get("catgod_oracle").is_none());
        assert!(ipc_val["storyNodes"][0]["stageTurn"]["extra"]
            .get("catgod_oracle")
            .is_none());
        assert!(ipc_val["storyNodes"][1]["chatMetadata"]
            .get("catgod_oracle")
            .is_none());
        assert!(ipc_val["storyNodes"][1].get("extra").is_none());

        // 2. Non-catgod_oracle keys are preserved, and ipcDedupBlobs still deduplicates repeated blobs.
        assert_eq!(ipc_val["storyNodes"][0]["stageTurn"]["extra"]["turnNote"], json!("keep-me"));
        assert_eq!(ipc_val["storyNodes"][1]["chatMetadata"]["nodeFlag"], json!(true));
        let blobs = ipc_val["ipcDedupBlobs"]
            .as_object()
            .expect("repeated non-catgod_oracle blobs should still deduplicate into ipcDedupBlobs");
        let root_ref = ipc_val["chatMetadata"]["customRoot"]["$elainaBlobRef"]
            .as_str()
            .expect("customRoot should be deduplicated");
        let extra_ref = ipc_val["storyNodes"][0]["extra"]["customExtra"]["$elainaBlobRef"]
            .as_str()
            .expect("customExtra should be deduplicated");
        assert_eq!(root_ref, extra_ref);
        assert_eq!(blobs.get(root_ref), Some(&shared_blob));

        // 3. In-memory TheaterSession and disk persistence view remain completely untouched.
        assert!(session.chat_metadata.contains_key("catgod_oracle"));
        assert!(session.story_nodes[0]
            .chat_metadata
            .as_ref()
            .unwrap()
            .contains_key("catgod_oracle"));
        assert!(session.story_nodes[0].extra.contains_key("catgod_oracle"));
        assert!(session.story_nodes[0]
            .stage_turn
            .extra
            .contains_key("catgod_oracle"));

        let disk_val = serde_json::to_value(TheaterSessionDiskRef::from_session(&session)).unwrap();
        assert!(disk_val["chatMetadata"].get("catgod_oracle").is_some());
        assert!(disk_val["storyNodes"][0]["chatMetadata"]
            .get("catgod_oracle")
            .is_some());
        assert!(disk_val["storyNodes"][0]["extra"]
            .get("catgod_oracle")
            .is_some());
        assert!(disk_val["storyNodes"][0]["stageTurn"]["extra"]
            .get("catgod_oracle")
            .is_some());
    }

    #[test]
    fn theater_manager_hydrates_slim_presets_worldbooks_and_deduplicated_sessions_via_dispatch() {
        let root = std::env::temp_dir().join(format!(
            "elaina_ipc_slim_dispatch_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mgr = TheaterManager::new(&root);

        let mut custom_preset = default_direct_narrative_preset();
        custom_preset.id = "preset_custom_slim".into();
        custom_preset.name = "自定义长预设".into();
        custom_preset.builtin = false;
        custom_preset.prompts[0].content = "长提示词".repeat(800);
        mgr.save_preset(custom_preset.clone()).unwrap();

        let wb = Worldbook {
            id: "wb_custom_slim".into(),
            name: "自定义世界书".into(),
            description: "描述".into(),
            scope_tag: "测试".into(),
            tags: vec!["tag1".into()],
            enabled_globally: true,
            use_semantic: false,
            scan_depth: 6,
            max_entries: 10,
            max_chars: 12_000,
            entries: vec![LorebookEntry {
                id: "entry_1".into(),
                name: "词条一".into(),
                keys: vec!["测试".into()],
                secondary_keys: Vec::new(),
                content: "长词条正文".repeat(500),
                priority: 10,
                order: 10,
                position: crate::domain::stage::LorebookPosition::AfterChar,
                depth: 0,
                role: PromptRole::System,
                enabled: true,
                constant: false,
                selective: false,
                use_regex: false,
                recursive: false,
                prevent_recursion: false,
                case_sensitive: false,
                match_whole_words: false,
                scan_depth: None,
                selective_logic: LorebookSelectiveLogic::AndAny,
                exclude_recursion: false,
                sticky: None,
                cooldown: None,
                delay: None,
                use_probability: false,
                probability: 100,
                group: String::new(),
                group_weight: 100,
                outlet_name: None,
                delay_until_recursion: None,
                extensions: None,
            }],
            updated_at: "2026-12-26T00:00:00Z".into(),
        };
        mgr.save_worldbook(wb.clone()).unwrap();
        let sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("Slim IPC Session"), None)
            .unwrap();

        let slim_snap = mgr.snapshot_with_options(true, None).unwrap();
        let slim_p = slim_snap["presets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"].as_str() == Some("preset_custom_slim"))
            .unwrap();
        assert_eq!(slim_p["slim"].as_bool(), Some(true));
        assert!(slim_p["prompts"].as_array().unwrap().is_empty());
        assert_eq!(
            slim_p["promptCount"].as_u64(),
            Some(custom_preset.prompts.len() as u64)
        );

        let slim_w = slim_snap["worldbooks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["id"].as_str() == Some("wb_custom_slim"))
            .unwrap();
        assert_eq!(slim_w["slim"].as_bool(), Some(true));
        assert!(slim_w["entries"].as_array().unwrap().is_empty());
        assert_eq!(slim_w["entryCount"].as_u64(), Some(1));

        // Hydrate preset via `theater_preset` dispatch (camelCase & snake_case).
        let preset_resp = dispatch_theater_read_with_manager(
            &mgr,
            "theater_preset",
            &json!({ "presetId": "preset_custom_slim" }),
        )
        .expect("theater_preset matched")
        .unwrap();
        assert_eq!(preset_resp["ok"].as_bool(), Some(true));
        assert_eq!(preset_resp["preset"]["slim"].as_bool(), Some(false));
        assert_eq!(
            preset_resp["preset"]["prompts"].as_array().unwrap().len(),
            custom_preset.prompts.len()
        );

        // Hydrate worldbook via `theater_worldbook` dispatch (snake_case).
        let wb_resp = dispatch_theater_read_with_manager(
            &mgr,
            "theater_worldbook",
            &json!({ "worldbook_id": "wb_custom_slim" }),
        )
        .expect("theater_worldbook matched")
        .unwrap();
        assert_eq!(wb_resp["ok"].as_bool(), Some(true));
        assert_eq!(wb_resp["worldbook"]["slim"].as_bool(), Some(false));
        assert_eq!(wb_resp["worldbook"]["entries"].as_array().unwrap().len(), 1);
        assert_eq!(wb_resp["worldbook"]["entryCount"].as_u64(), Some(1));

        // Fetch session via `theater_session` dispatch (zero-clone deduplicated turns).
        let sess_resp = dispatch_theater_read_with_manager(
            &mgr,
            "theater_session",
            &json!({ "session_id": sess.id }),
        )
        .expect("theater_session matched")
        .unwrap();
        assert_eq!(sess_resp["turnsDerivedFromStoryNodes"].as_bool(), Some(true));
        assert!(sess_resp["turns"].as_array().unwrap().is_empty());
        assert!(!sess_resp["storyNodes"].as_array().unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn mind_journal_disk_vs_ipc_split_keeps_raw_journal_on_disk_and_summary_on_ipc() {
        use crate::domain::stage::{
            living_mind_four_persona_analyzer_config, TheaterMindActorRef, TheaterMindAxis,
            TheaterMindDelta, TheaterMindDeltaOp, TheaterMindEvidenceRef, TheaterMindJournal,
            TheaterMindStabilityKind, THEATER_MIND_JOURNAL_SCHEMA_VERSION,
        };

        let tmp = std::env::temp_dir().join(format!(
            "elaina_mind_ipc_split_{}",
            new_protocol_id("dir")
        ));
        let mgr = TheaterManager::new(&tmp);
        let mut sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("Mind Split"), None)
            .unwrap();
        let root_id = sess.active_leaf_id.clone().unwrap();

        // Backward compatibility: session without mind_journal omits both disk & IPC fields.
        let legacy_disk = serde_json::to_value(TheaterSessionDiskRef::from_session(&sess)).unwrap();
        assert!(legacy_disk.get("mindJournal").is_none());
        let legacy_ipc = serialize_session_for_ipc(&sess).unwrap();
        assert!(legacy_ipc.get("mindJournal").is_none());
        assert!(legacy_ipc.get("mindJournalSummary").is_none());

        // Populate opt-in living_mind_four journal with deltas + evidence.
        sess.persona_analyzer_enabled = true;
        sess.persona_analyzer_config = Some(living_mind_four_persona_analyzer_config());
        sess.mind_journal = Some(TheaterMindJournal {
            schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
            actors: vec![TheaterMindActorRef {
                actor_id: "actor_elaina".into(),
                author_entity_id: None,
                canonical_name: "伊蕾娜".into(),
                aliases: vec!["灰之魔女".into()],
                source: "card".into(),
                first_seen_node_id: Some(root_id.clone()),
            }],
            evidence: vec![TheaterMindEvidenceRef {
                id: "ev_root".into(),
                kind: "scene".into(),
                source_id: format!("node:{root_id}"),
                source_revision: "1".into(),
                node_id: Some(root_id.clone()),
                scope: "scene".into(),
                owner: "actor_elaina".into(),
                excerpt: "很长的证据摘录".repeat(20),
                invalidated: false,
            }],
            deltas: vec![TheaterMindDelta {
                id: "d1".into(),
                node_id: root_id.clone(),
                actor_id: "actor_elaina".into(),
                base_revision: 0,
                revision: 1,
                ops: vec![TheaterMindDeltaOp::RecordObservation {
                    claim_id: "c_travel".into(),
                    axis: TheaterMindAxis::Field,
                    target_id: None,
                    conditions: None,
                    text: "保持旅人距离观察异国规则".into(),
                    basis: "card".into(),
                    evidence_ids: vec!["ev_root".into()],
                    stability: TheaterMindStabilityKind::Habitual,
                    resistance_factors: vec![],
                }],
                request_id: "req_1".into(),
                origin: "analyzer".into(),
                source_fingerprint: None,
                created_at: 100,
            }],
            conflicts: Vec::new(),
            applied_request_ids: vec!["req_1".into()],
            settled_agenda_keys: Vec::new(),
            revision: 1,
            last_error: None,
        });

        // Disk view persists full `mindJournal` and roundtrips cleanly.
        let disk_val = serde_json::to_value(TheaterSessionDiskRef::from_session(&sess)).unwrap();
        assert!(disk_val.get("mindJournal").is_some());
        assert!(disk_val.get("mindJournalSummary").is_none());
        let reloaded: TheaterSession = serde_json::from_value(disk_val).unwrap();
        assert_eq!(reloaded.mind_journal, sess.mind_journal);

        // IPC view NEVER serializes raw `mindJournal` — ONLY lightweight `mindJournalSummary`!
        let ipc_val = serialize_session_for_ipc(&sess).unwrap();
        assert!(
            ipc_val.get("mindJournal").is_none(),
            "IPC payload must NEVER serialize raw mindJournal"
        );
        let summary = ipc_val
            .get("mindJournalSummary")
            .expect("IPC payload must include mindJournalSummary");
        assert_eq!(summary["schemaVersion"].as_u64(), Some(1));
        assert_eq!(summary["enabled"].as_bool(), Some(true));
        assert_eq!(summary["templateId"].as_str(), Some("living_mind_four"));
        assert_eq!(summary["journalRevision"].as_u64(), Some(1));
        assert_eq!(summary["actors"][0]["actorId"].as_str(), Some("actor_elaina"));
        assert_eq!(summary["actors"][0]["claimCount"].as_u64(), Some(1));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn world_inference_session_flag_and_catalog_curated_rules_compat_and_cap() {
        use crate::domain::stage::{
            WorldAudienceScope, WorldCuratedPremise, WorldCuratedRule, WorldCuratedRuleScope,
            WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD,
        };

        let tmp = std::env::temp_dir().join(format!(
            "elaina_world_models_compat_{}",
            new_protocol_id("dir")
        ));
        let mgr = TheaterManager::new(&tmp);
        let mut sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("World Compat"), None)
            .unwrap();

        // 1. Default disabled: omitted from disk & IPC JSON, and old JSON without field loads as false.
        assert!(!sess.world_inference_enabled);
        let disk_off = serde_json::to_value(TheaterSessionDiskRef::from_session(&sess)).unwrap();
        assert!(disk_off.get("worldInferenceEnabled").is_none());
        let ipc_off = serialize_session_for_ipc(&sess).unwrap();
        assert!(ipc_off.get("worldInferenceEnabled").is_none());
        let loaded_old: TheaterSession = serde_json::from_value(disk_off).unwrap();
        assert!(!loaded_old.world_inference_enabled);

        // 2. Enabled: persisted & transported cleanly.
        sess.world_inference_enabled = true;
        let disk_on = serde_json::to_value(TheaterSessionDiskRef::from_session(&sess)).unwrap();
        assert_eq!(disk_on["worldInferenceEnabled"].as_bool(), Some(true));
        let ipc_on = serialize_session_for_ipc(&sess).unwrap();
        assert_eq!(ipc_on["worldInferenceEnabled"].as_bool(), Some(true));
        let loaded_on: TheaterSession = serde_json::from_value(disk_on).unwrap();
        assert!(loaded_on.world_inference_enabled);

        // 3. Catalog metadata caps `cardWorldInferenceRules` to <= WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD rules per card on deserialize.
        let rules: Vec<WorldCuratedRule> = (0..(WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD + 4))
            .map(|i| WorldCuratedRule {
                id: format!("r_{i}"),
                card_revision: "v1".into(),
                title: format!("Rule {i}"),
                premise_a: WorldCuratedPremise {
                    id: format!("pa_{i}"),
                    source_id: format!("sa_{i}"),
                    text: "A".into(),
                },
                premise_b: WorldCuratedPremise {
                    id: format!("pb_{i}"),
                    source_id: format!("sb_{i}"),
                    text: "B".into(),
                },
                scope: WorldCuratedRuleScope {
                    audience: WorldAudienceScope::Public,
                    place: None,
                    era: None,
                },
                triggers: vec!["t".into()],
                weakest_consequence: "弱结论".into(),
                invalidating_evidence: Vec::new(),
                enabled: true,
                approved_by_director: true,
            })
            .collect();
        let meta_json = json!({
            "version": 2,
            "cardWorldInferenceRules": {
                "card_1": rules
            }
        });
        let meta: TheaterCatalogMetaOwned = serde_json::from_value(meta_json).unwrap();
        assert_eq!(
            meta.card_world_inference_rules["card_1"].len(),
            WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn bounded_manual_edit_tracker_evicts_oldest_fifo_and_isolates_instances() {
        let t1: BoundedManualEditTracker<u64> = BoundedManualEditTracker::new(2);
        let t2: BoundedManualEditTracker<u64> = BoundedManualEditTracker::new(2);

        let r1 = t1.record_with("s1", "n1", |slot, rev| *slot = rev);
        let r2 = t1.record_with("s1", "n2", |slot, rev| *slot = rev);
        assert_eq!(r1, 1);
        assert_eq!(r2, 2);
        assert_eq!(t1.current_rev(), 2);
        assert_eq!(t2.current_rev(), 0, "separate tracker instances must be isolated");
        assert_eq!(t2.snapshot("s1", "n1"), None);

        // Third distinct key evicts oldest ("s1", "n1") while keeping ("s1", "n2") intact.
        let r3 = t1.record_with("s1", "n3", |slot, rev| *slot = rev);
        assert_eq!(r3, 3);
        assert_eq!(t1.snapshot("s1", "n1"), None);
        assert_eq!(t1.snapshot("s1", "n2"), Some(2));
        assert_eq!(t1.snapshot("s1", "n3"), Some(3));
    }

    #[test]
    fn compact_redundant_node_chat_metadata_preserves_chain_and_divergent_forks() {
        let now = Utc::now().to_rfc3339();
        let mk_node = |id: &str,
                       parent_id: Option<&str>,
                       meta: Option<serde_json::Map<String, Value>>| {
            TheaterStoryNode {
                id: id.into(),
                parent_id: parent_id.map(ToOwned::to_owned),
                user_input: parent_id.map(|_| format!("input_{id}")),
                user_attachments: Vec::new(),
                stage_turn: TheaterTurn {
                    id: id.into(),
                    role: "stage".into(),
                    user_input: None,
                    user_attachments: Vec::new(),
                    beats: Vec::new(),
                    suggested_actions: Vec::new(),
                    background_path: None,
                    cg_path: None,
                    cg_prompt: None,
                    inline_illustrations: Vec::new(),
                    thinking_text: None,
                    metrics: None,
                    stat_data: None,
                    raw_output: Some(format!("reply_{id}")),
                    extra: serde_json::Map::new(),
                    created_at: now.clone(),
                },
                stat_data: None,
                memory_tables: None,
                variables: None,
                lorebook_state: None,
                chat_metadata: meta,
                extra: serde_json::Map::new(),
                content_revision: 0,
                created_at: now.clone(),
            }
        };

        let mut meta_v1 = serde_json::Map::new();
        meta_v1.insert("catgod_oracle".into(), json!({ "ledger": { "rev": 1 } }));
        meta_v1.insert("flag".into(), json!("a"));

        let mut meta_v2 = serde_json::Map::new();
        meta_v2.insert("catgod_oracle".into(), json!({ "ledger": { "rev": 2 } }));
        meta_v2.insert("flag".into(), json!("a"));

        let meta_empty = serde_json::Map::new();

        let tmp = std::env::temp_dir().join(format!(
            "elaina_compact_meta_{}",
            new_protocol_id("dir")
        ));
        let mgr = TheaterManager::new(&tmp);
        let mut sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("Compact Test"), None)
            .unwrap();
        sess.story_nodes = vec![
            mk_node("root", None, None),
            mk_node("n1", Some("root"), Some(meta_v1.clone())),
            mk_node("n2", Some("n1"), Some(meta_v1.clone())),
            mk_node("n3", Some("n2"), Some(meta_v2.clone())),
            mk_node("n4", Some("n3"), Some(meta_v2.clone())),
            mk_node("f1", Some("n1"), Some(meta_v1.clone())),
            mk_node("f2", Some("f1"), Some(meta_empty.clone())),
            mk_node("alt_root", None, None),
        ];
        sess.active_leaf_id = Some("n4".into());
        sess.chat_metadata = meta_v2.clone();

        let all_ids = ["root", "n1", "n2", "n3", "n4", "f1", "f2", "alt_root"];
        let before: Vec<_> = all_ids
            .iter()
            .map(|id| (*id, sess.resolve_branch_chat_metadata(Some(id))))
            .collect();

        let cleared = sess.compact_redundant_node_chat_metadata();
        assert_eq!(cleared, 3, "n2, n4, and f1 should be elided");
        assert_eq!(
            sess.compact_redundant_node_chat_metadata(),
            0,
            "compaction must be idempotent"
        );

        let by_id = |id: &str| {
            sess.story_nodes
                .iter()
                .find(|n| n.id == id)
                .unwrap()
                .chat_metadata
                .is_some()
        };
        assert!(!by_id("root"));
        assert!(by_id("n1"), "first-set node along branch must remain Some");
        assert!(!by_id("n2"), "duplicate child n2 must be elided");
        assert!(by_id("n3"), "diverging child n3 must remain Some");
        assert!(!by_id("n4"), "duplicate child n4 must be elided");
        assert!(!by_id("f1"), "duplicate sibling fork f1 must be elided");
        assert!(by_id("f2"), "empty-map override f2 must remain Some");
        assert!(!by_id("alt_root"));

        for (id, expected) in before {
            assert_eq!(
                sess.resolve_branch_chat_metadata(Some(id)),
                expected,
                "resolved branch chat_metadata must be identical for node '{id}'"
            );
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }
}

