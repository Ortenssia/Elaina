//! Surface B — Multimodal Visual Novel RP Theater runtime manager.
//!
//! Owns local card library (`Data/Theater/cards.json`), branchable RP sessions
//! (`Data/Theater/sessions.json`), SillyTavern Chara Card v2 PNG/JSON import,
//! Memory Firewall enforcement, hybrid Lorebook retrieval, unified `StageBeat`
//! turn execution, and cached scene background / Event CG generation.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use base64::Engine;
use chrono::Utc;
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::domain::stage::{
    apply_model_profile_to_preset, build_theater_turn_metrics, can_read_companion_memory,
    default_direct_narrative_preset, default_director_ndjson_preset, default_user_persona,
    match_lorebook_entries, resolve_memory_write_target, CharacterCard, CharacterVisualKind,
    LorebookBudget, LorebookEntry, LorebookHitTrace, LorebookMatchOptions, LorebookSelectiveLogic,
    LorebookTemporalState, MemoryScope, MemoryWriteTarget, OutputProtocolMode, PrefillMode,
    PresenceLevel, PromptAssemblyTrace, PromptRole, RegexScript, SceneCacheKey, SceneVisualKind,
    StageBeat, StageSurface, TheaterModelProfile, TheaterPreset, TheaterTurnMetrics, UserPersona,
    VoiceBinding, Worldbook, BUILTIN_PRESET_DIRECT_ID, BUILTIN_PRESET_DIRECTOR_ID,
    STAGE_BEAT_SCHEMA_ID,
};
use crate::infra::database::MemoryRepo;
use crate::infra::embedding::local_e5::LocalE5Embedder;
use crate::infra::loader::config::RuntimeConfig;
use crate::infra::providers::client_factory::build_clients;
use crate::infra::providers::image_generation::{
    DrawingOptions, DrawingRoute, ReferenceImageInput,
};
use crate::infra::providers::openai_stream::ChatStreamEvent;
use crate::interface::bus::EventBus;
use crate::interface::command::AppCommand;
use crate::interface::{new_protocol_id, EventKind, ObjectEvent, OperationStatus};
use crate::service::ndjson::complete_json_object_len;
use crate::service::performance::{
    apply_memory_table_json_body, assemble_theater_prompt, build_memory_table_backfill_messages,
    clean_opening_speech_text, combine_thinking_texts, compile_empty_stage_backdrop_prompt,
    default_theater_memory_tables, expand_cbs_macros, export_sillytavern_worldbook_json,
    extract_and_apply_memory_table_updates, extract_and_apply_mvu_updates, extract_init_stat_data,
    extract_stream_preview_and_thinking, extract_thinking_blocks, import_sillytavern_preset_json,
    import_worldbook_or_gvu_bundle_json,
    infer_weather_from_context, parse_direct_narrative_output, parse_imported_card_bytes,
    resolve_scene_transition, strip_direct_narrative_tags_for_stream, strip_memory_table_tags,
    strip_mvu_tags_for_display_and_history, strip_status_blocks_for_prompt, AttributedLoreHit,
    AudioSurfaceLease, CbsContext, CbsRuntimeState, HistoryEmbeddingCache, HistoryRagBudget,
    HistoryRagCandidate, HistoryTurnPair, HybridHistoryRetriever, HybridLorebookRetriever,
    LorebookEmbeddingCache, PromptAssemblyInput, SceneGenerationParams, SceneVisualService,
    SceneVisualStatus,
    AssetKind, PresetMergePolicy, TheaterAssetSubscription,
    StageBeatStreamParser, TheaterMemoryTable,
};
use crate::{AppError, Result};

pub(crate) const BUILTIN_ELAINA_CARD_ID: &str = "companion.elaina";
pub const PERSONA_CARD_NATIVE_ID: &str = "__card_native__";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterTurn {
    pub id: String,
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_input: Option<String>,
    #[serde(default)]
    pub beats: Vec<StageBeat>,
    #[serde(default)]
    pub suggested_actions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cg_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metrics: Option<TheaterTurnMetrics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stat_data: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_output: Option<String>,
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
    pub stage_turn: TheaterTurn,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stat_data: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_tables: Option<Vec<TheaterMemoryTable>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variables: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lorebook_state: Option<LorebookTemporalState>,
    pub created_at: String,
}

fn default_author_note_depth() -> usize {
    4
}

fn default_true() -> bool {
    true
}

fn default_keep_recent_status_turns() -> usize {
    2
}

fn default_keep_recent_raw_chapters() -> usize {
    6
}

fn default_archive_batch_size() -> usize {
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

fn default_auto_consolidate_threshold() -> usize {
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
    #[serde(default = "default_true")]
    pub distill_prompt_with_llm: bool,
    #[serde(default = "default_true")]
    pub use_card_reference: bool,
    #[serde(default)]
    pub auto_backdrop: bool,
}

impl Default for TheaterDrawingConfig {
    fn default() -> Self {
        Self {
            provider: None,
            model: None,
            size: Some("1536x1024".into()),
            quality: Some("auto".into()),
            style_prefix: String::new(),
            distill_prompt_with_llm: true,
            use_card_reference: true,
            auto_backdrop: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct TheaterGenerateCgOptions {
    pub prompt: Option<String>,
    pub force: bool,
    pub size: Option<String>,
    pub quality: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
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
    #[serde(default)]
    pub story_summary: String,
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
    #[serde(default)]
    pub hidden_turn_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_prompt_trace: Option<PromptAssemblyTrace>,
    pub updated_at: String,
}

impl TheaterSession {
    /// Auto-hydrates legacy linear sessions into a linked Story Tree without losing history.
    pub fn ensure_story_tree(&mut self) {
        if !self.story_nodes.is_empty() {
            if self.active_leaf_id.is_none() {
                self.active_leaf_id = self.story_nodes.last().map(|n| n.id.clone());
            }
            return;
        }
        if self.turns.is_empty() {
            self.active_leaf_id = None;
            return;
        }
        let mut parent_id: Option<String> = None;
        let mut pending_user: Option<String> = None;
        for turn in &self.turns {
            if turn.role == "user" {
                pending_user = turn
                    .user_input
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned);
            } else if turn.role == "stage" {
                let node_id = turn.id.clone();
                self.story_nodes.push(TheaterStoryNode {
                    id: node_id.clone(),
                    parent_id: parent_id.clone(),
                    user_input: pending_user.take(),
                    stage_turn: turn.clone(),
                    stat_data: turn.stat_data.clone(),
                    memory_tables: None,
                    variables: None,
                    lorebook_state: None,
                    created_at: turn.created_at.clone(),
                });
                parent_id = Some(node_id);
            }
        }
        self.active_leaf_id = parent_id;
    }

    pub fn path_to_node(&self, leaf_id: Option<&str>) -> Vec<TheaterStoryNode> {
        let Some(mut cursor) = leaf_id.map(ToOwned::to_owned) else {
            return Vec::new();
        };
        let mut visited = std::collections::HashSet::new();
        let mut rev = Vec::new();
        while visited.insert(cursor.clone()) {
            let Some(node) = self.story_nodes.iter().find(|n| n.id == cursor) else {
                break;
            };
            rev.push(node.clone());
            match &node.parent_id {
                Some(pid) => cursor = pid.clone(),
                None => break,
            }
        }
        rev.reverse();
        rev
    }

    pub fn turns_for_node_path(&self, leaf_id: Option<&str>) -> Vec<TheaterTurn> {
        let mut out = Vec::new();
        for node in self.path_to_node(leaf_id) {
            if let Some(prompt) = &node.user_input {
                out.push(TheaterTurn {
                    id: format!("user_{}", node.id),
                    role: "user".into(),
                    user_input: Some(prompt.clone()),
                    beats: Vec::new(),
                    suggested_actions: Vec::new(),
                    background_path: node.stage_turn.background_path.clone(),
                    cg_path: None,
                    thinking_text: None,
                    metrics: None,
                    stat_data: None,
                    raw_output: None,
                    created_at: node.created_at.clone(),
                });
            }
            out.push(node.stage_turn);
        }
        out
    }

    pub fn resolve_branch_memory_tables(&self, leaf_id: Option<&str>) -> Vec<TheaterMemoryTable> {
        self.path_to_node(leaf_id)
            .into_iter()
            .rev()
            .find_map(|n| n.memory_tables)
            .unwrap_or_else(|| self.memory_tables.clone())
    }

    pub fn resolve_branch_variables(&self, leaf_id: Option<&str>) -> BTreeMap<String, String> {
        self.path_to_node(leaf_id)
            .into_iter()
            .rev()
            .find_map(|n| n.variables)
            .unwrap_or_else(|| self.variables.clone())
    }

    pub fn resolve_branch_lorebook_state(&self, leaf_id: Option<&str>) -> LorebookTemporalState {
        self.path_to_node(leaf_id)
            .into_iter()
            .rev()
            .find_map(|n| n.lorebook_state)
            .unwrap_or_default()
    }
    pub fn effective_memory_table_mode(&self) -> TheaterMemoryTableUpdateMode {
        if !self.memory_table_auto_extract {
            TheaterMemoryTableUpdateMode::Manual
        } else {
            self.memory_table_update_mode
        }
    }


    pub fn rebuild_active_turns(&mut self) {
        let path = self.path_to_node(self.active_leaf_id.as_deref());
        self.turns = self.turns_for_node_path(self.active_leaf_id.as_deref());
        self.current_background_path = self
            .turns
            .iter()
            .rev()
            .find_map(|t| t.background_path.clone());
        if let Some(branch_tables) = path.iter().rev().find_map(|n| n.memory_tables.clone()) {
            self.memory_tables = branch_tables;
        }
        if let Some(branch_vars) = path.iter().rev().find_map(|n| n.variables.clone()) {
            self.variables = branch_vars;
        }
    }
    pub fn latest_descendant_of(&self, start_id: &str) -> String {
        let mut current = start_id.to_string();
        let mut visited = std::collections::HashSet::new();
        visited.insert(current.clone());
        while let Some(child) = self
            .story_nodes
            .iter()
            .rev()
            .find(|n| n.parent_id.as_deref() == Some(current.as_str()))
        {
            if !visited.insert(child.id.clone()) {
                break;
            }
            current = child.id.clone();
        }
        current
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

    /// Compose locked chronological chronicles + manual `story_summary` into a single
    /// cache-friendly prefix summary block for the active branch.
    pub fn compose_branch_summary(
        &self,
        branch_node_set: &std::collections::HashSet<&str>,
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
        if !self.story_summary.trim().is_empty() {
            sections.push(format!("## 【自由手记】\n{}", self.story_summary.trim()));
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheaterRenderMode {
    #[default]
    Auto,
    Grimoire,
    TavernCompat,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TheaterCatalog {
    pub version: u32,
    #[serde(default)]
    pub cards: Vec<CharacterCard>,
    #[serde(default)]
    pub sessions: Vec<TheaterSession>,
    #[serde(default)]
    pub presets: Vec<TheaterPreset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_preset_id: Option<String>,
    #[serde(default)]
    pub worldbooks: Vec<Worldbook>,
    #[serde(default)]
    pub regex_scripts: Vec<RegexScript>,
    #[serde(default)]
    pub model_profiles: Vec<TheaterModelProfile>,
    #[serde(default)]
    pub personas: Vec<UserPersona>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_persona_id: Option<String>,
    #[serde(default)]
    pub card_persona_prefs: BTreeMap<String, TheaterCardPersonaPref>,
    #[serde(default)]
    pub card_worldbook_prefs: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub card_render_mode_prefs: BTreeMap<String, TheaterRenderMode>,
    #[serde(default)]
    pub card_vars: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    pub global_vars: BTreeMap<String, String>,
    #[serde(default)]
    pub subscriptions: Vec<TheaterAssetSubscription>,
}

const CATALOG_DEBOUNCE_IDLE_MS: u64 = 400;
const CATALOG_META_FILE: &str = "catalog_meta.json";
const CATALOG_CARDS_DIR: &str = "cards";
const CATALOG_SESSIONS_DIR: &str = "sessions";

struct Fnv1aWriter(u64);

impl Fnv1aWriter {
    fn new() -> Self {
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

fn hash_json_streaming<T: Serialize>(value: &T) -> u64 {
    let mut w = Fnv1aWriter::new();
    let _ = serde_json::to_writer(&mut w, value);
    w.0
}

fn safe_entity_filename(id: &str) -> String {
    let mut slug = String::with_capacity(id.len().min(64));
    let mut exact_safe = !id.is_empty() && id.len() <= 64;
    for ch in id.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '.' {
            if slug.len() < 48 {
                slug.push(ch);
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
    }
    if exact_safe {
        format!("{slug}.json")
    } else {
        let mut h = Fnv1aWriter::new();
        let _ = std::io::Write::write_all(&mut h, id.as_bytes());
        format!("{slug}_{:016x}.json", h.0)
    }
}

fn write_atomic_compact_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec(value)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[derive(Debug, Default)]
struct SplitStorageTracker {
    migrated: bool,
    meta_hash: Option<u64>,
    card_hashes: std::collections::HashMap<String, (String, u64)>,
    session_hashes: std::collections::HashMap<String, (String, u64)>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct TheaterCatalogMetaRef<'a> {
    version: u32,
    card_order: Vec<&'a str>,
    session_order: Vec<&'a str>,
    presets: &'a [TheaterPreset],
    #[serde(skip_serializing_if = "Option::is_none")]
    active_preset_id: &'a Option<String>,
    worldbooks: &'a [Worldbook],
    regex_scripts: &'a [RegexScript],
    model_profiles: &'a [TheaterModelProfile],
    personas: &'a [UserPersona],
    #[serde(skip_serializing_if = "Option::is_none")]
    default_persona_id: &'a Option<String>,
    card_persona_prefs: &'a BTreeMap<String, TheaterCardPersonaPref>,
    card_worldbook_prefs: &'a BTreeMap<String, Vec<String>>,
    card_render_mode_prefs: &'a BTreeMap<String, TheaterRenderMode>,
    card_vars: &'a BTreeMap<String, BTreeMap<String, String>>,
    global_vars: &'a BTreeMap<String, String>,
    subscriptions: &'a [TheaterAssetSubscription],
}

impl<'a> TheaterCatalogMetaRef<'a> {
    fn from_catalog(catalog: &'a TheaterCatalog) -> Self {
        Self {
            version: catalog.version,
            card_order: catalog.cards.iter().map(|c| c.id.as_str()).collect(),
            session_order: catalog.sessions.iter().map(|s| s.id.as_str()).collect(),
            presets: &catalog.presets,
            active_preset_id: &catalog.active_preset_id,
            worldbooks: &catalog.worldbooks,
            regex_scripts: &catalog.regex_scripts,
            model_profiles: &catalog.model_profiles,
            personas: &catalog.personas,
            default_persona_id: &catalog.default_persona_id,
            card_persona_prefs: &catalog.card_persona_prefs,
            card_worldbook_prefs: &catalog.card_worldbook_prefs,
            card_render_mode_prefs: &catalog.card_render_mode_prefs,
            card_vars: &catalog.card_vars,
            global_vars: &catalog.global_vars,
            subscriptions: &catalog.subscriptions,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TheaterCatalogMetaOwned {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    card_order: Vec<String>,
    #[serde(default)]
    session_order: Vec<String>,
    #[serde(default)]
    presets: Vec<TheaterPreset>,
    #[serde(default)]
    active_preset_id: Option<String>,
    #[serde(default)]
    worldbooks: Vec<Worldbook>,
    #[serde(default)]
    regex_scripts: Vec<RegexScript>,
    #[serde(default)]
    model_profiles: Vec<TheaterModelProfile>,
    #[serde(default)]
    personas: Vec<UserPersona>,
    #[serde(default)]
    default_persona_id: Option<String>,
    #[serde(default)]
    card_persona_prefs: BTreeMap<String, TheaterCardPersonaPref>,
    #[serde(default)]
    card_worldbook_prefs: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    card_render_mode_prefs: BTreeMap<String, TheaterRenderMode>,
    #[serde(default)]
    card_vars: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    global_vars: BTreeMap<String, String>,
    #[serde(default)]
    subscriptions: Vec<TheaterAssetSubscription>,
}

pub struct TheaterManager {
    pub(crate) theater_dir: PathBuf,
    catalog: Arc<Mutex<TheaterCatalog>>,
    catalog_loaded: Arc<AtomicBool>,
    storage_tracker: Arc<Mutex<SplitStorageTracker>>,
    catalog_dirty_version: Arc<AtomicU64>,
    catalog_flushed_version: Arc<AtomicU64>,
    catalog_disk_writes: Arc<AtomicU64>,
    catalog_flush_scheduled: Arc<AtomicBool>,
    archiving_sessions: Mutex<std::collections::HashSet<String>>,
    in_flight_sessions: Mutex<std::collections::HashSet<String>>,
    lorebook_embedding_cache: LorebookEmbeddingCache,
    refreshing_memory_sessions: Mutex<std::collections::HashSet<String>>,
    history_embedding_cache: HistoryEmbeddingCache,
    pub scene_visuals: Arc<SceneVisualService>,
    pub audio_lease: AudioSurfaceLease,
}

pub(crate) struct SessionInFlightGuard {
    manager: Arc<TheaterManager>,
    session_id: String,
}

impl Drop for SessionInFlightGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.manager.in_flight_sessions.lock() {
            guard.remove(&self.session_id);
        }
    }
}

impl Drop for TheaterManager {
    fn drop(&mut self) {
        if let Err(err) = self.flush_catalog_now() {
            tracing::warn!("Theater catalog shutdown flush failed: {err}");
        }
    }
}

impl TheaterManager {
    pub fn new(project_root: &Path) -> Self {
        let theater_dir = project_root.join("Data").join("Theater");
        // Lazy catalog hydration: avoid parsing multi-MB Theater catalogs on desktop companion boot
        // when Theater is never opened. `lock_catalog()` hydrates on first access.
        Self {
            theater_dir,
            catalog: Arc::new(Mutex::new(TheaterCatalog::default())),
            catalog_loaded: Arc::new(AtomicBool::new(false)),
            storage_tracker: Arc::new(Mutex::new(SplitStorageTracker::default())),
            catalog_dirty_version: Arc::new(AtomicU64::new(0)),
            catalog_flushed_version: Arc::new(AtomicU64::new(0)),
            catalog_disk_writes: Arc::new(AtomicU64::new(0)),
            catalog_flush_scheduled: Arc::new(AtomicBool::new(false)),
            archiving_sessions: Mutex::new(std::collections::HashSet::new()),
            in_flight_sessions: Mutex::new(std::collections::HashSet::new()),
            lorebook_embedding_cache: LorebookEmbeddingCache::new(),
            refreshing_memory_sessions: Mutex::new(std::collections::HashSet::new()),
            history_embedding_cache: HistoryEmbeddingCache::new(),
            scene_visuals: Arc::new(SceneVisualService::new(project_root)),
            audio_lease: AudioSurfaceLease::new(),
        }
    }

    fn load_catalog(theater_dir: &Path) -> (TheaterCatalog, SplitStorageTracker) {
        let meta_path = theater_dir.join(CATALOG_META_FILE);
        if meta_path.is_file() {
            if let Ok(raw_meta) = std::fs::read(&meta_path) {
                if let Ok(meta) = serde_json::from_slice::<TheaterCatalogMetaOwned>(&raw_meta) {
                    let mut tracker = SplitStorageTracker {
                        migrated: true,
                        meta_hash: None,
                        card_hashes: std::collections::HashMap::new(),
                        session_hashes: std::collections::HashMap::new(),
                    };

                    let mut cards_by_id: std::collections::HashMap<String, CharacterCard> =
                        std::collections::HashMap::new();
                    let cards_dir = theater_dir.join(CATALOG_CARDS_DIR);
                    if let Ok(entries) = std::fs::read_dir(&cards_dir) {
                        for entry in entries.flatten() {
                            let path = entry.path();
                            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                                continue;
                            }
                            if let Ok(bytes) = std::fs::read(&path) {
                                if let Ok(card) = serde_json::from_slice::<CharacterCard>(&bytes) {
                                    let file_name = path
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .map(ToOwned::to_owned)
                                        .unwrap_or_else(|| safe_entity_filename(&card.id));
                                    let h = hash_json_streaming(&card);
                                    tracker.card_hashes.insert(card.id.clone(), (file_name, h));
                                    cards_by_id.insert(card.id.clone(), card);
                                }
                            }
                        }
                    }

                    let mut cards = Vec::with_capacity(cards_by_id.len());
                    for id in &meta.card_order {
                        if let Some(card) = cards_by_id.remove(id) {
                            cards.push(card);
                        }
                    }
                    let mut extra_cards: Vec<CharacterCard> = cards_by_id.into_values().collect();
                    extra_cards.sort_by(|a, b| a.id.cmp(&b.id));
                    cards.extend(extra_cards);

                    let mut sessions_by_id: std::collections::HashMap<String, TheaterSession> =
                        std::collections::HashMap::new();
                    let sessions_dir = theater_dir.join(CATALOG_SESSIONS_DIR);
                    if let Ok(entries) = std::fs::read_dir(&sessions_dir) {
                        for entry in entries.flatten() {
                            let path = entry.path();
                            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                                continue;
                            }
                            if let Ok(bytes) = std::fs::read(&path) {
                                if let Ok(mut session) =
                                    serde_json::from_slice::<TheaterSession>(&bytes)
                                {
                                    session.ensure_story_tree();
                                    let file_name = path
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .map(ToOwned::to_owned)
                                        .unwrap_or_else(|| safe_entity_filename(&session.id));
                                    let h = hash_json_streaming(&session);
                                    tracker
                                        .session_hashes
                                        .insert(session.id.clone(), (file_name, h));
                                    sessions_by_id.insert(session.id.clone(), session);
                                }
                            }
                        }
                    }

                    let mut sessions = Vec::with_capacity(sessions_by_id.len());
                    for id in &meta.session_order {
                        if let Some(session) = sessions_by_id.remove(id) {
                            sessions.push(session);
                        }
                    }
                    let mut extra_sessions: Vec<TheaterSession> =
                        sessions_by_id.into_values().collect();
                    extra_sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
                    sessions.extend(extra_sessions);

                    let catalog = TheaterCatalog {
                        version: meta.version.max(2),
                        cards,
                        sessions,
                        presets: meta.presets,
                        active_preset_id: meta.active_preset_id,
                        worldbooks: meta.worldbooks,
                        regex_scripts: meta.regex_scripts,
                        model_profiles: meta.model_profiles,
                        personas: meta.personas,
                        default_persona_id: meta.default_persona_id,
                        card_persona_prefs: meta.card_persona_prefs,
                        card_worldbook_prefs: meta.card_worldbook_prefs,
                        card_render_mode_prefs: meta.card_render_mode_prefs,
                        card_vars: meta.card_vars,
                        global_vars: meta.global_vars,
                        subscriptions: meta.subscriptions,
                    };
                    tracker.meta_hash =
                        Some(hash_json_streaming(&TheaterCatalogMetaRef::from_catalog(&catalog)));
                    return (catalog, tracker);
                }
            }
        }

        let path = theater_dir.join("catalog.json");
        let mut catalog = std::fs::read(&path)
            .ok()
            .and_then(|raw| serde_json::from_slice::<TheaterCatalog>(&raw).ok())
            .unwrap_or(TheaterCatalog {
                version: 2,
                cards: Vec::new(),
                sessions: Vec::new(),
                presets: Vec::new(),
                active_preset_id: None,
                worldbooks: Vec::new(),
                regex_scripts: Vec::new(),
                model_profiles: Vec::new(),
                personas: Vec::new(),
                default_persona_id: None,
                card_persona_prefs: BTreeMap::new(),
                card_worldbook_prefs: BTreeMap::new(),
                card_render_mode_prefs: BTreeMap::new(),
                card_vars: BTreeMap::new(),
                global_vars: BTreeMap::new(),
                subscriptions: Vec::new(),
            });
        for session in &mut catalog.sessions {
            session.ensure_story_tree();
        }
        (catalog, SplitStorageTracker::default())
    }

    fn ensure_builtin_personas(catalog: &mut TheaterCatalog) {
        if catalog.personas.is_empty() {
            catalog.personas.push(default_user_persona());
        }
        if catalog
            .default_persona_id
            .as_deref()
            .map(|id| !catalog.personas.iter().any(|p| p.id == id))
            .unwrap_or(true)
        {
            catalog.default_persona_id = catalog.personas.first().map(|p| p.id.clone());
        }
    }

    fn ensure_builtin_presets(catalog: &mut TheaterCatalog) {
        if !catalog
            .presets
            .iter()
            .any(|p| p.id == BUILTIN_PRESET_DIRECT_ID)
        {
            catalog.presets.insert(0, default_direct_narrative_preset());
        }
        if !catalog
            .presets
            .iter()
            .any(|p| p.id == BUILTIN_PRESET_DIRECTOR_ID)
        {
            catalog.presets.push(default_director_ndjson_preset());
        }
        if catalog
            .active_preset_id
            .as_deref()
            .map(|id| !catalog.presets.iter().any(|p| p.id == id))
            .unwrap_or(true)
        {
            catalog.active_preset_id = Some(BUILTIN_PRESET_DIRECT_ID.to_string());
        }
    }

    fn write_catalog_split(
        theater_dir: &Path,
        catalog: &TheaterCatalog,
        tracker: &mut SplitStorageTracker,
    ) -> Result<()> {
        let cards_dir = theater_dir.join(CATALOG_CARDS_DIR);
        let sessions_dir = theater_dir.join(CATALOG_SESSIONS_DIR);
        std::fs::create_dir_all(&cards_dir)?;
        std::fs::create_dir_all(&sessions_dir)?;

        let live_card_ids: std::collections::HashSet<&str> =
            catalog.cards.iter().map(|c| c.id.as_str()).collect();
        let removed_cards: Vec<(String, String)> = tracker
            .card_hashes
            .iter()
            .filter(|(id, _)| !live_card_ids.contains(id.as_str()))
            .map(|(id, (file, _))| (id.clone(), file.clone()))
            .collect();
        for (id, file) in removed_cards {
            let _ = std::fs::remove_file(cards_dir.join(file));
            tracker.card_hashes.remove(&id);
        }

        for card in &catalog.cards {
            let h = hash_json_streaming(card);
            let unchanged = tracker
                .card_hashes
                .get(&card.id)
                .is_some_and(|(_, prev)| *prev == h);
            if !unchanged || !tracker.migrated {
                let file_name = tracker
                    .card_hashes
                    .get(&card.id)
                    .map(|(f, _)| f.clone())
                    .unwrap_or_else(|| safe_entity_filename(&card.id));
                write_atomic_compact_json(&cards_dir.join(&file_name), card)?;
                tracker.card_hashes.insert(card.id.clone(), (file_name, h));
            }
        }

        let live_session_ids: std::collections::HashSet<&str> =
            catalog.sessions.iter().map(|s| s.id.as_str()).collect();
        let removed_sessions: Vec<(String, String)> = tracker
            .session_hashes
            .iter()
            .filter(|(id, _)| !live_session_ids.contains(id.as_str()))
            .map(|(id, (file, _))| (id.clone(), file.clone()))
            .collect();
        for (id, file) in removed_sessions {
            let _ = std::fs::remove_file(sessions_dir.join(file));
            tracker.session_hashes.remove(&id);
        }

        for session in &catalog.sessions {
            let h = hash_json_streaming(session);
            let unchanged = tracker
                .session_hashes
                .get(&session.id)
                .is_some_and(|(_, prev)| *prev == h);
            if !unchanged || !tracker.migrated {
                let file_name = tracker
                    .session_hashes
                    .get(&session.id)
                    .map(|(f, _)| f.clone())
                    .unwrap_or_else(|| safe_entity_filename(&session.id));
                write_atomic_compact_json(&sessions_dir.join(&file_name), session)?;
                tracker
                    .session_hashes
                    .insert(session.id.clone(), (file_name, h));
            }
        }

        let meta_ref = TheaterCatalogMetaRef::from_catalog(catalog);
        let meta_hash = hash_json_streaming(&meta_ref);
        if tracker.meta_hash != Some(meta_hash) || !tracker.migrated {
            write_atomic_compact_json(&theater_dir.join(CATALOG_META_FILE), &meta_ref)?;
            tracker.meta_hash = Some(meta_hash);
        }

        if !tracker.migrated {
            tracker.migrated = true;
            let legacy_path = theater_dir.join("catalog.json");
            if legacy_path.is_file() {
                let backup_path = theater_dir.join("catalog.json.legacy.bak");
                if !backup_path.exists() {
                    let _ = std::fs::rename(&legacy_path, &backup_path);
                } else {
                    let _ = std::fs::remove_file(&legacy_path);
                }
            }
        }
        Ok(())
    }

    pub(crate) fn save_catalog(&self, catalog: &TheaterCatalog) -> Result<()> {
        let mut tracker = self
            .storage_tracker
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        Self::write_catalog_split(&self.theater_dir, catalog, &mut tracker)?;
        let ver = self.catalog_dirty_version.load(Ordering::SeqCst);
        self.catalog_flushed_version.store(ver, Ordering::SeqCst);
        self.catalog_disk_writes.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    /// Fast O(1) persistence path for single-session turn updates: writes ONLY the mutated
    /// `sessions/<id>.json` file without touching unchanged cards or `catalog_meta.json`.
    pub(crate) fn save_single_session(&self, catalog: &TheaterCatalog, session_id: &str) -> Result<()> {
        let has_pending_dirty = self.catalog_dirty_version.load(Ordering::SeqCst)
            > self.catalog_flushed_version.load(Ordering::SeqCst);
        if has_pending_dirty {
            return self.save_catalog(catalog);
        }
        let mut tracker = self
            .storage_tracker
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if !tracker.migrated || !tracker.session_hashes.contains_key(session_id) {
            Self::write_catalog_split(&self.theater_dir, catalog, &mut tracker)?;
            let ver = self.catalog_dirty_version.load(Ordering::SeqCst);
            self.catalog_flushed_version.store(ver, Ordering::SeqCst);
            self.catalog_disk_writes.fetch_add(1, Ordering::SeqCst);
            return Ok(());
        }
        if let Some(session) = catalog.sessions.iter().find(|s| s.id == session_id) {
            let sessions_dir = self.theater_dir.join(CATALOG_SESSIONS_DIR);
            std::fs::create_dir_all(&sessions_dir)?;
            let file_name = tracker
                .session_hashes
                .get(session_id)
                .map(|(f, _)| f.clone())
                .unwrap_or_else(|| safe_entity_filename(session_id));
            let h = hash_json_streaming(session);
            write_atomic_compact_json(&sessions_dir.join(&file_name), session)?;
            tracker
                .session_hashes
                .insert(session.id.clone(), (file_name, h));
            self.catalog_disk_writes.fetch_add(1, Ordering::SeqCst);
            return Ok(());
        }
        Self::write_catalog_split(&self.theater_dir, catalog, &mut tracker)?;
        self.catalog_disk_writes.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    /// Marks the in-memory catalog dirty and schedules a single `400ms` idle debounced flush
    /// (at most 1 physical write per burst window) without blocking bridge mutations or Tokio workers.
    pub(crate) fn mark_catalog_dirty(&self) {
        self.catalog_dirty_version.fetch_add(1, Ordering::SeqCst);
        if self
            .catalog_flush_scheduled
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            self.catalog_flush_scheduled.store(false, Ordering::SeqCst);
            return;
        };
        let theater_dir = self.theater_dir.clone();
        let catalog = Arc::clone(&self.catalog);
        let tracker = Arc::clone(&self.storage_tracker);
        let dirty = Arc::clone(&self.catalog_dirty_version);
        let flushed = Arc::clone(&self.catalog_flushed_version);
        let writes = Arc::clone(&self.catalog_disk_writes);
        let scheduled = Arc::clone(&self.catalog_flush_scheduled);

        handle.spawn(async move {
            loop {
                let observed = dirty.load(Ordering::SeqCst);
                tokio::time::sleep(std::time::Duration::from_millis(CATALOG_DEBOUNCE_IDLE_MS)).await;
                let latest = dirty.load(Ordering::SeqCst);
                if latest != observed {
                    continue;
                }
                if latest > flushed.load(Ordering::SeqCst) {
                    let snapshot = {
                        let guard = catalog.lock().unwrap_or_else(|p| p.into_inner());
                        guard.clone()
                    };
                    let dir_clone = theater_dir.clone();
                    let tracker_clone = Arc::clone(&tracker);
                    let write_res = tokio::task::spawn_blocking(move || {
                        let mut guard = tracker_clone.lock().unwrap_or_else(|p| p.into_inner());
                        Self::write_catalog_split(&dir_clone, &snapshot, &mut guard)
                    })
                    .await;
                    match write_res {
                        Ok(Ok(())) => {
                            flushed.store(latest, Ordering::SeqCst);
                            writes.fetch_add(1, Ordering::SeqCst);
                        }
                        Ok(Err(err)) => {
                            tracing::warn!("Debounced Theater catalog flush failed: {err}");
                        }
                        Err(err) => {
                            tracing::warn!("Debounced Theater catalog flush join error: {err}");
                        }
                    }
                }
                scheduled.store(false, Ordering::SeqCst);
                // Re-check in case a mutation raced right before clearing `scheduled`.
                if dirty.load(Ordering::SeqCst) > flushed.load(Ordering::SeqCst)
                    && scheduled
                        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                        .is_ok()
                {
                    continue;
                }
                break;
            }
        });
    }

    /// Immediately flushes any pending debounced catalog mutations to disk
    /// (invoked before `send_turn`/`continue_node`/`regenerate_node`, on background pause, and on shutdown).
    pub fn flush_catalog_now(&self) -> Result<bool> {
        if !self.catalog_loaded.load(Ordering::Acquire) {
            return Ok(false);
        }
        let dirty = self.catalog_dirty_version.load(Ordering::SeqCst);
        if dirty <= self.catalog_flushed_version.load(Ordering::SeqCst) {
            return Ok(false);
        }
        let guard = self.lock_catalog();
        let latest = self.catalog_dirty_version.load(Ordering::SeqCst);
        if latest <= self.catalog_flushed_version.load(Ordering::SeqCst) {
            return Ok(false);
        }
        let mut tracker = self
            .storage_tracker
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        Self::write_catalog_split(&self.theater_dir, &guard, &mut tracker)?;
        self.catalog_flushed_version.store(latest, Ordering::SeqCst);
        self.catalog_disk_writes.fetch_add(1, Ordering::SeqCst);
        Ok(true)
    }

    #[cfg(test)]
    pub fn catalog_disk_write_count(&self) -> u64 {
        self.catalog_disk_writes.load(Ordering::SeqCst)
    }

    #[cfg(test)]
    pub fn is_catalog_loaded(&self) -> bool {
        self.catalog_loaded.load(Ordering::Acquire)
    }

    pub(crate) fn lock_catalog(&self) -> std::sync::MutexGuard<'_, TheaterCatalog> {
        let mut guard = self.catalog.lock().unwrap_or_else(|poisoned| {
            tracing::warn!("Recovering poisoned Theater catalog mutex");
            poisoned.into_inner()
        });
        if !self.catalog_loaded.load(Ordering::Acquire) {
            let (mut loaded, loaded_tracker) = Self::load_catalog(&self.theater_dir);
            Self::ensure_builtin_companion_card(&mut loaded);
            Self::ensure_builtin_presets(&mut loaded);
            Self::ensure_builtin_personas(&mut loaded);
            *guard = loaded;
            let mut tracker_guard = self
                .storage_tracker
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            *tracker_guard = loaded_tracker;
            self.catalog_loaded.store(true, Ordering::Release);
        }
        guard
    }
    fn ensure_builtin_companion_card(catalog: &mut TheaterCatalog) {
        if catalog.cards.iter().any(|c| c.id == BUILTIN_ELAINA_CARD_ID) {
            return;
        }
        catalog.cards.insert(
            0,
            CharacterCard {
                id: BUILTIN_ELAINA_CARD_ID.into(),
                name: "伊蕾娜 (灰之魔女)".into(),
                character_version: String::new(),
                source_update_url: None,
                description: "旅途中的灰之魔女伊蕾娜。银灰长发与琉璃色眼眸，机敏优雅、偶尔有点小得意，喜欢面包与异国奇谭。".into(),
                personality: "从容、聪慧、略带调皮与自恋，内心温柔而重情义。".into(),
                scenario: "黄昏细雨落在异国港口小镇的旅店窗棂上，炉火微暖，两杯红茶刚端上木桌，一段新的故事正要展开。".into(),
                first_mes: "外面的雨一时半会儿看来是停不了了呢。正好，旅店的红茶还热着——今晚你想听哪一段旅途故事，还是说……我们现在就去写一段新的？".into(),
                mes_example: String::new(),
                system_prompt: String::new(),
                creator_notes: "《妮可冒险谭》内置伴侣篇章。可按需开启与主伴侣共享记忆。".into(),
                post_history_instructions: String::new(),
                alternate_greetings: Vec::new(),
                tags: vec!["伴侣预设".into(), "魔女之旅".into(), "妮可冒险谭".into()],
                visual_kind: CharacterVisualKind::LayeredRig,
                avatar_path: None,
                expression_sprites: Default::default(),
                voice_binding: None,
                memory_scope: MemoryScope::CompanionShared,
                lorebook: Vec::new(),
                linked_worldbooks: Vec::new(),
                regex_scripts: Vec::new(),
            },
        );
    }

    pub fn snapshot(&self) -> Result<Value> {
        let catalog = self.lock_catalog();
        let sessions: Vec<Value> = catalog
            .sessions
            .iter()
            .map(|s| {
                let card = catalog.cards.iter().find(|c| c.id == s.card_id);
                let resolved_greeting_idx = infer_session_greeting_index(s, card);
                let opening_preview = extract_session_opening_preview(s);
                json!({
                    "id": s.id,
                    "title": s.title,
                    "cardId": s.card_id,
                    "greetingIndex": resolved_greeting_idx,
                    "openingPreview": opening_preview,
                    "memoryScope": s.memory_scope,
                    "flowbackOptIn": s.flowback_opt_in,
                    "presetId": s.preset_id,
                    "personaId": s.persona_id,
                    "userNameOverride": s.user_name_override,
                    "providerOverride": s.provider_override,
                    "modelOverride": s.model_override,
                    "worldbookIds": s.worldbook_ids,
                    "turnCount": s.turns.len(),
                    "currentSceneTag": s.current_scene_tag,
                    "currentBackgroundPath": s.current_background_path,
                    "updatedAt": s.updated_at,
                })
            })
            .collect();
        Ok(json!({
            "cards": catalog.cards,
            "sessions": sessions,
            "presets": catalog.presets,
            "activePresetId": catalog.active_preset_id,
            "worldbooks": catalog.worldbooks,
            "regexScripts": catalog.regex_scripts,
            "modelProfiles": catalog.model_profiles,
            "personas": catalog.personas,
            "defaultPersonaId": catalog.default_persona_id,
            "globalVars": catalog.global_vars,
            "cardRenderModePrefs": catalog.card_render_mode_prefs,
            "subscriptions": catalog.subscriptions,
            "activeAudioSurface": self.audio_lease.active_surface(),
        }))
    }

    pub fn get_session(&self, session_id: &str) -> Result<TheaterSession> {
        let catalog = self.lock_catalog();
        catalog
            .sessions
            .iter()
            .find(|s| s.id == session_id)
            .cloned()
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))
    }

    pub fn import_card_bytes(&self, bytes: &[u8]) -> Result<CharacterCard> {
        let parsed = parse_imported_card_bytes(bytes)?;
        let mut card = parsed.card;
        if let Some((ext, avatar_bytes)) = parsed.avatar_bytes {
            let avatars_dir = self.theater_dir.join("Avatars");
            std::fs::create_dir_all(&avatars_dir)?;
            let avatar_file = avatars_dir.join(format!("{}.{ext}", card.id));
            std::fs::write(&avatar_file, avatar_bytes)?;
            card.avatar_path = Some(avatar_file.to_string_lossy().to_string());
        }
        if !parsed.expression_assets.is_empty() {
            let assets_dir = self.theater_dir.join("Assets").join(&card.id);
            std::fs::create_dir_all(&assets_dir)?;
            for (emotion, ext, data) in parsed.expression_assets {
                let sprite_file = assets_dir.join(format!("{emotion}.{ext}"));
                std::fs::write(&sprite_file, data)?;
                card.expression_sprites
                    .insert(emotion, sprite_file.to_string_lossy().to_string());
            }
            card.visual_kind = CharacterVisualKind::PortraitSprites;
        }
        let mut catalog = self.lock_catalog();
        if let Some(existing) = catalog.cards.iter_mut().find(|c| c.id == card.id) {
            *existing = card.clone();
        } else {
            catalog.cards.push(card.clone());
        }
        self.save_catalog(&catalog)?;
        Ok(card)
    }

    pub fn update_card_voice_binding(
        &self,
        card_id: &str,
        voice_binding: Option<VoiceBinding>,
    ) -> Result<CharacterCard> {
        let mut catalog = self.lock_catalog();
        let updated = {
            let card = catalog
                .cards
                .iter_mut()
                .find(|c| c.id == card_id)
                .ok_or_else(|| AppError::NotFound(format!("Theater card '{card_id}' not found")))?;
            card.voice_binding = voice_binding;
            card.clone()
        };
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    pub fn acquire_audio_lease(&self) -> u64 {
        self.audio_lease.acquire(StageSurface::Theater)
    }

    pub fn release_audio_lease(&self, token: u64) -> bool {
        self.audio_lease.release(StageSurface::Theater, token)
    }

    pub fn delete_card(&self, card_id: &str) -> Result<bool> {
        if card_id == BUILTIN_ELAINA_CARD_ID {
            return Err(AppError::Unsupported(
                "内置主伴侣角色预设不可删除".into(),
            ));
        }
        let mut catalog = self.lock_catalog();
        let before = catalog.cards.len();
        catalog.cards.retain(|c| c.id != card_id);
        let removed = catalog.cards.len() < before;
        if removed {
            catalog.card_persona_prefs.remove(card_id);
            catalog.card_worldbook_prefs.remove(card_id);
            catalog.card_render_mode_prefs.remove(card_id);
            catalog.card_vars.remove(card_id);
            catalog.subscriptions.retain(|s| s.target_id != card_id);
            self.save_catalog(&catalog)?;
        }
        Ok(removed)
    }

    pub fn set_card_render_mode(
        &self,
        card_id: &str,
        mode: TheaterRenderMode,
    ) -> Result<BTreeMap<String, TheaterRenderMode>> {
        let mut catalog = self.lock_catalog();
        if !catalog.cards.iter().any(|c| c.id == card_id) {
            return Err(AppError::NotFound(format!(
                "Theater card '{card_id}' not found"
            )));
        }
        if mode == TheaterRenderMode::Auto {
            catalog.card_render_mode_prefs.remove(card_id);
        } else {
            catalog
                .card_render_mode_prefs
                .insert(card_id.to_string(), mode);
        }
        let prefs = catalog.card_render_mode_prefs.clone();
        self.save_catalog(&catalog)?;
        Ok(prefs)
    }

    pub fn create_session(
        &self,
        card_id: &str,
        custom_title: Option<&str>,
        greeting_index: Option<usize>,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let card = catalog
            .cards
            .iter()
            .find(|c| c.id == card_id)
            .cloned()
            .ok_or_else(|| AppError::NotFound(format!("Theater card '{card_id}' not found")))?;

        let now = Utc::now().to_rfc3339();
        let session_id = new_protocol_id("theater");
        let has_alt_greetings = card.alternate_greetings.iter().any(|s| !s.trim().is_empty());
        let (effective_greeting_idx, raw_greeting) = match greeting_index {
            Some(idx) if idx > 0 => match card
                .alternate_greetings
                .get(idx - 1)
                .filter(|s| !s.trim().is_empty())
            {
                Some(alt) => (idx, alt.as_str()),
                None => (0usize, card.first_mes.as_str()),
            },
            _ => (0usize, card.first_mes.as_str()),
        };

        let title = custom_title
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| {
                if has_alt_greetings {
                    format!("{} · 开场白 {}", card.name, effective_greeting_idx + 1)
                } else {
                    format!("{} · 冒险谭新篇", card.name)
                }
            });

        let card_pref = catalog.card_persona_prefs.get(&card.id).cloned();
        let inherited_persona_id = card_pref
            .as_ref()
            .and_then(|p| p.persona_id.clone())
            .filter(|pid| {
                pid == PERSONA_CARD_NATIVE_ID
                    || catalog.personas.iter().any(|existing| &existing.id == pid)
            })
            .or_else(|| catalog.default_persona_id.clone());
        let inherited_name_override = card_pref
            .as_ref()
            .and_then(|p| p.user_name_override.clone())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let active_persona = resolve_persona_for_ids(
            &catalog,
            inherited_persona_id.as_deref(),
            inherited_name_override.as_deref(),
        );
        let init_stat_data = extract_init_stat_data(&card.lorebook);
        let mut turns = Vec::new();
        if !raw_greeting.trim().is_empty() {
            let cbs_ctx = CbsContext {
                char_name: &card.name,
                user_name: &active_persona.name,
                session_id: &session_id,
                turn_index: 0,
            };
            let expanded_greeting = expand_cbs_macros(raw_greeting, &cbs_ctx);
            let cleaned_greeting = strip_mvu_tags_for_display_and_history(&expanded_greeting);
            let opening_speech = clean_opening_speech_text(&cleaned_greeting);
            let voice_lang = card
                .voice_binding
                .as_ref()
                .map(|b| b.language.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "ja".into());
            turns.push(TheaterTurn {
                id: new_protocol_id("turn"),
                role: "stage".into(),
                user_input: None,
                beats: vec![StageBeat {
                    schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                    sequence: 1,
                    surface: StageSurface::Theater,
                    speaker_id: card.name.clone(),
                    display_text: cleaned_greeting,
                    speech_text: opening_speech,
                    speech_language: voice_lang,
                    emotion: "gentle".into(),
                    motion: "none".into(),
                    posture: None,
                    pause_after_ms: 300,
                    presence_level: PresenceLevel::L3Dialogue,
                    camera: Some(crate::domain::stage::CameraCue::FocusSpeaker),
                    scene_directive: None,
                    final_beat: true,
                }],
                suggested_actions: Vec::new(),
                background_path: None,
                cg_path: None,
                thinking_text: None,
                metrics: None,
                stat_data: init_stat_data,
                raw_output: Some(expanded_greeting),
                created_at: now.clone(),
            });
        }

        let inherited_worldbook_ids: Vec<String> = catalog
            .card_worldbook_prefs
            .get(&card.id)
            .map(|ids| {
                ids.iter()
                    .filter(|id| catalog.worldbooks.iter().any(|wb| &wb.id == *id))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let default_preset_id = if card.id == BUILTIN_ELAINA_CARD_ID {
            Some(BUILTIN_PRESET_DIRECTOR_ID.to_string())
        } else {
            catalog
                .active_preset_id
                .clone()
                .or_else(|| Some(BUILTIN_PRESET_DIRECT_ID.to_string()))
        };
        let mut session = TheaterSession {
            id: session_id,
            title,
            card_id: card.id.clone(),
            greeting_index: if has_alt_greetings {
                Some(effective_greeting_idx)
            } else {
                None
            },
            memory_scope: card.memory_scope,
            flowback_opt_in: false,
            current_scene_tag: Some("opening_scene".into()),
            current_lighting: Some("warm_dusk".into()),
            current_bgm_mood: Some("gentle_ambient".into()),
            current_background_path: None,
            turns,
            story_nodes: Vec::new(),
            active_leaf_id: None,
            preset_id: default_preset_id,
            persona_id: inherited_persona_id,
            user_name_override: inherited_name_override,
            author_note: String::new(),
            author_note_depth: default_author_note_depth(),
            author_note_role: PromptRole::System,
            story_summary: String::new(),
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
            worldbook_ids: inherited_worldbook_ids,
            variables: BTreeMap::new(),
            hidden_turn_ids: Vec::new(),
            last_prompt_trace: None,
            updated_at: now,
        };
        session.ensure_story_tree();
        catalog.sessions.insert(0, session.clone());
        self.save_catalog(&catalog)?;
        Ok(session)
    }

    pub fn delete_session(&self, session_id: &str) -> Result<bool> {
        let mut catalog = self.lock_catalog();
        let before = catalog.sessions.len();
        catalog.sessions.retain(|s| s.id != session_id);
        let removed = catalog.sessions.len() < before;
        if removed {
            self.save_catalog(&catalog)?;
        }
        Ok(removed)
    }

    pub fn update_session_settings(
        &self,
        session_id: &str,
        memory_scope: Option<MemoryScope>,
        flowback_opt_in: Option<bool>,
        preset_id: Option<Option<String>>,
        worldbook_ids: Option<Vec<String>>,
        provider_override: Option<Option<String>>,
        model_override: Option<Option<String>>,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let valid_preset_ids: Vec<String> = catalog.presets.iter().map(|p| p.id.clone()).collect();
        let valid_wb_ids: Vec<String> = catalog.worldbooks.iter().map(|w| w.id.clone()).collect();
        let session = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;

        if let Some(scope) = memory_scope {
            if scope == MemoryScope::CompanionShared && session.card_id != BUILTIN_ELAINA_CARD_ID {
                return Err(AppError::PermissionDenied(
                    "外部导入角色卡受记忆防火墙保护，仅主伴侣角色支持共享记忆。".into(),
                ));
            }
            session.memory_scope = scope;
            if scope == MemoryScope::Isolated {
                session.flowback_opt_in = false;
            }
        }
        if let Some(opt_in) = flowback_opt_in {
            if opt_in && session.memory_scope != MemoryScope::CompanionShared {
                return Err(AppError::PermissionDenied(
                    "请先开启与主伴侣共享记忆，才能允许剧情回流到主记忆。".into(),
                ));
            }
            session.flowback_opt_in = opt_in;
        }
        if let Some(pid_opt) = preset_id {
            match pid_opt {
                Some(pid) if !pid.trim().is_empty() => {
                    if !valid_preset_ids.iter().any(|existing| existing == &pid) {
                        return Err(AppError::NotFound(format!("Preset '{pid}' not found")));
                    }
                    session.preset_id = Some(pid);
                }
                _ => {
                    session.preset_id = None;
                }
            }
        }
        let mut remember_worldbooks: Option<(String, Vec<String>)> = None;
        if let Some(wb_ids) = worldbook_ids {
            let cleaned: Vec<String> = wb_ids
                .into_iter()
                .filter(|id| valid_wb_ids.iter().any(|existing| existing == id))
                .collect();
            session.worldbook_ids = cleaned.clone();
            remember_worldbooks = Some((session.card_id.clone(), cleaned));
        }
        if let Some(prov_opt) = provider_override {
            session.provider_override = prov_opt
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
        }
        if let Some(mod_opt) = model_override {
            session.model_override = mod_opt
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
        }
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        if let Some((cid, wbs)) = remember_worldbooks {
            if wbs.is_empty() {
                catalog.card_worldbook_prefs.remove(&cid);
            } else {
                catalog.card_worldbook_prefs.insert(cid, wbs);
            }
        }
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    pub fn rename_session(&self, session_id: &str, new_title: &str) -> Result<TheaterSession> {
        let trimmed = new_title.trim();
        if trimmed.is_empty() {
            return Err(AppError::Parse("篇章标题不能为空".into()));
        }
        let mut catalog = self.lock_catalog();
        let session = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        session.title = trimmed.chars().take(80).collect();
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    pub fn update_session_narrative_meta(
        &self,
        session_id: &str,
        persona_id: Option<Option<String>>,
        user_name_override: Option<Option<String>>,
        author_note: Option<String>,
        author_note_depth: Option<usize>,
        author_note_role: Option<PromptRole>,
        story_summary: Option<String>,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let valid_persona_ids: Vec<String> = catalog.personas.iter().map(|p| p.id.clone()).collect();
        let should_remember_card_pref = persona_id.is_some() || user_name_override.is_some();
        let (card_id, updated) = {
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;

            if let Some(pid_opt) = persona_id {
                match pid_opt {
                    Some(pid) if !pid.trim().is_empty() => {
                        let trimmed = pid.trim().to_string();
                        if trimmed != PERSONA_CARD_NATIVE_ID
                            && !valid_persona_ids.iter().any(|existing| existing == &trimmed)
                        {
                            return Err(AppError::NotFound(format!(
                                "Persona '{trimmed}' not found"
                            )));
                        }
                        session.persona_id = Some(trimmed);
                    }
                    _ => {
                        session.persona_id = None;
                    }
                }
            }
            if let Some(name_opt) = user_name_override {
                session.user_name_override = name_opt
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            if let Some(note) = author_note {
                session.author_note = note;
            }
            if let Some(depth) = author_note_depth {
                session.author_note_depth = depth.min(24);
            }
            if let Some(role) = author_note_role {
                session.author_note_role = role;
            }
            if let Some(summary) = story_summary {
                session.story_summary = summary;
            }
            session.updated_at = Utc::now().to_rfc3339();
            (session.card_id.clone(), session.clone())
        };
        if should_remember_card_pref {
            if updated.persona_id.is_none() && updated.user_name_override.is_none() {
                catalog.card_persona_prefs.remove(&card_id);
            } else {
                catalog.card_persona_prefs.insert(
                    card_id,
                    TheaterCardPersonaPref {
                        persona_id: updated.persona_id.clone(),
                        user_name_override: updated.user_name_override.clone(),
                    },
                );
            }
        }
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    pub fn update_session_compaction(
        &self,
        session_id: &str,
        mut compaction: TheaterCompactionSettings,
    ) -> Result<TheaterSession> {
        compaction.keep_recent_status_turns = compaction.keep_recent_status_turns.min(12);
        compaction.keep_recent_raw_chapters = compaction.keep_recent_raw_chapters.clamp(2, 40);
        compaction.archive_batch_size = compaction.archive_batch_size.clamp(3, 50);
        compaction.auto_consolidate_threshold = compaction.auto_consolidate_threshold.clamp(2, 20);
        compaction.summary_provider = compaction
            .summary_provider
            .and_then(|s| {
                let t = s.trim().to_string();
                (!t.is_empty()).then_some(t)
            });
        compaction.summary_model = compaction
            .summary_model
            .and_then(|s| {
                let t = s.trim().to_string();
                (!t.is_empty()).then_some(t)
            });
        compaction.custom_summary_prompt = compaction
            .custom_summary_prompt
            .and_then(|s| {
                let t = s.trim().to_string();
                (!t.is_empty()).then_some(t)
            });
        let mut catalog = self.lock_catalog();
        let session = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        session.compaction = compaction;
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    pub fn update_session_stream_output(
        &self,
        session_id: &str,
        stream_output: bool,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let session = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        session.stream_output = stream_output;
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    pub fn update_session_drawing(
        &self,
        session_id: &str,
        mut drawing: TheaterDrawingConfig,
    ) -> Result<TheaterSession> {
        drawing.provider = drawing
            .provider
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        drawing.model = drawing
            .model
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        drawing.size = drawing
            .size
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        drawing.quality = drawing
            .quality
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        drawing.style_prefix = drawing.style_prefix.trim().chars().take(600).collect();

        let mut catalog = self.lock_catalog();
        let session = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        session.drawing = drawing;
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    pub fn update_chronicle(
        &self,
        session_id: &str,
        chronicle_id: &str,
        title: Option<String>,
        content: Option<String>,
        hide_covered_turns: Option<bool>,
        enabled: Option<bool>,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let session = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        let entry = session
            .chronicles
            .iter_mut()
            .find(|c| c.id == chronicle_id)
            .ok_or_else(|| AppError::NotFound(format!("Chronicle '{chronicle_id}' not found")))?;
        if let Some(t) = title {
            let trimmed = t.trim();
            if !trimmed.is_empty() {
                entry.title = trimmed.to_string();
            }
        }
        if let Some(c) = content {
            entry.content = c.trim().to_string();
        }
        if let Some(h) = hide_covered_turns {
            entry.hide_covered_turns = h;
        }
        if let Some(e) = enabled {
            entry.enabled = e;
        }
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    pub fn delete_chronicle(&self, session_id: &str, chronicle_id: &str) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let session = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        let before = session.chronicles.len();
        session.chronicles.retain(|c| c.id != chronicle_id);
        if session.chronicles.len() == before {
            return Err(AppError::NotFound(format!(
                "Chronicle '{chronicle_id}' not found"
            )));
        }
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    /// Solidify a chronicle entry into a persistent Worldbook lore entry mounted on the session.
    pub fn promote_chronicle_to_worldbook(
        &self,
        session_id: &str,
        chronicle_id: &str,
        entry_name: Option<String>,
        keys: Option<Vec<String>>,
    ) -> Result<Value> {
        let mut catalog = self.lock_catalog();
        let session_idx = catalog
            .sessions
            .iter()
            .position(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        let card_name = catalog
            .cards
            .iter()
            .find(|c| c.id == catalog.sessions[session_idx].card_id)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| "旅途".into());
        let chronicle = catalog.sessions[session_idx]
            .chronicles
            .iter()
            .find(|c| c.id == chronicle_id)
            .cloned()
            .ok_or_else(|| AppError::NotFound(format!("Chronicle '{chronicle_id}' not found")))?;

        let wb_id = format!("wb_memory_{}", catalog.sessions[session_idx].card_id);
        let wb_name = format!("《{card_name}》· 旅途记忆书");
        let now = Utc::now().to_rfc3339();

        let final_name = entry_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&chronicle.title)
            .to_string();
        let final_keys: Vec<String> = keys
            .unwrap_or_default()
            .into_iter()
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
            .collect();
        let effective_keys = if final_keys.is_empty() {
            let mut auto = vec![final_name.clone()];
            if !card_name.trim().is_empty() && !auto.contains(&card_name) {
                auto.push(card_name.clone());
            }
            auto
        } else {
            final_keys
        };

        let new_entry = crate::domain::stage::LorebookEntry {
            id: new_protocol_id("lore"),
            name: final_name,
            keys: effective_keys,
            secondary_keys: Vec::new(),
            content: chronicle.content.clone(),
            priority: 15,
            order: 60,
            position: crate::domain::stage::LorebookPosition::AfterChar,
            depth: 4,
            role: PromptRole::System,
            enabled: true,
            constant: false,
            selective: false,
            use_regex: false,
            recursive: true,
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
            extensions: Default::default(),
        };

        let wb_clone = if let Some(wb) = catalog.worldbooks.iter_mut().find(|w| w.id == wb_id) {
            wb.entries.push(new_entry.clone());
            wb.updated_at = now.clone();
            wb.clone()
        } else {
            let wb = Worldbook {
                id: wb_id.clone(),
                name: wb_name,
                description: "由剧场卷宗小结固化的长期记忆词条（支持关键词与语义触发）。".into(),
                enabled_globally: false,
                use_semantic: true,
                scan_depth: 10,
                max_entries: 6,
                max_chars: 2800,
                entries: vec![new_entry.clone()],
                updated_at: now.clone(),
            };
            catalog.worldbooks.push(wb.clone());
            wb
        };

        let session = &mut catalog.sessions[session_idx];
        if !session.worldbook_ids.iter().any(|id| id == &wb_id) {
            session.worldbook_ids.push(wb_id);
        }
        session.updated_at = now;
        let session_clone = session.clone();
        self.save_catalog(&catalog)?;

        Ok(json!({
            "session": session_clone,
            "worldbook": wb_clone,
            "entry": new_entry,
        }))
    }

    // ── User Persona CRUD ──────────────────────────────────────────────────────

    pub fn save_persona(&self, mut persona: UserPersona) -> Result<UserPersona> {
        persona.name = persona.name.trim().to_string();
        if persona.name.is_empty() {
            return Err(AppError::Parse("玩家人设名称不能为空".into()));
        }
        if persona.id.trim().is_empty() {
            persona.id = new_protocol_id("persona");
        }
        persona.updated_at = Utc::now().to_rfc3339();
        let mut catalog = self.lock_catalog();
        if let Some(existing) = catalog.personas.iter_mut().find(|p| p.id == persona.id) {
            *existing = persona.clone();
        } else {
            catalog.personas.push(persona.clone());
        }
        if catalog.default_persona_id.is_none() {
            catalog.default_persona_id = Some(persona.id.clone());
        }
        self.save_catalog(&catalog)?;
        Ok(persona)
    }

    pub fn delete_persona(&self, persona_id: &str) -> Result<bool> {
        let mut catalog = self.lock_catalog();
        if catalog.personas.len() <= 1 && catalog.personas.iter().any(|p| p.id == persona_id) {
            return Err(AppError::PermissionDenied(
                "至少需保留一个玩家人设档案；可直接编辑名称与简介。".into(),
            ));
        }
        let before = catalog.personas.len();
        catalog.personas.retain(|p| p.id != persona_id);
        let removed = catalog.personas.len() < before;
        if removed {
            if catalog.default_persona_id.as_deref() == Some(persona_id) {
                catalog.default_persona_id = catalog.personas.first().map(|p| p.id.clone());
            }
            for s in &mut catalog.sessions {
                if s.persona_id.as_deref() == Some(persona_id) {
                    s.persona_id = None;
                }
            }
            self.save_catalog(&catalog)?;
        }
        Ok(removed)
    }

    pub fn set_default_persona(&self, persona_id: &str) -> Result<String> {
        let mut catalog = self.lock_catalog();
        if !catalog.personas.iter().any(|p| p.id == persona_id) {
            return Err(AppError::NotFound(format!("Persona '{persona_id}' not found")));
        }
        catalog.default_persona_id = Some(persona_id.to_string());
        self.save_catalog(&catalog)?;
        Ok(persona_id.to_string())
    }

    // ── Codex CRUD: Presets, Worldbooks, Regex Scripts, Card Lorebook ──────────

    pub fn save_preset(&self, mut preset: TheaterPreset) -> Result<TheaterPreset> {
        let mut catalog = self.lock_catalog();
        if preset.id.trim().is_empty() {
            preset.id = new_protocol_id("preset");
        }
        if preset.name.trim().is_empty() {
            preset.name = "未命名预设".into();
        }
        preset.updated_at = Utc::now().to_rfc3339();
        if let Some(existing) = catalog.presets.iter_mut().find(|p| p.id == preset.id) {
            // Preserve builtin marker so built-in presets remain non-deletable while editable.
            preset.builtin = existing.builtin;
            *existing = preset.clone();
        } else {
            preset.builtin = false;
            catalog.presets.push(preset.clone());
        }
        self.save_catalog(&catalog)?;
        Ok(preset)
    }

    pub fn delete_preset(&self, preset_id: &str) -> Result<bool> {
        let mut catalog = self.lock_catalog();
        if let Some(p) = catalog.presets.iter().find(|p| p.id == preset_id) {
            if p.builtin {
                return Err(AppError::PermissionDenied("内置默认预设不可删除，可直接编辑或复制新建。".into()));
            }
        }
        let before = catalog.presets.len();
        catalog.presets.retain(|p| p.id != preset_id);
        let removed = catalog.presets.len() < before;
        if removed {
            if catalog.active_preset_id.as_deref() == Some(preset_id) {
                catalog.active_preset_id = Some(BUILTIN_PRESET_DIRECT_ID.to_string());
            }
            for s in &mut catalog.sessions {
                if s.preset_id.as_deref() == Some(preset_id) {
                    s.preset_id = None;
                }
            }
            catalog.subscriptions.retain(|s| s.target_id != preset_id);
            self.save_catalog(&catalog)?;
        }
        Ok(removed)
    }

    pub fn set_active_preset(&self, preset_id: &str) -> Result<String> {
        let mut catalog = self.lock_catalog();
        if !catalog.presets.iter().any(|p| p.id == preset_id) {
            return Err(AppError::NotFound(format!("Preset '{preset_id}' not found")));
        }
        catalog.active_preset_id = Some(preset_id.to_string());
        self.save_catalog(&catalog)?;
        Ok(preset_id.to_string())
    }

    pub fn import_preset_json(
        &self,
        raw_json: &str,
        fallback_name: Option<&str>,
    ) -> Result<TheaterPreset> {
        let preset = import_sillytavern_preset_json(raw_json, fallback_name)?;
        self.save_preset(preset)
    }

    pub fn save_worldbook(&self, mut wb: Worldbook) -> Result<Worldbook> {
        let mut catalog = self.lock_catalog();
        if wb.id.trim().is_empty() {
            wb.id = new_protocol_id("wb");
        }
        if wb.name.trim().is_empty() {
            wb.name = "未命名世界书".into();
        }
        wb.updated_at = Utc::now().to_rfc3339();
        if let Some(existing) = catalog.worldbooks.iter_mut().find(|w| w.id == wb.id) {
            *existing = wb.clone();
        } else {
            catalog.worldbooks.push(wb.clone());
        }
        self.save_catalog(&catalog)?;
        Ok(wb)
    }

    pub fn delete_worldbook(&self, wb_id: &str) -> Result<bool> {
        let mut catalog = self.lock_catalog();
        let before = catalog.worldbooks.len();
        catalog.worldbooks.retain(|w| w.id != wb_id);
        let removed = catalog.worldbooks.len() < before;
        if removed {
            for s in &mut catalog.sessions {
                s.worldbook_ids.retain(|id| id != wb_id);
            }
            for prefs in catalog.card_worldbook_prefs.values_mut() {
                prefs.retain(|id| id != wb_id);
            }
            catalog.card_worldbook_prefs.retain(|_, v| !v.is_empty());
            catalog.subscriptions.retain(|s| s.target_id != wb_id);
            self.save_catalog(&catalog)?;
        }
        Ok(removed)
    }

    pub fn import_worldbook_json(
        &self,
        raw_json: &str,
        fallback_name: Option<&str>,
    ) -> Result<Worldbook> {
        let bundle = import_worldbook_or_gvu_bundle_json(raw_json, fallback_name)?;
        let primary = bundle
            .worldbooks
            .first()
            .cloned()
            .ok_or_else(|| AppError::Parse("世界书 JSON 缺少 entries 字段".into()))?;
        let mut catalog = self.lock_catalog();
        for mut wb in bundle.worldbooks {
            wb.updated_at = Utc::now().to_rfc3339();
            if let Some(slot) = catalog.worldbooks.iter_mut().find(|w| w.id == wb.id) {
                *slot = wb;
            } else {
                catalog.worldbooks.push(wb);
            }
        }
        for rx in bundle.regex_scripts {
            if let Some(slot) = catalog.regex_scripts.iter_mut().find(|r| r.id == rx.id) {
                *slot = rx;
            } else {
                catalog.regex_scripts.push(rx);
            }
        }
        self.save_catalog(&catalog)?;
        Ok(primary)
    }

    pub fn export_worldbook_json(&self, wb_id: &str) -> Result<String> {
        let catalog = self.lock_catalog();
        let wb = catalog
            .worldbooks
            .iter()
            .find(|w| w.id == wb_id)
            .ok_or_else(|| AppError::NotFound(format!("Worldbook '{wb_id}' not found")))?;
        Ok(export_sillytavern_worldbook_json(wb))
    }

    pub fn test_worldbook(&self, wb_id: &str, sample_text: &str) -> Result<Vec<LorebookHitTrace>> {
        let catalog = self.lock_catalog();
        let (wb_name, entries, max_entries, max_chars) = if let Some(card_id) =
            wb_id.strip_prefix("card:")
        {
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == card_id)
                .ok_or_else(|| AppError::NotFound(format!("Card '{card_id}' not found")))?;
            (
                format!("{} · 内嵌世界书", card.name),
                card.lorebook.clone(),
                12usize,
                4800usize,
            )
        } else {
            let wb = catalog
                .worldbooks
                .iter()
                .find(|w| w.id == wb_id)
                .ok_or_else(|| AppError::NotFound(format!("Worldbook '{wb_id}' not found")))?;
            (
                wb.name.clone(),
                wb.entries.clone(),
                wb.max_entries,
                wb.max_chars,
            )
        };
        let hits = match_lorebook_entries(
            &entries,
            sample_text,
            &std::collections::HashMap::new(),
            LorebookBudget {
                max_entries,
                max_chars,
                semantic_threshold: 0.42,
                recursive_depth: 2,
            },
        );
        Ok(hits
            .into_iter()
            .map(|h| {
                let reason = if h.constant {
                    "常驻".into()
                } else if h.matched_by_keyword {
                    "关键词".into()
                } else if h.matched_by_recursion {
                    "递归触发".into()
                } else {
                    "命中".into()
                };
                LorebookHitTrace {
                    worldbook_name: wb_name.clone(),
                    entry_id: h.id,
                    entry_name: h.name,
                    position: h.position,
                    depth: h.depth,
                    reason,
                    score: h.score,
                    chars: h.content.chars().count(),
                }
            })
            .collect())
    }

    pub fn update_card_lorebook(
        &self,
        card_id: &str,
        entries: Vec<LorebookEntry>,
    ) -> Result<CharacterCard> {
        let mut catalog = self.lock_catalog();
        let card = catalog
            .cards
            .iter_mut()
            .find(|c| c.id == card_id)
            .ok_or_else(|| AppError::NotFound(format!("Card '{card_id}' not found")))?;
        card.lorebook = entries;
        let updated = card.clone();
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    pub fn update_card_regex_scripts(
        &self,
        card_id: &str,
        scripts: Vec<RegexScript>,
    ) -> Result<CharacterCard> {
        let mut catalog = self.lock_catalog();
        let card = catalog
            .cards
            .iter_mut()
            .find(|c| c.id == card_id)
            .ok_or_else(|| AppError::NotFound(format!("Card '{card_id}' not found")))?;
        card.regex_scripts = scripts;
        let updated = card.clone();
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    pub fn save_regex_script(&self, mut script: RegexScript) -> Result<RegexScript> {
        let mut catalog = self.lock_catalog();
        if script.id.trim().is_empty() {
            script.id = new_protocol_id("rx");
        }
        if let Some(existing) = catalog.regex_scripts.iter_mut().find(|r| r.id == script.id) {
            *existing = script.clone();
        } else {
            catalog.regex_scripts.push(script.clone());
        }
        self.save_catalog(&catalog)?;
        Ok(script)
    }

    pub fn delete_regex_script(&self, script_id: &str) -> Result<bool> {
        let mut catalog = self.lock_catalog();
        let before = catalog.regex_scripts.len();
        catalog.regex_scripts.retain(|r| r.id != script_id);
        let removed = catalog.regex_scripts.len() < before;
        if removed {
            self.save_catalog(&catalog)?;
        }
        Ok(removed)
    }

    pub fn save_model_profile(
        &self,
        mut profile: TheaterModelProfile,
    ) -> Result<TheaterModelProfile> {
        profile.provider = profile.provider.trim().to_string();
        profile.model = profile.model.trim().to_string();
        if profile.model.is_empty() {
            return Err(AppError::Parse("模型 ID 不能为空".into()));
        }
        if profile.id.trim().is_empty() {
            profile.id = new_protocol_id("mprof");
        }
        profile.updated_at = Utc::now().to_rfc3339();
        let mut catalog = self.lock_catalog();
        if let Some(existing) = catalog.model_profiles.iter_mut().find(|p| {
            p.id == profile.id
                || (p.provider.eq_ignore_ascii_case(&profile.provider)
                    && p.model.eq_ignore_ascii_case(&profile.model))
        }) {
            profile.id = existing.id.clone();
            *existing = profile.clone();
        } else {
            catalog.model_profiles.push(profile.clone());
        }
        self.save_catalog(&catalog)?;
        Ok(profile)
    }

    pub fn delete_model_profile(&self, profile_id: &str) -> Result<bool> {
        let mut catalog = self.lock_catalog();
        let before = catalog.model_profiles.len();
        catalog.model_profiles.retain(|p| p.id != profile_id);
        let removed = catalog.model_profiles.len() < before;
        if removed {
            self.save_catalog(&catalog)?;
        }
        Ok(removed)
    }

    pub async fn preview_prompt(
        self: &Arc<Self>,
        session_id: &str,
        sample_user_text: &str,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
    ) -> Result<PromptAssemblyTrace> {
        let (session, card, preset, persona, worldbooks, global_regex, mut global_vars, context_turns) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let context_turns = session.turns_for_node_path(session.active_leaf_id.as_deref());
            let session_clone = session.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session_clone.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let base_preset = resolve_effective_preset(&catalog, &session_clone, &card);
            let eff_prov = session_clone
                .provider_override
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or(config.reason_primary.provider.as_str());
            let eff_mod = session_clone
                .model_override
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(config.reason_primary.model.as_str());
            let preset = resolve_model_profile(&catalog, eff_prov, eff_mod)
                .map(|prof| apply_model_profile_to_preset(&base_preset, &prof))
                .unwrap_or(base_preset);
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let active_wbs = collect_active_worldbooks(&catalog, &session_clone, Some(&card));
            (
                session_clone,
                card,
                preset,
                persona,
                active_wbs,
                catalog.regex_scripts.clone(),
                catalog.global_vars.clone(),
                context_turns,
            )
        };

        let mut local_vars = session.resolve_branch_variables(session.active_leaf_id.as_deref());
        let branch_memory_tables =
            session.resolve_branch_memory_tables(session.active_leaf_id.as_deref());
        let mut lorebook_state =
            session.resolve_branch_lorebook_state(session.active_leaf_id.as_deref());
        let assembled = build_turn_assembly(
            &session,
            &card,
            &preset,
            &persona,
            &worldbooks,
            &global_regex,
            &context_turns,
            &branch_memory_tables,
            sample_user_text,
            None,
            "normal",
            config,
            local_e5,
            &self.lorebook_embedding_cache,
            &self.history_embedding_cache,
            repo,
            &mut local_vars,
            &mut global_vars,
            &mut lorebook_state,
        )
        .await;
        Ok(assembled.trace)
    }

    pub fn rewind_to_turn(&self, session_id: &str, keep_turns: usize) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let session = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        session.ensure_story_tree();
        if keep_turns > session.turns.len() {
            return Err(AppError::Parse("Rewind index exceeds turn count".into()));
        }
        session.turns.truncate(keep_turns);
        session.active_leaf_id = session
            .turns
            .iter()
            .rev()
            .find(|t| t.role == "stage")
            .map(|t| t.id.clone());
        session.current_background_path = session
            .turns
            .iter()
            .rev()
            .find_map(|t| t.background_path.clone());
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    pub fn edit_node(
        &self,
        session_id: &str,
        node_id: &str,
        user_input: Option<String>,
        display_text: Option<String>,
        greeting_index: Option<usize>,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let card_name_and_alts = catalog
            .sessions
            .iter()
            .find(|s| s.id == session_id)
            .and_then(|s| catalog.cards.iter().find(|c| c.id == s.card_id))
            .map(|c| {
                (
                    c.name.clone(),
                    c.alternate_greetings.iter().any(|g| !g.trim().is_empty()),
                )
            });
        let session = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        session.ensure_story_tree();

        let mut edited_root = false;
        let node = session
            .story_nodes
            .iter_mut()
            .find(|n| n.id == node_id)
            .ok_or_else(|| AppError::NotFound(format!("Story node '{node_id}' not found")))?;
        if node.parent_id.is_none() {
            edited_root = true;
        }

        if let Some(next_user) = user_input {
            let trimmed = next_user.trim().to_string();
            node.user_input = if trimmed.is_empty() { None } else { Some(trimmed) };
        }

        if let Some(next_display) = display_text {
            let trimmed = next_display.trim().to_string();
            if !trimmed.is_empty() {
                let raw_snapshot = trimmed.clone();
                let cleaned_display = strip_mvu_tags_for_display_and_history(&trimmed);
                let final_display = if cleaned_display.is_empty() {
                    trimmed
                } else {
                    cleaned_display
                };
                let next_speech = clean_opening_speech_text(&final_display);
                node.stage_turn.raw_output = Some(raw_snapshot);
                if let Some(first) = node.stage_turn.beats.first_mut() {
                    first.display_text = final_display;
                    first.speech_text = next_speech;
                    first.final_beat = true;
                    node.stage_turn.beats.truncate(1);
                } else {
                    node.stage_turn.beats.push(StageBeat {
                        schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                        sequence: 1,
                        surface: StageSurface::Theater,
                        speaker_id: "旁白".into(),
                        display_text: final_display,
                        speech_text: next_speech,
                        speech_language: "ja".into(),
                        emotion: "calm".into(),
                        motion: "none".into(),
                        posture: None,
                        pause_after_ms: 250,
                        presence_level: PresenceLevel::L3Dialogue,
                        camera: Some(crate::domain::stage::CameraCue::FocusSpeaker),
                        scene_directive: None,
                        final_beat: true,
                    });
                }
            }
        }

        if edited_root {
            if let Some(g_idx) = greeting_index {
                session.greeting_index = Some(g_idx);
                if let Some((ref cname, has_alts)) = card_name_and_alts {
                    if has_alts && is_auto_session_title(&session.title, cname) {
                        session.title = format!("{cname} · 开场白 {}", g_idx + 1);
                    }
                }
            }
        }

        session.rebuild_active_turns();
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    pub fn update_node_stat_data(
        &self,
        session_id: &str,
        node_id: Option<&str>,
        stat_data: Value,
        merge: bool,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let target = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        target.ensure_story_tree();
        let target_node_id = node_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| target.active_leaf_id.clone())
            .ok_or_else(|| AppError::NotFound("当前剧场没有可更新状态变量的节点".into()))?;
        let node = target
            .story_nodes
            .iter_mut()
            .find(|n| n.id == target_node_id)
            .ok_or_else(|| AppError::NotFound(format!("Story node '{target_node_id}' not found")))?;

        let next_val = if merge {
            let mut base = node
                .stage_turn
                .stat_data
                .clone()
                .or_else(|| node.stat_data.clone())
                .unwrap_or_else(|| Value::Object(serde_json::Map::new()));
            deep_merge_json(&mut base, stat_data);
            base
        } else {
            stat_data
        };
        node.stat_data = Some(next_val.clone());
        node.stage_turn.stat_data = Some(next_val);
        target.rebuild_active_turns();
        target.updated_at = Utc::now().to_rfc3339();
        let cloned = target.clone();
        drop(catalog);
        self.mark_catalog_dirty();
        Ok(cloned)
    }

    pub fn select_node(
        &self,
        session_id: &str,
        node_id: &str,
        follow_latest_descendant: bool,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let session = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        session.ensure_story_tree();

        if !session.story_nodes.iter().any(|n| n.id == node_id) {
            return Err(AppError::NotFound(format!("Story node '{node_id}' not found")));
        }

        let target_leaf = if follow_latest_descendant {
            session.latest_descendant_of(node_id)
        } else {
            node_id.to_string()
        };
        session.active_leaf_id = Some(target_leaf);

        session.rebuild_active_turns();
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    pub fn delete_node(&self, session_id: &str, node_id: &str) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let session = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        session.ensure_story_tree();

        let target_parent = session
            .story_nodes
            .iter()
            .find(|n| n.id == node_id)
            .map(|n| n.parent_id.clone())
            .ok_or_else(|| AppError::NotFound(format!("Story node '{node_id}' not found")))?;

        // Collect target node and all descendants recursively.
        let mut to_remove = std::collections::HashSet::new();
        to_remove.insert(node_id.to_string());
        loop {
            let mut added = false;
            for n in &session.story_nodes {
                if !to_remove.contains(&n.id) {
                    if let Some(pid) = &n.parent_id {
                        if to_remove.contains(pid) {
                            to_remove.insert(n.id.clone());
                            added = true;
                        }
                    }
                }
            }
            if !added {
                break;
            }
        }

        session.story_nodes.retain(|n| !to_remove.contains(&n.id));

        // Ensure active_leaf_id stays valid.
        let need_rehome = session
            .active_leaf_id
            .as_ref()
            .map(|id| to_remove.contains(id))
            .unwrap_or(true);
        if need_rehome {
            let sibling_leaf = session
                .story_nodes
                .iter()
                .rev()
                .find(|n| n.parent_id == target_parent)
                .map(|n| session.latest_descendant_of(&n.id));
            session.active_leaf_id = sibling_leaf
                .or(target_parent)
                .or_else(|| session.story_nodes.last().map(|n| n.id.clone()));
        }

        session.rebuild_active_turns();
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    #[allow(dead_code)]
    pub async fn send_turn(
        self: &Arc<Self>,
        session_id: &str,
        user_text: &str,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
        event_bus: &EventBus,
    ) -> Result<Value> {
        self.send_turn_with_parent(
            session_id,
            user_text,
            None,
            None,
            config,
            local_e5,
            repo,
            event_bus,
        )
        .await
    }

    pub async fn regenerate_node(
        self: &Arc<Self>,
        session_id: &str,
        node_id: &str,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
        event_bus: &EventBus,
    ) -> Result<Value> {
        self.flush_catalog_now()?;
        let (target_node, card, root_count, persona) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let node = session
                .story_nodes
                .iter()
                .find(|n| n.id == node_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound(format!("Story node '{node_id}' not found")))?;
            let root_count = session
                .story_nodes
                .iter()
                .filter(|n| n.parent_id.is_none())
                .count();
            let session_clone = session.clone();
            let card_id = session_clone.card_id.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            (node, card, root_count, persona)
        };

        // Normal dialogue page with user input -> generate a new sibling draft under the same parent.
        if let Some(prompt) = target_node
            .user_input
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return self
                .send_turn_with_parent(
                    session_id,
                    prompt,
                    Some(target_node.parent_id.as_deref()),
                    None,
                    config,
                    local_e5,
                    repo,
                    event_bus,
                )
                .await;
        }

        // Opening root greeting -> spawn next alternate greeting as sibling root branch if available.
        let mut all_greetings = Vec::new();
        if !card.first_mes.trim().is_empty() {
            all_greetings.push(card.first_mes.clone());
        }
        for alt in &card.alternate_greetings {
            if !alt.trim().is_empty() {
                all_greetings.push(alt.clone());
            }
        }
        if all_greetings.len() <= 1 {
            return Err(AppError::Parse(
                "当前角色卡只有一条开场白；可直接点「润色」修改，或发送第一句对话后再重演。".into(),
            ));
        }

        let next_idx = root_count % all_greetings.len();
        let raw_greeting = &all_greetings[next_idx];
        let now = Utc::now().to_rfc3339();
        let cbs_ctx = CbsContext {
            char_name: &card.name,
            user_name: &persona.name,
            session_id,
            turn_index: 0,
        };
        let init_stat_data = extract_init_stat_data(&card.lorebook);
        let expanded_greeting = expand_cbs_macros(raw_greeting, &cbs_ctx);
        let cleaned_greeting = strip_mvu_tags_for_display_and_history(&expanded_greeting);
        let opening_speech = clean_opening_speech_text(&cleaned_greeting);
        let voice_lang = card
            .voice_binding
            .as_ref()
            .map(|b| b.language.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "ja".into());

        let new_turn_id = new_protocol_id("turn");
        let stage_turn = TheaterTurn {
            id: new_turn_id.clone(),
            role: "stage".into(),
            user_input: None,
            beats: vec![StageBeat {
                schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                sequence: 1,
                surface: StageSurface::Theater,
                speaker_id: card.name.clone(),
                display_text: cleaned_greeting,
                speech_text: opening_speech,
                speech_language: voice_lang,
                emotion: "gentle".into(),
                motion: "none".into(),
                posture: None,
                pause_after_ms: 300,
                presence_level: PresenceLevel::L3Dialogue,
                camera: Some(crate::domain::stage::CameraCue::FocusSpeaker),
                scene_directive: None,
                final_beat: true,
            }],
            suggested_actions: vec![
                "顺着她的话聊下去".into(),
                "环顾四周观察眼前的场景".into(),
                "提出一个意想不到的提议".into(),
            ],
            background_path: None,
            cg_path: None,
            thinking_text: None,
            metrics: None,
            stat_data: init_stat_data.clone(),
            raw_output: Some(expanded_greeting),
            created_at: now.clone(),
        };

        let updated_session = {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            target.ensure_story_tree();
            target.story_nodes.push(TheaterStoryNode {
                id: new_turn_id.clone(),
                parent_id: None,
                user_input: None,
                stage_turn: stage_turn.clone(),
                stat_data: init_stat_data,
                memory_tables: None,
                variables: None,
                lorebook_state: None,
                created_at: now.clone(),
            });
            target.active_leaf_id = Some(new_turn_id);
            target.greeting_index = Some(next_idx);
            if is_auto_session_title(&target.title, &card.name) {
                target.title = format!("{} · 开场白 {}", card.name, next_idx + 1);
            }
            target.rebuild_active_turns();
            target.updated_at = now;
            let cloned = target.clone();
            self.save_single_session(&catalog, session_id)?;
            cloned
        };

        Ok(json!({
            "session": updated_session,
            "latestTurn": stage_turn,
            "sceneStatus": null,
            "loreMatched": 0,
            "memoryWriteTarget": "theater_isolated",
        }))
    }

    pub(crate) fn acquire_session_flight(self: &Arc<Self>, session_id: &str) -> Result<SessionInFlightGuard> {
        let mut guard = self
            .in_flight_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if !guard.insert(session_id.to_string()) {
            return Err(AppError::Other(
                "当前篇章已有正在进行的生成任务，请等待本轮落墨完成。".into(),
            ));
        }
        Ok(SessionInFlightGuard {
            manager: Arc::clone(self),
            session_id: session_id.to_string(),
        })
    }

    pub async fn send_turn_with_parent(
        self: &Arc<Self>,
        session_id: &str,
        user_text: &str,
        explicit_parent: Option<Option<&str>>,
        guided_instruction: Option<&str>,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
        event_bus: &EventBus,
    ) -> Result<Value> {
        let user_text = user_text.trim();
        if user_text.is_empty() {
            return Err(AppError::Parse("Theater input cannot be empty".into()));
        }
        let _flight_guard = self.acquire_session_flight(session_id)?;
        self.flush_catalog_now()?;

        let (
            session,
            card,
            preset,
            persona,
            model_profile,
            worldbooks,
            global_regex,
            mut global_vars,
            effective_parent_id,
            context_turns,
        ) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let effective_parent_id: Option<String> = match explicit_parent {
                Some(p) => p.map(ToOwned::to_owned),
                None => session.active_leaf_id.clone(),
            };
            let context_turns = session.turns_for_node_path(effective_parent_id.as_deref());
            let session_clone = session.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session_clone.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let base_preset = resolve_effective_preset(&catalog, &session_clone, &card);
            let eff_prov = session_clone
                .provider_override
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or(config.reason_primary.provider.as_str());
            let eff_mod = session_clone
                .model_override
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(config.reason_primary.model.as_str());
            let model_profile = resolve_model_profile(&catalog, eff_prov, eff_mod);
            let preset = model_profile
                .as_ref()
                .map(|prof| apply_model_profile_to_preset(&base_preset, prof))
                .unwrap_or(base_preset);
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let active_wbs = collect_active_worldbooks(&catalog, &session_clone, Some(&card));
            (
                session_clone,
                card,
                preset,
                persona,
                model_profile,
                active_wbs,
                catalog.regex_scripts.clone(),
                catalog.global_vars.clone(),
                effective_parent_id,
                context_turns,
            )
        };

        let turn_id = new_protocol_id("turn");

        emit_theater_event(
            event_bus,
            EventKind::OutputStarted,
            OperationStatus::Started,
            json!({
                "domain": "theater",
                "event": "turn_started",
                "sessionId": &session.id,
                "turnId": &turn_id,
                "outputMode": &preset.output_mode,
            }),
        );

        let voice_lang = card
            .voice_binding
            .as_ref()
            .map(|b| b.language.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(config.companion.tts_speech_language.as_str());

        // 1-3. Memory Firewall + Multi-Worldbook Retrieval + Multi-Turn Prompt Assembly.
        let mut local_vars = session.resolve_branch_variables(effective_parent_id.as_deref());
        let branch_memory_tables =
            session.resolve_branch_memory_tables(effective_parent_id.as_deref());
        let mut lorebook_state =
            session.resolve_branch_lorebook_state(effective_parent_id.as_deref());
        let assembled = build_turn_assembly(
            &session,
            &card,
            &preset,
            &persona,
            &worldbooks,
            &global_regex,
            &context_turns,
            &branch_memory_tables,
            user_text,
            guided_instruction,
            "normal",
            config,
            local_e5,
            &self.lorebook_embedding_cache,
            &self.history_embedding_cache,
            repo,
            &mut local_vars,
            &mut global_vars,
            &mut lorebook_state,
        )
        .await;
        let lore_matched_count = assembled.trace.lorebook_hits.len();
        let mut merged_regex = Vec::new();
        merged_regex.extend(global_regex.iter().cloned());
        merged_regex.extend(preset.regex_scripts.iter().cloned());
        merged_regex.extend(card.regex_scripts.iter().cloned());

        let clients = build_clients(config);
        let effective_provider = session
            .provider_override
            .as_deref()
            .filter(|p| !p.trim().is_empty() && clients.contains_key(*p))
            .unwrap_or(config.reason_primary.provider.as_str())
            .to_string();
        let effective_model = session
            .model_override
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or(config.reason_primary.model.as_str())
            .to_string();
        let client = clients
            .get(&effective_provider)
            .ok_or_else(|| AppError::Config("请先在设置中配置主推理模型后再启动剧场对话。".into()))?;

        // 4. Stream via true multi-turn `messages[]` with preset sampling overrides + real Usage/TTFT/TPS telemetry.
        let mut next_scene_tag = session.current_scene_tag.clone();
        let mut next_lighting = session.current_lighting.clone();
        let mut next_bgm_mood = session.current_bgm_mood.clone();
        let mut next_bg_path = session.current_background_path.clone();
        let mut scene_status: Option<String> = None;
        let mut scene_task_triggered = false;

        let mut parser = StageBeatStreamParser::new(StageSurface::Theater, &card.name, 8, voice_lang);
        let mut sparks: Vec<String> = Vec::new();
        let mut emitted_beats: Vec<StageBeat> = Vec::new();
        let mut pending = String::new();
        let mut full_raw = assembled.prefill_prefix.clone();
        let mut reasoning_raw = String::new();
        let prompt_chars = assembled.trace.total_chars;

        let req_started = std::time::Instant::now();
        let mut first_token_at: Option<std::time::Instant> = None;
        let mut latest_usage: Option<Value> = None;

        let inherited_thinking =
            resolve_inherited_thinking_mode(config, &effective_provider, &effective_model);
        let stream_res = if session.stream_output {
            Some(
                client
                    .chat_raw_messages_event_stream(
                        &effective_model,
                        &assembled.messages,
                        Some(&preset.sampling),
                        inherited_thinking,
                    )
                    .await,
            )
        } else {
            None
        };

        let forbidden_owned = forbidden_name_tokens(&card.name);
        let forbidden_refs: Vec<&str> = forbidden_owned.iter().map(String::as_str).collect();

        let mut stream_abort_err: Option<AppError> = None;
        let mut received_visible_delta = false;

        if let Some(Ok(mut stream)) = stream_res {
            let mut last_prose_emit = std::time::Instant::now()
                .checked_sub(std::time::Duration::from_millis(200))
                .unwrap_or_else(std::time::Instant::now);
            let mut last_emitted_preview = String::new();
            let mut last_emitted_thinking: Option<String> = None;
            while let Some(ev_res) = stream.next().await {
                let mut is_reasoning_chunk = false;
                let chunk = match ev_res {
                    Ok(ChatStreamEvent::ContentDelta { text, .. }) => text,
                    Ok(ChatStreamEvent::ReasoningDelta { text, .. }) => {
                        if !text.is_empty() {
                            if first_token_at.is_none() {
                                first_token_at = Some(std::time::Instant::now());
                            }
                            reasoning_raw.push_str(&text);
                            is_reasoning_chunk = true;
                        }
                        String::new()
                    }
                    Ok(ChatStreamEvent::Usage(u)) => {
                        latest_usage = Some(u);
                        continue;
                    }
                    Ok(_) => continue,
                    Err(err) => {
                        tracing::warn!("Theater stream chunk error: {err}");
                        stream_abort_err = Some(err);
                        break;
                    }
                };
                if !chunk.is_empty() && first_token_at.is_none() {
                    first_token_at = Some(std::time::Instant::now());
                }
                if !chunk.is_empty() {
                    received_visible_delta = true;
                    full_raw.push_str(&chunk);
                }
                if preset.output_mode == OutputProtocolMode::DirectNarrative || is_reasoning_chunk {
                    if last_prose_emit.elapsed() >= std::time::Duration::from_millis(32) {
                        last_prose_emit = std::time::Instant::now();
                        let include_preview =
                            preset.output_mode == OutputProtocolMode::DirectNarrative;
                        let (preview, inline_think) =
                            extract_stream_preview_and_thinking(&full_raw, include_preview);
                        let combined_thinking =
                            combine_thinking_texts(&reasoning_raw, inline_think.as_deref());
                        if preview != last_emitted_preview
                            || combined_thinking != last_emitted_thinking
                        {
                            last_emitted_preview = preview.clone();
                            last_emitted_thinking = combined_thinking.clone();
                            emit_theater_event(
                                event_bus,
                                EventKind::OutputDelta,
                                OperationStatus::Delta,
                                json!({
                                    "domain": "theater",
                                    "event": "prose_delta",
                                    "sessionId": &session.id,
                                    "turnId": &turn_id,
                                    "speakerId": &card.name,
                                    "displayText": preview,
                                    "thinkingText": combined_thinking,
                                }),
                            );
                        }
                    }
                    if preset.output_mode == OutputProtocolMode::DirectNarrative || is_reasoning_chunk {
                        continue;
                    }
                }

                pending.push_str(&chunk);
                while let Some(item) = take_next_ndjson_object(&mut pending) {
                    if let Ok(val) = serde_json::from_str::<Value>(&item) {
                        if val.get("type").and_then(Value::as_str) == Some("sparks") {
                            extract_sparks_from_value(&val, &mut sparks);
                            continue;
                        }
                    }
                    if let Ok(new_beats) = parser.push(&item) {
                        for beat in new_beats {
                            emit_theater_event(
                                event_bus,
                                EventKind::OutputDelta,
                                OperationStatus::Delta,
                                json!({
                                    "domain": "theater",
                                    "event": "stage_beat",
                                    "sessionId": &session.id,
                                    "turnId": &turn_id,
                                    "beat": &beat,
                                }),
                            );
                            if !scene_task_triggered {
                                if let Some(spec) = resolve_scene_transition(
                                    user_text,
                                    &beat,
                                    next_scene_tag.as_deref(),
                                    next_lighting.as_deref(),
                                    next_bgm_mood.as_deref(),
                                    next_bg_path.is_some(),
                                ) {
                                    scene_task_triggered = true;
                                    self.dispatch_async_backdrop(
                                        &session.id,
                                        &turn_id,
                                        config,
                                        event_bus,
                                        &spec,
                                        &forbidden_refs,
                                        &mut next_scene_tag,
                                        &mut next_lighting,
                                        &mut next_bgm_mood,
                                        &mut next_bg_path,
                                        &mut scene_status,
                                    );
                                }
                            }
                            emitted_beats.push(beat);
                        }
                    }
                }
            }
        } else if let Some(Err(stream_err)) = stream_res {
            if !should_fallback_to_non_streaming(&stream_err) {
                return Err(stream_err);
            }
            tracing::warn!("Streaming theater call fell back to non-streaming: {stream_err}");
            let reply = client
                .chat_raw_messages_once(
                    &effective_model,
                    &assembled.messages,
                    Some(&preset.sampling),
                    inherited_thinking,
                )
                .await?;
            first_token_at = Some(std::time::Instant::now());
            if let Some(r) = reply.reasoning {
                reasoning_raw.push_str(&r);
            }
            if let Some(u) = reply.usage {
                latest_usage = Some(u);
            }
            if !reply.content.is_empty() {
                received_visible_delta = true;
                full_raw.push_str(&reply.content);
            }
        } else {
            // Explicit one-shot (non-streaming) mode configured on session.
            let reply = client
                .chat_raw_messages_once(
                    &effective_model,
                    &assembled.messages,
                    Some(&preset.sampling),
                    inherited_thinking,
                )
                .await?;
            first_token_at = Some(std::time::Instant::now());
            if let Some(r) = reply.reasoning {
                reasoning_raw.push_str(&r);
            }
            if let Some(u) = reply.usage {
                latest_usage = Some(u);
            }
            if !reply.content.is_empty() {
                received_visible_delta = true;
                full_raw.push_str(&reply.content);
            }
        }

        let stream_warning: Option<String> = match stream_abort_err {
            Some(err) if !received_visible_delta => return Err(err),
            Some(err) => Some(err.to_string()),
            None => None,
        };

        let finished_at = std::time::Instant::now();
        let total_ms = finished_at.duration_since(req_started).as_millis() as u64;
        let ttft_ms = first_token_at
            .map(|t| t.duration_since(req_started).as_millis() as u64)
            .unwrap_or(total_ms);
        let gen_ms = first_token_at
            .map(|t| finished_at.duration_since(t).as_millis() as u64)
            .unwrap_or(total_ms)
            .max(1);
        let (_, inline_thinking) = extract_thinking_blocks(&full_raw);
        let final_thinking = combine_thinking_texts(&reasoning_raw, inline_thinking.as_deref());

        let turn_metrics = build_theater_turn_metrics(
            latest_usage.as_ref(),
            prompt_chars,
            full_raw.chars().count() + reasoning_raw.chars().count(),
            &effective_provider,
            &effective_model,
            ttft_ms,
            total_ms,
            gen_ms,
            model_profile.as_ref(),
        );

        let mut final_trace = assembled.trace;
        let base_stat_data = resolve_branch_stat_data(&context_turns, &card);
        let (mvu_cleaned_raw, next_stat_data, mvu_applied_ops) =
            apply_mvu_update_if_present(&full_raw, base_stat_data.as_ref());
        if mvu_applied_ops > 0 {
            final_trace
                .applied_regex_names
                .push(format!("MVU 变量更新 ({mvu_applied_ops} 项)"));
        }
        let (post_table_raw, next_memory_tables, table_applied_ops) =
            if session.memory_table_enabled
                || mvu_cleaned_raw.to_ascii_lowercase().contains("<memorytableupdate")
            {
                let base_tables = if branch_memory_tables.is_empty() {
                    default_theater_memory_tables()
                } else {
                    branch_memory_tables.clone()
                };
                let tbl_res = extract_and_apply_memory_table_updates(&mvu_cleaned_raw, &base_tables);
                (
                    tbl_res.cleaned_prose,
                    if tbl_res.applied_ops > 0 {
                        Some(tbl_res.updated_tables)
                    } else {
                        None
                    },
                    tbl_res.applied_ops,
                )
            } else {
                (strip_memory_table_tags(&mvu_cleaned_raw), None, 0)
            };
        if table_applied_ops > 0 {
            final_trace
                .applied_regex_names
                .push(format!("记忆表册更新 ({table_applied_ops} 项)"));
        }

        let (beats, suggested_actions) =
            if preset.output_mode == OutputProtocolMode::DirectNarrative {
                let (parsed_beats, parsed_sparks, rx_names, rx_warnings) =
                    parse_direct_narrative_output(
                        &post_table_raw,
                        &card.name,
                        voice_lang,
                        &merged_regex,
                    );
                final_trace.applied_regex_names.extend(rx_names);
                final_trace.applied_regex_names.sort();
                final_trace.applied_regex_names.dedup();
                final_trace.warnings.extend(rx_warnings);
                for beat in &parsed_beats {
                    emit_theater_event(
                        event_bus,
                        EventKind::OutputDelta,
                        OperationStatus::Delta,
                        json!({
                            "domain": "theater",
                            "event": "stage_beat",
                            "sessionId": &session.id,
                            "turnId": &turn_id,
                            "beat": beat,
                        }),
                    );
                    if !scene_task_triggered {
                        if let Some(spec) = resolve_scene_transition(
                            user_text,
                            beat,
                            next_scene_tag.as_deref(),
                            next_lighting.as_deref(),
                            next_bgm_mood.as_deref(),
                            next_bg_path.is_some(),
                        ) {
                            scene_task_triggered = true;
                            self.dispatch_async_backdrop(
                                &session.id,
                                &turn_id,
                                config,
                                event_bus,
                                &spec,
                                &forbidden_refs,
                                &mut next_scene_tag,
                                &mut next_lighting,
                                &mut next_bgm_mood,
                                &mut next_bg_path,
                                &mut scene_status,
                            );
                        }
                    }
                }
                (parsed_beats, default_sparks(parsed_sparks))
            } else if !emitted_beats.is_empty() {
                (emitted_beats, default_sparks(sparks))
            } else {
                let (fallback_beats, fallback_sparks) =
                    parse_theater_output(&full_raw, &card.name, voice_lang);
                for beat in &fallback_beats {
                    emit_theater_event(
                        event_bus,
                        EventKind::OutputDelta,
                        OperationStatus::Delta,
                        json!({
                            "domain": "theater",
                            "event": "stage_beat",
                            "sessionId": &session.id,
                            "turnId": &turn_id,
                            "beat": beat,
                        }),
                    );
                    if !scene_task_triggered {
                        if let Some(spec) = resolve_scene_transition(
                            user_text,
                            beat,
                            next_scene_tag.as_deref(),
                            next_lighting.as_deref(),
                            next_bgm_mood.as_deref(),
                            next_bg_path.is_some(),
                        ) {
                            scene_task_triggered = true;
                            self.dispatch_async_backdrop(
                                &session.id,
                                &turn_id,
                                config,
                                event_bus,
                                &spec,
                                &forbidden_refs,
                                &mut next_scene_tag,
                                &mut next_lighting,
                                &mut next_bgm_mood,
                                &mut next_bg_path,
                                &mut scene_status,
                            );
                        }
                    }
                }
                (fallback_beats, fallback_sparks)
            };

        // 5. Memory Firewall write target check.
        let write_target = resolve_memory_write_target(
            StageSurface::Theater,
            session.memory_scope,
            &session.id,
            session.flowback_opt_in,
        );
        if write_target == MemoryWriteTarget::CompanionMainMemory {
            let stage_summary = beats
                .iter()
                .map(|b| format!("{}: {}", b.speaker_id, b.display_text))
                .collect::<Vec<_>>()
                .join("\n");
            let _ = repo.record_memory_exchange(
                user_text,
                "",
                &stage_summary,
                &format!("theater:{}", session.id),
                true,
            );
        }

        // 6. Append story tree node and persist updated variables + diagnostic trace.
        let now = Utc::now().to_rfc3339();
        let stage_turn = TheaterTurn {
            id: turn_id.clone(),
            role: "stage".into(),
            user_input: None,
            beats,
            suggested_actions: suggested_actions.clone(),
            background_path: next_bg_path.clone(),
            cg_path: None,
            thinking_text: final_thinking.clone(),
            metrics: Some(turn_metrics.clone()),
            stat_data: next_stat_data.clone(),
            raw_output: Some(full_raw.clone()),
            created_at: now.clone(),
        };
        let node_memory_tables_snapshot = next_memory_tables
            .clone()
            .or_else(|| (!branch_memory_tables.is_empty()).then(|| branch_memory_tables.clone()));
        let story_node = TheaterStoryNode {
            id: turn_id.clone(),
            parent_id: effective_parent_id,
            user_input: Some(user_text.to_string()),
            stage_turn: stage_turn.clone(),
            stat_data: next_stat_data,
            memory_tables: node_memory_tables_snapshot,
            variables: Some(local_vars.clone()),
            lorebook_state: (!lorebook_state.entries.is_empty()).then_some(lorebook_state),
            created_at: now.clone(),
        };

        let updated_session = {
            let mut catalog = self.lock_catalog();
            catalog.global_vars = global_vars;
            let target = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            target.ensure_story_tree();
            target.current_scene_tag = next_scene_tag;
            target.current_lighting = next_lighting;
            target.current_bgm_mood = next_bgm_mood;
            target.variables = local_vars;
            if let Some(updated_tables) = next_memory_tables {
                target.memory_tables = updated_tables;
            }
            target.last_prompt_trace = Some(final_trace.clone());
            target.story_nodes.push(story_node);
            target.active_leaf_id = Some(turn_id.clone());
            target.rebuild_active_turns();
            if target.current_background_path.is_none() {
                target.current_background_path = next_bg_path;
            }
            target.updated_at = now;
            let cloned = target.clone();
            self.save_single_session(&catalog, session_id)?;
            cloned
        };

        // Post-turn background maintenance: zero-intrusion sidecar memory-table sync & auto-archive/consolidate.
        self.spawn_post_turn_memory_maintenance(&updated_session, &turn_id, config, event_bus);

        emit_theater_event(
            event_bus,
            EventKind::OutputFinished,
            OperationStatus::Finished,
            json!({
                "domain": "theater",
                "event": "turn_finished",
                "sessionId": &session.id,
                "turnId": &turn_id,
                "suggestedActions": suggested_actions,
                "loreMatched": lore_matched_count,
                "metrics": &turn_metrics,
            }),
        );

        Ok(json!({
            "session": updated_session,
            "latestTurn": stage_turn,
            "sceneStatus": scene_status,
            "loreMatched": lore_matched_count,
            "promptTrace": final_trace,
            "metrics": turn_metrics,
            "streamWarning": stream_warning,
            "memoryWriteTarget": match write_target {
                MemoryWriteTarget::CompanionMainMemory => "companion_shared",
                MemoryWriteTarget::TheaterSessionOnly { .. } => "theater_isolated",
            },
        }))
    }

    /// Continue generating in-place for an existing story node (e.g. when prose was truncated
    /// by `max_tokens` or the user wants a longer scene without adding a fake user turn).
    #[allow(clippy::too_many_arguments)]
    pub async fn continue_node(
        self: &Arc<Self>,
        session_id: &str,
        node_id: &str,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
        event_bus: &EventBus,
    ) -> Result<Value> {
        let _flight_guard = self.acquire_session_flight(session_id)?;
        self.flush_catalog_now()?;
        let (
            session,
            target_node,
            card,
            preset,
            persona,
            model_profile,
            worldbooks,
            global_regex,
            mut global_vars,
            context_turns,
        ) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let resolved_node_id = if node_id.trim().is_empty() {
                session.active_leaf_id.clone().ok_or_else(|| {
                    AppError::Parse("当前剧场还没有可续写的书页。".into())
                })?
            } else {
                node_id.trim().to_string()
            };
            let target_node = session
                .story_nodes
                .iter()
                .find(|n| n.id == resolved_node_id)
                .cloned()
                .ok_or_else(|| {
                    AppError::NotFound(format!("Story node '{resolved_node_id}' not found"))
                })?;
            let context_turns = session.turns_for_node_path(target_node.parent_id.as_deref());
            let session_clone = session.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session_clone.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let base_preset = resolve_effective_preset(&catalog, &session_clone, &card);
            let eff_prov = session_clone
                .provider_override
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or(config.reason_primary.provider.as_str());
            let eff_mod = session_clone
                .model_override
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(config.reason_primary.model.as_str());
            let model_profile = resolve_model_profile(&catalog, eff_prov, eff_mod);
            let preset = model_profile
                .as_ref()
                .map(|prof| apply_model_profile_to_preset(&base_preset, prof))
                .unwrap_or(base_preset);
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let active_wbs = collect_active_worldbooks(&catalog, &session_clone, Some(&card));
            (
                session_clone,
                target_node,
                card,
                preset,
                persona,
                model_profile,
                active_wbs,
                catalog.regex_scripts.clone(),
                catalog.global_vars.clone(),
                context_turns,
            )
        };

        let existing_prose = target_node
            .stage_turn
            .beats
            .iter()
            .map(|b| b.display_text.trim_end())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        let existing_thinking = target_node.stage_turn.thinking_text.clone();
        let turn_id = target_node.id.clone();

        emit_theater_event(
            event_bus,
            EventKind::OutputStarted,
            OperationStatus::Started,
            json!({
                "domain": "theater",
                "event": "turn_started",
                "sessionId": &session.id,
                "turnId": &turn_id,
                "outputMode": &preset.output_mode,
                "continued": true,
            }),
        );

        let voice_lang = card
            .voice_binding
            .as_ref()
            .map(|b| b.language.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(config.companion.tts_speech_language.as_str());

        let anchor_user_text = target_node
            .user_input
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("（请顺着当前开场剧情继续往下推进）");

        let mut local_vars = session.resolve_branch_variables(target_node.parent_id.as_deref());
        let branch_memory_tables =
            session.resolve_branch_memory_tables(Some(target_node.id.as_str()));
        let mut lorebook_state =
            session.resolve_branch_lorebook_state(target_node.parent_id.as_deref());
        let mut assembled = build_turn_assembly(
            &session,
            &card,
            &preset,
            &persona,
            &worldbooks,
            &global_regex,
            &context_turns,
            &branch_memory_tables,
            anchor_user_text,
            None,
            "continue",
            config,
            local_e5,
            &self.lorebook_embedding_cache,
            &self.history_embedding_cache,
            repo,
            &mut local_vars,
            &mut global_vars,
            &mut lorebook_state,
        )
        .await;

        // If the preset appended an assistant prefill message, drop it before appending
        // the existing page prose as the continuation anchor.
        if !assembled.prefill_prefix.is_empty()
            && assembled
                .messages
                .last()
                .and_then(|m| m.get("role"))
                .and_then(Value::as_str)
                == Some("assistant")
        {
            assembled.messages.pop();
        }

        let tail_snippet: String = {
            let chars: Vec<char> = existing_prose.chars().collect();
            let start = chars.len().saturating_sub(120);
            chars[start..]
                .iter()
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };

        let mut prefill_messages = assembled.messages.clone();
        if !existing_prose.is_empty() {
            prefill_messages.push(json!({
                "role": "assistant",
                "content": existing_prose,
            }));
        }

        let mut fallback_messages = prefill_messages.clone();
        fallback_messages.push(json!({
            "role": "user",
            "content": format!(
                "（系统续写指令：请紧接你上一条回复末尾的「{tail_snippet}」直接继续往下写，不要重复已写过的句子，保持人物语气与文风完全连贯，并在本段结束时按设定补全状态栏与舞台标签。）"
            ),
        }));

        let use_assistant_prefill =
            preset.prefill_mode == PrefillMode::AssistantMessage && !existing_prose.is_empty();

        let mut merged_regex = Vec::new();
        merged_regex.extend(global_regex.iter().cloned());
        merged_regex.extend(preset.regex_scripts.iter().cloned());
        merged_regex.extend(card.regex_scripts.iter().cloned());

        let clients = build_clients(config);
        let effective_provider = session
            .provider_override
            .as_deref()
            .filter(|p| !p.trim().is_empty() && clients.contains_key(*p))
            .unwrap_or(config.reason_primary.provider.as_str())
            .to_string();
        let effective_model = session
            .model_override
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or(config.reason_primary.model.as_str())
            .to_string();
        let client = clients
            .get(&effective_provider)
            .ok_or_else(|| AppError::Config("请先在设置中配置主推理模型后再续写。".into()))?;

        let prompt_chars = assembled.trace.total_chars + existing_prose.chars().count();
        let req_started = std::time::Instant::now();
        let mut first_token_at: Option<std::time::Instant> = None;
        let mut latest_usage: Option<Value> = None;
        let mut new_raw = String::new();
        let mut reasoning_raw = String::new();

        let primary_messages = if use_assistant_prefill {
            &prefill_messages
        } else {
            &fallback_messages
        };

        let inherited_thinking =
            resolve_inherited_thinking_mode(config, &effective_provider, &effective_model);
        let mut continue_abort_err: Option<AppError> = None;

        let continue_stream = if session.stream_output {
            let mut stream_res = client
                .chat_raw_messages_event_stream(
                    &effective_model,
                    primary_messages,
                    Some(&preset.sampling),
                    inherited_thinking,
                )
                .await;

            if let Err(ref err) = stream_res {
                if use_assistant_prefill && should_retry_continue_without_prefill(err) {
                    tracing::debug!(
                        "Assistant prefill continue rejected by endpoint ({err}); falling back to user continue anchor"
                    );
                    stream_res = client
                        .chat_raw_messages_event_stream(
                            &effective_model,
                            &fallback_messages,
                            Some(&preset.sampling),
                            inherited_thinking,
                        )
                        .await;
                }
            }
            Some(stream_res?)
        } else {
            let mut once_res = client
                .chat_raw_messages_once(
                    &effective_model,
                    primary_messages,
                    Some(&preset.sampling),
                    inherited_thinking,
                )
                .await;
            if let Err(ref err) = once_res {
                if use_assistant_prefill && should_retry_continue_without_prefill(err) {
                    once_res = client
                        .chat_raw_messages_once(
                            &effective_model,
                            &fallback_messages,
                            Some(&preset.sampling),
                            inherited_thinking,
                        )
                        .await;
                }
            }
            let reply = once_res?;
            first_token_at = Some(std::time::Instant::now());
            if let Some(r) = reply.reasoning {
                reasoning_raw.push_str(&r);
            }
            if let Some(u) = reply.usage {
                latest_usage = Some(u);
            }
            new_raw.push_str(&reply.content);
            None
        };

        let mut last_prose_emit = std::time::Instant::now()
            .checked_sub(std::time::Duration::from_millis(200))
            .unwrap_or_else(std::time::Instant::now);
        let mut last_emitted_preview = String::new();
        let mut last_emitted_thinking: Option<String> = None;

        if let Some(mut stream) = continue_stream {
            while let Some(ev_res) = stream.next().await {
            let mut is_reasoning_chunk = false;
            let chunk = match ev_res {
                Ok(ChatStreamEvent::ContentDelta { text, .. }) => text,
                Ok(ChatStreamEvent::ReasoningDelta { text, .. }) => {
                    if !text.is_empty() {
                        if first_token_at.is_none() {
                            first_token_at = Some(std::time::Instant::now());
                        }
                        reasoning_raw.push_str(&text);
                        is_reasoning_chunk = true;
                    }
                    String::new()
                }
                Ok(ChatStreamEvent::Usage(u)) => {
                    latest_usage = Some(u);
                    continue;
                }
                Ok(_) => continue,
                Err(err) => {
                    tracing::warn!("Theater continue stream chunk error: {err}");
                    continue_abort_err = Some(err);
                    break;
                }
            };
            if !chunk.is_empty() && first_token_at.is_none() {
                first_token_at = Some(std::time::Instant::now());
            }
            if !chunk.is_empty() {
                new_raw.push_str(&chunk);
            }
            let _ = is_reasoning_chunk;
            if last_prose_emit.elapsed() >= std::time::Duration::from_millis(32) {
                last_prose_emit = std::time::Instant::now();
                let (delta_preview, inline_think) =
                    extract_stream_preview_and_thinking(&new_raw, true);
                let new_thinking = combine_thinking_texts(&reasoning_raw, inline_think.as_deref());
                let combined_thinking = combine_thinking_texts(
                    existing_thinking.as_deref().unwrap_or(""),
                    new_thinking.as_deref(),
                );
                let merged_preview = merge_continued_prose(&existing_prose, &delta_preview);
                if merged_preview != last_emitted_preview
                    || combined_thinking != last_emitted_thinking
                {
                    last_emitted_preview = merged_preview.clone();
                    last_emitted_thinking = combined_thinking.clone();
                    emit_theater_event(
                        event_bus,
                        EventKind::OutputDelta,
                        OperationStatus::Delta,
                        json!({
                            "domain": "theater",
                            "event": "prose_delta",
                            "sessionId": &session.id,
                            "turnId": &turn_id,
                            "speakerId": &card.name,
                            "displayText": merged_preview,
                            "thinkingText": combined_thinking,
                        }),
                    );
                }
            }
            }
        }

        let continue_warning: Option<String> = match continue_abort_err {
            Some(err) if new_raw.trim().is_empty() => return Err(err),
            Some(err) => Some(err.to_string()),
            None => None,
        };

        let finished_at = std::time::Instant::now();
        let total_ms = finished_at.duration_since(req_started).as_millis() as u64;
        let ttft_ms = first_token_at
            .map(|t| t.duration_since(req_started).as_millis() as u64)
            .unwrap_or(total_ms);
        let gen_ms = first_token_at
            .map(|t| finished_at.duration_since(t).as_millis() as u64)
            .unwrap_or(total_ms)
            .max(1);

        let (cleaned_new_raw, inline_new_thinking) = extract_thinking_blocks(&new_raw);
        let new_thinking = combine_thinking_texts(&reasoning_raw, inline_new_thinking.as_deref());
        let final_thinking = combine_thinking_texts(
            existing_thinking.as_deref().unwrap_or(""),
            new_thinking.as_deref(),
        );

        let delta_metrics = build_theater_turn_metrics(
            latest_usage.as_ref(),
            prompt_chars,
            new_raw.chars().count() + reasoning_raw.chars().count(),
            &effective_provider,
            &effective_model,
            ttft_ms,
            total_ms,
            gen_ms,
            model_profile.as_ref(),
        );
        let merged_metrics = merge_turn_metrics(target_node.stage_turn.metrics.as_ref(), delta_metrics);

        let base_stat_data = target_node
            .stage_turn
            .stat_data
            .clone()
            .or_else(|| target_node.stat_data.clone())
            .or_else(|| resolve_branch_stat_data(&context_turns, &card));
        let (cleaned_new_mvu, next_stat_data, mvu_applied_ops) =
            apply_mvu_update_if_present(&cleaned_new_raw, base_stat_data.as_ref());
        let (cleaned_new_tbl, next_memory_tables, table_applied_ops) =
            if session.memory_table_enabled
                || cleaned_new_mvu.to_ascii_lowercase().contains("<memorytableupdate")
            {
                let base_tables = if branch_memory_tables.is_empty() {
                    default_theater_memory_tables()
                } else {
                    branch_memory_tables.clone()
                };
                let tbl_res = extract_and_apply_memory_table_updates(&cleaned_new_mvu, &base_tables);
                (
                    tbl_res.cleaned_prose,
                    if tbl_res.applied_ops > 0 {
                        Some(tbl_res.updated_tables)
                    } else {
                        None
                    },
                    tbl_res.applied_ops,
                )
            } else {
                (strip_memory_table_tags(&cleaned_new_mvu), None, 0)
            };
        let existing_raw = target_node
            .stage_turn
            .raw_output
            .as_deref()
            .unwrap_or(&existing_prose);
        let merged_full_raw = merge_continued_prose(existing_raw, &cleaned_new_raw);
        let merged_raw = merge_continued_prose(&existing_prose, &cleaned_new_tbl);
        let mut final_trace = assembled.trace;
        if mvu_applied_ops > 0 {
            final_trace
                .applied_regex_names
                .push(format!("MVU 变量更新 ({mvu_applied_ops} 项)"));
        }
        if table_applied_ops > 0 {
            final_trace
                .applied_regex_names
                .push(format!("记忆表册更新 ({table_applied_ops} 项)"));
        }
        let (parsed_beats, parsed_sparks, rx_names, rx_warnings) =
            parse_direct_narrative_output(&merged_raw, &card.name, voice_lang, &merged_regex);
        final_trace.applied_regex_names.extend(rx_names);
        final_trace.applied_regex_names.sort();
        final_trace.applied_regex_names.dedup();
        final_trace.warnings.extend(rx_warnings);

        let suggested_actions = if !parsed_sparks.is_empty() {
            parsed_sparks
        } else if !target_node.stage_turn.suggested_actions.is_empty() {
            target_node.stage_turn.suggested_actions.clone()
        } else {
            default_sparks(Vec::new())
        };

        let now = Utc::now().to_rfc3339();
        let updated_turn = TheaterTurn {
            id: turn_id.clone(),
            role: "stage".into(),
            user_input: None,
            beats: parsed_beats,
            suggested_actions: suggested_actions.clone(),
            background_path: target_node.stage_turn.background_path.clone(),
            cg_path: target_node.stage_turn.cg_path.clone(),
            thinking_text: final_thinking,
            metrics: Some(merged_metrics.clone()),
            stat_data: next_stat_data.clone(),
            raw_output: Some(merged_full_raw),
            created_at: target_node.stage_turn.created_at.clone(),
        };

        let updated_session = {
            let mut catalog = self.lock_catalog();
            catalog.global_vars = global_vars;
            let target = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            target.ensure_story_tree();
            if let Some(node) = target.story_nodes.iter_mut().find(|n| n.id == turn_id) {
                node.stage_turn = updated_turn.clone();
                node.stat_data = next_stat_data;
                node.memory_tables = next_memory_tables
                    .clone()
                    .or_else(|| (!branch_memory_tables.is_empty()).then(|| branch_memory_tables.clone()));
                node.variables = Some(local_vars.clone());
                node.lorebook_state = (!lorebook_state.entries.is_empty()).then_some(lorebook_state);
            }
            target.variables = local_vars;
            if let Some(updated_tables) = next_memory_tables {
                target.memory_tables = updated_tables;
            }
            target.rebuild_active_turns();
            target.updated_at = now;
            let cloned = target.clone();
            self.save_single_session(&catalog, session_id)?;
            cloned
        };

        // Post-turn background maintenance: zero-intrusion sidecar memory-table sync & auto-archive/consolidate.
        self.spawn_post_turn_memory_maintenance(&updated_session, &turn_id, config, event_bus);

        emit_theater_event(
            event_bus,
            EventKind::OutputFinished,
            OperationStatus::Finished,
            json!({
                "domain": "theater",
                "event": "turn_finished",
                "sessionId": &session.id,
                "turnId": &turn_id,
                "suggestedActions": suggested_actions,
                "metrics": &merged_metrics,
                "continued": true,
            }),
        );

        Ok(json!({
            "session": updated_session,
            "latestTurn": updated_turn,
            "promptTrace": final_trace,
            "metrics": merged_metrics,
            "streamWarning": continue_warning,
            "continued": true,
        }))
    }

    /// One-click AI distillation of the active story branch into `session.story_summary`.
    /// Never called automatically behind the user's back.
    pub fn update_memory_tables(
        &self,
        session_id: &str,
        tables: Option<Vec<TheaterMemoryTable>>,
        enabled: Option<bool>,
        auto_extract: Option<bool>,
        update_mode: Option<TheaterMemoryTableUpdateMode>,
        init_default: bool,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let target = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        target.ensure_story_tree();
        if init_default {
            target.memory_tables = default_theater_memory_tables();
        } else if let Some(next_tables) = tables {
            target.memory_tables = next_tables;
        }
        if let Some(flag) = enabled {
            target.memory_table_enabled = flag;
            if flag && target.memory_tables.is_empty() {
                target.memory_tables = default_theater_memory_tables();
            }
        }
        if let Some(mode) = update_mode {
            target.memory_table_update_mode = mode;
            target.memory_table_auto_extract = mode != TheaterMemoryTableUpdateMode::Manual;
        } else if let Some(auto) = auto_extract {
            target.memory_table_auto_extract = auto;
            if !auto {
                target.memory_table_update_mode = TheaterMemoryTableUpdateMode::Manual;
            } else if target.memory_table_update_mode == TheaterMemoryTableUpdateMode::Manual {
                target.memory_table_update_mode = TheaterMemoryTableUpdateMode::Sidecar;
            }
        }
        // Keep the active leaf node snapshot synchronized so manual/backfill edits stay branch-bound.
        if let Some(leaf_id) = target.active_leaf_id.clone() {
            if let Some(node) = target.story_nodes.iter_mut().find(|n| n.id == leaf_id) {
                node.memory_tables = Some(target.memory_tables.clone());
            }
        }
        target.updated_at = Utc::now().to_rfc3339();
        let cloned = target.clone();
        self.save_catalog(&catalog)?;
        Ok(cloned)
    }

    /// Use the summary/sidecar (or primary) LLM to distill recent active-branch chapters into
    /// incremental row updates for the session's structured Memory Ledger.
    pub async fn refresh_memory_tables(
        &self,
        session_id: &str,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        self.refresh_memory_tables_for_node(session_id, None, config)
            .await
    }

    /// Branch-safe sidecar Memory Ledger sync. When `target_node_id` is supplied (post-turn
    /// background mode), updates that node's snapshot directly and only refreshes session-level
    /// `memory_tables` if the user is still on that branch.
    pub async fn refresh_memory_tables_for_node(
        &self,
        session_id: &str,
        target_node_id: Option<&str>,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        {
            let mut active = self
                .refreshing_memory_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !active.insert(session_id.to_string()) {
                return Err(AppError::Other("当前篇章正在同步记忆表册，请稍候。".into()));
            }
        }
        struct RefreshGuard<'a> {
            set: &'a Mutex<std::collections::HashSet<String>>,
            id: String,
        }
        impl Drop for RefreshGuard<'_> {
            fn drop(&mut self) {
                let mut active = self.set.lock().unwrap_or_else(|e| e.into_inner());
                active.remove(&self.id);
            }
        }
        let _guard = RefreshGuard {
            set: &self.refreshing_memory_sessions,
            id: session_id.to_string(),
        };

        let (session, card, persona, active_turns, resolved_leaf_id, base_tables_opt) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let leaf_id = target_node_id
                .map(ToOwned::to_owned)
                .or_else(|| session.active_leaf_id.clone());
            let active_turns = session.turns_for_node_path(leaf_id.as_deref());
            let branch_tables = session.resolve_branch_memory_tables(leaf_id.as_deref());
            let session_clone = session.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session_clone.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            (session_clone, card, persona, active_turns, leaf_id, branch_tables)
        };

        let mut base_tables = if base_tables_opt.is_empty() {
            default_theater_memory_tables()
        } else {
            base_tables_opt
        };

        let max_excerpt_chars = if target_node_id.is_some() { 6_000 } else { 16_000 };
        let mut excerpts: Vec<String> = Vec::new();
        let mut used_chars = 0usize;
        for turn in active_turns.iter().rev() {
            let line = if turn.role == "user" {
                turn.user_input
                    .as_deref()
                    .map(|u| format!("【{}】{}", persona.name, u.trim()))
                    .unwrap_or_default()
            } else {
                let text = turn
                    .beats
                    .iter()
                    .map(|b| strip_status_blocks_for_prompt(b.display_text.trim()))
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                if text.is_empty() {
                    String::new()
                } else {
                    format!("【{}】{}", card.name, text)
                }
            };
            if line.is_empty() {
                continue;
            }
            let len = line.chars().count();
            if !excerpts.is_empty() && used_chars + len > max_excerpt_chars {
                break;
            }
            used_chars += len;
            excerpts.push(line);
        }
        excerpts.reverse();
        if excerpts.is_empty() {
            return Err(AppError::Parse("当前篇章尚无可供梳理的剧情正文。".into()));
        }

        let (client, model_name) = Self::resolve_summary_client_and_model(&session, config)?;
        let messages = build_memory_table_backfill_messages(
            &base_tables,
            &excerpts,
            &card.name,
            &persona.name,
        );
        let summary_thinking = if matches!(
            client.api_type(),
            crate::infra::loader::config::ProviderApiType::Gemini
                | crate::infra::loader::config::ProviderApiType::VertexAi
        ) {
            None
        } else {
            Some("off")
        };
        let raw_reply = client
            .chat_raw_messages_once(&model_name, &messages, None, summary_thinking)
            .await?;
        let (cleaned_reply, _) = extract_thinking_blocks(&raw_reply.content);
        let mut applied_ops = 0usize;
        apply_memory_table_json_body(&cleaned_reply, &mut base_tables, &mut applied_ops);

        let updated_session = if let Some(tid) = target_node_id {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            if let Some(node) = target.story_nodes.iter_mut().find(|n| n.id == tid) {
                node.memory_tables = Some(base_tables.clone());
            }
            if target.active_leaf_id.as_deref() == Some(tid) {
                target.memory_tables = base_tables;
            }
            target.updated_at = Utc::now().to_rfc3339();
            let cloned = target.clone();
            self.save_catalog(&catalog)?;
            cloned
        } else {
            let _ = resolved_leaf_id;
            self.update_memory_tables(
                session_id,
                Some(base_tables),
                Some(true),
                None,
                None,
                false,
            )?
        };
        Ok(json!({
            "session": updated_session,
            "appliedOps": applied_ops,
        }))
    }

    /// Spawn optional fire-and-forget post-turn maintenance tasks:
    /// 1) Zero-intrusion Sidecar memory-table sync (when enabled & mode == Sidecar).
    /// 2) Auto-archive batch + automatic `small` -> `grand` chronicle consolidation (when enabled).
    fn spawn_post_turn_memory_maintenance(
        self: &Arc<Self>,
        updated_session: &TheaterSession,
        turn_id: &str,
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) {
        if updated_session.memory_table_enabled
            && updated_session.effective_memory_table_mode()
                == TheaterMemoryTableUpdateMode::Sidecar
        {
            let mgr = Arc::clone(self);
            let sid = updated_session.id.clone();
            let tid = turn_id.to_string();
            let cfg = config.clone();
            let bus = event_bus.clone();
            tokio::spawn(async move {
                if let Ok(val) = mgr
                    .refresh_memory_tables_for_node(&sid, Some(&tid), &cfg)
                    .await
                {
                    let ops = val.get("appliedOps").and_then(Value::as_u64).unwrap_or(0);
                    if ops > 0 {
                        emit_theater_event(
                            &bus,
                            EventKind::OutputDelta,
                            OperationStatus::Delta,
                            json!({
                                "domain": "theater",
                                "event": "memory_tables_updated",
                                "sessionId": sid,
                                "turnId": tid,
                                "appliedOps": ops,
                            }),
                        );
                    }
                }
            });
        }

        if updated_session.compaction.auto_archive_enabled {
            let path_nodes =
                updated_session.path_to_node(updated_session.active_leaf_id.as_deref());
            let ordered_ids: Vec<&str> = path_nodes.iter().map(|n| n.id.as_str()).collect();
            let hidden = updated_session.hidden_node_ids_for_stage_order(&ordered_ids);
            let unarchived_count = path_nodes
                .iter()
                .filter(|n| !hidden.contains(n.id.as_str()))
                .count();
            let trigger_threshold = updated_session
                .compaction
                .keep_recent_raw_chapters
                .saturating_add(updated_session.compaction.archive_batch_size);
            if unarchived_count >= trigger_threshold {
                let mgr = Arc::clone(self);
                let sid = updated_session.id.clone();
                let cfg = config.clone();
                let bus = event_bus.clone();
                let consolidate_threshold =
                    updated_session.compaction.auto_consolidate_threshold.max(2);
                tokio::spawn(async move {
                    if let Ok(val) = mgr.archive_batch(&sid, None, None, &cfg).await {
                        emit_theater_event(
                            &bus,
                            EventKind::OutputDelta,
                            OperationStatus::Delta,
                            json!({
                                "domain": "theater",
                                "event": "chronicle_archived",
                                "sessionId": sid,
                                "entry": val.get("entry").cloned().unwrap_or(Value::Null),
                            }),
                        );
                        // Auto-roll small chronicles into a grand arc when threshold is reached.
                        let small_count = val
                            .get("session")
                            .and_then(|s| serde_json::from_value::<TheaterSession>(s.clone()).ok())
                            .map(|s| {
                                let pnodes = s.path_to_node(s.active_leaf_id.as_deref());
                                let nset: std::collections::HashSet<&str> =
                                    pnodes.iter().map(|n| n.id.as_str()).collect();
                                s.active_chronicles_for_nodes(&nset)
                                    .into_iter()
                                    .filter(|c| c.tier == "small")
                                    .count()
                            })
                            .unwrap_or(0);
                        if small_count >= consolidate_threshold {
                            if let Ok(grand_val) = mgr.consolidate_chronicles(&sid, &cfg).await {
                                emit_theater_event(
                                    &bus,
                                    EventKind::OutputDelta,
                                    OperationStatus::Delta,
                                    json!({
                                        "domain": "theater",
                                        "event": "chronicle_consolidated",
                                        "sessionId": sid,
                                        "entry": grand_val.get("entry").cloned().unwrap_or(Value::Null),
                                    }),
                                );
                            }
                        }
                    }
                });
            }
        }
    }
    /// Draft an in-character `{{user}}` reply / action into the composer (Impersonate).
    pub async fn impersonate_reply(
        &self,
        session_id: &str,
        hint: Option<&str>,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
    ) -> Result<Value> {
        let (
            session,
            card,
            preset,
            persona,
            worldbooks,
            global_regex,
            mut global_vars,
            context_turns,
        ) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let context_turns = session.turns_for_node_path(session.active_leaf_id.as_deref());
            let session_clone = session.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session_clone.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let base_preset = resolve_effective_preset(&catalog, &session_clone, &card);
            let eff_prov = session_clone
                .provider_override
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or(config.reason_primary.provider.as_str());
            let eff_mod = session_clone
                .model_override
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(config.reason_primary.model.as_str());
            let preset = resolve_model_profile(&catalog, eff_prov, eff_mod)
                .map(|prof| apply_model_profile_to_preset(&base_preset, &prof))
                .unwrap_or(base_preset);
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let active_wbs = collect_active_worldbooks(&catalog, &session_clone, Some(&card));
            (
                session_clone,
                card,
                preset,
                persona,
                active_wbs,
                catalog.regex_scripts.clone(),
                catalog.global_vars.clone(),
                context_turns,
            )
        };

        let hint_clean = hint.map(str::trim).filter(|s| !s.is_empty());
        let user_directive = match hint_clean {
            Some(h) => format!(
                "【替玩家代写下一句发言/行动】请完全站在玩家角色「{}」的第一人称或动作视角，结合前文剧情与下列意图提示，写出一段自然贴合人设的回复或行动（80~220字）：\n意图提示：{h}\n要求：直接输出玩家要说的话与动作描写，不要输出任何状态栏、思维链、舞台标签或元解释。",
                persona.name
            ),
            None => format!(
                "【替玩家代写下一句发言/行动】请完全站在玩家角色「{}」的视角，紧接上一幕剧情，写出一段自然、生动、推动剧情发展的回复或行动（80~220字）。直接输出玩家正文，不要输出任何状态栏、思维链、舞台标签或元解释。",
                persona.name
            ),
        };

        let mut local_vars = session.resolve_branch_variables(session.active_leaf_id.as_deref());
        let branch_memory_tables =
            session.resolve_branch_memory_tables(session.active_leaf_id.as_deref());
        let mut lorebook_state =
            session.resolve_branch_lorebook_state(session.active_leaf_id.as_deref());
        let mut assembled = build_turn_assembly(
            &session,
            &card,
            &preset,
            &persona,
            &worldbooks,
            &global_regex,
            &context_turns,
            &branch_memory_tables,
            &user_directive,
            None,
            "impersonate",
            config,
            local_e5,
            &self.lorebook_embedding_cache,
            &self.history_embedding_cache,
            repo,
            &mut local_vars,
            &mut global_vars,
            &mut lorebook_state,
        )
        .await;

        // Strip trailing assistant prefill if present so the model writes cleanly as {{user}}
        if !assembled.prefill_prefix.is_empty()
            && assembled
                .messages
                .last()
                .and_then(|m| m.get("role"))
                .and_then(Value::as_str)
                == Some("assistant")
        {
            assembled.messages.pop();
        }

        let clients = build_clients(config);
        let eff_provider = session
            .provider_override
            .as_deref()
            .filter(|p| !p.trim().is_empty() && clients.contains_key(*p))
            .unwrap_or(config.reason_primary.provider.as_str())
            .to_string();
        let eff_model = session
            .model_override
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or(config.reason_primary.model.as_str())
            .to_string();
        let client = clients
            .get(&eff_provider)
            .ok_or_else(|| AppError::Config("请先在设置中配置可用推理模型后再使用替我发言。".into()))?;
        let thinking = if matches!(
            client.api_type(),
            crate::infra::loader::config::ProviderApiType::Gemini
                | crate::infra::loader::config::ProviderApiType::VertexAi
        ) {
            None
        } else {
            Some("off")
        };
        let raw_reply = client
            .chat_raw_messages_once(&eff_model, &assembled.messages, None, thinking)
            .await?;
        let draft = strip_direct_narrative_tags_for_stream(&raw_reply.content)
            .trim()
            .to_string();
        if draft.is_empty() {
            return Err(AppError::Parse("模型未能生成有效的代写草稿，请重试。".into()));
        }
        Ok(json!({ "draft": draft }))
    }

    pub async fn summarize_session(
        self: &Arc<Self>,
        session_id: &str,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        let (session, card, persona, active_turns) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let turns = session.turns_for_node_path(session.active_leaf_id.as_deref());
            let session_clone = session.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session_clone.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            (session_clone, card, persona, turns)
        };

        if active_turns.is_empty() {
            return Err(AppError::Parse("当前篇章尚无对话记录可供提炼摘要。".into()));
        }

        let clients = build_clients(config);
        let effective_provider = session
            .provider_override
            .as_deref()
            .filter(|p| !p.trim().is_empty() && clients.contains_key(*p))
            .unwrap_or(config.reason_primary.provider.as_str())
            .to_string();
        let effective_model = session
            .model_override
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or(config.reason_primary.model.as_str())
            .to_string();
        let client = clients
            .get(&effective_provider)
            .ok_or_else(|| AppError::Config("请先在设置中配置主推理模型后再提炼前情提要。".into()))?;

        // Collect recent active transcript up to ~18,000 chars for accurate distillation.
        let mut transcript_parts: Vec<String> = Vec::new();
        let mut used_chars = 0usize;
        for turn in active_turns.iter().rev() {
            let entry = if turn.role == "user" {
                turn.user_input
                    .as_deref()
                    .map(|u| format!("【{}】{}", persona.name, u.trim()))
                    .unwrap_or_default()
            } else {
                let text = turn
                    .beats
                    .iter()
                    .map(|b| b.display_text.trim())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                if text.is_empty() {
                    String::new()
                } else {
                    format!("【{}】{}", card.name, text)
                }
            };
            if entry.is_empty() {
                continue;
            }
            let len = entry.chars().count();
            if !transcript_parts.is_empty() && used_chars + len > 18_000 {
                break;
            }
            used_chars += len;
            transcript_parts.push(entry);
        }
        transcript_parts.reverse();

        let sys_prompt = "你是资深的互动小说剧情书记官。请根据既有前情提要与最新对话记录，提炼一份精炼、客观、高信息密度的「前情提要」（控制在 250~500 字以内），用于长期剧情记忆维持。\n请分条列出：\n1. 核心剧情进展（按时间线）\n2. 人物关系与态度变化\n3. 关键地点、物品、约定与数值/状态变化\n4. 当前悬念与未完待续的目标\n只输出纯中文摘要正文，不要输出任何客套话、不要输出 <think> 或多余标记。";
        let mut user_payload = String::new();
        if !session.story_summary.trim().is_empty() {
            user_payload.push_str("## 既有前情提要\n");
            user_payload.push_str(session.story_summary.trim());
            user_payload.push_str("\n\n");
        }
        user_payload.push_str("## 当前剧情对话记录\n");
        user_payload.push_str(&transcript_parts.join("\n\n"));

        let summary_thinking = if matches!(
            client.api_type(),
            crate::infra::loader::config::ProviderApiType::Gemini
                | crate::infra::loader::config::ProviderApiType::VertexAi
        ) {
            None
        } else {
            Some("disabled")
        };
        let raw_summary = client
            .chat_with_thinking(&effective_model, sys_prompt, &user_payload, summary_thinking)
            .await?;
        let (cleaned_summary, _) = extract_thinking_blocks(&raw_summary);
        let final_summary = cleaned_summary.trim().to_string();
        if final_summary.is_empty() {
            return Err(AppError::Other("模型返回了空的前情提要，请稍后重试。".into()));
        }

        let updated_session = self.update_session_narrative_meta(
            session_id,
            None,
            None,
            None,
            None,
            None,
            Some(final_summary.clone()),
        )?;

        Ok(json!({
            "session": updated_session,
            "summary": final_summary,
        }))
    }

    fn resolve_summary_client_and_model(
        session: &TheaterSession,
        config: &RuntimeConfig,
    ) -> Result<(crate::infra::providers::openai_compat_client::OpenAiCompatClient, String)> {
        let clients = build_clients(config);
        let dedicated_provider = session
            .compaction
            .summary_provider
            .as_deref()
            .filter(|p| !p.trim().is_empty() && clients.contains_key(*p));
        let dedicated_model = session
            .compaction
            .summary_model
            .as_deref()
            .filter(|m| !m.trim().is_empty());

        let (provider_name, model_name) = if let (Some(p), Some(m)) = (dedicated_provider, dedicated_model) {
            (p.to_string(), m.to_string())
        } else {
            let p = session
                .provider_override
                .as_deref()
                .filter(|p| !p.trim().is_empty() && clients.contains_key(*p))
                .unwrap_or(config.reason_primary.provider.as_str())
                .to_string();
            let m = session
                .model_override
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(config.reason_primary.model.as_str())
                .to_string();
            (p, m)
        };
        let client = clients
            .get(&provider_name)
            .cloned()
            .ok_or_else(|| AppError::Config("请先在设置中配置可用推理模型或专用摘要模型。".into()))?;
        Ok((client, model_name))
    }

    /// Batch-archive the oldest unarchived chapters along the active story branch into a
    /// locked `small` chronicle entry and mark those chapters hidden from future `chatHistory`
    /// (preserving a static prompt prefix for high cloud Prompt Cache hit rates).
    pub async fn archive_batch(
        self: &Arc<Self>,
        session_id: &str,
        batch_size_override: Option<usize>,
        keep_recent_override: Option<usize>,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        {
            let mut active = self
                .archiving_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !active.insert(session_id.to_string()) {
                return Err(AppError::Other("当前篇章正在归档卷宗中，请稍候。".into()));
            }
        }
        struct ArchiveGuard<'a> {
            set: &'a Mutex<std::collections::HashSet<String>>,
            id: String,
        }
        impl Drop for ArchiveGuard<'_> {
            fn drop(&mut self) {
                let mut active = self.set.lock().unwrap_or_else(|e| e.into_inner());
                active.remove(&self.id);
            }
        }
        let _guard = ArchiveGuard {
            set: &self.archiving_sessions,
            id: session_id.to_string(),
        };

        let (session, card, persona, path_nodes) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let path_nodes = session.path_to_node(session.active_leaf_id.as_deref());
            let session_clone = session.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session_clone.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            (session_clone, card, persona, path_nodes)
        };

        let keep_recent = keep_recent_override
            .unwrap_or(session.compaction.keep_recent_raw_chapters)
            .clamp(1, 40);
        let batch_size = batch_size_override
            .unwrap_or(session.compaction.archive_batch_size)
            .clamp(2, 50);

        let ordered_ids: Vec<&str> = path_nodes.iter().map(|n| n.id.as_str()).collect();
        let hidden = session.hidden_node_ids_for_stage_order(&ordered_ids);
        let unarchived_indexed: Vec<(usize, &TheaterStoryNode)> = path_nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| !hidden.contains(n.id.as_str()))
            .collect();

        if unarchived_indexed.len() <= keep_recent {
            return Err(AppError::Parse(format!(
                "当前仅有 {} 幕未归档原文，尚未超出保留的最近 {} 幕原文水位。",
                unarchived_indexed.len(),
                keep_recent
            )));
        }
        let eligible_count = unarchived_indexed.len() - keep_recent;
        let take_count = eligible_count.min(batch_size);
        let batch_slice = &unarchived_indexed[..take_count];
        let start_chapter = batch_slice.first().map(|(i, _)| i + 1).unwrap_or(1);
        let end_chapter = batch_slice.last().map(|(i, _)| i + 1).unwrap_or(start_chapter);
        let covered_node_ids: Vec<String> = batch_slice.iter().map(|(_, n)| n.id.clone()).collect();

        let mut transcript_parts = Vec::new();
        for (idx, node) in batch_slice {
            let mut block = format!("--- 第 {} 幕 ---\n", idx + 1);
            if let Some(u) = node.user_input.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                block.push_str(&format!("【{}】{}\n", persona.name, u));
            }
            let prose = node
                .stage_turn
                .beats
                .iter()
                .map(|b| strip_status_blocks_for_prompt(b.display_text.trim()))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            if !prose.is_empty() {
                block.push_str(&format!("【{}】{}", card.name, prose));
            }
            transcript_parts.push(block);
        }
        let transcript = transcript_parts.join("\n\n");
        let (client, model_name) = Self::resolve_summary_client_and_model(&session, config)?;
        let default_sys_prompt = "你是互动小说长篇卷宗书记官。请将下面这一阶段连续剧情压制成一段高信息密度、客观准确的「卷宗小结」（控制在 200~380 字），供后续对话在隐藏该阶段原文后维持连贯记忆。\n请包含：\n1. 核心事件与场景推进（按时间先后）\n2. 人物态度、关系与情绪关键转折\n3. 新出现的重要人物、地点、道具、约定或关键数值变化\n4. 尚未解决的伏笔\n严禁脑补未发生的情节，只输出纯中文精炼正文，不要输出客套话或 <think> 标签。";
        let sys_prompt = session
            .compaction
            .custom_summary_prompt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_sys_prompt);
        let user_payload = format!(
            "待归档区间：第 {start_chapter}–{end_chapter} 幕（共 {take_count} 幕）\n\n{transcript}"
        );
        let summary_thinking = if matches!(
            client.api_type(),
            crate::infra::loader::config::ProviderApiType::Gemini
                | crate::infra::loader::config::ProviderApiType::VertexAi
        ) {
            None
        } else {
            Some("disabled")
        };
        let raw_summary = client
            .chat_with_thinking(&model_name, sys_prompt, &user_payload, summary_thinking)
            .await?;
        let (cleaned, _) = extract_thinking_blocks(&raw_summary);
        let content = cleaned.trim().to_string();
        if content.is_empty() {
            return Err(AppError::Other("摘要模型返回了空内容，请稍后重试。".into()));
        }

        let now = Utc::now().to_rfc3339();
        let entry = TheaterChronicleEntry {
            id: new_protocol_id("chron"),
            title: format!("第 {start_chapter}–{end_chapter} 幕小结"),
            tier: "small".into(),
            covered_node_ids,
            start_chapter,
            end_chapter,
            content,
            hide_covered_turns: true,
            enabled: true,
            created_at: now.clone(),
        };

        let updated_session = {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            target.chronicles.push(entry.clone());
            target.updated_at = now;
            let cloned = target.clone();
            self.save_single_session(&catalog, session_id)?;
            cloned
        };

        Ok(json!({
            "session": updated_session,
            "entry": entry,
        }))
    }

    /// Consolidate >=2 active `small` chronicles on the active story branch into a single
    /// coherent `grand` arc summary, keeping the union of covered node IDs hidden.
    pub async fn consolidate_chronicles(
        self: &Arc<Self>,
        session_id: &str,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        let (session, small_entries) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let path_nodes = session.path_to_node(session.active_leaf_id.as_deref());
            let node_set: std::collections::HashSet<&str> =
                path_nodes.iter().map(|n| n.id.as_str()).collect();
            let smalls: Vec<TheaterChronicleEntry> = session
                .active_chronicles_for_nodes(&node_set)
                .into_iter()
                .filter(|c| c.tier == "small")
                .cloned()
                .collect();
            (session.clone(), smalls)
        };

        if small_entries.len() < 2 {
            return Err(AppError::Parse(
                "当前分支至少需要 2 条活跃「小总结」才可合并为阶段「大总结」。".into(),
            ));
        }

        let start_chapter = small_entries
            .iter()
            .filter(|c| c.start_chapter > 0)
            .map(|c| c.start_chapter)
            .min()
            .unwrap_or(1);
        let end_chapter = small_entries
            .iter()
            .map(|c| c.end_chapter)
            .max()
            .unwrap_or(start_chapter);

        let mut merged_ids: Vec<String> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for c in &small_entries {
            for nid in &c.covered_node_ids {
                if seen.insert(nid.clone()) {
                    merged_ids.push(nid.clone());
                }
            }
        }
        let small_ids_to_replace: std::collections::HashSet<String> =
            small_entries.iter().map(|c| c.id.clone()).collect();

        let source_text = small_entries
            .iter()
            .map(|c| format!("### {}\n{}", c.title, c.content))
            .collect::<Vec<_>>()
            .join("\n\n");

        let (client, model_name) = Self::resolve_summary_client_and_model(&session, config)?;
        let sys_prompt = "你是互动小说总编纂官。请将下面多段「阶段小总结」通盘合并、去重并梳理成一份结构清晰的「阶段大总结」（控制在 350~600 字）。\n保留所有不可逆的关键剧情节点、人物关系定型、长期道具/契约与未解伏笔，剔除琐碎过渡细节。\n严禁编造，只输出纯中文大总结正文，不要输出客套话或 <think> 标签。";
        let summary_thinking = if matches!(
            client.api_type(),
            crate::infra::loader::config::ProviderApiType::Gemini
                | crate::infra::loader::config::ProviderApiType::VertexAi
        ) {
            None
        } else {
            Some("disabled")
        };
        let raw_summary = client
            .chat_with_thinking(&model_name, sys_prompt, &source_text, summary_thinking)
            .await?;
        let (cleaned, _) = extract_thinking_blocks(&raw_summary);
        let content = cleaned.trim().to_string();
        if content.is_empty() {
            return Err(AppError::Other("大总结模型返回了空内容，请稍后重试。".into()));
        }

        let now = Utc::now().to_rfc3339();
        let grand_entry = TheaterChronicleEntry {
            id: new_protocol_id("grand"),
            title: format!("第 {start_chapter}–{end_chapter} 幕阶段大总结"),
            tier: "grand".into(),
            covered_node_ids: merged_ids,
            start_chapter,
            end_chapter,
            content,
            hide_covered_turns: true,
            enabled: true,
            created_at: now.clone(),
        };

        let updated_session = {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            target
                .chronicles
                .retain(|c| !small_ids_to_replace.contains(&c.id));
            target.chronicles.push(grand_entry.clone());
            target.updated_at = now;
            let cloned = target.clone();
            self.save_single_session(&catalog, session_id)?;
            cloned
        };

        Ok(json!({
            "session": updated_session,
            "entry": grand_entry,
            "replacedCount": small_ids_to_replace.len(),
        }))
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch_async_backdrop(
        self: &Arc<Self>,
        session_id: &str,
        turn_id: &str,
        config: &RuntimeConfig,
        event_bus: &EventBus,
        spec: &crate::service::performance::SceneTransitionSpec,
        forbidden_names: &[&str],
        next_scene_tag: &mut Option<String>,
        next_lighting: &mut Option<String>,
        next_bgm_mood: &mut Option<String>,
        next_bg_path: &mut Option<String>,
        scene_status: &mut Option<String>,
    ) {
        *next_scene_tag = Some(spec.scene_tag.clone());
        if spec.lighting.is_some() {
            *next_lighting = spec.lighting.clone();
        }
        if spec.bgm_mood.is_some() {
            *next_bgm_mood = spec.bgm_mood.clone();
        }

        // Track B: 0 ms instant lighting/weather atmosphere update.
        emit_theater_event(
            event_bus,
            EventKind::StateChanged,
            OperationStatus::Delta,
            json!({
                "domain": "theater",
                "event": "atmosphere_changed",
                "sessionId": session_id,
                "turnId": turn_id,
                "sceneTag": &spec.scene_tag,
                "lighting": &*next_lighting,
                "bgmMood": &*next_bgm_mood,
                "weather": &spec.weather,
            }),
        );

        if !spec.tag_changed && next_bg_path.is_some() {
            return;
        }

        let key = SceneCacheKey::new(
            SceneVisualKind::Background,
            &spec.scene_tag,
            next_lighting.as_deref(),
            Some("anime_vn"),
        );

        // Fast synchronous disk cache check first.
        if let Some(cached) = self.scene_visuals.lookup_cached(&key) {
            let path_str = cached.to_string_lossy().to_string();
            *next_bg_path = Some(path_str.clone());
            *scene_status = Some("CacheHit".into());
            emit_theater_event(
                event_bus,
                EventKind::StateChanged,
                OperationStatus::Delta,
                json!({
                    "domain": "theater",
                    "event": "backdrop_ready",
                    "sessionId": session_id,
                    "turnId": turn_id,
                    "sceneTag": &spec.scene_tag,
                    "lighting": &*next_lighting,
                    "backgroundPath": path_str,
                    "status": "cache_hit",
                }),
            );
            return;
        }

        let (drawing_cfg, is_elaina_card) = {
            let catalog = self.lock_catalog();
            catalog
                .sessions
                .iter()
                .find(|s| s.id == session_id)
                .map(|s| (s.drawing.clone(), s.card_id == BUILTIN_ELAINA_CARD_ID))
                .unwrap_or_else(|| (TheaterDrawingConfig::default(), false))
        };

        if !drawing_cfg.auto_backdrop {
            *scene_status = Some("AutoBackdropDisabled".into());
            return;
        }

        let route_override = match (drawing_cfg.provider.clone(), drawing_cfg.model.clone()) {
            (Some(p), Some(m)) if !p.trim().is_empty() && !m.trim().is_empty() => {
                Some(DrawingRoute {
                    provider: p,
                    model: m,
                })
            }
            _ => None,
        };

        if route_override.is_none() && !config.image_primary.is_enabled() {
            *scene_status = Some("DegradedUnconfigured".into());
            return;
        }

        // Track C: opt-in non-blocking background empty-stage illustration task.
        *scene_status = Some("GeneratingAsync".into());
        let bg_prompt = compile_empty_stage_backdrop_prompt(
            &spec.scene_tag,
            next_lighting.as_deref(),
            Some(&spec.prompt_hint),
            forbidden_names,
        );
        let mgr = Arc::clone(self);
        let cfg = config.clone();
        let bus = event_bus.clone();
        let sid = session_id.to_string();
        let tid = turn_id.to_string();
        let stag = spec.scene_tag.clone();
        let lighting_copy = next_lighting.clone();
        let opts = DrawingOptions {
            size: drawing_cfg.size.clone().or_else(|| Some("1536x1024".into())),
            quality: drawing_cfg.quality.clone(),
        };
        let gen_params = SceneGenerationParams {
            route_override,
            use_elaina_settei: is_elaina_card,
            force_regenerate: false,
            extra_references: Vec::new(),
        };

        tokio::spawn(async move {
            match mgr
                .scene_visuals
                .resolve_or_generate_with_params(&cfg, &key, &bg_prompt, &opts, &gen_params)
                .await
            {
                Ok(res) => {
                    let Some(path) = res.image_path else {
                        return;
                    };
                    let path_str = path.to_string_lossy().to_string();
                    {
                        let mut catalog = mgr.lock_catalog();
                        if let Some(target) = catalog.sessions.iter_mut().find(|s| s.id == sid) {
                            target.current_background_path = Some(path_str.clone());
                            if let Some(turn) = target.turns.iter_mut().find(|t| t.id == tid) {
                                turn.background_path = Some(path_str.clone());
                            }
                            target.updated_at = Utc::now().to_rfc3339();
                        }
                        let _ = mgr.save_single_session(&catalog, &sid);
                    }
                    emit_theater_event(
                        &bus,
                        EventKind::StateChanged,
                        OperationStatus::Delta,
                        json!({
                            "domain": "theater",
                            "event": "backdrop_ready",
                            "sessionId": sid,
                            "turnId": tid,
                            "sceneTag": stag,
                            "lighting": lighting_copy,
                            "backgroundPath": path_str,
                            "status": if res.status == SceneVisualStatus::CacheHit { "cache_hit" } else { "generated" },
                        }),
                    );
                }
                Err(err) => {
                    tracing::warn!("Theater async background generation skipped: {err}");
                }
            }
        });
    }

    async fn resolve_visual_prompt_for_turn(
        &self,
        session: &TheaterSession,
        card: &CharacterCard,
        turn: &TheaterTurn,
        config: &RuntimeConfig,
        allow_llm_distill: bool,
    ) -> (String, bool) {
        let deterministic = build_deterministic_cg_prompt(
            card,
            turn,
            session.current_scene_tag.as_deref(),
            session.current_lighting.as_deref(),
            &session.drawing.style_prefix,
        );
        if !allow_llm_distill {
            return (deterministic, false);
        }

        let cleaned_prose = extract_clean_turn_prose_for_cg(turn);
        if cleaned_prose.is_empty() {
            return (deterministic, false);
        }

        let llm_provider = session
            .provider_override
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&config.reason_primary.provider);
        let llm_model = session
            .model_override
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&config.reason_primary.model);

        let clients = build_clients(config);
        let Some(client) = clients.get(llm_provider) else {
            return (deterministic, false);
        };

        let style_note = if session.drawing.style_prefix.trim().is_empty() {
            "Japanese anime light novel illustration, painterly cinematic lighting, expressive character art, clean composition".to_string()
        } else {
            session.drawing.style_prefix.trim().to_string()
        };
        let char_desc: String = card.description.trim().chars().take(420).collect();
        let prose_excerpt: String = cleaned_prose.chars().take(1600).collect();
        let user_msg = format!(
            "Character: {name}\nAppearance & Bio: {char_desc}\nScene Tag: {scene}\nLighting: {lighting}\nDesired Style: {style_note}\n\nStory Passage:\n{prose_excerpt}\n\nWrite ONE rich, concrete English image-generation prompt (90-180 words) depicting the single most iconic visual moment of this passage. Describe: subject appearance, clothing, posture, facial expression, camera framing, environment details, color palette, and lighting. Keep it strictly visual—no speech bubbles, no UI, no captions, no meta-commentary, no watermarks. Output ONLY the prompt text.",
            name = card.name,
            scene = session.current_scene_tag.as_deref().unwrap_or("unspecified"),
            lighting = session.current_lighting.as_deref().unwrap_or("cinematic"),
        );
        let messages = vec![
            json!({
                "role": "system",
                "content": "You are an expert visual-novel art director who converts narrative passages into crisp, vivid, self-contained image-generation prompts. Output only the raw visual prompt with no preamble or markdown fences."
            }),
            json!({
                "role": "user",
                "content": user_msg
            }),
        ];
        let sampling = crate::domain::stage::SamplingParams {
            max_tokens: Some(360),
            temperature: Some(0.45),
            ..Default::default()
        };
        match client
            .chat_raw_messages_once(llm_model, &messages, Some(&sampling), None)
            .await
        {
            Ok(reply) => {
                let (stripped, _) = extract_thinking_blocks(&reply.content);
                let trimmed = stripped
                    .trim()
                    .trim_matches('`')
                    .trim_matches('"')
                    .trim();
                if trimmed.chars().count() >= 24 {
                    let final_prompt = if !session.drawing.style_prefix.trim().is_empty()
                        && !trimmed
                            .to_ascii_lowercase()
                            .contains(&session.drawing.style_prefix.trim().to_ascii_lowercase())
                    {
                        format!("{}, {trimmed}", session.drawing.style_prefix.trim())
                    } else {
                        trimmed.to_string()
                    };
                    (final_prompt, true)
                } else {
                    (deterministic, false)
                }
            }
            Err(_) => (deterministic, false),
        }
    }

    pub async fn draft_cg_prompt_for_turn(
        &self,
        session_id: &str,
        turn_id: &str,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        let (session, card, turn) = {
            let catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter()
                .find(|s| s.id == session_id)
                .cloned()
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let turn = session
                .turns
                .iter()
                .find(|t| t.id == turn_id)
                .or_else(|| {
                    session
                        .story_nodes
                        .iter()
                        .find(|n| n.id == turn_id || n.stage_turn.id == turn_id)
                        .map(|n| &n.stage_turn)
                })
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater turn not found".into()))?;
            (session, card, turn)
        };

        let (prompt, used_llm) = self
            .resolve_visual_prompt_for_turn(
                &session,
                &card,
                &turn,
                config,
                session.drawing.distill_prompt_with_llm,
            )
            .await;

        let effective_provider = session
            .drawing
            .provider
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                config
                    .image_primary
                    .is_enabled()
                    .then(|| config.image_primary.provider.clone())
            });
        let effective_model = session
            .drawing
            .model
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                config
                    .image_primary
                    .is_enabled()
                    .then(|| config.image_primary.model.clone())
            });
        let effective_api_type = effective_provider
            .as_deref()
            .and_then(|p| config.providers.get(p))
            .map(|cfg| cfg.api_type.as_str().to_string());
        let is_elaina = card.id == BUILTIN_ELAINA_CARD_ID;
        let has_card_ref = is_elaina
            || card.avatar_path.as_deref().is_some_and(|p| Path::new(p).is_file())
            || card
                .expression_sprites
                .values()
                .any(|p| Path::new(p).is_file());

        Ok(json!({
            "prompt": prompt,
            "usedLlm": used_llm,
            "effectiveProvider": effective_provider,
            "effectiveModel": effective_model,
            "effectiveApiType": effective_api_type,
            "hasCardReference": has_card_ref,
            "isElainaCard": is_elaina,
        }))
    }

    pub async fn generate_cg_for_turn(
        &self,
        session_id: &str,
        turn_id: &str,
        config: &RuntimeConfig,
        opts: TheaterGenerateCgOptions,
    ) -> Result<Value> {
        let (session, card, turn) = {
            let catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter()
                .find(|s| s.id == session_id)
                .cloned()
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let turn = session
                .turns
                .iter()
                .find(|t| t.id == turn_id)
                .or_else(|| {
                    session
                        .story_nodes
                        .iter()
                        .find(|n| n.id == turn_id || n.stage_turn.id == turn_id)
                        .map(|n| &n.stage_turn)
                })
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater turn not found".into()))?;
            (session, card, turn)
        };

        let prompt = match opts.prompt.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(custom) => custom.to_string(),
            None => {
                let (drafted, _) = self
                    .resolve_visual_prompt_for_turn(
                        &session,
                        &card,
                        &turn,
                        config,
                        session.drawing.distill_prompt_with_llm,
                    )
                    .await;
                drafted
            }
        };

        let explicit_provider = opts
            .provider
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| session.drawing.provider.as_deref().filter(|s| !s.trim().is_empty()));
        let explicit_model = opts
            .model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| session.drawing.model.as_deref().filter(|s| !s.trim().is_empty()));
        let route_override = match (explicit_provider, explicit_model) {
            (Some(p), Some(m)) => Some(DrawingRoute {
                provider: p.to_string(),
                model: m.to_string(),
            }),
            _ => None,
        };

        let drawing_options = DrawingOptions {
            size: opts
                .size
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or_else(|| session.drawing.size.clone())
                .or_else(|| Some("1536x1024".into())),
            quality: opts
                .quality
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or_else(|| session.drawing.quality.clone()),
        };

        let is_elaina_card = card.id == BUILTIN_ELAINA_CARD_ID;
        let use_card_ref = opts
            .use_card_reference
            .unwrap_or(session.drawing.use_card_reference);
        let extra_references = if !is_elaina_card && use_card_ref {
            let emotion = turn.beats.last().map(|b| b.emotion.as_str());
            load_card_reference_image(&card, emotion).into_iter().collect()
        } else {
            Vec::new()
        };

        let cg_tag = format!(
            "cg_{}_{}",
            turn.id,
            session.current_scene_tag.as_deref().unwrap_or("moment")
        );
        let key = SceneCacheKey::new(
            SceneVisualKind::EventCg,
            &cg_tag,
            session.current_lighting.as_deref(),
            Some("anime_cg"),
        );

        let gen_params = SceneGenerationParams {
            route_override: route_override.clone(),
            use_elaina_settei: is_elaina_card,
            force_regenerate: opts.force || opts.prompt.is_some(),
            extra_references,
        };

        let resolution = self
            .scene_visuals
            .resolve_or_generate_with_params(config, &key, &prompt, &drawing_options, &gen_params)
            .await?;

        if let Some(path) = &resolution.image_path {
            let path_str = path.to_string_lossy().to_string();
            let mut catalog = self.lock_catalog();
            if let Some(session) = catalog.sessions.iter_mut().find(|s| s.id == session_id) {
                if let Some(t) = session.turns.iter_mut().find(|t| t.id == turn_id) {
                    t.cg_path = Some(path_str.clone());
                }
                for node in &mut session.story_nodes {
                    if node.stage_turn.id == turn_id || node.id == turn_id {
                        node.stage_turn.cg_path = Some(path_str.clone());
                    }
                }
                session.updated_at = Utc::now().to_rfc3339();
            }
            self.save_catalog(&catalog)?;
        }

        let used_provider = route_override
            .as_ref()
            .map(|r| r.provider.as_str())
            .or_else(|| config.image_primary.is_enabled().then_some(config.image_primary.provider.as_str()));
        let used_model = route_override
            .as_ref()
            .map(|r| r.model.as_str())
            .or_else(|| config.image_primary.is_enabled().then_some(config.image_primary.model.as_str()));

        Ok(json!({
            "status": match resolution.status {
                SceneVisualStatus::CacheHit => "cache_hit",
                SceneVisualStatus::Generated => "generated",
                SceneVisualStatus::DegradedUnconfigured => "unconfigured",
            },
            "imagePath": resolution.image_path.map(|p| p.to_string_lossy().to_string()),
            "prompt": prompt,
            "provider": used_provider,
            "model": used_model,
            "detail": resolution.detail,
        }))
    }
}

fn extract_clean_turn_prose_for_cg(turn: &TheaterTurn) -> String {
    turn.beats
        .iter()
        .map(|b| {
            let (without_think, _) = extract_thinking_blocks(&b.display_text);
            let without_status = strip_status_blocks_for_prompt(&without_think);
            without_status.trim().to_string()
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn build_deterministic_cg_prompt(
    card: &CharacterCard,
    turn: &TheaterTurn,
    scene_tag: Option<&str>,
    lighting: Option<&str>,
    style_prefix: &str,
) -> String {
    let cleaned_prose = extract_clean_turn_prose_for_cg(turn);
    let prefix = if style_prefix.trim().is_empty() {
        "High-quality Japanese anime light novel illustration, painterly cinematic lighting, no text, no speech bubbles, no UI."
    } else {
        style_prefix.trim()
    };
    let char_bio: String = card.description.trim().chars().take(220).collect();
    let moment_excerpt: String = cleaned_prose.chars().take(480).collect();
    format!(
        "{prefix} Character: {name} ({char_bio}). Scene: {scene}. Lighting: {light}. Moment: {moment_excerpt}",
        name = card.name,
        scene = scene_tag.unwrap_or("story scene"),
        light = lighting.unwrap_or("cinematic"),
    )
}

fn load_card_reference_image(
    card: &CharacterCard,
    emotion: Option<&str>,
) -> Option<ReferenceImageInput> {
    const MAX_REF_BYTES: u64 = 8 * 1024 * 1024;
    let candidate_path = emotion
        .and_then(|emo| card.expression_sprites.get(&emo.to_ascii_lowercase()))
        .or_else(|| card.avatar_path.as_ref())?;
    let path = Path::new(candidate_path);
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_REF_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let (mime_type, ext) = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        ("image/png", "png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        ("image/jpeg", "jpg")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        ("image/webp", "webp")
    } else {
        return None;
    };
    Some(ReferenceImageInput {
        slot_id: "card_portrait".into(),
        file_name: format!("character_ref.{ext}"),
        mime_type,
        bytes,
    })
}

fn emit_theater_event(
    event_bus: &EventBus,
    kind: EventKind,
    status: OperationStatus,
    payload: Value,
) {
    event_bus.emit_object(
        ObjectEvent::new(new_protocol_id("evt"), "runtime.theater", kind)
            .with_status(status)
            .with_payload(payload),
    );
}

fn build_turn_text_windows(turns: &[TheaterTurn], max_turns: usize) -> Vec<String> {
    turns
        .iter()
        .rev()
        .take(max_turns)
        .rev()
        .map(|turn| {
            if let Some(input) = &turn.user_input {
                format!("玩家: {input}")
            } else {
                turn.beats
                    .iter()
                    .map(|b| format!("{}: {}", b.speaker_id, b.display_text))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        })
        .collect()
}

fn forbidden_name_tokens(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let trimmed = name.trim();
    if !trimmed.is_empty() {
        out.push(trimmed.to_string());
    }
    for part in trimmed.split(['(', ')', '（', '）', '·', ' ']) {
        let p = part.trim();
        if p.chars().count() >= 2 && !out.iter().any(|existing| existing == p) {
            out.push(p.to_string());
        }
    }
    out
}

fn take_next_ndjson_object(pending: &mut String) -> Option<String> {
    loop {
        let trimmed_len = pending.len() - pending.trim_start().len();
        if trimmed_len > 0 {
            pending.drain(..trimmed_len);
        }
        if pending.is_empty() {
            return None;
        }
        if pending.starts_with("```") {
            if let Some(nl) = pending.find('\n') {
                pending.drain(..=nl);
                continue;
            }
            return None;
        }
        if !pending.starts_with('{') {
            if let Some(next_brace) = pending.find('{') {
                pending.drain(..next_brace);
                continue;
            }
            pending.clear();
            return None;
        }
        let Ok(Some(len)) = complete_json_object_len(pending) else {
            return None;
        };
        let obj = pending[..len].to_string();
        pending.drain(..len);
        return Some(obj);
    }
}

fn extract_sparks_from_value(val: &Value, sparks: &mut Vec<String>) {
    if let Some(arr) = val.get("actions").and_then(Value::as_array) {
        *sparks = arr
            .iter()
            .filter_map(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .take(3)
            .collect();
    }
}

fn resolve_model_profile(
    catalog: &TheaterCatalog,
    provider: &str,
    model: &str,
) -> Option<TheaterModelProfile> {
    let prov = provider.trim();
    let mod_id = model.trim();
    if mod_id.is_empty() {
        return None;
    }
    if !prov.is_empty() {
        if let Some(found) = catalog.model_profiles.iter().find(|p| {
            !p.provider.trim().is_empty()
                && p.provider.trim().eq_ignore_ascii_case(prov)
                && p.model.trim().eq_ignore_ascii_case(mod_id)
        }) {
            return Some(found.clone());
        }
    }
    catalog
        .model_profiles
        .iter()
        .find(|p| p.provider.trim().is_empty() && p.model.trim().eq_ignore_ascii_case(mod_id))
        .cloned()
}

fn resolve_persona_for_ids(
    catalog: &TheaterCatalog,
    persona_id: Option<&str>,
    user_name_override: Option<&str>,
) -> UserPersona {
    let custom_name = user_name_override.map(str::trim).filter(|s| !s.is_empty());
    let default_persona = catalog
        .default_persona_id
        .as_deref()
        .and_then(|def_id| catalog.personas.iter().find(|p| p.id == def_id))
        .or_else(|| catalog.personas.first())
        .cloned()
        .unwrap_or_else(default_user_persona);

    if persona_id == Some(PERSONA_CARD_NATIVE_ID) {
        return UserPersona {
            id: PERSONA_CARD_NATIVE_ID.into(),
            name: custom_name
                .map(ToOwned::to_owned)
                .unwrap_or(default_persona.name),
            description: String::new(),
            avatar_path: None,
            updated_at: String::new(),
        };
    }

    let mut resolved = persona_id
        .and_then(|pid| catalog.personas.iter().find(|p| p.id == pid))
        .cloned()
        .unwrap_or(default_persona);

    if let Some(name) = custom_name {
        resolved.name = name.to_string();
    }
    resolved
}

fn resolve_effective_persona(
    catalog: &TheaterCatalog,
    session: Option<&TheaterSession>,
) -> UserPersona {
    resolve_persona_for_ids(
        catalog,
        session.and_then(|s| s.persona_id.as_deref()),
        session.and_then(|s| s.user_name_override.as_deref()),
    )
}

fn resolve_effective_preset(
    catalog: &TheaterCatalog,
    session: &TheaterSession,
    card: &CharacterCard,
) -> TheaterPreset {
    if let Some(pid) = session.preset_id.as_deref() {
        if let Some(p) = catalog.presets.iter().find(|p| p.id == pid) {
            return p.clone();
        }
    }
    if card.id == BUILTIN_ELAINA_CARD_ID {
        if let Some(p) = catalog
            .presets
            .iter()
            .find(|p| p.id == BUILTIN_PRESET_DIRECTOR_ID)
        {
            return p.clone();
        }
        return default_director_ndjson_preset();
    }
    if let Some(active_id) = catalog.active_preset_id.as_deref() {
        if let Some(p) = catalog.presets.iter().find(|p| p.id == active_id) {
            return p.clone();
        }
    }
    catalog
        .presets
        .first()
        .cloned()
        .unwrap_or_else(default_direct_narrative_preset)
}

fn normalize_worldbook_link_name(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_ext = trimmed
        .strip_suffix(".json")
        .or_else(|| trimmed.strip_suffix(".JSON"))
        .unwrap_or(trimmed);
    without_ext.trim().to_ascii_lowercase()
}

pub(crate) fn worldbook_matches_card_links(wb: &Worldbook, card: &CharacterCard) -> bool {
    if card.linked_worldbooks.is_empty() {
        return false;
    }
    let wb_norm = normalize_worldbook_link_name(&wb.name);
    if wb_norm.is_empty() {
        return false;
    }
    card.linked_worldbooks
        .iter()
        .any(|link| normalize_worldbook_link_name(link) == wb_norm)
}

pub(crate) fn collect_active_worldbooks(
    catalog: &TheaterCatalog,
    session: &TheaterSession,
    card: Option<&CharacterCard>,
) -> Vec<Worldbook> {
    catalog
        .worldbooks
        .iter()
        .filter(|wb| {
            wb.enabled_globally
                || session.worldbook_ids.iter().any(|id| id == &wb.id)
                || card.is_some_and(|c| worldbook_matches_card_links(wb, c))
        })
        .cloned()
        .collect()
}

fn turns_to_history_pairs(turns: &[TheaterTurn]) -> Vec<HistoryTurnPair> {
    let mut pairs: Vec<HistoryTurnPair> = Vec::new();
    let mut pending_user: Option<String> = None;
    for turn in turns {
        if turn.role == "user" {
            if let Some(prev_u) = pending_user.take() {
                pairs.push(HistoryTurnPair {
                    user_text: Some(prev_u),
                    assistant_text: String::new(),
                });
            }
            pending_user = turn.user_input.clone();
        } else {
            let assistant_text = turn
                .beats
                .iter()
                .map(|b| b.display_text.trim())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n");
            pairs.push(HistoryTurnPair {
                user_text: pending_user.take(),
                assistant_text,
            });
        }
    }
    if let Some(u) = pending_user {
        pairs.push(HistoryTurnPair {
            user_text: Some(u),
            assistant_text: String::new(),
        });
    }
    pairs
}

#[allow(clippy::too_many_arguments)]
async fn build_turn_assembly(
    session: &TheaterSession,
    card: &CharacterCard,
    preset: &TheaterPreset,
    persona: &UserPersona,
    worldbooks: &[Worldbook],
    global_regex: &[RegexScript],
    context_turns: &[TheaterTurn],
    branch_memory_tables: &[TheaterMemoryTable],
    user_text: &str,
    guided_instruction: Option<&str>,
    generation_type: &str,
    config: &RuntimeConfig,
    local_e5: LocalE5Embedder,
    embedding_cache: &LorebookEmbeddingCache,
    history_embedding_cache: &HistoryEmbeddingCache,
    repo: &Arc<dyn MemoryRepo>,
    local_vars: &mut BTreeMap<String, String>,
    global_vars: &mut BTreeMap<String, String>,
    lorebook_state: &mut LorebookTemporalState,
) -> crate::service::performance::AssembledPrompt {
    let companion_facts = if can_read_companion_memory(StageSurface::Theater, session.memory_scope)
    {
        repo.get_all_user_facts()
            .unwrap_or_default()
            .into_iter()
            .take(8)
            .map(|f| format!("{}: {}", f.key, f.value))
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    // Filter hidden/archived turns BEFORE building lorebook scan windows so archived chapters
    // never re-trigger stale worldbook keywords.
    let ordered_stage_ids: Vec<&str> = context_turns
        .iter()
        .filter(|t| t.role == "stage")
        .map(|t| t.id.as_str())
        .collect();
    let active_node_set: std::collections::HashSet<&str> =
        ordered_stage_ids.iter().copied().collect();
    let hidden_node_ids = session.hidden_node_ids_for_stage_order(&ordered_stage_ids);
    let visible_context_turns: Vec<TheaterTurn> =
        if hidden_node_ids.is_empty() && session.hidden_turn_ids.is_empty() {
            context_turns.to_vec()
        } else {
            context_turns
                .iter()
                .filter(|t| {
                    if session.hidden_turn_ids.iter().any(|h| h == &t.id) {
                        return false;
                    }
                    if t.role == "stage" {
                        !hidden_node_ids.contains(t.id.as_str())
                    } else {
                        !t.id
                            .strip_prefix("user_")
                            .is_some_and(|nid| hidden_node_ids.contains(nid))
                    }
                })
                .cloned()
                .collect()
        };

    let turn_texts = build_turn_text_windows(&visible_context_turns, 24);
    let e5_retriever =
        HybridLorebookRetriever::with_local_e5_cached(local_e5.clone(), embedding_cache.clone());
    let kw_retriever = HybridLorebookRetriever::keyword_only();
    let current_branch_turn = ordered_stage_ids.len().saturating_add(1);
    let roll_seed = Utc::now().timestamp_nanos_opt().unwrap_or(0) as u64;
    let preset_scan_depth = preset.lorebook_scan_depth.max(1);

    let mut all_attributed: Vec<AttributedLoreHit> = Vec::new();
    let global_budget = LorebookBudget {
        max_entries: preset.lorebook_max_entries.max(1),
        max_chars: preset.lorebook_max_chars.max(400),
        semantic_threshold: preset.lorebook_semantic_threshold,
        recursive_depth: preset.lorebook_recursive_depth,
    };

    if !card.lorebook.is_empty() {
        let hits = e5_retriever
            .retrieve_with_options(
                &card.lorebook,
                &turn_texts,
                user_text,
                global_budget,
                LorebookMatchOptions {
                    current_turn: current_branch_turn,
                    default_scan_depth: Some(preset_scan_depth),
                    roll_seed,
                },
                Some(lorebook_state),
            )
            .await;
        for hit in hits {
            all_attributed.push(AttributedLoreHit {
                worldbook_name: format!("{} · 内嵌世界书", card.name),
                hit,
            });
        }
    }

    for wb in worldbooks {
        if wb.entries.is_empty() {
            continue;
        }
        let wb_budget = LorebookBudget {
            max_entries: wb.max_entries.min(global_budget.max_entries).max(1),
            max_chars: wb.max_chars.min(global_budget.max_chars).max(400),
            semantic_threshold: global_budget.semantic_threshold,
            recursive_depth: global_budget.recursive_depth,
        };
        let wb_scan_depth = if wb.scan_depth > 0 {
            wb.scan_depth
        } else {
            preset_scan_depth
        };
        let retriever = if wb.use_semantic {
            &e5_retriever
        } else {
            &kw_retriever
        };
        let hits = retriever
            .retrieve_with_options(
                &wb.entries,
                &turn_texts,
                user_text,
                wb_budget,
                LorebookMatchOptions {
                    current_turn: current_branch_turn,
                    default_scan_depth: Some(wb_scan_depth),
                    roll_seed,
                },
                Some(lorebook_state),
            )
            .await;
        for hit in hits {
            all_attributed.push(AttributedLoreHit {
                worldbook_name: wb.name.clone(),
                hit,
            });
        }
    }

    all_attributed.sort_by(|a, b| {
        b.hit
            .constant
            .cmp(&a.hit.constant)
            .then_with(|| b.hit.matched_by_sticky.cmp(&a.hit.matched_by_sticky))
            .then_with(|| b.hit.priority.cmp(&a.hit.priority))
            .then_with(|| b.hit.score.total_cmp(&a.hit.score))
    });
    let const_entry_ceiling = global_budget.max_entries.saturating_mul(4).max(64);
    let const_char_ceiling = global_budget.max_chars.saturating_mul(4).max(32_000);
    let mut final_lore_hits = Vec::new();
    let mut used_const_chars = 0usize;
    let mut dynamic_entries = 0usize;
    let mut dynamic_chars = 0usize;
    for item in all_attributed {
        let len = item.hit.content.chars().count();
        if item.hit.constant {
            if final_lore_hits.len() >= const_entry_ceiling
                || used_const_chars + len > const_char_ceiling
            {
                continue;
            }
            used_const_chars += len;
            final_lore_hits.push(item);
        } else {
            if dynamic_entries >= global_budget.max_entries
                || dynamic_chars + len > global_budget.max_chars
            {
                continue;
            }
            dynamic_entries += 1;
            dynamic_chars += len;
            final_lore_hits.push(item);
        }
    }

    let voice_lang = card
        .voice_binding
        .as_ref()
        .map(|b| b.language.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(config.companion.tts_speech_language.as_str());

    let effective_story_summary = session.compose_branch_summary(&active_node_set);
    let history_pairs = turns_to_history_pairs(&visible_context_turns);

    // Branch-isolated Historical Chat RAG over archived/hidden & older out-of-recent-window turns.
    let recalled_memories = if session.compaction.history_rag_enabled {
        let recent_visible_ids: std::collections::HashSet<&str> = visible_context_turns
            .iter()
            .filter(|t| t.role == "stage")
            .rev()
            .take(6)
            .map(|t| t.id.as_str())
            .collect();
        let mut rag_candidates: Vec<HistoryRagCandidate> = Vec::new();
        let mut pending_user_text: Option<String> = None;
        let mut chapter_counter = 0usize;
        for turn in context_turns {
            if turn.role == "user" {
                pending_user_text = turn.user_input.clone();
                continue;
            }
            chapter_counter += 1;
            let u_text = pending_user_text.take().unwrap_or_default();
            if recent_visible_ids.contains(turn.id.as_str()) {
                continue;
            }
            let a_text = turn
                .beats
                .iter()
                .map(|b| strip_status_blocks_for_prompt(b.display_text.trim()))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            if u_text.trim().is_empty() && a_text.trim().is_empty() {
                continue;
            }
            rag_candidates.push(HistoryRagCandidate {
                node_id: turn.id.clone(),
                chapter_index: chapter_counter,
                user_text: u_text,
                assistant_text: a_text,
            });
        }
        if rag_candidates.is_empty() {
            Vec::new()
        } else {
            let rag_query = if user_text.chars().count() < 12 {
                let prev_a = history_pairs
                    .last()
                    .map(|p| p.assistant_text.as_str())
                    .unwrap_or("");
                format!("{user_text}\n{}", prev_a.chars().take(240).collect::<String>())
            } else {
                user_text.to_string()
            };
            let history_retriever = HybridHistoryRetriever::with_local_e5_cached(
                local_e5,
                history_embedding_cache.clone(),
            );
            history_retriever
                .recall(&rag_candidates, &rag_query, HistoryRagBudget::default())
                .await
        }
    } else {
        Vec::new()
    };
    let last_user_message = history_pairs
        .iter()
        .rev()
        .find_map(|p| p.user_text.as_deref())
        .unwrap_or("");
    let last_char_message = history_pairs
        .iter()
        .rev()
        .map(|p| p.assistant_text.as_str())
        .find(|s| !s.trim().is_empty())
        .unwrap_or("");

    let scene_tag = session
        .current_scene_tag
        .as_deref()
        .unwrap_or("opening_scene");
    let lighting = session.current_lighting.as_deref().unwrap_or("warm_dusk");
    let bgm_mood = session
        .current_bgm_mood
        .as_deref()
        .unwrap_or("gentle_ambient");
    let weather = infer_weather_from_context(Some(scene_tag), Some(lighting), Some(bgm_mood), "");
    let stage_state_note = format!(
        "# 当前舞台状态\n- sceneTag: {scene_tag}\n- lighting: {lighting}\n- bgmMood: {bgm_mood}\n- weather: {weather}"
    );

    let mut merged_regex = Vec::new();
    merged_regex.extend(global_regex.iter().cloned());
    merged_regex.extend(preset.regex_scripts.iter().cloned());
    merged_regex.extend(card.regex_scripts.iter().cloned());

    let active_stat_data = resolve_branch_stat_data(context_turns, card);
    let mut all_lorebook_entries: Vec<LorebookEntry> = Vec::new();
    all_lorebook_entries.extend(card.lorebook.iter().cloned());
    for wb in worldbooks {
        all_lorebook_entries.extend(wb.entries.iter().cloned());
    }

    let cbs_ctx = CbsContext {
        char_name: &card.name,
        user_name: &persona.name,
        session_id: &session.id,
        turn_index: context_turns.len(),
    };
    let mut cbs_state = CbsRuntimeState {
        local_vars,
        global_vars,
        last_user_message,
        last_char_message,
        stat_data: active_stat_data.as_ref(),
        generation_type,
        model_name: session
            .model_override
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&config.reason_primary.model),
    };

    assemble_theater_prompt(
        PromptAssemblyInput {
            preset,
            card,
            history: &history_pairs,
            current_user_text: user_text,
            lore_hits: &final_lore_hits,
            companion_facts: &companion_facts,
            stage_state_note: &stage_state_note,
            voice_lang,
            regex_scripts: &merged_regex,
            user_persona_name: &persona.name,
            user_persona_description: &persona.description,
            story_summary: &effective_story_summary,
            author_note: &session.author_note,
            author_note_depth: session.author_note_depth,
            author_note_role: session.author_note_role,
            prune_old_status_blocks: session.compaction.prune_old_status_blocks,
            keep_recent_status_turns: session.compaction.keep_recent_status_turns,
            hidden_archived_turns: hidden_node_ids.len(),
            stat_data: active_stat_data.as_ref(),
            all_lorebook_entries: &all_lorebook_entries,
            guided_instruction,
            memory_tables: branch_memory_tables,
            memory_table_enabled: session.memory_table_enabled,
            memory_table_auto_extract: session.memory_table_enabled
                && session.effective_memory_table_mode() == TheaterMemoryTableUpdateMode::Inline,
            recalled_memories: &recalled_memories,
        },
        &cbs_ctx,
        &mut cbs_state,
    )
}

fn resolve_branch_stat_data(context_turns: &[TheaterTurn], card: &CharacterCard) -> Option<Value> {
    if let Some(latest) = context_turns
        .iter()
        .rev()
        .find_map(|t| t.stat_data.clone())
    {
        return Some(latest);
    }
    extract_init_stat_data(&card.lorebook)
}

fn apply_mvu_update_if_present(
    raw: &str,
    base_stat_data: Option<&Value>,
) -> (String, Option<Value>, usize) {
    let lower = raw.to_ascii_lowercase();
    let has_mvu_block = lower.contains("<updatevariable") || lower.contains("<jsonpatch");
    if !has_mvu_block {
        return (
            strip_mvu_tags_for_display_and_history(raw),
            base_stat_data.cloned(),
            0,
        );
    }
    let base_val = base_stat_data
        .cloned()
        .unwrap_or_else(|| Value::Object(serde_json::Map::new()));
    let res = extract_and_apply_mvu_updates(raw, &base_val);
    let has_data = res
        .updated_stat_data
        .as_object()
        .map(|m| !m.is_empty())
        .unwrap_or(false);
    let next_val = if has_data {
        Some(res.updated_stat_data)
    } else {
        base_stat_data.cloned()
    };
    (res.cleaned_prose, next_val, res.applied_ops)
}

fn is_auto_session_title(title: &str, card_name: &str) -> bool {
    let trimmed = title.trim();
    trimmed == format!("{card_name} · 冒险谭新篇")
        || trimmed.starts_with(&format!("{card_name} · 开场白 "))
}

fn infer_session_greeting_index(
    session: &TheaterSession,
    card: Option<&CharacterCard>,
) -> Option<usize> {
    if session.greeting_index.is_some() {
        return session.greeting_index;
    }
    let card = card?;
    if !card.alternate_greetings.iter().any(|g| !g.trim().is_empty()) {
        return None;
    }
    let opening_turn = session.turns.iter().find(|t| t.role == "stage")?;
    let opening_text = opening_turn
        .raw_output
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| opening_turn.beats.first().map(|b| b.display_text.as_str()))
        .unwrap_or("");
    let norm_opening = normalize_greeting_fingerprint(opening_text);
    if norm_opening.is_empty() {
        return Some(0);
    }

    let mut candidates: Vec<(usize, &str)> = Vec::new();
    candidates.push((0, card.first_mes.as_str()));
    for (idx, alt) in card.alternate_greetings.iter().enumerate() {
        if !alt.trim().is_empty() {
            candidates.push((idx + 1, alt.as_str()));
        }
    }

    let mut best: Option<(usize, usize)> = None;
    for (idx, raw) in candidates {
        let anchors: Vec<String> = raw
            .split("{{")
            .map(|part| {
                let after = part.split_once("}}").map(|(_, rest)| rest).unwrap_or(part);
                normalize_greeting_fingerprint(after)
            })
            .filter(|s| s.chars().count() >= 6)
            .collect();
        let score: usize = anchors
            .iter()
            .take(4)
            .map(|a| {
                let probe: String = a.chars().take(24).collect();
                if norm_opening.contains(&probe) {
                    probe.chars().count()
                } else {
                    0
                }
            })
            .sum();
        if score > 0 && best.map(|(_, bs)| score > bs).unwrap_or(true) {
            best = Some((idx, score));
        }
    }
    best.map(|(idx, _)| idx)
}

fn normalize_greeting_fingerprint(raw: &str) -> String {
    let mut out = String::with_capacity(256);
    let mut in_tag = false;
    for ch in raw.chars() {
        if ch == '<' {
            in_tag = true;
            continue;
        }
        if ch == '>' {
            in_tag = false;
            continue;
        }
        if in_tag || ch.is_whitespace() {
            continue;
        }
        out.push(ch);
        if out.chars().count() >= 320 {
            break;
        }
    }
    out
}

fn extract_session_opening_preview(session: &TheaterSession) -> Option<String> {
    let opening_turn = session.turns.iter().find(|t| t.role == "stage")?;
    let raw = opening_turn.beats.first()?.display_text.as_str();
    let (no_think, _) = extract_thinking_blocks(raw);
    let cleaned = strip_status_blocks_for_prompt(&no_think);
    let mut plain = String::with_capacity(64);
    let mut in_tag = false;
    let mut prev_ws = false;
    for ch in cleaned.chars() {
        if ch == '<' {
            in_tag = true;
            continue;
        }
        if ch == '>' {
            in_tag = false;
            continue;
        }
        if in_tag || matches!(ch, '*' | '`' | '#' | '~' | '_') {
            continue;
        }
        if ch.is_whitespace() {
            if !plain.is_empty() && !prev_ws {
                plain.push(' ');
                prev_ws = true;
            }
            continue;
        }
        prev_ws = false;
        plain.push(ch);
        if plain.chars().count() >= 30 {
            plain.push('…');
            break;
        }
    }
    let trimmed = plain.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn deep_merge_json(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(base_map), Value::Object(patch_map)) => {
            for (k, v) in patch_map {
                if let Some(existing) = base_map.get_mut(&k) {
                    deep_merge_json(existing, v);
                } else {
                    base_map.insert(k, v);
                }
            }
        }
        (slot, other) => {
            *slot = other;
        }
    }
}

fn parse_theater_output(
    raw: &str,
    default_speaker: &str,
    voice_lang: &str,
) -> (Vec<StageBeat>, Vec<String>) {
    let mut sparks: Vec<String> = Vec::new();
    let mut beat_lines = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("```") {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            if val.get("type").and_then(Value::as_str) == Some("sparks") {
                if let Some(arr) = val.get("actions").and_then(Value::as_array) {
                    sparks = arr
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .take(3)
                        .collect();
                }
                continue;
            }
            if val.get("type").and_then(Value::as_str) == Some("stage_beat") {
                beat_lines.push(trimmed.to_string());
            }
        }
    }

    if !beat_lines.is_empty() {
        let mut parser =
            StageBeatStreamParser::new(StageSurface::Theater, default_speaker, 8, voice_lang);
        let joined = beat_lines.join("\n");
        if parser.push(&joined).is_ok() {
            if let Ok(out) = parser.finish() {
                if !out.beats.is_empty() {
                    return (out.beats, default_sparks(sparks));
                }
            }
        }
    }

    // Graceful fallback if the provider returned plain prose instead of strict NDJSON.
    let fallback_text = raw
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let fallback_text = if fallback_text.is_empty() {
        "……空气安静了一瞬。".to_string()
    } else {
        fallback_text.chars().take(1000).collect()
    };
    let beat = StageBeat {
        schema_id: STAGE_BEAT_SCHEMA_ID.into(),
        sequence: 1,
        surface: StageSurface::Theater,
        speaker_id: default_speaker.to_string(),
        display_text: fallback_text,
        speech_text: String::new(),
        speech_language: voice_lang.to_string(),
        emotion: "calm".into(),
        motion: "none".into(),
        posture: None,
        pause_after_ms: 280,
        presence_level: PresenceLevel::L3Dialogue,
        camera: Some(crate::domain::stage::CameraCue::FocusSpeaker),
        scene_directive: None,
        final_beat: true,
    };
    (vec![beat], default_sparks(sparks))
}

fn default_sparks(sparks: Vec<String>) -> Vec<String> {
    if !sparks.is_empty() {
        return sparks;
    }
    vec![
        "继续追问细节".into(),
        "轻轻回应她的情绪".into(),
        "推进到下一个场景".into(),
    ]
}

/// Stitch an existing truncated page and a continuation delta together seamlessly,
/// deduplicating short leading overlap if the model repeated the last few characters.
fn merge_continued_prose(existing: &str, addition: &str) -> String {
    let base = existing.trim_end();
    let add = addition.trim_start_matches(['\r', '\n']);
    if base.is_empty() {
        return add.to_string();
    }
    if add.is_empty() {
        return base.to_string();
    }

    // Check up to 48 trailing chars of `base` for exact prefix overlap with `add`.
    // Use >= 2 chars when the overlap contains non-ASCII (e.g. CJK) and >= 4 for pure ASCII.
    let base_chars: Vec<char> = base.chars().collect();
    let add_chars: Vec<char> = add.chars().collect();
    let max_overlap = base_chars.len().min(add_chars.len()).min(48);
    let mut overlap = 0usize;
    for len in (2..=max_overlap).rev() {
        let slice = &add_chars[..len];
        let min_len = if slice.iter().any(|c| !c.is_ascii()) { 2 } else { 4 };
        if len < min_len {
            continue;
        }
        if base_chars[base_chars.len() - len..] == *slice {
            overlap = len;
            break;
        }
    }
    let tail: String = add_chars[overlap..].iter().collect();
    if tail.is_empty() {
        return base.to_string();
    }
    // Preserve direct mid-sentence continuation without forcing a newline break unless
    // the new chunk itself starts a new paragraph or status/tag block.
    let starts_block = tail.starts_with("[STATUS]")
        || tail.starts_with("<status>")
        || tail.starts_with("<stage")
        || tail.starts_with("<sparks");
    if starts_block && !base.ends_with('\n') {
        format!("{base}\n\n{tail}")
    } else {
        format!("{base}{tail}")
    }
}

fn merge_turn_metrics(
    prev: Option<&TheaterTurnMetrics>,
    delta: TheaterTurnMetrics,
) -> TheaterTurnMetrics {
    let Some(p) = prev else {
        return delta;
    };
    let completion_tokens = p.completion_tokens.saturating_add(delta.completion_tokens);
    let total_tokens = delta.prompt_tokens.saturating_add(completion_tokens);
    let estimated_cost_usd = match (p.estimated_cost_usd, delta.estimated_cost_usd) {
        (Some(a), Some(b)) => Some(((a + b) * 1_000_000.0).round() / 1_000_000.0),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    TheaterTurnMetrics {
        prompt_tokens: delta.prompt_tokens,
        completion_tokens,
        total_tokens,
        cached_tokens: delta.cached_tokens,
        cache_hit_ratio: delta.cache_hit_ratio,
        ttft_ms: delta.ttft_ms,
        total_ms: p.total_ms.saturating_add(delta.total_ms),
        tps: delta.tps,
        estimated_cost_usd,
        usage_estimated: p.usage_estimated && delta.usage_estimated,
        provider: delta.provider,
        model: delta.model,
    }
}

impl super::AppRuntime {
    pub(in crate::runtime) fn dispatch_theater_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        match scope {
            "theater_state" => Some(self.theater.snapshot()),
            "theater_session" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if session_id.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_session requires non-empty 'session_id'".into(),
                    )));
                }
                Some(
                    self.theater
                        .get_session(session_id)
                        .and_then(|s| serde_json::to_value(s).map_err(AppError::from)),
                )
            }
            _ => None,
        }
    }

    pub(in crate::runtime) async fn dispatch_theater_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        match action {
            "theater_import_card" => {
                let b64 = command
                    .payload
                    .get("content_base64")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if b64.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_import_card requires 'content_base64'".into(),
                    )));
                }
                let decoded = match base64::engine::general_purpose::STANDARD.decode(b64) {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        return Some(Err(AppError::Parse(format!(
                            "Invalid base64 card payload: {e}"
                        ))))
                    }
                };
                Some(
                    self.theater
                        .import_card_bytes(&decoded)
                        .and_then(|card| serde_json::to_value(card).map_err(AppError::from)),
                )
            }
            "theater_delete_card" => {
                let card_id = command
                    .payload
                    .get("card_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_card(card_id)
                        .map(|deleted| json!({ "deleted": deleted })),
                )
            }
            "theater_create_session" => {
                let card_id = command
                    .payload
                    .get("card_id")
                    .and_then(Value::as_str)
                    .unwrap_or(BUILTIN_ELAINA_CARD_ID);
                let title = command.payload.get("title").and_then(Value::as_str);
                let greeting_index = command
                    .payload
                    .get("greeting_index")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize);
                Some(
                    self.theater
                        .create_session(card_id, title, greeting_index)
                        .and_then(|session| serde_json::to_value(session).map_err(AppError::from)),
                )
            }
            "theater_update_card_voice" => {
                let card_id = command
                    .payload
                    .get("card_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let voice_binding = command
                    .payload
                    .get("voice_binding")
                    .filter(|v| !v.is_null())
                    .map(|v| serde_json::from_value::<VoiceBinding>(v.clone()))
                    .transpose()
                    .map_err(|e| AppError::Parse(format!("Invalid voice_binding payload: {e}")));
                match voice_binding {
                    Ok(binding) => Some(
                        self.theater
                            .update_card_voice_binding(card_id, binding)
                            .and_then(|card| serde_json::to_value(card).map_err(AppError::from)),
                    ),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_set_card_render_mode" => {
                let card_id = command
                    .payload
                    .get("card_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let parsed_mode = command
                    .payload
                    .get("render_mode")
                    .cloned()
                    .ok_or_else(|| AppError::Parse("Missing render_mode payload".into()))
                    .and_then(|v| {
                        serde_json::from_value::<TheaterRenderMode>(v)
                            .map_err(|e| AppError::Parse(format!("Invalid render_mode payload: {e}")))
                    });
                match parsed_mode {
                    Ok(mode) => Some(self.theater.set_card_render_mode(card_id, mode).map(
                        |prefs| {
                            json!({
                                "cardId": card_id,
                                "renderMode": mode,
                                "cardRenderModePrefs": prefs,
                            })
                        },
                    )),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_audio_lease" => {
                let mode = command
                    .payload
                    .get("mode")
                    .and_then(Value::as_str)
                    .unwrap_or("acquire");
                if mode == "release" {
                    let token = command
                        .payload
                        .get("token")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    let released = self.theater.release_audio_lease(token);
                    Some(Ok(json!({ "released": released, "activeSurface": self.theater.audio_lease.active_surface() })))
                } else {
                    let token = self.theater.acquire_audio_lease();
                    Some(Ok(json!({ "token": token, "activeSurface": self.theater.audio_lease.active_surface() })))
                }
            }
            "theater_delete_session" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_session(session_id)
                        .map(|deleted| json!({ "deleted": deleted })),
                )
            }
            "theater_update_settings" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let memory_scope = command
                    .payload
                    .get("memory_scope")
                    .and_then(|v| serde_json::from_value::<MemoryScope>(v.clone()).ok());
                let flowback_opt_in = command
                    .payload
                    .get("flowback_opt_in")
                    .and_then(Value::as_bool);
                let preset_id = command
                    .payload
                    .get("preset_id")
                    .map(|v| v.as_str().map(ToOwned::to_owned));
                let worldbook_ids = command
                    .payload
                    .get("worldbook_ids")
                    .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok());
                let provider_override = command
                    .payload
                    .get("provider_override")
                    .map(|v| v.as_str().map(ToOwned::to_owned));
                let model_override = command
                    .payload
                    .get("model_override")
                    .map(|v| v.as_str().map(ToOwned::to_owned));
                let persona_id = command
                    .payload
                    .get("persona_id")
                    .map(|v| v.as_str().map(ToOwned::to_owned));
                let user_name_override = command
                    .payload
                    .get("user_name_override")
                    .map(|v| v.as_str().map(ToOwned::to_owned));
                let author_note = command
                    .payload
                    .get("author_note")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let author_note_depth = command
                    .payload
                    .get("author_note_depth")
                    .and_then(Value::as_u64)
                    .map(|d| d as usize);
                let author_note_role = command
                    .payload
                    .get("author_note_role")
                    .and_then(|v| serde_json::from_value::<PromptRole>(v.clone()).ok());
                let story_summary = command
                    .payload
                    .get("story_summary")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let compaction = command
                    .payload
                    .get("compaction")
                    .and_then(|v| serde_json::from_value::<TheaterCompactionSettings>(v.clone()).ok());
                let stream_output = command
                    .payload
                    .get("stream_output")
                    .and_then(Value::as_bool);
                let drawing = command
                    .payload
                    .get("drawing")
                    .and_then(|v| serde_json::from_value::<TheaterDrawingConfig>(v.clone()).ok());
                let title = command
                    .payload
                    .get("title")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned);
                let has_narrative_meta = persona_id.is_some()
                    || user_name_override.is_some()
                    || author_note.is_some()
                    || author_note_depth.is_some()
                    || author_note_role.is_some()
                    || story_summary.is_some();
                let res = self
                    .theater
                    .update_session_settings(
                        session_id,
                        memory_scope,
                        flowback_opt_in,
                        preset_id,
                        worldbook_ids,
                        provider_override,
                        model_override,
                    )
                    .and_then(|session| {
                        if let Some(new_title) = title {
                            self.theater.rename_session(session_id, &new_title)
                        } else {
                            Ok(session)
                        }
                    })
                    .and_then(|session| {
                        if has_narrative_meta {
                            self.theater.update_session_narrative_meta(
                                session_id,
                                persona_id,
                                user_name_override,
                                author_note,
                                author_note_depth,
                                author_note_role,
                                story_summary,
                            )
                        } else {
                            Ok(session)
                        }
                    })
                    .and_then(|session| {
                        if let Some(comp) = compaction {
                            self.theater.update_session_compaction(session_id, comp)
                        } else {
                            Ok(session)
                        }
                    })
                    .and_then(|session| {
                        if let Some(so) = stream_output {
                            self.theater.update_session_stream_output(session_id, so)
                        } else {
                            Ok(session)
                        }
                    })
                    .and_then(|session| {
                        if let Some(dr) = drawing {
                            self.theater.update_session_drawing(session_id, dr)
                        } else {
                            Ok(session)
                        }
                    })
                    .and_then(|session| serde_json::to_value(session).map_err(AppError::from));
                Some(res)
            }
            "theater_save_persona" => {
                let raw = command.payload.get("persona").cloned().unwrap_or(Value::Null);
                Some(
                    serde_json::from_value::<UserPersona>(raw)
                        .map_err(|e| AppError::Parse(format!("无效的玩家人设格式: {e}")))
                        .and_then(|persona| self.theater.save_persona(persona))
                        .and_then(|saved| serde_json::to_value(saved).map_err(AppError::from)),
                )
            }
            "theater_delete_persona" => {
                let persona_id = command
                    .payload
                    .get("persona_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_persona(persona_id)
                        .map(|deleted| json!({ "deleted": deleted })),
                )
            }
            "theater_set_default_persona" => {
                let persona_id = command
                    .payload
                    .get("persona_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .set_default_persona(persona_id)
                        .map(|id| json!({ "defaultPersonaId": id })),
                )
            }
            "theater_summarize_session" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let config = self.current_runtime_config();
                Some(self.theater.summarize_session(session_id, &config).await)
            }
            "theater_archive_batch" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let batch_size = command
                    .payload
                    .get("batch_size")
                    .and_then(Value::as_u64)
                    .map(|v| v as usize);
                let keep_recent = command
                    .payload
                    .get("keep_recent")
                    .and_then(Value::as_u64)
                    .map(|v| v as usize);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .archive_batch(session_id, batch_size, keep_recent, &config)
                        .await,
                )
            }
            "theater_consolidate_chronicles" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .consolidate_chronicles(session_id, &config)
                        .await,
                )
            }
            "theater_update_chronicle" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let chronicle_id = command
                    .payload
                    .get("chronicle_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let title = command
                    .payload
                    .get("title")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let content = command
                    .payload
                    .get("content")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let hide_covered_turns = command
                    .payload
                    .get("hide_covered_turns")
                    .and_then(Value::as_bool);
                let enabled = command.payload.get("enabled").and_then(Value::as_bool);
                Some(
                    self.theater
                        .update_chronicle(
                            session_id,
                            chronicle_id,
                            title,
                            content,
                            hide_covered_turns,
                            enabled,
                        )
                        .and_then(|s| serde_json::to_value(s).map_err(AppError::from)),
                )
            }
            "theater_delete_chronicle" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let chronicle_id = command
                    .payload
                    .get("chronicle_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_chronicle(session_id, chronicle_id)
                        .and_then(|s| serde_json::to_value(s).map_err(AppError::from)),
                )
            }
            "theater_promote_chronicle_to_worldbook" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let chronicle_id = command
                    .payload
                    .get("chronicle_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let entry_name = command
                    .payload
                    .get("entry_name")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let keys = command
                    .payload
                    .get("keys")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToOwned::to_owned)
                            .collect::<Vec<_>>()
                    });
                Some(self.theater.promote_chronicle_to_worldbook(
                    session_id,
                    chronicle_id,
                    entry_name,
                    keys,
                ))
            }
            "theater_save_preset" => {
                let Some(val) = command.payload.get("preset") else {
                    return Some(Err(AppError::Parse("theater_save_preset requires 'preset'".into())));
                };
                match serde_json::from_value::<TheaterPreset>(val.clone()) {
                    Ok(preset) => Some(
                        self.theater
                            .save_preset(preset)
                            .and_then(|p| serde_json::to_value(p).map_err(AppError::from)),
                    ),
                    Err(e) => Some(Err(AppError::Parse(format!("Invalid preset payload: {e}")))),
                }
            }
            "theater_delete_preset" => {
                let preset_id = command
                    .payload
                    .get("preset_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_preset(preset_id)
                        .map(|deleted| json!({ "deleted": deleted })),
                )
            }
            "theater_set_active_preset" => {
                let preset_id = command
                    .payload
                    .get("preset_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .set_active_preset(preset_id)
                        .map(|id| json!({ "activePresetId": id })),
                )
            }
            "theater_import_preset" => {
                let raw_json = command
                    .payload
                    .get("content_json")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let fallback_name = command.payload.get("name").and_then(Value::as_str);
                Some(
                    self.theater
                        .import_preset_json(raw_json, fallback_name)
                        .and_then(|p| serde_json::to_value(p).map_err(AppError::from)),
                )
            }
            "theater_save_worldbook" => {
                let Some(val) = command.payload.get("worldbook") else {
                    return Some(Err(AppError::Parse(
                        "theater_save_worldbook requires 'worldbook'".into(),
                    )));
                };
                match serde_json::from_value::<Worldbook>(val.clone()) {
                    Ok(wb) => Some(
                        self.theater
                            .save_worldbook(wb)
                            .and_then(|w| serde_json::to_value(w).map_err(AppError::from)),
                    ),
                    Err(e) => Some(Err(AppError::Parse(format!(
                        "Invalid worldbook payload: {e}"
                    )))),
                }
            }
            "theater_delete_worldbook" => {
                let wb_id = command
                    .payload
                    .get("worldbook_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_worldbook(wb_id)
                        .map(|deleted| json!({ "deleted": deleted })),
                )
            }
            "theater_import_worldbook" => {
                let raw_json = command
                    .payload
                    .get("content_json")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let fallback_name = command.payload.get("name").and_then(Value::as_str);
                Some(
                    self.theater
                        .import_worldbook_json(raw_json, fallback_name)
                        .and_then(|w| serde_json::to_value(w).map_err(AppError::from)),
                )
            }
            "theater_export_worldbook" => {
                let wb_id = command
                    .payload
                    .get("worldbook_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .export_worldbook_json(wb_id)
                        .map(|content_json| json!({ "contentJson": content_json })),
                )
            }
            "theater_test_worldbook" => {
                let wb_id = command
                    .payload
                    .get("worldbook_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let sample_text = command
                    .payload
                    .get("sample_text")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .test_worldbook(wb_id, sample_text)
                        .and_then(|hits| serde_json::to_value(hits).map_err(AppError::from)),
                )
            }
            "theater_update_card_lorebook" => {
                let card_id = command
                    .payload
                    .get("card_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let entries = command
                    .payload
                    .get("entries")
                    .and_then(|v| serde_json::from_value::<Vec<LorebookEntry>>(v.clone()).ok())
                    .unwrap_or_default();
                Some(
                    self.theater
                        .update_card_lorebook(card_id, entries)
                        .and_then(|card| serde_json::to_value(card).map_err(AppError::from)),
                )
            }
            "theater_update_card_regex" => {
                let card_id = command
                    .payload
                    .get("card_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let scripts = command
                    .payload
                    .get("scripts")
                    .and_then(|v| serde_json::from_value::<Vec<RegexScript>>(v.clone()).ok())
                    .unwrap_or_default();
                Some(
                    self.theater
                        .update_card_regex_scripts(card_id, scripts)
                        .and_then(|card| serde_json::to_value(card).map_err(AppError::from)),
                )
            }
            "theater_save_regex_script" => {
                let Some(val) = command.payload.get("script") else {
                    return Some(Err(AppError::Parse(
                        "theater_save_regex_script requires 'script'".into(),
                    )));
                };
                match serde_json::from_value::<RegexScript>(val.clone()) {
                    Ok(script) => Some(
                        self.theater
                            .save_regex_script(script)
                            .and_then(|s| serde_json::to_value(s).map_err(AppError::from)),
                    ),
                    Err(e) => Some(Err(AppError::Parse(format!(
                        "Invalid regex script payload: {e}"
                    )))),
                }
            }
            "theater_delete_regex_script" => {
                let script_id = command
                    .payload
                    .get("script_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_regex_script(script_id)
                        .map(|deleted| json!({ "deleted": deleted })),
                )
            }
            "theater_preview_prompt" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let sample_text = command
                    .payload
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .preview_prompt(
                            session_id,
                            sample_text,
                            &config,
                            self.local_embedder.clone(),
                            &self.repo,
                        )
                        .await
                        .and_then(|trace| serde_json::to_value(trace).map_err(AppError::from)),
                )
            }
            "theater_rewind" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let Some(keep_turns) = command.payload.get("keep_turns").and_then(Value::as_u64)
                else {
                    return Some(Err(AppError::Parse(
                        "theater_rewind requires integer 'keep_turns'".into(),
                    )));
                };
                Some(
                    self.theater
                        .rewind_to_turn(session_id, keep_turns as usize)
                        .and_then(|session| serde_json::to_value(session).map_err(AppError::from)),
                )
            }
            "theater_send_turn" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let text = command
                    .payload
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let explicit_parent = command
                    .payload
                    .get("parent_node_id")
                    .map(|v| v.as_str());
                let guided_instruction = command
                    .payload
                    .get("guided_instruction")
                    .and_then(Value::as_str);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .send_turn_with_parent(
                            session_id,
                            text,
                            explicit_parent,
                            guided_instruction,
                            &config,
                            self.local_embedder.clone(),
                            &self.repo,
                            &self.event_bus,
                        )
                        .await,
                )
            }
            "theater_impersonate" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let hint = command.payload.get("hint").and_then(Value::as_str);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .impersonate_reply(
                            session_id,
                            hint,
                            &config,
                            self.local_embedder.clone(),
                            &self.repo,
                        )
                        .await,
                )
            }
            "theater_update_memory_tables" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let tables = command
                    .payload
                    .get("tables")
                    .and_then(|v| serde_json::from_value::<Vec<TheaterMemoryTable>>(v.clone()).ok());
                let enabled = command.payload.get("enabled").and_then(Value::as_bool);
                let auto_extract = command.payload.get("auto_extract").and_then(Value::as_bool);
                let update_mode = command
                    .payload
                    .get("update_mode")
                    .and_then(|v| serde_json::from_value::<TheaterMemoryTableUpdateMode>(v.clone()).ok());
                let init_default = command
                    .payload
                    .get("init_default")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                Some(
                    self.theater
                        .update_memory_tables(
                            session_id,
                            tables,
                            enabled,
                            auto_extract,
                            update_mode,
                            init_default,
                        )
                        .and_then(|s| serde_json::to_value(s).map_err(AppError::from)),
                )
            }
            "theater_refresh_memory_tables" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let config = self.current_runtime_config();
                Some(self.theater.refresh_memory_tables(session_id, &config).await)
            }
            "theater_save_subscription" => {
                let parsed = command
                    .payload
                    .get("subscription")
                    .cloned()
                    .ok_or_else(|| AppError::Parse("Missing subscription payload".into()))
                    .and_then(|v| {
                        serde_json::from_value::<TheaterAssetSubscription>(v)
                            .map_err(|e| AppError::Parse(format!("Invalid subscription: {e}")))
                    });
                Some(parsed.and_then(|sub| {
                    self.theater
                        .save_subscription(sub)
                        .and_then(|saved| serde_json::to_value(saved).map_err(AppError::from))
                }))
            }
            "theater_delete_subscription" => {
                let sub_id = command
                    .payload
                    .get("subscription_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_subscription(sub_id)
                        .map(|deleted| json!({ "deleted": deleted })),
                )
            }
            "theater_check_subscription" => {
                let sub_id = command
                    .payload
                    .get("subscription_id")
                    .and_then(Value::as_str);
                Some(
                    self.theater
                        .check_subscriptions(sub_id)
                        .await
                        .and_then(|list| serde_json::to_value(list).map_err(AppError::from)),
                )
            }
            "theater_apply_subscription" => {
                let sub_id = command
                    .payload
                    .get("subscription_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let selected_kinds = command
                    .payload
                    .get("selected_kinds")
                    .and_then(|v| serde_json::from_value::<Vec<AssetKind>>(v.clone()).ok());
                let merge_policy = command
                    .payload
                    .get("merge_policy")
                    .and_then(|v| serde_json::from_value::<PresetMergePolicy>(v.clone()).ok());
                Some(
                    self.theater
                        .apply_subscription(sub_id, selected_kinds, merge_policy)
                        .await,
                )
            }
            "theater_list_asset_backups" => {
                let kind = command
                    .payload
                    .get("asset_kind")
                    .and_then(|v| serde_json::from_value::<AssetKind>(v.clone()).ok())
                    .unwrap_or(AssetKind::Card);
                let target_id = command
                    .payload
                    .get("target_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let list = self.theater.list_backups_for_asset(kind, target_id);
                Some(serde_json::to_value(list).map_err(AppError::from))
            }
            "theater_rollback_asset" => {
                let kind = command
                    .payload
                    .get("asset_kind")
                    .and_then(|v| serde_json::from_value::<AssetKind>(v.clone()).ok())
                    .unwrap_or(AssetKind::Card);
                let target_id = command
                    .payload
                    .get("target_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let backup_id = command
                    .payload
                    .get("backup_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(self.theater.rollback_asset(kind, target_id, backup_id))
            }
            "theater_edit_node" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let node_id = command
                    .payload
                    .get("node_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let user_input = command
                    .payload
                    .get("user_input")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let display_text = command
                    .payload
                    .get("display_text")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let greeting_index = command
                    .payload
                    .get("greeting_index")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize);
                Some(
                    self.theater
                        .edit_node(session_id, node_id, user_input, display_text, greeting_index)
                        .and_then(|session| serde_json::to_value(session).map_err(AppError::from)),
                )
            }
            "theater_select_node" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let node_id = command
                    .payload
                    .get("node_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let follow_latest = command
                    .payload
                    .get("follow_latest_descendant")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                Some(
                    self.theater
                        .select_node(session_id, node_id, follow_latest)
                        .and_then(|session| serde_json::to_value(session).map_err(AppError::from)),
                )
            }
            "theater_delete_node" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let node_id = command
                    .payload
                    .get("node_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_node(session_id, node_id)
                        .and_then(|session| serde_json::to_value(session).map_err(AppError::from)),
                )
            }
            "theater_regenerate_node" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let node_id = command
                    .payload
                    .get("node_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .regenerate_node(
                            session_id,
                            node_id,
                            &config,
                            self.local_embedder.clone(),
                            &self.repo,
                            &self.event_bus,
                        )
                        .await,
                )
            }
            "theater_continue_node" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let node_id = command
                    .payload
                    .get("node_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .continue_node(
                            session_id,
                            node_id,
                            &config,
                            self.local_embedder.clone(),
                            &self.repo,
                            &self.event_bus,
                        )
                        .await,
                )
            }
            "theater_save_model_profile" => {
                let raw = command.payload.get("profile").cloned().unwrap_or(Value::Null);
                Some(
                    serde_json::from_value::<TheaterModelProfile>(raw)
                        .map_err(|e| AppError::Parse(format!("无效的模型配置格式: {e}")))
                        .and_then(|profile| self.theater.save_model_profile(profile))
                        .and_then(|saved| serde_json::to_value(saved).map_err(AppError::from)),
                )
            }
            "theater_delete_model_profile" => {
                let profile_id = command
                    .payload
                    .get("profile_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_model_profile(profile_id)
                        .map(|removed| json!({ "removed": removed })),
                )
            }
            "theater_draft_cg_prompt" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let turn_id = command
                    .payload
                    .get("turn_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .draft_cg_prompt_for_turn(session_id, turn_id, &config)
                        .await,
                )
            }
            "theater_update_stat_data" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let node_id = command.payload.get("node_id").and_then(Value::as_str);
                let stat_data = command
                    .payload
                    .get("stat_data")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let merge = command
                    .payload
                    .get("merge")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                Some(
                    self.theater
                        .update_node_stat_data(session_id, node_id, stat_data, merge)
                        .and_then(|s| serde_json::to_value(s).map_err(AppError::from)),
                )
            }
            "theater_flush_catalog" => {
                Some(
                    self.theater
                        .flush_catalog_now()
                        .map(|flushed| json!({ "flushed": flushed })),
                )
            }
            "theater_bridge_variables_batch" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let ops = command
                    .payload
                    .get("ops")
                    .cloned()
                    .ok_or_else(|| AppError::Parse("Missing ops payload".into()))
                    .and_then(|v| {
                        serde_json::from_value::<Vec<super::theater_bridge::VariableBatchOp>>(v)
                            .map_err(|e| AppError::Parse(format!("Invalid variable batch ops: {e}")))
                    });
                match ops {
                    Ok(parsed_ops) => Some(self.theater.bridge_variables_batch(session_id, parsed_ops)),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_bridge_messages_batch" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let ops = command
                    .payload
                    .get("ops")
                    .cloned()
                    .ok_or_else(|| AppError::Parse("Missing ops payload".into()))
                    .and_then(|v| {
                        serde_json::from_value::<Vec<super::theater_bridge::MessageBatchOp>>(v)
                            .map_err(|e| AppError::Parse(format!("Invalid message batch ops: {e}")))
                    });
                match ops {
                    Ok(parsed_ops) => Some(self.theater.bridge_messages_batch(session_id, parsed_ops)),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_bridge_lorebook_batch" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let ops = command
                    .payload
                    .get("ops")
                    .cloned()
                    .ok_or_else(|| AppError::Parse("Missing ops payload".into()))
                    .and_then(|v| {
                        serde_json::from_value::<Vec<super::theater_bridge::LorebookBatchOp>>(v)
                            .map_err(|e| AppError::Parse(format!("Invalid lorebook batch ops: {e}")))
                    });
                match ops {
                    Ok(parsed_ops) => Some(self.theater.bridge_lorebook_batch(session_id, parsed_ops)),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_slash_execute" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let raw_cmd = command
                    .payload
                    .get("command")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let execute_generation = command
                    .payload
                    .get("execute_generation")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .execute_slash_command(
                            session_id,
                            raw_cmd,
                            execute_generation,
                            &config,
                            self.local_embedder.clone(),
                            &self.repo,
                            &self.event_bus,
                        )
                        .await,
                )
            }
            "theater_generate_cg" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let turn_id = command
                    .payload
                    .get("turn_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let opts = TheaterGenerateCgOptions {
                    prompt: command
                        .payload
                        .get("prompt")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned),
                    force: command
                        .payload
                        .get("force")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    size: command
                        .payload
                        .get("size")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned),
                    quality: command
                        .payload
                        .get("quality")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned),
                    provider: command
                        .payload
                        .get("provider")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned),
                    model: command
                        .payload
                        .get("model")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned),
                    use_card_reference: command
                        .payload
                        .get("use_card_reference")
                        .and_then(Value::as_bool),
                };
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .generate_cg_for_turn(session_id, turn_id, &config, opts)
                        .await,
                )
            }
            _ => None,
        }
    }
}

fn resolve_inherited_thinking_mode<'a>(
    config: &'a RuntimeConfig,
    effective_provider: &str,
    effective_model: &str,
) -> Option<&'a str> {
    if effective_provider == config.reason_primary.provider
        && effective_model == config.reason_primary.model
    {
        config.reason_primary.effective_thinking_mode()
    } else {
        None
    }
}

fn should_fallback_to_non_streaming(err: &AppError) -> bool {
    match err {
        AppError::Unsupported(_) => true,
        AppError::Api(msg) => {
            let lower = msg.to_ascii_lowercase();
            lower.contains("stream")
                && (lower.contains("unsupported")
                    || lower.contains("not supported")
                    || lower.contains("not allowed")
                    || lower.contains("disabled")
                    || lower.contains("501"))
        }
        _ => false,
    }
}

fn should_retry_continue_without_prefill(err: &AppError) -> bool {
    match err {
        AppError::Unsupported(_) => true,
        AppError::Api(msg) => {
            let lower = msg.to_ascii_lowercase();
            if lower.contains("[timeout]")
                || lower.contains("[connect]")
                || lower.contains("http 401")
                || lower.contains("http 403")
                || lower.contains("http 429")
            {
                return false;
            }
            lower.contains("http 400")
                || lower.contains("http 422")
                || lower.contains("prefill")
                || lower.contains("last message")
                || lower.contains("must end with")
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stage::BUILTIN_PERSONA_TRAVELER_ID;

    #[test]
    fn theater_manager_seeds_companion_enforces_firewall_and_supports_rewind() {
        let root = std::env::temp_dir().join(format!(
            "elaina_theater_test_{}",
            crate::interface::new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);

        // Built-in Elaina preset exists by default.
        let snap = mgr.snapshot().unwrap();
        assert_eq!(snap["cards"][0]["id"], BUILTIN_ELAINA_CARD_ID);

        // Import an external JSON Chara Card v2/v3 with CBS macros + alternate greetings -> strictly Isolated.
        let card_json = serde_json::json!({
            "spec": "chara_card_v3",
            "data": {
                "name": "Fran",
                "description": "Stardust Witch guiding {{user}}.",
                "first_mes": "*smiles softly* 好久不见，{{char}}一直在等{{user}}。",
                "alternate_greetings": ["*waves gently* 第二条开场白，{{user}}。"],
                "mes_example": "<START>\n{{char}}: 保持优雅。",
                "post_history_instructions": "Keep {{char}} mentor-like for {{user}}."
            }
        })
        .to_string();
        let card = mgr.import_card_bytes(card_json.as_bytes()).unwrap();
        assert_eq!(card.memory_scope, MemoryScope::Isolated);

        let session = mgr.create_session(&card.id, None, None).unwrap();
        assert_eq!(session.turns.len(), 1);
        assert_eq!(session.memory_scope, MemoryScope::Isolated);
        let opening = &session.turns[0].beats[0];
        assert!(opening.display_text.contains("Fran一直在等旅人"));
        assert!(!opening.speech_text.contains('*'));
        assert!(opening.speech_text.contains("好久不见"));

        let alt_session = mgr.create_session(&card.id, None, Some(1)).unwrap();
        assert!(alt_session.turns[0].beats[0].display_text.contains("第二条开场白"));

        let cbs = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: &session.id,
            turn_index: 1,
        };
        let mut local_vars = BTreeMap::new();
        let mut global_vars = BTreeMap::new();
        let mut cbs_state = CbsRuntimeState {
            local_vars: &mut local_vars,
            global_vars: &mut global_vars,
            last_user_message: "",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };
        let preset = default_direct_narrative_preset();
        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &[],
                current_user_text: "你好",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "ja",
                regex_scripts: &[],
                user_persona_name: "旅人",
                user_persona_description: "",
                story_summary: "",
                author_note: "",
                author_note_depth: 4,
                author_note_role: PromptRole::System,
                prune_old_status_blocks: true,
                keep_recent_status_turns: 2,
                hidden_archived_turns: 0,
                stat_data: None,
                all_lorebook_entries: &[],
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
            },
            &cbs,
            &mut cbs_state,
        );
        let joined: String = assembled
            .trace
            .messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(joined.contains("保持优雅"));
        assert!(joined.contains("Keep Fran mentor-like for 旅人."));

        let updated_card = mgr
            .update_card_voice_binding(
                &card.id,
                Some(VoiceBinding {
                    provider: Some("gpt-sovits-v5turbo".into()),
                    model: "Fran".into(),
                    language: "ja".into(),
                    speaker: None,
                    style: None,
                    ref_audio_path: Some("Data/Theater/fran_ref.wav".into()),
                }),
            )
            .unwrap();
        assert_eq!(
            updated_card.voice_binding.as_ref().unwrap().model,
            "Fran"
        );

        // Memory Firewall blocks sharing companion memory for external imported cards.
        let err = mgr
            .update_session_settings(
                &session.id,
                Some(MemoryScope::CompanionShared),
                None,
                None,
                None,
                None,
                None,
            )
            .unwrap_err();
        assert!(err.to_string().contains("记忆防火墙"));

        // Rewind to 0 turns works cleanly.
        let rewound = mgr.rewind_to_turn(&session.id, 0).unwrap();
        assert_eq!(rewound.turns.len(), 0);

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn parses_valid_ndjson_with_sparks_and_falls_back_on_plain_prose() {
        let ndjson = format!(
            "{{\"type\":\"stage_beat\",\"schemaId\":\"{STAGE_BEAT_SCHEMA_ID}\",\"sequence\":1,\"surface\":\"theater\",\"speakerId\":\"伊蕾娜\",\"displayText\":\"红茶还热着呢。\",\"speechText\":\"紅茶はまだ温かいわよ。\",\"speechLanguage\":\"ja\",\"emotion\":\"gentle\",\"pauseAfterMs\":250,\"finalBeat\":true}}\n{{\"type\":\"sparks\",\"actions\":[\"端起茶杯\",\"问她旅途见闻\"]}}"
        );
        let (beats, sparks) = parse_theater_output(&ndjson, "伊蕾娜", "ja");
        assert_eq!(beats.len(), 1);
        assert_eq!(beats[0].display_text, "红茶还热着呢。");
        assert_eq!(sparks, vec!["端起茶杯", "问她旅途见闻"]);

        let (fallback_beats, fallback_sparks) =
            parse_theater_output("雨滴落在屋檐上，她转过头来微笑。", "伊蕾娜", "ja");
        assert_eq!(fallback_beats.len(), 1);
        assert!(fallback_beats[0].display_text.contains("雨滴"));
        assert_eq!(fallback_sparks.len(), 3);
    }

    #[test]
    fn story_tree_supports_edit_branch_select_and_prune() {
        let root = std::env::temp_dir().join(format!(
            "elaina_theater_tree_test_{}",
            crate::interface::new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);
        let session = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
        assert_eq!(session.story_nodes.len(), 1);
        let root_id = session.story_nodes[0].id.clone();

        // In-place edit updates both story_nodes and active turns.
        let edited = mgr
            .edit_node(&session.id, &root_id, None, Some("改写后的开场白内容。".into()), None)
            .unwrap();
        assert_eq!(edited.turns[0].beats[0].display_text, "改写后的开场白内容。");

        // Append two sibling branches under root directly to verify tree switching & pruning.
        {
            let mut catalog = mgr.lock_catalog();
            let s = catalog.sessions.iter_mut().find(|s| s.id == session.id).unwrap();
            let mk_node = |id: &str, prompt: &str, reply: &str| TheaterStoryNode {
                id: id.into(),
                parent_id: Some(root_id.clone()),
                user_input: Some(prompt.into()),
                stage_turn: TheaterTurn {
                    id: id.into(),
                    role: "stage".into(),
                    user_input: None,
                    beats: vec![StageBeat {
                        schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                        sequence: 1,
                        surface: StageSurface::Theater,
                        speaker_id: "伊蕾娜".into(),
                        display_text: reply.into(),
                        speech_text: reply.into(),
                        speech_language: "ja".into(),
                        emotion: "gentle".into(),
                        motion: "none".into(),
                        posture: None,
                        pause_after_ms: 200,
                        presence_level: PresenceLevel::L3Dialogue,
                        camera: None,
                        scene_directive: None,
                        final_beat: true,
                    }],
                    suggested_actions: Vec::new(),
                    background_path: None,
                    cg_path: None,
                    thinking_text: None,
                    metrics: None,
                    stat_data: None,
                    raw_output: None,
                    created_at: Utc::now().to_rfc3339(),
                },
                stat_data: None,
                memory_tables: None,
                variables: None,
                lorebook_state: None,
                created_at: Utc::now().to_rfc3339(),
            };
            s.story_nodes.push(mk_node("branch_a", "向左走", "走向钟楼。"));
            s.story_nodes.push(mk_node("branch_b", "向右走", "走向港湾。"));
            s.active_leaf_id = Some("branch_b".into());
            s.rebuild_active_turns();
            mgr.save_catalog(&catalog).unwrap();
        }

        let switched = mgr.select_node(&session.id, "branch_a", true).unwrap();
        assert_eq!(switched.active_leaf_id.as_deref(), Some("branch_a"));
        assert_eq!(switched.turns.last().unwrap().beats[0].display_text, "走向钟楼。");

        let pruned = mgr.delete_node(&session.id, "branch_a").unwrap();
        assert_eq!(pruned.story_nodes.len(), 2);
        assert_eq!(pruned.active_leaf_id.as_deref(), Some("branch_b"));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn codex_presets_worldbooks_and_session_bindings_persist() {
        let root = std::env::temp_dir().join(format!(
            "elaina_theater_codex_test_{}",
            crate::interface::new_protocol_id("c")
        ));
        let mgr = TheaterManager::new(&root);

        let snap = mgr.snapshot().unwrap();
        assert!(snap["presets"].as_array().unwrap().len() >= 2);
        assert_eq!(snap["activePresetId"], BUILTIN_PRESET_DIRECT_ID);

        let preset_json = r#"{
            "name": "测试酒馆预设",
            "temperature": 1.1,
            "openai_max_tokens": 2000,
            "assistant_prefill": "（月光洒落）",
            "prompts": [
                {"identifier": "main", "name": "主规则", "role": "system", "content": "忠实演绎 {{char}}。"},
                {"identifier": "chatHistory", "name": "历史", "marker": true}
            ]
        }"#;
        let preset = mgr.import_preset_json(preset_json, None).unwrap();
        assert_eq!(preset.name, "测试酒馆预设");

        let wb_json = r#"{
            "name": "异界词典",
            "entries": {
                "0": {"uid": 0, "key": ["星尘胸针"], "comment": "星尘胸针", "content": "魔女的最高荣耀象征。", "position": 0}
            }
        }"#;
        let wb = mgr.import_worldbook_json(wb_json, None).unwrap();
        let hits = mgr.test_worldbook(&wb.id, "她摸了摸星尘胸针。").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].entry_name, "星尘胸针");

        let session = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
        let updated = mgr
            .update_session_settings(
                &session.id,
                None,
                None,
                Some(Some(preset.id.clone())),
                Some(vec![wb.id.clone()]),
                Some(Some("deepseek".into())),
                Some(Some("deepseek-chat".into())),
            )
            .unwrap();
        assert_eq!(updated.preset_id.as_deref(), Some(preset.id.as_str()));
        assert_eq!(updated.worldbook_ids, vec![wb.id.clone()]);
        assert_eq!(updated.provider_override.as_deref(), Some("deepseek"));
        assert_eq!(updated.model_override.as_deref(), Some("deepseek-chat"));

        // Creating a second session for the same card must auto-inherit remembered worldbook bindings
        let inherited_session = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
        assert_eq!(inherited_session.worldbook_ids, vec![wb.id.clone()]);

        // Card declaring `extensions.world` must auto-mount matching external worldbook by name
        let linked_card_json = serde_json::json!({
            "spec": "chara_card_v2",
            "data": {
                "name": "港湾守望者",
                "first_mes": "海风吹过灯塔。",
                "extensions": {
                    "world": "异界词典.json"
                }
            }
        })
        .to_string();
        let linked_card = mgr.import_card_bytes(linked_card_json.as_bytes()).unwrap();
        let linked_sess = mgr.create_session(&linked_card.id, None, None).unwrap();
        assert!(linked_sess.worldbook_ids.is_empty());
        {
            let guard = mgr.lock_catalog();
            let active_wbs = collect_active_worldbooks(&guard, &linked_sess, Some(&linked_card));
            assert!(
                active_wbs.iter().any(|w| w.id == wb.id),
                "dedicated external worldbook matching card extensions.world must auto-mount"
            );
        }

        // Verify per-model profile persistence, preset override precedence & custom pricing
        let saved_prof = mgr
            .save_model_profile(TheaterModelProfile {
                id: String::new(),
                provider: "deepseek".into(),
                model: "deepseek-chat".into(),
                display_name: Some("DeepSeek V3".into()),
                vendor_logo: Some("deepseek".into()),
                temperature: Some(1.25),
                top_p: None,
                top_k: None,
                frequency_penalty: None,
                presence_penalty: None,
                max_tokens: Some(4096),
                context_budget_chars: Some(48_000),
                thinking_mode: Some("disabled".into()),
                role_merge_strategy: None,
                prefill_mode: None,
                include_stream_usage: Some(true),
                price_input_per_m: Some(2.0),
                price_cached_input_per_m: Some(0.5),
                price_output_per_m: Some(8.0),
                price_currency: Some("CNY".into()),
                notes: "中转站自定义配置".into(),
                updated_at: String::new(),
            })
            .unwrap();
        let overridden = apply_model_profile_to_preset(&preset, &saved_prof);
        assert_eq!(overridden.sampling.max_tokens, Some(4096));
        assert_eq!(overridden.sampling.temperature, Some(1.25));
        assert_eq!(overridden.sampling.context_budget_chars, 48_000);
        assert_eq!(overridden.sampling.thinking_mode.as_deref(), Some("disabled"));

        // Verify OpenAI/DeepSeek usage normalization + cache hit ratio + custom profile pricing
        let metrics = build_theater_turn_metrics(
            Some(&json!({
                "prompt_tokens": 2000,
                "completion_tokens": 400,
                "prompt_tokens_details": { "cached_tokens": 1500 }
            })),
            4000,
            800,
            "deepseek",
            "deepseek-chat",
            620,
            8620,
            8000,
            Some(&saved_prof),
        );
        assert!(!metrics.usage_estimated);
        assert_eq!(metrics.cached_tokens, 1500);
        assert!((metrics.cache_hit_ratio - 0.75).abs() < 0.01);
        assert!((metrics.tps - 50.0).abs() < 0.5);
        assert!(metrics.estimated_cost_usd.unwrap_or(0.0) > 0.0);

        let reloaded = TheaterManager::new(&root);
        let reloaded_snap = reloaded.snapshot().unwrap();
        assert!(reloaded_snap["presets"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == preset.id));
        assert!(reloaded_snap["worldbooks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["id"] == wb.id));
        assert!(reloaded_snap["modelProfiles"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["id"] == saved_prof.id));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn merge_continued_prose_deduplicates_seam_and_thinking_stays_out_of_history() {
        let merged = merge_continued_prose(
            "你下意识地轻哼了一声，顺着脚踝一路漫",
            "一路漫上小腿肚。\n[STATUS]\n堕落值:12\n[/STATUS]",
        );
        assert_eq!(
            merged,
            "你下意识地轻哼了一声，顺着脚踝一路漫上小腿肚。\n[STATUS]\n堕落值:12\n[/STATUS]"
        );

        let merged_status = merge_continued_prose("她轻轻眨了眨眼。", "[STATUS]\n好感:80\n[/STATUS]");
        assert_eq!(merged_status, "她轻轻眨了眨眼。\n\n[STATUS]\n好感:80\n[/STATUS]");

        let turn_with_cot = TheaterTurn {
            id: "turn_cot".into(),
            role: "stage".into(),
            user_input: None,
            beats: vec![StageBeat {
                schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                sequence: 1,
                surface: StageSurface::Theater,
                speaker_id: "伊蕾娜".into(),
                display_text: "「茶已经沏好了。」".into(),
                speech_text: "茶已经沏好了。".into(),
                speech_language: "zh".into(),
                emotion: "gentle".into(),
                motion: "none".into(),
                posture: None,
                pause_after_ms: 200,
                presence_level: PresenceLevel::L3Dialogue,
                camera: None,
                scene_directive: None,
                final_beat: true,
            }],
            suggested_actions: Vec::new(),
            background_path: None,
            cg_path: None,
            thinking_text: Some("隐藏思考链：这一句要保持轻快语气。".into()),
            metrics: None,
            stat_data: None,
            raw_output: None,
            created_at: Utc::now().to_rfc3339(),
        };
        let pairs = turns_to_history_pairs(&[turn_with_cot]);
        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].assistant_text, "「茶已经沏好了。」");
        assert!(!pairs[0].assistant_text.contains("隐藏思考链"));
    }

    #[test]
    fn user_persona_crud_and_session_notes_persist_across_reload() {
        let root = std::env::temp_dir().join(format!(
            "elaina_theater_persona_test_{}",
            crate::interface::new_protocol_id("p")
        ));
        let mgr = TheaterManager::new(&root);

        let snap = mgr.snapshot().unwrap();
        assert_eq!(snap["defaultPersonaId"], BUILTIN_PERSONA_TRAVELER_ID);

        let custom = mgr
            .save_persona(UserPersona {
                id: String::new(),
                name: "林澄".into(),
                description: "魔导机械系二年级生，性格沉稳。".into(),
                avatar_path: None,
                updated_at: String::new(),
            })
            .unwrap();
        mgr.set_default_persona(&custom.id).unwrap();

        let card_json = serde_json::json!({
            "spec": "chara_card_v2",
            "data": {
                "name": "陆星澜",
                "first_mes": "学长{{user}}，修魔导器的零件带齐了吗？"
            }
        })
        .to_string();
        let card = mgr.import_card_bytes(card_json.as_bytes()).unwrap();
        let session = mgr.create_session(&card.id, None, None).unwrap();
        assert!(session.turns[0].beats[0].display_text.contains("学长林澄"));
        assert_eq!(session.persona_id.as_deref(), Some(custom.id.as_str()));

        let updated = mgr
            .update_session_narrative_meta(
                &session.id,
                Some(Some(custom.id.clone())),
                None,
                Some("保持黄昏柔和氛围".into()),
                Some(3),
                Some(PromptRole::System),
                Some("二人已在旧教学楼修好恒温魔导器。".into()),
            )
            .unwrap();
        assert_eq!(updated.author_note, "保持黄昏柔和氛围");
        assert_eq!(updated.author_note_depth, 3);
        assert_eq!(updated.story_summary, "二人已在旧教学楼修好恒温魔导器。");

        // Switch to card-native identity mode with a per-session call-name override
        let native_updated = mgr
            .update_session_narrative_meta(
                &session.id,
                Some(Some(PERSONA_CARD_NATIVE_ID.into())),
                Some(Some("克莱因".into())),
                None,
                None,
                None,
                None,
            )
            .unwrap();
        assert_eq!(
            native_updated.persona_id.as_deref(),
            Some(PERSONA_CARD_NATIVE_ID)
        );
        assert_eq!(native_updated.user_name_override.as_deref(), Some("克莱因"));
        {
            let catalog_guard = mgr.lock_catalog();
            let effective = resolve_effective_persona(&catalog_guard, Some(&native_updated));
            assert_eq!(effective.id, PERSONA_CARD_NATIVE_ID);
            assert_eq!(effective.name, "克莱因");
            assert!(
                effective.description.is_empty(),
                "card-native mode must suppress external persona description"
            );
        }

        // Creating a second session for the same card must auto-inherit the card persona preference
        let second_session = mgr.create_session(&card.id, None, None).unwrap();
        assert_eq!(
            second_session.persona_id.as_deref(),
            Some(PERSONA_CARD_NATIVE_ID)
        );
        assert_eq!(second_session.user_name_override.as_deref(), Some("克莱因"));
        assert!(second_session.turns[0].beats[0]
            .display_text
            .contains("学长克莱因"));

        let renamed = mgr.rename_session(&session.id, "旧教学楼·恒温魔导器篇").unwrap();
        assert_eq!(renamed.title, "旧教学楼·恒温魔导器篇");

        let reloaded = TheaterManager::new(&root);
        let reloaded_session = reloaded.get_session(&session.id).unwrap();
        assert_eq!(reloaded_session.title, "旧教学楼·恒温魔导器篇");
        assert_eq!(reloaded_session.author_note, "保持黄昏柔和氛围");
        assert_eq!(reloaded_session.author_note_depth, 3);
        assert_eq!(reloaded_session.story_summary, "二人已在旧教学楼修好恒温魔导器。");
        assert_eq!(
            reloaded_session.persona_id.as_deref(),
            Some(PERSONA_CARD_NATIVE_ID)
        );
        assert_eq!(
            reloaded_session.user_name_override.as_deref(),
            Some("克莱因")
        );

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn inherited_thinking_mode_does_not_leak_across_providers() {
        let mut config = RuntimeConfig::default();
        config.reason_primary.provider = "DeepSeek".into();
        config.reason_primary.model = "deepseek-v4-flash".into();
        config.reason_primary.thinking_mode = Some("disabled".into());

        assert_eq!(
            resolve_inherited_thinking_mode(&config, "DeepSeek", "deepseek-v4-flash"),
            Some("disabled")
        );
        assert_eq!(
            resolve_inherited_thinking_mode(&config, "Gemini", "gemini-4-argon"),
            None
        );
        assert_eq!(
            resolve_inherited_thinking_mode(&config, "DeepSeek", "deepseek-v4-pro"),
            None
        );
    }

    #[test]
    fn non_streaming_fallback_only_triggers_when_streaming_unsupported() {
        assert!(should_fallback_to_non_streaming(&AppError::Unsupported(
            "stream disabled".into()
        )));
        assert!(should_fallback_to_non_streaming(&AppError::Api(
            "Streaming theater chat provider returned HTTP 400: stream is not supported".into()
        )));
        assert!(!should_fallback_to_non_streaming(&AppError::Api(
            "[timeout] Streaming theater chat timed out waiting for response headers after 30s"
                .into()
        )));
        assert!(!should_fallback_to_non_streaming(&AppError::Api(
            "Streaming theater chat provider returned HTTP 400: invalid thinkingBudget".into()
        )));
        assert!(!should_fallback_to_non_streaming(&AppError::Api(
            "Streaming theater chat provider returned HTTP 429: quota exceeded".into()
        )));

        assert!(should_retry_continue_without_prefill(&AppError::Api(
            "Streaming theater chat provider returned HTTP 400: conversation must end with a user message".into()
        )));
        assert!(!should_retry_continue_without_prefill(&AppError::Api(
            "[timeout] Streaming theater chat timed out waiting for response headers after 30s"
                .into()
        )));
    }

    #[test]
    fn chronicles_respect_branch_isolation_hide_covered_turns_and_promote_to_worldbook() {
        let dir = std::env::temp_dir().join(format!(
            "elaina_theater_chronicle_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mgr = TheaterManager::new(&dir);
        let sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();

        // Populate a branching tree: n1 -> n2 -> n3a (Branch A), and n1 -> n2b (Branch B)
        let make_node = |id: &str, parent: Option<&str>, prose: &str| TheaterStoryNode {
            id: id.into(),
            parent_id: parent.map(ToOwned::to_owned),
            user_input: Some(format!("input_{id}")),
            stage_turn: TheaterTurn {
                id: id.into(),
                role: "stage".into(),
                user_input: None,
                beats: vec![StageBeat {
                    schema_id: "elaina.stage_beat.v1".into(),
                    sequence: 1,
                    surface: StageSurface::Theater,
                    speaker_id: "伊蕾娜".into(),
                    display_text: prose.into(),
                    speech_text: prose.into(),
                    speech_language: "zh".into(),
                    emotion: "gentle".into(),
                    motion: "none".into(),
                    posture: None,
                    presence_level: Default::default(),
                    pause_after_ms: 0,
                    camera: None,
                    scene_directive: None,
                    final_beat: true,
                }],
                suggested_actions: Vec::new(),
                background_path: None,
                cg_path: None,
                thinking_text: None,
                metrics: None,
                stat_data: None,
                raw_output: None,
                created_at: "2026-12-09T00:00:00Z".into(),
            },
            stat_data: None,
            memory_tables: None,
            variables: None,
            lorebook_state: None,
            created_at: "2026-12-09T00:00:00Z".into(),
        };

        let chron_a = TheaterChronicleEntry {
            id: "chron_branch_a".into(),
            title: "第 1–2 幕小结".into(),
            tier: "small".into(),
            covered_node_ids: vec!["n1".into(), "n2".into()],
            start_chapter: 1,
            end_chapter: 2,
            content: "伊蕾娜在雨夜修好了古钟。".into(),
            hide_covered_turns: true,
            enabled: true,
            created_at: "2026-12-09T00:01:00Z".into(),
        };

        {
            let mut cat = mgr.lock_catalog();
            let s = cat.sessions.iter_mut().find(|x| x.id == sess.id).unwrap();
            s.story_nodes = vec![
                make_node("n1", None, "第一幕原文"),
                make_node("n2", Some("n1"), "第二幕原文"),
                make_node("n3a", Some("n2"), "第三幕A分支"),
                make_node("n2b", Some("n1"), "第二幕B分支"),
            ];
            s.active_leaf_id = Some("n3a".into());
            s.chronicles.push(chron_a);
            mgr.save_catalog(&cat).unwrap();
        }

        let loaded = mgr.get_session(&sess.id).unwrap();
        // Branch A contains n1, n2, n3a -> chronicle active and hides n1 & n2 (keeping n3a visible!)
        let branch_a_ids = ["n1", "n2", "n3a"];
        let branch_a_set: std::collections::HashSet<&str> = branch_a_ids.iter().copied().collect();
        let active_a = loaded.active_chronicles_for_nodes(&branch_a_set);
        assert_eq!(active_a.len(), 1);
        let hidden_a = loaded.hidden_node_ids_for_stage_order(&branch_a_ids);
        assert!(hidden_a.contains("n1") && hidden_a.contains("n2") && !hidden_a.contains("n3a"));
        assert!(loaded.compose_branch_summary(&branch_a_set).contains("修好了古钟"));

        // Branch B contains n1, n2b (NOT n2) -> Branch A's chronicle MUST NOT leak!
        let branch_b_ids = ["n1", "n2b"];
        let branch_b_set: std::collections::HashSet<&str> = branch_b_ids.iter().copied().collect();
        assert!(loaded.active_chronicles_for_nodes(&branch_b_set).is_empty());
        assert!(loaded.hidden_node_ids_for_stage_order(&branch_b_ids).is_empty());

        // Promote chronicle to Worldbook & mount onto session
        let promoted = mgr
            .promote_chronicle_to_worldbook(&sess.id, "chron_branch_a", None, Some(vec!["古钟".into()]))
            .unwrap();
        let wb_id = promoted["worldbook"]["id"].as_str().unwrap();
        let reloaded = mgr.get_session(&sess.id).unwrap();
        assert!(reloaded.worldbook_ids.iter().any(|id| id == wb_id));

        // Update + delete chronicle restores covered turns
        let unhidden = mgr
            .update_chronicle(&sess.id, "chron_branch_a", None, None, Some(false), None)
            .unwrap();
        assert!(unhidden.hidden_node_ids_for_stage_order(&branch_a_ids).is_empty());
        let deleted = mgr.delete_chronicle(&sess.id, "chron_branch_a").unwrap();
        assert!(deleted.chronicles.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn card_render_mode_prefs_persist_and_cleanup_on_card_delete() {
        let root = std::env::temp_dir().join(format!(
            "elaina_theater_render_mode_test_{}",
            crate::interface::new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);

        // Import a custom external card so we can test persistence and deletion cleanup.
        let card_json = serde_json::json!({
            "spec": "chara_card_v2",
            "spec_version": "2.0",
            "data": {
                "name": "RenderModeTestCard",
                "description": "Plain text test card",
                "first_mes": "Hello adventurer."
            }
        });
        let card = mgr
            .import_card_bytes(card_json.to_string().as_bytes())
            .unwrap();

        // Default snapshot has no explicit override for the card (Auto).
        let snap0 = mgr.snapshot().unwrap();
        assert!(snap0["cardRenderModePrefs"].get(&card.id).is_none());

        // Persist TavernCompat override.
        let prefs1 = mgr
            .set_card_render_mode(&card.id, TheaterRenderMode::TavernCompat)
            .unwrap();
        assert_eq!(prefs1.get(&card.id), Some(&TheaterRenderMode::TavernCompat));

        // Reload from disk to verify persistence.
        let mgr_reloaded = TheaterManager::new(&root);
        let snap1 = mgr_reloaded.snapshot().unwrap();
        assert_eq!(
            snap1["cardRenderModePrefs"][&card.id].as_str(),
            Some("tavern_compat")
        );

        // Switch to Grimoire, then back to Auto (which clears the stored override).
        let prefs2 = mgr_reloaded
            .set_card_render_mode(&card.id, TheaterRenderMode::Grimoire)
            .unwrap();
        assert_eq!(prefs2.get(&card.id), Some(&TheaterRenderMode::Grimoire));
        let prefs3 = mgr_reloaded
            .set_card_render_mode(&card.id, TheaterRenderMode::Auto)
            .unwrap();
        assert!(!prefs3.contains_key(&card.id));

        // Re-set override and verify delete_card cleans it up.
        mgr_reloaded
            .set_card_render_mode(&card.id, TheaterRenderMode::TavernCompat)
            .unwrap();
        assert!(mgr_reloaded.delete_card(&card.id).unwrap());
        let snap2 = mgr_reloaded.snapshot().unwrap();
        assert!(snap2["cardRenderModePrefs"].get(&card.id).is_none());

        // Unknown card returns NotFound.
        let err = mgr_reloaded
            .set_card_render_mode("nonexistent_card_id", TheaterRenderMode::Grimoire)
            .unwrap_err();
        assert!(matches!(err, AppError::NotFound(_)));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn branch_switch_restores_memory_tables_variables_and_lorebook_state_without_leakage() {
        let root = std::env::temp_dir().join(format!(
            "elaina_theater_branch_mem_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let mgr = TheaterManager::new(&root);
        let sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
        let root_id = sess.active_leaf_id.clone().unwrap();

        let mut tables_a = default_theater_memory_tables();
        tables_a[0].rows.push(vec!["黎明".into(), "钟楼".into(), "晴".into(), "寻找钥匙".into()]);
        let mut tables_b = default_theater_memory_tables();
        tables_b[0].rows.push(vec!["深夜".into(), "港湾".into(), "暴雨".into(), "登船逃离".into()]);

        let mut vars_a = BTreeMap::new();
        vars_a.insert("route".into(), "clocktower".into());
        let mut vars_b = BTreeMap::new();
        vars_b.insert("route".into(), "harbor".into());

        let mut lb_a = LorebookTemporalState::default();
        lb_a.entries.insert(
            "lore_bell".into(),
            crate::domain::stage::LorebookEntryTemporal {
                sticky_until_turn: 5,
                cooldown_until_turn: 7,
            },
        );

        {
            let mut catalog = mgr.lock_catalog();
            let s = catalog.sessions.iter_mut().find(|s| s.id == sess.id).unwrap();
            let mk_branch = |id: &str,
                             tables: Vec<TheaterMemoryTable>,
                             vars: BTreeMap<String, String>,
                             lb: Option<LorebookTemporalState>| TheaterStoryNode {
                id: id.into(),
                parent_id: Some(root_id.clone()),
                user_input: Some(format!("go_{id}")),
                stage_turn: TheaterTurn {
                    id: id.into(),
                    role: "stage".into(),
                    user_input: None,
                    beats: Vec::new(),
                    suggested_actions: Vec::new(),
                    background_path: None,
                    cg_path: None,
                    thinking_text: None,
                    metrics: None,
                    stat_data: None,
                    raw_output: None,
                    created_at: Utc::now().to_rfc3339(),
                },
                stat_data: None,
                memory_tables: Some(tables),
                variables: Some(vars),
                lorebook_state: lb,
                created_at: Utc::now().to_rfc3339(),
            };
            s.story_nodes.push(mk_branch("node_a", tables_a, vars_a, Some(lb_a)));
            s.story_nodes.push(mk_branch("node_b", tables_b, vars_b, None));
            s.active_leaf_id = Some("node_b".into());
            s.rebuild_active_turns();
        }

        let on_a = mgr.select_node(&sess.id, "node_a", true).unwrap();
        assert_eq!(on_a.memory_tables[0].rows[0][1], "钟楼");
        assert_eq!(on_a.variables.get("route").map(String::as_str), Some("clocktower"));
        assert!(on_a
            .resolve_branch_lorebook_state(on_a.active_leaf_id.as_deref())
            .entries
            .contains_key("lore_bell"));

        let on_b = mgr.select_node(&sess.id, "node_b", true).unwrap();
        assert_eq!(on_b.memory_tables[0].rows[0][1], "港湾");
        assert_eq!(on_b.variables.get("route").map(String::as_str), Some("harbor"));
        assert!(on_b
            .resolve_branch_lorebook_state(on_b.active_leaf_id.as_deref())
            .entries
            .is_empty());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sidecar_memory_mode_and_compaction_rag_defaults_work_cleanly() {
        let root = std::env::temp_dir().join(format!(
            "elaina_theater_sidecar_rag_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let mgr = TheaterManager::new(&root);
        let sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
        assert_eq!(sess.effective_memory_table_mode(), TheaterMemoryTableUpdateMode::Sidecar);
        assert!(sess.compaction.history_rag_enabled);
        assert_eq!(sess.compaction.auto_consolidate_threshold, 4);

        let inline_sess = mgr
            .update_memory_tables(
                &sess.id,
                None,
                Some(true),
                None,
                Some(TheaterMemoryTableUpdateMode::Inline),
                false,
            )
            .unwrap();
        assert_eq!(inline_sess.effective_memory_table_mode(), TheaterMemoryTableUpdateMode::Inline);
        assert!(inline_sess.memory_table_auto_extract);

        let manual_sess = mgr
            .update_memory_tables(
                &sess.id,
                None,
                None,
                None,
                Some(TheaterMemoryTableUpdateMode::Manual),
                false,
            )
            .unwrap();
        assert_eq!(manual_sess.effective_memory_table_mode(), TheaterMemoryTableUpdateMode::Manual);
        assert!(!manual_sess.memory_table_auto_extract);

        let mut comp = manual_sess.compaction.clone();
        comp.auto_consolidate_threshold = 1;
        comp.history_rag_enabled = false;
        comp.custom_summary_prompt = Some("  Write concise English arc notes. ".into());
        let updated = mgr.update_session_compaction(&sess.id, comp).unwrap();
        assert_eq!(updated.compaction.auto_consolidate_threshold, 2);
        assert!(!updated.compaction.history_rag_enabled);
        assert_eq!(
            updated.compaction.custom_summary_prompt.as_deref(),
            Some("Write concise English arc notes.")
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn theater_lazy_load_and_split_storage_migration_preserves_data() {
        let root = std::env::temp_dir().join(format!(
            "elaina_theater_split_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let theater_dir = root.join("Data").join("Theater");
        std::fs::create_dir_all(&theater_dir).unwrap();

        // Seed a legacy monolithic catalog.json
        let legacy = TheaterCatalog {
            version: 2,
            cards: vec![CharacterCard {
                id: "card.legacy.1".into(),
                name: "Legacy Witch".into(),
                character_version: "1.0".into(),
                source_update_url: None,
                description: "Migrated from legacy catalog.json".into(),
                personality: String::new(),
                scenario: String::new(),
                first_mes: "Hello legacy!".into(),
                mes_example: String::new(),
                system_prompt: String::new(),
                creator_notes: String::new(),
                post_history_instructions: String::new(),
                alternate_greetings: Vec::new(),
                tags: vec!["legacy".into()],
                visual_kind: CharacterVisualKind::CardAvatar,
                avatar_path: None,
                expression_sprites: BTreeMap::new(),
                voice_binding: None,
                memory_scope: MemoryScope::Isolated,
                lorebook: Vec::new(),
                linked_worldbooks: Vec::new(),
                regex_scripts: Vec::new(),
            }],
            ..TheaterCatalog::default()
        };
        std::fs::write(
            theater_dir.join("catalog.json"),
            serde_json::to_vec_pretty(&legacy).unwrap(),
        )
        .unwrap();

        // 1. Lazy load: constructing TheaterManager does not hydrate catalog immediately.
        let mgr = TheaterManager::new(&root);
        assert!(!mgr.is_catalog_loaded());

        // 2. First mutation hydrates from legacy catalog.json and migrates to split files.
        let sess = mgr
            .create_session("card.legacy.1", None, None)
            .unwrap();
        assert!(mgr.is_catalog_loaded());
        assert!(theater_dir.join(CATALOG_META_FILE).is_file());
        assert!(theater_dir.join("catalog.json.legacy.bak").is_file());
        assert!(!theater_dir.join("catalog.json").exists());

        // 3. Single-session fast save works and survives clean reload from split files.
        {
            let mut cat = mgr.lock_catalog();
            let target = cat.sessions.iter_mut().find(|s| s.id == sess.id).unwrap();
            target.title = "Split Persisted Session".into();
            mgr.save_single_session(&cat, &sess.id).unwrap();
        }

        let mgr2 = TheaterManager::new(&root);
        assert!(!mgr2.is_catalog_loaded());
        let cat2 = mgr2.lock_catalog();
        assert!(cat2.cards.iter().any(|c| c.id == "card.legacy.1"));
        let reloaded = cat2.sessions.iter().find(|s| s.id == sess.id).unwrap();
        assert_eq!(reloaded.title, "Split Persisted Session");
        drop(cat2);

        let _ = std::fs::remove_dir_all(&root);
    }
}
