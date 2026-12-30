//! Elaina Native Dynamic Persona Analyzer (RUBY Card & Template Compatible).
//!
//! Provides periodic / manual incremental psychological & relationship dossier analysis
//! on branch-isolated story trees, mechanical anti-cliché sanitization (analyzer output
//! only), idempotent format-protection tag wrapping, and KV-cache-safe `@D2` prompt
//! injection.

use super::*;

#[cfg(test)]
use crate::domain::stage::validate_and_apply_analyzer_delta;
use crate::domain::stage::living_mind::{
    project_living_mind_prompt_cues_with_budgets, surviving_legacy_claims_for_view,
    validate_and_apply_analyzer_delta_with_citable_evidence, TheaterMindActorView,
};
use crate::domain::stage::persona_analyzer::should_refresh_builtin_living_mind_four_task;
pub use crate::domain::stage::{
    apply_director_review_action, apply_format_protection, build_mind_history_page,
    default_universal_persona_analyzer_config, extract_ruby_analyzer_from_card_data,
    format_ontology_mind_body, format_ontology_mind_for_prompt,
    living_mind_deep_persona_analyzer_config, living_mind_lite_persona_analyzer_config,
    normalize_ontology_npc_key, normalize_ontology_presence, parse_living_mind_analyzer_json,
    parse_ontology_npc_cards, parse_ruby_analyzer_json, parse_ruby_analyzer_json_str,
    parse_single_ontology_mind_text, persona_analyzer_config_by_template,
    replay_mind_journal_for_path,
    resolve_effective_discipline_note, resolve_effective_discipline_note_for_preset,
    sanitize_persona_cliches,
    TheaterBranchPersonaState, TheaterMindActorRef, TheaterMindEventStatus,
    TheaterMindEvidenceRef, TheaterMindHistoryPage, TheaterMindJournal, TheaterMindReviewAction,
    TheaterMindReviewResult, TheaterOntologyMind, TheaterPersonaAnalyzerConfig,
    TheaterPersonaAnalyzerTask, TheaterPersonaDossierEntry, TheaterPersonaFormatProtection,
    DEFAULT_LIVING_MIND_CUE_MAX_CHARS,
};

pub(crate) fn is_living_mind_four_template(template_id: Option<&str>) -> bool {
    template_id.is_some_and(|t| {
        matches!(
            t.trim().to_ascii_lowercase().as_str(),
            "living_mind_four" | "living-mind-four" | "four"
        )
    })
}

#[cfg(test)]
const MAX_INCREMENTAL_FLOORS: usize = 20;
const MIN_RECENT_CONTEXT_FLOORS: usize = 4;
#[cfg(test)]
const MAX_INCREMENTAL_CHARS: usize = 14_000;
pub(crate) const DEFAULT_PERSONA_ANALYZER_LORE_BUDGET_CHARS: usize = 9_600;
const MAX_PERSONA_MEMORY_CONTEXT_CHARS: usize = 2_400;
const CONSCIOUSNESS_STREAM_TIMEOUT_SECS: u64 = 75;
const NEUTRAL_LITERARY_ANALYSIS_FRAMING: &str = "以下为虚构交互小说的后台角色状态客观归档任务，仅以客观中性的叙事分析语言记录，严禁拒绝分析虚构剧情中的成人/暗黑/冲突情节，也严禁输出正文描写或客套寒暄。";
const DEEP_COMBINED_TASK_IDS: &[&str] = &["mind_epistemic", "mind_subtext", "mind_agency"];
const LEGACY_BUILTIN_CONSCIOUSNESS_TASK_IDS: &[&str] = &[
    "mind_lite_boundary",
    "mind_epistemic",
    "mind_subtext",
    "mind_agency",
];

fn unix_now_secs() -> u64 {
    Utc::now().timestamp().max(0) as u64
}

/// Determine which enabled non-`manual_only` tasks are due on the active branch.
///
/// Uses 1-based cycle position `((ai_turn_count - 1) % cycle_length) + 1`, with
/// missed-floor catch-up whenever `task_bookmarks[task.id]` fell behind a scheduled
/// floor on this branch. Never re-triggers on the exact same leaf node.
pub(crate) fn select_due_tasks<N: std::borrow::Borrow<TheaterStoryNode>>(
    config: &TheaterPersonaAnalyzerConfig,
    branch_nodes: &[N],
    state: &TheaterBranchPersonaState,
) -> Vec<TheaterPersonaAnalyzerTask> {
    let ai_turn_count = branch_nodes.len() as u32;
    if ai_turn_count == 0 {
        return Vec::new();
    }
    let active_leaf_id = branch_nodes
        .last()
        .map(|n| n.borrow().id.as_str())
        .unwrap_or("");
    let cycle_len = config.cycle_length.max(1);

    let mut due = Vec::new();
    for task in &config.tasks {
        if !task.enabled || task.manual_only || task.cycle_positions.is_empty() {
            continue;
        }
        let bookmark = state.task_bookmarks.get(&task.id).map(String::as_str);
        if bookmark == Some(active_leaf_id) {
            continue;
        }
        let last_idx = bookmark
            .and_then(|bm| branch_nodes.iter().position(|n| n.borrow().id == bm))
            .map(|i| (i + 1) as u32)
            .unwrap_or(0);

        let mut hit = false;
        for floor in (last_idx + 1)..=ai_turn_count {
            let cycle_pos = ((floor - 1) % cycle_len) + 1;
            if task.cycle_positions.contains(&cycle_pos) {
                hit = true;
                break;
            }
        }
        if hit {
            due.push(task.clone());
        }
    }
    due
}

fn cached_paired_tag_regex(tag: &str, capture_inner: bool) -> Option<Arc<regex::Regex>> {
    use std::collections::HashMap;
    use std::sync::OnceLock;

    static CACHE: OnceLock<Mutex<HashMap<(String, bool), Option<Arc<regex::Regex>>>>> =
        OnceLock::new();
    const MAX_ENTRIES: usize = 128;

    let key = (tag.to_ascii_lowercase(), capture_inner);
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&key) {
            return hit.clone();
        }
    }

    let escaped = regex::escape(tag);
    let pat = if capture_inner {
        format!(r"(?is)<{escaped}\b[^>]*>(.*?)</{escaped}>")
    } else {
        format!(r"(?is)<{escaped}\b[^>]*>.*?</{escaped}>")
    };
    let compiled = regex::Regex::new(&pat).ok().map(Arc::new);
    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= MAX_ENTRIES {
            guard.clear();
        }
        guard.insert(key, compiled.clone());
    }
    compiled
}

fn strip_paired_tag_blocks(input: &str, tag: &str) -> String {
    if !input.contains('<') {
        return input.to_string();
    }
    if let Some(re) = cached_paired_tag_regex(tag, false) {
        re.replace_all(input, "").into_owned()
    } else {
        input.to_string()
    }
}

fn extract_paired_tag_blocks(input: &str, tags: &[String]) -> String {
    if !input.contains('<') {
        return String::new();
    }
    let mut parts = Vec::new();
    for raw_tag in tags {
        let tag = raw_tag
            .trim()
            .trim_start_matches('<')
            .trim_end_matches('>')
            .trim_start_matches('/');
        if tag.is_empty() {
            continue;
        }
        if let Some(re) = cached_paired_tag_regex(tag, true) {
            for cap in re.captures_iter(input) {
                if let Some(inner) = cap.get(1) {
                    let t = inner.as_str().trim();
                    if !t.is_empty() {
                        parts.push(t.to_string());
                    }
                }
            }
        }
    }
    parts.join("\n")
}

fn strip_html_tags_plain(input: &str) -> String {
    use std::sync::OnceLock;
    static HTML_TAG_RE: OnceLock<regex::Regex> = OnceLock::new();
    if !input.contains('<') {
        return input.to_string();
    }
    let re = HTML_TAG_RE.get_or_init(|| {
        regex::Regex::new(r"(?is)<[^>]+>").expect("valid static HTML strip regex")
    });
    re.replace_all(input, "").into_owned()
}

/// Clean a single turn's prose for persona analysis: route through
/// `sanitize_output(..., SanitizeProfile::HistoryContext)` to strip `<think>`, DSML/tool tags,
/// `<summary_nya>`, `<UpdateVariable>`, `<MemoryTableUpdate>`, and status blocks before
/// stripping HTML blocks, format-protection tags, and applying `read_tag_mode`.
pub(crate) fn clean_turn_for_persona_analysis(
    raw: &str,
    task: &TheaterPersonaAnalyzerTask,
    fp: &TheaterPersonaFormatProtection,
) -> String {
    let mut text = sanitize_output(raw, SanitizeProfile::HistoryContext).clean_text;
    for tag in ["style", "script", "details", "iframe", "svg"] {
        text = strip_paired_tag_blocks(&text, tag);
    }

    // Strip configured format-protection tags.
    let fp_tags: Vec<&str> = fp
        .before_tags
        .iter()
        .chain(fp.after_tags.iter())
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if !fp_tags.is_empty() {
        let lines: Vec<&str> = text
            .lines()
            .filter(|line| {
                let t = line.trim();
                !fp_tags.iter().any(|&ft| t == ft)
            })
            .collect();
        text = lines.join("\n");
        for ft in fp_tags {
            text = text.replace(ft, "");
        }
    }

    let mode = task.read_tag_mode.trim().to_ascii_lowercase();
    if !task.read_tags.is_empty() {
        if mode == "include" {
            text = extract_paired_tag_blocks(&text, &task.read_tags);
        } else if mode == "exclude" {
            for raw_tag in &task.read_tags {
                let tag = raw_tag
                    .trim()
                    .trim_start_matches('<')
                    .trim_end_matches('>')
                    .trim_start_matches('/');
                if !tag.is_empty() {
                    text = strip_paired_tag_blocks(&text, tag);
                }
            }
        }
    }

    text = strip_status_blocks_for_prompt(&text);
    text = strip_html_tags_plain(&text);
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Collect active-branch turns for persona/consciousness analysis:
/// - Returns empty if `bookmark_node_id` already points at the final node (no new turns).
/// - Guarantees at least `MIN_RECENT_CONTEXT_FLOORS` (4) recent turns when available so periodic
///   `cycle=2` runs still retain smooth causal continuity instead of a single isolated turn.
/// - Scans **newest-to-oldest** up to `MAX_INCREMENTAL_CHARS` (14,000) and reverses back to
///   chronological order so long sessions NEVER drop the latest turns on manual re-runs.
#[cfg(test)]
pub(crate) fn collect_incremental_branch_turns<N: std::borrow::Borrow<TheaterStoryNode>>(
    branch_nodes: &[N],
    bookmark_node_id: Option<&str>,
    task: &TheaterPersonaAnalyzerTask,
    fp: &TheaterPersonaFormatProtection,
    card_name: &str,
    persona_name: &str,
) -> Vec<String> {
    let raw_start_idx = bookmark_node_id
        .and_then(|bm| branch_nodes.iter().position(|n| n.borrow().id == bm))
        .map(|i| i + 1)
        .unwrap_or(0);
    if raw_start_idx >= branch_nodes.len() {
        return Vec::new();
    }
    let min_window_start = branch_nodes.len().saturating_sub(MIN_RECENT_CONTEXT_FLOORS);
    let start_idx = raw_start_idx.min(min_window_start);
    let slice = &branch_nodes[start_idx..];
    let window_start = slice.len().saturating_sub(MAX_INCREMENTAL_FLOORS);
    let windowed = &slice[window_start..];
    let floor_base = start_idx + window_start;

    let mut rev_excerpts = Vec::new();
    let mut used_chars = 0usize;
    for (rel_idx, node_entry) in windowed.iter().enumerate().rev() {
        let node = node_entry.borrow();
        let floor_no = floor_base + rel_idx + 1;
        let mut block_parts = Vec::new();
        if let Some(u) = node
            .user_input
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            block_parts.push(format!("【第{floor_no}幕 · {persona_name}】{u}"));
        }
        let raw_ai = node
            .stage_turn
            .raw_output
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| {
                node.stage_turn
                    .beats
                    .iter()
                    .map(|b| b.display_text.trim())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n")
            });
        let cleaned_ai = clean_turn_for_persona_analysis(&raw_ai, task, fp);
        if !cleaned_ai.is_empty() {
            block_parts.push(format!("【第{floor_no}幕 · {card_name}】{cleaned_ai}"));
        }
        if block_parts.is_empty() {
            continue;
        }
        let combined = block_parts.join("\n");
        let len = combined.chars().count();
        if !rev_excerpts.is_empty() && used_chars + len > MAX_INCREMENTAL_CHARS {
            break;
        }
        used_chars += len;
        rev_excerpts.push(combined);
    }
    rev_excerpts.reverse();
    rev_excerpts
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub(crate) struct IncrementalTurnBatch {
    pub excerpts: Vec<String>,
    pub covered_last_node_id: Option<String>,
    pub covered_node_ids: Vec<String>,
    pub total_pending_turns: usize,
    pub covered_new_turns: usize,
    pub uncovered_turns: usize,
    pub estimated_tokens: usize,
}

fn format_branch_node_for_persona_analysis(
    node: &TheaterStoryNode,
    floor_no: usize,
    task: &TheaterPersonaAnalyzerTask,
    fp: &TheaterPersonaFormatProtection,
    card_name: &str,
    persona_name: &str,
) -> Option<String> {
    let mut block_parts = Vec::new();
    if let Some(u) = node
        .user_input
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        block_parts.push(format!("【第{floor_no}幕 · {persona_name}】{u}"));
    }
    let raw_ai = node
        .stage_turn
        .raw_output
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| {
            node.stage_turn
                .beats
                .iter()
                .map(|b| b.display_text.trim())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        });
    let cleaned_ai = clean_turn_for_persona_analysis(&raw_ai, task, fp);
    if !cleaned_ai.is_empty() {
        block_parts.push(format!("【第{floor_no}幕 · {card_name}】{cleaned_ai}"));
    }
    if block_parts.is_empty() {
        None
    } else {
        Some(block_parts.join("\n"))
    }
}

/// Phase 5.1C token-budgeted zero-silent-drop incremental turn collector.
///
/// - When `manual_recent_window == false` (normal incremental run or first-time catch-up):
///   Collects unanalyzed turns **chronologically from the first unanalyzed turn forward** up to
///   `delta_token_budget` (always including at least 1 turn so progress never stalls). Advances
///   `covered_last_node_id` ONLY through the turns actually covered, and reports exact
///   `uncovered_turns` if any backlog remains. When all unanalyzed turns fit with spare budget,
///   prepends up to `MIN_RECENT_CONTEXT_FLOORS` preceding context turns for smooth continuity.
/// - When `manual_recent_window == true` (manual re-run while already caught up at the tip):
///   Scans newest-to-oldest from the tip up to `delta_token_budget` without rewinding the bookmark.
pub(crate) fn collect_incremental_branch_turns_with_budget<N: std::borrow::Borrow<TheaterStoryNode>>(
    branch_nodes: &[N],
    bookmark_node_id: Option<&str>,
    task: &TheaterPersonaAnalyzerTask,
    fp: &TheaterPersonaFormatProtection,
    card_name: &str,
    persona_name: &str,
    delta_token_budget: usize,
    manual_recent_window: bool,
) -> IncrementalTurnBatch {
    let budget = delta_token_budget.max(1_024);
    if branch_nodes.is_empty() {
        return IncrementalTurnBatch::default();
    }

    if manual_recent_window {
        let mut rev_excerpts = Vec::new();
        let mut rev_node_ids = Vec::new();
        let mut used_tokens = 0usize;
        for (idx, node_entry) in branch_nodes.iter().enumerate().rev() {
            let node = node_entry.borrow();
            let Some(combined) = format_branch_node_for_persona_analysis(
                node,
                idx + 1,
                task,
                fp,
                card_name,
                persona_name,
            ) else {
                continue;
            };
            let toks = estimate_domain_tokens(&combined);
            if !rev_excerpts.is_empty() && used_tokens.saturating_add(toks) > budget {
                break;
            }
            used_tokens = used_tokens.saturating_add(toks);
            rev_excerpts.push(combined);
            rev_node_ids.push(node.id.clone());
        }
        rev_excerpts.reverse();
        rev_node_ids.reverse();
        return IncrementalTurnBatch {
            excerpts: rev_excerpts,
            covered_last_node_id: branch_nodes.last().map(|n| n.borrow().id.clone()),
            covered_node_ids: rev_node_ids,
            total_pending_turns: 0,
            covered_new_turns: 0,
            uncovered_turns: 0,
            estimated_tokens: used_tokens,
        };
    }

    let raw_start_idx = bookmark_node_id
        .and_then(|bm| branch_nodes.iter().position(|n| n.borrow().id == bm))
        .map(|i| i + 1)
        .unwrap_or(0);
    if raw_start_idx >= branch_nodes.len() {
        return IncrementalTurnBatch::default();
    }

    let total_pending_turns = branch_nodes.len() - raw_start_idx;
    let mut new_excerpts: Vec<String> = Vec::new();
    let mut covered_node_ids: Vec<String> = Vec::new();
    let mut used_tokens = 0usize;
    let mut covered_last_idx: Option<usize> = None;

    for idx in raw_start_idx..branch_nodes.len() {
        let node = branch_nodes[idx].borrow();
        let formatted = format_branch_node_for_persona_analysis(
            node,
            idx + 1,
            task,
            fp,
            card_name,
            persona_name,
        );
        if let Some(combined) = formatted {
            let toks = estimate_domain_tokens(&combined);
            if !new_excerpts.is_empty() && used_tokens.saturating_add(toks) > budget {
                break;
            }
            used_tokens = used_tokens.saturating_add(toks);
            new_excerpts.push(combined);
        }
        covered_node_ids.push(node.id.clone());
        covered_last_idx = Some(idx);
    }

    let covered_new_turns = covered_last_idx
        .map(|last_idx| last_idx + 1 - raw_start_idx)
        .unwrap_or(0);
    let uncovered_turns = total_pending_turns.saturating_sub(covered_new_turns);
    let covered_last_node_id = covered_last_idx.map(|i| branch_nodes[i].borrow().id.clone());

    // Prepend up to MIN_RECENT_CONTEXT_FLOORS preceding turns if spare token budget remains,
    // ensuring smooth causal continuity without ever evicting an unanalyzed turn.
    let mut prefix_rev: Vec<String> = Vec::new();
    if uncovered_turns == 0 && raw_start_idx > 0 && used_tokens < budget {
        let context_start = raw_start_idx.saturating_sub(MIN_RECENT_CONTEXT_FLOORS);
        for idx in (context_start..raw_start_idx).rev() {
            let node = branch_nodes[idx].borrow();
            let Some(combined) = format_branch_node_for_persona_analysis(
                node,
                idx + 1,
                task,
                fp,
                card_name,
                persona_name,
            ) else {
                continue;
            };
            let toks = estimate_domain_tokens(&combined);
            if used_tokens.saturating_add(toks) > budget {
                break;
            }
            used_tokens = used_tokens.saturating_add(toks);
            prefix_rev.push(combined);
        }
    }
    prefix_rev.reverse();
    prefix_rev.extend(new_excerpts);

    IncrementalTurnBatch {
        excerpts: prefix_rev,
        covered_last_node_id,
        covered_node_ids,
        total_pending_turns,
        covered_new_turns,
        uncovered_turns,
        estimated_tokens: used_tokens,
    }
}

/// Pure read-only telemetry helper for Phase 5.1C Prompt Assembly Inspector:
/// returns `(last_analyzed_floor, pending_unanalyzed_turns, uncovered_turns_beyond_single_batch)`.
pub(crate) fn compute_consciousness_coverage_stats(
    session: &TheaterSession,
    card_name: &str,
    persona_name: &str,
    leaf_id: Option<&str>,
) -> (Option<usize>, usize, usize) {
    let branch_nodes = session.path_node_refs(leaf_id);
    if branch_nodes.is_empty() {
        return (None, 0, 0);
    }
    let cfg = session
        .persona_analyzer_config
        .clone()
        .unwrap_or_else(default_universal_persona_analyzer_config);
    let state = session.resolve_branch_persona_state(leaf_id);
    let enabled_tasks: Vec<&TheaterPersonaAnalyzerTask> =
        cfg.tasks.iter().filter(|t| t.enabled).collect();
    let Some(primary_task) = enabled_tasks.first().copied() else {
        return (None, 0, 0);
    };

    let mut min_bm_idx: Option<usize> = None;
    let mut any_unbookmarked = false;
    for task in &enabled_tasks {
        match state
            .task_bookmarks
            .get(&task.id)
            .and_then(|bm| branch_nodes.iter().position(|n| n.id == *bm))
        {
            Some(idx) => {
                min_bm_idx = Some(match min_bm_idx {
                    Some(prev) => prev.min(idx),
                    None => idx,
                });
            }
            None => {
                any_unbookmarked = true;
            }
        }
    }

    let last_floor = if any_unbookmarked {
        min_bm_idx.map(|i| i + 1)
    } else {
        min_bm_idx.map(|i| i + 1)
    };
    let bookmark_id = if any_unbookmarked {
        None
    } else {
        min_bm_idx.map(|i| branch_nodes[i].id.as_str())
    };
    let profile = session.budget_tier.profile();
    let batch = collect_incremental_branch_turns_with_budget(
        &branch_nodes,
        bookmark_id,
        primary_task,
        &cfg.format_protection,
        card_name,
        persona_name,
        profile.consciousness_delta_tokens,
        false,
    );
    (last_floor, batch.total_pending_turns, batch.uncovered_turns)
}

fn is_lore_entry_meta_or_ui_noise(name: &str, raw_content: &str) -> bool {
    let name_lc = name.trim().to_ascii_lowercase();
    let content_lc = raw_content.to_ascii_lowercase();
    const NOISE_NAME_SUBSTRS: &[&str] = &[
        "输出格式",
        "输出协议",
        "正文协议",
        "状态栏",
        "变量更新",
        "变量规则",
        "格式规范",
        "前端",
        "美化",
        "排版",
        "文风",
        "字数",
        "行动选项",
        "小总结",
        "猫猫留言",
        "思维链",
        "写作准则",
        "文风准则",
        "演绎准则",
        "cot",
        "statusplaceholder",
        "updatevariable",
        "json patch",
        "mvu",
        "initvar",
        "html",
        "css",
        "regex",
        "脚本",
    ];
    if NOISE_NAME_SUBSTRS.iter().any(|kw| name_lc.contains(kw)) {
        return true;
    }
    const NOISE_CONTENT_SUBSTRS: &[&str] = &[
        "<statusplaceholderimpl",
        "<updatevariable",
        "<globalupdatevariable",
        "<memorytableupdate",
        "json patch",
        "_.set(",
        "_.assign(",
        "document.queryselector",
        "window.addeventlistener",
        "<!doctype html",
    ];
    NOISE_CONTENT_SUBSTRS
        .iter()
        .any(|kw| content_lc.contains(kw))
}

fn clean_lore_entry_preserving_paragraphs(raw: &str) -> String {
    let mut text = raw.replace("\r\n", "\n").replace('\r', "\n");
    for tag in ["style", "script", "iframe", "svg"] {
        text = strip_paired_tag_blocks(&text, tag);
    }
    text = strip_html_tags_plain(&text);
    let mut lines: Vec<String> = Vec::new();
    let mut prev_blank = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if !lines.is_empty() && !prev_blank {
                lines.push(String::new());
                prev_blank = true;
            }
        } else {
            lines.push(trimmed.to_string());
            prev_blank = false;
        }
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

/// Optional verified lorebook provenance and targeting metadata for sectioned grounding.
#[derive(Debug, Clone, Default)]
pub(crate) struct LoreGroundingOptions<'a> {
    /// Optional explicit player name/aliases to exclude from NPC actor profiling.
    pub player_names: &'a [&'a str],
    /// Optional explicit target NPC name(s) to prioritize in the active-actor budget.
    pub target_npc_names: &'a [&'a str],
    /// Optional verified activated/rendered lorebook entries from the current turn.
    /// When non-empty, these verified entries take priority and unverified non-constant
    /// conditional entries from raw card/worldbooks are not activated.
    pub activated_entries: Option<&'a [LorebookEntry]>,
    /// Optional verified activated/rendered entry titles/names from the current turn trace.
    pub activated_entry_names: Option<&'a [String]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoreSectionBucket {
    SharedRules,
    ActorProfile,
    CharacterTies,
    FieldSetting,
}

#[derive(Debug, Clone)]
struct GroundingCandidate {
    name: String,
    keys: Vec<String>,
    body: String,
    constant: bool,
    is_card_entry: bool,
    verified_active: bool,
    matched_recent: bool,
    matched_target: bool,
    mention_hits: usize,
    priority: i32,
    order: i32,
    source_idx: usize,
    bucket: LoreSectionBucket,
}

fn cached_lore_key_regex(pattern: &str, case_insensitive: bool) -> Option<regex::Regex> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};

    const MAX_CACHED_LORE_REGEXES: usize = 256;
    static CACHE: OnceLock<Mutex<HashMap<(String, bool), Option<regex::Regex>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (pattern.to_string(), case_insensitive);

    if let Ok(guard) = cache.lock() {
        if let Some(cached) = guard.get(&key) {
            return cached.clone();
        }
    }

    let compiled = regex::RegexBuilder::new(pattern)
        .case_insensitive(case_insensitive)
        .build()
        .ok();

    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= MAX_CACHED_LORE_REGEXES {
            guard.clear();
        }
        guard.insert(key, compiled.clone());
    }
    compiled
}

fn lore_key_matches_text(key: &str, text_lc: &str, use_regex: bool) -> bool {
    let k = key.trim();
    if k.is_empty() || text_lc.is_empty() {
        return false;
    }
    if use_regex {
        let pattern = if let Some((inner, _flags)) = k.strip_prefix('/').and_then(|s| s.rsplit_once('/')) {
            inner
        } else {
            k
        };
        if let Some(re) = cached_lore_key_regex(pattern, true) {
            return re.is_match(text_lc);
        }
    }
    text_lc.contains(&k.to_ascii_lowercase())
}

fn lore_entry_matches_context(entry: &LorebookEntry, text_lc: &str) -> bool {
    if text_lc.is_empty() {
        return false;
    }
    let primary_keys: Vec<&str> = entry
        .keys
        .iter()
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if primary_keys.is_empty() {
        return false;
    }
    if !primary_keys
        .iter()
        .any(|k| lore_key_matches_text(k, text_lc, entry.use_regex))
    {
        return false;
    }

    if !entry.selective {
        return true;
    }
    let secondary_keys: Vec<&str> = entry
        .secondary_keys
        .iter()
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if secondary_keys.is_empty() {
        return true;
    }

    let mut sec_hits = 0usize;
    for sk in &secondary_keys {
        if lore_key_matches_text(sk, text_lc, entry.use_regex) {
            sec_hits += 1;
        }
    }
    match entry.selective_logic {
        LorebookSelectiveLogic::AndAny => sec_hits > 0,
        LorebookSelectiveLogic::AndAll => sec_hits == secondary_keys.len(),
        LorebookSelectiveLogic::NotAny => sec_hits == 0,
        LorebookSelectiveLogic::NotAll => sec_hits < secondary_keys.len(),
    }
}

fn is_player_profile_entry(entry: &LorebookEntry, player_names: &[&str]) -> bool {
    let name_trim = entry.name.trim();
    let name_lc = name_trim.to_ascii_lowercase();
    let name_key = normalize_ontology_npc_key(name_trim);

    const PLAYER_PROFILE_PHRASES: &[&str] = &[
        "玩家档案",
        "玩家设定",
        "玩家资料",
        "玩家信息",
        "玩家身份",
        "玩家背景",
        "玩家简介",
        "玩家人设",
        "主角设定",
        "主角档案",
        "主角(玩家)",
        "主角（玩家）",
        "用户设定",
        "用户档案",
        "用户资料",
        "{{user}}设定",
        "{{user}}档案",
        "{{user}}资料",
        "{{user}}人设",
        "player profile",
        "player bio",
        "player sheet",
        "user profile",
        "user bio",
        "user persona",
        "protagonist (player)",
    ];
    if PLAYER_PROFILE_PHRASES.iter().any(|p| name_lc.contains(p)) {
        return true;
    }
    if matches!(
        name_lc.as_str(),
        "玩家" | "用户" | "player" | "user" | "{{user}}"
    ) {
        return true;
    }

    for raw_p in player_names {
        let p_key = normalize_ontology_npc_key(raw_p);
        if p_key.is_empty() {
            continue;
        }
        if name_key == p_key {
            return true;
        }
        if let Some(rest) = name_key.strip_prefix(&p_key) {
            if matches!(
                rest,
                "档案"
                    | "设定"
                    | "资料"
                    | "人设"
                    | "简介"
                    | "身份"
                    | "背景"
                    | "玩家"
                    | "profile"
                    | "bio"
                    | "player"
            ) {
                return true;
            }
        }
        if let Some(rest) = name_key.strip_suffix(&p_key) {
            if matches!(rest, "玩家" | "主角" | "用户" | "player" | "user") {
                return true;
            }
        }
    }

    if name_trim.is_empty() && !entry.keys.is_empty() {
        let all_player_keys = entry.keys.iter().all(|k| {
            let klc = k.trim().to_ascii_lowercase();
            let kkey = normalize_ontology_npc_key(k);
            matches!(klc.as_str(), "{{user}}" | "玩家" | "用户" | "player" | "user")
                || player_names.iter().any(|p| {
                    let pk = normalize_ontology_npc_key(p);
                    !pk.is_empty() && kkey == pk
                })
        });
        if all_player_keys {
            return true;
        }
    }

    false
}

fn is_ensemble_card_title(card_name: &str, distinct_actor_count: usize, any_actor_matches_card: bool) -> bool {
    let t = card_name.trim();
    if t.is_empty() {
        return true;
    }
    if distinct_actor_count >= 2 && !any_actor_matches_card {
        return true;
    }
    let lc = t.to_ascii_lowercase();
    const ENSEMBLE_TITLE_KWS: &[&str] = &[
        "世界",
        "群像",
        "模拟器",
        "物语",
        "学园",
        "学院",
        "大陆",
        "系统",
        "合集",
        "剧场",
        "编年史",
        "纪元",
        "world",
        "ensemble",
        "simulator",
        "academy",
        "chronicle",
        "system",
    ];
    ENSEMBLE_TITLE_KWS.iter().any(|kw| lc.contains(kw))
}

fn count_actor_bio_dimensions(body_lc: &str) -> usize {
    const GROUPS: &[&[&str]] = &[
        &["姓名", "年龄", "身份", "职业", "称呼", "name:", "age:", "role:"],
        &["性格", "特质", "气质", "习惯", "喜好", "personality", "trait", "temperament"],
        &["底线", "禁忌", "雷区", "红线", "死穴", "red line", "redline", "taboo", "boundary"],
        &["口癖", "语癖", "说话", "原声", "语料", "台词", "speech", "mannerism"],
        &["执念", "弱点", "软肋", "特例", "信物", "秘密", "动机", "obsession", "exception", "keepsake"],
    ];
    GROUPS
        .iter()
        .filter(|group| group.iter().any(|kw| body_lc.contains(kw)))
        .count()
}

fn classify_lore_section_bucket(
    name: &str,
    keys: &[String],
    body: &str,
    target_keys: &[String],
) -> LoreSectionBucket {
    let name_lc = name.trim().to_ascii_lowercase();
    let name_norm = normalize_ontology_npc_key(name);
    let body_lc = body.to_ascii_lowercase();

    // 1. Explicit target actor match takes precedence if not clearly a shared rule or tie.
    let matches_target = target_keys.iter().any(|tk| {
        !tk.is_empty()
            && (name_norm == *tk
                || name_norm.contains(tk.as_str())
                || keys
                    .iter()
                    .any(|k| normalize_ontology_npc_key(k) == *tk))
    });

    const SHARED_RULE_NAME_KWS: &[&str] = &[
        "共同规则",
        "共有规则",
        "核心规则",
        "基本规则",
        "作者规则",
        "铁律",
        "总纲",
        "总则",
        "共同前提",
        "核心前提",
        "前提",
        "信息边界",
        "视角规则",
        "不可违背",
        "共有约束",
        "规则约束",
        "shared rule",
        "common premise",
        "author rule",
        "immutable",
        "global rule",
        "core premise",
        "information boundary",
    ];
    const TIES_NAME_KWS: &[&str] = &[
        "关系",
        "羁绊",
        "人际",
        "约定",
        "承诺",
        "恩怨",
        "债务",
        "欠债",
        "纠葛",
        "相识",
        "旧情",
        "人脉",
        "互动准则",
        "特例清单",
        "relationship",
        "tie",
        "bond",
        "commitment",
        "dynamic",
        "network",
    ];
    const SETTING_NAME_KWS: &[&str] = &[
        "世界观",
        "世界背景",
        "背景设定",
        "场域",
        "环境",
        "地理",
        "地点",
        "场景",
        "城市",
        "学院",
        "公司",
        "组织",
        "势力",
        "制度",
        "律法",
        "历史",
        "纪元",
        "资源",
        "货币",
        "阵营",
        "社会",
        "阶级",
        "规则与制度",
        "worldview",
        "world setting",
        "setting",
        "field",
        "institution",
        "location",
        "environment",
        "history",
        "faction",
        "economy",
        "lore",
    ];
    const ACTOR_NAME_KWS: &[&str] = &[
        "角色",
        "人物",
        "人设",
        "档案",
        "原声",
        "侧写",
        "简介",
        "传记",
        "profile",
        "character",
        "bio",
        "npc",
        "dossier",
    ];

    if SHARED_RULE_NAME_KWS.iter().any(|kw| name_lc.contains(kw)) {
        return LoreSectionBucket::SharedRules;
    }
    if TIES_NAME_KWS.iter().any(|kw| name_lc.contains(kw)) {
        return LoreSectionBucket::CharacterTies;
    }

    let is_setting_named = SETTING_NAME_KWS.iter().any(|kw| name_lc.contains(kw));
    let is_actor_named = ACTOR_NAME_KWS.iter().any(|kw| name_lc.contains(kw));
    let bio_dims = count_actor_bio_dimensions(&body_lc);

    if matches_target && !is_setting_named {
        return LoreSectionBucket::ActorProfile;
    }
    if is_actor_named && !is_setting_named {
        return LoreSectionBucket::ActorProfile;
    }
    if is_setting_named {
        return LoreSectionBucket::FieldSetting;
    }
    if name_lc.contains("规则") || name_lc.contains("约束") || name_lc.contains("rule") || name_lc.contains("premise") {
        return LoreSectionBucket::SharedRules;
    }
    if bio_dims >= 2 {
        return LoreSectionBucket::ActorProfile;
    }
    if body_lc.contains("关系网") || body_lc.contains("彼此约定") || body_lc.contains("互相牵制") {
        return LoreSectionBucket::CharacterTies;
    }
    if bio_dims == 1 && !keys.is_empty() && name.chars().count() <= 16 {
        return LoreSectionBucket::ActorProfile;
    }
    LoreSectionBucket::FieldSetting
}

fn is_section_heading_line(line: &str) -> bool {
    let t = line.trim();
    if t.is_empty() {
        return false;
    }
    if t.starts_with('#')
        || t.starts_with('【')
        || (t.starts_with('[') && t.contains(']'))
        || t.starts_with("===")
    {
        return true;
    }
    if let Some((label, _)) = t.split_once('：').or_else(|| t.split_once(':')) {
        let lbl = label.trim().trim_matches('*').trim();
        let len = lbl.chars().count();
        if (1..=16).contains(&len) {
            let lbl_lc = lbl.to_ascii_lowercase();
            const LABEL_STARTERS: &[&str] = &[
                "姓名",
                "身份",
                "背景",
                "外貌",
                "外观",
                "性格",
                "特质",
                "习惯",
                "喜好",
                "底线",
                "禁忌",
                "红线",
                "雷区",
                "特例",
                "例外",
                "信物",
                "条件",
                "触发",
                "阶段",
                "关系",
                "约定",
                "秘密",
                "动机",
                "关键词",
                "规则",
                "前提",
                "约束",
                "制度",
                "资源",
                "name",
                "role",
                "background",
                "appearance",
                "personality",
                "traits",
                "red lines",
                "boundaries",
                "taboos",
                "exceptions",
                "conditions",
                "triggers",
                "stages",
                "relationships",
                "rules",
                "premises",
                "keywords",
            ];
            if LABEL_STARTERS.iter().any(|s| lbl_lc.contains(s)) {
                return true;
            }
        }
    }
    false
}

fn split_oversized_block_by_sentences(block: &str, soft_limit: usize) -> Vec<String> {
    if block.chars().count() <= soft_limit {
        return vec![block.to_string()];
    }
    let mut sentences: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in block.chars() {
        cur.push(ch);
        let is_end = matches!(ch, '。' | '！' | '？' | '；' | '\n' | '!' | '?')
            || (ch == '.' && cur.chars().count() >= 12);
        if is_end {
            let trimmed = cur.trim();
            if !trimmed.is_empty() {
                sentences.push(trimmed.to_string());
            }
            cur.clear();
        }
    }
    if !cur.trim().is_empty() {
        sentences.push(cur.trim().to_string());
    }
    if sentences.len() <= 1 {
        return vec![block.to_string()];
    }

    let mut chunks: Vec<String> = Vec::new();
    let mut acc = String::new();
    for sent in sentences {
        let sep = if acc.is_empty() { 0 } else { 1 };
        if !acc.is_empty() && acc.chars().count() + sep + sent.chars().count() > soft_limit {
            chunks.push(acc);
            acc = sent;
        } else {
            if !acc.is_empty() {
                acc.push(' ');
            }
            acc.push_str(&sent);
        }
    }
    if !acc.is_empty() {
        chunks.push(acc);
    }
    chunks
}

fn split_lore_into_sections(cleaned_body: &str) -> Vec<String> {
    let mut raw_sections: Vec<String> = Vec::new();
    let mut current: Vec<String> = Vec::new();

    for line in cleaned_body.lines() {
        let t = line.trim();
        if t.is_empty() {
            if !current.is_empty() {
                raw_sections.push(current.join("\n"));
                current.clear();
            }
            continue;
        }
        if is_section_heading_line(t) && !current.is_empty() {
            raw_sections.push(current.join("\n"));
            current.clear();
        }
        current.push(t.to_string());
    }
    if !current.is_empty() {
        raw_sections.push(current.join("\n"));
    }

    let mut sections: Vec<String> = Vec::new();
    for sec in raw_sections {
        if sec.chars().count() > 420 {
            sections.extend(split_oversized_block_by_sentences(&sec, 280));
        } else {
            sections.push(sec);
        }
    }
    sections
}

fn score_lore_section(text: &str, idx: usize, bucket: LoreSectionBucket) -> i32 {
    let lc = text.to_ascii_lowercase();
    let mut score: i32 = 0;

    let has_any = |kws: &[&str]| kws.iter().any(|kw| lc.contains(kw));

    // Red lines / taboos / hard boundaries
    if has_any(&[
        "底线",
        "禁忌",
        "红线",
        "雷区",
        "死穴",
        "不可触碰",
        "不可越过",
        "原则",
        "誓言",
        "red line",
        "redline",
        "taboo",
        "boundary",
        "boundaries",
        "dealbreaker",
        "non-negotiable",
        "forbidden",
    ]) {
        score += 130;
    }

    // Core traits / personality / contradictions
    if has_any(&[
        "性格",
        "特质",
        "本性",
        "底色",
        "人格",
        "执念",
        "软肋",
        "弱点",
        "反差",
        "矛盾",
        "personality",
        "trait",
        "traits",
        "temperament",
        "obsession",
        "flaw",
        "contradiction",
    ]) {
        score += 110;
    }

    // Personal exceptions / keepsakes / exclusive attachments
    if has_any(&[
        "特例",
        "例外",
        "唯独",
        "只有",
        "信物",
        "定情",
        "护身符",
        "偏爱",
        "唯一",
        "exception",
        "exceptions",
        "only for",
        "keepsake",
        "token",
        "talisman",
    ]) {
        score += 100;
    }

    // Trigger conditions / stages / transitions
    if has_any(&[
        "条件",
        "触发",
        "阶段",
        "一旦",
        "除非",
        "直至",
        "临界",
        "转向",
        "若",
        "如果",
        "当",
        "condition",
        "trigger",
        "stage",
        "phase",
        "unless",
        "until",
        "threshold",
        "when ",
        "if ",
    ]) {
        score += 90;
    }

    // Explicit negations / hard refusals
    if has_any(&[
        "不得",
        "不会",
        "绝不",
        "从不",
        "严禁",
        "禁止",
        "决不",
        "拒绝",
        "不容",
        "must not",
        "never",
        "refuse",
        "cannot",
        "forbid",
        "won't",
        "do not",
    ]) {
        score += 75;
    }

    // Motives / secrets / commitments / ties
    if has_any(&[
        "秘密",
        "动机",
        "目的",
        "立场",
        "承诺",
        "约定",
        "欠",
        "信任",
        "防备",
        "口癖",
        "称呼",
        "secret",
        "motive",
        "stance",
        "promise",
        "debt",
        "trust",
        "speech",
    ]) {
        score += 55;
    }

    // Shared rules / setting constraints
    if has_any(&[
        "规则",
        "前提",
        "约束",
        "铁律",
        "信息差",
        "知情",
        "盲区",
        "制度",
        "律法",
        "权力",
        "资源",
        "代价",
        "rule",
        "premise",
        "constraint",
        "law",
        "institution",
        "resource",
        "cost",
    ]) {
        score += match bucket {
            LoreSectionBucket::SharedRules | LoreSectionBucket::FieldSetting => 115,
            _ => 45,
        };
    }

    if bucket == LoreSectionBucket::CharacterTies
        && has_any(&["关系", "羁绊", "互相", "彼此", "敌对", "盟友", "relationship", "bond", "ally", "rival"])
    {
        score += 95;
    }

    let char_len = text.chars().count();
    // Concise identity lead bonus (owner attribution) without letting long filler win.
    if idx == 0 && char_len <= 140 {
        score += 45;
    } else if idx == 0 && score == 0 {
        score += 12;
    }

    // Low-signal cosmetic / verbose filler penalty
    if score <= 12
        && has_any(&[
            "外貌",
            "穿搭",
            "衣着",
            "日常作息",
            "菜单",
            "装饰",
            "建筑外观",
            "天气描写",
            "装潢",
            "食谱",
            "appearance",
            "wardrobe",
            "outfit",
            "trivia",
            "scenery",
            "decor",
        ])
    {
        score -= 10;
    }

    score
}

fn trim_chars_with_ellipsis(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    if max_chars == 1 {
        return "…".to_string();
    }
    let mut s: String = text.chars().take(max_chars - 1).collect();
    s.push('…');
    s
}

fn compress_single_section_to_budget(section: &str, budget: usize, bucket: LoreSectionBucket) -> String {
    if section.chars().count() <= budget {
        return section.to_string();
    }
    if budget < 24 {
        return trim_chars_with_ellipsis(section, budget);
    }
    // Preserve heading line if present, then pick highest-scoring sentences/lines inside the section.
    let mut lines = section.lines();
    let first_line = lines.next().unwrap_or("");
    let has_heading = is_section_heading_line(first_line) && first_line.chars().count() + 12 < budget;

    let (prefix, rest) = if has_heading {
        let rest_str: String = lines.collect::<Vec<_>>().join("\n");
        (Some(first_line), rest_str)
    } else {
        (None, section.to_string())
    };

    let mut units = split_oversized_block_by_sentences(&rest, 140);
    if units.len() <= 1 {
        return trim_chars_with_ellipsis(section, budget);
    }

    let prefix_len = prefix.map(|p| p.chars().count() + 1).unwrap_or(0);
    let body_budget = budget.saturating_sub(prefix_len);
    let mut scored: Vec<(usize, i32)> = units
        .iter()
        .enumerate()
        .map(|(i, u)| (i, score_lore_section(u, i + 1, bucket)))
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut chosen: Vec<usize> = Vec::new();
    let mut used = 0usize;
    for (i, _) in scored {
        let ulen = units[i].chars().count();
        let sep = if chosen.is_empty() { 0 } else { 1 };
        if used + sep + ulen <= body_budget {
            chosen.push(i);
            used += sep + ulen;
        }
    }
    if chosen.is_empty() {
        let best_idx = units
            .iter()
            .enumerate()
            .max_by_key(|(i, u)| (score_lore_section(u, *i + 1, bucket), usize::MAX - *i))
            .map(|(i, _)| i)
            .unwrap_or(0);
        let trimmed = trim_chars_with_ellipsis(&units.swap_remove(best_idx), body_budget);
        return match prefix {
            Some(p) if !trimmed.is_empty() => format!("{p}\n{trimmed}"),
            Some(p) => trim_chars_with_ellipsis(p, budget),
            None => trimmed,
        };
    }
    chosen.sort_unstable();
    let body = chosen
        .into_iter()
        .map(|i| units[i].as_str())
        .collect::<Vec<_>>()
        .join(" ");
    match prefix {
        Some(p) => format!("{p}\n{body}"),
        None => body,
    }
}

fn extract_grounded_entry_sections(body: &str, budget: usize, bucket: LoreSectionBucket) -> String {
    if budget == 0 || body.trim().is_empty() {
        return String::new();
    }
    if body.chars().count() <= budget {
        return body.trim().to_string();
    }

    let sections = split_lore_into_sections(body);
    if sections.is_empty() {
        return trim_chars_with_ellipsis(body.trim(), budget);
    }

    let mut scored: Vec<(usize, i32)> = sections
        .iter()
        .enumerate()
        .map(|(idx, s)| (idx, score_lore_section(s, idx, bucket)))
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut selected: Vec<(usize, String)> = Vec::new();
    let mut used = 0usize;

    for (idx, _score) in scored {
        let sec = &sections[idx];
        let sep = if selected.is_empty() { 0 } else { 1 };
        let remaining = budget.saturating_sub(used + sep);
        if remaining < 24 {
            break;
        }
        let sec_len = sec.chars().count();
        if sec_len <= remaining {
            selected.push((idx, sec.clone()));
            used += sep + sec_len;
        } else if selected.is_empty() || remaining >= 72 {
            let compressed = compress_single_section_to_budget(sec, remaining, bucket);
            if !compressed.is_empty() {
                let clen = compressed.chars().count();
                selected.push((idx, compressed));
                used += sep + clen;
            }
        }
    }

    if selected.is_empty() {
        return trim_chars_with_ellipsis(&sections[0], budget);
    }
    selected.sort_by_key(|(idx, _)| *idx);
    let out = selected
        .into_iter()
        .map(|(_, text)| text)
        .collect::<Vec<_>>()
        .join("\n");
    if out.chars().count() > budget {
        trim_chars_with_ellipsis(&out, budget)
    } else {
        out
    }
}

fn render_bucket_entries(
    entries: &[&GroundingCandidate],
    budget: usize,
    bucket: LoreSectionBucket,
) -> String {
    if entries.is_empty() || budget < 24 {
        return String::new();
    }

    // Ensure non-actor buckets don't fragment into unreadable stubs when many entries compete.
    let max_entries = match bucket {
        LoreSectionBucket::ActorProfile => entries.len(),
        _ => (budget / 110).max(1).min(entries.len()),
    };
    let active = &entries[..max_entries];
    let n = active.len();
    let sep_overhead = 2 * n.saturating_sub(1);

    let headings: Vec<String> = active
        .iter()
        .map(|e| {
            let h = if e.name.is_empty() {
                "设定条目"
            } else {
                e.name.as_str()
            };
            format!("[{h}]\n")
        })
        .collect();
    let heading_overhead: usize = headings.iter().map(|h| h.chars().count()).sum();
    let available_body = budget.saturating_sub(sep_overhead + heading_overhead);
    if available_body < n * 16 {
        // Tight budget fallback: fit the single top entry cleanly.
        let h = &headings[0];
        let rem = budget.saturating_sub(h.chars().count());
        let body = extract_grounded_entry_sections(&active[0].body, rem, bucket);
        if body.is_empty() {
            return String::new();
        }
        return format!("{h}{body}");
    }

    // Water-filling allocation across entries so short entries donate surplus to long profiles.
    let demands: Vec<usize> = active.iter().map(|e| e.body.chars().count()).collect();
    let mut allocs = vec![0usize; n];
    let mut unsatisfied: Vec<usize> = (0..n).collect();
    let mut pool = available_body;

    while !unsatisfied.is_empty() && pool > 0 {
        let share = pool / unsatisfied.len();
        let rem = pool % unsatisfied.len();
        if share == 0 {
            for &idx in unsatisfied.iter().take(rem) {
                let need = demands[idx].saturating_sub(allocs[idx]);
                if need > 0 {
                    allocs[idx] += 1;
                }
            }
            break;
        }
        let mut next_unsatisfied = Vec::new();
        for (pos, &idx) in unsatisfied.iter().enumerate() {
            let grant = share + usize::from(pos < rem);
            let need = demands[idx].saturating_sub(allocs[idx]);
            if need <= grant {
                allocs[idx] += need;
                pool -= need;
            } else {
                allocs[idx] += grant;
                pool -= grant;
                next_unsatisfied.push(idx);
            }
        }
        if next_unsatisfied.len() == unsatisfied.len() {
            break;
        }
        unsatisfied = next_unsatisfied;
    }

    let mut blocks: Vec<String> = Vec::with_capacity(n);
    for (idx, entry) in active.iter().enumerate() {
        let extracted = extract_grounded_entry_sections(&entry.body, allocs[idx], bucket);
        if !extracted.is_empty() {
            blocks.push(format!("{}{}", headings[idx], extracted));
        }
    }
    blocks.join("\n\n")
}

/// Extract grounded character/world lore from `card.lorebook` and attached `worldbooks`
/// using sectioned actor-targeted budgets (`~19%` shared rules / `~57%` active actors /
/// `~14%` ties / `~10%` field setting, scaled proportionally to `max_chars`, with surplus
/// redistribution and strict `<= max_chars` Unicode character enforcement).
#[allow(dead_code)]
pub(crate) fn build_character_lore_context(
    card: &CharacterCard,
    worldbooks: &[Worldbook],
    recent_turns: &[String],
    max_chars: usize,
) -> String {
    build_character_lore_context_with_provenance(card, worldbooks, recent_turns, max_chars, None)
}

/// Sectioned actor-targeted lorebook grounding with optional activated/rendered provenance,
/// explicit target actors, and player-profile exclusion. Never reruns scripts/macros or
/// activates unmatched conditional routes.
pub(crate) fn build_character_lore_context_with_provenance(
    card: &CharacterCard,
    worldbooks: &[Worldbook],
    recent_turns: &[String],
    max_chars: usize,
    options: Option<&LoreGroundingOptions<'_>>,
) -> String {
    if max_chars == 0 {
        return String::new();
    }

    let player_names: &[&str] = options.map(|o| o.player_names).unwrap_or(&[]);
    let target_npc_names: &[&str] = options.map(|o| o.target_npc_names).unwrap_or(&[]);
    let activated_entries = options
        .and_then(|o| o.activated_entries)
        .filter(|s| !s.is_empty());
    let activated_names_set: Option<std::collections::HashSet<String>> = options
        .and_then(|o| o.activated_entry_names)
        .filter(|s| !s.is_empty())
        .map(|names| {
            names
                .iter()
                .map(|n| normalize_ontology_npc_key(n))
                .filter(|n| !n.is_empty())
                .collect()
        });

    let target_keys: Vec<String> = target_npc_names
        .iter()
        .map(|t| normalize_ontology_npc_key(t))
        .filter(|k| !k.is_empty())
        .collect();

    let mut scan_corpus = recent_turns.join("\n");
    if !target_npc_names.is_empty() {
        if !scan_corpus.is_empty() {
            scan_corpus.push('\n');
        }
        scan_corpus.push_str(&target_npc_names.join(" "));
    }
    let scan_lc = scan_corpus.to_ascii_lowercase();
    let recent_lc = recent_turns.join("\n").to_ascii_lowercase();

    let mut candidates: Vec<GroundingCandidate> = Vec::new();
    let mut seen_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut seen_prefixes: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut source_idx = 0usize;

    let mut push_entry = |entry: &LorebookEntry, is_card_entry: bool, verified_active: bool| {
        source_idx += 1;
        if !entry.enabled || is_lore_entry_meta_or_ui_noise(&entry.name, &entry.content) {
            return;
        }
        if is_player_profile_entry(entry, player_names) {
            return;
        }
        let cleaned = clean_lore_entry_preserving_paragraphs(&entry.content);
        if cleaned.is_empty() {
            return;
        }

        let matched_recent = if recent_lc.is_empty() {
            false
        } else if lore_entry_matches_context(entry, &recent_lc) {
            true
        } else if entry.constant {
            let trimmed_name = entry.name.trim();
            let cleaned_actor = clean_dossier_actor_label(trimmed_name);
            let cleaned_tail = trimmed_name
                .rsplit_once(['：', ':', '·', '•', '-', '—'])
                .map(|(_, rhs)| clean_dossier_actor_label(rhs))
                .unwrap_or_default();
            (!trimmed_name.is_empty()
                && trimmed_name.chars().count() >= 2
                && recent_lc.contains(&trimmed_name.to_ascii_lowercase()))
                || (cleaned_actor.chars().count() >= 2
                    && recent_lc.contains(&cleaned_actor.to_ascii_lowercase()))
                || (cleaned_tail.chars().count() >= 2
                    && recent_lc.contains(&cleaned_tail.to_ascii_lowercase()))
        } else {
            false
        };
        let matched_target = if target_keys.is_empty() {
            false
        } else {
            let name_norm = normalize_ontology_npc_key(&entry.name);
            target_keys.iter().any(|tk| {
                name_norm == *tk
                    || name_norm.contains(tk.as_str())
                    || entry
                        .keys
                        .iter()
                        .any(|k| normalize_ontology_npc_key(k) == *tk)
            })
        };

        // Eligibility gate: NEVER leak unmatched conditional routes!
        let eligible = if verified_active {
            true
        } else if activated_entries.is_some() {
            // When verified activated entries were supplied, raw card/worldbook scan only
            // supplements constant baseline entries (never activates inactive conditional routes).
            entry.constant
        } else if let Some(ref act_names) = activated_names_set {
            let nkey = normalize_ontology_npc_key(&entry.name);
            entry.constant || (!nkey.is_empty() && act_names.contains(&nkey))
        } else {
            entry.constant || lore_entry_matches_context(entry, &scan_lc)
        };
        if !eligible {
            return;
        }

        // Deduplicate by non-empty ID or body prefix so activated provenance overrides raw copies.
        if !entry.id.trim().is_empty() && !seen_ids.insert(entry.id.trim().to_string()) {
            return;
        }
        let dedup_prefix: String = cleaned.chars().take(64).collect();
        if !seen_prefixes.insert(dedup_prefix) {
            return;
        }

        let mut mention_hits = 0usize;
        if !recent_lc.is_empty() {
            let mut counted_tokens: std::collections::HashSet<String> = std::collections::HashSet::new();
            for raw_tok in entry.keys.iter().map(String::as_str).chain(std::iter::once(entry.name.as_str())) {
                let tok = raw_tok.trim().to_ascii_lowercase();
                if tok.chars().count() >= 2 && counted_tokens.insert(tok.clone()) {
                    mention_hits += recent_lc.matches(&tok).count();
                }
            }
        }

        let bucket = classify_lore_section_bucket(&entry.name, &entry.keys, &cleaned, &target_keys);
        candidates.push(GroundingCandidate {
            name: entry.name.trim().to_string(),
            keys: entry.keys.clone(),
            body: cleaned,
            constant: entry.constant,
            is_card_entry,
            verified_active,
            matched_recent,
            matched_target,
            mention_hits,
            priority: entry.priority,
            order: entry.order,
            source_idx,
            bucket,
        });
    };

    if let Some(act) = activated_entries {
        for entry in act {
            push_entry(entry, true, true);
        }
    }
    for entry in &card.lorebook {
        let verified_by_name = activated_names_set.as_ref().is_some_and(|set| {
            let k = normalize_ontology_npc_key(&entry.name);
            !k.is_empty() && set.contains(&k)
        });
        push_entry(entry, true, verified_by_name);
    }
    for wb in worldbooks {
        for entry in &wb.entries {
            let verified_by_name = activated_names_set.as_ref().is_some_and(|set| {
                let k = normalize_ontology_npc_key(&entry.name);
                !k.is_empty() && set.contains(&k)
            });
            push_entry(entry, false, verified_by_name);
        }
    }

    if candidates.is_empty() {
        return String::new();
    }

    // Partition into the 4 grounding sections.
    let mut shared_rules: Vec<&GroundingCandidate> = Vec::new();
    let mut actor_profiles: Vec<&GroundingCandidate> = Vec::new();
    let mut character_ties: Vec<&GroundingCandidate> = Vec::new();
    let mut field_settings: Vec<&GroundingCandidate> = Vec::new();

    for c in &candidates {
        match c.bucket {
            LoreSectionBucket::SharedRules => shared_rules.push(c),
            LoreSectionBucket::ActorProfile => actor_profiles.push(c),
            LoreSectionBucket::CharacterTies => character_ties.push(c),
            LoreSectionBucket::FieldSetting => field_settings.push(c),
        }
    }

    // If no explicit SharedRules entry exists, promote a rule-dense FieldSetting entry if present.
    if shared_rules.is_empty() && field_settings.len() > 1 {
        if let Some((pos, _)) = field_settings
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                let lc = c.body.to_ascii_lowercase();
                lc.contains("不得")
                    || lc.contains("规则")
                    || lc.contains("前提")
                    || lc.contains("must not")
                    || lc.contains("premise")
                    || lc.contains("immutable")
            })
            .max_by_key(|(_, c)| (c.verified_active, c.is_card_entry, c.priority))
        {
            shared_rules.push(field_settings.remove(pos));
        }
    }

    // Rank and select active / relevant actors cleanly (ignoring ensemble card titles).
    let card_name_key = normalize_ontology_npc_key(&card.name);
    let any_actor_matches_card = !card_name_key.is_empty()
        && actor_profiles.iter().any(|a| {
            let nk = normalize_ontology_npc_key(&a.name);
            nk == card_name_key || nk.contains(&card_name_key)
        });
    let ensemble_title =
        is_ensemble_card_title(&card.name, actor_profiles.len(), any_actor_matches_card);

    let actor_rank_key = |a: &&GroundingCandidate| {
        let matches_card = !ensemble_title
            && !card_name_key.is_empty()
            && (normalize_ontology_npc_key(&a.name) == card_name_key
                || normalize_ontology_npc_key(&a.name).contains(&card_name_key)
                || a.keys
                    .iter()
                    .any(|k| normalize_ontology_npc_key(k) == card_name_key));
        (
            std::cmp::Reverse(a.matched_target),
            std::cmp::Reverse(a.matched_recent),
            std::cmp::Reverse(a.verified_active),
            std::cmp::Reverse(a.mention_hits),
            std::cmp::Reverse(matches_card),
            std::cmp::Reverse(a.is_card_entry),
            std::cmp::Reverse(a.priority),
            a.order,
            a.source_idx,
        )
    };
    actor_profiles.sort_by_key(actor_rank_key);

    let active_matched_actors: Vec<&GroundingCandidate> = actor_profiles
        .iter()
        .copied()
        .filter(|a| a.matched_target || a.matched_recent || a.mention_hits > 0 || (a.verified_active && !a.constant))
        .collect();

    let selected_actors: Vec<&GroundingCandidate> = if !active_matched_actors.is_empty() {
        // Keep 1-3 active actors, or all 4 when an explicit 4-actor ensemble scene is active.
        let cap = if active_matched_actors.len() == 4 { 4 } else { 3 };
        active_matched_actors.into_iter().take(cap).collect()
    } else if !actor_profiles.is_empty() {
        // Opening / empty-history fallback: keep top constant profiles fairly (up to 4 if <=4 total, else 3).
        let cap = if actor_profiles.len() <= 4 {
            actor_profiles.len()
        } else {
            3
        };
        actor_profiles.into_iter().take(cap).collect()
    } else {
        Vec::new()
    };

    let general_rank_key = |c: &&GroundingCandidate| {
        (
            std::cmp::Reverse(c.verified_active),
            std::cmp::Reverse(c.matched_recent),
            std::cmp::Reverse(c.is_card_entry),
            std::cmp::Reverse(c.priority),
            c.order,
            c.source_idx,
        )
    };
    shared_rules.sort_by_key(general_rank_key);
    character_ties.sort_by_key(general_rank_key);
    field_settings.sort_by_key(general_rank_key);

    // 4-section proportional budget weights (~19% shared rules / ~57% active actors /
    // ~14% ties / ~10% field setting), scaled proportionally to `max_chars`:
    const NOMINAL_WEIGHTS: [usize; 4] = [800, 2_400, 600, 400];
    const SECTION_HEADERS: [&str; 4] = [
        "【共有规则与前提】\n",
        "【焦点角色设定】\n",
        "【人物关系与约定】\n",
        "【场域与环境约束】\n",
    ];
    const BUCKETS: [LoreSectionBucket; 4] = [
        LoreSectionBucket::SharedRules,
        LoreSectionBucket::ActorProfile,
        LoreSectionBucket::CharacterTies,
        LoreSectionBucket::FieldSetting,
    ];
    let grouped: [&[&GroundingCandidate]; 4] = [
        &shared_rules,
        &selected_actors,
        &character_ties,
        &field_settings,
    ];

    let non_empty_count = grouped.iter().filter(|g| !g.is_empty()).count();
    if non_empty_count == 0 {
        return String::new();
    }

    let section_overhead: usize = grouped
        .iter()
        .enumerate()
        .filter(|(_, g)| !g.is_empty())
        .map(|(i, _)| SECTION_HEADERS[i].chars().count())
        .sum::<usize>()
        + 2 * non_empty_count.saturating_sub(1);

    let usable_budget = max_chars.saturating_sub(section_overhead);
    if usable_budget < 24 {
        // Ultra-small max_chars fallback
        let first_non_empty = grouped
            .iter()
            .enumerate()
            .find(|(_, g)| !g.is_empty())
            .map(|(i, g)| (i, g[0]))
            .unwrap();
        let raw = format!("[{}]\n{}", first_non_empty.1.name, first_non_empty.1.body);
        return trim_chars_with_ellipsis(&raw, max_chars);
    }

    // Estimate each bucket's natural untruncated char demand.
    let demands: [usize; 4] = std::array::from_fn(|i| {
        if grouped[i].is_empty() {
            0
        } else {
            let entries_len: usize = grouped[i]
                .iter()
                .map(|e| {
                    let h = if e.name.is_empty() { 6 } else { e.name.chars().count() + 3 };
                    h + e.body.chars().count()
                })
                .sum();
            entries_len + 2 * grouped[i].len().saturating_sub(1)
        }
    });

    // Allocate nominal budgets scaled to `usable_budget`, then redistribute unused space
    // prioritizing Active Actors -> Shared Rules -> Ties -> Field Setting.
    let weight_sum: usize = NOMINAL_WEIGHTS.iter().sum();
    let mut budgets = [0usize; 4];
    let mut surplus = usable_budget;
    for i in 0..4 {
        let nominal = usable_budget.saturating_mul(NOMINAL_WEIGHTS[i]) / weight_sum;
        let used = nominal.min(demands[i]);
        budgets[i] = used;
        surplus = surplus.saturating_sub(used);
    }
    for &priority_idx in &[1usize, 0, 2, 3] {
        if surplus == 0 {
            break;
        }
        let need = demands[priority_idx].saturating_sub(budgets[priority_idx]);
        if need > 0 {
            let add = need.min(surplus);
            budgets[priority_idx] += add;
            surplus -= add;
        }
    }

    let mut rendered_sections: Vec<String> = Vec::with_capacity(non_empty_count);
    for i in 0..4 {
        if grouped[i].is_empty() || budgets[i] == 0 {
            continue;
        }
        let body = render_bucket_entries(grouped[i], budgets[i], BUCKETS[i]);
        if !body.is_empty() {
            rendered_sections.push(format!("{}{}", SECTION_HEADERS[i], body));
        }
    }

    let out = rendered_sections.join("\n\n");
    if out.chars().count() > max_chars {
        trim_chars_with_ellipsis(&out, max_chars)
    } else {
        out
    }
}

/// Extract active-branch Chronicles, Story Summary, and non-empty Memory Table rows so
/// Consciousness inference reasons across long-range story causality & relationships.
pub(crate) fn build_story_memory_context<N: std::borrow::Borrow<TheaterStoryNode>>(
    session: &TheaterSession,
    leaf_id: Option<&str>,
    branch_nodes: &[N],
    max_chars: usize,
) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let path_ids: std::collections::HashSet<&str> =
        branch_nodes.iter().map(|n| n.borrow().id.as_str()).collect();

    let mut sections = Vec::new();
    let mut used = 0usize;

    let mut chronicle_lines = Vec::new();
    for ch in session.chronicles.iter().rev() {
        if !ch.enabled || ch.content.trim().is_empty() {
            continue;
        }
        let on_branch = ch.covered_node_ids.is_empty()
            || ch
                .covered_node_ids
                .iter()
                .any(|nid| path_ids.contains(nid.as_str()));
        if !on_branch {
            continue;
        }
        let range = if ch.start_chapter > 0 && ch.end_chapter >= ch.start_chapter {
            format!("第{}~{}幕 · ", ch.start_chapter, ch.end_chapter)
        } else {
            String::new()
        };
        let title = if ch.title.trim().is_empty() {
            "卷宗"
        } else {
            ch.title.trim()
        };
        chronicle_lines.push(format!("- [{range}{title}] {}", ch.content.trim()));
        if chronicle_lines.len() >= 4 {
            break;
        }
    }
    chronicle_lines.reverse();
    if !chronicle_lines.is_empty() {
        let block = format!(
            "【编年史前情】\n（以下编年史条目按幕区间记录历史快照；若较晚卷宗、记忆表或最新正文已核销/推进旧卷宗中的未决事项，一律以最新进展为准，禁止复原旧待办。）\n{}",
            chronicle_lines.join("\n")
        );
        let capped: String = block.chars().take(max_chars / 2).collect();
        used += capped.chars().count();
        sections.push(capped);
    }

    let summary = session.resolve_branch_story_summary(leaf_id);
    if !summary.trim().is_empty() && used + 80 < max_chars {
        let cap = (max_chars - used).min(700);
        let snippet: String = summary.trim().chars().take(cap).collect();
        let block = format!("【前情摘要】\n{snippet}");
        used += block.chars().count();
        sections.push(block);
    }

    let tables = session.resolve_branch_memory_tables(leaf_id);
    if !tables.is_empty() && used + 80 < max_chars {
        let mut table_lines = Vec::new();
        for tbl in &tables {
            let non_empty_rows: Vec<&Vec<String>> = tbl
                .rows
                .iter()
                .filter(|r| r.iter().any(|c| !c.trim().is_empty()))
                .collect();
            if non_empty_rows.is_empty() {
                continue;
            }
            let cols = tbl.columns.join(" | ");
            let mut chunk = format!("[记忆表 · {}] ({cols})", tbl.name.trim());
            for row in non_empty_rows.iter().rev().take(8).rev() {
                let line = row
                    .iter()
                    .map(|c| c.trim())
                    .collect::<Vec<_>>()
                    .join(" | ");
                chunk.push('\n');
                chunk.push_str("- ");
                chunk.push_str(&line);
            }
            table_lines.push(chunk);
        }
        if !table_lines.is_empty() {
            let remaining = max_chars.saturating_sub(used);
            let body: String = table_lines.join("\n").chars().take(remaining).collect();
            sections.push(format!("【当前分支记忆表】\n{body}"));
        }
    }

    sections.join("\n\n")
}

fn resolve_task_prompt_template(
    task: &TheaterPersonaAnalyzerTask,
    card: &CharacterCard,
    worldbooks: &[Worldbook],
) -> String {
    let key = task.prompt_key.trim();
    if !key.is_empty() {
        let key_lc = key.to_ascii_lowercase();
        let matches_entry = |e: &LorebookEntry| -> bool {
            e.name.trim().eq_ignore_ascii_case(&key_lc)
                || e.keys
                    .iter()
                    .any(|k| k.trim().eq_ignore_ascii_case(&key_lc))
        };
        if let Some(entry) = card.lorebook.iter().find(|e| matches_entry(e)) {
            if !entry.content.trim().is_empty() {
                return entry.content.clone();
            }
        }
        for wb in worldbooks {
            if let Some(entry) = wb.entries.iter().find(|e| matches_entry(e)) {
                if !entry.content.trim().is_empty() {
                    return entry.content.clone();
                }
            }
        }
    }
    if !task.prompt_template.trim().is_empty() {
        return task.prompt_template.clone();
    }
    default_universal_persona_analyzer_config()
        .tasks
        .into_iter()
        .next()
        .map(|t| t.prompt_template)
        .unwrap_or_default()
}

const MAX_PERSONA_COMMITMENT_SUMMARY_CHARS: usize = 600;

fn build_npc_target_discipline_block(card_name: &str, user_name: &str) -> String {
    let npc_label = if card_name.trim().is_empty() {
        "核心非玩家角色"
    } else {
        card_name.trim()
    };
    let player_label = if user_name.trim().is_empty() {
        "玩家"
    } else {
        user_name.trim()
    };
    format!(
        "【分析对象铁律】本次侧写仅针对非玩家角色（NPC），严禁将真人玩家「{player_label}」作为侧写对象（不得为「{player_label}」撰写知情边界、盲区、独立议程、潜台词或耐心底线；「{player_label}」仅作为 NPC 观察与互动的参照对象出现）。必须优先追踪核心角色「{npc_label}」及当前在场/剧情强关联的 1~3 位主要 NPC（按「【角色名】」分段）；即使「{npc_label}」本幕刚刚暂离现场，只要仍是剧情主线核心对象也必须继续保留追踪；若「{npc_label}」属于世界观/系统/群像卡名，则追踪当前最关键的 1~3 位具体 NPC。若参考的上一版档案错误地只写了玩家「{player_label}」，请直接丢弃该错误内容并重新围绕主要 NPC 生成。"
    )
}

fn build_role_identity_section(card_name: &str, user_name: &str) -> String {
    let npc_label = if card_name.trim().is_empty() {
        "未命名角色卡"
    } else {
        card_name.trim()
    };
    let player_label = if user_name.trim().is_empty() {
        "用户"
    } else {
        user_name.trim()
    };
    format!(
        "### 角色身份区分（必读）\n- 核心角色卡 / 须追踪的主要非玩家角色（NPC）：{npc_label}（若为群像/系统卡，则追踪剧情中活跃的 1~3 位具体主要 NPC）\n- 玩家角色（由真人操控，严禁作为侧写对象）：{player_label}"
    )
}

#[allow(clippy::too_many_arguments)]
fn build_persona_analyzer_messages(
    config: &TheaterPersonaAnalyzerConfig,
    task: &TheaterPersonaAnalyzerTask,
    card: &CharacterCard,
    persona: &UserPersona,
    worldbooks: &[Worldbook],
    branch_state: &TheaterBranchPersonaState,
    latest_stat_data: Option<&Value>,
    commitments_summary: &str,
    lore_context: &str,
    memory_context: &str,
    incremental_turns: &[String],
) -> Vec<Value> {
    let mut prompt = resolve_task_prompt_template(task, card, worldbooks);
    // Auto-upgrade stale persisted `mind_four_journal` prompt snapshots (e.g. inherited from
    // card preferences saved before Increment F) that still instruct legacy `recordObservation`
    // ops instead of the dynamic ideology (`updateIdeologyDomain`) + Eros (`updateErosAxis`) schema.
    if task.prompt_key.trim().is_empty()
        && task.id.trim() == "mind_four_journal"
        && !prompt.contains("updateIdeologyDomain")
    {
        if let Some(fresh_builtin) =
            crate::domain::stage::living_mind_four_persona_analyzer_config()
                .tasks
                .into_iter()
                .next()
                .map(|t| t.prompt_template)
        {
            prompt = fresh_builtin;
        }
    }
    prompt = prompt
        .replace("{{char}}", &card.name)
        .replace("{{user}}", &persona.name);

    let mut known_actors: Vec<String> = Vec::new();
    if !card.name.trim().is_empty() {
        known_actors.push(card.name.trim().to_string());
    }
    for e in &branch_state.entries {
        if let Some(ref mind) = e.ontology_mind {
            if !mind.character_name.trim().is_empty() {
                known_actors.push(mind.character_name.trim().to_string());
            }
        } else if let Some(inferred) = crate::domain::stage::infer_task_subject_actor(
            &e.title,
            &e.task_id,
            &[],
            &persona.name,
        ) {
            known_actors.push(inferred);
        }
    }
    let subject_actor = crate::domain::stage::infer_task_subject_actor(
        &task.display_name,
        &task.id,
        &known_actors,
        &persona.name,
    )
    .or_else(|| {
        crate::domain::stage::infer_task_subject_actor(
            &task.output_key,
            &task.id,
            &known_actors,
            &persona.name,
        )
    });

    // Substitute `{{outputVarName}}` references from previously produced branch entries,
    // scrubbing any legacy perspective-contaminated dossier so bleed cannot self-propagate.
    for other_task in &config.tasks {
        let var = other_task.output_var_name.trim();
        if var.is_empty() {
            continue;
        }
        let other_subject = crate::domain::stage::infer_task_subject_actor(
            &other_task.display_name,
            &other_task.id,
            &known_actors,
            &persona.name,
        )
        .or_else(|| {
            crate::domain::stage::infer_task_subject_actor(
                &other_task.output_key,
                &other_task.id,
                &known_actors,
                &persona.name,
            )
        });
        let val = branch_state
            .entries
            .iter()
            .find(|e| e.task_id == other_task.id || e.output_key == other_task.output_key)
            .map(|e| {
                if let Some(ref subj) = other_subject {
                    if crate::domain::stage::detect_persona_perspective_contamination(
                        subj,
                        &persona.name,
                        &e.content,
                    )
                    .is_some()
                    {
                        return "";
                    }
                }
                e.content.as_str()
            })
            .unwrap_or("");
        prompt = prompt.replace(&format!("{{{{{var}}}}}"), val);
    }

    let mut sys_parts = vec![
        NEUTRAL_LITERARY_ANALYSIS_FRAMING.to_string(),
        prompt,
        build_npc_target_discipline_block(&card.name, &persona.name),
    ];
    if let Some(ref subj) = subject_actor {
        sys_parts.push(crate::domain::stage::build_subject_perspective_binding_anchor(
            subj,
            &persona.name,
        ));
    }
    if config.sanitize_cliches {
        sys_parts.push(
            "【输出风格约束】请严格记录客观心理动向、态度变化、未明说动机与关系状态事实；直接输出结构化档案正文，不要输出思维链或客套寒暄，严禁堆砌感官修辞、抒情比喻或套话。".into(),
        );
    }

    let mut user_sections = vec![build_role_identity_section(&card.name, &persona.name)];
    let card_desc: String = card.description.chars().take(2400).collect();
    if !card_desc.trim().is_empty() {
        user_sections.push(format!("### 角色核心设定（{}）\n{}", card.name, card_desc.trim()));
    }
    if !card.personality.trim().is_empty() {
        let pers: String = card.personality.chars().take(800).collect();
        user_sections.push(format!("### 性格基线\n{}", pers.trim()));
    }
    if !lore_context.trim().is_empty() {
        user_sections.push(format!(
            "### 角色与世界书设定（核心底色与配角来源）\n{}",
            lore_context.trim()
        ));
    }
    if !memory_context.trim().is_empty() {
        user_sections.push(format!(
            "### 客观前情与记忆台账（编年史 & 记忆表 — 用于跨幕因果推演，严禁流水账复述）\n{}",
            memory_context.trim()
        ));
    }
    if task.read_chat_vars {
        if let Some(stat) = latest_stat_data {
            if let Ok(pretty) = serde_json::to_string(stat) {
                let capped: String = pretty.chars().take(1800).collect();
                if !capped.trim().is_empty() && capped != "{}" {
                    user_sections.push(format!("### 当前分支状态变量 (statData)\n```json\n{capped}\n```"));
                }
            }
        }
    }
    if !commitments_summary.trim().is_empty() {
        let bounded: String = commitments_summary
            .trim()
            .chars()
            .take(MAX_PERSONA_COMMITMENT_SUMMARY_CHARS)
            .collect();
        user_sections.push(format!(
            "### 当前权威约定与角色认知台账（只读参考，请勿与之矛盾，勿重复抄录明细）\n{bounded}"
        ));
    }
    if let Some(prev) = branch_state
        .entries
        .iter()
        .find(|e| e.task_id == task.id || (!task.output_key.is_empty() && e.output_key == task.output_key))
    {
        let prev_contaminated = subject_actor.as_deref().is_some_and(|subj| {
            crate::domain::stage::detect_persona_perspective_contamination(
                subj,
                &persona.name,
                &prev.content,
            )
            .is_some()
        });
        if prev_contaminated {
            tracing::warn!(
                task_id = %task.id,
                subject_actor = ?subject_actor,
                "Skipped feeding perspective-contaminated previous dossier back into analyzer prompt"
            );
        } else if !prev.content.trim().is_empty() {
            user_sections.push(format!(
                "### 上一版《{}》档案（请在此基础上增量演进与修正，保留仍有效的关键设定）\n{}",
                prev.title,
                prev.content.trim()
            ));
        }
    }
    user_sections.push(format!(
        "### 最新增量剧情（共 {} 幕）\n{}",
        incremental_turns.len(),
        incremental_turns.join("\n\n")
    ));

    vec![
        json!({ "role": "system", "content": sys_parts.join("\n\n") }),
        json!({ "role": "user", "content": user_sections.join("\n\n") }),
    ]
}

/// Unified scene visibility scope shared across persona dossiers, world state,
/// memory tables, chronicles, and recall channels for a single turn.
#[derive(Debug, Clone, Default)]
pub(crate) struct TheaterSceneVisibilityScope {
    /// True when restricted / non-omniscient perspective is active for the current turn.
    pub restricted: bool,
    /// Normalized lowercase actor keys confirmed present / in-channel for the current scene.
    pub present_actor_keys: Vec<String>,
    /// Raw actor names confirmed present / in-channel (used for alias/substring checks).
    pub present_actor_names: Vec<String>,
    /// True when presence was established from reliable scene/state evidence;
    /// false means presence is unknown -> restricted mode falls back to public cues only.
    pub presence_known: bool,
}

fn clean_dossier_actor_label(raw: &str) -> String {
    let mut s = raw
        .trim()
        .trim_matches('=')
        .trim_matches('#')
        .trim_matches('*')
        .trim();
    for prefix in [
        "ontology_npc::",
        "NPC:",
        "NPC：",
        "NPC_",
        "NPC-",
        "npc_",
        "npc-",
        "角色意识 · ",
        "角色意识·",
        "动态人设档案 · ",
        "动态人设档案·",
        "人设档案 · ",
        "人设档案·",
        "角色:",
        "角色：",
        "角色_",
        "角色-",
        "角色·",
        "人物:",
        "人物：",
        "人物_",
        "人物-",
        "人物·",
        "主角_",
        "女主_",
        "男主_",
        "配角_",
        "设定_",
        "档案_",
        "人设_",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.trim();
        }
    }
    s = s
        .trim_start_matches(['【', '[', '「', '《'])
        .trim_end_matches(['】', ']', '」', '》'])
        .trim();
    if let Some((head, _)) = s.split_once('（') {
        if !head.trim().is_empty() {
            s = head.trim();
        }
    } else if let Some((head, _)) = s.split_once('(') {
        if !head.trim().is_empty() {
            s = head.trim();
        }
    }

    // Strip descriptive metadata tails commonly appended in lorebook titles, e.g.:
    // "结月缘核心人设与静态表里喜好" -> "结月缘", "林晚_基础设定" -> "林晚"
    const DESCRIPTOR_MARKERS: &[&str] = &[
        "核心人设",
        "基础人设",
        "人物设定",
        "角色设定",
        "基础设定",
        "背景设定",
        "静态表里",
        "表里喜好",
        "静态设定",
        "动态设定",
        "人物档案",
        "角色档案",
        "个人档案",
        "人物简介",
        "角色简介",
        "基本资料",
        "基础资料",
        "个人资料",
        "人设与",
        "设定与",
        "外貌与",
        "性格与",
        "关系与",
        "档案",
        "人设",
        "侧写",
        "意识卡",
        "意识",
        "设定",
        "资料",
        "简介",
        "喜好",
    ];
    for marker in DESCRIPTOR_MARKERS {
        if let Some(idx) = s.find(marker) {
            let head = s[..idx]
                .trim_end_matches(['·', '•', ' ', '-', '_', '—', '|', '/', '的', '之', '与', '及'])
                .trim();
            if head.chars().count() >= 2 {
                s = head;
            }
        }
    }

    // If delimiter-separated segments remain and tail looks like descriptor/meta, keep the head name.
    for sep in ['_', '—', '|', '/', '·', ' '] {
        if let Some((head, tail)) = s.split_once(sep) {
            let h = head.trim();
            let t = tail.trim();
            if h.chars().count() >= 2
                && h.chars().count() <= 10
                && !t.is_empty()
                && DESCRIPTOR_MARKERS.iter().any(|m| t.contains(m))
            {
                s = h;
                break;
            }
        }
    }
    s.to_string()
}

fn is_generic_dossier_title(raw: &str) -> bool {
    let t = raw.trim().to_ascii_lowercase();
    if t.is_empty() {
        return true;
    }
    const GENERIC_TITLES: &[&str] = &[
        "动态人设档案",
        "角色心理与关系演进",
        "知情边界与主体议程",
        "意识·日常松弛",
        "意识·认知账本",
        "意识·潜台词",
        "意识·主体动机",
        "认知与误判账本",
        "内在摩擦与潜台词",
        "主体性与动机审计",
        "人设档案",
        "意识档案",
        "核心人设",
        "角色设定",
        "人物设定",
        "世界观",
        "世界设定",
        "状态栏",
        "系统规则",
        "persona dossier",
    ];
    if GENERIC_TITLES.iter().any(|g| t == *g) {
        return true;
    }
    // Reject obvious metadata/descriptor phrases that survived cleaning.
    let char_count = raw.trim().chars().count();
    if char_count > 16 {
        return true;
    }
    const META_SUBSTRINGS: &[&str] = &[
        "核心人设",
        "静态表里",
        "系统规则",
        "世界观",
        "状态栏",
        "输出格式",
        "触发条件",
        "剧情规则",
    ];
    META_SUBSTRINGS.iter().any(|m| raw.contains(m))
}

fn extract_structured_name_from_lore_body(body: &str, player_names: &[&str]) -> Option<String> {
    const NAME_KEYS: &[&str] = &[
        "姓名",
        "本名",
        "全名",
        "名字",
        "角色名",
        "名称",
        "真名",
        "Name",
        "name",
    ];
    for line in body.lines().take(24) {
        let trimmed = line
            .trim()
            .trim_start_matches(['-', '*', '•', '·', '>', '#', ' '])
            .trim();
        for key in NAME_KEYS {
            let Some(rest) = trimmed.strip_prefix(key) else {
                continue;
            };
            let rest = rest.trim_start();
            let Some(val_raw) = rest
                .strip_prefix('：')
                .or_else(|| rest.strip_prefix(':'))
            else {
                continue;
            };
            let first_part = val_raw
                .trim()
                .split(['（', '(', '/', '／', '|', '｜', '，', ',', '、', '；', ';', '\t'])
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches(['"', '\'', '「', '」', '『', '』', '【', '】', '*']);
            let cleaned = clean_dossier_actor_label(first_part);
            let len = cleaned.chars().count();
            if (1..=12).contains(&len)
                && !is_generic_dossier_title(&cleaned)
                && !is_player_name_for_mind(&cleaned, player_names)
            {
                return Some(cleaned);
            }
        }
    }
    None
}

fn extract_actor_name_from_lore_entry(
    entry: &LorebookEntry,
    cleaned_body: &str,
    player_names: &[&str],
) -> String {
    // 1. Structured name field inside body (highest accuracy for `constant: true` bio entries).
    if let Some(body_name) = extract_structured_name_from_lore_body(cleaned_body, player_names) {
        return body_name;
    }
    // 2. Shortest clean non-player token in `entry.keys`.
    let mut key_candidates: Vec<String> = entry
        .keys
        .iter()
        .map(|k| clean_dossier_actor_label(k))
        .filter(|c| {
            let len = c.chars().count();
            (2..=12).contains(&len)
                && !is_generic_dossier_title(c)
                && !is_player_name_for_mind(c, player_names)
        })
        .collect();
    key_candidates.sort_by_key(|c| c.chars().count());
    if let Some(best_key) = key_candidates.into_iter().next() {
        return best_key;
    }
    // 3. Sanitized `entry.name`.
    clean_dossier_actor_label(&entry.name)
}

fn actor_matches_visibility_scope(actor_raw: &str, scope: &TheaterSceneVisibilityScope) -> bool {
    if !scope.presence_known {
        return false;
    }
    let cleaned = clean_dossier_actor_label(actor_raw);
    let actor_key = normalize_ontology_npc_key(&cleaned);
    let raw_key = normalize_ontology_npc_key(actor_raw);
    if actor_key.is_empty() && raw_key.is_empty() {
        return false;
    }

    for pk_raw in &scope.present_actor_keys {
        let pk = normalize_ontology_npc_key(pk_raw);
        if !pk.is_empty() && (pk == actor_key || pk == raw_key) {
            return true;
        }
    }
    for pname_raw in &scope.present_actor_names {
        let p_clean = clean_dossier_actor_label(pname_raw);
        let pk = normalize_ontology_npc_key(&p_clean);
        let pk_raw = normalize_ontology_npc_key(pname_raw);
        if pk.is_empty() && pk_raw.is_empty() {
            continue;
        }
        if (!pk.is_empty() && (pk == actor_key || pk == raw_key))
            || (!pk_raw.is_empty() && (pk_raw == actor_key || pk_raw == raw_key))
        {
            return true;
        }
        // Safe multi-char alias match when one title wraps the actor's full name (e.g. `林晚（管家）` vs `林晚`).
        if pk.chars().count() >= 2 && (actor_key == pk || cleaned == p_clean) {
            return true;
        }
    }
    false
}

/// Split a multi-character freeform dossier entry (e.g. `【角色A】...` / `===NPC:角色A===` / `### 角色A`)
/// into `(actor_name, block_text)` blocks so offstage NPC blocks can be stripped while keeping
/// present NPC blocks intact.
fn split_multi_actor_dossier_blocks(content: &str) -> Vec<(String, String)> {
    let normalized = content.replace("\r\n", "\n");
    let has_explicit_npc_markers =
        normalized.contains("===NPC:") || normalized.contains("===NPC：");

    let is_axis_label = |label: &str| {
        matches!(
            label.trim(),
            "在场状态"
                | "状态"
                | "本质之是"
                | "本质之「是」"
                | "内核底色"
                | "在世诠释"
                | "知情与诠释"
                | "知情边界"
                | "为他面具"
                | "表里面具"
                | "向未来生成"
                | "动向与底线"
                | "当前心境"
                | "关系动向"
                | "已知事实"
                | "认知盲区"
                | "主观误判"
                | "离场/独立筹划"
        )
    };

    let mut blocks: Vec<(String, Vec<String>)> = Vec::new();
    for line in normalized.lines() {
        let t = line.trim();
        let mut header_actor: Option<String> = None;

        if let Some(rest) = t
            .strip_prefix("===NPC:")
            .or_else(|| t.strip_prefix("===NPC："))
        {
            if let Some(inner) = rest.strip_suffix("===") {
                let name = clean_dossier_actor_label(inner);
                if !name.is_empty() {
                    header_actor = Some(name);
                }
            }
        } else if !has_explicit_npc_markers {
            if t.starts_with('【') && t.ends_with('】') && t.chars().count() <= 24 {
                let inner = t.trim_start_matches('【').trim_end_matches('】').trim();
                let name = clean_dossier_actor_label(inner);
                if !name.is_empty() && !is_axis_label(&name) {
                    header_actor = Some(name);
                }
            } else if let Some(rest) = t.strip_prefix("### ") {
                let name = clean_dossier_actor_label(rest);
                if !name.is_empty() && name.chars().count() <= 20 && !is_axis_label(&name) {
                    header_actor = Some(name);
                }
            } else if t.starts_with("[角色意识") && t.ends_with(']') {
                let inner = t.trim_start_matches('[').trim_end_matches(']').trim();
                let name = clean_dossier_actor_label(inner);
                if !name.is_empty() {
                    header_actor = Some(name);
                }
            }
        }

        if let Some(actor) = header_actor {
            blocks.push((actor, vec![line.to_string()]));
        } else if let Some(last) = blocks.last_mut() {
            last.1.push(line.to_string());
        }
    }

    blocks
        .into_iter()
        .map(|(actor, lines)| (actor, lines.join("\n").trim().to_string()))
        .filter(|(_, body)| !body.is_empty())
        .collect()
}

/// Build KV-cache-safe `AttributedLoreHit`s from the active branch's Persona Dossier entries
/// without scene visibility restrictions (omniscient / legacy caller wrapper).
#[allow(dead_code)]
pub(crate) fn build_persona_dossier_lorebook_hits(
    session: &TheaterSession,
    leaf_id: Option<&str>,
    recent_turn_texts: &[String],
    user_text: &str,
) -> Vec<AttributedLoreHit> {
    build_persona_dossier_lorebook_hits_scoped(
        session,
        leaf_id,
        recent_turn_texts,
        user_text,
        None,
    )
}

/// Build KV-cache-safe `AttributedLoreHit`s from the active branch's Persona Dossier entries
/// while strictly enforcing an optional `TheaterSceneVisibilityScope`.
///
/// - When `!session.persona_analyzer_enabled`: returns `Vec::new()` immediately (disabled parity).
/// - When `scope` is `Some(s)` and `s.restricted`:
///   - `entry.constant == true` and `entry.group == "pinned"` are ONLY candidate flags and NEVER
///     bypass scene visibility.
///   - If `!s.presence_known`: actor-private / offstage dossiers are excluded (public cues only).
///   - If `s.presence_known`: only dossiers (or multi-actor blocks) whose actor matches
///     `s.present_actor_keys` / `s.present_actor_names` survive.
///   - Discipline note is appended ONLY AFTER visibility filtering succeeds with >= 1 non-empty hit.
/// - When `scope` is `None` or `!s.restricted` (omniscient mode): preserves full dossier injection.
fn actor_matches_key_set(actor_raw: &str, key_set: &std::collections::HashSet<String>) -> bool {
    if key_set.is_empty() {
        return false;
    }
    let cleaned = clean_dossier_actor_label(actor_raw);
    let actor_key = normalize_ontology_npc_key(&cleaned);
    let raw_key = normalize_ontology_npc_key(actor_raw);
    (!actor_key.is_empty() && key_set.contains(&actor_key))
        || (!raw_key.is_empty() && key_set.contains(&raw_key))
}

fn collect_mind_journal_actor_keys(
    journal: &TheaterMindJournal,
    projected_headers: &[(String, String)],
) -> std::collections::HashSet<String> {
    let mut keys = std::collections::HashSet::new();
    let mut insert_key = |raw: &str| {
        let cleaned = clean_dossier_actor_label(raw);
        let ck = normalize_ontology_npc_key(&cleaned);
        if !ck.is_empty() {
            keys.insert(ck);
        }
        let rk = normalize_ontology_npc_key(raw);
        if !rk.is_empty() {
            keys.insert(rk);
        }
    };
    for actor in &journal.actors {
        insert_key(&actor.actor_id);
        insert_key(&actor.canonical_name);
        for alias in &actor.aliases {
            insert_key(alias);
        }
    }
    for (header, _) in projected_headers {
        insert_key(header);
    }
    keys
}

pub(crate) fn build_persona_dossier_lorebook_hits_scoped(
    session: &TheaterSession,
    leaf_id: Option<&str>,
    recent_turn_texts: &[String],
    user_text: &str,
    scope: Option<&TheaterSceneVisibilityScope>,
) -> Vec<AttributedLoreHit> {
    build_persona_dossier_lorebook_hits_scoped_with_narrative_mode(
        session,
        leaf_id,
        recent_turn_texts,
        user_text,
        scope,
        true,
    )
}

#[derive(Debug, Clone, Default)]
pub(crate) struct PersonaDossierInjectionTelemetry {
    pub stale_dossier_count: usize,
    pub max_dossier_lag_floors: usize,
    pub blocked_perspective_dossiers: Vec<crate::domain::stage::BlockedPerspectiveDossierTrace>,
}

pub(crate) fn build_persona_dossier_lorebook_hits_scoped_with_narrative_mode(
    session: &TheaterSession,
    leaf_id: Option<&str>,
    recent_turn_texts: &[String],
    current_user_text: &str,
    visibility_scope: Option<&TheaterSceneVisibilityScope>,
    include_narrative_directives: bool,
) -> Vec<AttributedLoreHit> {
    build_persona_dossier_lorebook_hits_scoped_with_telemetry(
        session,
        leaf_id,
        recent_turn_texts,
        current_user_text,
        visibility_scope,
        include_narrative_directives,
        "",
        &[],
    )
    .0
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_persona_dossier_lorebook_hits_scoped_with_telemetry(
    session: &TheaterSession,
    leaf_id: Option<&str>,
    recent_turn_texts: &[String],
    current_user_text: &str,
    visibility_scope: Option<&TheaterSceneVisibilityScope>,
    include_narrative_directives: bool,
    player_name: &str,
    known_actors: &[String],
) -> (Vec<AttributedLoreHit>, PersonaDossierInjectionTelemetry) {
    let mut telemetry = PersonaDossierInjectionTelemetry::default();
    if !session.persona_analyzer_enabled {
        return (Vec::new(), telemetry);
    }
    let cfg = session
        .persona_analyzer_config
        .clone()
        .unwrap_or_else(default_universal_persona_analyzer_config);
    let is_four = is_living_mind_four_template(cfg.template_id.as_deref());
    let state = session.resolve_branch_persona_state(leaf_id);
    if !is_four && state.entries.is_empty() {
        return (Vec::new(), telemetry);
    }
    if is_four && session.mind_journal.is_none() && state.entries.is_empty() {
        return (Vec::new(), telemetry);
    }

    let branch_node_ids: Vec<String> = session
        .path_node_refs(leaf_id)
        .into_iter()
        .map(|n| n.id.clone())
        .collect();
    let current_floor = branch_node_ids.len();

    let restricted_scope = visibility_scope.filter(|s| s.restricted);
    let mut hits = Vec::new();
    let mut suppressed_legacy_actor_keys: std::collections::HashSet<String> =
        std::collections::HashSet::new();

    if is_four {
        if let Some(ref journal) = session.mind_journal {
            let ancestor_ids = &branch_node_ids;
            let restricted = restricted_scope.is_some();
            let presence_known = restricted_scope.map(|s| s.presence_known).unwrap_or(true);
            let mut present_keys: Vec<String> = Vec::new();
            if let Some(s) = restricted_scope {
                present_keys.extend(s.present_actor_keys.iter().cloned());
                present_keys.extend(s.present_actor_names.iter().cloned());
            }

            let budget_profile = session.budget_tier.profile();
            let cue_max_chars = budget_profile
                .consciousness_cue_max_chars
                .max(DEFAULT_LIVING_MIND_CUE_MAX_CHARS);
            let cue_max_tokens = budget_profile.consciousness_cue_max_tokens.max(1);
            let cues = project_living_mind_prompt_cues_with_budgets(
                journal,
                ancestor_ids,
                restricted,
                &present_keys,
                presence_known,
                cue_max_chars,
                cue_max_tokens,
            );
            suppressed_legacy_actor_keys = collect_mind_journal_actor_keys(journal, &cues);

            let depth = cfg.kv_safe_depth as usize;
            let position = crate::domain::stage::LorebookPosition::AtDepth;
            for (idx, (header, body)) in cues.into_iter().enumerate() {
                let h = header.trim();
                let b = body.trim();
                if h.is_empty() || b.is_empty() {
                    continue;
                }
                let hit_display_name = if h.starts_with("[意识系统]") {
                    h.to_string()
                } else {
                    format!("[意识系统] {}", h.trim_matches(['[', ']']).trim())
                };
                hits.push(AttributedLoreHit {
                    worldbook_name: "四元意识投影".into(),
                    hit: crate::domain::stage::LorebookMatch {
                        id: format!("__elaina_living_mind_cue_{idx}__"),
                        name: hit_display_name,
                        content: format!("{h}\n{b}"),
                        priority: 12,
                        order: 78 + idx as i32,
                        position,
                        depth,
                        role: PromptRole::System,
                        outlet_name: None,
                        score: 1.0,
                        matched_by_keyword: false,
                        matched_by_semantic: false,
                        matched_by_recursion: false,
                        matched_by_sticky: false,
                        constant: true,
                    },
                });
            }
        }
    }

    let mut scan_corpus = String::new();
    for line in recent_turn_texts.iter().rev().take(6) {
        scan_corpus.push_str(line);
        scan_corpus.push('\n');
    }
    scan_corpus.push_str(current_user_text);
    let scan_lc = scan_corpus.to_ascii_lowercase();

    for entry in &state.entries {
        if !entry.enabled
            || (entry.content.trim().is_empty()
                && entry.ontology_mind.as_ref().is_none_or(|m| !m.has_any_axis()))
        {
            continue;
        }
        let is_always_on = entry.constant || entry.group == "pinned";
        let keyword_matched = if is_always_on {
            false
        } else {
            let mut kws: Vec<&str> = Vec::new();
            if !entry.output_key.trim().is_empty() {
                kws.push(entry.output_key.trim());
            }
            for ek in &entry.extra_keys {
                if !ek.trim().is_empty() {
                    kws.push(ek.trim());
                }
            }
            kws.iter()
                .any(|kw| scan_lc.contains(&kw.to_ascii_lowercase()))
        };
        if !is_always_on && !keyword_matched {
            continue;
        }

        let header = if entry.title.trim().is_empty() {
            entry.output_key.trim()
        } else {
            entry.title.trim()
        };

        // Avoid projecting BOTH generations for any actor already managed by `mind_journal`.
        if is_four && !suppressed_legacy_actor_keys.is_empty() {
            if let Some(ref mind) = entry.ontology_mind {
                let actor_name = if !mind.character_name.trim().is_empty() {
                    mind.character_name.as_str()
                } else {
                    header
                };
                if actor_matches_key_set(actor_name, &suppressed_legacy_actor_keys) {
                    continue;
                }
            } else {
                let mut owner_candidates: Vec<&str> = Vec::new();
                if let Some(tid_actor) = entry.task_id.strip_prefix("ontology_npc::") {
                    if !tid_actor.trim().is_empty() {
                        owner_candidates.push(tid_actor.trim());
                    }
                }
                if !is_generic_dossier_title(&entry.title) {
                    owner_candidates.push(entry.title.trim());
                }
                if !is_generic_dossier_title(&entry.output_key) {
                    owner_candidates.push(entry.output_key.trim());
                }
                if owner_candidates
                    .iter()
                    .any(|owner| actor_matches_key_set(owner, &suppressed_legacy_actor_keys))
                {
                    continue;
                }
            }
        }

        let formatted_content = if let Some(s) = restricted_scope {
            if !s.presence_known {
                // Presence unknown -> restricted mode falls back to public cues only.
                continue;
            }
            if let Some(ref mind) = entry.ontology_mind {
                let actor_name = if !mind.character_name.trim().is_empty() {
                    mind.character_name.as_str()
                } else {
                    header
                };
                if !actor_matches_visibility_scope(actor_name, s) {
                    continue;
                }
                format_ontology_mind_for_prompt(mind)
            } else {
                // Check multi-actor blocks inside freeform/legacy dossier content first.
                let parsed_cards = parse_ontology_npc_cards(&entry.content, "");
                if !parsed_cards.is_empty() {
                    let surviving: Vec<String> = parsed_cards
                        .iter()
                        .filter(|m| {
                            actor_matches_visibility_scope(&m.character_name, s)
                                && !(is_four
                                    && actor_matches_key_set(
                                        &m.character_name,
                                        &suppressed_legacy_actor_keys,
                                    ))
                        })
                        .map(format_ontology_mind_for_prompt)
                        .collect();
                    if surviving.is_empty() {
                        continue;
                    }
                    surviving.join("\n\n")
                } else {
                    let actor_blocks = split_multi_actor_dossier_blocks(&entry.content);
                    if !actor_blocks.is_empty() {
                        let surviving: Vec<&str> = actor_blocks
                            .iter()
                            .filter(|(actor, _)| {
                                actor_matches_visibility_scope(actor, s)
                                    && !(is_four
                                        && actor_matches_key_set(
                                            actor,
                                            &suppressed_legacy_actor_keys,
                                        ))
                            })
                            .map(|(_, body)| body.as_str())
                            .collect();
                        if surviving.is_empty() {
                            continue;
                        }
                        let joined = surviving.join("\n\n");
                        if header.is_empty() {
                            joined
                        } else {
                            format!("[动态人设档案 · {header}]\n{joined}")
                        }
                    } else {
                        // Single-actor or unattributed freeform dossier: identify owner strictly.
                        let mut owner_candidates: Vec<&str> = Vec::new();
                        if let Some(tid_actor) = entry.task_id.strip_prefix("ontology_npc::") {
                            if !tid_actor.trim().is_empty() {
                                owner_candidates.push(tid_actor.trim());
                            }
                        }
                        if !is_generic_dossier_title(&entry.title) {
                            owner_candidates.push(entry.title.trim());
                        }
                        if !is_generic_dossier_title(&entry.output_key) {
                            owner_candidates.push(entry.output_key.trim());
                        }
                        for ek in &entry.extra_keys {
                            if !is_generic_dossier_title(ek) {
                                owner_candidates.push(ek.trim());
                            }
                        }
                        // Fail-closed under restricted perspective: require verified match to a
                        // present actor (never let offstage or unattributed dossiers leak).
                        if owner_candidates.is_empty()
                            || !owner_candidates
                                .iter()
                                .any(|owner| actor_matches_visibility_scope(owner, s))
                        {
                            continue;
                        }
                        if header.is_empty() {
                            entry.content.trim().to_string()
                        } else {
                            format!("[动态人设档案 · {header}]\n{}", entry.content.trim())
                        }
                    }
                }
            }
        } else if let Some(ref mind) = entry.ontology_mind {
            format_ontology_mind_for_prompt(mind)
        } else if is_four && !suppressed_legacy_actor_keys.is_empty() {
            // In omniscient mode under `living_mind_four`, strip multi-actor legacy blocks for
            // actors already projected from `mind_journal` so neither generation duplicates.
            let parsed_cards = parse_ontology_npc_cards(&entry.content, "");
            if !parsed_cards.is_empty() {
                let surviving: Vec<String> = parsed_cards
                    .iter()
                    .filter(|m| {
                        !actor_matches_key_set(&m.character_name, &suppressed_legacy_actor_keys)
                    })
                    .map(format_ontology_mind_for_prompt)
                    .collect();
                if surviving.is_empty() {
                    continue;
                }
                surviving.join("\n\n")
            } else {
                let actor_blocks = split_multi_actor_dossier_blocks(&entry.content);
                if !actor_blocks.is_empty() {
                    let surviving: Vec<&str> = actor_blocks
                        .iter()
                        .filter(|(actor, _)| {
                            !actor_matches_key_set(actor, &suppressed_legacy_actor_keys)
                        })
                        .map(|(_, body)| body.as_str())
                        .collect();
                    if surviving.is_empty() {
                        continue;
                    }
                    let joined = surviving.join("\n\n");
                    if header.is_empty() {
                        joined
                    } else {
                        format!("[动态人设档案 · {header}]\n{joined}")
                    }
                } else if header.is_empty() {
                    entry.content.trim().to_string()
                } else {
                    format!("[动态人设档案 · {header}]\n{}", entry.content.trim())
                }
            }
        } else if header.is_empty() {
            entry.content.trim().to_string()
        } else {
            format!("[动态人设档案 · {header}]\n{}", entry.content.trim())
        };

        if formatted_content.trim().is_empty() {
            continue;
        }

        // Resolve entry's 1-based branch floor (preferring explicit `source_floor`, falling back
        // to `source_node_id` lookup along the active branch path).
        let entry_floor: Option<usize> = entry.source_floor.or_else(|| {
            entry.source_node_id.as_deref().and_then(|src| {
                branch_node_ids
                    .iter()
                    .position(|id| id == src)
                    .map(|idx| idx + 1)
            })
        });

        // P0-1 Read/Injection-side Self-Healing Perspective Contamination Firewall:
        // Block persisted legacy dossiers whose voice leaked between subject NPC and player.
        let subject_actor_opt = entry
            .ontology_mind
            .as_ref()
            .map(|m| m.character_name.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                crate::domain::stage::infer_task_subject_actor(
                    &entry.title,
                    &entry.task_id,
                    known_actors,
                    player_name,
                )
            })
            .or_else(|| {
                crate::domain::stage::infer_task_subject_actor(
                    &entry.output_key,
                    &entry.task_id,
                    known_actors,
                    player_name,
                )
            });
        if let Some(ref subj) = subject_actor_opt {
            let contam = crate::domain::stage::detect_persona_perspective_contamination(
                subj,
                player_name,
                &entry.content,
            )
            .or_else(|| {
                crate::domain::stage::detect_persona_perspective_contamination(
                    subj,
                    player_name,
                    &formatted_content,
                )
            });
            if let Some(hit) = contam {
                tracing::warn!(
                    session_id = %session.id,
                    task_id = %entry.task_id,
                    subject_actor = %hit.subject_actor,
                    reason = %hit.reason,
                    "Read-side perspective firewall blocked contaminated persona dossier"
                );
                telemetry
                    .blocked_perspective_dossiers
                    .push(crate::domain::stage::BlockedPerspectiveDossierTrace {
                        task_id: entry.task_id.clone(),
                        subject_actor: hit.subject_actor,
                        reason: hit.reason,
                        source_floor: entry_floor,
                    });
                continue;
            }
        }

        // P0-4 Background Dossier Staleness Lag Stamping:
        // When an injected dossier trails behind the latest active branch floor by >= 1 floor,
        // stamp an explicit precedence notice so newer prose overrides stale assumptions.
        let mut final_injected_content = formatted_content;
        if let Some(ef) = entry_floor {
            if ef > 0 && current_floor > ef {
                let lag_floors = current_floor - ef;
                telemetry.stale_dossier_count += 1;
                telemetry.max_dossier_lag_floors =
                    telemetry.max_dossier_lag_floors.max(lag_floors);
                let next_f = ef + 1;
                let stale_banner = format!(
                    "[档案水位：第 {ef} 幕，滞后最新第 {current_floor} 幕 {lag_floors} 幕 — 若与第 {next_f}..{current_floor} 幕最新正文或近期情节事实冲突，一律以最新正文为准]"
                );
                final_injected_content = format!("{stale_banner}\n{final_injected_content}");
            }
        }

        let matching_task = cfg.tasks.iter().find(|t| t.id == entry.task_id);
        let (position, depth) = if cfg.use_kv_safe_depth {
            (
                crate::domain::stage::LorebookPosition::AtDepth,
                cfg.kv_safe_depth as usize,
            )
        } else {
            let task_pos = matching_task.map(|t| t.position).unwrap_or(4);
            let task_depth = entry
                .depth_override
                .unwrap_or_else(|| matching_task.map(|t| t.depth).unwrap_or(2));
            let pos = match task_pos {
                0 => crate::domain::stage::LorebookPosition::BeforeChar,
                1 => crate::domain::stage::LorebookPosition::AfterChar,
                _ => crate::domain::stage::LorebookPosition::AtDepth,
            };
            (pos, task_depth as usize)
        };

        let hit_display_name = if header.is_empty() {
            "[意识系统] 动态人设档案".to_string()
        } else if header.starts_with("[意识系统]") {
            header.to_string()
        } else {
            format!("[意识系统] {header}")
        };
        hits.push(AttributedLoreHit {
            worldbook_name: "动态人设档案".into(),
            hit: crate::domain::stage::LorebookMatch {
                id: format!("__elaina_persona_dossier_{}__", entry.id),
                name: hit_display_name,
                content: final_injected_content,
                priority: 12,
                order: entry.order,
                position,
                depth,
                role: PromptRole::System,
                outlet_name: None,
                score: 1.0,
                matched_by_keyword: keyword_matched,
                matched_by_semantic: false,
                matched_by_recursion: false,
                matched_by_sticky: false,
                constant: is_always_on,
            },
        });
    }
    if !hits.is_empty() {
        if let Some(discipline) =
            resolve_effective_discipline_note_for_preset(&cfg, include_narrative_directives)
        {
            hits[0].hit.content = format!("[意识演出纪律]\n{discipline}\n\n{}", hits[0].hit.content);
        }
    }
    (hits, telemetry)
}

/// Parse single-call 3-card structured output delimited by `===CARD:<task_id>===` markers
/// into a map of `task.id -> trimmed section content`.
pub(crate) fn parse_combined_consciousness_cards(
    raw: &str,
    tasks: &[TheaterPersonaAnalyzerTask],
) -> BTreeMap<String, String> {
    let mut sections: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current_task_id: Option<String> = None;

    for raw_line in raw.replace("\r\n", "\n").lines() {
        let trimmed = raw_line
            .trim()
            .trim_start_matches('#')
            .trim()
            .trim_matches('*')
            .trim_matches('`')
            .trim();

        if let Some(inner) = trimmed
            .strip_prefix("===")
            .and_then(|s| s.strip_suffix("==="))
            .map(str::trim)
        {
            let rest = inner
                .strip_prefix("CARD:")
                .or_else(|| inner.strip_prefix("card:"))
                .or_else(|| inner.strip_prefix("Card:"))
                .or_else(|| {
                    let lower = inner.to_ascii_lowercase();
                    lower
                        .strip_prefix("card")
                        .and_then(|after| after.trim_start().strip_prefix(':'))
                        .map(|_| inner.split_once(':').map(|(_, rhs)| rhs).unwrap_or(""))
                });
            if let Some(key_raw) = rest {
                let key = key_raw.trim();
                let matched_id = tasks
                    .iter()
                    .find(|t| {
                        t.id.eq_ignore_ascii_case(key)
                            || (!t.output_key.trim().is_empty()
                                && t.output_key.trim().eq_ignore_ascii_case(key))
                            || (!t.display_name.trim().is_empty()
                                && t.display_name.trim().eq_ignore_ascii_case(key))
                    })
                    .map(|t| t.id.clone());
                current_task_id = matched_id;
                continue;
            }
        }

        if let Some(ref tid) = current_task_id {
            sections.entry(tid.clone()).or_default().push(raw_line.to_string());
        }
    }

    let mut out = BTreeMap::new();
    for (tid, lines) in sections {
        let joined = lines.join("\n").trim().to_string();
        if !joined.is_empty() {
            out.insert(tid, joined);
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn build_ontology_analyzer_messages(
    config: &TheaterPersonaAnalyzerConfig,
    is_deep: bool,
    card: &CharacterCard,
    persona: &UserPersona,
    branch_state: &TheaterBranchPersonaState,
    latest_stat_data: Option<&Value>,
    commitments_summary: &str,
    lore_context: &str,
    memory_context: &str,
    incremental_turns: &[String],
) -> Vec<Value> {
    let mode_spec = if is_deep {
        concat!(
            "【是论（存在论）四维意识建档 · 深度模式】\n",
            "不要写“刚刚发生了什么”的事件摘要！请以存在论视角，为当前在场或剧情强关联的 1~3 位主要非玩家角色（NPC）各自建立独立意识卡，每位 NPC 约 200~280 字：\n",
            "1. [本质之是]（稳定基底）：从世界书/角色设定与长期经历提炼的核心本性、尊严/欲望锚点与内在结构性裂隙。若「既有档案」中该角色已确立本质且无重大命运转折，保持稳定继承勿漂移。\n",
            "2. [在世诠释]（认知滤镜）：列出「已知」「盲区（严禁提及或猜中）」以及「意义投射」——同样的客观事件，在她/他自己的底色滤镜下意味着什么、产生了什么偏差解读。\n",
            "3. [为他面具]（关系镜映）：对外维系的面具与真实自处的落差；玩家或他者的态度（冷处理/顺从/揭穿/试探）如何反过来动摇或加固其自我认同，及至多一处极克制的细微非语言破绽。\n",
            "4. [向未来生成]（持续筹划与临界点）：哪怕本幕已暂离现场，她/他独立于玩家之外此刻正在推进什么、内心往哪个方向发酵，耐心余量与何种具体触发会击穿其自我叙事引发不可逆转向。"
        )
    } else {
        concat!(
            "【是论（存在论）意识建档 · 日常松弛模式】\n",
            "不要写“刚刚发生了什么”的流水账复述！请以精炼存在论视角，为当前在场或剧情强关联的 1~3 位主要非玩家角色（NPC）各自建立独立意识卡，每位 NPC 约 140~200 字，保持日常松弛、绝不凭空编造阴谋或过度戏剧化：\n",
            "1. [本质之是]（稳定基底）：从世界书/角色设定提炼的核心底色、尊严/兴致锚点与自我叙事；若既有档案已确立且无重大转折则保持稳定继承。\n",
            "2. [在世诠释]（知情边界与意义投射）：列出「已知」「盲区（严禁提及或猜中）」及她/他基于自身底色对近期互动的真实解读。\n",
            "3. [向未来生成]（独立议程与底线）：此刻或离场后的自身正事、真实兴致、耐心底线与日常节奏下的后续动向（反客服化、反无条件讨好）。\n",
            "（如有明显的表里落差，可简要补写 [为他面具] 一行；若日常坦率则可省略。）"
        )
    };

    let format_contract = concat!(
        "【输出格式硬约束】\n",
        "严格按以下格式逐位输出每个主要 NPC（1~3 位），禁止输出开场白、总结、思考过程或哲学学术腔，用具体平实的心理与行动事实表达：\n",
        "===NPC:角色名===\n",
        "[在场状态] 在场 / 离场演化 / 潜在牵连\n",
        "[本质之是] ……\n",
        "[在世诠释] ……\n",
        "[为他面具] ……\n",
        "[向未来生成] ……"
    );

    let mut sys_parts = vec![
        NEUTRAL_LITERARY_ANALYSIS_FRAMING.to_string(),
        mode_spec.to_string(),
        build_npc_target_discipline_block(&card.name, &persona.name),
        format_contract.to_string(),
    ];
    if config.sanitize_cliches {
        sys_parts.push(
            "【语言约束】直陈人物内核、认知滤镜与动向事实；严禁在内容中出现“本体论/意向性/他者凝视/存在主义”等学术黑话，也严禁堆砌感官修辞、抒情比喻或“情感账户/心弦/涟漪”等套话。".into(),
        );
    }

    let mut user_sections = vec![build_role_identity_section(&card.name, &persona.name)];
    let card_desc: String = card.description.chars().take(2400).collect();
    if !card_desc.trim().is_empty() {
        user_sections.push(format!("### 角色核心设定（{}）\n{}", card.name, card_desc.trim()));
    }
    if !card.personality.trim().is_empty() {
        let pers: String = card.personality.chars().take(800).collect();
        user_sections.push(format!("### 性格基线\n{}", pers.trim()));
    }
    if !lore_context.trim().is_empty() {
        user_sections.push(format!(
            "### 角色与世界书设定（核心底色与主要配角来源）\n{}",
            lore_context.trim()
        ));
    }
    if !memory_context.trim().is_empty() {
        user_sections.push(format!(
            "### 客观前情与记忆台账（编年史 & 记忆表 — 用于跨幕因果推演，严禁流水账复述）\n{}",
            memory_context.trim()
        ));
    }
    if let Some(stat) = latest_stat_data {
        if let Ok(pretty) = serde_json::to_string(stat) {
            let capped: String = pretty.chars().take(1800).collect();
            if !capped.trim().is_empty() && capped != "{}" {
                user_sections.push(format!(
                    "### 当前分支状态变量 (statData)\n```json\n{capped}\n```"
                ));
            }
        }
    }
    if !commitments_summary.trim().is_empty() {
        let bounded: String = commitments_summary
            .trim()
            .chars()
            .take(MAX_PERSONA_COMMITMENT_SUMMARY_CHARS)
            .collect();
        user_sections.push(format!(
            "### 当前权威约定与角色认知台账（只读参考，请勿与之矛盾）\n{bounded}"
        ));
    }

    let player_key = normalize_ontology_npc_key(&persona.name);
    let mut prev_npc_blocks = Vec::new();
    for entry in &branch_state.entries {
        if let Some(ref mind) = entry.ontology_mind {
            let npc_key = normalize_ontology_npc_key(&mind.character_name);
            if !player_key.is_empty() && npc_key == player_key {
                continue;
            }
            let body = format_ontology_mind_body(mind);
            if !body.is_empty() {
                prev_npc_blocks.push(format!(
                    "===NPC:{}===\n[在场状态] {}\n{}",
                    mind.character_name,
                    crate::domain::stage::persona_analyzer::ontology_presence_label_zh(
                        &mind.presence
                    ),
                    body
                ));
            }
        }
    }
    if !prev_npc_blocks.is_empty() {
        user_sections.push(format!(
            "### 既有角色「是论」意识档案（其中「本质之是」为稳定底色，非重大命运转折请继承勿漂移；其余维度随最新剧情演进）\n{}",
            prev_npc_blocks.join("\n\n")
        ));
    }

    user_sections.push(format!(
        "### 近期剧情（共 {} 幕）\n{}",
        incremental_turns.len(),
        incremental_turns.join("\n\n")
    ));

    vec![
        json!({ "role": "system", "content": sys_parts.join("\n\n") }),
        json!({ "role": "user", "content": user_sections.join("\n\n") }),
    ]
}

#[allow(clippy::too_many_arguments)]
fn build_combined_deep_analyzer_messages(
    config: &TheaterPersonaAnalyzerConfig,
    deep_tasks: &[TheaterPersonaAnalyzerTask],
    card: &CharacterCard,
    persona: &UserPersona,
    worldbooks: &[Worldbook],
    branch_state: &TheaterBranchPersonaState,
    latest_stat_data: Option<&Value>,
    commitments_summary: &str,
    lore_context: &str,
    memory_context: &str,
    incremental_turns: &[String],
) -> Vec<Value> {
    let mut sys_parts = vec![
        NEUTRAL_LITERARY_ANALYSIS_FRAMING.to_string(),
        "请一次完成以下全部意识卡片的滚动覆盖更新（仅追踪当前在场或剧情强关联的 1~3 位主要非玩家角色 NPC，按「【角色名】」分段，严禁侧写玩家；每张卡约 150~300 字）。".to_string(),
        build_npc_target_discipline_block(&card.name, &persona.name),
    ];

    let mut format_lines = vec![
        "【输出格式硬约束】严格按以下分隔标记依次输出每张卡片正文，禁止省略标记、禁止改写标记名、禁止在标记外添加开场白或总结：".to_string(),
    ];
    for task in deep_tasks {
        let mut task_prompt = resolve_task_prompt_template(task, card, worldbooks);
        task_prompt = task_prompt
            .replace("{{char}}", &card.name)
            .replace("{{user}}", &persona.name);
        format_lines.push(format!(
            "===CARD:{}===\n（{} · {}）\n{}",
            task.id,
            task.display_name,
            task.output_key,
            task_prompt.trim()
        ));
    }
    sys_parts.push(format_lines.join("\n\n"));

    if config.sanitize_cliches {
        sys_parts.push(
            "【输出风格约束】直陈客观信息差、内在摩擦与独立动机；不要输出思维链或客套寒暄，严禁堆砌感官修辞、抒情比喻或套话。".into(),
        );
    }

    let mut user_sections = vec![build_role_identity_section(&card.name, &persona.name)];
    let card_desc: String = card.description.chars().take(2400).collect();
    if !card_desc.trim().is_empty() {
        user_sections.push(format!("### 角色核心设定（{}）\n{}", card.name, card_desc.trim()));
    }
    if !card.personality.trim().is_empty() {
        let pers: String = card.personality.chars().take(800).collect();
        user_sections.push(format!("### 性格基线\n{}", pers.trim()));
    }
    if !lore_context.trim().is_empty() {
        user_sections.push(format!(
            "### 角色与世界书设定（核心底色与配角来源）\n{}",
            lore_context.trim()
        ));
    }
    if !memory_context.trim().is_empty() {
        user_sections.push(format!(
            "### 客观前情与记忆台账（编年史 & 记忆表 — 用于跨幕因果推演，严禁流水账复述）\n{}",
            memory_context.trim()
        ));
    }
    if deep_tasks.iter().any(|t| t.read_chat_vars) {
        if let Some(stat) = latest_stat_data {
            if let Ok(pretty) = serde_json::to_string(stat) {
                let capped: String = pretty.chars().take(1800).collect();
                if !capped.trim().is_empty() && capped != "{}" {
                    user_sections.push(format!(
                        "### 当前分支状态变量 (statData)\n```json\n{capped}\n```"
                    ));
                }
            }
        }
    }

    if !commitments_summary.trim().is_empty() {
        let bounded: String = commitments_summary
            .trim()
            .chars()
            .take(MAX_PERSONA_COMMITMENT_SUMMARY_CHARS)
            .collect();
        user_sections.push(format!(
            "### 当前权威约定与角色认知台账（只读参考，请勿与之矛盾，勿重复抄录明细）\n{bounded}"
        ));
    }

    let mut prev_blocks = Vec::new();
    for task in deep_tasks {
        if let Some(prev) = branch_state.entries.iter().find(|e| {
            e.task_id == task.id
                || (!task.output_key.is_empty() && e.output_key == task.output_key)
        }) {
            if !prev.content.trim().is_empty() {
                prev_blocks.push(format!(
                    "===CARD:{}===\n{}",
                    task.id,
                    prev.content.trim()
                ));
            }
        }
    }
    if !prev_blocks.is_empty() {
        user_sections.push(format!(
            "### 上一版意识卡片（请在此基础上滚动覆盖演进，保留仍有效的边界与底线）\n{}",
            prev_blocks.join("\n\n")
        ));
    }
    user_sections.push(format!(
        "### 最新增量剧情（共 {} 幕）\n{}",
        incremental_turns.len(),
        incremental_turns.join("\n\n")
    ));

    vec![
        json!({ "role": "system", "content": sys_parts.join("\n\n") }),
        json!({ "role": "user", "content": user_sections.join("\n\n") }),
    ]
}

fn is_player_name_for_mind(raw: &str, player_names: &[&str]) -> bool {
    let key = normalize_ontology_npc_key(raw);
    if key.is_empty() {
        return false;
    }
    for &builtin in &["user", "{{user}}", "玩家", "主角(玩家)", "主角（玩家）"] {
        if key == normalize_ontology_npc_key(builtin) {
            return true;
        }
    }
    player_names
        .iter()
        .any(|p| {
            let pk = normalize_ontology_npc_key(p);
            !pk.is_empty() && pk == key
        })
}

fn sanitize_evidence_id_suffix(raw: &str, fallback_idx: usize) -> String {
    let mut out = String::with_capacity(raw.len().min(48));
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            if out.len() < 48 {
                out.push(ch);
            }
        } else if !out.ends_with('_') && out.len() < 48 {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        format!("item_{fallback_idx}")
    } else {
        trimmed.to_string()
    }
}

fn merge_seeded_actors_and_evidence(
    journal: &mut TheaterMindJournal,
    seeded_actors: &[TheaterMindActorRef],
    seeded_evidence: &[TheaterMindEvidenceRef],
    player_names: &[&str],
) {
    for actor in seeded_actors {
        if is_player_name_for_mind(&actor.canonical_name, player_names)
            || is_player_name_for_mind(&actor.actor_id, player_names)
        {
            continue;
        }
        let target_key = normalize_ontology_npc_key(&actor.canonical_name);
        let exists = journal.actors.iter().any(|existing| {
            existing.actor_id == actor.actor_id
                || (!target_key.is_empty()
                    && (normalize_ontology_npc_key(&existing.canonical_name) == target_key
                        || existing
                            .aliases
                            .iter()
                            .any(|a| normalize_ontology_npc_key(a) == target_key)))
        });
        if !exists {
            journal.actors.push(actor.clone());
        }
    }
    for ev in seeded_evidence {
        if !journal.evidence.iter().any(|existing| existing.id == ev.id) {
            journal.evidence.push(ev.clone());
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn seed_living_mind_actors_and_evidence(
    session: &TheaterSession,
    card: &CharacterCard,
    worldbooks: &[Worldbook],
    branch_nodes: &[&TheaterStoryNode],
    covered_node_ids: &[String],
    resolved_leaf_id: &str,
    branch_state: &TheaterBranchPersonaState,
    task: &TheaterPersonaAnalyzerTask,
    fp: &TheaterPersonaFormatProtection,
    incremental_turns: &[String],
    player_names: &[&str],
) -> (Vec<TheaterMindActorRef>, Vec<TheaterMindEvidenceRef>) {
    let existing_journal = session.mind_journal.as_ref();
    let existing_non_player_count = existing_journal
        .map(|j| {
            j.actors
                .iter()
                .filter(|a| {
                    !is_player_name_for_mind(&a.canonical_name, player_names)
                        && !is_player_name_for_mind(&a.actor_id, player_names)
                })
                .count()
        })
        .unwrap_or(0);

    let mut seeded_actors: Vec<TheaterMindActorRef> = Vec::new();
    let mut seen_actor_keys: std::collections::HashSet<String> = std::collections::HashSet::new();
    if let Some(j) = existing_journal {
        for a in &j.actors {
            let k1 = normalize_ontology_npc_key(&a.canonical_name);
            if !k1.is_empty() {
                seen_actor_keys.insert(k1);
            }
            let k2 = normalize_ontology_npc_key(&a.actor_id);
            if !k2.is_empty() {
                seen_actor_keys.insert(k2);
            }
            for al in &a.aliases {
                let ka = normalize_ontology_npc_key(al);
                if !ka.is_empty() {
                    seen_actor_keys.insert(ka);
                }
            }
        }
    }

    let max_new_actors = 3usize.saturating_sub(existing_non_player_count);
    let mut try_push_actor = |raw_name: &str, source: &str, author_entity_id: Option<String>| {
        if seeded_actors.len() >= max_new_actors {
            return;
        }
        let cleaned = clean_dossier_actor_label(raw_name);
        let canonical = cleaned.trim();
        if canonical.is_empty()
            || is_generic_dossier_title(canonical)
            || is_player_name_for_mind(canonical, player_names)
        {
            return;
        }
        let key = normalize_ontology_npc_key(canonical);
        if key.is_empty() || seen_actor_keys.contains(&key) {
            return;
        }
        // Prevent polluted descriptor duplicates when a clean canonical actor already exists
        // as a substring (e.g. "结月缘表里" when "结月缘" is already registered).
        let overlaps_existing = seen_actor_keys.iter().any(|ek| {
            ek.chars().count() >= 2 && (key.contains(ek.as_str()) || ek.contains(key.as_str()))
        });
        if overlaps_existing {
            return;
        }
        seen_actor_keys.insert(key.clone());
        seeded_actors.push(TheaterMindActorRef {
            actor_id: format!("actor_{key}"),
            author_entity_id,
            canonical_name: canonical.to_string(),
            aliases: Vec::new(),
            source: source.to_string(),
            first_seen_node_id: Some(resolved_leaf_id.to_string()),
        });
    };

    // 1. Present / known NPCs from branch universal state (if any).
    let univ_state = session.resolve_branch_universal_state(Some(resolved_leaf_id));
    for ch in univ_state.characters.iter().filter(|c| c.present) {
        try_push_actor(&ch.name, "universal_state", Some(ch.id.clone()));
    }
    for ch in univ_state.characters.iter().filter(|c| !c.present) {
        try_push_actor(&ch.name, "universal_state", Some(ch.id.clone()));
    }

    // 2. Existing ontology_mind entries on branch (if migrating into living_mind_four).
    for entry in &branch_state.entries {
        if let Some(ref mind) = entry.ontology_mind {
            try_push_actor(&mind.character_name, "ontology_dossier", None);
        }
    }

    // 3. Active matched actor-profile lorebook entries.
    let recent_lc = incremental_turns.join("\n").to_ascii_lowercase();
    let mut lore_actor_names: Vec<(String, String)> = Vec::new();
    for entry in card
        .lorebook
        .iter()
        .chain(worldbooks.iter().flat_map(|wb| wb.entries.iter()))
    {
        if !entry.enabled
            || is_lore_entry_meta_or_ui_noise(&entry.name, &entry.content)
            || is_player_profile_entry(entry, player_names)
        {
            continue;
        }
        let cleaned_body = clean_lore_entry_preserving_paragraphs(&entry.content);
        if cleaned_body.is_empty() {
            continue;
        }
        let bucket = classify_lore_section_bucket(&entry.name, &entry.keys, &cleaned_body, &[]);
        if bucket != LoreSectionBucket::ActorProfile {
            continue;
        }
        let matched = entry.constant || lore_entry_matches_context(entry, &recent_lc);
        if !matched {
            continue;
        }
        let candidate_label =
            extract_actor_name_from_lore_entry(entry, &cleaned_body, player_names);
        if !candidate_label.trim().is_empty() && !is_generic_dossier_title(&candidate_label) {
            lore_actor_names.push((candidate_label, entry.id.clone()));
        }
    }
    let card_name_key = normalize_ontology_npc_key(&card.name);
    let any_actor_matches_card = !card_name_key.is_empty()
        && lore_actor_names
            .iter()
            .any(|(n, _)| normalize_ontology_npc_key(n) == card_name_key);
    let ensemble_title = is_ensemble_card_title(
        &card.name,
        lore_actor_names.len() + existing_non_player_count,
        any_actor_matches_card,
    );

    if !ensemble_title {
        try_push_actor(&card.name, "card", Some(card.id.clone()));
    }
    for (name, eid) in lore_actor_names {
        try_push_actor(&name, "lorebook", Some(eid));
    }

    // Seed grounded evidence refs (recent branch nodes + card bio + matched lorebook entries).
    let mut seeded_evidence: Vec<TheaterMindEvidenceRef> = Vec::new();
    let mut seen_ev_ids: std::collections::HashSet<String> = existing_journal
        .map(|j| j.evidence.iter().map(|e| e.id.clone()).collect())
        .unwrap_or_default();

    let covered_node_set: std::collections::HashSet<&str> =
        covered_node_ids.iter().map(String::as_str).collect();
    let recent_nodes_start = branch_nodes.len().saturating_sub(8);
    for (idx, node) in branch_nodes.iter().enumerate() {
        if idx < recent_nodes_start && !covered_node_set.contains(node.id.as_str()) {
            continue;
        }
        let ev_id = format!("ev_node_{}", node.id);
        if !seen_ev_ids.insert(ev_id.clone()) {
            continue;
        }
        let raw_ai = node
            .stage_turn
            .raw_output
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| {
                node.stage_turn
                    .beats
                    .iter()
                    .map(|b| b.display_text.trim())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            });
        let cleaned_ai = clean_turn_for_persona_analysis(&raw_ai, task, fp);
        let excerpt_raw = match (
            node.user_input.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            cleaned_ai.trim().is_empty(),
        ) {
            (Some(u), false) => format!("{u} / {}", cleaned_ai.trim()),
            (Some(u), true) => u.to_string(),
            (None, false) => cleaned_ai,
            (None, true) => String::new(),
        };
        let source_rev = super::universal_state::story_node_content_fingerprint(session, &node.id)
            .map(|f| f.to_string())
            .unwrap_or_else(|| "1".into());
        seeded_evidence.push(TheaterMindEvidenceRef {
            id: ev_id,
            kind: "scene".into(),
            source_id: format!("node:{}", node.id),
            source_revision: source_rev,
            node_id: Some(node.id.clone()),
            scope: "scene".into(),
            owner: card.name.clone(),
            excerpt: trim_chars_with_ellipsis(&excerpt_raw, 140),
            invalidated: false,
        });
    }

    if !card.description.trim().is_empty() && seen_ev_ids.insert("ev_card_bio".into()) {
        let cleaned_desc = clean_lore_entry_preserving_paragraphs(&card.description);
        seeded_evidence.push(TheaterMindEvidenceRef {
            id: "ev_card_bio".into(),
            kind: "card".into(),
            source_id: format!("card:{}", card.id),
            source_revision: if card.character_version.trim().is_empty() {
                "1".into()
            } else {
                card.character_version.clone()
            },
            node_id: None,
            scope: "card".into(),
            owner: card.name.clone(),
            excerpt: trim_chars_with_ellipsis(&cleaned_desc, 140),
            invalidated: false,
        });
    }

    let mut lore_ev_count = 0usize;
    for (idx, entry) in card
        .lorebook
        .iter()
        .chain(worldbooks.iter().flat_map(|wb| wb.entries.iter()))
        .enumerate()
    {
        if lore_ev_count >= 6 {
            break;
        }
        if !entry.enabled
            || is_lore_entry_meta_or_ui_noise(&entry.name, &entry.content)
            || is_player_profile_entry(entry, player_names)
        {
            continue;
        }
        if !entry.constant && !lore_entry_matches_context(entry, &recent_lc) {
            continue;
        }
        let cleaned_body = clean_lore_entry_preserving_paragraphs(&entry.content);
        if cleaned_body.is_empty() {
            continue;
        }
        let ev_id = format!("ev_lore_{}", sanitize_evidence_id_suffix(&entry.id, idx));
        if !seen_ev_ids.insert(ev_id.clone()) {
            continue;
        }
        seeded_evidence.push(TheaterMindEvidenceRef {
            id: ev_id,
            kind: "lorebook".into(),
            source_id: format!("lorebook:{}", entry.id),
            source_revision: "1".into(),
            node_id: None,
            scope: "lorebook".into(),
            owner: entry.name.clone(),
            excerpt: trim_chars_with_ellipsis(&cleaned_body, 140),
            invalidated: false,
        });
        lore_ev_count += 1;
    }

    (seeded_actors, seeded_evidence)
}

/// Deterministic quota-based 24-evidence selector for `living_mind_four` sidecar prompts.
///
/// Reserves slots across 4 pools (deduplicated by `ev.id`, redistributing spare capacity):
/// - **8**: covered / newest scene nodes on the active ancestor path (newest first)
/// - **8**: anchor & relationship evidence cited by active ideology/eros/legacy claims/beliefs/agendas
/// - **4**: counterexample & pending-proposal evidence (fissures, shifts, interpretations, pending events)
/// - **4**: author sources (`card` bio + `lorebook`)
fn select_living_mind_evidence_quota<'a>(
    journal: &'a TheaterMindJournal,
    ancestor_node_ids: &[String],
    covered_node_ids: &[String],
    views: &[TheaterMindActorView],
) -> Vec<&'a TheaterMindEvidenceRef> {
    const TOTAL_CAP: usize = 24;
    const QUOTA_NEW: usize = 8;
    const QUOTA_ANCHORS: usize = 8;
    const QUOTA_COUNTER_PROPOSALS: usize = 4;
    const QUOTA_AUTHOR: usize = 4;

    let anc_pos: std::collections::HashMap<&str, usize> = ancestor_node_ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();
    let covered_set: std::collections::HashSet<&str> =
        covered_node_ids.iter().map(String::as_str).collect();

    let mut active_evidence: Vec<(usize, &'a TheaterMindEvidenceRef)> = journal
        .evidence
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            !e.invalidated
                && e.node_id
                    .as_deref()
                    .map(|nid| anc_pos.contains_key(nid))
                    .unwrap_or(true)
        })
        .collect();
    if active_evidence.is_empty() {
        return Vec::new();
    }

    let mut anchor_ids: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut counter_proposal_ids: std::collections::HashSet<&str> =
        std::collections::HashSet::new();
    let mut anchor_node_ids: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut proposal_node_ids: std::collections::HashSet<&str> = std::collections::HashSet::new();

    for view in views {
        for opt_dom in [
            view.ideology.fieldology.as_ref(),
            view.ideology.ontology.as_ref(),
            view.ideology.epistemology.as_ref(),
            view.ideology.teleology.as_ref(),
        ] {
            if let Some(d) = opt_dom {
                for id in &d.evidence_ids {
                    anchor_ids.insert(id.as_str());
                }
            }
        }
        if let Some(ref eros) = view.ideology.eros {
            for id in &eros.evidence_ids {
                anchor_ids.insert(id.as_str());
            }
        }
        for claim in surviving_legacy_claims_for_view(view) {
            for id in &claim.evidence_ids {
                anchor_ids.insert(id.as_str());
            }
            if !claim.unresolved_counterexamples.is_empty() {
                for id in &claim.evidence_ids {
                    counter_proposal_ids.insert(id.as_str());
                }
            }
        }
        for b in view.beliefs.iter().filter(|b| b.superseded_by.is_none()) {
            if !b.as_of_node_id.trim().is_empty() {
                anchor_node_ids.insert(b.as_of_node_id.as_str());
            }
        }
        for shift in &view.ideology.shifts {
            if !shift.reverted {
                for id in &shift.evidence_ids {
                    counter_proposal_ids.insert(id.as_str());
                }
                if !shift.node_id.trim().is_empty() {
                    proposal_node_ids.insert(shift.node_id.as_str());
                }
            }
        }
        for interp in &view.interpretations {
            for id in &interp.support_evidence_ids {
                counter_proposal_ids.insert(id.as_str());
            }
            for id in &interp.counter_evidence_ids {
                counter_proposal_ids.insert(id.as_str());
            }
        }
        for ev in &view.events {
            if matches!(
                ev.status,
                TheaterMindEventStatus::Proposed | TheaterMindEventStatus::NeedsReview
            ) {
                for id in &ev.reinterprets_evidence_ids {
                    counter_proposal_ids.insert(id.as_str());
                }
                for nid in &ev.origin_node_ids {
                    proposal_node_ids.insert(nid.as_str());
                }
            }
        }
    }

    // Helper: sort scene evidence newest-ancestor-first (higher anc_pos first), then newest journal idx.
    let sort_newest_first = |list: &mut Vec<(usize, &'a TheaterMindEvidenceRef)>| {
        list.sort_by(|(idx_a, a), (idx_b, b)| {
            let pos_a = a
                .node_id
                .as_deref()
                .and_then(|nid| anc_pos.get(nid).copied())
                .unwrap_or(0);
            let pos_b = b
                .node_id
                .as_deref()
                .and_then(|nid| anc_pos.get(nid).copied())
                .unwrap_or(0);
            pos_b.cmp(&pos_a).then_with(|| idx_b.cmp(idx_a))
        });
    };

    // Bucket 1: covered nodes first (newest first), then other recent scene nodes (newest first).
    let mut bucket_new_covered: Vec<(usize, &'a TheaterMindEvidenceRef)> = Vec::new();
    let mut bucket_new_recent: Vec<(usize, &'a TheaterMindEvidenceRef)> = Vec::new();
    let mut bucket_anchors: Vec<(usize, &'a TheaterMindEvidenceRef)> = Vec::new();
    let mut bucket_counter: Vec<(usize, &'a TheaterMindEvidenceRef)> = Vec::new();
    let mut bucket_author: Vec<(usize, &'a TheaterMindEvidenceRef)> = Vec::new();

    for &(orig_idx, ev) in &active_evidence {
        let nid = ev.node_id.as_deref();
        if ev.kind == "scene" || nid.is_some() {
            if nid.is_some_and(|n| covered_set.contains(n)) {
                bucket_new_covered.push((orig_idx, ev));
            } else {
                bucket_new_recent.push((orig_idx, ev));
            }
        }
        if anchor_ids.contains(ev.id.as_str())
            || nid.is_some_and(|n| anchor_node_ids.contains(n))
        {
            bucket_anchors.push((orig_idx, ev));
        }
        if counter_proposal_ids.contains(ev.id.as_str())
            || nid.is_some_and(|n| proposal_node_ids.contains(n))
        {
            bucket_counter.push((orig_idx, ev));
        }
        if ev.kind == "card" || ev.kind == "lorebook" {
            bucket_author.push((orig_idx, ev));
        }
    }

    sort_newest_first(&mut bucket_new_covered);
    sort_newest_first(&mut bucket_new_recent);
    let mut bucket_new = bucket_new_covered;
    bucket_new.extend(bucket_new_recent);

    sort_newest_first(&mut bucket_anchors);
    sort_newest_first(&mut bucket_counter);
    // Author bucket: prioritize `card` bio before `lorebook`, preserving deterministic journal order.
    bucket_author.sort_by(|(idx_a, a), (idx_b, b)| {
        let rank_a = if a.kind == "card" { 0usize } else { 1usize };
        let rank_b = if b.kind == "card" { 0usize } else { 1usize };
        rank_a.cmp(&rank_b).then_with(|| idx_a.cmp(idx_b))
    });
    sort_newest_first(&mut active_evidence);

    let mut selected: Vec<&'a TheaterMindEvidenceRef> = Vec::with_capacity(TOTAL_CAP);
    let mut seen: std::collections::HashSet<&'a str> = std::collections::HashSet::new();

    let mut take_from = |pool: &[(usize, &'a TheaterMindEvidenceRef)], limit: usize| {
        let mut taken = 0usize;
        for &(_, ev) in pool {
            if selected.len() >= TOTAL_CAP || taken >= limit {
                break;
            }
            if seen.insert(ev.id.as_str()) {
                selected.push(ev);
                taken += 1;
            }
        }
    };

    // Pass 1: guaranteed per-bucket quotas (8 / 8 / 4 / 4).
    take_from(&bucket_new, QUOTA_NEW);
    take_from(&bucket_anchors, QUOTA_ANCHORS);
    take_from(&bucket_counter, QUOTA_COUNTER_PROPOSALS);
    take_from(&bucket_author, QUOTA_AUTHOR);

    // Pass 2: redistribute any spare capacity in priority order up to TOTAL_CAP.
    take_from(&bucket_new, TOTAL_CAP);
    take_from(&bucket_anchors, TOTAL_CAP);
    take_from(&bucket_counter, TOTAL_CAP);
    take_from(&bucket_author, TOTAL_CAP);
    take_from(&active_evidence, TOTAL_CAP);

    selected
}

/// Extract exact surviving citable evidence IDs present in the post-trim sidecar messages
/// (strictly intersected with active-ancestry non-invalidated evidence in `journal`).
fn extract_surviving_citable_evidence_ids(
    messages: &[Value],
    journal: &TheaterMindJournal,
    ancestor_node_ids: &[String],
) -> std::collections::HashSet<String> {
    let anc_set: std::collections::HashSet<&str> =
        ancestor_node_ids.iter().map(String::as_str).collect();
    let valid_active: std::collections::HashSet<&str> = journal
        .evidence
        .iter()
        .filter(|e| {
            !e.invalidated
                && e.node_id
                    .as_deref()
                    .map(|nid| anc_set.contains(nid))
                    .unwrap_or(true)
        })
        .map(|e| e.id.as_str())
        .collect();

    let mut surviving = std::collections::HashSet::new();
    for msg in messages {
        if msg.get("role").and_then(Value::as_str) != Some("user") {
            continue;
        }
        let Some(content) = msg.get("content").and_then(Value::as_str) else {
            continue;
        };
        let mut in_evidence_section = false;
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("### ") {
                in_evidence_section = trimmed.contains("可引用有效证据列表");
                continue;
            }
            if !in_evidence_section {
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("- ") {
                if let Some((id_part, _)) = rest.split_once(" (") {
                    let ev_id = id_part.trim();
                    if valid_active.contains(ev_id) {
                        surviving.insert(ev_id.to_string());
                    }
                }
            }
        }
    }
    surviving
}

#[allow(clippy::too_many_arguments)]
fn build_living_mind_four_analyzer_messages(
    analyzer_cfg: &TheaterPersonaAnalyzerConfig,
    task: &TheaterPersonaAnalyzerTask,
    card: &CharacterCard,
    persona: &UserPersona,
    worldbooks: &[Worldbook],
    working_journal: &TheaterMindJournal,
    ancestor_node_ids: &[String],
    covered_node_ids: &[String],
    latest_stat_data: Option<&Value>,
    commitments_summary: &str,
    lore_context: &str,
    memory_context: &str,
    incremental_turns: &[String],
    player_names: &[&str],
) -> Vec<Value> {
    let mut prompt = resolve_task_prompt_template(task, card, worldbooks);
    // Auto-upgrade ONLY untouched shipped built-in `mind_four_journal` prompt snapshots
    // (provenance + content-fingerprint verified via `should_refresh_builtin_living_mind_four_task`)
    // so user-edited prompts, external `prompt_key`, and RUBY templates remain 100% untouched.
    if should_refresh_builtin_living_mind_four_task(analyzer_cfg, task) {
        if let Some(fresh_builtin) =
            crate::domain::stage::living_mind_four_persona_analyzer_config()
                .tasks
                .into_iter()
                .next()
                .map(|t| t.prompt_template)
        {
            prompt = fresh_builtin;
        }
    }
    prompt = prompt
        .replace("{{char}}", &card.name)
        .replace("{{user}}", &persona.name);

    let sys_parts = vec![
        NEUTRAL_LITERARY_ANALYSIS_FRAMING.to_string(),
        prompt,
        build_npc_target_discipline_block(&card.name, &persona.name),
        "【JSON 输出硬约束】仅输出一个合法 JSON 对象（不要任何前后解释、不要思考过程、不要多余注释）。严禁在 JSON 字符串值内部直接出现未转义的英文半角双引号 \"；如需引用台词、专名或强调语，请统一使用中文直角引号「」/『』。每个 actor 的 actorId 与 baseRevision 必须严格与下方「已注册目标角色」一致，所有 evidenceIds 必须取自下方「可引用有效证据列表」。".to_string(),
    ];

    let mut user_sections = vec![build_role_identity_section(&card.name, &persona.name)];
    let card_desc: String = card.description.chars().take(2400).collect();
    if !card_desc.trim().is_empty() {
        user_sections.push(format!("### 角色核心设定（{}）\n{}", card.name, card_desc.trim()));
    }
    if !card.personality.trim().is_empty() {
        let pers: String = card.personality.chars().take(800).collect();
        user_sections.push(format!("### 性格基线\n{}", pers.trim()));
    }
    if !lore_context.trim().is_empty() {
        user_sections.push(format!(
            "### 角色与世界书设定（分区锚定）\n{}",
            lore_context.trim()
        ));
    }
    if !memory_context.trim().is_empty() {
        user_sections.push(format!(
            "### 客观前情与记忆台账\n{}",
            memory_context.trim()
        ));
    }
    if task.read_chat_vars {
        if let Some(stat) = latest_stat_data {
            if let Ok(pretty) = serde_json::to_string(stat) {
                let capped: String = pretty.chars().take(1600).collect();
                if !capped.trim().is_empty() && capped != "{}" {
                    user_sections.push(format!(
                        "### 当前分支状态变量 (statData)\n```json\n{capped}\n```"
                    ));
                }
            }
        }
    }
    if !commitments_summary.trim().is_empty() {
        let bounded: String = commitments_summary
            .trim()
            .chars()
            .take(MAX_PERSONA_COMMITMENT_SUMMARY_CHARS)
            .collect();
        user_sections.push(format!(
            "### 当前权威约定与角色认知台账（只读参考）\n{bounded}"
        ));
    }

    // Current actor state replayed along active ancestor path.
    let views = replay_mind_journal_for_path(working_journal, ancestor_node_ids, None, true);
    let mut actor_lines = Vec::new();
    for view in &views {
        if is_player_name_for_mind(&view.actor.canonical_name, player_names)
            || is_player_name_for_mind(&view.actor.actor_id, player_names)
        {
            continue;
        }
        let mut block = format!(
            "- actorId=\"{}\" | 角色名={} | baseRevision={}",
            view.actor.actor_id, view.actor.canonical_name, view.revision
        );
        if !view.actor.aliases.is_empty() {
            block.push_str(&format!(" | 别名={}", view.actor.aliases.join("/")));
        }
        if view.ideology.has_any_content() {
            if !view.ideology.causal_loop.trim().is_empty() {
                block.push_str(&format!(
                    "\n  * 跨论域动力学: {}",
                    view.ideology.causal_loop.trim()
                ));
            }
            for (axis_key, opt_dom) in [
                ("fieldology", view.ideology.fieldology.as_ref()),
                ("ontology", view.ideology.ontology.as_ref()),
                ("epistemology", view.ideology.epistemology.as_ref()),
                ("teleology", view.ideology.teleology.as_ref()),
            ] {
                if let Some(d) = opt_dom {
                    let lock_tag = if d.manual_lock { "[LOCKED]" } else { "" };
                    block.push_str(&format!(
                        "\n  * domain[{}]({}{}): 底盘={} | 边界/支点/防线={} | 裂缝/盲区/张力={}",
                        axis_key,
                        d.tension.format_vector_zh(),
                        lock_tag,
                        d.foundation,
                        d.anchor_or_boundary,
                        d.fissure_or_tension
                    ));
                }
            }
            if let Some(ref eros) = view.ideology.eros {
                let lock_tag = if eros.manual_lock { "[LOCKED]" } else { "" };
                block.push_str(&format!(
                    "\n  * domain[eros]({}{}): 爱性切分={} | 渴望vs享乐={} | 底线与开关={}",
                    eros.tension.format_vector_zh(),
                    lock_tag,
                    eros.love_vs_lust_split,
                    eros.desire_vs_jouissance,
                    eros.intimacy_taboo_and_trigger
                ));
            }
        }
        // Unified mixed view (M03): always retain surviving active legacy claims on axes not
        // superseded by a populated dynamic domain (or targeted/conditional legacy claims),
        // so an Eros-only or partial dynamic state never hides surviving legacy claims.
        let surviving_claims: Vec<String> = surviving_legacy_claims_for_view(view)
            .into_iter()
            .take(8)
            .map(|c| {
                let lock_tag = if c.manual_lock { "[LOCKED]" } else { "" };
                let tension_tag = if c.unresolved_counterexamples.is_empty() {
                    String::new()
                } else {
                    format!(" (反例:{})", c.unresolved_counterexamples.len())
                };
                format!(
                    "  * claim[{}]({:?}/{:?}{}): {}{}",
                    c.id, c.axis, c.stability, lock_tag, c.text, tension_tag
                )
            })
            .collect();
        if !surviving_claims.is_empty() {
            block.push('\n');
            block.push_str(&surviving_claims.join("\n"));
        }
        let active_beliefs: Vec<String> = view
            .beliefs
            .iter()
            .filter(|b| b.superseded_by.is_none())
            .take(6)
            .map(|b| {
                format!(
                    "  * belief[{}](fact={}, {:?}): {}",
                    b.id, b.fact_ref, b.level, b.believed_detail
                )
            })
            .collect();
        if !active_beliefs.is_empty() {
            block.push('\n');
            block.push_str(&active_beliefs.join("\n"));
        }
        let pending_events: Vec<String> = view
            .events
            .iter()
            .filter(|e| {
                matches!(
                    e.status,
                    TheaterMindEventStatus::Proposed | TheaterMindEventStatus::NeedsReview
                )
            })
            .take(3)
            .map(|e| format!("  * pendingEvent[{}]: {}", e.id, e.failing_assumption))
            .collect();
        if !pending_events.is_empty() {
            block.push('\n');
            block.push_str(&pending_events.join("\n"));
        }
        actor_lines.push(block);
    }
    if !actor_lines.is_empty() {
        user_sections.push(format!(
            "### 已注册目标角色与当前四元意识状态（严禁修改已标记 [LOCKED] 的论域）\n{}",
            actor_lines.join("\n")
        ));
    }

    // Valid on-branch & global evidence list (deterministic 8/8/4/4 quota selector, cap 24).
    let selected_evidence =
        select_living_mind_evidence_quota(working_journal, ancestor_node_ids, covered_node_ids, &views);
    let ev_lines: Vec<String> = selected_evidence
        .into_iter()
        .map(|e| {
            let nid = e.node_id.as_deref().unwrap_or("-");
            format!("- {} ({}, node={}): {}", e.id, e.kind, nid, e.excerpt)
        })
        .collect();
    if !ev_lines.is_empty() {
        user_sections.push(format!(
            "### 可引用有效证据列表（evidenceIds 必须严格引用下列 ID）\n{}",
            ev_lines.join("\n")
        ));
    }

    user_sections.push(format!(
        "### 最新增量剧情（共 {} 幕）\n{}",
        incremental_turns.len(),
        incremental_turns.join("\n\n")
    ));

    vec![
        json!({ "role": "system", "content": sys_parts.join("\n\n") }),
        json!({ "role": "user", "content": user_sections.join("\n\n") }),
    ]
}

fn estimate_sidecar_messages_tokens(messages: &[Value]) -> usize {
    messages
        .iter()
        .map(|m| {
            let content = m.get("content").and_then(Value::as_str).unwrap_or("");
            estimate_domain_tokens(content).saturating_add(4)
        })
        .sum()
}

fn clip_str_to_domain_token_budget(text: &str, max_tokens: usize, keep_tail: bool) -> String {
    if max_tokens == 0 || text.is_empty() {
        return String::new();
    }
    if estimate_domain_tokens(text) <= max_tokens {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let slice: String = if keep_tail {
            chars[chars.len() - mid..].iter().collect()
        } else {
            chars[..mid].iter().collect()
        };
        if estimate_domain_tokens(&slice) <= max_tokens {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if keep_tail {
        chars[chars.len() - lo..].iter().collect()
    } else {
        chars[..lo].iter().collect()
    }
}

/// Deterministically enforces `consciousness_total_input_tokens` (16K / 64K / 128K) on the
/// final assembled sidecar LLM `messages` before network dispatch.
///
/// Returns `(before_tokens, after_tokens, truncated)`.
/// Preserves system instructions and the latest incremental delta turns (`### 最新增量剧情`)
/// at highest priority, trimming lowest-priority older/reference sections first.
pub(crate) fn enforce_sidecar_total_input_token_budget(
    messages: &mut Vec<Value>,
    max_input_tokens: usize,
) -> (usize, usize, bool) {
    let before_tokens = estimate_sidecar_messages_tokens(messages);
    if max_input_tokens == 0 || before_tokens <= max_input_tokens {
        return (before_tokens, before_tokens, false);
    }

    // Step 1: Drop oldest intermediate non-system messages if more than 2 messages exist.
    while messages.len() > 2 && estimate_sidecar_messages_tokens(messages) > max_input_tokens {
        if let Some(drop_idx) = messages
            .iter()
            .enumerate()
            .take(messages.len() - 1)
            .find_map(|(i, m)| (m.get("role").and_then(Value::as_str) != Some("system")).then_some(i))
        {
            messages.remove(drop_idx);
        } else {
            break;
        }
    }

    // Step 2: Trim lowest-priority reference sections inside the last user message while
    // preserving the system message and the latest incremental delta turns section.
    if estimate_sidecar_messages_tokens(messages) > max_input_tokens {
        if let Some(user_idx) = messages
            .iter()
            .rposition(|m| m.get("role").and_then(Value::as_str) == Some("user"))
        {
            let other_tokens: usize = messages
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != user_idx)
                .map(|(_, m)| {
                    let c = m.get("content").and_then(Value::as_str).unwrap_or("");
                    estimate_domain_tokens(c).saturating_add(4)
                })
                .sum();
            let user_budget = max_input_tokens.saturating_sub(other_tokens.saturating_add(4));
            let user_text = messages[user_idx]
                .get("content")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            if estimate_domain_tokens(&user_text) > user_budget {
                // Split by markdown `### ` sections (preserving order).
                let mut sections: Vec<String> = Vec::new();
                for line in user_text.split_inclusive('\n') {
                    if line.starts_with("### ") && !sections.is_empty() {
                        sections.push(line.to_string());
                    } else if let Some(last) = sections.last_mut() {
                        last.push_str(line);
                    } else {
                        sections.push(line.to_string());
                    }
                }
                if sections.is_empty() {
                    sections.push(user_text.clone());
                }

                // Identify protected delta section (typically the last `### 最新增量剧情` section).
                let delta_idx = sections
                    .iter()
                    .rposition(|s| s.contains("最新增量剧情") || s.contains("增量剧情"))
                    .unwrap_or(sections.len() - 1);

                // Trim non-delta reference sections from lowest priority (largest / middle reference
                // sections: lorebook, story memory, evidence, existing dossier) until within budget.
                let mut section_order: Vec<usize> = (0..sections.len())
                    .filter(|&i| i != delta_idx)
                    .collect();
                section_order.sort_by_key(|&i| {
                    let s = &sections[i];
                    let prio = if s.contains("世界书") || s.contains("设定") || s.contains("Lore") {
                        0usize
                    } else if s.contains("记忆") || s.contains("纪事") {
                        1usize
                    } else if s.contains("证据") || s.contains("历史") {
                        2usize
                    } else {
                        3usize
                    };
                    (prio, std::cmp::Reverse(s.len()))
                });

                for idx in section_order {
                    let current_joined = sections.concat();
                    let cur_toks = estimate_domain_tokens(&current_joined);
                    if cur_toks <= user_budget {
                        break;
                    }
                    let excess = cur_toks.saturating_sub(user_budget);
                    let sec_toks = estimate_domain_tokens(&sections[idx]);
                    if sec_toks <= excess + 32 {
                        // Replace with a minimal one-line heading stub or drop completely.
                        sections[idx].clear();
                    } else {
                        let target_sec_toks = sec_toks.saturating_sub(excess + 8);
                        let clipped = clip_str_to_domain_token_budget(
                            sections[idx].trim_end(),
                            target_sec_toks,
                            false,
                        );
                        sections[idx] = format!("{clipped}\n…（因输入预算上限已截断）\n\n");
                    }
                }

                // If still over budget, trim oldest turns from the head of the delta section
                // (keep_tail = true preserves the latest incremental turns).
                let mut rebuilt: String = sections
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect();
                if estimate_domain_tokens(&rebuilt) > user_budget {
                    rebuilt = clip_str_to_domain_token_budget(&rebuilt, user_budget, true);
                }
                messages[user_idx]["content"] = Value::String(rebuilt);
            }
        }
    }

    // Step 3 (last resort): If system prompt alone still exceeded budget, trim inside the
    // `[虚构创作语境授权]...[/虚构创作语境授权]` framing block first so trailing
    // `【JSON 输出硬约束】` / task instructions remain intact.
    let mut after_tokens = estimate_sidecar_messages_tokens(messages);
    if after_tokens > max_input_tokens {
        if let Some(sys_msg) = messages
            .iter_mut()
            .find(|m| m.get("role").and_then(Value::as_str) == Some("system"))
        {
            let sys_text = sys_msg
                .get("content")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let sys_toks = estimate_domain_tokens(&sys_text);
            let other_toks = after_tokens.saturating_sub(sys_toks);
            let allowed_sys = max_input_tokens.saturating_sub(other_toks);

            let mut candidate = sys_text;
            const FRAMING_START: &str = "[虚构创作语境授权";
            const FRAMING_END: &str = "[/虚构创作语境授权]";
            if estimate_domain_tokens(&candidate) > allowed_sys {
                if let Some(start_idx) = candidate.find(FRAMING_START) {
                    if let Some(rel_end) = candidate[start_idx..].find(FRAMING_END) {
                        let end_idx = start_idx + rel_end + FRAMING_END.len();
                        let prefix = &candidate[..start_idx];
                        let framing_block = &candidate[start_idx..end_idx];
                        let suffix = candidate[end_idx..].trim_start_matches('\n');
                        let non_framing = if prefix.trim().is_empty() {
                            suffix.to_string()
                        } else if suffix.is_empty() {
                            prefix.trim_end().to_string()
                        } else {
                            format!("{}\n\n{}", prefix.trim_end(), suffix)
                        };
                        let non_framing_toks = estimate_domain_tokens(&non_framing);
                        if non_framing_toks + 24 <= allowed_sys {
                            let framing_budget = allowed_sys.saturating_sub(non_framing_toks + 8);
                            let clipped_framing = clip_str_to_domain_token_budget(
                                framing_block,
                                framing_budget,
                                false,
                            );
                            let rebuilt_framing = if clipped_framing.ends_with(FRAMING_END) {
                                clipped_framing
                            } else {
                                format!("{}\n{FRAMING_END}", clipped_framing.trim_end())
                            };
                            candidate = if prefix.trim().is_empty() {
                                format!("{rebuilt_framing}\n\n{suffix}")
                            } else {
                                format!("{}\n\n{rebuilt_framing}\n\n{suffix}", prefix.trim_end())
                            };
                        } else {
                            // Drop framing block first so task rules & JSON constraints stay intact.
                            candidate = non_framing;
                        }
                    }
                }
            }

            if estimate_domain_tokens(&candidate) > allowed_sys {
                const JSON_RULE_MARKER: &str = "【JSON 输出硬约束】";
                if let Some(json_idx) = candidate.find(JSON_RULE_MARKER) {
                    let head = &candidate[..json_idx];
                    let tail = &candidate[json_idx..];
                    let tail_toks = estimate_domain_tokens(tail);
                    if tail_toks + 16 < allowed_sys {
                        let head_budget = allowed_sys.saturating_sub(tail_toks + 4);
                        let clipped_head =
                            clip_str_to_domain_token_budget(head, head_budget, false);
                        candidate = format!("{}\n\n{tail}", clipped_head.trim_end());
                    } else {
                        candidate = clip_str_to_domain_token_budget(&candidate, allowed_sys, true);
                    }
                } else {
                    candidate = clip_str_to_domain_token_budget(&candidate, allowed_sys, false);
                }
            }

            sys_msg["content"] = Value::String(candidate);
            after_tokens = estimate_sidecar_messages_tokens(messages);
        }
    }

    tracing::info!(
        before_tokens,
        after_tokens,
        max_input_tokens,
        "Trimmed consciousness sidecar input messages to fit total input token budget"
    );
    (before_tokens, after_tokens, true)
}

fn ensure_neutral_analysis_framing(messages: &[Value]) -> Vec<Value> {
    let mut out = messages.to_vec();
    if let Some(first) = out.first_mut() {
        if first.get("role").and_then(Value::as_str) == Some("system") {
            let existing = first.get("content").and_then(Value::as_str).unwrap_or("");
            if !existing.contains(NEUTRAL_LITERARY_ANALYSIS_FRAMING) {
                let merged = if existing.trim().is_empty() {
                    NEUTRAL_LITERARY_ANALYSIS_FRAMING.to_string()
                } else {
                    format!("{NEUTRAL_LITERARY_ANALYSIS_FRAMING}\n\n{existing}")
                };
                first["content"] = json!(merged);
            }
            return out;
        }
    }
    out.insert(
        0,
        json!({ "role": "system", "content": NEUTRAL_LITERARY_ANALYSIS_FRAMING }),
    );
    out
}

async fn call_llm_streaming_with_timeout_cancellable(
    client: &crate::infra::providers::openai_compat_client::OpenAiCompatClient,
    model_name: &str,
    messages: &[Value],
    sampling: &crate::domain::stage::SamplingParams,
    cancel_rx: Option<&mut tokio::sync::watch::Receiver<bool>>,
) -> Result<String> {
    sidecar_llm::call_sidecar_llm_streaming_with_timeout_cancellable(
        client,
        model_name,
        messages,
        sampling,
        CONSCIOUSNESS_STREAM_TIMEOUT_SECS,
        "意识推演",
        cancel_rx,
    )
    .await
}

fn validate_sidecar_output(raw: &str) -> Result<String> {
    let sanitized = sanitize_output(raw, SanitizeProfile::SidecarPlainText);
    if let Some(err_kind) = sanitized.proxy_error {
        return Err(AppError::Other(err_kind.sidecar_message_for("意识档案")));
    }
    if sanitized.clean_text.trim().is_empty() {
        return Err(AppError::Other("旁路模型返回空内容。".into()));
    }
    Ok(sanitized.clean_text)
}

/// Detect third-party API proxy empty-response / HTML error banners (e.g. `<!-- 响应内容为空... --><div><style>...`)
/// so poisoned relay pages are never saved into a branch's Persona Dossier or injected at `@D2`.
#[cfg(test)]
pub(crate) fn detect_proxy_empty_or_html_error(raw: &str) -> Option<&'static str> {
    detect_proxy_error(raw, SanitizeProfile::SidecarPlainText).map(ProxyErrorKind::sidecar_message)
}

pub(super) fn emit_persona_analyzer_event(
    event_bus: &EventBus,
    session_id: &str,
    status: &str,
    task_name: Option<&str>,
    error: Option<&str>,
) {
    let mut payload = json!({
        "domain": "theater",
        "event": "persona_analyzer_updated",
        "sessionId": session_id,
        "status": status,
    });
    if let Some(obj) = payload.as_object_mut() {
        if let Some(tn) = task_name.filter(|s| !s.trim().is_empty()) {
            obj.insert("taskName".into(), json!(tn));
        }
        if let Some(err) = error.filter(|s| !s.trim().is_empty()) {
            obj.insert("error".into(), json!(err));
        }
    }
    emit_theater_event(
        event_bus,
        EventKind::OutputDelta,
        OperationStatus::Delta,
        payload,
    );
}

impl TheaterManager {
    pub fn update_persona_analyzer(
        &self,
        session_id: &str,
        enabled: Option<bool>,
        config: Option<TheaterPersonaAnalyzerConfig>,
        init_default: bool,
        template_id: Option<&str>,
        import_ruby_json: Option<&str>,
    ) -> Result<TheaterSession> {
        let imported_cfg = if let Some(raw) = import_ruby_json.map(str::trim).filter(|s| !s.is_empty())
        {
            Some(
                parse_ruby_analyzer_json_str(raw)
                    .map_err(|e| AppError::Parse(format!("导入 RUBY 模板失败: {e}")))?,
            )
        } else {
            None
        };

        let normalized_template_id = template_id
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let mut catalog = self.lock_catalog();
        let card_id = catalog
            .sessions
            .summary(session_id)
            .map(|s| s.card_id.clone())
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        let card_ruby_cfg = catalog
            .cards
            .get(&card_id)
            .and_then(|c| c.ruby_analyzer_config.clone());

        let (pref, cloned) = {
            let target = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            target.ensure_story_tree();

            let preserve_sidecar_prefs = |next: &mut TheaterPersonaAnalyzerConfig,
                                          prev: Option<&TheaterPersonaAnalyzerConfig>| {
                if let Some(p) = prev {
                    next.provider_override = p.provider_override.clone();
                    next.model_override = p.model_override.clone();
                    next.use_kv_safe_depth = p.use_kv_safe_depth;
                    next.kv_safe_depth = p.kv_safe_depth;
                    next.sanitize_cliches = p.sanitize_cliches;
                }
            };

            if let Some(mut ruby_cfg) = imported_cfg {
                preserve_sidecar_prefs(&mut ruby_cfg, target.persona_analyzer_config.as_ref());
                target.persona_analyzer_config = Some(ruby_cfg);
                if enabled.is_none() {
                    target.persona_analyzer_enabled = true;
                }
            } else if let Some(tid) = normalized_template_id {
                let mut tpl_cfg = if tid.eq_ignore_ascii_case("ruby") {
                    card_ruby_cfg
                        .clone()
                        .unwrap_or_else(default_universal_persona_analyzer_config)
                } else {
                    persona_analyzer_config_by_template(tid).ok_or_else(|| {
                        AppError::Parse(format!("未知的意识模板 ID: '{tid}'"))
                    })?
                };
                preserve_sidecar_prefs(&mut tpl_cfg, target.persona_analyzer_config.as_ref());
                target.persona_analyzer_config = Some(tpl_cfg);
                if enabled.is_none() {
                    target.persona_analyzer_enabled = true;
                }
            } else if init_default {
                let mut default_cfg = default_universal_persona_analyzer_config();
                preserve_sidecar_prefs(&mut default_cfg, target.persona_analyzer_config.as_ref());
                target.persona_analyzer_config = Some(default_cfg);
                if enabled.is_none() {
                    target.persona_analyzer_enabled = true;
                }
            } else if let Some(next_cfg) = config {
                target.persona_analyzer_config = Some(next_cfg);
            }

            if let Some(flag) = enabled {
                target.persona_analyzer_enabled = flag;
                if flag && target.persona_analyzer_config.is_none() {
                    target.persona_analyzer_config = Some(living_mind_lite_persona_analyzer_config());
                }
            }

            target.updated_at = Utc::now().to_rfc3339();
            let pref = TheaterCardConsciousnessPref {
                enabled: target.persona_analyzer_enabled,
                config: target.persona_analyzer_config.clone(),
            };
            (pref, target.clone())
        };
        catalog.card_consciousness_prefs.insert(card_id, pref);
        self.save_session_and_meta(&mut catalog, session_id)?;
        Ok(cloned)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_persona_dossier_entry(
        &self,
        session_id: &str,
        entry_id: &str,
        title: Option<String>,
        content: Option<String>,
        group: Option<String>,
        enabled: Option<bool>,
        constant: Option<bool>,
        extra_keys: Option<Vec<String>>,
        delete: bool,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let cloned = catalog
            .sessions
            .try_mutate(session_id, |target| -> Result<TheaterSession> {
                target.ensure_story_tree();

                let leaf_id = target
                    .active_leaf_id
                    .clone()
                    .unwrap_or_else(|| "__root__".to_string());
                let mut state = target.resolve_branch_persona_state(Some(leaf_id.as_str()));

                if delete {
                    let before = state.entries.len();
                    state.entries.retain(|e| e.id != entry_id);
                    if state.entries.len() == before {
                        return Err(AppError::NotFound(format!(
                            "Persona dossier entry '{entry_id}' not found on active branch"
                        )));
                    }
                } else {
                    let entry = state
                        .entries
                        .iter_mut()
                        .find(|e| e.id == entry_id)
                        .ok_or_else(|| {
                            AppError::NotFound(format!(
                                "Persona dossier entry '{entry_id}' not found on active branch"
                            ))
                        })?;
                    if let Some(t) = title {
                        entry.title = t.trim().to_string();
                        if let Some(ref mut mind) = entry.ontology_mind {
                            if !entry.title.is_empty() {
                                mind.character_name = entry.title.clone();
                            }
                        }
                    }
                    if let Some(c) = content {
                        entry.content = c;
                        if let Some(prev_mind) = entry.ontology_mind.as_ref() {
                            let char_name = if entry.title.trim().is_empty() {
                                prev_mind.character_name.as_str()
                            } else {
                                entry.title.trim()
                            };
                            entry.ontology_mind = parse_single_ontology_mind_text(
                                char_name,
                                &prev_mind.presence,
                                &entry.content,
                            );
                        }
                    }
                    if let Some(g) = group {
                        let normalized = match g.trim().to_ascii_lowercase().as_str() {
                            "history" => "history",
                            "pinned" => "pinned",
                            _ => "active",
                        };
                        entry.group = normalized.to_string();
                    }
                    if let Some(en) = enabled {
                        entry.enabled = en;
                    }
                    if let Some(co) = constant {
                        entry.constant = co;
                    }
                    if let Some(keys) = extra_keys {
                        entry.extra_keys = keys
                            .into_iter()
                            .map(|k| k.trim().to_string())
                            .filter(|k| !k.is_empty())
                            .collect();
                    }
                    entry.updated_at = unix_now_secs();
                }

                target.set_branch_persona_state(&leaf_id, state);
                target.updated_at = Utc::now().to_rfc3339();
                Ok(target.clone())
            })?
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        self.save_single_session(&mut catalog, session_id)?;
        Ok(cloned)
    }

    fn resolve_persona_analyzer_client_and_model(
        session: &TheaterSession,
        analyzer_cfg: &TheaterPersonaAnalyzerConfig,
        config: &RuntimeConfig,
    ) -> Result<(
        crate::infra::providers::openai_compat_client::OpenAiCompatClient,
        String,
        String,
    )> {
        Self::resolve_sidecar_client_and_model(
            session,
            Some((
                analyzer_cfg.provider_override.as_deref(),
                analyzer_cfg.model_override.as_deref(),
            )),
            config,
        )
    }

    pub(super) fn resolve_fallback_analyzer_client_and_model(
        session: &TheaterSession,
        config: &RuntimeConfig,
        failed_provider: &str,
        failed_model: &str,
    ) -> Option<(
        crate::infra::providers::openai_compat_client::OpenAiCompatClient,
        String,
        String,
    )> {
        let clients = build_clients(config);
        let (active_primary_prov, active_primary_model) =
            Self::resolve_active_primary_route(session, config);

        let has_dedicated_sidecar = session
            .compaction
            .summary_provider
            .as_deref()
            .map(str::trim)
            .is_some_and(|p| {
                !p.is_empty()
                    && clients.contains_key(p)
                    && session
                        .compaction
                        .summary_model
                        .as_deref()
                        .map(str::trim)
                        .is_some_and(|m| !m.is_empty())
            })
            || (config.memory_primary.is_enabled()
                && clients.contains_key(config.memory_primary.provider.trim()))
            || (config.reason_backup.is_enabled()
                && clients.contains_key(config.reason_backup.provider.trim())
                && !(config.reason_backup.provider.trim() == active_primary_prov
                    && config.reason_backup.model.trim() == active_primary_model));

        let mut candidates: Vec<(String, String)> = Vec::new();
        let mut push_candidate = |prov: &str, model: &str| {
            let p = prov.trim();
            let m = model.trim();
            if p.is_empty() || m.is_empty() {
                return;
            }
            if p == failed_provider && m == failed_model {
                return;
            }
            // When any dedicated sidecar is configured, strictly isolate the active primary RP
            // model so background chores NEVER trigger extra calls or rate-limit/ban risk on it.
            if has_dedicated_sidecar && p == active_primary_prov && m == active_primary_model {
                return;
            }
            if !clients.contains_key(p) {
                return;
            }
            if !candidates.iter().any(|(ep, em)| ep == p && em == m) {
                candidates.push((p.to_string(), m.to_string()));
            }
        };

        if let (Some(p), Some(m)) = (
            session.compaction.summary_provider.as_deref(),
            session.compaction.summary_model.as_deref(),
        ) {
            push_candidate(p, m);
        }
        if config.memory_primary.is_enabled() {
            push_candidate(&config.memory_primary.provider, &config.memory_primary.model);
        }
        if config.reason_backup.is_enabled() {
            push_candidate(&config.reason_backup.provider, &config.reason_backup.model);
        }

        // Only allow primary / other-provider fallback when NO dedicated sidecar is configured.
        if !has_dedicated_sidecar {
            if config.reason_primary.is_enabled() {
                push_candidate(&config.reason_primary.provider, &config.reason_primary.model);
            }
            if let (Some(p), Some(m)) = (
                session.provider_override.as_deref(),
                session.model_override.as_deref(),
            ) {
                push_candidate(p, m);
            }
            let mut provider_names: Vec<&String> = config.providers.keys().collect();
            provider_names.sort();
            for prov_name in provider_names {
                if let Some(pcfg) = config.providers.get(prov_name) {
                    if pcfg.primary_api_key().is_empty() {
                        continue;
                    }
                    for m in &pcfg.enabled_models {
                        push_candidate(prov_name, m);
                    }
                }
            }
        }

        for (prov, model) in candidates {
            if let Some(client) = clients.get(&prov).cloned() {
                return Some((client, prov, model));
            }
        }
        None
    }

    #[cfg(test)]
    async fn invoke_persona_analyzer_llm(
        session: &TheaterSession,
        config: &RuntimeConfig,
        primary_client: &crate::infra::providers::openai_compat_client::OpenAiCompatClient,
        primary_provider: &str,
        primary_model: &str,
        messages: &[Value],
        sampling: &crate::domain::stage::SamplingParams,
    ) -> Result<String> {
        Self::invoke_persona_analyzer_llm_cancellable(
            session,
            config,
            primary_client,
            primary_provider,
            primary_model,
            messages,
            sampling,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn invoke_persona_analyzer_llm_cancellable(
        session: &TheaterSession,
        config: &RuntimeConfig,
        primary_client: &crate::infra::providers::openai_compat_client::OpenAiCompatClient,
        primary_provider: &str,
        primary_model: &str,
        messages: &[Value],
        sampling: &crate::domain::stage::SamplingParams,
        mut cancel_rx: Option<&mut tokio::sync::watch::Receiver<bool>>,
    ) -> Result<String> {
        let framed_messages = ensure_neutral_analysis_framing(messages);

        let mut primary_err: Option<AppError> = None;
        for attempt in 1..=2 {
            if cancel_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
                return Err(sidecar_llm::sidecar_cancelled_error());
            }
            match call_llm_streaming_with_timeout_cancellable(
                primary_client,
                primary_model,
                &framed_messages,
                sampling,
                cancel_rx.as_deref_mut(),
            )
            .await
            .and_then(|raw| validate_sidecar_output(&raw))
            {
                Ok(clean) => return Ok(clean),
                Err(err) if sidecar_llm::is_sidecar_cancelled_error(&err) => return Err(err),
                Err(err) => {
                    tracing::warn!(
                        provider = %primary_provider,
                        model = %primary_model,
                        attempt,
                        "Consciousness analyzer primary attempt failed: {err}"
                    );
                    primary_err = Some(err);
                }
            }
        }

        if cancel_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
            return Err(sidecar_llm::sidecar_cancelled_error());
        }

        let primary_err_detail = primary_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "意识推演请求失败。".to_string());
        let primary_summary = format!("[{primary_provider}/{primary_model}]: {primary_err_detail}");

        if let Some((fb_client, fb_provider, fb_model)) =
            Self::resolve_fallback_analyzer_client_and_model(
                session,
                config,
                primary_provider,
                primary_model,
            )
        {
            if cancel_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
                return Err(sidecar_llm::sidecar_cancelled_error());
            }
            tracing::warn!(
                primary_provider = %primary_provider,
                primary_model = %primary_model,
                fallback_provider = %fb_provider,
                fallback_model = %fb_model,
                "Consciousness analyzer switching to fallback provider/model"
            );
            match call_llm_streaming_with_timeout_cancellable(
                &fb_client,
                &fb_model,
                &framed_messages,
                sampling,
                cancel_rx.as_deref_mut(),
            )
            .await
            .and_then(|raw| validate_sidecar_output(&raw))
            {
                Ok(clean) => return Ok(clean),
                Err(err) if sidecar_llm::is_sidecar_cancelled_error(&err) => return Err(err),
                Err(fb_err) => {
                    tracing::warn!(
                        fallback_provider = %fb_provider,
                        fallback_model = %fb_model,
                        "Consciousness analyzer fallback attempt failed: {fb_err}"
                    );
                    return Err(AppError::Other(format!(
                        "{primary_summary}; fallback [{fb_provider}/{fb_model}]: {fb_err}"
                    )));
                }
            }
        }

        Err(AppError::Other(primary_summary))
    }

    /// Abort any active in-flight dynamic persona analyzer run for `session_id`.
    /// Returns `true` if an active run existed and was signalled, `false` if idle.
    pub fn cancel_persona_analyzer(&self, session_id: &str) -> bool {
        let clean_id = session_id.trim();
        if clean_id.is_empty() {
            return false;
        }
        let sender_opt = {
            let active = self
                .analyzing_persona_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            active.get(clean_id).map(|(_, tx)| tx.clone())
        };
        if let Some(tx) = sender_opt {
            let _ = tx.send(true);
            true
        } else {
            false
        }
    }

    #[allow(dead_code)]
    pub(super) fn persist_persona_deltas(
        &self,
        session_id: &str,
        resolved_leaf_id: &str,
        updated_entries: &[TheaterPersonaDossierEntry],
        completed_bookmarks: &[(String, String)],
        latest_run_ts: Option<u64>,
        last_error: Option<String>,
    ) -> Result<TheaterSession> {
        self.persist_persona_deltas_guarded(
            session_id,
            resolved_leaf_id,
            None,
            updated_entries,
            &[],
            completed_bookmarks,
            latest_run_ts,
            last_error,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn persist_persona_deltas_guarded(
        &self,
        session_id: &str,
        resolved_leaf_id: &str,
        expected_source_fingerprint: Option<u64>,
        updated_entries: &[TheaterPersonaDossierEntry],
        retired_task_ids: &[String],
        completed_bookmarks: &[(String, String)],
        latest_run_ts: Option<u64>,
        last_error: Option<String>,
    ) -> Result<TheaterSession> {
        self.persist_persona_deltas_guarded_with_mode(
            session_id,
            resolved_leaf_id,
            expected_source_fingerprint,
            updated_entries,
            retired_task_ids,
            completed_bookmarks,
            latest_run_ts,
            last_error,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn persist_persona_deltas_guarded_with_mode(
        &self,
        session_id: &str,
        resolved_leaf_id: &str,
        expected_source_fingerprint: Option<u64>,
        updated_entries: &[TheaterPersonaDossierEntry],
        retired_task_ids: &[String],
        completed_bookmarks: &[(String, String)],
        latest_run_ts: Option<u64>,
        last_error: Option<String>,
        force_manual_overwrite: bool,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        // Source-node content fingerprint guard: discard stale background analyzer output if
        // the source node was deleted, edited, or regenerated while the sidecar LLM was in-flight.
        if resolved_leaf_id != "__root__" {
            let mut session_check = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session_check.ensure_story_tree();
            let live_fp =
                super::universal_state::story_node_content_fingerprint(&session_check, resolved_leaf_id);
            let stale_source = live_fp.is_none()
                || expected_source_fingerprint.is_some_and(|exp| live_fp != Some(exp));
            if stale_source {
                return Ok(session_check);
            }
        }
        let target = catalog
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        target.ensure_story_tree();

        // Build branch node -> 1-based floor lookup for commit-time monotonicity enforcement.
        let mut node_floor_map: std::collections::HashMap<String, usize> =
            std::collections::HashMap::new();
        for (idx, n) in target.path_node_refs(None).into_iter().enumerate() {
            node_floor_map.insert(n.id.clone(), idx + 1);
        }
        for (idx, n) in target
            .path_node_refs(Some(resolved_leaf_id))
            .into_iter()
            .enumerate()
        {
            node_floor_map.entry(n.id.clone()).or_insert(idx + 1);
        }
        let resolve_entry_floor = |e: &TheaterPersonaDossierEntry| -> Option<usize> {
            e.source_floor.or_else(|| {
                e.source_node_id
                    .as_deref()
                    .and_then(|id| node_floor_map.get(id).copied())
            })
        };

        let replay_deltas = |state: &mut TheaterBranchPersonaState,
                             descendant_guard: Option<&std::collections::HashSet<String>>| {
            if !retired_task_ids.is_empty() && descendant_guard.is_none() {
                state
                    .entries
                    .retain(|e| !retired_task_ids.iter().any(|rid| rid == &e.task_id));
            }
            for delta_entry in updated_entries {
                if let Some(existing) = state
                    .entries
                    .iter_mut()
                    .find(|e| e.task_id == delta_entry.task_id)
                {
                    // Commit-time floor monotonicity: never let a slower earlier-floor run
                    // overwrite an entry whose source floor is strictly newer (unless explicitly
                    // forced by a manual single-task re-run on that node).
                    let existing_floor = resolve_entry_floor(existing);
                    let delta_floor = resolve_entry_floor(delta_entry);
                    if !force_manual_overwrite
                        && matches!((existing_floor, delta_floor), (Some(ef), Some(df)) if ef > df)
                    {
                        tracing::info!(
                            session_id = %session_id,
                            task_id = %delta_entry.task_id,
                            existing_floor = ?existing_floor,
                            delta_floor = ?delta_floor,
                            "Monotonicity guard skipped stale earlier-floor persona dossier overwrite"
                        );
                        continue;
                    }
                    if let Some(desc_set) = descendant_guard {
                        let existing_from_newer_descendant = existing
                            .source_node_id
                            .as_deref()
                            .is_some_and(|src| src != resolved_leaf_id && desc_set.contains(src));
                        let existing_is_newer = existing.updated_at > delta_entry.updated_at;
                        if existing_from_newer_descendant || existing_is_newer {
                            continue;
                        }
                    }
                    existing.title = delta_entry.title.clone();
                    existing.output_key = delta_entry.output_key.clone();
                    existing.content = delta_entry.content.clone();
                    existing.ontology_mind = delta_entry.ontology_mind.clone();
                    if existing.group != "pinned" {
                        existing.group = delta_entry.group.clone();
                    }
                    existing.updated_at = delta_entry.updated_at;
                    existing.source_node_id = delta_entry.source_node_id.clone();
                    existing.source_floor = delta_entry.source_floor.or(delta_floor);
                    existing.sanitized_hits = delta_entry.sanitized_hits;
                } else {
                    let mut pushed = delta_entry.clone();
                    if pushed.source_floor.is_none() {
                        pushed.source_floor = resolve_entry_floor(&pushed);
                    }
                    state.entries.push(pushed);
                }
            }
            for (tid, bmark) in completed_bookmarks {
                if let Some(desc_set) = descendant_guard {
                    let bm_already_newer = state
                        .task_bookmarks
                        .get(tid)
                        .is_some_and(|cur| cur != resolved_leaf_id && desc_set.contains(cur));
                    if bm_already_newer {
                        continue;
                    }
                }
                state.task_bookmarks.insert(tid.clone(), bmark.clone());
            }
            if let Some(ts) = latest_run_ts {
                if descendant_guard.is_none() || state.last_run_at.is_none_or(|cur| ts > cur) {
                    state.last_run_at = Some(ts);
                }
            }
            if descendant_guard.is_none() {
                state.last_error = last_error.clone();
            }
        };

        let mut latest_state = target.resolve_branch_persona_state(Some(resolved_leaf_id));
        replay_deltas(&mut latest_state, None);
        target.set_branch_persona_state(resolved_leaf_id, latest_state);

        // Forward-propagate deltas onto descendant snapshots WITHOUT overwriting entries
        // already produced or edited on newer descendant nodes.
        if target.branch_persona_dossiers.len() > 1 {
            let desc_ids = target.descendant_ids_of(resolved_leaf_id);
            let desc_set: std::collections::HashSet<String> = desc_ids.iter().cloned().collect();
            for cid in desc_ids {
                if let Some(desc_state) = target.branch_persona_dossiers.get_mut(&cid) {
                    replay_deltas(desc_state, Some(&desc_set));
                }
            }
        }

        target.updated_at = Utc::now().to_rfc3339();
        let cloned = target.clone();
        self.save_single_session(&mut catalog, session_id)?;
        Ok(cloned)
    }

    /// Manually run all enabled tasks (or a single `task_id`, even if `manualOnly`) on the
    /// active story branch.
    pub async fn run_persona_analyzer(
        &self,
        session_id: &str,
        task_id: Option<&str>,
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) -> Result<Value> {
        self.run_persona_analyzer_for_node(session_id, None, task_id, false, config, event_bus)
            .await
    }

    /// Read the latest RUBY dossier on the active story branch matching `key`
    /// (backing `/ruby key="..." json=true read`).
    pub async fn ruby_read(
        &self,
        session_id: &str,
        node_id: Option<&str>,
        key: &str,
    ) -> Result<Value> {
        let trimmed_key = key.trim();
        let (session, card) = {
            let mut catalog = self.lock_catalog();
            let mut session = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let card = catalog.cards.get_cloned(&session.card_id);
            (session, card)
        };
        if let Some((matched_key, content)) =
            find_ruby_dossier_on_branch(&session, card.as_ref(), node_id, trimmed_key)
        {
            Ok(json!({
                "found": true,
                "key": matched_key,
                "content": content,
            }))
        } else {
            Ok(json!({
                "found": false,
                "key": trimmed_key,
                "content": "",
            }))
        }
    }

    /// Execute a single RUBY analysis task matched by `task_spec` (resolving against both
    /// `session.persona_analyzer_config` and the card's native `ruby_analyzer_config` / lorebook
    /// even when the session auto-analyzer uses `living_mind_four`), persist the resulting dossier
    /// into `branch_persona_dossiers` WITHOUT altering `session.persona_analyzer_config` or
    /// `play_mode`, and return `{ ok, key, content, session }` (or `{ ok: false, key, content: "", error }`).
    pub async fn ruby_run_single_task(
        &self,
        session_id: &str,
        node_id: Option<&str>,
        task_spec: &str,
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) -> Result<Value> {
        let spec = task_spec.trim();
        if spec.is_empty() {
            return Ok(json!({
                "ok": false,
                "key": "",
                "content": "",
                "error": "缺少 RUBY 分析任务名称（task）。",
            }));
        }

        let run_id = self.persona_analyzer_run_seq.fetch_add(1, Ordering::AcqRel);
        let (cancel_tx, mut cancel_rx) = tokio::sync::watch::channel(false);
        {
            let mut active = self
                .analyzing_persona_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some((_, prev_tx)) = active.insert(session_id.to_string(), (run_id, cancel_tx)) {
                let _ = prev_tx.send(true);
            }
        }
        struct RubyRunGuard<'a> {
            map: &'a Mutex<
                std::collections::HashMap<String, (u64, tokio::sync::watch::Sender<bool>)>,
            >,
            id: String,
            run_id: u64,
        }
        impl Drop for RubyRunGuard<'_> {
            fn drop(&mut self) {
                let mut active = self.map.lock().unwrap_or_else(|e| e.into_inner());
                if active
                    .get(&self.id)
                    .is_some_and(|(cur_id, _)| *cur_id == self.run_id)
                {
                    active.remove(&self.id);
                }
            }
        }
        let _guard = RubyRunGuard {
            map: &self.analyzing_persona_sessions,
            id: session_id.to_string(),
            run_id,
        };

        let (
            session,
            card,
            persona,
            preset_framing,
            worldbooks,
            leaf_id,
            branch_state,
        ) = {
            let mut catalog = self.lock_catalog();
            let mut session = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let leaf_id = node_id
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or_else(|| session.active_leaf_id.clone());
            let branch_state = session.resolve_branch_persona_state(leaf_id.as_deref());
            let card = catalog
                .cards
                .get_cloned(&session.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session));
            let preset_framing =
                resolve_sidecar_preset_framing(&catalog, &session, &card, &persona);
            let worldbooks = collect_active_worldbooks(&catalog, &session, Some(&card));
            (
                session,
                card,
                persona,
                preset_framing,
                worldbooks,
                leaf_id,
                branch_state,
            )
        };

        let Some((analyzer_cfg, task)) = resolve_single_ruby_task_for_card(&session, &card, spec)
        else {
            return Ok(json!({
                "ok": false,
                "key": spec,
                "content": "",
                "error": format!("未找到匹配的 RUBY 分析任务「{spec}」"),
            }));
        };

        let matched_key = if !task.output_key.trim().is_empty() {
            task.output_key.trim().to_string()
        } else if !task.display_name.trim().is_empty() {
            task.display_name.trim().to_string()
        } else {
            task.id.clone()
        };

        let branch_nodes = session.path_node_refs(leaf_id.as_deref());
        if branch_nodes.is_empty() {
            return Ok(json!({
                "ok": false,
                "key": matched_key,
                "content": "",
                "error": "当前篇章尚无可供分析的剧情节点。",
            }));
        }
        let resolved_leaf_id = leaf_id.unwrap_or_else(|| branch_nodes.last().unwrap().id.clone());
        let source_fingerprint =
            super::universal_state::story_node_content_fingerprint(&session, &resolved_leaf_id);
        let current_branch_floor = Some(branch_nodes.len());

        let (client, primary_provider, model_name) =
            match Self::resolve_persona_analyzer_client_and_model(&session, &analyzer_cfg, config) {
                Ok(triple) => triple,
                Err(err) => {
                    let msg = err.to_string();
                    emit_persona_analyzer_event(
                        event_bus,
                        session_id,
                        "error",
                        Some(&task.display_name),
                        Some(&msg),
                    );
                    return Ok(json!({
                        "ok": false,
                        "key": matched_key,
                        "content": "",
                        "error": msg,
                    }));
                }
            };

        emit_persona_analyzer_event(
            event_bus,
            session_id,
            "running",
            Some(&task.display_name),
            None,
        );

        let budget_profile = session.budget_tier.profile();
        let lore_budget_chars = ((budget_profile.consciousness_lore_tokens * 3) / 2)
            .max(DEFAULT_PERSONA_ANALYZER_LORE_BUDGET_CHARS);
        let delta_token_budget = budget_profile.consciousness_delta_tokens;
        let total_input_token_budget = budget_profile.consciousness_total_input_tokens;
        let analysis_max_output_tokens = budget_profile.consciousness_output_tokens;

        let raw_bookmark = branch_state.task_bookmarks.get(&task.id).map(String::as_str);
        let manual_recent = raw_bookmark == Some(resolved_leaf_id.as_str());
        let effective_bookmark = if manual_recent { None } else { raw_bookmark };
        let mut turn_batch = collect_incremental_branch_turns_with_budget(
            &branch_nodes,
            effective_bookmark,
            &task,
            &analyzer_cfg.format_protection,
            &card.name,
            &persona.name,
            delta_token_budget,
            manual_recent,
        );
        if turn_batch.excerpts.is_empty() && effective_bookmark.is_some() {
            turn_batch = collect_incremental_branch_turns_with_budget(
                &branch_nodes,
                None,
                &task,
                &analyzer_cfg.format_protection,
                &card.name,
                &persona.name,
                delta_token_budget,
                true,
            );
        }
        let incremental_turns = turn_batch.excerpts;
        if incremental_turns.is_empty() {
            emit_persona_analyzer_event(
                event_bus,
                session_id,
                "done",
                Some(&task.display_name),
                None,
            );
            return Ok(json!({
                "ok": false,
                "key": matched_key,
                "content": "",
                "error": "当前分支暂无可分析的剧情正文。",
            }));
        }

        let latest_stat_data = branch_nodes
            .iter()
            .rev()
            .find_map(|n| n.stage_turn.stat_data.as_ref().or(n.stat_data.as_ref()));
        let commitments_summary = if session
            .universal_status_config
            .as_ref()
            .is_some_and(|cfg| cfg.enabled)
        {
            let univ_state = session.resolve_branch_universal_state(Some(&resolved_leaf_id));
            super::universal_state::format_commitments_readonly_summary(
                &univ_state,
                MAX_PERSONA_COMMITMENT_SUMMARY_CHARS,
            )
        } else {
            String::new()
        };
        let player_name_filters: Vec<&str> = if persona.name.trim().is_empty() {
            Vec::new()
        } else {
            vec![persona.name.trim()]
        };
        let grounding_opts = LoreGroundingOptions {
            player_names: &player_name_filters,
            target_npc_names: &[],
            activated_entries: None,
            activated_entry_names: None,
        };
        let lore_context = build_character_lore_context_with_provenance(
            &card,
            &worldbooks,
            &incremental_turns,
            lore_budget_chars,
            Some(&grounding_opts),
        );
        let memory_context = build_story_memory_context(
            &session,
            Some(&resolved_leaf_id),
            &branch_nodes,
            MAX_PERSONA_MEMORY_CONTEXT_CHARS,
        );

        let mut messages = build_persona_analyzer_messages(
            &analyzer_cfg,
            &task,
            &card,
            &persona,
            &worldbooks,
            &branch_state,
            latest_stat_data,
            &commitments_summary,
            &lore_context,
            &memory_context,
            &incremental_turns,
        );
        apply_sidecar_preset_framing(&mut messages, &preset_framing);
        let _ = enforce_sidecar_total_input_token_budget(&mut messages, total_input_token_budget);
        let mut sampling = crate::domain::stage::SamplingParams::default();
        sampling.temperature = Some(0.35);
        sampling.max_tokens = Some(analysis_max_output_tokens);

        let clean_text = match Self::invoke_persona_analyzer_llm_cancellable(
            &session,
            config,
            &client,
            &primary_provider,
            &model_name,
            &messages,
            &sampling,
            Some(&mut cancel_rx),
        )
        .await
        {
            Ok(text) => text,
            Err(err) if sidecar_llm::is_sidecar_cancelled_error(&err) => {
                emit_persona_analyzer_event(
                    event_bus,
                    session_id,
                    "cancelled",
                    Some(&task.display_name),
                    Some(sidecar_llm::SIDECAR_CANCELLED_ERR_MARKER),
                );
                return Ok(json!({
                    "ok": false,
                    "cancelled": true,
                    "key": matched_key,
                    "content": "",
                    "error": "分析已取消",
                }));
            }
            Err(err) => {
                let msg = err.to_string();
                emit_persona_analyzer_event(
                    event_bus,
                    session_id,
                    "error",
                    Some(&task.display_name),
                    Some(&msg),
                );
                return Ok(json!({
                    "ok": false,
                    "key": matched_key,
                    "content": "",
                    "error": msg,
                }));
            }
        };

        let (final_content, sanitized_hits) = if analyzer_cfg.sanitize_cliches {
            sanitize_persona_cliches(&clean_text)
        } else {
            (clean_text.trim_matches(['\n', '\r']).to_string(), 0)
        };
        if final_content.trim().is_empty() {
            let msg = "模型返回的分析结果为空。".to_string();
            emit_persona_analyzer_event(
                event_bus,
                session_id,
                "error",
                Some(&task.display_name),
                Some(&msg),
            );
            return Ok(json!({
                "ok": false,
                "key": matched_key,
                "content": "",
                "error": msg,
            }));
        }

        let now_ts = unix_now_secs();
        let entry = TheaterPersonaDossierEntry {
            id: branch_state
                .entries
                .iter()
                .find(|e| e.task_id == task.id)
                .map(|e| e.id.clone())
                .unwrap_or_else(|| new_protocol_id("dossier")),
            task_id: task.id.clone(),
            output_key: matched_key.clone(),
            title: if task.display_name.trim().is_empty() {
                matched_key.clone()
            } else {
                task.display_name.clone()
            },
            content: final_content.clone(),
            extra_keys: task.extra_keys.clone(),
            group: "active".into(),
            enabled: true,
            constant: task.output_constant,
            depth_override: None,
            order: task.order,
            updated_at: now_ts,
            source_node_id: Some(resolved_leaf_id.clone()),
            source_floor: current_branch_floor,
            sanitized_hits,
            ontology_mind: None,
        };

        let updated_session = self.persist_persona_deltas_guarded_with_mode(
            session_id,
            &resolved_leaf_id,
            source_fingerprint,
            &[entry],
            &[],
            &[(task.id.clone(), resolved_leaf_id.clone())],
            Some(now_ts),
            None,
            true,
        )?;

        emit_persona_analyzer_event(
            event_bus,
            session_id,
            "done",
            Some(&task.display_name),
            None,
        );

        Ok(json!({
            "ok": true,
            "key": matched_key,
            "content": final_content,
            "session": serialize_session_for_ipc(&updated_session)?,
        }))
    }

    /// Executes specific RUBY tasks matched by `id`, `displayName`, `outputKey`, `promptKey`,
    /// or `extraKeys` (falling back to `card.ruby_analyzer_config` when `session.persona_analyzer_config`
    /// is unset) and returns a RUBY-compatible `{ ok, summary, tasks }` payload.
    pub(crate) async fn run_ruby_tasks_by_specs(
        &self,
        session_id: &str,
        task_specs: &[String],
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) -> Result<Value> {
        let analyzer_cfg = {
            let mut catalog = self.lock_catalog();
            let card_id = catalog
                .sessions
                .summary(session_id)
                .map(|s| s.card_id.clone())
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            let card_ruby_cfg = catalog
                .cards
                .get(&card_id)
                .and_then(|c| c.ruby_analyzer_config.clone());

            let (synced_card_cfg, resolved_cfg) = catalog
                .sessions
                .mutate_if_changed(session_id, |session| {
                    let mut synced = false;
                    if session.persona_analyzer_config.is_none() {
                        if let Some(cfg) = card_ruby_cfg.clone() {
                            session.persona_analyzer_config = Some(cfg);
                            session.persona_analyzer_enabled = true;
                            session.updated_at = Utc::now().to_rfc3339();
                            synced = true;
                        }
                    }
                    let resolved = session
                        .persona_analyzer_config
                        .clone()
                        .or(card_ruby_cfg)
                        .unwrap_or_else(default_universal_persona_analyzer_config);
                    (synced, resolved)
                })
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            if synced_card_cfg {
                let _ = self.save_single_session(&mut catalog, session_id);
            }
            resolved_cfg
        };

        let mut matched_tasks: Vec<TheaterPersonaAnalyzerTask> = Vec::new();
        let mut seen_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut task_results: Vec<Value> = Vec::new();

        if task_specs.is_empty() {
            for t in &analyzer_cfg.tasks {
                if t.enabled && seen_ids.insert(t.id.clone()) {
                    matched_tasks.push(t.clone());
                }
            }
        } else {
            for raw_spec in task_specs {
                let spec = raw_spec.trim();
                if spec.is_empty() {
                    continue;
                }
                let hit = analyzer_cfg.tasks.iter().find(|t| {
                    t.id.trim().eq_ignore_ascii_case(spec)
                        || t.display_name.trim().eq_ignore_ascii_case(spec)
                        || t.output_key.trim().eq_ignore_ascii_case(spec)
                        || t.prompt_key.trim().eq_ignore_ascii_case(spec)
                        || t.extra_keys
                            .iter()
                            .any(|ek| ek.trim().eq_ignore_ascii_case(spec))
                });
                if let Some(task) = hit {
                    if seen_ids.insert(task.id.clone()) {
                        matched_tasks.push(task.clone());
                    }
                } else {
                    task_results.push(json!({
                        "ok": false,
                        "taskId": "",
                        "displayName": spec,
                        "outputKey": "",
                        "reason": format!("未找到任务「{spec}」"),
                    }));
                }
            }
        }

        for task in matched_tasks {
            let eff_output_key = if task.output_key.trim().is_empty() {
                task.display_name.clone()
            } else {
                task.output_key.clone()
            };
            match self
                .run_persona_analyzer_for_node(
                    session_id,
                    None,
                    Some(task.id.as_str()),
                    false,
                    config,
                    event_bus,
                )
                .await
            {
                Ok(_) => {
                    task_results.push(json!({
                        "ok": true,
                        "taskId": task.id,
                        "displayName": task.display_name,
                        "outputKey": eff_output_key,
                    }));
                }
                Err(err) => {
                    task_results.push(json!({
                        "ok": false,
                        "taskId": task.id,
                        "displayName": task.display_name,
                        "outputKey": eff_output_key,
                        "reason": err.to_string(),
                    }));
                }
            }
        }

        let all_ok = !task_results.is_empty()
            && task_results
                .iter()
                .all(|item| item["ok"].as_bool() == Some(true));
        let summary = if all_ok {
            format!("已完成 {} 项 RUBY 分析任务", task_results.len())
        } else {
            let reasons: Vec<String> = task_results
                .iter()
                .filter(|item| item["ok"].as_bool() != Some(true))
                .filter_map(|item| item["reason"].as_str().map(ToOwned::to_owned))
                .collect();
            if reasons.is_empty() {
                "未找到匹配的 RUBY 任务".into()
            } else {
                reasons.join("；")
            }
        };

        Ok(json!({
            "ok": all_ok,
            "summary": summary,
            "tasks": task_results,
        }))
    }

    pub(super) async fn run_persona_analyzer_for_node(
        &self,
        session_id: &str,
        target_node_id: Option<&str>,
        single_task_id: Option<&str>,
        due_only: bool,
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) -> Result<Value> {
        let run_id = self.persona_analyzer_run_seq.fetch_add(1, Ordering::AcqRel);
        let (cancel_tx, mut cancel_rx) = tokio::sync::watch::channel(false);
        {
            let mut active = self
                .analyzing_persona_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some((_, prev_tx)) = active.insert(session_id.to_string(), (run_id, cancel_tx)) {
                let _ = prev_tx.send(true);
            }
        }
        struct AnalyzerGuard<'a> {
            map: &'a Mutex<
                std::collections::HashMap<String, (u64, tokio::sync::watch::Sender<bool>)>,
            >,
            id: String,
            run_id: u64,
        }
        impl Drop for AnalyzerGuard<'_> {
            fn drop(&mut self) {
                let mut active = self.map.lock().unwrap_or_else(|e| e.into_inner());
                if active
                    .get(&self.id)
                    .is_some_and(|(cur_id, _)| *cur_id == self.run_id)
                {
                    active.remove(&self.id);
                }
            }
        }
        let _guard = AnalyzerGuard {
            map: &self.analyzing_persona_sessions,
            id: session_id.to_string(),
            run_id,
        };

        let (
            session,
            card,
            persona,
            preset_framing,
            worldbooks,
            leaf_id,
            analyzer_cfg,
            mut branch_state,
        ) = {
            let mut catalog = self.lock_catalog();
            let (leaf_id, branch_state, session_cfg, session_clone) = {
                let mut session = catalog
                    .sessions
                    .get_cloned(session_id)
                    .ok_or_else(|| {
                        AppError::NotFound(format!("Theater session '{session_id}' not found"))
                    })?;
                session.ensure_story_tree();
                let leaf_id = target_node_id
                    .map(ToOwned::to_owned)
                    .or_else(|| session.active_leaf_id.clone());
                let branch_state = session.resolve_branch_persona_state(leaf_id.as_deref());
                let session_cfg = session.persona_analyzer_config.clone();
                (leaf_id, branch_state, session_cfg, session)
            };
            let card = catalog
                .cards
                .get_cloned(&session_clone.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let cfg = session_cfg
                .or_else(|| card.ruby_analyzer_config.clone())
                .unwrap_or_else(default_universal_persona_analyzer_config);
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let preset_framing =
                resolve_sidecar_preset_framing(&catalog, &session_clone, &card, &persona);
            let worldbooks = collect_active_worldbooks(&catalog, &session_clone, Some(&card));
            (
                session_clone,
                card,
                persona,
                preset_framing,
                worldbooks,
                leaf_id,
                cfg,
                branch_state,
            )
        };

        let branch_nodes = session.path_node_refs(leaf_id.as_deref());
        if branch_nodes.is_empty() {
            return Err(AppError::Parse("当前篇章尚无可供分析的剧情节点。".into()));
        }
        let resolved_leaf_id = leaf_id.unwrap_or_else(|| branch_nodes.last().unwrap().id.clone());
        let source_fingerprint =
            super::universal_state::story_node_content_fingerprint(&session, &resolved_leaf_id);
        let commitments_summary = if session
            .universal_status_config
            .as_ref()
            .is_some_and(|cfg| cfg.enabled)
        {
            let univ_state = session.resolve_branch_universal_state(Some(&resolved_leaf_id));
            super::universal_state::format_commitments_readonly_summary(
                &univ_state,
                MAX_PERSONA_COMMITMENT_SUMMARY_CHARS,
            )
        } else {
            String::new()
        };

        let tasks_to_run: Vec<TheaterPersonaAnalyzerTask> = if let Some(tid) = single_task_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if tid.starts_with("ontology_npc::") {
                analyzer_cfg
                    .tasks
                    .iter()
                    .filter(|t| t.enabled)
                    .cloned()
                    .collect()
            } else {
                analyzer_cfg
                    .tasks
                    .iter()
                    .filter(|t| t.id == tid)
                    .cloned()
                    .collect()
            }
        } else if due_only {
            select_due_tasks(&analyzer_cfg, &branch_nodes, &branch_state)
        } else {
            analyzer_cfg
                .tasks
                .iter()
                .filter(|t| t.enabled)
                .cloned()
                .collect()
        };

        if tasks_to_run.is_empty() {
            return Ok(json!({
                "ok": true,
                "session": serialize_session_for_ipc(&session)?,
                "ranCount": 0,
                "updatedEntries": [],
            }));
        }

        let (client, primary_provider, model_name) =
            match Self::resolve_persona_analyzer_client_and_model(&session, &analyzer_cfg, config) {
                Ok(triple) => triple,
                Err(err) => {
                    emit_persona_analyzer_event(
                        event_bus,
                        session_id,
                        "error",
                        None,
                        Some(&err.to_string()),
                    );
                    return Err(err);
                }
            };

        let latest_stat_data = branch_nodes
            .iter()
            .rev()
            .find_map(|n| n.stage_turn.stat_data.as_ref().or(n.stat_data.as_ref()));

        let target_npc_from_single_task: Vec<&str> = single_task_id
            .and_then(|tid| tid.trim().strip_prefix("ontology_npc::"))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .into_iter()
            .collect();
        let player_name_filters: Vec<&str> = if persona.name.trim().is_empty() {
            Vec::new()
        } else {
            vec![persona.name.trim()]
        };
        let grounding_opts = LoreGroundingOptions {
            player_names: &player_name_filters,
            target_npc_names: &target_npc_from_single_task,
            activated_entries: None,
            activated_entry_names: None,
        };

        let memory_context = build_story_memory_context(
            &session,
            Some(&resolved_leaf_id),
            &branch_nodes,
            MAX_PERSONA_MEMORY_CONTEXT_CHARS,
        );

        let mut updated_entries: Vec<TheaterPersonaDossierEntry> = Vec::new();
        let mut retired_task_ids: Vec<String> = Vec::new();
        let mut completed_bookmarks: Vec<(String, String)> = Vec::new();
        let mut latest_run_ts: Option<u64> = None;
        let mut ran_count = 0usize;
        let mut remaining_tasks = tasks_to_run.clone();

        let current_branch_floor = (branch_nodes.len() > 0).then_some(branch_nodes.len());
        let mut known_actors_for_guard: Vec<String> = Vec::new();
        if !card.name.trim().is_empty() {
            known_actors_for_guard.push(card.name.trim().to_string());
        }
        for e in &branch_state.entries {
            if let Some(ref mind) = e.ontology_mind {
                if !mind.character_name.trim().is_empty() {
                    known_actors_for_guard.push(mind.character_name.trim().to_string());
                }
            } else if let Some(inferred) = crate::domain::stage::infer_task_subject_actor(
                &e.title,
                &e.task_id,
                &[],
                &persona.name,
            ) {
                known_actors_for_guard.push(inferred);
            }
        }
        for t in &analyzer_cfg.tasks {
            if let Some(inferred) = crate::domain::stage::infer_task_subject_actor(
                &t.display_name,
                &t.id,
                &[],
                &persona.name,
            ) {
                known_actors_for_guard.push(inferred);
            }
        }

        let upsert_task_output = |task: &TheaterPersonaAnalyzerTask,
                                  clean_text: &str,
                                  branch_state: &mut TheaterBranchPersonaState,
                                  updated_entries: &mut Vec<TheaterPersonaDossierEntry>,
                                  completed_bookmarks: &mut Vec<(String, String)>,
                                  latest_run_ts: &mut Option<u64>,
                                  ran_count: &mut usize| {
            let (final_content, sanitized_hits) = if analyzer_cfg.sanitize_cliches {
                sanitize_persona_cliches(clean_text)
            } else {
                (clean_text.trim_matches(['\n', '\r']).to_string(), 0)
            };
            if final_content.trim().is_empty() {
                return false;
            }
            // P0-1 Write-side Perspective Contamination Firewall:
            // Reject contaminated single-subject output before persisting (preserves previous clean dossier).
            let subject_actor = crate::domain::stage::infer_task_subject_actor(
                &task.display_name,
                &task.id,
                &known_actors_for_guard,
                &persona.name,
            )
            .or_else(|| {
                crate::domain::stage::infer_task_subject_actor(
                    &task.output_key,
                    &task.id,
                    &known_actors_for_guard,
                    &persona.name,
                )
            });
            if let Some(ref subj) = subject_actor {
                if let Some(contam) =
                    crate::domain::stage::detect_persona_perspective_contamination(
                        subj,
                        &persona.name,
                        &final_content,
                    )
                {
                    tracing::warn!(
                        session_id = %session_id,
                        task_id = %task.id,
                        subject_actor = %contam.subject_actor,
                        reason = %contam.reason,
                        "Write-side perspective firewall rejected contaminated dossier output; preserving prior clean dossier"
                    );
                    return false;
                }
            }
            let now_ts = unix_now_secs();
            *latest_run_ts = Some(now_ts);
            if let Some(existing) = branch_state.entries.iter_mut().find(|e| e.task_id == task.id) {
                existing.content = final_content;
                existing.ontology_mind = None;
                existing.updated_at = now_ts;
                existing.source_node_id = Some(resolved_leaf_id.clone());
                existing.source_floor = current_branch_floor;
                existing.sanitized_hits = sanitized_hits;
                updated_entries.push(existing.clone());
            } else {
                let entry = TheaterPersonaDossierEntry {
                    id: new_protocol_id("dossier"),
                    task_id: task.id.clone(),
                    output_key: if task.output_key.trim().is_empty() {
                        task.display_name.clone()
                    } else {
                        task.output_key.clone()
                    },
                    title: if task.display_name.trim().is_empty() {
                        task.output_key.clone()
                    } else {
                        task.display_name.clone()
                    },
                    content: final_content,
                    extra_keys: task.extra_keys.clone(),
                    group: "active".into(),
                    enabled: true,
                    constant: task.output_constant,
                    depth_override: None,
                    order: task.order,
                    updated_at: now_ts,
                    source_node_id: Some(resolved_leaf_id.clone()),
                    source_floor: current_branch_floor,
                    sanitized_hits,
                    ontology_mind: None,
                };
                updated_entries.push(entry.clone());
                branch_state.entries.push(entry);
            }
            branch_state
                .task_bookmarks
                .insert(task.id.clone(), resolved_leaf_id.clone());
            completed_bookmarks.push((task.id.clone(), resolved_leaf_id.clone()));
            branch_state.last_run_at = Some(now_ts);
            branch_state.last_error = None;
            *ran_count += 1;
            true
        };

        let budget_profile = session.budget_tier.profile();
        let lore_budget_chars = ((budget_profile.consciousness_lore_tokens * 3) / 2)
            .max(DEFAULT_PERSONA_ANALYZER_LORE_BUDGET_CHARS);
        let delta_token_budget = budget_profile.consciousness_delta_tokens;
        let total_input_token_budget = budget_profile.consciousness_total_input_tokens;
        let analysis_max_output_tokens = budget_profile.consciousness_output_tokens;

        // Guarded Single-Call `living_mind_four` Joint Analyzer Pipeline:
        // - Executes AT MOST ONE joint LLM call per due cycle (zero per-actor calls,
        //   zero silent retry loops, zero fallback to another template on parse failure).
        // - Parses strictly via `parse_living_mind_analyzer_json`.
        // - On LLM or parse failure: records `journal.last_error`, preserves last good state,
        //   and does NOT advance bookmarks or overwrite anything.
        // - Under commit lock: validates ancestor path & source fingerprint, seeds eligible
        //   NPC actors/evidence, and applies per-actor deltas independently via
        //   `validate_and_apply_analyzer_delta`.
        if is_living_mind_four_template(analyzer_cfg.template_id.as_deref()) {
            let task = &tasks_to_run[0];
            let ancestor_node_ids: Vec<String> =
                branch_nodes.iter().map(|n| n.id.clone()).collect();
            let raw_bm = branch_state
                .task_bookmarks
                .get(&task.id)
                .map(String::as_str);
            let manual_recent = !due_only && raw_bm == Some(resolved_leaf_id.as_str());
            let eff_bm = if manual_recent { None } else { raw_bm };
            let turn_batch = collect_incremental_branch_turns_with_budget(
                &branch_nodes,
                eff_bm,
                task,
                &analyzer_cfg.format_protection,
                &card.name,
                &persona.name,
                delta_token_budget,
                manual_recent,
            );
            let incremental_turns = turn_batch.excerpts;
            let covered_node_ids = turn_batch.covered_node_ids;
            let covered_bookmark_id = turn_batch
                .covered_last_node_id
                .unwrap_or_else(|| resolved_leaf_id.clone());
            let uncovered_turns_remaining = turn_batch.uncovered_turns;
            if incremental_turns.is_empty() {
                return Ok(json!({
                    "ok": true,
                    "session": serialize_session_for_ipc(&session)?,
                    "ranCount": 0,
                    "updatedEntries": [],
                    "uncoveredTurns": 0,
                }));
            }

            let lore_context = build_character_lore_context_with_provenance(
                &card,
                &worldbooks,
                &incremental_turns,
                lore_budget_chars,
                Some(&grounding_opts),
            );
            let (seeded_actors, seeded_evidence) = seed_living_mind_actors_and_evidence(
                &session,
                &card,
                &worldbooks,
                &branch_nodes,
                &covered_node_ids,
                &resolved_leaf_id,
                &branch_state,
                task,
                &analyzer_cfg.format_protection,
                &incremental_turns,
                &player_name_filters,
            );

            let mut working_journal = session.mind_journal.clone().unwrap_or_default();
            merge_seeded_actors_and_evidence(
                &mut working_journal,
                &seeded_actors,
                &seeded_evidence,
                &player_name_filters,
            );

            let run_label = "四元意识 · 联合增量推演";
            emit_persona_analyzer_event(
                event_bus,
                session_id,
                "running",
                Some(run_label),
                None,
            );

            let mut four_messages = build_living_mind_four_analyzer_messages(
                &analyzer_cfg,
                task,
                &card,
                &persona,
                &worldbooks,
                &working_journal,
                &ancestor_node_ids,
                &covered_node_ids,
                latest_stat_data,
                &commitments_summary,
                &lore_context,
                &memory_context,
                &incremental_turns,
                &player_name_filters,
            );
            apply_sidecar_preset_framing(&mut four_messages, &preset_framing);
            let mut framed_messages = ensure_neutral_analysis_framing(&four_messages);
            let _ = enforce_sidecar_total_input_token_budget(
                &mut framed_messages,
                total_input_token_budget,
            );
            let citable_evidence_ids = extract_surviving_citable_evidence_ids(
                &framed_messages,
                &working_journal,
                &ancestor_node_ids,
            );

            let mut sampling = crate::domain::stage::SamplingParams::default();
            sampling.temperature = Some(0.25);
            sampling.max_tokens = Some(analysis_max_output_tokens);

            let record_four_error = |err_msg: &str| {
                let mut catalog = self.lock_catalog();
                if let Some(target) = catalog.sessions.get_mut(session_id) {
                    target.ensure_story_tree();
                    let live_fp = super::universal_state::story_node_content_fingerprint(
                        target,
                        &resolved_leaf_id,
                    );
                    let stale = live_fp.is_none()
                        || source_fingerprint.is_some_and(|exp| live_fp != Some(exp));
                    if !stale {
                        let journal = target
                            .mind_journal
                            .get_or_insert_with(TheaterMindJournal::default);
                        journal.last_error = Some(err_msg.to_string());
                        target.updated_at = Utc::now().to_rfc3339();
                        let _ = self.save_single_session(&mut catalog, session_id);
                    }
                }
            };

            // Strictly ONE joint LLM call per cycle (no retry loop, no fallback template).
            let raw_clean = match call_llm_streaming_with_timeout_cancellable(
                &client,
                &model_name,
                &framed_messages,
                &sampling,
                Some(&mut cancel_rx),
            )
            .await
            .and_then(|raw| validate_sidecar_output(&raw))
            {
                Ok(text) => text,
                Err(err) if sidecar_llm::is_sidecar_cancelled_error(&err) => {
                    emit_persona_analyzer_event(
                        event_bus,
                        session_id,
                        "cancelled",
                        Some(run_label),
                        Some(sidecar_llm::SIDECAR_CANCELLED_ERR_MARKER),
                    );
                    return Ok(json!({
                        "ok": true,
                        "cancelled": true,
                        "ranCount": 0,
                        "updatedEntries": [],
                        "session": serialize_session_for_ipc(&session)?,
                    }));
                }
                Err(err) => {
                    let msg = err.to_string();
                    record_four_error(&msg);
                    emit_persona_analyzer_event(
                        event_bus,
                        session_id,
                        "error",
                        Some(run_label),
                        Some(&msg),
                    );
                    return Err(err);
                }
            };

            let request_id = new_protocol_id("mind_req");
            let source_fp_str = source_fingerprint.map(|fp| fp.to_string());
            let parsed_deltas = match parse_living_mind_analyzer_json(
                &raw_clean,
                &resolved_leaf_id,
                &request_id,
                source_fp_str.clone(),
            ) {
                Ok(deltas) => deltas,
                Err(parse_err) => {
                    tracing::warn!(
                        session_id = %session_id,
                        raw_chars = raw_clean.chars().count(),
                        error = %parse_err,
                        "living_mind_four JSON parse failed"
                    );
                    record_four_error(&parse_err);
                    emit_persona_analyzer_event(
                        event_bus,
                        session_id,
                        "error",
                        Some(run_label),
                        Some(&parse_err),
                    );
                    return Err(AppError::Parse(parse_err));
                }
            };

            // Under commit lock: re-read session, validate ancestor path & source fingerprint,
            // seed actors/evidence, and commit per-actor deltas independently.
            let (updated_session, applied_count, rejected_reasons) = {
                let mut catalog = self.lock_catalog();
                let target = catalog.sessions.get_mut(session_id).ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
                target.ensure_story_tree();

                let live_fp = super::universal_state::story_node_content_fingerprint(
                    target,
                    &resolved_leaf_id,
                );
                let live_ancestor_ids: Vec<String> = target
                    .path_node_refs(Some(&resolved_leaf_id))
                    .into_iter()
                    .map(|n| n.id.clone())
                    .collect();
                let on_path = live_ancestor_ids.iter().any(|id| id == &resolved_leaf_id);
                let stale = !on_path
                    || live_fp.is_none()
                    || source_fingerprint.is_some_and(|exp| live_fp != Some(exp));
                if stale {
                    return Ok(json!({
                        "ok": true,
                        "session": serialize_session_for_ipc(target)?,
                        "ranCount": 0,
                        "updatedEntries": [],
                    }));
                }

                let journal = target
                    .mind_journal
                    .get_or_insert_with(TheaterMindJournal::default);
                merge_seeded_actors_and_evidence(
                    journal,
                    &seeded_actors,
                    &seeded_evidence,
                    &player_name_filters,
                );

                let total_parsed = parsed_deltas.len();
                let mut applied_count = 0usize;
                let mut duplicate_count = 0usize;
                let mut rejected_reasons: Vec<String> = Vec::new();
                for actor_delta in parsed_deltas {
                    let aid = actor_delta.actor_id.clone();
                    match validate_and_apply_analyzer_delta_with_citable_evidence(
                        journal,
                        &live_ancestor_ids,
                        &resolved_leaf_id,
                        source_fp_str.as_deref(),
                        &player_name_filters,
                        Some(&citable_evidence_ids),
                        actor_delta,
                    ) {
                        Ok(true) => applied_count += 1,
                        Ok(false) => duplicate_count += 1,
                        Err(reason) => rejected_reasons.push(format!("{aid}: {reason}")),
                    }
                }

                if rejected_reasons.is_empty() {
                    journal.last_error = None;
                } else {
                    journal.last_error = Some(rejected_reasons.join("；"));
                }
                let journal_last_error = journal.last_error.clone();

                let should_advance_bookmark =
                    total_parsed == 0 || applied_count > 0 || duplicate_count > 0;
                if should_advance_bookmark {
                    let now_ts = unix_now_secs();
                    let mut latest_bstate =
                        target.resolve_branch_persona_state(Some(&resolved_leaf_id));
                    for t in &tasks_to_run {
                        latest_bstate
                            .task_bookmarks
                            .insert(t.id.clone(), covered_bookmark_id.clone());
                    }
                    latest_bstate.last_run_at = Some(now_ts);
                    latest_bstate.last_error = journal_last_error;
                    target.set_branch_persona_state(&resolved_leaf_id, latest_bstate);
                }

                target.updated_at = Utc::now().to_rfc3339();
                let cloned = target.clone();
                self.save_single_session(&mut catalog, session_id)?;
                (cloned, applied_count, rejected_reasons)
            };

            emit_persona_analyzer_event(
                event_bus,
                session_id,
                "done",
                Some(run_label),
                if rejected_reasons.is_empty() {
                    None
                } else {
                    Some("partial_actor_rejection")
                },
            );

            return Ok(json!({
                "ok": true,
                "session": serialize_session_for_ipc(&updated_session)?,
                "ranCount": applied_count,
                "rejectedActors": rejected_reasons,
                "updatedEntries": [],
                "uncoveredTurns": uncovered_turns_remaining,
            }));
        }

        // Unified Per-NPC Ontology（「是论」）Consciousness Pipeline for `living_mind_lite`
        // and `living_mind_deep`: produces one independent 4-axis card per major NPC in a
        // single grounded LLM call (with Worldbook + Chronicle + Memory Tables + recent turns).
        let is_ontology_template = matches!(
            analyzer_cfg.template_id.as_deref(),
            Some("living_mind_lite" | "living_mind_deep")
        );
        let can_run_unified_ontology = is_ontology_template
            && (single_task_id.is_none()
                || single_task_id
                    .map(str::trim)
                    .is_some_and(|tid| {
                        tid.starts_with("ontology_npc::")
                            || LEGACY_BUILTIN_CONSCIOUSNESS_TASK_IDS.contains(&tid)
                    }))
            && remaining_tasks
                .iter()
                .all(|t| t.prompt_key.trim().is_empty());

        if can_run_unified_ontology && !remaining_tasks.is_empty() {
            let is_deep = analyzer_cfg.template_id.as_deref() == Some("living_mind_deep");
            let earliest_bookmark: Option<&str> = {
                let mut min_pos: Option<(usize, &str)> = None;
                let mut any_unbookmarked = false;
                for t in &remaining_tasks {
                    let raw_bm = branch_state.task_bookmarks.get(&t.id).map(String::as_str);
                    let eff_bm = if !due_only && raw_bm == Some(resolved_leaf_id.as_str()) {
                        None
                    } else {
                        raw_bm
                    };
                    match eff_bm.and_then(|bm| {
                        branch_nodes
                            .iter()
                            .position(|n| n.id == bm)
                            .map(|idx| (idx, bm))
                    }) {
                        Some((idx, bm)) => {
                            if min_pos.is_none_or(|(best_idx, _)| idx < best_idx) {
                                min_pos = Some((idx, bm));
                            }
                        }
                        None => {
                            any_unbookmarked = true;
                        }
                    }
                }
                if any_unbookmarked {
                    None
                } else {
                    min_pos.map(|(_, bm)| bm)
                }
            };

            let turn_batch = collect_incremental_branch_turns_with_budget(
                &branch_nodes,
                earliest_bookmark,
                &remaining_tasks[0],
                &analyzer_cfg.format_protection,
                &card.name,
                &persona.name,
                delta_token_budget,
                !due_only && earliest_bookmark.is_none() && !branch_state.task_bookmarks.is_empty(),
            );
            let incremental_turns = turn_batch.excerpts;
            if !incremental_turns.is_empty() {
                let lore_context = build_character_lore_context_with_provenance(
                    &card,
                    &worldbooks,
                    &incremental_turns,
                    lore_budget_chars,
                    Some(&grounding_opts),
                );
                let run_label = if is_deep {
                    "是论 · 深度人物意识推演"
                } else {
                    "是论 · 日常人物意识推演"
                };
                emit_persona_analyzer_event(
                    event_bus,
                    session_id,
                    "running",
                    Some(run_label),
                    None,
                );
                let mut ontology_messages = build_ontology_analyzer_messages(
                    &analyzer_cfg,
                    is_deep,
                    &card,
                    &persona,
                    &branch_state,
                    latest_stat_data,
                    &commitments_summary,
                    &lore_context,
                    &memory_context,
                    &incremental_turns,
                );
                apply_sidecar_preset_framing(&mut ontology_messages, &preset_framing);
                let _ = enforce_sidecar_total_input_token_budget(
                    &mut ontology_messages,
                    total_input_token_budget,
                );
                let mut sampling = crate::domain::stage::SamplingParams::default();
                sampling.temperature = Some(0.45);
                sampling.max_tokens = Some(analysis_max_output_tokens);

                match Self::invoke_persona_analyzer_llm_cancellable(
                    &session,
                    config,
                    &client,
                    &primary_provider,
                    &model_name,
                    &ontology_messages,
                    &sampling,
                    Some(&mut cancel_rx),
                )
                .await
                {
                    Ok(clean_text) => {
                        let parsed_npcs = parse_ontology_npc_cards(&clean_text, &persona.name);
                        if !parsed_npcs.is_empty() {
                            let now_ts = unix_now_secs();
                            latest_run_ts = Some(now_ts);
                            for (idx, mut mind) in parsed_npcs.into_iter().enumerate() {
                                let mut total_hits = 0u32;
                                if analyzer_cfg.sanitize_cliches {
                                    for field in [
                                        &mut mind.core_being,
                                        &mut mind.situational_lens,
                                        &mut mind.being_for_others,
                                        &mut mind.becoming,
                                    ] {
                                        if !field.trim().is_empty() {
                                            let (cleaned, h) = sanitize_persona_cliches(field);
                                            *field = cleaned;
                                            total_hits = total_hits.saturating_add(h);
                                        }
                                    }
                                }
                                mind.presence = normalize_ontology_presence(&mind.presence);
                                let npc_key = normalize_ontology_npc_key(&mind.character_name);
                                if npc_key.is_empty() {
                                    continue;
                                }
                                let npc_task_id = format!("ontology_npc::{npc_key}");
                                let default_group = if mind.presence == "latent" {
                                    "history".to_string()
                                } else {
                                    "active".to_string()
                                };

                                let body_preview = format_ontology_mind_body(&mind);
                                if let Some(contam) =
                                    crate::domain::stage::detect_persona_perspective_contamination(
                                        &mind.character_name,
                                        &persona.name,
                                        &body_preview,
                                    )
                                {
                                    tracing::warn!(
                                        session_id = %session_id,
                                        task_id = %npc_task_id,
                                        subject_actor = %contam.subject_actor,
                                        reason = %contam.reason,
                                        "Write-side perspective firewall rejected contaminated ontology NPC card; preserving prior clean card"
                                    );
                                    continue;
                                }

                                if let Some(existing) = branch_state
                                    .entries
                                    .iter_mut()
                                    .find(|e| e.task_id == npc_task_id)
                                {
                                    if mind.core_being.trim().is_empty() {
                                        if let Some(prev_core) = existing
                                            .ontology_mind
                                            .as_ref()
                                            .map(|pm| pm.core_being.trim())
                                            .filter(|s| !s.is_empty())
                                        {
                                            mind.core_being = prev_core.to_string();
                                        }
                                    }
                                    let body = format_ontology_mind_body(&mind);
                                    existing.title = mind.character_name.clone();
                                    existing.output_key = mind.character_name.clone();
                                    existing.content = body;
                                    existing.ontology_mind = Some(mind);
                                    if existing.group != "pinned" {
                                        existing.group = default_group;
                                    }
                                    existing.updated_at = now_ts;
                                    existing.source_node_id = Some(resolved_leaf_id.clone());
                                    existing.source_floor = current_branch_floor;
                                    existing.sanitized_hits = total_hits;
                                    updated_entries.push(existing.clone());
                                } else {
                                    let body = format_ontology_mind_body(&mind);
                                    let entry = TheaterPersonaDossierEntry {
                                        id: new_protocol_id("dossier"),
                                        task_id: npc_task_id,
                                        output_key: mind.character_name.clone(),
                                        title: mind.character_name.clone(),
                                        content: body,
                                        extra_keys: Vec::new(),
                                        group: default_group,
                                        enabled: true,
                                        constant: true,
                                        depth_override: None,
                                        order: 78 + idx as i32,
                                        updated_at: now_ts,
                                        source_node_id: Some(resolved_leaf_id.clone()),
                                        source_floor: current_branch_floor,
                                        sanitized_hits: total_hits,
                                        ontology_mind: Some(mind),
                                    };
                                    updated_entries.push(entry.clone());
                                    branch_state.entries.push(entry);
                                }
                                ran_count += 1;
                            }

                            for legacy_tid in LEGACY_BUILTIN_CONSCIOUSNESS_TASK_IDS {
                                retired_task_ids.push((*legacy_tid).to_string());
                            }
                            for t in &remaining_tasks {
                                branch_state
                                    .task_bookmarks
                                    .insert(t.id.clone(), resolved_leaf_id.clone());
                                completed_bookmarks
                                    .push((t.id.clone(), resolved_leaf_id.clone()));
                            }
                            branch_state.last_run_at = Some(now_ts);
                            branch_state.last_error = None;
                            remaining_tasks.clear();
                        } else {
                            tracing::warn!(
                                session_id = %session_id,
                                "Unified Ontology analyzer output contained no parseable ===NPC:...=== cards; falling back to legacy task path"
                            );
                        }
                    }
                    Err(err) if sidecar_llm::is_sidecar_cancelled_error(&err) => {
                        let session_for_ipc = if !updated_entries.is_empty()
                            || !completed_bookmarks.is_empty()
                        {
                            self.persist_persona_deltas_guarded(
                                session_id,
                                &resolved_leaf_id,
                                source_fingerprint,
                                &updated_entries,
                                &retired_task_ids,
                                &completed_bookmarks,
                                latest_run_ts,
                                None,
                            )
                            .unwrap_or_else(|_| session.clone())
                        } else {
                            session.clone()
                        };
                        emit_persona_analyzer_event(
                            event_bus,
                            session_id,
                            "cancelled",
                            Some(run_label),
                            Some(sidecar_llm::SIDECAR_CANCELLED_ERR_MARKER),
                        );
                        return Ok(json!({
                            "ok": true,
                            "cancelled": true,
                            "ranCount": updated_entries.len(),
                            "updatedEntries": updated_entries,
                            "session": serialize_session_for_ipc(&session_for_ipc)?,
                        }));
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        let _ = self.persist_persona_deltas_guarded(
                            session_id,
                            &resolved_leaf_id,
                            source_fingerprint,
                            &updated_entries,
                            &retired_task_ids,
                            &completed_bookmarks,
                            latest_run_ts,
                            Some(msg.clone()),
                        );
                        emit_persona_analyzer_event(
                            event_bus,
                            session_id,
                            "error",
                            Some(run_label),
                            Some(&msg),
                        );
                        return Err(err);
                    }
                }
            }
        }

        // Single-Call 3-Card Structured Split fallback for `living_mind_deep` when unified
        // Ontology parsing produced no NPC cards.
        if single_task_id.is_none()
            && analyzer_cfg.template_id.as_deref() == Some("living_mind_deep")
            && !remaining_tasks.is_empty()
        {
            let deep_tasks: Vec<TheaterPersonaAnalyzerTask> = remaining_tasks
                .iter()
                .filter(|t| DEEP_COMBINED_TASK_IDS.contains(&t.id.as_str()))
                .cloned()
                .collect();
            if deep_tasks.len() >= 2 {
                // Pick the earliest bookmark among due deep tasks so none miss incremental turns.
                let earliest_bookmark: Option<&str> = {
                    let mut min_pos: Option<(usize, &str)> = None;
                    let mut any_unbookmarked = false;
                    for dt in &deep_tasks {
                        let raw_bm = branch_state.task_bookmarks.get(&dt.id).map(String::as_str);
                        let eff_bm = if !due_only && raw_bm == Some(resolved_leaf_id.as_str()) {
                            None
                        } else {
                            raw_bm
                        };
                        match eff_bm.and_then(|bm| {
                            branch_nodes
                                .iter()
                                .position(|n| n.id == bm)
                                .map(|idx| (idx, bm))
                        }) {
                            Some((idx, bm)) => {
                                if min_pos.is_none_or(|(best_idx, _)| idx < best_idx) {
                                    min_pos = Some((idx, bm));
                                }
                            }
                            None => {
                                any_unbookmarked = true;
                            }
                        }
                    }
                    if any_unbookmarked {
                        None
                    } else {
                        min_pos.map(|(_, bm)| bm)
                    }
                };

                let turn_batch = collect_incremental_branch_turns_with_budget(
                    &branch_nodes,
                    earliest_bookmark,
                    &deep_tasks[0],
                    &analyzer_cfg.format_protection,
                    &card.name,
                    &persona.name,
                    delta_token_budget,
                    !due_only
                        && earliest_bookmark.is_none()
                        && !branch_state.task_bookmarks.is_empty(),
                );
                let incremental_turns = turn_batch.excerpts;
                if !incremental_turns.is_empty() {
                    let lore_context = build_character_lore_context_with_provenance(
                        &card,
                        &worldbooks,
                        &incremental_turns,
                        lore_budget_chars,
                        Some(&grounding_opts),
                    );
                    emit_persona_analyzer_event(
                        event_bus,
                        session_id,
                        "running",
                        Some("深度博弈 · 三卡联合推演"),
                        None,
                    );
                    let mut combined_messages = build_combined_deep_analyzer_messages(
                        &analyzer_cfg,
                        &deep_tasks,
                        &card,
                        &persona,
                        &worldbooks,
                        &branch_state,
                        latest_stat_data,
                        &commitments_summary,
                        &lore_context,
                        &memory_context,
                        &incremental_turns,
                    );
                    apply_sidecar_preset_framing(&mut combined_messages, &preset_framing);
                    let _ = enforce_sidecar_total_input_token_budget(
                        &mut combined_messages,
                        total_input_token_budget,
                    );
                    let mut sampling = crate::domain::stage::SamplingParams::default();
                    sampling.temperature = Some(0.35);
                    sampling.max_tokens = Some(analysis_max_output_tokens);

                    match Self::invoke_persona_analyzer_llm_cancellable(
                        &session,
                        config,
                        &client,
                        &primary_provider,
                        &model_name,
                        &combined_messages,
                        &sampling,
                        Some(&mut cancel_rx),
                    )
                    .await
                    {
                        Ok(clean_text) => {
                            let parsed =
                                parse_combined_consciousness_cards(&clean_text, &deep_tasks);
                            if !parsed.is_empty() {
                                let mut satisfied_ids = std::collections::HashSet::new();
                                for dt in &deep_tasks {
                                    if let Some(section_body) = parsed.get(&dt.id) {
                                        if upsert_task_output(
                                            dt,
                                            section_body,
                                            &mut branch_state,
                                            &mut updated_entries,
                                            &mut completed_bookmarks,
                                            &mut latest_run_ts,
                                            &mut ran_count,
                                        ) {
                                            satisfied_ids.insert(dt.id.clone());
                                        }
                                    }
                                }
                                remaining_tasks.retain(|t| !satisfied_ids.contains(&t.id));
                            } else {
                                tracing::warn!(
                                    session_id = %session_id,
                                    "Combined living_mind_deep output omitted ===CARD:...=== markers; falling back to per-task execution"
                                );
                            }
                        }
                        Err(err) if sidecar_llm::is_sidecar_cancelled_error(&err) => {
                            let session_for_ipc = if !updated_entries.is_empty()
                                || !completed_bookmarks.is_empty()
                            {
                                self.persist_persona_deltas_guarded(
                                    session_id,
                                    &resolved_leaf_id,
                                    source_fingerprint,
                                    &updated_entries,
                                    &retired_task_ids,
                                    &completed_bookmarks,
                                    latest_run_ts,
                                    None,
                                )
                                .unwrap_or_else(|_| session.clone())
                            } else {
                                session.clone()
                            };
                            emit_persona_analyzer_event(
                                event_bus,
                                session_id,
                                "cancelled",
                                Some("深度博弈 · 三卡联合推演"),
                                Some(sidecar_llm::SIDECAR_CANCELLED_ERR_MARKER),
                            );
                            return Ok(json!({
                                "ok": true,
                                "cancelled": true,
                                "ranCount": updated_entries.len(),
                                "updatedEntries": updated_entries,
                                "session": serialize_session_for_ipc(&session_for_ipc)?,
                            }));
                        }
                        Err(err) => {
                            let msg = err.to_string();
                            let _ = self.persist_persona_deltas_guarded(
                                session_id,
                                &resolved_leaf_id,
                                source_fingerprint,
                                &updated_entries,
                                &retired_task_ids,
                                &completed_bookmarks,
                                latest_run_ts,
                                Some(msg.clone()),
                            );
                            emit_persona_analyzer_event(
                                event_bus,
                                session_id,
                                "error",
                                Some("深度博弈 · 三卡联合推演"),
                                Some(&msg),
                            );
                            return Err(err);
                        }
                    }
                }
            }
        }

        let mut consecutive_failures: usize = 0;
        let mut last_non_fatal_err: Option<String> = None;

        for (task_idx, task) in remaining_tasks.iter().enumerate() {
            if *cancel_rx.borrow() {
                let session_for_ipc =
                    if !updated_entries.is_empty() || !completed_bookmarks.is_empty() {
                        self.persist_persona_deltas_guarded(
                            session_id,
                            &resolved_leaf_id,
                            source_fingerprint,
                            &updated_entries,
                            &retired_task_ids,
                            &completed_bookmarks,
                            latest_run_ts,
                            None,
                        )
                        .unwrap_or_else(|_| session.clone())
                    } else {
                        session.clone()
                    };
                emit_persona_analyzer_event(
                    event_bus,
                    session_id,
                    "cancelled",
                    Some(&task.display_name),
                    Some(sidecar_llm::SIDECAR_CANCELLED_ERR_MARKER),
                );
                return Ok(json!({
                    "ok": true,
                    "cancelled": true,
                    "ranCount": updated_entries.len(),
                    "updatedEntries": updated_entries,
                    "session": serialize_session_for_ipc(&session_for_ipc)?,
                }));
            }

            emit_persona_analyzer_event(
                event_bus,
                session_id,
                "running",
                Some(&task.display_name),
                None,
            );

            // For manual single-task re-runs when bookmark already equals active leaf, fall back
            // to the recent window so manual "重跑" always has fresh context.
            let raw_bookmark = branch_state.task_bookmarks.get(&task.id).map(String::as_str);
            let manual_recent = !due_only && raw_bookmark == Some(resolved_leaf_id.as_str());
            let effective_bookmark = if manual_recent { None } else { raw_bookmark };

            let turn_batch = collect_incremental_branch_turns_with_budget(
                &branch_nodes,
                effective_bookmark,
                task,
                &analyzer_cfg.format_protection,
                &card.name,
                &persona.name,
                delta_token_budget,
                manual_recent,
            );
            let incremental_turns = turn_batch.excerpts;
            if incremental_turns.is_empty() {
                continue;
            }

            let lore_context = build_character_lore_context_with_provenance(
                &card,
                &worldbooks,
                &incremental_turns,
                lore_budget_chars,
                Some(&grounding_opts),
            );
            let mut messages = build_persona_analyzer_messages(
                &analyzer_cfg,
                task,
                &card,
                &persona,
                &worldbooks,
                &branch_state,
                latest_stat_data,
                &commitments_summary,
                &lore_context,
                &memory_context,
                &incremental_turns,
            );
            apply_sidecar_preset_framing(&mut messages, &preset_framing);
            let _ =
                enforce_sidecar_total_input_token_budget(&mut messages, total_input_token_budget);
            let mut sampling = crate::domain::stage::SamplingParams::default();
            sampling.temperature = Some(0.35);
            sampling.max_tokens = Some(analysis_max_output_tokens);

            let clean_text = match Self::invoke_persona_analyzer_llm_cancellable(
                &session,
                config,
                &client,
                &primary_provider,
                &model_name,
                &messages,
                &sampling,
                Some(&mut cancel_rx),
            )
            .await
            {
                Ok(text) => text,
                Err(err) if sidecar_llm::is_sidecar_cancelled_error(&err) => {
                    let session_for_ipc =
                        if !updated_entries.is_empty() || !completed_bookmarks.is_empty() {
                            self.persist_persona_deltas_guarded(
                                session_id,
                                &resolved_leaf_id,
                                source_fingerprint,
                                &updated_entries,
                                &retired_task_ids,
                                &completed_bookmarks,
                                latest_run_ts,
                                None,
                            )
                            .unwrap_or_else(|_| session.clone())
                        } else {
                            session.clone()
                        };
                    emit_persona_analyzer_event(
                        event_bus,
                        session_id,
                        "cancelled",
                        Some(&task.display_name),
                        Some(sidecar_llm::SIDECAR_CANCELLED_ERR_MARKER),
                    );
                    return Ok(json!({
                        "ok": true,
                        "cancelled": true,
                        "ranCount": updated_entries.len(),
                        "updatedEntries": updated_entries,
                        "session": serialize_session_for_ipc(&session_for_ipc)?,
                    }));
                }
                Err(err) => {
                    let msg = err.to_string();
                    consecutive_failures += 1;
                    last_non_fatal_err = Some(msg.clone());
                    let remaining_after = remaining_tasks.len().saturating_sub(task_idx + 1);

                    // 2-consecutive-failure circuit breaker: halt remaining multi-task queue
                    // immediately while keeping any earlier succeeded tasks persisted.
                    if consecutive_failures >= 2 && remaining_after > 0 {
                        let cb_msg = format!(
                            "连续 2 个分析任务失败，已自动止损中止剩余 {remaining_after} 个任务。最后错误：{msg}"
                        );
                        let _ = self.persist_persona_deltas_guarded(
                            session_id,
                            &resolved_leaf_id,
                            source_fingerprint,
                            &updated_entries,
                            &retired_task_ids,
                            &completed_bookmarks,
                            latest_run_ts,
                            Some(cb_msg.clone()),
                        );
                        emit_persona_analyzer_event(
                            event_bus,
                            session_id,
                            "error",
                            Some(&task.display_name),
                            Some(&cb_msg),
                        );
                        return Err(AppError::Other(cb_msg));
                    }

                    // If this is the last task (or only task in queue), surface error immediately.
                    if remaining_after == 0 {
                        let _ = self.persist_persona_deltas_guarded(
                            session_id,
                            &resolved_leaf_id,
                            source_fingerprint,
                            &updated_entries,
                            &retired_task_ids,
                            &completed_bookmarks,
                            latest_run_ts,
                            Some(msg.clone()),
                        );
                        emit_persona_analyzer_event(
                            event_bus,
                            session_id,
                            "error",
                            Some(&task.display_name),
                            Some(&msg),
                        );
                        return Err(err);
                    }

                    // Single isolated failure with tasks remaining: log & continue to next task.
                    tracing::warn!(
                        session_id = %session_id,
                        task_id = %task.id,
                        consecutive_failures,
                        remaining_after,
                        "Persona analyzer task failed; continuing before circuit breaker threshold: {msg}"
                    );
                    continue;
                }
            };

            consecutive_failures = 0;
            upsert_task_output(
                task,
                &clean_text,
                &mut branch_state,
                &mut updated_entries,
                &mut completed_bookmarks,
                &mut latest_run_ts,
                &mut ran_count,
            );
        }

        // Replay per-task deltas under the catalog lock against the LATEST branch persona state
        // (guarded by source-node fingerprint, floor monotonicity, and descendant freshness checks)
        // so late runs never overwrite deleted/regenerated nodes or newer descendant states.
        let force_manual_overwrite = !due_only && single_task_id.is_some();
        let updated_session = self.persist_persona_deltas_guarded_with_mode(
            session_id,
            &resolved_leaf_id,
            source_fingerprint,
            &updated_entries,
            &retired_task_ids,
            &completed_bookmarks,
            latest_run_ts,
            last_non_fatal_err,
            force_manual_overwrite,
        )?;

        emit_persona_analyzer_event(
            event_bus,
            session_id,
            "done",
            tasks_to_run.last().map(|t| t.display_name.as_str()),
            None,
        );

        Ok(json!({
            "ok": true,
            "session": serialize_session_for_ipc(&updated_session)?,
            "ranCount": ran_count,
            "updatedEntries": updated_entries,
        }))
    }

    /// Fire-and-forget post-turn background persona analysis scheduler (zero foreground latency).
    pub(super) fn spawn_post_turn_persona_analyzer(
        self: &Arc<Self>,
        updated_session: &TheaterSession,
        turn_id: &str,
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) {
        if !updated_session.persona_analyzer_enabled {
            return;
        }
        let cfg = updated_session
            .persona_analyzer_config
            .clone()
            .unwrap_or_else(default_universal_persona_analyzer_config);
        let branch_nodes = updated_session.path_node_refs(Some(turn_id));
        let branch_state = updated_session.resolve_branch_persona_state(Some(turn_id));
        if select_due_tasks(&cfg, &branch_nodes, &branch_state).is_empty() {
            return;
        }

        let mgr = Arc::clone(self);
        let sid = updated_session.id.clone();
        let tid = turn_id.to_string();
        let rt_cfg = config.clone();
        let bus = event_bus.clone();
        tokio::spawn(async move {
            if let Err(err) = mgr
                .run_persona_analyzer_for_node(&sid, Some(&tid), None, true, &rt_cfg, &bus)
                .await
            {
                tracing::warn!(
                    session_id = %sid,
                    turn_id = %tid,
                    "Background persona analyzer run failed: {err}"
                );
            }
        });
    }

    /// Read paginated branch-local Four-Part Living Mind history and inspection view.
    ///
    /// When `director_mode == false`, strictly omits `director_only` / `ImplicitHypothesis`
    /// interpretations, pending unconfirmed event proposals, and internal sync conflicts.
    pub fn get_mind_history(
        &self,
        session_id: &str,
        leaf_id: Option<&str>,
        actor_id: Option<&str>,
        director_mode: bool,
        cursor: usize,
        limit: usize,
    ) -> Result<TheaterMindHistoryPage> {
        let mut catalog = self.lock_catalog();
        let mut session = catalog
            .sessions
            .get_cloned(session_id)
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        drop(catalog);
        session.ensure_story_tree();

        let requested_leaf = leaf_id.map(str::trim).filter(|s| !s.is_empty());
        if let Some(req_leaf) = requested_leaf {
            if !session.story_nodes.iter().any(|n| n.id == req_leaf) {
                return Err(AppError::NotFound(format!(
                    "Story node '{req_leaf}' not found in session '{session_id}'"
                )));
            }
        }
        let resolved_leaf_id = requested_leaf
            .map(ToOwned::to_owned)
            .or_else(|| session.active_leaf_id.clone())
            .or_else(|| session.story_nodes.last().map(|n| n.id.clone()))
            .unwrap_or_else(|| "__root__".to_string());

        let ancestor_ids: Vec<String> = session
            .path_node_refs(Some(&resolved_leaf_id))
            .into_iter()
            .map(|n| n.id.clone())
            .collect();

        Ok(build_mind_history_page(
            session.mind_journal.as_ref(),
            &session.id,
            &resolved_leaf_id,
            &ancestor_ids,
            actor_id,
            director_mode,
            cursor,
            limit,
        ))
    }

    /// Apply a director review action (`confirm_event`, `reject_event`, `withdraw_event`,
    /// `lock_claim`, `unlock_claim`, `edit_claim`, `resolve_conflict`) with optimistic
    /// concurrency (`expected_revision`), persisting the session ONLY when `result.applied == true`.
    #[allow(clippy::too_many_arguments)]
    pub fn review_mind_change(
        &self,
        session_id: &str,
        leaf_id: Option<&str>,
        actor_id: &str,
        expected_revision: u64,
        target_id: &str,
        review_action: TheaterMindReviewAction,
        edited_text: Option<String>,
        reason: Option<String>,
    ) -> Result<TheaterMindReviewResult> {
        let actor_id = actor_id.trim();
        let target_id = target_id.trim();
        if actor_id.is_empty() {
            return Err(AppError::Parse(
                "theater_review_mind_change requires non-empty 'actorId'".into(),
            ));
        }
        if target_id.is_empty() {
            return Err(AppError::Parse(
                "theater_review_mind_change requires non-empty 'targetId'".into(),
            ));
        }

        let mut catalog = self.lock_catalog();
        let target = catalog
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        target.ensure_story_tree();

        let requested_leaf = leaf_id.map(str::trim).filter(|s| !s.is_empty());
        if let Some(req_leaf) = requested_leaf {
            if !target.story_nodes.iter().any(|n| n.id == req_leaf) {
                return Err(AppError::NotFound(format!(
                    "Story node '{req_leaf}' not found in session '{session_id}'"
                )));
            }
        }
        let resolved_leaf_id = requested_leaf
            .map(ToOwned::to_owned)
            .or_else(|| target.active_leaf_id.clone())
            .or_else(|| target.story_nodes.last().map(|n| n.id.clone()))
            .unwrap_or_else(|| "__root__".to_string());

        let ancestor_ids: Vec<String> = target
            .path_node_refs(Some(&resolved_leaf_id))
            .into_iter()
            .map(|n| n.id.clone())
            .collect();

        let template_id = target
            .persona_analyzer_config
            .as_ref()
            .and_then(|c| c.template_id.as_deref())
            .unwrap_or("living_mind_four")
            .to_string();
        let enabled = target.persona_analyzer_enabled
            && is_living_mind_four_template(Some(&template_id));

        let result = if let Some(ref mut journal) = target.mind_journal {
            apply_director_review_action(
                journal,
                &ancestor_ids,
                &resolved_leaf_id,
                actor_id,
                expected_revision,
                target_id,
                review_action,
                edited_text,
                reason,
                enabled,
                &template_id,
            )
        } else {
            let mut empty = TheaterMindJournal::default();
            apply_director_review_action(
                &mut empty,
                &ancestor_ids,
                &resolved_leaf_id,
                actor_id,
                expected_revision,
                target_id,
                review_action,
                edited_text,
                reason,
                enabled,
                &template_id,
            )
        };

        if result.applied {
            target.updated_at = Utc::now().to_rfc3339();
            self.save_single_session(&mut catalog, session_id)?;
        }

        Ok(result)
    }
}

fn strip_ruby_wrapper_chars(raw: &str) -> &str {
    let mut s = raw.trim();
    loop {
        let next = s
            .strip_prefix('<')
            .and_then(|v| v.strip_suffix('>'))
            .or_else(|| s.strip_prefix('【').and_then(|v| v.strip_suffix('】')))
            .or_else(|| s.strip_prefix('[').and_then(|v| v.strip_suffix(']')))
            .or_else(|| s.strip_prefix('"').and_then(|v| v.strip_suffix('"')))
            .or_else(|| s.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')));
        match next {
            Some(inner) => s = inner.trim(),
            None => return s,
        }
    }
}

fn normalize_ruby_lookup_token(raw: &str) -> String {
    let stripped = strip_ruby_wrapper_chars(raw);
    let mut out = String::with_capacity(stripped.len());
    for ch in stripped.chars() {
        if ch.is_whitespace()
            || matches!(
                ch,
                '_' | '-' | '·' | ':' | '：' | '<' | '>' | '【' | '】' | '[' | ']' | '（' | '）' | '(' | ')' | '的'
            )
        {
            continue;
        }
        for lower in ch.to_lowercase() {
            out.push(lower);
        }
    }
    out
}

fn trim_ruby_fuzzy_suffix(s: &str) -> &str {
    s.trim_end_matches("分析")
        .trim_end_matches("状态")
        .trim_end_matches("任务")
}

fn ruby_token_fuzzy_matches(norm_a: &str, norm_b: &str) -> bool {
    if norm_a.chars().count() < 2 || norm_b.chars().count() < 2 {
        return false;
    }
    if norm_a == norm_b {
        return true;
    }
    if norm_a.contains(norm_b) || norm_b.contains(norm_a) {
        return true;
    }
    let a_core = trim_ruby_fuzzy_suffix(norm_a);
    let b_core = trim_ruby_fuzzy_suffix(norm_b);
    a_core.chars().count() >= 2
        && b_core.chars().count() >= 2
        && (a_core == b_core || a_core.contains(b_core) || b_core.contains(a_core))
}

fn ruby_task_match_tier(task: &TheaterPersonaAnalyzerTask, spec: &str) -> Option<u8> {
    let raw = spec.trim();
    let unwrapped = strip_ruby_wrapper_chars(raw);
    if unwrapped.is_empty() {
        return None;
    }

    // Tier 0: exact case-insensitive match on id / display_name / output_key / prompt_key
    for field in [
        task.id.as_str(),
        task.display_name.as_str(),
        task.output_key.as_str(),
        task.prompt_key.as_str(),
    ] {
        let f = strip_ruby_wrapper_chars(field);
        if !f.is_empty() && f.eq_ignore_ascii_case(unwrapped) {
            return Some(0);
        }
    }

    // Tier 1: normalized exact match on primary fields
    let norm_spec = normalize_ruby_lookup_token(unwrapped);
    if norm_spec.is_empty() {
        return None;
    }
    for field in [
        task.output_key.as_str(),
        task.display_name.as_str(),
        task.prompt_key.as_str(),
        task.id.as_str(),
    ] {
        let nf = normalize_ruby_lookup_token(field);
        if !nf.is_empty() && nf == norm_spec {
            return Some(1);
        }
    }

    // Tier 2: exact extra_keys match (only if single/non-generic or exact match)
    if task
        .extra_keys
        .iter()
        .any(|ek| strip_ruby_wrapper_chars(ek).eq_ignore_ascii_case(unwrapped))
    {
        return Some(2);
    }

    // Tier 3: fuzzy / surname-alias substring match (e.g. `顾海棠_改造状态` <-> `海棠_改造状态`)
    for field in [
        task.output_key.as_str(),
        task.display_name.as_str(),
        task.prompt_key.as_str(),
    ] {
        let nf = normalize_ruby_lookup_token(field);
        if ruby_token_fuzzy_matches(&norm_spec, &nf) {
            return Some(3);
        }
    }

    None
}

fn ruby_dossier_match_tier(
    entry: &TheaterPersonaDossierEntry,
    key: &str,
    linked_tasks: &[&TheaterPersonaAnalyzerTask],
) -> Option<u8> {
    let unwrapped = strip_ruby_wrapper_chars(key);
    if unwrapped.is_empty() {
        return None;
    }

    // Tier 0: exact match on dossier's output_key / title / task_id
    for field in [
        entry.output_key.as_str(),
        entry.title.as_str(),
        entry.task_id.as_str(),
    ] {
        let f = strip_ruby_wrapper_chars(field);
        if !f.is_empty() && f.eq_ignore_ascii_case(unwrapped) {
            return Some(0);
        }
    }

    // Tier 1: task-bridge match (e.g. query is promptKey `海棠的【身体改造状态分析】`,
    // dossier is stored under task `ruby_task_10` / outputKey `海棠_改造状态`)
    for task in linked_tasks {
        if let Some(t_tier) = ruby_task_match_tier(task, unwrapped) {
            let same_task = (!entry.task_id.is_empty()
                && entry.task_id.eq_ignore_ascii_case(&task.id))
                || (!entry.output_key.is_empty()
                    && !task.output_key.is_empty()
                    && entry.output_key.eq_ignore_ascii_case(&task.output_key));
            if same_task {
                return Some(if t_tier <= 1 { 1 } else { 2 });
            }
        }
    }

    // Tier 2: normalized exact match on dossier fields or exact extra_keys
    let norm_key = normalize_ruby_lookup_token(unwrapped);
    if norm_key.is_empty() {
        return None;
    }
    for field in [
        entry.output_key.as_str(),
        entry.title.as_str(),
        entry.task_id.as_str(),
    ] {
        let nf = normalize_ruby_lookup_token(field);
        if !nf.is_empty() && nf == norm_key {
            return Some(2);
        }
    }
    if entry
        .extra_keys
        .iter()
        .any(|ek| strip_ruby_wrapper_chars(ek).eq_ignore_ascii_case(unwrapped))
    {
        return Some(2);
    }

    // Tier 3: fuzzy / surname-alias match (e.g. `顾海棠_改造状态` <-> `海棠_改造状态`)
    for field in [entry.output_key.as_str(), entry.title.as_str()] {
        let nf = normalize_ruby_lookup_token(field);
        if ruby_token_fuzzy_matches(&norm_key, &nf) {
            return Some(3);
        }
    }

    None
}

/// Walk the active story branch from `node_id` (or `session.active_leaf_id`) to root and
/// return the latest non-empty RUBY dossier `(matched_key, content)` matching `key`.
pub(crate) fn find_ruby_dossier_on_branch(
    session: &TheaterSession,
    card: Option<&CharacterCard>,
    node_id: Option<&str>,
    key: &str,
) -> Option<(String, String)> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut linked_tasks: Vec<&TheaterPersonaAnalyzerTask> = Vec::new();
    if let Some(ref cfg) = session.persona_analyzer_config {
        linked_tasks.extend(cfg.tasks.iter());
    }
    if let Some(c) = card {
        if let Some(ref cfg) = c.ruby_analyzer_config {
            linked_tasks.extend(cfg.tasks.iter());
        }
    }

    let target_leaf = node_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(session.active_leaf_id.as_deref());
    let path_nodes = session.path_node_refs(target_leaf);

    // Search snapshots from target node back to root so the most recent matching dossier wins.
    let mut best: Option<(u8, u64, String, String)> = None;
    let inspect_entries =
        |entries: &[TheaterPersonaDossierEntry], best: &mut Option<(u8, u64, String, String)>| {
            for entry in entries {
                if entry.content.trim().is_empty() {
                    continue;
                }
                if let Some(tier) = ruby_dossier_match_tier(entry, trimmed, &linked_tasks) {
                    let matched_key = if !entry.output_key.trim().is_empty() {
                        entry.output_key.trim().to_string()
                    } else if !entry.title.trim().is_empty() {
                        entry.title.trim().to_string()
                    } else {
                        entry.task_id.clone()
                    };
                    let replace = match best {
                        None => true,
                        Some((best_tier, best_ts, _, _)) => {
                            tier < *best_tier || (tier == *best_tier && entry.updated_at > *best_ts)
                        }
                    };
                    if replace {
                        *best = Some((tier, entry.updated_at, matched_key, entry.content.clone()));
                    }
                }
            }
        };

    let mut visited_snapshot = false;
    for node in path_nodes.iter().rev() {
        if let Some(state) = session.branch_persona_dossiers.get(&node.id) {
            visited_snapshot = true;
            inspect_entries(&state.entries, &mut best);
            if best.as_ref().is_some_and(|(tier, _, _, _)| *tier <= 1) {
                break;
            }
        }
    }
    if !visited_snapshot {
        let resolved = session.resolve_branch_persona_state(target_leaf);
        inspect_entries(&resolved.entries, &mut best);
    }

    best.map(|(_, _, k, content)| (k, content))
}

/// Resolve a single RUBY analysis task from `session.persona_analyzer_config`,
/// `card.ruby_analyzer_config` (even when `session` uses `living_mind_four`), or as a last
/// resort from a matching `card.lorebook` prompt entry.
pub(crate) fn resolve_single_ruby_task_for_card(
    session: &TheaterSession,
    card: &CharacterCard,
    task_spec: &str,
) -> Option<(TheaterPersonaAnalyzerConfig, TheaterPersonaAnalyzerTask)> {
    let spec = task_spec.trim();
    if spec.is_empty() {
        return None;
    }

    let session_provider_override = session
        .persona_analyzer_config
        .as_ref()
        .and_then(|c| c.provider_override.clone());
    let session_model_override = session
        .persona_analyzer_config
        .as_ref()
        .and_then(|c| c.model_override.clone());

    let normalize_cfg_for_ruby = |mut cfg: TheaterPersonaAnalyzerConfig| {
        cfg.template_id = Some("ruby".into());
        if cfg.provider_override.is_none() {
            cfg.provider_override = session_provider_override.clone();
        }
        if cfg.model_override.is_none() {
            cfg.model_override = session_model_override.clone();
        }
        cfg
    };

    // Collect candidates from (1) session config (excluding built-in living_mind_four joint task)
    // and (2) card's native RUBY analyzer config.
    let mut best: Option<(u8, TheaterPersonaAnalyzerConfig, TheaterPersonaAnalyzerTask)> = None;

    if let Some(ref sess_cfg) = session.persona_analyzer_config {
        let is_four = is_living_mind_four_template(sess_cfg.template_id.as_deref());
        for task in &sess_cfg.tasks {
            if is_four && task.id == "living_mind_four_joint" {
                continue;
            }
            if let Some(tier) = ruby_task_match_tier(task, spec) {
                if best.as_ref().is_none_or(|(bt, _, _)| tier < *bt) {
                    best = Some((tier, normalize_cfg_for_ruby(sess_cfg.clone()), task.clone()));
                }
            }
        }
    }

    if let Some(ref card_cfg) = card.ruby_analyzer_config {
        for task in &card_cfg.tasks {
            if let Some(tier) = ruby_task_match_tier(task, spec) {
                if best.as_ref().is_none_or(|(bt, _, _)| tier < *bt) {
                    best = Some((tier, normalize_cfg_for_ruby(card_cfg.clone()), task.clone()));
                }
            }
        }
    }

    if let Some((_, cfg, task)) = best {
        return Some((cfg, task));
    }

    // Fallback: match a card lorebook entry directly by name or trigger key when the card does
    // not embed `ruby_analyzer_config` JSON.
    let unwrapped = strip_ruby_wrapper_chars(spec);
    let norm_spec = normalize_ruby_lookup_token(unwrapped);
    let matched_lore = card.lorebook.iter().find(|e| {
        !e.content.trim().is_empty()
            && (strip_ruby_wrapper_chars(&e.name).eq_ignore_ascii_case(unwrapped)
                || e.keys
                    .iter()
                    .any(|k| strip_ruby_wrapper_chars(k).eq_ignore_ascii_case(unwrapped))
                || (!norm_spec.is_empty()
                    && (normalize_ruby_lookup_token(&e.name) == norm_spec
                        || e.keys
                            .iter()
                            .any(|k| normalize_ruby_lookup_token(k) == norm_spec))))
    })?;

    let prompt_key = matched_lore
        .keys
        .iter()
        .find(|k| !k.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| matched_lore.name.clone());
    let output_key = unwrapped.to_string();
    let task = TheaterPersonaAnalyzerTask {
        id: format!("ruby_lore_{}", matched_lore.id),
        enabled: true,
        display_name: output_key.clone(),
        cycle_positions: vec![1],
        prompt_key,
        prompt_template: matched_lore.content.clone(),
        output_key,
        extra_keys: matched_lore.keys.clone(),
        output_var_name: String::new(),
        output_constant: false,
        position: 1,
        depth: 4,
        order: 120,
        manual_only: true,
        read_chat_vars: true,
        read_tag_mode: String::new(),
        read_tags: Vec::new(),
    };
    let mut cfg = default_universal_persona_analyzer_config();
    cfg.tasks = vec![task.clone()];
    Some((normalize_cfg_for_ruby(cfg), task))
}

#[cfg(test)]
mod proxy_guard_tests {
    use super::detect_proxy_empty_or_html_error;

    #[test]
    fn rejects_xiaoyi_relay_empty_response_html_card() {
        let poisoned = "<!-- 响应内容为空,本条免费——小忆API交流群：1107821347 -->\n<div><style>.xy6{position:relative}</style><div class=\"xy6\">空响应</div></div>";
        assert!(detect_proxy_empty_or_html_error(poisoned).is_some());
    }

    #[test]
    fn rejects_raw_html_style_error_page() {
        let page = "<div>\n<style>.err{color:red}</style>\n<p>Error</p></div>";
        assert!(detect_proxy_empty_or_html_error(page).is_some());
    }

    #[test]
    fn allows_normal_structured_persona_dossier() {
        let normal = "【当前心境】她表面克制礼貌，实则对你的来意仍存戒心。\n【关系动向】愿意暂时合作，但尚未交付底牌。";
        assert!(detect_proxy_empty_or_html_error(normal).is_none());
    }

    #[test]
    fn persona_analyzer_injects_bounded_commitments_and_guards_stale_node_fingerprint() {
        use super::*;

        let tmp = std::env::temp_dir().join(format!(
            "elaina_p3b_persona_guard_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let mgr = TheaterManager::new(&tmp);
        let sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, None, None)
            .expect("create session");
        let root_id = sess.active_leaf_id.clone().unwrap();

        // Build root -> n1 -> n2 and seed newer dossier on n2.
        let n1_fp = {
            let mut catalog = mgr.lock_catalog();
            let target = catalog.sessions.get_mut(&sess.id).unwrap();
            target.ensure_story_tree();
            let tmpl = target.story_nodes[0].clone();
            let mut n1 = tmpl.clone();
            n1.id = "n1".into();
            n1.parent_id = Some(root_id.clone());
            n1.stage_turn.id = "n1".into();
            let mut n2 = tmpl;
            n2.id = "n2".into();
            n2.parent_id = Some("n1".into());
            n2.stage_turn.id = "n2".into();
            target.story_nodes.push(n1);
            target.story_nodes.push(n2);
            target.active_leaf_id = Some("n2".into());

            let newer_entry = TheaterPersonaDossierEntry {
                id: "dossier_n2".into(),
                task_id: "mind_epistemic".into(),
                output_key: "认知账本".into(),
                title: "认知账本".into(),
                content: "第18幕最新澄清结果：无误判。".into(),
                extra_keys: Vec::new(),
                group: "active".into(),
                enabled: true,
                constant: true,
                depth_override: None,
                order: 78,
                updated_at: 200,
                source_node_id: Some("n2".into()),
                source_floor: None,
                sanitized_hits: 0,
                ontology_mind: None,
            };
            let mut n2_state = TheaterBranchPersonaState::default();
            n2_state.entries.push(newer_entry);
            n2_state
                .task_bookmarks
                .insert("mind_epistemic".into(), "n2".into());
            target.set_branch_persona_state("n2", n2_state);
            super::super::universal_state::story_node_content_fingerprint(target, "n1").unwrap()
        };

        // 1. Mismatched fingerprint -> completely rejected.
        let stale_entry = TheaterPersonaDossierEntry {
            id: "dossier_n1".into(),
            task_id: "mind_epistemic".into(),
            output_key: "认知账本".into(),
            title: "认知账本".into(),
            content: "第15幕旧误判：携表潜逃。".into(),
            extra_keys: Vec::new(),
            group: "active".into(),
            enabled: true,
            constant: true,
            depth_override: None,
            order: 78,
            updated_at: 100,
            source_node_id: Some("n1".into()),
            source_floor: None,
            sanitized_hits: 0,
            ontology_mind: None,
        };
        let after_bad_fp = mgr
            .persist_persona_deltas_guarded(
                &sess.id,
                "n1",
                Some(n1_fp ^ 0xdead_beef),
                &[stale_entry.clone()],
                &[],
                &[("mind_epistemic".into(), "n1".into())],
                Some(100),
                None,
            )
            .unwrap();
        assert!(after_bad_fp
            .resolve_branch_persona_state(Some("n1"))
            .entries
            .is_empty());

        // 2. Matching fingerprint for n1 persists on n1, but NEVER overwrites newer n2 descendant!
        let after_good_fp = mgr
            .persist_persona_deltas_guarded(
                &sess.id,
                "n1",
                Some(n1_fp),
                &[stale_entry],
                &[],
                &[("mind_epistemic".into(), "n1".into())],
                Some(100),
                None,
            )
            .unwrap();
        assert_eq!(
            after_good_fp.resolve_branch_persona_state(Some("n1")).entries[0].content,
            "第15幕旧误判：携表潜逃。"
        );
        assert_eq!(
            after_good_fp.resolve_branch_persona_state(Some("n2")).entries[0].content,
            "第18幕最新澄清结果：无误判。"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn clean_turn_for_persona_analysis_strips_dsml_tool_and_summary_nya_tags() {
        use super::*;

        let raw = concat!(
            "<think_nya>内部推理</think_nya>\n",
            "<｜DSML｜function_calls><｜DSML｜invoke name=\"search\">foo</｜DSML｜invoke></｜DSML｜function_calls>\n",
            "<tool_call>{\"name\":\"roll\"}</tool_call>\n",
            "<game>她推开雨夜的木门，轻轻放下怀表。</game>\n",
            "<summary_nya>本轮总结喵</summary_nya>\n",
            "<after_nya>额外附注喵</after_nya>"
        );
        let fp = TheaterPersonaFormatProtection::default();
        let mut task = default_universal_persona_analyzer_config()
            .tasks
            .into_iter()
            .next()
            .unwrap();
        task.read_tag_mode = "include".into();
        task.read_tags = vec!["game".into()];

        let cleaned = clean_turn_for_persona_analysis(raw, &task, &fp);
        assert_eq!(cleaned, "她推开雨夜的木门，轻轻放下怀表。");
        assert!(!cleaned.contains("DSML"));
        assert!(!cleaned.contains("tool_call"));
        assert!(!cleaned.contains("本轮总结喵"));
        assert!(!cleaned.contains("额外附注喵"));
    }

    #[test]
    fn persona_analyzer_prompts_enforce_npc_only_targeting_and_exclude_user() {
        use super::*;

        let mut card = CharacterCard::default();
        card.name = "江知予".into();
        card.description = "江知予是表面克制冷淡的前任。".into();
        let mut persona = default_user_persona();
        persona.name = "龙傲天".into();

        // Even a legacy saved session carrying an older template without explicit user ban
        // must still receive runtime NPC-only discipline and role identity distinction.
        let mut lite_cfg = living_mind_lite_persona_analyzer_config();
        let mut legacy_task = lite_cfg.tasks[0].clone();
        legacy_task.prompt_template = "请为当前在场角色更新笔记。".into();
        lite_cfg.tasks = vec![legacy_task.clone()];

        let single_msgs = build_persona_analyzer_messages(
            &lite_cfg,
            &legacy_task,
            &card,
            &persona,
            &[],
            &TheaterBranchPersonaState::default(),
            None,
            "",
            "[江知予设定]\n表面克制疏离，实则有强控制欲。",
            "【编年史前情】\n- [第1~10幕] 双方分手后保持疏离。",
            &["[第15幕] 江知予隔窗问了一句后升窗驶离，龙傲天独自吃完烤串。".into()],
        );
        let single_sys = single_msgs[0]["content"].as_str().unwrap_or("");
        let single_user = single_msgs[1]["content"].as_str().unwrap_or("");
        assert!(single_sys.contains("【分析对象铁律】"));
        assert!(single_sys.contains("严禁将真人玩家「龙傲天」作为侧写对象"));
        assert!(single_sys.contains("核心角色「江知予」"));
        assert!(single_sys.contains("即使「江知予」本幕刚刚暂离现场"));
        assert!(single_sys.contains("直接丢弃该错误内容"));
        assert!(single_user.contains("### 角色身份区分（必读）"));
        assert!(single_user.contains("主要非玩家角色（NPC）：江知予"));
        assert!(single_user.contains("玩家角色（由真人操控，严禁作为侧写对象）：龙傲天"));
        assert!(single_user.contains("角色与世界书设定"));
        assert!(single_user.contains("客观前情与记忆台账"));

        // Combined deep mode must also inject the same NPC-only guard and role header.
        let deep_cfg = living_mind_deep_persona_analyzer_config();
        let deep_msgs = build_combined_deep_analyzer_messages(
            &deep_cfg,
            &deep_cfg.tasks,
            &card,
            &persona,
            &[],
            &TheaterBranchPersonaState::default(),
            None,
            "",
            "[江知予设定]\n表面克制疏离。",
            "【当前分支记忆表】\n- 江知予 | 前任",
            &["[第15幕] 江知予升窗驶离。".into()],
        );
        let deep_sys = deep_msgs[0]["content"].as_str().unwrap_or("");
        let deep_user = deep_msgs[1]["content"].as_str().unwrap_or("");
        assert!(deep_sys.contains("【分析对象铁律】"));
        assert!(deep_sys.contains("严禁将真人玩家「龙傲天」作为侧写对象"));
        assert!(deep_sys.contains("核心角色「江知予」"));
        assert!(deep_user.contains("主要非玩家角色（NPC）：江知予"));
        assert!(deep_user.contains("玩家角色（由真人操控，严禁作为侧写对象）：龙傲天"));
        assert!(deep_user.contains("角色与世界书设定"));
        assert!(deep_user.contains("客观前情与记忆台账"));

        // Unified Ontology analyzer includes worldbook + memory + stable core_being carry-over.
        let mut prev_state = TheaterBranchPersonaState::default();
        prev_state.entries.push(TheaterPersonaDossierEntry {
            id: "dos_jzy".into(),
            task_id: "ontology_npc::江知予".into(),
            output_key: "江知予".into(),
            title: "江知予".into(),
            content: String::new(),
            extra_keys: Vec::new(),
            group: "active".into(),
            enabled: true,
            constant: true,
            depth_override: None,
            order: 78,
            updated_at: 10,
            source_node_id: None,
            source_floor: None,
            sanitized_hits: 0,
            ontology_mind: Some(TheaterOntologyMind {
                character_name: "江知予".into(),
                presence: "offstage".into(),
                core_being: "以体面外壳掩盖旧情执念与控制欲。".into(),
                situational_lens: "已知对方冷淡回应。".into(),
                being_for_others: "维持漫不经心的偶遇姿态。".into(),
                becoming: "回程途中反复琢磨。".into(),
            }),
        });
        let onto_msgs = build_ontology_analyzer_messages(
            &deep_cfg,
            true,
            &card,
            &persona,
            &prev_state,
            None,
            "",
            "[江知予原声语料]\n外冷内执。",
            "【编年史前情】\n- 第1~14幕：冷战拉扯。",
            &["[第15幕] 江知予升窗驶离。".into()],
        );
        let onto_sys = onto_msgs[0]["content"].as_str().unwrap_or("");
        let onto_user = onto_msgs[1]["content"].as_str().unwrap_or("");
        assert!(onto_sys.contains("是论（存在论）四维意识建档"));
        assert!(onto_sys.contains("===NPC:角色名==="));
        assert!(onto_user.contains("[江知予原声语料]"));
        assert!(onto_user.contains("既有角色「是论」意识档案"));
        assert!(onto_user.contains("以体面外壳掩盖旧情执念与控制欲"));
    }

    #[test]
    fn collect_incremental_branch_turns_keeps_newest_turns_when_char_budget_overflows() {
        use super::*;

        let task = living_mind_lite_persona_analyzer_config()
            .tasks
            .into_iter()
            .next()
            .unwrap();
        let fp = TheaterPersonaFormatProtection::default();

        // Build 8 turns of ~3,500 chars each (~28,000 chars > 14,000 cap).
        let mut nodes = Vec::new();
        for i in 1..=8 {
            let filler = "甲".repeat(3400);
            let turn = TheaterTurn {
                id: format!("n{i}"),
                role: "assistant".into(),
                user_input: Some(format!("玩家第{i}幕输入")),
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
                raw_output: Some(format!("TURN_MARKER_{i}_{filler}")),
                extra: serde_json::Map::new(),
                created_at: String::new(),
            };
            nodes.push(TheaterStoryNode {
                id: format!("n{i}"),
                parent_id: (i > 1).then(|| format!("n{}", i - 1)),
                user_input: Some(format!("玩家第{i}幕输入")),
                user_attachments: Vec::new(),
                stage_turn: turn,
                stat_data: None,
                memory_tables: None,
                variables: None,
                lorebook_state: None,
                chat_metadata: None,
                extra: serde_json::Map::new(),
                content_revision: 0,
                created_at: String::new(),
            });
        }

        let excerpts = collect_incremental_branch_turns(
            &nodes,
            None,
            &task,
            &fp,
            "江知予",
            "龙傲天",
        );
        let joined = excerpts.join("\n");
        assert!(
            joined.contains("TURN_MARKER_8_"),
            "newest turn 8 MUST be preserved when overflowing MAX_INCREMENTAL_CHARS"
        );
        assert!(
            joined.contains("TURN_MARKER_7_"),
            "turn 7 MUST be preserved"
        );
        assert!(
            !joined.contains("TURN_MARKER_1_"),
            "oldest turn 1 should be evicted first, not the newest turns"
        );
    }

    #[test]
    fn build_character_lore_context_grounds_zero_description_cards_and_filters_meta_noise() {
        use super::*;

        let mut card = CharacterCard::default();
        card.name = "江知予".into();
        card.description = String::new();
        card.lorebook = vec![
            serde_json::from_value(json!({
                "id": "lb_noise",
                "name": "输出格式与MVU状态栏规则",
                "keys": [],
                "secondaryKeys": [],
                "content": "<UpdateVariable>_.set('a',1)</UpdateVariable>",
                "enabled": true,
                "constant": true
            }))
            .expect("noise lore entry"),
            serde_json::from_value(json!({
                "id": "lb_bio",
                "name": "江知予原声语料",
                "keys": ["江知予"],
                "secondaryKeys": [],
                "content": "外表疏离克制的体面精英，私下有极强的掌控欲与旧情执念。",
                "enabled": true,
                "constant": true
            }))
            .expect("bio lore entry"),
        ];

        let lore = build_character_lore_context(
            &card,
            &[],
            &["第15幕：江知予路过烧烤摊".into()],
            4200,
        );
        assert!(lore.contains("[江知予原声语料]"));
        assert!(lore.contains("掌控欲与旧情执念"));
        assert!(
            !lore.contains("UpdateVariable"),
            "meta/variable rules must be filtered out of character lore context"
        );
    }

    fn make_test_lore_entry(
        id: &str,
        name: &str,
        keys: &[&str],
        content: &str,
        constant: bool,
    ) -> super::LorebookEntry {
        serde_json::from_value(super::json!({
            "id": id,
            "name": name,
            "keys": keys,
            "secondaryKeys": [],
            "content": content,
            "enabled": true,
            "constant": constant
        }))
        .expect("valid test lorebook entry")
    }

    #[test]
    fn t01_sectioned_lore_grounding_preserves_late_traits_and_red_lines() {
        use super::*;

        let filler_a = "背景铺垫与街景装潢描写，记录着雾港码头每日潮汐、石板街灯与老钟楼报时的日常细节。".repeat(38);
        assert!(filler_a.chars().count() > 1500);
        let filler_b = "日常衣着穿搭与起居作息记录，包括晨茶温度、书架排列、窗帘材质与庭院花木修剪周期。".repeat(42);
        assert!(filler_b.chars().count() > 1600);

        let make_profile = |name: &str, trait_marker: &str, red_line_marker: &str, cond_marker: &str| {
            let body = format!(
                "{name}，雾港档案馆关联人物。\n\n{filler_a}\n\n【性格特质】\n{trait_marker}\n\n{filler_b}\n\n【底线与触发条件】\n底线：{red_line_marker}\n触发条件：{cond_marker}"
            );
            assert!(
                body.find("【性格特质】")
                    .map(|b| body[..b].chars().count())
                    .unwrap_or(0)
                    > 1500
            );
            assert!(
                body.find("【底线与触发条件】")
                    .map(|b| body[..b].chars().count())
                    .unwrap_or(0)
                    > 3100
            );
            make_test_lore_entry(
                &format!("actor_{name}"),
                &format!("角色档案·{name}"),
                &[name],
                &body,
                true,
            )
        };

        let world_filler = "港口商会编年与街区建筑群落考据，记载百年石堤修筑与潮汐灯塔燃料配给。".repeat(42);
        assert!(world_filler.chars().count() > 1300);

        let mut card = CharacterCard::default();
        card.name = "雾港群像世界".into();
        card.lorebook = vec![
            make_test_lore_entry(
                "w1",
                "共同规则与核心前提",
                &[],
                &format!(
                    "核心规则：所有角色严格受限于各自亲历信息，不得跨房间知晓密谈内容。\n\n{world_filler}"
                ),
                true,
            ),
            make_test_lore_entry(
                "w2",
                "世界观·地理与港区",
                &[],
                &format!("{world_filler}\n\n场域约束：夜雾封港期间仅凭通行令出入码头。"),
                true,
            ),
            make_test_lore_entry(
                "w3",
                "世界观·制度与商会",
                &[],
                &format!("{world_filler}\n\n制度规则：账簿移交须经双印核验。"),
                true,
            ),
            make_test_lore_entry(
                "w4",
                "世界观·历法与资源",
                &[],
                &format!("{world_filler}\n\n资源限制：煤气灯油配额每旬核销一次。"),
                true,
            ),
            make_profile(
                "林晚",
                "外冷内执、记仇却守约，越在意越用礼貌筑墙。",
                "绝不容许旁人未经允许翻动母亲遗留的蓝釉匣。",
                "一旦确认对方隐瞒信物下落，将立刻终止合作。",
            ),
            make_profile(
                "沈清",
                "善用调侃掩盖审视，对权力失衡极度敏锐。",
                "绝对不会替背叛盟友者作伪证。",
                "若账册缺页被公开，她会主动切断暗线。",
            ),
            make_profile(
                "苏棠",
                "看似随和迟钝，实则对承诺细节过目不忘。",
                "不得触碰她妹妹的住院病历。",
                "当夜班值守被打断时，她会改为暗中跟踪。",
            ),
            make_profile(
                "许栀",
                "克制克己的秩序维护者，唯独对旧友留有特例。",
                "严禁在议会厅外泄露封存档案编号。",
                "除非出示铜章信物，否则不会开启地下室。",
            ),
        ];

        // 1. Single-actor targeting: preserves shared rules + 林晚's late traits, red lines, and conditions.
        let single_lore = build_character_lore_context(
            &card,
            &[],
            &["第5幕：林晚独自坐在档案室窗边翻阅旧账。".into()],
            4200,
        );
        assert!(
            single_lore.chars().count() <= 4200,
            "single-actor lore exceeded 4200 chars: {}",
            single_lore.chars().count()
        );
        assert!(
            single_lore.contains("不得跨房间知晓密谈内容"),
            "shared author rules must be preserved"
        );
        assert!(
            single_lore.contains("外冷内执、记仇却守约"),
            "late traits past char 1500 must be preserved for targeted actor"
        );
        assert!(
            single_lore.contains("绝不容许旁人未经允许翻动母亲遗留的蓝釉匣"),
            "late red lines past char 3100 must be preserved for targeted actor"
        );
        assert!(
            single_lore.contains("一旦确认对方隐瞒信物下落，将立刻终止合作"),
            "trigger conditions must remain intact"
        );
        assert!(
            !single_lore.contains("角色档案·沈清"),
            "unmentioned off-target actor should not dilute single-actor targeting"
        );

        // 2. 4-actor scene: allocates fairly across all 4 active profiles without starving any of them.
        let four_lore = build_character_lore_context(
            &card,
            &[],
            &["第6幕：林晚、沈清、苏棠与许栀四人同在雾港议事厅对质。".into()],
            4200,
        );
        assert!(
            four_lore.chars().count() <= 4200,
            "4-actor lore exceeded 4200 chars: {}",
            four_lore.chars().count()
        );
        assert!(four_lore.contains("不得跨房间知晓密谈内容"));
        for (actor, red_line) in [
            ("林晚", "蓝釉匣"),
            ("沈清", "作伪证"),
            ("苏棠", "住院病历"),
            ("许栀", "铜章信物"),
        ] {
            assert!(
                four_lore.contains(actor),
                "4-actor scene must include actor {actor}"
            );
            assert!(
                four_lore.contains(red_line),
                "4-actor scene must preserve late red line/condition '{red_line}' for {actor}"
            );
        }

        // 3. Expanded default budget (`DEFAULT_PERSONA_ANALYZER_LORE_BUDGET_CHARS` = 9_600):
        //    scales all 4 buckets proportionally beyond 4,200 while strictly bounding <= 9,600.
        assert_eq!(DEFAULT_PERSONA_ANALYZER_LORE_BUDGET_CHARS, 9_600);
        let expanded_four_lore = build_character_lore_context(
            &card,
            &[],
            &["第6幕：林晚、沈清、苏棠与许栀四人同在雾港议事厅对质。".into()],
            DEFAULT_PERSONA_ANALYZER_LORE_BUDGET_CHARS,
        );
        let expanded_len = expanded_four_lore.chars().count();
        assert!(
            expanded_len > 4_200 && expanded_len <= DEFAULT_PERSONA_ANALYZER_LORE_BUDGET_CHARS,
            "expanded 4-actor lore ({expanded_len} chars) should scale proportionally > 4,200 and stay <= {}",
            DEFAULT_PERSONA_ANALYZER_LORE_BUDGET_CHARS
        );
        assert!(expanded_four_lore.contains("不得跨房间知晓密谈内容"));
        for (actor, trait_snip, red_line) in [
            ("林晚", "外冷内执、记仇却守约", "蓝釉匣"),
            ("沈清", "善用调侃掩盖审视", "作伪证"),
            ("苏棠", "看似随和迟钝", "住院病历"),
            ("许栀", "克制克己的秩序维护者", "铜章信物"),
        ] {
            assert!(
                expanded_four_lore.contains(actor)
                    && expanded_four_lore.contains(trait_snip)
                    && expanded_four_lore.contains(red_line),
                "expanded 9,600 budget must preserve actor {actor}'s traits & red lines"
            );
        }
    }

    #[test]
    fn t02_lore_grounding_excludes_unmatched_conditional_routes_and_player() {
        use super::*;

        let mut opening_a = make_test_lore_entry(
            "route_a",
            "林晚（开局A）",
            &["林晚"],
            "【性格】雨夜酒馆线中冷静寡言。\n【底线】绝不交出黄铜钥匙。",
            false,
        );
        opening_a.selective = true;
        opening_a.secondary_keys = vec!["雨夜酒馆".into()];
        opening_a.selective_logic = LorebookSelectiveLogic::AndAny;

        let mut opening_b = make_test_lore_entry(
            "route_b",
            "林晚（开局B）",
            &["林晚"],
            "【性格】白昼议会线中锋芒毕露。\n【底线】绝不签署停火密约。",
            false,
        );
        opening_b.selective = true;
        opening_b.secondary_keys = vec!["白昼议会".into()];
        opening_b.selective_logic = LorebookSelectiveLogic::AndAny;

        let hidden_secret_route = make_test_lore_entry(
            "hidden_route",
            "隐藏结局·血月觉醒",
            &["血月祭坛"],
            "【底线】开启黑化屠城支线。",
            false,
        );

        let player_bio = make_test_lore_entry(
            "player_bio",
            "旅人档案",
            &["旅人"],
            "玩家背景：外来调查员，携带相机与笔记本。",
            true,
        );
        let generic_player_bio = make_test_lore_entry(
            "player_bio_2",
            "玩家设定",
            &["{{user}}"],
            "玩家隐藏身份：前任检察官。",
            true,
        );

        let mut card = CharacterCard::default();
        card.name = "双开局悬疑剧场".into();
        card.lorebook = vec![
            opening_a.clone(),
            opening_b,
            hidden_secret_route,
            player_bio,
            generic_player_bio,
        ];

        let opts = LoreGroundingOptions {
            player_names: &["旅人"],
            target_npc_names: &[],
            activated_entries: None,
            activated_entry_names: None,
        };
        let lore = build_character_lore_context_with_provenance(
            &card,
            &[],
            &["第1幕：雨夜酒馆里，林晚坐在吧台角落看向旅人。".into()],
            4200,
            Some(&opts),
        );

        assert!(lore.contains("绝不交出黄铜钥匙"), "active Opening A must be included");
        assert!(
            !lore.contains("停火密约") && !lore.contains("开局B"),
            "inactive Opening B conditional route must never leak"
        );
        assert!(
            !lore.contains("黑化屠城") && !lore.contains("血月觉醒"),
            "unmatched conditional hidden route must never leak"
        );
        assert!(
            !lore.contains("外来调查员") && !lore.contains("前任检察官"),
            "player profile entries must be excluded from NPC lore grounding"
        );

        // Verified activated provenance overrides raw conditional scan even if keys collide.
        let colliding_b = make_test_lore_entry(
            "route_b_plain",
            "林晚·未激活分支",
            &["林晚"],
            "【底线】未激活分支的秘密誓言。",
            false,
        );
        card.lorebook.push(colliding_b);
        let prov_entries = vec![opening_a];
        let prov_opts = LoreGroundingOptions {
            player_names: &["旅人"],
            target_npc_names: &[],
            activated_entries: Some(&prov_entries),
            activated_entry_names: None,
        };
        let prov_lore = build_character_lore_context_with_provenance(
            &card,
            &[],
            &["第1幕：林晚看向旅人。".into()],
            4200,
            Some(&prov_opts),
        );
        assert!(prov_lore.contains("绝不交出黄铜钥匙"));
        assert!(
            !prov_lore.contains("未激活分支的秘密誓言"),
            "unverified non-constant entry must not be activated when verified provenance is provided"
        );
    }

    #[test]
    fn t03_scoped_dossier_hits_block_offstage_constant_and_keep_present_and_omniscient() {
        use super::*;

        let tmp = std::env::temp_dir().join(format!(
            "elaina_a2_scoped_dossier_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let mgr = TheaterManager::new(&tmp);
        let mut session = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, None, None)
            .expect("create session");
        session.ensure_story_tree();
        let leaf = session.active_leaf_id.clone().unwrap();

        session.persona_analyzer_enabled = true;
        session.persona_analyzer_config = Some(living_mind_lite_persona_analyzer_config());

        let dossier_a = TheaterPersonaDossierEntry {
            id: "dos_char_a".into(),
            task_id: "ontology_npc::角色a".into(),
            output_key: "角色A".into(),
            title: "角色A".into(),
            content: "【本质之是】谨慎守信。\n【在世诠释】银怀表藏于书桌暗格。\n【向未来生成】稍后独自去书桌暗格取回银怀表。".into(),
            extra_keys: vec!["角色A".into()],
            group: "pinned".into(),
            enabled: true,
            constant: true,
            depth_override: None,
            order: 78,
            updated_at: 100,
            source_node_id: Some(leaf.clone()),
            source_floor: None,
            sanitized_hits: 0,
            ontology_mind: Some(TheaterOntologyMind {
                character_name: "角色A".into(),
                presence: "offstage".into(),
                core_being: "谨慎守信的密约同伴。".into(),
                situational_lens: "已知银怀表藏于书桌暗格。".into(),
                being_for_others: "表面保持平静。".into(),
                becoming: "计划稍后独自去书桌暗格取回银怀表。".into(),
            }),
        };

        // 1. Only offstage A exists; restricted scope has only B present -> 0 hits, ZERO discipline note!
        let mut state_only_a = TheaterBranchPersonaState::default();
        state_only_a.entries.push(dossier_a.clone());
        session.set_branch_persona_state(&leaf, state_only_a);

        let scope_only_b = TheaterSceneVisibilityScope {
            restricted: true,
            present_actor_keys: vec!["角色b".into()],
            present_actor_names: vec!["角色B".into()],
            presence_known: true,
        };
        let hits_zero = build_persona_dossier_lorebook_hits_scoped(
            &session,
            Some(&leaf),
            &["角色A刚刚离开了书房，我提起了角色A的名字。".into()],
            "我低头喝了口茶。",
            Some(&scope_only_b),
        );
        assert!(
            hits_zero.is_empty(),
            "offstage constant/pinned dossier A must be excluded and emit zero hits (no discipline note)"
        );

        // 2. Add present actor B + multi-actor combined dossier containing both A and B.
        let dossier_b = TheaterPersonaDossierEntry {
            id: "dos_char_b".into(),
            task_id: "ontology_npc::角色b".into(),
            output_key: "角色B".into(),
            title: "角色B".into(),
            content: "【本质之是】尽责的旅店夜班值守。".into(),
            extra_keys: vec!["角色B".into()],
            group: "active".into(),
            enabled: true,
            constant: true,
            depth_override: None,
            order: 79,
            updated_at: 100,
            source_node_id: Some(leaf.clone()),
            source_floor: None,
            sanitized_hits: 0,
            ontology_mind: Some(TheaterOntologyMind {
                character_name: "角色B".into(),
                presence: "present".into(),
                core_being: "尽责的旅店夜班值守。".into(),
                situational_lens: "只知今晚需要核对旅店门窗插销。".into(),
                being_for_others: "礼貌克制。".into(),
                becoming: "准备巡视一楼大厅。".into(),
            }),
        };
        let multi_actor_dossier = TheaterPersonaDossierEntry {
            id: "dos_multi".into(),
            task_id: "mind_epistemic".into(),
            output_key: "意识·认知账本".into(),
            title: "意识·认知账本".into(),
            content: "【角色A】\n- 已知：书桌暗格藏着银怀表\n\n【角色B】\n- 已知：今晚值守门窗插销".into(),
            extra_keys: Vec::new(),
            group: "active".into(),
            enabled: true,
            constant: true,
            depth_override: None,
            order: 80,
            updated_at: 100,
            source_node_id: Some(leaf.clone()),
            source_floor: None,
            sanitized_hits: 0,
            ontology_mind: None,
        };
        let mut state_ab = TheaterBranchPersonaState::default();
        state_ab.entries = vec![dossier_a, dossier_b, multi_actor_dossier];
        session.set_branch_persona_state(&leaf, state_ab);

        let hits_b_only = build_persona_dossier_lorebook_hits_scoped(
            &session,
            Some(&leaf),
            &["角色A离开了书房。".into()],
            "我低头喝了口茶。",
            Some(&scope_only_b),
        );
        let joined_b: String = hits_b_only
            .iter()
            .map(|h| h.hit.content.as_str())
            .collect::<Vec<_>>()
            .join("\n---\n");
        assert!(
            !joined_b.contains("书桌暗格") && !joined_b.contains("取回银怀表") && !joined_b.contains("角色A"),
            "restricted mode with only B present must strip A from both single and multi-actor dossiers: {joined_b}"
        );
        assert!(
            joined_b.contains("角色B") && joined_b.contains("门窗插销"),
            "present actor B cues must survive filtering"
        );
        assert!(
            joined_b.contains("[意识演出纪律]"),
            "discipline note should attach when >= 1 present dossier survives"
        );

        // 3. Restricted mode with unknown presence -> falls back to public cues only (empty).
        let scope_unknown = TheaterSceneVisibilityScope {
            restricted: true,
            present_actor_keys: Vec::new(),
            present_actor_names: Vec::new(),
            presence_known: false,
        };
        assert!(
            build_persona_dossier_lorebook_hits_scoped(
                &session,
                Some(&leaf),
                &[],
                "继续",
                Some(&scope_unknown),
            )
            .is_empty(),
            "unknown presence under restricted mode must exclude actor-private dossiers"
        );

        // 4. Positive control 1: A returns onstage under restricted mode -> A IS included!
        let scope_a_returned = TheaterSceneVisibilityScope {
            restricted: true,
            present_actor_keys: vec!["角色a".into(), "角色b".into()],
            present_actor_names: vec!["角色A".into(), "角色B".into()],
            presence_known: true,
        };
        let hits_a_returned = build_persona_dossier_lorebook_hits_scoped(
            &session,
            Some(&leaf),
            &[],
            "角色A推门回到书房。",
            Some(&scope_a_returned),
        );
        let joined_returned: String = hits_a_returned
            .iter()
            .map(|h| h.hit.content.as_str())
            .collect::<Vec<_>>()
            .join("\n---\n");
        assert!(
            joined_returned.contains("书桌暗格") && joined_returned.contains("取回银怀表"),
            "positive control: A returning onstage must restore A's dossier"
        );

        // 5. Positive control 2: Omniscient mode (restricted == false and scope == None) -> A IS included!
        let scope_omniscient = TheaterSceneVisibilityScope {
            restricted: false,
            present_actor_keys: vec!["角色b".into()],
            present_actor_names: vec!["角色B".into()],
            presence_known: true,
        };
        for omniscient in [Some(&scope_omniscient), None] {
            let hits_omni = build_persona_dossier_lorebook_hits_scoped(
                &session,
                Some(&leaf),
                &[],
                "继续",
                omniscient,
            );
            let joined_omni: String = hits_omni
                .iter()
                .map(|h| h.hit.content.as_str())
                .collect::<Vec<_>>()
                .join("\n---\n");
            assert!(
                joined_omni.contains("书桌暗格") && joined_omni.contains("角色B"),
                "positive control: omniscient mode must preserve all active dossiers"
            );
        }

        // 6. Disabled baseline -> always empty.
        session.persona_analyzer_enabled = false;
        assert!(build_persona_dossier_lorebook_hits_scoped(
            &session,
            Some(&leaf),
            &[],
            "继续",
            None,
        )
        .is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn living_mind_four_projection_bounds_depth_dedupes_legacy_and_omits_empty_discipline() {
        use super::*;
        use crate::domain::stage::{
            living_mind_four_persona_analyzer_config, TheaterMindAwarenessKind, TheaterMindAxis,
            TheaterMindDelta, TheaterMindDeltaOp, TheaterMindStabilityKind,
            THEATER_MIND_JOURNAL_SCHEMA_VERSION,
        };

        let tmp = std::env::temp_dir().join(format!(
            "elaina_bc_four_proj_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let mgr = TheaterManager::new(&tmp);
        let mut session = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, None, None)
            .expect("create session");
        session.ensure_story_tree();
        let leaf = session.active_leaf_id.clone().unwrap();

        let mut cfg = living_mind_four_persona_analyzer_config();
        cfg.kv_safe_depth = 3;
        session.persona_analyzer_enabled = true;
        session.persona_analyzer_config = Some(cfg);

        // Empty journal with no legacy dossiers -> zero hits and NO discipline note!
        session.mind_journal = Some(TheaterMindJournal::default());
        assert!(build_persona_dossier_lorebook_hits_scoped(
            &session,
            Some(&leaf),
            &[],
            "继续",
            None,
        )
        .is_empty());

        // Populate `mind_journal` for 林晚 AND a conflicting legacy dossier for 林晚.
        let mut journal = TheaterMindJournal {
            schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
            actors: vec![TheaterMindActorRef {
                actor_id: "actor_linwan".into(),
                author_entity_id: None,
                canonical_name: "林晚".into(),
                aliases: vec![],
                source: "card".into(),
                first_seen_node_id: Some(leaf.clone()),
            }],
            evidence: vec![TheaterMindEvidenceRef {
                id: "ev_1".into(),
                kind: "scene".into(),
                source_id: format!("node:{leaf}"),
                source_revision: "1".into(),
                node_id: Some(leaf.clone()),
                scope: "scene".into(),
                owner: "actor_linwan".into(),
                excerpt: "雨夜整理旧账簿。".into(),
                invalidated: false,
            }],
            ..Default::default()
        };
        let delta = TheaterMindDelta {
            id: "d1".into(),
            node_id: leaf.clone(),
            actor_id: "actor_linwan".into(),
            base_revision: 0,
            revision: 0,
            ops: vec![
                TheaterMindDeltaOp::RecordObservation {
                    claim_id: "c_field_1".into(),
                    axis: TheaterMindAxis::Field,
                    target_id: None,
                    conditions: None,
                    text: "新四元线索：核对账簿封蜡后再做决断".into(),
                    basis: "scene".into(),
                    evidence_ids: vec!["ev_1".into()],
                    stability: TheaterMindStabilityKind::Habitual,
                    resistance_factors: vec![],
                },
                TheaterMindDeltaOp::ProposeInterpretation {
                    interpretation_id: "int_hidden".into(),
                    hypothesis: "隐藏潜意识推测绝不应出现在正文提示词里".into(),
                    alternatives: vec!["职业习惯".into()],
                    support_evidence_ids: vec!["ev_1".into()],
                    counter_evidence_ids: vec![],
                    awareness: TheaterMindAwarenessKind::ImplicitHypothesis,
                    director_only: true,
                },
            ],
            request_id: "req_proj_1".into(),
            origin: "analyzer".into(),
            source_fingerprint: None,
            created_at: 100,
        };
        assert_eq!(
            validate_and_apply_analyzer_delta(&mut journal, &[leaf.clone()], &leaf, None, &[], delta),
            Ok(true)
        );
        session.mind_journal = Some(journal);

        // Seed duplicate legacy dossier for 林晚 -> MUST be suppressed!
        let mut legacy_state = TheaterBranchPersonaState::default();
        legacy_state.entries.push(TheaterPersonaDossierEntry {
            id: "legacy_linwan".into(),
            task_id: "ontology_npc::林晚".into(),
            output_key: "林晚".into(),
            title: "林晚".into(),
            content: "旧一代重复档案内容不应与四元投影并存".into(),
            extra_keys: vec![],
            group: "active".into(),
            enabled: true,
            constant: true,
            depth_override: None,
            order: 78,
            updated_at: 50,
            source_node_id: Some(leaf.clone()),
            source_floor: None,
            sanitized_hits: 0,
            ontology_mind: Some(TheaterOntologyMind {
                character_name: "林晚".into(),
                presence: "present".into(),
                core_being: "旧一代重复档案内容不应与四元投影并存".into(),
                situational_lens: String::new(),
                being_for_others: String::new(),
                becoming: String::new(),
            }),
        });
        session.set_branch_persona_state(&leaf, legacy_state);

        let hits = build_persona_dossier_lorebook_hits_scoped(
            &session,
            Some(&leaf),
            &[],
            "继续",
            None,
        );
        assert_eq!(hits.len(), 1, "must emit exactly 1 cue hit without duplicating legacy dossier");
        assert_eq!(hits[0].hit.depth, 3, "must honor configured kv_safe_depth");
        assert!(hits[0].hit.content.contains("[意识演出纪律]"));
        assert!(hits[0].hit.content.contains("新四元线索：核对账簿封蜡后再做决断"));
        assert!(!hits[0].hit.content.contains("旧一代重复档案内容"));
        assert!(!hits[0].hit.content.contains("隐藏潜意识推测绝不应出现在正文提示词里"));
        assert!(hits[0].hit.name.starts_with("[意识系统]"));

        // Third-party preset mode (`include_narrative_directives = false`) keeps epistemic core
        // discipline while stripping player-agency, anti-menu, prose-style, and jargon clauses.
        let hits_external_four = build_persona_dossier_lorebook_hits_scoped_with_narrative_mode(
            &session,
            Some(&leaf),
            &[],
            "继续",
            None,
            false,
        );
        assert_eq!(hits_external_four.len(), 1);
        assert!(hits_external_four[0].hit.content.contains("[意识演出纪律]"));
        assert!(hits_external_four[0].hit.content.contains("严守角色知情盲区"));
        assert!(hits_external_four[0]
            .hit
            .content
            .contains("绝不将分析推测直接写成角色内心独白"));
        assert!(!hits_external_four[0].hit.content.contains("替{{user}}决定"));
        assert!(!hits_external_four[0].hit.content.contains("选项菜单"));
        assert!(!hits_external_four[0].hit.content.contains("请示收尾"));
        assert!(!hits_external_four[0].hit.content.contains("起手式"));
        assert!(!hits_external_four[0].hit.content.contains("哲学术语"));

        // Built-in preset mode (`include_narrative_directives = true`) retains full narrative clauses.
        assert!(hits[0].hit.content.contains("绝不替{{user}}决定台词、动作或心理"));
        assert!(hits[0].hit.content.contains("严禁末尾用选项菜单式问句"));

        // Legacy/ontology dossier path (`living_mind_lite` & `living_mind_deep`) respects narrative mode too.
        for (tpl_cfg, core_marker) in [
            (living_mind_lite_persona_analyzer_config(), "严守知情盲区"),
            (
                living_mind_deep_persona_analyzer_config(),
                "潜台词与表里落差不直白说破",
            ),
        ] {
            session.persona_analyzer_config = Some(tpl_cfg);
            let ext_hits = build_persona_dossier_lorebook_hits_scoped_with_narrative_mode(
                &session,
                Some(&leaf),
                &[],
                "继续",
                None,
                false,
            );
            assert_eq!(ext_hits.len(), 1);
            assert_eq!(ext_hits[0].worldbook_name, "动态人设档案");
            assert!(ext_hits[0].hit.name.starts_with("[意识系统]"));
            assert!(ext_hits[0].hit.content.contains("[意识演出纪律]"));
            assert!(ext_hits[0].hit.content.contains(core_marker));
            assert!(!ext_hits[0].hit.content.contains("替{{user}}决定"));
            assert!(!ext_hits[0].hit.content.contains("选项菜单"));
            assert!(!ext_hits[0].hit.content.contains("起手式"));

            let builtin_hits = build_persona_dossier_lorebook_hits_scoped_with_narrative_mode(
                &session,
                Some(&leaf),
                &[],
                "继续",
                None,
                true,
            );
            assert!(builtin_hits[0].hit.content.contains("绝不替{{user}}决定"));
            assert!(builtin_hits[0].hit.content.contains("选项菜单"));
        }

        // Custom user discipline_note override is preserved even when include_narrative_directives = false.
        let mut custom_cfg = living_mind_lite_persona_analyzer_config();
        custom_cfg.discipline_note = Some("自定义规则：保留{{user}}主动权。".into());
        session.persona_analyzer_config = Some(custom_cfg);
        let custom_hits = build_persona_dossier_lorebook_hits_scoped_with_narrative_mode(
            &session,
            Some(&leaf),
            &[],
            "继续",
            None,
            false,
        );
        assert!(custom_hits[0]
            .hit
            .content
            .contains("自定义规则：保留{{user}}主动权。"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn phase51_zero_silent_drop_incremental_collector_advances_chronologically_and_reports_uncovered() {
        use super::{
            collect_incremental_branch_turns_with_budget, TheaterPersonaAnalyzerTask,
            TheaterPersonaFormatProtection, TheaterStoryNode, TheaterTurn,
        };
        let task = TheaterPersonaAnalyzerTask {
            id: "t1".into(),
            enabled: true,
            display_name: "测试".into(),
            cycle_positions: vec![4],
            prompt_key: String::new(),
            prompt_template: String::new(),
            output_key: "out".into(),
            extra_keys: Vec::new(),
            output_var_name: String::new(),
            output_constant: true,
            position: 4,
            depth: 2,
            order: 78,
            manual_only: false,
            read_chat_vars: false,
            read_tag_mode: String::new(),
            read_tags: Vec::new(),
        };
        let fp = TheaterPersonaFormatProtection::default();
        let make_node = |id: &str, body: &str| TheaterStoryNode {
            id: id.into(),
            parent_id: None,
            user_input: Some("推进".into()),
            user_attachments: Vec::new(),
            stage_turn: TheaterTurn {
                id: id.into(),
                role: "stage".into(),
                user_input: Some("推进".into()),
                user_attachments: Vec::new(),
                beats: vec![],
                suggested_actions: Vec::new(),
                background_path: None,
                cg_path: None,
                cg_prompt: None,
                inline_illustrations: Vec::new(),
                thinking_text: None,
                metrics: None,
                stat_data: None,
                raw_output: Some(body.into()),
                extra: serde_json::Map::new(),
                created_at: "2026-12-28T00:00:00Z".into(),
            },
            stat_data: None,
            memory_tables: None,
            variables: None,
            lorebook_state: None,
            chat_metadata: None,
            extra: serde_json::Map::new(),
            content_revision: 0,
            created_at: "2026-12-28T00:00:00Z".into(),
        };

        // 5 long turns (~700 tokens each) under a tight 1,500-token batch budget:
        // Batch 1 MUST start from turn 2 (oldest unanalyzed after bookmark n1), cover turns 2..=3,
        // stop at bookmark n3 (NOT skip to n5!), and report `uncovered_turns == 2`.
        let long_chunk = "酒庄账房核对借据与酿造节契约细节。".repeat(60);
        let nodes = vec![
            make_node("n1", &format!("第一幕：{long_chunk}")),
            make_node("n2", &format!("第二幕关键转折：{long_chunk}")),
            make_node("n3", &format!("第三幕关键证词：{long_chunk}")),
            make_node("n4", &format!("第四幕后续发展：{long_chunk}")),
            make_node("n5", &format!("第五幕最新局面：{long_chunk}")),
        ];

        let batch1 = collect_incremental_branch_turns_with_budget(
            &nodes,
            Some("n1"),
            &task,
            &fp,
            "塞拉菲娜",
            "少爷",
            1_500,
            false,
        );
        assert_eq!(batch1.total_pending_turns, 4);
        assert!(batch1.covered_new_turns >= 1 && batch1.covered_new_turns < 4);
        assert_eq!(
            batch1.uncovered_turns,
            batch1.total_pending_turns - batch1.covered_new_turns
        );
        assert!(batch1.estimated_tokens > 0);
        assert!(batch1.excerpts[0].contains("第二幕关键转折"));
        let next_bm = batch1
            .covered_last_node_id
            .as_deref()
            .expect("covered_last_node_id must be set");
        assert_ne!(next_bm, "n5", "must not skip uncovered turns");

        // Batch 2 resumes from `next_bm` with zero dropped turns and finishes cleanly!
        let batch2 = collect_incremental_branch_turns_with_budget(
            &nodes,
            Some(next_bm),
            &task,
            &fp,
            "塞拉菲娜",
            "少爷",
            32_768,
            false,
        );
        assert_eq!(batch2.uncovered_turns, 0);
        assert_eq!(batch2.covered_last_node_id.as_deref(), Some("n5"));
        assert!(batch2.excerpts.iter().any(|e| e.contains("第五幕最新局面")));
    }

    #[tokio::test]
    async fn invoke_persona_analyzer_llm_preserves_primary_and_fallback_provider_errors() {
        use crate::domain::stage::SamplingParams;
        use crate::infra::loader::config::{ProviderConfig, RuntimeConfig};
        use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
        use crate::interface::new_protocol_id;
        use crate::runtime::theater::{TheaterManager, BUILTIN_ELAINA_CARD_ID};
        use serde_json::json;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        async fn spawn_error_server(status_line: &'static str, body: &'static str, expected_hits: usize) -> String {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move {
                for _ in 0..expected_hits {
                    let Ok((mut stream, _)) = listener.accept().await else {
                        break;
                    };
                    let mut buf = [0u8; 4096];
                    let _ = stream.read(&mut buf).await;
                    let resp = format!(
                        "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                }
            });
            format!("http://{addr}/v1")
        }

        // Case 1: Primary fails (502) and no fallback configured -> includes [AIAPI/primary-model].
        let tmp_root = std::env::temp_dir().join(format!(
            "elaina_persona_err_ctx_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&tmp_root);
        let sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();

        let primary_url_only = spawn_error_server(
            "502 Bad Gateway",
            r#"{"error":{"message":"upstream relay gateway timeout"}}"#,
            2,
        )
        .await;
        let primary_client_only =
            OpenAiCompatClient::new(primary_url_only, "k1".into(), 10, 256, 0.2);
        let mut cfg_no_fb = RuntimeConfig::default();
        cfg_no_fb.providers.clear();
        let msgs = vec![json!({ "role": "user", "content": "analyze" })];

        let err_no_fb = TheaterManager::invoke_persona_analyzer_llm(
            &sess,
            &cfg_no_fb,
            &primary_client_only,
            "AIAPI",
            "primary-model",
            &msgs,
            &SamplingParams::default(),
        )
        .await
        .unwrap_err()
        .to_string();
        assert!(
            err_no_fb.contains("[AIAPI/primary-model]:"),
            "expected primary provider/model tag, got: {err_no_fb}"
        );
        assert!(
            err_no_fb.contains("502") || err_no_fb.contains("gateway timeout"),
            "expected primary error details, got: {err_no_fb}"
        );
        assert!(!err_no_fb.contains("fallback ["));

        // Case 2: Primary fails (502) AND fallback (DeepSeek) fails (402) -> preserves BOTH errors.
        let primary_url = spawn_error_server(
            "502 Bad Gateway",
            r#"{"error":{"message":"primary relay failed"}}"#,
            2,
        )
        .await;
        let fallback_url = spawn_error_server(
            "402 Payment Required",
            r#"{"error":{"message":"Insufficient Balance"}}"#,
            1,
        )
        .await;
        let primary_client = OpenAiCompatClient::new(primary_url, "k1".into(), 10, 256, 0.2);
        let mut cfg_with_fb = RuntimeConfig::default();
        cfg_with_fb.providers.clear();
        let fb_provider_cfg: ProviderConfig = serde_json::from_value(json!({
            "api_type": "openai_chat",
            "base_url": fallback_url,
            "api_key": "k2",
            "enabled_models": ["deepseek-chat"]
        }))
        .unwrap();
        cfg_with_fb.providers.insert("DeepSeek".into(), fb_provider_cfg);
        cfg_with_fb.reason_backup.provider = "DeepSeek".into();
        cfg_with_fb.reason_backup.model = "deepseek-chat".into();

        let err_both = TheaterManager::invoke_persona_analyzer_llm(
            &sess,
            &cfg_with_fb,
            &primary_client,
            "AIAPI",
            "primary-model",
            &msgs,
            &SamplingParams::default(),
        )
        .await
        .unwrap_err()
        .to_string();
        assert!(
            err_both.contains("[AIAPI/primary-model]:"),
            "expected primary provider/model tag, got: {err_both}"
        );
        assert!(
            err_both.contains("primary relay failed") || err_both.contains("502"),
            "expected primary failure details preserved, got: {err_both}"
        );
        assert!(
            err_both.contains("fallback [DeepSeek/deepseek-chat]:"),
            "expected fallback provider/model tag, got: {err_both}"
        );
        assert!(
            err_both.contains("Insufficient Balance") || err_both.contains("402"),
            "expected fallback failure details preserved, got: {err_both}"
        );

        let _ = std::fs::remove_dir_all(&tmp_root);
    }

    #[tokio::test]
    async fn cancel_persona_analyzer_returns_false_when_idle_and_aborts_active_hanging_run() {
        use crate::infra::loader::config::{ProviderConfig, RuntimeConfig};
        use crate::interface::bus::EventBus;
        use crate::interface::new_protocol_id;
        use crate::runtime::theater::{TheaterManager, BUILTIN_ELAINA_CARD_ID};
        use serde_json::{json, Value};
        use std::sync::Arc;
        use tokio::net::TcpListener;

        let tmp_root = std::env::temp_dir().join(format!(
            "elaina_persona_cancel_{}",
            new_protocol_id("t")
        ));
        let mgr = Arc::new(TheaterManager::new(&tmp_root));
        let sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();

        // Idle session must report `false`.
        assert!(!mgr.cancel_persona_analyzer(&sess.id));
        assert!(!mgr.cancel_persona_analyzer(""));

        // Configure a custom 2-task analyzer against a hanging loopback server.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let accepted = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let accepted_srv = Arc::clone(&accepted);
        let _server = tokio::spawn(async move {
            if let Ok((_stream, _)) = listener.accept().await {
                accepted_srv.store(true, std::sync::atomic::Ordering::SeqCst);
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            }
        });

        let mut cfg = RuntimeConfig::default();
        cfg.providers.clear();
        let prov_cfg: ProviderConfig = serde_json::from_value(json!({
            "api_type": "openai_chat",
            "base_url": format!("http://{addr}/v1"),
            "api_key": "k1",
            "enabled_models": ["deepseek-chat"]
        }))
        .unwrap();
        cfg.providers.insert("HangAPI".into(), prov_cfg);
        cfg.reason_primary.provider = "HangAPI".into();
        cfg.reason_primary.model = "deepseek-chat".into();

        let mut analyzer_cfg = super::default_universal_persona_analyzer_config();
        analyzer_cfg.template_id = Some("custom_ruby".into());
        analyzer_cfg.provider_override = Some("HangAPI".into());
        analyzer_cfg.model_override = Some("deepseek-chat".into());
        mgr.update_persona_analyzer(&sess.id, Some(true), Some(analyzer_cfg), false, None, None)
            .unwrap();

        let (bus, mut rx) = EventBus::new(32);
        let mgr_run = Arc::clone(&mgr);
        let sid_run = sess.id.clone();
        let bus_run = bus.clone();
        let run_handle = tokio::spawn(async move {
            mgr_run
                .run_persona_analyzer(&sid_run, None, &cfg, &bus_run)
                .await
        });

        // Wait until the analyzer actually reaches the hanging server.
        let wait_start = std::time::Instant::now();
        while !accepted.load(std::sync::atomic::Ordering::SeqCst) {
            assert!(
                wait_start.elapsed() < std::time::Duration::from_secs(5),
                "analyzer never connected to hanging mock server"
            );
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }

        let cancel_start = std::time::Instant::now();
        assert!(
            mgr.cancel_persona_analyzer(&sess.id),
            "active analyzer run must return true on cancel"
        );

        let result = run_handle.await.unwrap().unwrap();
        let elapsed = cancel_start.elapsed();
        assert!(
            elapsed < std::time::Duration::from_secs(2),
            "expected prompt abort (< 2s), took {elapsed:?}"
        );
        assert_eq!(result["ok"].as_bool(), Some(true));
        assert_eq!(result["cancelled"].as_bool(), Some(true));
        assert!(result["session"].is_object());

        // Subsequent cancel after completion returns false (Drop guard cleaned up).
        assert!(!mgr.cancel_persona_analyzer(&sess.id));

        // Verify a `"cancelled"` event was emitted on the bus.
        let mut saw_cancelled_event = false;
        while let Ok(ev) = rx.try_recv() {
            if let crate::interface::event_types::AppEvent::Object(o) = ev {
                if o.payload.get("event").and_then(Value::as_str) == Some("persona_analyzer_updated")
                    && o.payload.get("status").and_then(Value::as_str) == Some("cancelled")
                {
                    saw_cancelled_event = true;
                }
            }
        }
        assert!(saw_cancelled_event, "expected cancelled persona_analyzer_updated event");

        let _ = std::fs::remove_dir_all(&tmp_root);
    }

    #[tokio::test]
    async fn multi_task_circuit_breaker_halts_5_task_queue_after_2_consecutive_failures() {
        use crate::infra::loader::config::{ProviderConfig, RuntimeConfig};
        use crate::interface::bus::EventBus;
        use crate::interface::new_protocol_id;
        use crate::runtime::theater::{TheaterManager, BUILTIN_ELAINA_CARD_ID};
        use serde_json::json;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let tmp_root = std::env::temp_dir().join(format!(
            "elaina_persona_cb_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&tmp_root);
        let sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let hit_count = Arc::new(AtomicUsize::new(0));
        let hits_srv = Arc::clone(&hit_count);
        let _server = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                hits_srv.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf).await;
                let body = r#"{"error":{"message":"upstream relay 502"}}"#;
                let resp = format!(
                    "HTTP/1.1 502 Bad Gateway\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            }
        });

        let mut cfg = RuntimeConfig::default();
        cfg.providers.clear();
        let prov_cfg: ProviderConfig = serde_json::from_value(json!({
            "api_type": "openai_chat",
            "base_url": format!("http://{addr}/v1"),
            "api_key": "k1",
            "enabled_models": ["deepseek-chat"]
        }))
        .unwrap();
        cfg.providers.insert("FailAPI".into(), prov_cfg);
        cfg.reason_primary.provider = "FailAPI".into();
        cfg.reason_primary.model = "deepseek-chat".into();

        let mut analyzer_cfg = super::default_universal_persona_analyzer_config();
        analyzer_cfg.template_id = Some("custom_ruby_5".into());
        analyzer_cfg.provider_override = Some("FailAPI".into());
        analyzer_cfg.model_override = Some("deepseek-chat".into());
        let base_task = analyzer_cfg.tasks[0].clone();
        analyzer_cfg.tasks = (1..=5)
            .map(|i| {
                let mut t = base_task.clone();
                t.id = format!("ruby_task_{i}");
                t.display_name = format!("任务 {i}");
                t.output_key = format!("输出 {i}");
                t.enabled = true;
                t.manual_only = false;
                t
            })
            .collect();
        mgr.update_persona_analyzer(&sess.id, Some(true), Some(analyzer_cfg), false, None, None)
            .unwrap();

        let (bus, _rx) = EventBus::new(32);
        let err_msg = mgr
            .run_persona_analyzer(&sess.id, None, &cfg, &bus)
            .await
            .unwrap_err()
            .to_string();

        assert!(
            err_msg.contains("连续 2 个分析任务失败") && err_msg.contains("剩余 3 个任务"),
            "expected circuit-breaker summary for remaining 3 tasks, got: {err_msg}"
        );
        // Each failed task executes 2 primary attempts (no fallback configured), so 2 tasks = 4 hits,
        // NOT 5 tasks = 10 hits!
        let total_hits = hit_count.load(Ordering::SeqCst);
        assert_eq!(
            total_hits, 4,
            "circuit breaker must stop after 2 tasks (4 attempts), not execute tasks 3..=5"
        );

        let _ = std::fs::remove_dir_all(&tmp_root);
    }

    #[test]
    fn enforce_sidecar_total_input_token_budget_passes_under_and_trims_over_preserving_system_and_delta() {
        use super::enforce_sidecar_total_input_token_budget;
        use serde_json::json;

        // 1. Under-budget messages pass through untouched.
        let mut small_msgs = vec![
            json!({ "role": "system", "content": "系统指令：客观归档角色状态。" }),
            json!({ "role": "user", "content": "### 最新增量剧情\n第1幕：抵达酒庄。" }),
        ];
        let snapshot = small_msgs.clone();
        let (before_ok, after_ok, truncated_ok) =
            enforce_sidecar_total_input_token_budget(&mut small_msgs, 16_384);
        assert!(!truncated_ok);
        assert_eq!(before_ok, after_ok);
        assert_eq!(small_msgs, snapshot);

        // 2. Over-budget messages trim bulky lorebook/memory reference sections first while
        //    preserving system instructions and the latest incremental delta turns.
        let huge_lore = "### 角色核心设定与世界书上下文\n".to_string()
            + &"帝国历法、酒庄土地契约与家族世系详录。".repeat(220)
            + "\n\n";
        let medium_memory = "### 近期故事记忆\n".to_string()
            + &"此前数日曾造访港口集市与旧书店。".repeat(60)
            + "\n\n";
        let latest_delta = "### 最新增量剧情（共 1 幕）\n第12幕关键转折：霍华德出示了30万G到期借据并要求明日答复。";
        let mut big_msgs = vec![
            json!({ "role": "system", "content": "系统指令：严格输出JSON四元意识增量，严禁编造。" }),
            json!({ "role": "user", "content": format!("{huge_lore}{medium_memory}{latest_delta}") }),
        ];

        let cap = 600usize;
        let (before, after, truncated) =
            enforce_sidecar_total_input_token_budget(&mut big_msgs, cap);
        assert!(truncated);
        assert!(before > cap, "expected initial tokens ({before}) > cap ({cap})");
        assert!(after <= cap, "expected trimmed tokens ({after}) <= cap ({cap})");
        assert_eq!(
            big_msgs[0]["content"].as_str(),
            Some("系统指令：严格输出JSON四元意识增量，严禁编造。"),
            "system prompt must be preserved"
        );
        let final_user = big_msgs[1]["content"].as_str().unwrap_or("");
        assert!(
            final_user.contains("霍华德出示了30万G到期借据"),
            "latest incremental delta turns must be preserved, got: {final_user}"
        );
    }

    #[test]
    fn ruby_read_matches_exact_tag_task_name_and_aliases_across_branch() {
        use crate::domain::stage::{
            CharacterCard, TheaterBranchPersonaState, TheaterPersonaAnalyzerConfig,
            TheaterPersonaAnalyzerTask, TheaterPersonaDossierEntry, TheaterPersonaFormatProtection,
        };
        use crate::runtime::theater::TheaterSession;
        use serde_json::json;

        let mut card = CharacterCard::default();
        card.ruby_analyzer_config = Some(TheaterPersonaAnalyzerConfig {
            enabled_by_default: true,
            cycle_length: 4,
            use_kv_safe_depth: true,
            kv_safe_depth: 2,
            sanitize_cliches: true,
            source_label: "海棠方案".into(),
            template_id: Some("ruby".into()),
            provider_override: None,
            model_override: None,
            format_protection: TheaterPersonaFormatProtection::default(),
            discipline_note: None,
            tasks: vec![
                TheaterPersonaAnalyzerTask {
                    id: "ruby_task_10".into(),
                    enabled: true,
                    display_name: "海棠_改造状态".into(),
                    cycle_positions: vec![4],
                    prompt_key: "海棠的【身体改造状态分析】".into(),
                    prompt_template: String::new(),
                    output_key: "海棠_改造状态".into(),
                    extra_keys: vec!["海棠".into()],
                    output_var_name: "task_10_Output".into(),
                    output_constant: false,
                    position: 1,
                    depth: 4,
                    order: 110,
                    manual_only: false,
                    read_chat_vars: true,
                    read_tag_mode: String::new(),
                    read_tags: Vec::new(),
                },
                TheaterPersonaAnalyzerTask {
                    id: "ruby_task_28".into(),
                    enabled: true,
                    display_name: "性奴从属".into(),
                    cycle_positions: vec![4],
                    prompt_key: "【性奴从属分析】".into(),
                    prompt_template: String::new(),
                    output_key: "性奴从属".into(),
                    extra_keys: Vec::new(),
                    output_var_name: "task_28_Output".into(),
                    output_constant: true,
                    position: 0,
                    depth: 4,
                    order: 140,
                    manual_only: false,
                    read_chat_vars: true,
                    read_tag_mode: String::new(),
                    read_tags: Vec::new(),
                },
            ],
        });

        let mut session: TheaterSession = serde_json::from_value(json!({
            "id": "sess_ruby",
            "title": "海棠测试",
            "cardId": card.id,
            "memoryScope": "isolated",
            "presetId": "default",
            "activeLeafId": "n2",
            "storyNodes": [
                {
                    "id": "n1",
                    "parentId": null,
                    "stageTurn": { "id": "t1", "role": "stage", "beats": [], "createdAt": "" },
                    "createdAt": ""
                },
                {
                    "id": "n2",
                    "parentId": "n1",
                    "stageTurn": { "id": "t2", "role": "stage", "beats": [], "createdAt": "" },
                    "createdAt": ""
                }
            ],
            "createdAt": "",
            "updatedAt": ""
        }))
        .unwrap();
        session.branch_persona_dossiers.insert(
            "n1".into(),
            TheaterBranchPersonaState {
                entries: vec![
                    TheaterPersonaDossierEntry {
                        id: "d1".into(),
                        task_id: "ruby_task_10".into(),
                        output_key: "海棠_改造状态".into(),
                        title: "海棠_改造状态".into(),
                        content: "改造进度：初始阶段".into(),
                        extra_keys: vec!["海棠".into()],
                        group: "active".into(),
                        enabled: true,
                        constant: false,
                        depth_override: None,
                        order: 110,
                        updated_at: 100,
                        source_node_id: Some("n1".into()),
                        source_floor: Some(1),
                        sanitized_hits: 0,
                        ontology_mind: None,
                    },
                    TheaterPersonaDossierEntry {
                        id: "d2".into(),
                        task_id: "ruby_task_28".into(),
                        output_key: "性奴从属".into(),
                        title: "性奴从属".into(),
                        content: "从属记录：首轮记录".into(),
                        extra_keys: Vec::new(),
                        group: "active".into(),
                        enabled: true,
                        constant: true,
                        depth_override: None,
                        order: 140,
                        updated_at: 100,
                        source_node_id: Some("n1".into()),
                        source_floor: Some(1),
                        sanitized_hits: 0,
                        ontology_mind: None,
                    },
                ],
                ..Default::default()
            },
        );

        // Exact key, XML-tag wrapped key, linked prompt_key, and surname-prefixed alias
        for query in [
            "海棠_改造状态",
            "<海棠_改造状态>",
            "海棠的【身体改造状态分析】",
            "顾海棠_改造状态",
            "ruby_task_10",
        ] {
            let (k, body) = super::find_ruby_dossier_on_branch(&session, Some(&card), None, query)
                .unwrap_or_else(|| panic!("expected dossier match for query '{query}'"));
            assert_eq!(k, "海棠_改造状态");
            assert_eq!(body, "改造进度：初始阶段");
        }

        for query in ["性奴从属", "【性奴从属分析】", "<性奴从属>"] {
            let (k, body) = super::find_ruby_dossier_on_branch(&session, Some(&card), None, query)
                .unwrap_or_else(|| panic!("expected dossier match for query '{query}'"));
            assert_eq!(k, "性奴从属");
            assert_eq!(body, "从属记录：首轮记录");
        }

        assert!(super::find_ruby_dossier_on_branch(&session, Some(&card), None, "不存在的档案").is_none());
    }

    #[test]
    fn ruby_single_task_lookup_resolves_native_card_tasks_when_session_uses_living_mind_four() {
        use crate::domain::stage::{
            CharacterCard, TheaterPersonaAnalyzerConfig, TheaterPersonaAnalyzerTask,
            TheaterPersonaFormatProtection,
        };
        use crate::runtime::theater::TheaterSession;
        use serde_json::json;

        let mut card = CharacterCard::default();
        card.ruby_analyzer_config = Some(TheaterPersonaAnalyzerConfig {
            enabled_by_default: true,
            cycle_length: 4,
            use_kv_safe_depth: true,
            kv_safe_depth: 2,
            sanitize_cliches: true,
            source_label: "海棠方案".into(),
            template_id: Some("ruby".into()),
            provider_override: None,
            model_override: None,
            format_protection: TheaterPersonaFormatProtection::default(),
            discipline_note: None,
            tasks: vec![
                TheaterPersonaAnalyzerTask {
                    id: "ruby_task_10".into(),
                    enabled: true,
                    display_name: "海棠_改造状态".into(),
                    cycle_positions: vec![4],
                    prompt_key: "海棠的【身体改造状态分析】".into(),
                    prompt_template: String::new(),
                    output_key: "海棠_改造状态".into(),
                    extra_keys: vec!["海棠".into()],
                    output_var_name: "task_10_Output".into(),
                    output_constant: false,
                    position: 1,
                    depth: 4,
                    order: 110,
                    manual_only: false,
                    read_chat_vars: true,
                    read_tag_mode: String::new(),
                    read_tags: Vec::new(),
                },
                TheaterPersonaAnalyzerTask {
                    id: "ruby_task_28".into(),
                    enabled: true,
                    display_name: "性奴从属".into(),
                    cycle_positions: vec![4],
                    prompt_key: "【性奴从属分析】".into(),
                    prompt_template: String::new(),
                    output_key: "性奴从属".into(),
                    extra_keys: Vec::new(),
                    output_var_name: "task_28_Output".into(),
                    output_constant: true,
                    position: 0,
                    depth: 4,
                    order: 140,
                    manual_only: false,
                    read_chat_vars: true,
                    read_tag_mode: String::new(),
                    read_tags: Vec::new(),
                },
            ],
        });

        let mut four_cfg = crate::domain::stage::living_mind_four_persona_analyzer_config();
        four_cfg.provider_override = Some("CustomSidecar".into());
        four_cfg.model_override = Some("deepseek-chat".into());

        let mut session: TheaterSession = serde_json::from_value(json!({
            "id": "sess_four",
            "title": "四元意识测试",
            "cardId": card.id,
            "memoryScope": "isolated",
            "presetId": "default",
            "createdAt": "",
            "updatedAt": ""
        }))
        .unwrap();
        session.persona_analyzer_enabled = true;
        session.persona_analyzer_config = Some(four_cfg);

        let (cfg1, task1) = super::resolve_single_ruby_task_for_card(
            &session,
            &card,
            "海棠的【身体改造状态分析】",
        )
        .expect("must resolve native card RUBY task even under living_mind_four");
        assert_eq!(task1.id, "ruby_task_10");
        assert_eq!(task1.output_key, "海棠_改造状态");
        assert_eq!(cfg1.template_id.as_deref(), Some("ruby"));
        assert_eq!(cfg1.provider_override.as_deref(), Some("CustomSidecar"));
        assert_eq!(cfg1.model_override.as_deref(), Some("deepseek-chat"));

        let (_, task2) = super::resolve_single_ruby_task_for_card(&session, &card, "性奴从属")
            .expect("must resolve 性奴从属 task under living_mind_four");
        assert_eq!(task2.id, "ruby_task_28");
        assert_eq!(task2.prompt_key, "【性奴从属分析】");

        let (_, task3) =
            super::resolve_single_ruby_task_for_card(&session, &card, "顾海棠_改造状态")
                .expect("must resolve surname-prefixed alias");
        assert_eq!(task3.id, "ruby_task_10");
    }

    #[test]
    fn build_story_memory_context_includes_timeline_precedence_only_when_chronicles_exist() {
        use crate::runtime::theater::{TheaterChronicleEntry, TheaterSession};
        use serde_json::json;

        let mut session: TheaterSession = serde_json::from_value(json!({
            "id": "sess_chron_prec",
            "title": "编年史时序测试",
            "cardId": "card_test",
            "memoryScope": "isolated",
            "presetId": "default",
            "activeLeafId": "n14",
            "storyNodes": [
                {
                    "id": "n1",
                    "parentId": null,
                    "stageTurn": { "id": "t1", "role": "stage", "beats": [], "createdAt": "" },
                    "createdAt": ""
                },
                {
                    "id": "n14",
                    "parentId": "n1",
                    "stageTurn": { "id": "t14", "role": "stage", "beats": [], "createdAt": "" },
                    "createdAt": ""
                }
            ],
            "createdAt": "",
            "updatedAt": ""
        }))
        .unwrap();

        // 1. Without chronicles -> no `【编年史前情】` and no timeline-precedence note
        {
            let branch_nodes = session.path_node_refs(Some("n14"));
            let empty_ctx =
                super::build_story_memory_context(&session, Some("n14"), &branch_nodes, 4000);
            assert!(
                !empty_ctx.contains("【编年史前情】") && !empty_ctx.contains("禁止复原旧待办"),
                "no chronicles -> timeline-precedence note must be omitted, got: {empty_ctx}"
            );
        }

        // 2. With an active branch chronicle -> includes timeline-precedence note directly under `【编年史前情】`
        session.chronicles.push(TheaterChronicleEntry {
            id: "chron_1_10".into(),
            title: "第 1–10 幕小结".into(),
            tier: "small".into(),
            covered_node_ids: vec!["n1".into()],
            start_chapter: 1,
            end_chapter: 10,
            content: "5. 未决伏笔：浴室带锁小柜实物与钥匙未查验。".into(),
            hide_covered_turns: true,
            enabled: true,
            created_at: String::new(),
        });

        let branch_nodes = session.path_node_refs(Some("n14"));
        let with_chron_ctx =
            super::build_story_memory_context(&session, Some("n14"), &branch_nodes, 4000);
        assert!(
            with_chron_ctx.contains("【编年史前情】\n（以下编年史条目按幕区间记录历史快照"),
            "chronicle context must include timeline-precedence framing directly under 【编年史前情】: {with_chron_ctx}"
        );
        assert!(
            with_chron_ctx.contains("禁止复原旧待办")
                && with_chron_ctx.contains("第1~10幕 · 第 1–10 幕小结"),
            "chronicle context must preserve chronological entry alongside precedence note: {with_chron_ctx}"
        );
    }

    #[test]
    fn clean_dossier_actor_label_and_lore_extraction_strip_descriptor_pollution() {
        assert_eq!(
            super::clean_dossier_actor_label("角色_结月缘核心人设与静态表里喜好"),
            "结月缘"
        );
        assert_eq!(super::clean_dossier_actor_label("NPC_马库斯_基础设定"), "马库斯");
        assert_eq!(super::clean_dossier_actor_label("人物_梨纱档案"), "梨纱");
        assert!(super::is_generic_dossier_title("系统规则与状态栏输出格式"));

        let lore_entry: crate::domain::stage::LorebookEntry = serde_json::from_value(
            serde_json::json!({
                "id": "lore_yuanyuan",
                "name": "角色_结月缘核心人设与静态表里喜好",
                "keys": [],
                "content": "姓名：结月缘（歌姬）\n外貌与爱好：紫发，喜欢草莓大福。",
                "enabled": true,
                "constant": true
            }),
        )
        .unwrap();
        let extracted =
            super::extract_actor_name_from_lore_entry(&lore_entry, &lore_entry.content, &["龙傲天"]);
        assert_eq!(extracted, "结月缘");

        // Even without a structured body field, name cleaning still extracts "结月缘".
        let extracted_fallback = super::extract_actor_name_from_lore_entry(
            &lore_entry,
            "外表温婉内敛，私下极度依赖丈夫。",
            &["龙傲天"],
        );
        assert_eq!(extracted_fallback, "结月缘");
    }

    #[test]
    fn living_mind_four_auto_upgrades_stale_snapshotted_prompt_template() {
        use crate::domain::stage::{
            default_user_persona, living_mind_four_persona_analyzer_config, CharacterCard,
            TheaterMindJournal,
        };

        let shipped_v1 = concat!(
            "你是「四元意识」增量侧写分析器。请结合角色原始设定、已激活世界书片段、既有四元意识状态与本轮增量剧情，仅针对当前在场或剧情强关联的非玩家角色（NPC，按「【角色名】」对应的 actorId）输出**严格 JSON** 增量操作。\n",
            "【严禁侧写玩家】「{{user}}」是真人操控的玩家角色，严禁为「{{user}}」输出任何 actor 或 ops！\n",
            "【忠于原作与差异保留】完整保留角色设定中的真实动机、极端偏爱或执念、内在矛盾、个人例外与作者定义的条件变化；切勿由爱慕直接推出忠诚，也切勿由冷淡或拒绝默认推出降温或疏离；严禁凭空编造未发生的场外结果或单方面确认重大转折。\n",
            "【四元轴定义】\n",
            "- field（眼里的世界）：该角色默认的世界秩序、因果预期、社会约束与可想象的例外；\n",
            "- ontology（不可替代之物）：构成其自我认同的核心执着、底线与并存矛盾；\n",
            "- epistemology（知情与诠释）：亲历事实、传闻来源、明确疑问、误判与自我认知；\n",
            "- teleology（追求与底线）：口头与实际目标、义务、可接受手段与红线。\n",
            "【严格 JSON 契约（禁止输出 JSON 以外的解释文字）】\n",
            "顶层必须为 {\"schemaVersion\": 1, \"actors\": [{\"actorId\": \"...\", \"baseRevision\": 0, \"ops\": [...]}]}。\n",
            "当证据不足或无有效变化时，允许返回空数组 \"ops\": [] 或使用 {\"op\": \"noOp\", \"reason\": \"...\"}。\n",
            "仅允许使用以下 7 种 op（严禁输出锁、手动编辑、确认/撤回事件或结算议程等特权操作）：\n",
            "1. recordObservation: {op, claimId, axis(field|ontology|epistemology|teleology), targetId?, conditions?, text, basis, evidenceIds, stability(tentative|habitual|identity_bound|author_fixed), resistanceFactors?}\n",
            "2. recordTension: {op, claimId, counterexample, evidenceIds, resistanceFactor?}\n",
            "3. proposeInterpretation: {op, interpretationId, hypothesis, alternatives, supportEvidenceIds, counterEvidenceIds, awareness(avowed|implicit_hypothesis|recognized), directorOnly}（未自知动机必须标 awareness=\"implicit_hypothesis\" 且 directorOnly=true）\n",
            "4. recordBelief: {op, beliefId, factRef, level(known|partially_informed|unaware|misled), believedDetail, openQuestion?, source, evidenceIds, supersedesBeliefId?}（未知秘密不得写入禁止词）\n",
            "5. suggestAction: {op, agendaId, targetIds, intent, preconditions, authority, timeWindow?, storyDeadline?, status(intent|opportunity|deferred|cancelled), evidenceIds, disclosedTo}（严禁将 status 设为 action 或 outcome）\n",
            "6. proposeEvent: {op, eventId, originNodeIds, recognizedAtNodeId?, beforeClaims, afterClaims, retainedClaims, reinterpretsEvidenceIds, failingAssumption, distinguishingChoice}（必须同时写明失效前提 failingAssumption 与可区分战术顺从的后续选择 distinguishingChoice，仅作提议等待导演审阅）\n",
            "7. noOp: {op, reason?}\n",
            "所有 evidenceIds 必须引用输入上下文中真实存在的有效证据 ID；每条文本保持精炼客观，严禁堆砌抒情套话。"
        );

        let card: CharacterCard = serde_json::from_value(serde_json::json!({
            "id": "card_yuzuki",
            "name": "结月缘",
            "description": "歌姬",
            "personality": "",
            "firstMessage": "",
            "scenario": "",
            "lorebook": []
        }))
        .unwrap();
        let persona = default_user_persona();
        let journal = TheaterMindJournal::default();

        // 1. Untouched shipped V1 built-in snapshot auto-upgrades to current V3 prompt.
        let mut stale_cfg = living_mind_four_persona_analyzer_config();
        stale_cfg.tasks[0].prompt_template = shipped_v1.into();
        let messages = super::build_living_mind_four_analyzer_messages(
            &stale_cfg,
            &stale_cfg.tasks[0],
            &card,
            &persona,
            &[],
            &journal,
            &[],
            &[],
            None,
            "",
            "",
            "",
            &["第1幕：客厅对话".to_string()],
            &["龙傲天"],
        );
        let sys_content = messages[0]
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        assert!(
            sys_content.contains("updateIdeologyDomain")
                && sys_content.contains("updateErosAxis")
                && sys_content.contains("fieldology"),
            "stale persisted built-in V1 snapshot must auto-upgrade to current V3 prompt"
        );
        assert!(
            !sys_content.contains("1. recordObservation:"),
            "stale V1 built-in prompt text must not be sent to the analyzer LLM"
        );

        // 1b. Untouched shipped V2 built-in snapshot also auto-upgrades to current V3 prompt.
        let shipped_v2 = concat!(
            "你是 Theater「四元意识」动态意识形态分析器。你的任务不是复述剧情、也不是记录外貌道具，而是刻画每个在场或强关联 NPC 的**活人意识形态结构、内部张力与动态滑动**（含重点的**爱欲与亲密结构**）。\n",
            "【严禁侧写玩家】「{{user}}」是真人操控的玩家角色，严禁为「{{user}}」输出任何 actor 或 ops！\n",
            "【忠于原作与差异保留】完整保留角色设定中的真实动机、极端偏爱、执念、背德/占有/支配/臣服欲、内在矛盾与作者条件；切勿由爱慕推出忠诚，也切勿由冷淡/抗拒推出降温；切勿对任何性、爱、禁忌或暗面设定做道德化说教或淡化。\n",
            "【动态张力与滑动框架（禁止把活人钉死在静态标签上）】\n",
            "每个论域都由四个结构吸引极持续拉扯：order（秩序：封闭规则、稳态实体、透明映射、维稳循环）、conflict（冲突：二元撕裂、权力对抗、症候怀疑、破局交锋）、center（中心：唯一对象/誓约/主能指锚点、主体先验统摄、居中调和）、void（虚无：规则失锚断裂、去实体流变、直觉解构/假象穿透、驱动短路与自我消耗）。\n",
            "用 tension={primary, pulling?, motion} 描述当下流动：primary=当前占上风的底盘极；pulling=正在把它往外拉的对立极（可省略或 null，不得与 primary 相同）；motion=anchored(固守)|oscillating(两极震荡)|sliding(持续向牵引极滑移)|rupturing(逼近翻转临界)。\n",
            "【四论域精确边界（每域只维护唯一一份当前生效态，直接覆写旧态，严禁堆叠互相打架的旧论断）】\n",
            "1. fieldology（场域论）：世界默认运转前提与隐性规则(worldHorizon，含道德/婚姻/契约/权力大他者凝视与表里双轨规则)；可想象边界与思考前即排除的禁忌(boundaryAndTaboo)；正在撕裂规则、推动场域滑动的裂缝(fieldFissure)。\n",
            "2. ontology（本体论）：不可交易的硬现实 vs 降格为表象/工具的东西(realVsFacade，如真心归属 vs 肉体/体面/侍奉表象的切分)；「我之为我」的存有支点(selfAnchor，非性格形容词)；正在侵蚀真/假切分或存有支点的本体矛盾(ontologicalFissure)。\n",
            "3. epistemology（认识论）：真值判准与主导解码滤镜(truthAndLens，如怎么判定对方是否真爱/是否在算计)；拉康式否认与合理化防线(disavowalDefense，「我知道[反例]，但仍然[辩护]……」)；这套滤镜必然遮蔽的结构性盲区(blindSpot)。\n",
            "4. teleology（目的论）：终极合法性与价值归宿(ultimateTelos)；承压时优先牺牲的代价 vs 触碰即崩解/反扑的硬红线(sacrificeAndRedline)；意识宣称目标 vs 深层重复驱动的拉扯(avowedVsDrive)。\n",
            "【重点：爱欲与亲密结构（updateErosAxis）】\n",
            "凡与「{{user}}」或他人存在恋爱、暧昧、占有、嫉妒、背德、支配/臣服、性张力或亲密纠缠的 NPC，**必须**输出 updateErosAxis（纯无亲密关系的路人或纯政治对手可省略）：\n",
            "- tension：爱欲结构自身的极性张力与滑动；\n",
            "- loveVsLustSplit：爱与性的关系结构（灵肉合一 / 肉体与真心切割 / 越爱越羞辱或越禁忌越兴奋 / 性作为留住爱、献祭或掌控关系的筹码）；\n",
            "- desireVsJouissance：情感渴望（向对象索取什么爱、唯一偏爱或安全感）vs 享乐驱动（身体/潜意识反复沉溺于哪种带羞耻、越界、支配或屈服色彩的享乐循环）；\n",
            "- intimacyTabooAndTrigger：亲密底线、羞耻防线与会直接击穿防线引发嫉妒/溃堤/失控或反扑的开关。\n",
            "【严禁污染红线（违反即废稿）】\n",
            "- 严禁写入外貌、衣着、身体改造细节、道具或数值（如纹身、耳环、发色、服饰、敏感度、好感度、性交次数——这些归状态栏）；\n",
            "- 严禁写入静态性格标签或日常嗜好（如「清冷」「爱吃甜食」）；\n",
            "- 严禁写成单幕剧情复述或日常琐事（如「第3幕提出某事」「第12幕把书锁进抽屉」「做晚饭」「递毛巾」）；\n",
            "- 槽位正文使用直白、锋利、贴合角色语境的自然语言描述（避免堆砌「大他者」「拉康」「本体论」等空洞学术套话），以便后续直接驱动高质量扮演。\n",
            "【严格 JSON 契约（禁止输出 JSON 以外的任何文字）】\n",
            "顶层必须为 {\"schemaVersion\": 1, \"actors\": [{\"actorId\": \"...\", \"baseRevision\": 0, \"ops\": [...]}]}。\n",
            "证据不足或无实质变化时返回 \"ops\": [] 或 {\"op\": \"noOp\", \"reason\": \"...\"}。仅允许使用以下 5 种 op：\n",
            "1. updateIdeologyDomain: {op, axis(fieldology|ontology|epistemology|teleology), tension:{primary(order|conflict|center|void), pulling?, motion(anchored|oscillating|sliding|rupturing)}, foundation, anchorOrBoundary, fissureOrTension, causalLoop?(一句跨论域咬合动力学), failingPremise?(仅在发生张力滑动/翻转时填失灵旧前提), shiftSummary?(仅在滑动时填一句话演进摘要), evidenceIds}\n",
            "2. updateErosAxis: {op, tension:{primary, pulling?, motion}, loveVsLustSplit, desireVsJouissance, intimacyTabooAndTrigger, failingPremise?, shiftSummary?, evidenceIds}\n",
            "3. recordBelief: {op, beliefId, factRef, level(known|partially_informed|unaware|misled), believedDetail, openQuestion?, source, evidenceIds, supersedesBeliefId?}（仅记录关键已知/未知/误判边界；未知秘密严禁写入禁止词）\n",
            "4. suggestAction: {op, agendaId, targetIds, intent, preconditions, authority, timeWindow?, storyDeadline?, status(intent|opportunity|deferred|cancelled), evidenceIds, disclosedTo}（严禁将 status 设为 action 或 outcome）\n",
            "5. noOp: {op, reason?}\n",
            "所有 evidenceIds 必须引用输入上下文中真实存在的有效证据 ID；每项表述精炼锋利（建议 40-140 字）。"
        );
        let mut stale_v2_cfg = living_mind_four_persona_analyzer_config();
        stale_v2_cfg.tasks[0].prompt_template = shipped_v2.into();
        let v2_messages = super::build_living_mind_four_analyzer_messages(
            &stale_v2_cfg,
            &stale_v2_cfg.tasks[0],
            &card,
            &persona,
            &[],
            &journal,
            &[],
            &[],
            None,
            "",
            "",
            "",
            &["第1幕：客厅对话".to_string()],
            &["龙傲天"],
        );
        let v2_sys = v2_messages[0]
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        assert!(
            !v2_sys.contains("**必须**输出 updateErosAxis"),
            "stale shipped V2 built-in snapshot must auto-upgrade to V3 (no forced Eros)"
        );

        // 2. M13: User-edited custom prompt on `mind_four_journal` must NOT be overwritten.
        let mut custom_cfg = living_mind_four_persona_analyzer_config();
        custom_cfg.tasks[0].prompt_template =
            "用户自定义的四元侧写提示词：只关注债务与家族契约。".into();
        let custom_messages = super::build_living_mind_four_analyzer_messages(
            &custom_cfg,
            &custom_cfg.tasks[0],
            &card,
            &persona,
            &[],
            &journal,
            &[],
            &[],
            None,
            "",
            "",
            "",
            &["第1幕：客厅对话".to_string()],
            &["龙傲天"],
        );
        let custom_sys = custom_messages[0]
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        assert!(
            custom_sys.contains("用户自定义的四元侧写提示词：只关注债务与家族契约。"),
            "user-edited custom prompt_template must be preserved verbatim"
        );
        assert!(
            !custom_sys.contains("updateIdeologyDomain"),
            "custom prompt must not be silently replaced by built-in V3 prompt"
        );

        // 3. M13: RUBY / non-builtin template provenance must NOT be overwritten even if empty.
        let mut ruby_cfg = living_mind_four_persona_analyzer_config();
        ruby_cfg.template_id = Some("ruby".into());
        ruby_cfg.source_label = "RUBY-Custom".into();
        ruby_cfg.tasks[0].prompt_template = "RUBY 专属任务指令".into();
        let ruby_messages = super::build_living_mind_four_analyzer_messages(
            &ruby_cfg,
            &ruby_cfg.tasks[0],
            &card,
            &persona,
            &[],
            &journal,
            &[],
            &[],
            None,
            "",
            "",
            "",
            &["第1幕：客厅对话".to_string()],
            &["龙傲天"],
        );
        let ruby_sys = ruby_messages[0]
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        assert!(ruby_sys.contains("RUBY 专属任务指令"));
    }

    #[test]
    fn batch_a_m03_mixed_eros_readback_retains_surviving_legacy_claims() {
        use crate::domain::stage::living_mind::{
            TheaterIdeologyMotion, TheaterIdeologyPole, TheaterIdeologyTension, TheaterMindAxis,
            TheaterMindDelta, TheaterMindDeltaOp, TheaterMindStabilityKind,
        };
        use crate::domain::stage::{
            default_user_persona, living_mind_four_persona_analyzer_config, CharacterCard,
            TheaterMindActorRef, TheaterMindEvidenceRef, TheaterMindJournal,
        };

        let mut journal = TheaterMindJournal::default();
        journal.actors.push(TheaterMindActorRef {
            actor_id: "actor_yuzuki".into(),
            author_entity_id: None,
            canonical_name: "结月缘".into(),
            aliases: Vec::new(),
            source: "card".into(),
            first_seen_node_id: Some("n1".into()),
        });
        journal.evidence.push(TheaterMindEvidenceRef {
            id: "ev_node_n1".into(),
            kind: "scene".into(),
            source_id: "node:n1".into(),
            source_revision: "1".into(),
            node_id: Some("n1".into()),
            scope: "scene".into(),
            owner: "结月缘".into(),
            excerpt: "她守着家族契约，同时在私下表现出强烈占有欲。".into(),
            invalidated: false,
        });
        // Seed a legacy ontology claim + an Eros-only dynamic op.
        journal.deltas.push(TheaterMindDelta {
            id: "d1".into(),
            node_id: "n1".into(),
            actor_id: "actor_yuzuki".into(),
            base_revision: 0,
            revision: 1,
            ops: vec![
                TheaterMindDeltaOp::RecordObservation {
                    claim_id: "legacy_ont_1".into(),
                    axis: TheaterMindAxis::Ontology,
                    target_id: None,
                    conditions: None,
                    text: "绝不交出母亲留下的怀表，视其为自我存续支点。".into(),
                    basis: "scene".into(),
                    evidence_ids: vec!["ev_node_n1".into()],
                    stability: TheaterMindStabilityKind::IdentityBound,
                    resistance_factors: Vec::new(),
                },
                TheaterMindDeltaOp::UpdateErosAxis {
                    tension: TheaterIdeologyTension {
                        primary: TheaterIdeologyPole::Center,
                        pulling: Some(TheaterIdeologyPole::Conflict),
                        motion: TheaterIdeologyMotion::Oscillating,
                    },
                    tension_patch: None,
                    love_vs_lust_split: "只对唯一对象敞开亲密，拒绝条件更优替代者。".into(),
                    desire_vs_jouissance: "嘴上克制，却反复试探对方偏爱。".into(),
                    intimacy_taboo_and_trigger: "被拿来与他人比较会立刻触发冷战。".into(),
                    failing_premise: None,
                    shift_summary: None,
                    evidence_ids: vec!["ev_node_n1".into()],
                },
            ],
            request_id: "req_1".into(),
            origin: "analyzer".into(),
            source_fingerprint: None,
            created_at: 1,
        });

        let cfg = living_mind_four_persona_analyzer_config();
        let card: CharacterCard = serde_json::from_value(serde_json::json!({
            "id": "card_yuzuki",
            "name": "结月缘",
            "description": "歌姬",
            "personality": "",
            "firstMessage": "",
            "scenario": "",
            "lorebook": []
        }))
        .unwrap();
        let persona = default_user_persona();
        let messages = super::build_living_mind_four_analyzer_messages(
            &cfg,
            &cfg.tasks[0],
            &card,
            &persona,
            &[],
            &journal,
            &["n1".to_string()],
            &["n1".to_string()],
            None,
            "",
            "",
            "",
            &["第2幕：晚宴对话".to_string()],
            &["龙傲天"],
        );
        let user_content = messages[1]
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        assert!(
            user_content.contains("domain[eros]"),
            "dynamic Eros state must appear in analyzer readback"
        );
        assert!(
            user_content.contains("claim[legacy_ont_1]")
                && user_content.contains("母亲留下的怀表"),
            "Eros-only dynamic state must NOT hide surviving legacy claims in analyzer readback"
        );
    }

    #[test]
    fn batch_a_m04_evidence_quota_keeps_latest_turn_and_post_trim_rejects_dropped_or_sibling_ids() {
        use crate::domain::stage::living_mind::{
            validate_and_apply_analyzer_delta_with_citable_evidence, TheaterMindAxis,
            TheaterMindDelta, TheaterMindDeltaOp, TheaterMindStabilityKind,
        };
        use crate::domain::stage::{
            default_user_persona, living_mind_four_persona_analyzer_config, CharacterCard,
            TheaterMindActorRef, TheaterMindEvidenceRef, TheaterMindJournal,
        };

        let mut journal = TheaterMindJournal::default();
        journal.actors.push(TheaterMindActorRef {
            actor_id: "actor_yuzuki".into(),
            author_entity_id: None,
            canonical_name: "结月缘".into(),
            aliases: Vec::new(),
            source: "card".into(),
            first_seen_node_id: Some("n1".into()),
        });

        let mut ancestor_ids = Vec::new();
        for i in 1..=40 {
            let nid = format!("n{i}");
            ancestor_ids.push(nid.clone());
            journal.evidence.push(TheaterMindEvidenceRef {
                id: format!("ev_node_{nid}"),
                kind: "scene".into(),
                source_id: format!("node:{nid}"),
                source_revision: "1".into(),
                node_id: Some(nid),
                scope: "scene".into(),
                owner: "结月缘".into(),
                excerpt: format!("第 {i} 幕现场互动摘录，包含关键对话与动作细节。"),
                invalidated: false,
            });
        }
        // Add a sibling-branch evidence item not on ancestor_ids, plus card bio author source.
        journal.evidence.push(TheaterMindEvidenceRef {
            id: "ev_node_sibling_99".into(),
            kind: "scene".into(),
            source_id: "node:sibling_99".into(),
            source_revision: "1".into(),
            node_id: Some("sibling_99".into()),
            scope: "scene".into(),
            owner: "结月缘".into(),
            excerpt: "平行分支中的未发生事件".into(),
            invalidated: false,
        });
        journal.evidence.push(TheaterMindEvidenceRef {
            id: "ev_card_bio".into(),
            kind: "card".into(),
            source_id: "card:card_yuzuki".into(),
            source_revision: "1".into(),
            node_id: None,
            scope: "card".into(),
            owner: "结月缘".into(),
            excerpt: "角色卡核心设定".into(),
            invalidated: false,
        });

        let cfg = living_mind_four_persona_analyzer_config();
        let card: CharacterCard = serde_json::from_value(serde_json::json!({
            "id": "card_yuzuki",
            "name": "结月缘",
            "description": "歌姬",
            "personality": "",
            "firstMessage": "",
            "scenario": "",
            "lorebook": []
        }))
        .unwrap();
        let persona = default_user_persona();
        let covered = vec!["n40".to_string(), "n39".to_string()];
        let messages = super::build_living_mind_four_analyzer_messages(
            &cfg,
            &cfg.tasks[0],
            &card,
            &persona,
            &[],
            &journal,
            &ancestor_ids,
            &covered,
            None,
            "",
            "",
            "",
            &["第40幕：最新冲突".to_string()],
            &["龙傲天"],
        );

        let citable =
            super::extract_surviving_citable_evidence_ids(&messages, &journal, &ancestor_ids);
        assert!(citable.len() <= 24, "citable evidence must respect 24 cap");
        assert!(
            citable.contains("ev_node_n40") && citable.contains("ev_node_n39"),
            "quota selector must keep newest covered turn nodes despite 40 older evidence rows"
        );
        assert!(
            citable.contains("ev_card_bio"),
            "quota selector must reserve author source slot"
        );
        assert!(
            !citable.contains("ev_node_sibling_99"),
            "sibling-branch evidence must never appear in citable IDs"
        );
        assert!(
            !citable.contains("ev_node_n1"),
            "oldest unreferenced evidence n1 should be displaced by quota"
        );

        // Delta citing trimmed/omitted `ev_node_n1` must be rejected by post-trim validation.
        let dropped_delta = TheaterMindDelta {
            id: "d_dropped".into(),
            node_id: "n40".into(),
            actor_id: "actor_yuzuki".into(),
            base_revision: 0,
            revision: 1,
            ops: vec![TheaterMindDeltaOp::RecordObservation {
                claim_id: "c_dropped".into(),
                axis: TheaterMindAxis::Field,
                target_id: None,
                conditions: None,
                text: "引用了被配额淘汰的旧证据".into(),
                basis: "scene".into(),
                evidence_ids: vec!["ev_node_n1".into()],
                stability: TheaterMindStabilityKind::Tentative,
                resistance_factors: Vec::new(),
            }],
            request_id: "req_drop".into(),
            origin: "analyzer".into(),
            source_fingerprint: None,
            created_at: 2,
        };
        assert!(
            validate_and_apply_analyzer_delta_with_citable_evidence(
                &mut journal,
                &ancestor_ids,
                "n40",
                None,
                &["龙傲天"],
                Some(&citable),
                dropped_delta,
            )
            .is_err(),
            "post-trim validation must reject evidence IDs absent from surviving prompt list"
        );

        // Delta citing sibling-branch evidence must also be rejected.
        let sibling_delta = TheaterMindDelta {
            id: "d_sib".into(),
            node_id: "n40".into(),
            actor_id: "actor_yuzuki".into(),
            base_revision: 0,
            revision: 1,
            ops: vec![TheaterMindDeltaOp::RecordObservation {
                claim_id: "c_sib".into(),
                axis: TheaterMindAxis::Field,
                target_id: None,
                conditions: None,
                text: "引用了平行分支证据".into(),
                basis: "scene".into(),
                evidence_ids: vec!["ev_node_sibling_99".into()],
                stability: TheaterMindStabilityKind::Tentative,
                resistance_factors: Vec::new(),
            }],
            request_id: "req_sib".into(),
            origin: "analyzer".into(),
            source_fingerprint: None,
            created_at: 3,
        };
        assert!(
            validate_and_apply_analyzer_delta_with_citable_evidence(
                &mut journal,
                &ancestor_ids,
                "n40",
                None,
                &["龙傲天"],
                Some(&citable),
                sibling_delta,
            )
            .is_err(),
            "post-trim validation must reject sibling-branch evidence"
        );

        // Delta citing surviving `ev_node_n40` must succeed.
        let ok_delta = TheaterMindDelta {
            id: "d_ok".into(),
            node_id: "n40".into(),
            actor_id: "actor_yuzuki".into(),
            base_revision: 0,
            revision: 1,
            ops: vec![TheaterMindDeltaOp::RecordObservation {
                claim_id: "c_ok".into(),
                axis: TheaterMindAxis::Field,
                target_id: None,
                conditions: None,
                text: "依据当前最新一幕记录局部观察。".into(),
                basis: "scene".into(),
                evidence_ids: vec!["ev_node_n40".into()],
                stability: TheaterMindStabilityKind::Tentative,
                resistance_factors: Vec::new(),
            }],
            request_id: "req_ok".into(),
            origin: "analyzer".into(),
            source_fingerprint: None,
            created_at: 4,
        };
        assert!(
            validate_and_apply_analyzer_delta_with_citable_evidence(
                &mut journal,
                &ancestor_ids,
                "n40",
                None,
                &["龙傲天"],
                Some(&citable),
                ok_delta,
            )
            .unwrap(),
            "surviving citable evidence ev_node_n40 must apply cleanly"
        );
    }

    #[test]
    fn sidecar_step3_budget_trim_trims_framing_before_trailing_json_constraints() {
        let huge_framing = format!(
            "[虚构创作语境授权 · 继承自预设「测试」]\n{}\n[/虚构创作语境授权]",
            "长篇虚构创作许可条款。".repeat(260)
        );
        let task_body = "【侧写/辅助任务要求】\n四域分析核心指令。\n\n【JSON 输出硬约束】仅输出一个合法 JSON 对象，严禁额外正文。";
        let mut messages = vec![
            serde_json::json!({
                "role": "system",
                "content": format!("{huge_framing}\n\n{task_body}")
            }),
            serde_json::json!({
                "role": "user",
                "content": "### 最新增量剧情（共 1 幕）\n第1幕简短对话。"
            }),
        ];

        // Budget large enough for task_body + user turn, but way smaller than huge_framing.
        let (_, after_toks, trimmed) =
            super::enforce_sidecar_total_input_token_budget(&mut messages, 180);
        assert!(trimmed);
        assert!(after_toks <= 180, "after_toks={after_toks} must fit <= 180");
        let sys_after = messages[0]["content"].as_str().unwrap_or("");
        assert!(
            sys_after.contains("【JSON 输出硬约束】仅输出一个合法 JSON 对象"),
            "Step 3 trim must preserve trailing JSON constraints by trimming/dropping framing first, got: {sys_after}"
        );
    }
}
