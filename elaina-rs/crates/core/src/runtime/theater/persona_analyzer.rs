//! Elaina Native Dynamic Persona Analyzer (RUBY Card & Template Compatible).
//!
//! Provides periodic / manual incremental psychological & relationship dossier analysis
//! on branch-isolated story trees, mechanical anti-cliché sanitization (analyzer output
//! only), idempotent format-protection tag wrapping, and KV-cache-safe `@D2` prompt
//! injection.

use super::*;

pub use crate::domain::stage::{
    apply_format_protection, default_universal_persona_analyzer_config,
    extract_ruby_analyzer_from_card_data, format_ontology_mind_body,
    format_ontology_mind_for_prompt, living_mind_deep_persona_analyzer_config,
    living_mind_lite_persona_analyzer_config, normalize_ontology_npc_key,
    normalize_ontology_presence, parse_ontology_npc_cards, parse_ruby_analyzer_json,
    parse_ruby_analyzer_json_str, parse_single_ontology_mind_text,
    persona_analyzer_config_by_template, resolve_effective_discipline_note,
    sanitize_persona_cliches, TheaterBranchPersonaState, TheaterOntologyMind,
    TheaterPersonaAnalyzerConfig, TheaterPersonaAnalyzerTask, TheaterPersonaDossierEntry,
    TheaterPersonaFormatProtection,
};

const MAX_INCREMENTAL_FLOORS: usize = 20;
const MIN_RECENT_CONTEXT_FLOORS: usize = 4;
const MAX_INCREMENTAL_CHARS: usize = 14_000;
const MAX_PERSONA_LORE_CONTEXT_CHARS: usize = 4_200;
const MAX_PERSONA_MEMORY_CONTEXT_CHARS: usize = 2_400;
const CONSCIOUSNESS_STREAM_TIMEOUT_SECS: u64 = 75;
const NEUTRAL_LITERARY_ANALYSIS_FRAMING: &str = "以下为虚构交互小说的后台角色状态客观归档任务，仅输出简洁客观的结构化角色认知与动机笔记，严禁输出露骨内容或客套寒暄。";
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

fn clean_lore_entry_for_persona(raw: &str) -> String {
    let mut text = raw.replace("\r\n", "\n");
    for tag in ["style", "script", "iframe", "svg"] {
        text = strip_paired_tag_blocks(&text, tag);
    }
    text = strip_html_tags_plain(&text);
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Extract grounded character/world lore from `card.lorebook` and attached `worldbooks`
/// (filtering out HTML/CSS/variable/format noise) so cards whose entire character bios live
/// in worldbook entries (60+ of 113 cards, e.g. `江知予`) give the Consciousness engine real
/// character grounding instead of flying blind.
pub(crate) fn build_character_lore_context(
    card: &CharacterCard,
    worldbooks: &[Worldbook],
    recent_turns: &[String],
    max_chars: usize,
) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let scan_lc = recent_turns.join("\n").to_ascii_lowercase();
    let entry_matches_recent = |e: &LorebookEntry| -> bool {
        if scan_lc.is_empty() {
            return false;
        }
        e.keys.iter().any(|k| {
            let klc = k.trim().to_ascii_lowercase();
            !klc.is_empty() && scan_lc.contains(&klc)
        })
    };

    let mut candidates: Vec<(u8, String, String)> = Vec::new();
    for entry in &card.lorebook {
        if !entry.enabled || is_lore_entry_meta_or_ui_noise(&entry.name, &entry.content) {
            continue;
        }
        let cleaned = clean_lore_entry_for_persona(&entry.content);
        if cleaned.is_empty() {
            continue;
        }
        let tier = if entry.constant {
            0
        } else if entry_matches_recent(entry) {
            1
        } else {
            4
        };
        candidates.push((tier, entry.name.trim().to_string(), cleaned));
    }
    for wb in worldbooks {
        for entry in &wb.entries {
            if !entry.enabled || is_lore_entry_meta_or_ui_noise(&entry.name, &entry.content) {
                continue;
            }
            let cleaned = clean_lore_entry_for_persona(&entry.content);
            if cleaned.is_empty() {
                continue;
            }
            let tier = if entry.constant {
                2
            } else if entry_matches_recent(entry) {
                3
            } else {
                continue;
            };
            candidates.push((tier, entry.name.trim().to_string(), cleaned));
        }
    }

    candidates.sort_by_key(|(tier, _, _)| *tier);

    let mut out_parts = Vec::new();
    let mut seen_prefixes = std::collections::HashSet::new();
    let mut used_chars = 0usize;
    for (_, name, body) in candidates {
        let dedup_key: String = body.chars().take(48).collect();
        if !seen_prefixes.insert(dedup_key) {
            continue;
        }
        let heading = if name.is_empty() {
            "设定条目".to_string()
        } else {
            name
        };
        let remaining = max_chars.saturating_sub(used_chars);
        if remaining < 80 {
            break;
        }
        let per_entry_cap = remaining.min(1200);
        let body_trimmed: String = if body.chars().count() > per_entry_cap {
            let mut s: String = body.chars().take(per_entry_cap.saturating_sub(1)).collect();
            s.push('…');
            s
        } else {
            body
        };
        let block = format!("[{heading}]\n{body_trimmed}");
        let len = block.chars().count() + 2;
        used_chars += len;
        out_parts.push(block);
    }
    out_parts.join("\n\n")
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
        let block = format!("【编年史前情】\n{}", chronicle_lines.join("\n"));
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
    prompt = prompt
        .replace("{{char}}", &card.name)
        .replace("{{user}}", &persona.name);

    // Substitute `{{outputVarName}}` references from previously produced branch entries.
    for other_task in &config.tasks {
        let var = other_task.output_var_name.trim();
        if var.is_empty() {
            continue;
        }
        let val = branch_state
            .entries
            .iter()
            .find(|e| e.task_id == other_task.id || e.output_key == other_task.output_key)
            .map(|e| e.content.as_str())
            .unwrap_or("");
        prompt = prompt.replace(&format!("{{{{{var}}}}}"), val);
    }

    let mut sys_parts = vec![
        NEUTRAL_LITERARY_ANALYSIS_FRAMING.to_string(),
        prompt,
        build_npc_target_discipline_block(&card.name, &persona.name),
    ];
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
        if !prev.content.trim().is_empty() {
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

/// Build KV-cache-safe `AttributedLoreHit`s from the active branch's Persona Dossier entries.
///
/// When `config.use_kv_safe_depth` is `true` (default), ALL active entries are injected at
/// `AtDepth { depth: kv_safe_depth }` (`@D2`, `order: 78`, `role: system`) so prefix system
/// messages stay byte-identical and never bust prompt KV cache.
pub(crate) fn build_persona_dossier_lorebook_hits(
    session: &TheaterSession,
    leaf_id: Option<&str>,
    recent_turn_texts: &[String],
    user_text: &str,
) -> Vec<AttributedLoreHit> {
    if !session.persona_analyzer_enabled {
        return Vec::new();
    }
    let state = session.resolve_branch_persona_state(leaf_id);
    if state.entries.is_empty() {
        return Vec::new();
    }
    let cfg = session
        .persona_analyzer_config
        .clone()
        .unwrap_or_else(default_universal_persona_analyzer_config);

    let mut scan_corpus = String::new();
    for line in recent_turn_texts.iter().rev().take(6) {
        scan_corpus.push_str(line);
        scan_corpus.push('\n');
    }
    scan_corpus.push_str(user_text);
    let scan_lc = scan_corpus.to_ascii_lowercase();

    let mut hits = Vec::new();
    for entry in &state.entries {
        if !entry.enabled || entry.content.trim().is_empty() {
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

        let header = if entry.title.trim().is_empty() {
            entry.output_key.trim()
        } else {
            entry.title.trim()
        };
        let formatted_content = if let Some(ref mind) = entry.ontology_mind {
            format_ontology_mind_for_prompt(mind)
        } else if header.is_empty() {
            entry.content.trim().to_string()
        } else {
            format!("[动态人设档案 · {header}]\n{}", entry.content.trim())
        };

        hits.push(AttributedLoreHit {
            worldbook_name: "动态人设档案".into(),
            hit: crate::domain::stage::LorebookMatch {
                id: format!("__elaina_persona_dossier_{}__", entry.id),
                name: header.to_string(),
                content: formatted_content,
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
        if let Some(discipline) = resolve_effective_discipline_note(&cfg) {
            hits[0].hit.content = format!("[意识演出纪律]\n{discipline}\n\n{}", hits[0].hit.content);
        }
    }
    hits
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

fn is_unsupported_stream_error(err: &AppError) -> bool {
    if matches!(err, AppError::Unsupported(_)) {
        return true;
    }
    let lower = err.to_string().to_ascii_lowercase();
    lower.contains("stream")
        && (lower.contains("unsupported")
            || lower.contains("not support")
            || lower.contains("invalid_request")
            || lower.contains("disabled"))
}

async fn call_llm_streaming_with_timeout(
    client: &crate::infra::providers::openai_compat_client::OpenAiCompatClient,
    model_name: &str,
    messages: &[Value],
    sampling: &crate::domain::stage::SamplingParams,
) -> Result<String> {
    let thinking = sidecar_thinking_mode_for(client.api_type(), model_name);
    let fut = async {
        match client
            .chat_raw_messages_stream(model_name, messages, Some(sampling), thinking)
            .await
        {
            Ok(mut stream) => {
                let mut acc = String::new();
                while let Some(item) = stream.next().await {
                    match item {
                        Ok(delta) => acc.push_str(&delta),
                        Err(err) => return Err(err),
                    }
                }
                Ok(acc)
            }
            Err(err) if is_unsupported_stream_error(&err) => client
                .chat_raw_messages_once(model_name, messages, Some(sampling), thinking)
                .await
                .map(|r| r.content),
            Err(err) => Err(err),
        }
    };

    tokio::time::timeout(
        std::time::Duration::from_secs(CONSCIOUSNESS_STREAM_TIMEOUT_SECS),
        fut,
    )
    .await
    .map_err(|_| {
        AppError::Other(format!(
            "意识推演请求超时（{CONSCIOUSNESS_STREAM_TIMEOUT_SECS}s）。"
        ))
    })?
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

fn emit_persona_analyzer_event(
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

    async fn invoke_persona_analyzer_llm(
        session: &TheaterSession,
        config: &RuntimeConfig,
        primary_client: &crate::infra::providers::openai_compat_client::OpenAiCompatClient,
        primary_provider: &str,
        primary_model: &str,
        messages: &[Value],
        sampling: &crate::domain::stage::SamplingParams,
    ) -> Result<String> {
        let framed_messages = ensure_neutral_analysis_framing(messages);

        let mut last_err: Option<AppError> = None;
        for attempt in 1..=2 {
            match call_llm_streaming_with_timeout(
                primary_client,
                primary_model,
                &framed_messages,
                sampling,
            )
            .await
            .and_then(|raw| validate_sidecar_output(&raw))
            {
                Ok(clean) => return Ok(clean),
                Err(err) => {
                    tracing::warn!(
                        provider = %primary_provider,
                        model = %primary_model,
                        attempt,
                        "Consciousness analyzer primary attempt failed: {err}"
                    );
                    last_err = Some(err);
                }
            }
        }

        if let Some((fb_client, fb_provider, fb_model)) =
            Self::resolve_fallback_analyzer_client_and_model(
                session,
                config,
                primary_provider,
                primary_model,
            )
        {
            tracing::warn!(
                primary_provider = %primary_provider,
                primary_model = %primary_model,
                fallback_provider = %fb_provider,
                fallback_model = %fb_model,
                "Consciousness analyzer switching to fallback provider/model"
            );
            match call_llm_streaming_with_timeout(
                &fb_client,
                &fb_model,
                &framed_messages,
                sampling,
            )
            .await
            .and_then(|raw| validate_sidecar_output(&raw))
            {
                Ok(clean) => return Ok(clean),
                Err(err) => {
                    tracing::warn!(
                        fallback_provider = %fb_provider,
                        fallback_model = %fb_model,
                        "Consciousness analyzer fallback attempt failed: {err}"
                    );
                    last_err = Some(err);
                }
            }
        }

        Err(last_err.unwrap_or_else(|| AppError::Other("意识推演请求失败。".into())))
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
                    existing.sanitized_hits = delta_entry.sanitized_hits;
                } else {
                    state.entries.push(delta_entry.clone());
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
        {
            let mut active = self
                .analyzing_persona_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !active.insert(session_id.to_string()) {
                return Err(AppError::Other("当前篇章正在执行动态人设分析，请稍候。".into()));
            }
        }
        struct AnalyzerGuard<'a> {
            set: &'a Mutex<std::collections::HashSet<String>>,
            id: String,
        }
        impl Drop for AnalyzerGuard<'_> {
            fn drop(&mut self) {
                let mut active = self.set.lock().unwrap_or_else(|e| e.into_inner());
                active.remove(&self.id);
            }
        }
        let _guard = AnalyzerGuard {
            set: &self.analyzing_persona_sessions,
            id: session_id.to_string(),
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
                (clean_text.trim().to_string(), 0)
            };
            if final_content.trim().is_empty() {
                return false;
            }
            let now_ts = unix_now_secs();
            *latest_run_ts = Some(now_ts);
            if let Some(existing) = branch_state.entries.iter_mut().find(|e| e.task_id == task.id) {
                existing.content = final_content;
                existing.ontology_mind = None;
                existing.updated_at = now_ts;
                existing.source_node_id = Some(resolved_leaf_id.clone());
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

            let incremental_turns = collect_incremental_branch_turns(
                &branch_nodes,
                earliest_bookmark,
                &remaining_tasks[0],
                &analyzer_cfg.format_protection,
                &card.name,
                &persona.name,
            );
            if !incremental_turns.is_empty() {
                let lore_context = build_character_lore_context(
                    &card,
                    &worldbooks,
                    &incremental_turns,
                    MAX_PERSONA_LORE_CONTEXT_CHARS,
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
                let mut sampling = crate::domain::stage::SamplingParams::default();
                sampling.temperature = Some(0.45);
                sampling.max_tokens = Some(4096);

                match Self::invoke_persona_analyzer_llm(
                    &session,
                    config,
                    &client,
                    &primary_provider,
                    &model_name,
                    &ontology_messages,
                    &sampling,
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

                let incremental_turns = collect_incremental_branch_turns(
                    &branch_nodes,
                    earliest_bookmark,
                    &deep_tasks[0],
                    &analyzer_cfg.format_protection,
                    &card.name,
                    &persona.name,
                );
                if !incremental_turns.is_empty() {
                    let lore_context = build_character_lore_context(
                        &card,
                        &worldbooks,
                        &incremental_turns,
                        MAX_PERSONA_LORE_CONTEXT_CHARS,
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
                    let mut sampling = crate::domain::stage::SamplingParams::default();
                    sampling.temperature = Some(0.35);
                    sampling.max_tokens = Some(4096);

                    match Self::invoke_persona_analyzer_llm(
                        &session,
                        config,
                        &client,
                        &primary_provider,
                        &model_name,
                        &combined_messages,
                        &sampling,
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

        for task in &remaining_tasks {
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
            let effective_bookmark = if !due_only && raw_bookmark == Some(resolved_leaf_id.as_str())
            {
                None
            } else {
                raw_bookmark
            };

            let incremental_turns = collect_incremental_branch_turns(
                &branch_nodes,
                effective_bookmark,
                task,
                &analyzer_cfg.format_protection,
                &card.name,
                &persona.name,
            );
            if incremental_turns.is_empty() {
                continue;
            }

            let lore_context = build_character_lore_context(
                &card,
                &worldbooks,
                &incremental_turns,
                MAX_PERSONA_LORE_CONTEXT_CHARS,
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
            let mut sampling = crate::domain::stage::SamplingParams::default();
            sampling.temperature = Some(0.35);
            sampling.max_tokens = Some(4096);

            let clean_text = match Self::invoke_persona_analyzer_llm(
                &session,
                config,
                &client,
                &primary_provider,
                &model_name,
                &messages,
                &sampling,
            )
            .await
            {
                Ok(text) => text,
                Err(err) => {
                    let msg = err.to_string();
                    // Preserve any already-completed entries & bookmarks while recording `last_error`.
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
            };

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
        // (guarded by source-node fingerprint and descendant freshness checks) so late runs
        // never overwrite deleted/regenerated nodes or newer descendant states.
        let updated_session = self.persist_persona_deltas_guarded(
            session_id,
            &resolved_leaf_id,
            source_fingerprint,
            &updated_entries,
            &retired_task_ids,
            &completed_bookmarks,
            latest_run_ts,
            None,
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
}
