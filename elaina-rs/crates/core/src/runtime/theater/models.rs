//! Theater data models, session story-tree helpers, split-storage metadata, and turn-flight structs.

use super::*;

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
    pub stage_turn: TheaterTurn,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stat_data: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_tables: Option<Vec<TheaterMemoryTable>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variables: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lorebook_state: Option<LorebookTemporalState>,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub extra: serde_json::Map<String, Value>,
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
        let mut pending_user_extra: serde_json::Map<String, Value> = serde_json::Map::new();
        for turn in &self.turns {
            if turn.role == "user" {
                pending_user = turn
                    .user_input
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned);
                pending_user_extra = turn.extra.clone();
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
                    extra: std::mem::take(&mut pending_user_extra),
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
                    extra: node.extra.clone(),
                    created_at: node.created_at.clone(),
                });
            }
            let mut stage = node.stage_turn;
            if stage.extra.is_empty() && node.user_input.is_none() && !node.extra.is_empty() {
                stage.extra = node.extra;
            }
            out.push(stage);
        }
        out
    }

    /// Resolve the active branch's manual/AI story summary by walking ancestors from `leaf_id`.
    /// Falls back to legacy `session.story_summary` ONLY when `branch_summaries` is empty so
    /// rewinding/branching never leaks another timeline's summary.
    pub fn resolve_branch_story_summary(&self, leaf_id: Option<&str>) -> String {
        if self.branch_summaries.is_empty() {
            return self.story_summary.clone();
        }
        for node in self.path_to_node(leaf_id).into_iter().rev() {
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
    /// inherit a foreign anchor.
    pub fn resolve_history_window_anchor<'a>(
        &'a self,
        ordered_stage_node_ids: &[&str],
    ) -> Option<&'a str> {
        if ordered_stage_node_ids.is_empty() {
            return None;
        }
        for nid in ordered_stage_node_ids.iter().rev() {
            if let Some(anchor) = self.branch_history_window_anchors.get(*nid) {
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
    pub fn set_branch_history_window_anchor(&mut self, anchor: Option<String>) {
        self.history_window_anchor_node_id = anchor.clone();
        if let Some(leaf_id) = self.active_leaf_id.clone() {
            match anchor {
                Some(a) if !a.trim().is_empty() => {
                    self.branch_history_window_anchors.insert(leaf_id, a);
                }
                _ => {
                    self.branch_history_window_anchors.remove(&leaf_id);
                }
            }
        }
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

    /// Resolve the active branch's dynamic persona dossier state by walking ancestry from
    /// `leaf_id` back to root (nearest ancestor snapshot). Divergent branches never leak.
    pub fn resolve_branch_persona_state(&self, leaf_id: Option<&str>) -> TheaterBranchPersonaState {
        if self.branch_persona_dossiers.is_empty() {
            return TheaterBranchPersonaState::default();
        }
        for node in self.path_to_node(leaf_id).into_iter().rev() {
            if let Some(state) = self.branch_persona_dossiers.get(&node.id) {
                return state.clone();
            }
        }
        if let Some(lid) = leaf_id {
            if let Some(state) = self.branch_persona_dossiers.get(lid) {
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
        if !self.branch_summaries.is_empty() {
            self.story_summary = self.resolve_branch_story_summary(self.active_leaf_id.as_deref());
        }
        let ordered_ids: Vec<&str> = path.iter().map(|n| n.id.as_str()).collect();
        if !self.branch_history_window_anchors.is_empty() || self.history_window_anchor_node_id.is_some() {
            self.history_window_anchor_node_id = self
                .resolve_history_window_anchor(&ordered_ids)
                .map(ToOwned::to_owned);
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

pub(super) fn safe_entity_filename(id: &str) -> String {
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

pub(super) fn write_atomic_compact_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec(value)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[derive(Debug, Default)]
pub(super) struct SplitStorageTracker {
    pub(super) migrated: bool,
    pub(super) meta_hash: Option<u64>,
    pub(super) card_hashes: std::collections::HashMap<String, (String, u64)>,
    pub(super) session_hashes: std::collections::HashMap<String, (String, u64)>,
    pub(super) preset_hashes: std::collections::HashMap<String, (String, u64)>,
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
    pub(super) card_render_mode_prefs: &'a BTreeMap<String, TheaterRenderMode>,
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
            card_order: catalog.cards.iter().map(|c| c.id.as_str()).collect(),
            session_order: catalog.sessions.iter().map(|s| s.id.as_str()).collect(),
            preset_order: catalog.presets.iter().map(|p| p.id.as_str()).collect(),
            active_preset_id: &catalog.active_preset_id,
            worldbooks: &catalog.worldbooks,
            regex_scripts: &catalog.regex_scripts,
            model_profiles: &catalog.model_profiles,
            personas: &catalog.personas,
            default_persona_id: &catalog.default_persona_id,
            card_persona_prefs: &catalog.card_persona_prefs,
            card_worldbook_prefs: &catalog.card_worldbook_prefs,
            card_render_mode_prefs: &catalog.card_render_mode_prefs,
            card_gallery_dirs: &catalog.card_gallery_dirs,
            inject_typography_guide: catalog.inject_typography_guide,
            card_vars: &catalog.card_vars,
            global_vars: &catalog.global_vars,
            subscriptions: &catalog.subscriptions,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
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
    #[serde(default)]
    pub(super) presets: Vec<TheaterPreset>,
    #[serde(default)]
    pub(super) active_preset_id: Option<String>,
    #[serde(default)]
    pub(super) worldbooks: Vec<Worldbook>,
    #[serde(default)]
    pub(super) regex_scripts: Vec<RegexScript>,
    #[serde(default)]
    pub(super) model_profiles: Vec<TheaterModelProfile>,
    #[serde(default)]
    pub(super) personas: Vec<UserPersona>,
    #[serde(default)]
    pub(super) default_persona_id: Option<String>,
    #[serde(default)]
    pub(super) card_persona_prefs: BTreeMap<String, TheaterCardPersonaPref>,
    #[serde(default)]
    pub(super) card_worldbook_prefs: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub(super) card_render_mode_prefs: BTreeMap<String, TheaterRenderMode>,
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

pub(super) fn fallback_extract_tool_call_text(calls: &[Value]) -> String {
    let mut parts = Vec::new();
    for call in calls {
        let raw_args = call
            .get("arguments")
            .or_else(|| call.pointer("/function/arguments"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(raw_args) {
            for (key, tag) in [
                ("think_nya", Some("think_nya")),
                ("game_content", Some("game")),
                ("game", Some("game")),
                ("story_body", Some("game")),
                ("content", None),
                ("extra", None),
                ("options", Some("options")),
                ("summary", Some("summary")),
                ("comment", Some("comment")),
            ] {
                if let Some(val) = map.get(key).and_then(Value::as_str) {
                    let wrapped = wrap_fallback_tool_field(val, tag);
                    if !wrapped.is_empty() {
                        parts.push(wrapped);
                    }
                }
            }
        } else if !raw_args.trim().is_empty() {
            parts.push(raw_args.trim().to_string());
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
}

pub(super) struct CachedPreparedTurn {
    pub session_id: String,
    pub mode: String,
    pub assembled: crate::service::performance::AssembledPrompt,
    pub local_vars: BTreeMap<String, String>,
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

    if prep.is_none()
        && !defer
        && storage_mutations.is_empty()
        && chat_metadata_update.is_none()
        && chat_extra_updates.is_empty()
        && prepare_token.is_none()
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
        let reasoning_effort = obj
            .get("reasoning_effort")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let stop: Vec<String> = obj
            .get("stop")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        if tools.is_some()
            || tool_choice.is_some()
            || tool_config.is_some()
            || response_format.is_some()
            || json_schema.is_some()
            || reasoning_effort.is_some()
            || !stop.is_empty()
        {
            out.extras = Some(TheaterRequestExtras {
                tools,
                tool_choice,
                tool_config,
                response_format,
                json_schema,
                reasoning_effort,
                stop,
            });
        }
    }
    Some(out)
}

pub(super) struct PendingSendFinalization {
    pub(super) session_id: String,
    pub(super) preset_id: String,
    pub(super) user_text: String,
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
    pub(super) local_vars: BTreeMap<String, String>,
    pub(super) initial_global_vars: BTreeMap<String, String>,
    pub(super) global_vars: BTreeMap<String, String>,
    pub(super) chat_metadata_update: Option<serde_json::Map<String, Value>>,
    pub(super) chat_extra_updates: BTreeMap<String, serde_json::Map<String, Value>>,
    pub(super) next_history_window_anchor_node_id: Option<String>,
    pub(super) lorebook_state: LorebookTemporalState,
    pub(super) merged_regex: Vec<RegexScript>,
    pub(super) final_trace: PromptAssemblyTrace,
    pub(super) lore_matched_count: usize,
    pub(super) prompt_chars: usize,
    pub(super) reasoning_raw: String,
    pub(super) latest_usage: Option<Value>,
    pub(super) ttft_ms: u64,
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
    pub(super) local_vars: BTreeMap<String, String>,
    pub(super) initial_global_vars: BTreeMap<String, String>,
    pub(super) global_vars: BTreeMap<String, String>,
    pub(super) chat_metadata_update: Option<serde_json::Map<String, Value>>,
    pub(super) chat_extra_updates: BTreeMap<String, serde_json::Map<String, Value>>,
    pub(super) next_history_window_anchor_node_id: Option<String>,
    pub(super) lorebook_state: LorebookTemporalState,
    pub(super) merged_regex: Vec<RegexScript>,
    pub(super) final_trace: PromptAssemblyTrace,
    pub(super) prompt_chars: usize,
    pub(super) reasoning_raw: String,
    pub(super) latest_usage: Option<Value>,
    pub(super) ttft_ms: u64,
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

