//! Elaina Native Dynamic Persona Analyzer (RUBY Card & Template Compatible).
//!
//! Provides periodic / manual incremental psychological & relationship dossier analysis
//! on branch-isolated story trees, mechanical anti-cliché sanitization (analyzer output
//! only), idempotent format-protection tag wrapping, and KV-cache-safe `@D2` prompt
//! injection.

use super::*;

pub use crate::domain::stage::{
    apply_format_protection, default_universal_persona_analyzer_config,
    extract_ruby_analyzer_from_card_data, parse_ruby_analyzer_json, parse_ruby_analyzer_json_str,
    sanitize_persona_cliches, TheaterBranchPersonaState, TheaterPersonaAnalyzerConfig,
    TheaterPersonaAnalyzerTask, TheaterPersonaDossierEntry, TheaterPersonaFormatProtection,
};

const MAX_INCREMENTAL_FLOORS: usize = 20;
const MAX_INCREMENTAL_CHARS: usize = 14_000;

fn unix_now_secs() -> u64 {
    Utc::now().timestamp().max(0) as u64
}

/// Determine which enabled non-`manual_only` tasks are due on the active branch.
///
/// Uses 1-based cycle position `((ai_turn_count - 1) % cycle_length) + 1`, with
/// missed-floor catch-up whenever `task_bookmarks[task.id]` fell behind a scheduled
/// floor on this branch. Never re-triggers on the exact same leaf node.
pub(crate) fn select_due_tasks(
    config: &TheaterPersonaAnalyzerConfig,
    branch_nodes: &[TheaterStoryNode],
    state: &TheaterBranchPersonaState,
) -> Vec<TheaterPersonaAnalyzerTask> {
    let ai_turn_count = branch_nodes.len() as u32;
    if ai_turn_count == 0 {
        return Vec::new();
    }
    let active_leaf_id = branch_nodes.last().map(|n| n.id.as_str()).unwrap_or("");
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
            .and_then(|bm| branch_nodes.iter().position(|n| n.id == bm))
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

/// Clean a single turn's prose for persona analysis: strip `<think>`, `<UpdateVariable>`,
/// `<MemoryTableUpdate>`, HTML blocks, format-protection tags, and apply `read_tag_mode`.
pub(crate) fn clean_turn_for_persona_analysis(
    raw: &str,
    task: &TheaterPersonaAnalyzerTask,
    fp: &TheaterPersonaFormatProtection,
) -> String {
    let (no_think, _) = extract_thinking_blocks(raw);
    let mut text = strip_mvu_tags_for_display_and_history(&no_think);
    text = strip_memory_table_tags(&text);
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

/// Collect ONLY incremental active-branch turns strictly after `bookmark_node_id` (capped at 20 floors).
pub(crate) fn collect_incremental_branch_turns(
    branch_nodes: &[TheaterStoryNode],
    bookmark_node_id: Option<&str>,
    task: &TheaterPersonaAnalyzerTask,
    fp: &TheaterPersonaFormatProtection,
    card_name: &str,
    persona_name: &str,
) -> Vec<String> {
    let start_idx = bookmark_node_id
        .and_then(|bm| branch_nodes.iter().position(|n| n.id == bm))
        .map(|i| i + 1)
        .unwrap_or(0);
    let slice = &branch_nodes[start_idx.min(branch_nodes.len())..];
    let window_start = slice.len().saturating_sub(MAX_INCREMENTAL_FLOORS);
    let windowed = &slice[window_start..];
    let floor_base = start_idx + window_start;

    let mut excerpts = Vec::new();
    let mut used_chars = 0usize;
    for (rel_idx, node) in windowed.iter().enumerate() {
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
        if !excerpts.is_empty() && used_chars + len > MAX_INCREMENTAL_CHARS {
            break;
        }
        used_chars += len;
        excerpts.push(combined);
    }
    excerpts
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

fn build_persona_analyzer_messages(
    config: &TheaterPersonaAnalyzerConfig,
    task: &TheaterPersonaAnalyzerTask,
    card: &CharacterCard,
    persona: &UserPersona,
    worldbooks: &[Worldbook],
    branch_state: &TheaterBranchPersonaState,
    latest_stat_data: Option<&Value>,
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

    let mut sys_parts = vec![prompt];
    if config.sanitize_cliches {
        sys_parts.push(
            "【输出风格约束】请严格记录客观心理动向、态度变化、未明说动机与关系状态事实；直接输出结构化档案正文，不要输出思维链或客套寒暄，严禁堆砌感官修辞、抒情比喻或套话。".into(),
        );
    }

    let mut user_sections = Vec::new();
    let card_desc: String = card.description.chars().take(2400).collect();
    if !card_desc.trim().is_empty() {
        user_sections.push(format!("### 角色核心设定（{}）\n{}", card.name, card_desc.trim()));
    }
    if !card.personality.trim().is_empty() {
        let pers: String = card.personality.chars().take(800).collect();
        user_sections.push(format!("### 性格基线\n{}", pers.trim()));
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
        let formatted_content = if header.is_empty() {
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
                score: 1.0,
                matched_by_keyword: keyword_matched,
                matched_by_semantic: false,
                matched_by_recursion: false,
                matched_by_sticky: false,
                constant: is_always_on,
            },
        });
    }
    hits
}

/// Detect third-party API proxy empty-response / HTML error banners (e.g. `<!-- 响应内容为空... --><div><style>...`)
/// so poisoned relay pages are never saved into a branch's Persona Dossier or injected at `@D2`.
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

        let mut catalog = self.lock_catalog();
        let target = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        target.ensure_story_tree();

        if let Some(ruby_cfg) = imported_cfg {
            target.persona_analyzer_config = Some(ruby_cfg);
            if enabled.is_none() {
                target.persona_analyzer_enabled = true;
            }
        } else if init_default {
            target.persona_analyzer_config = Some(default_universal_persona_analyzer_config());
            if enabled.is_none() {
                target.persona_analyzer_enabled = true;
            }
        } else if let Some(next_cfg) = config {
            target.persona_analyzer_config = Some(next_cfg);
        }

        if let Some(flag) = enabled {
            target.persona_analyzer_enabled = flag;
            if flag && target.persona_analyzer_config.is_none() {
                target.persona_analyzer_config = Some(default_universal_persona_analyzer_config());
            }
        }

        target.updated_at = Utc::now().to_rfc3339();
        let cloned = target.clone();
        self.save_single_session(&catalog, session_id)?;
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
        let target = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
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
            }
            if let Some(c) = content {
                entry.content = c;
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
        let cloned = target.clone();
        self.save_single_session(&catalog, session_id)?;
        Ok(cloned)
    }

    fn resolve_persona_analyzer_client_and_model(
        session: &TheaterSession,
        analyzer_cfg: &TheaterPersonaAnalyzerConfig,
        config: &RuntimeConfig,
    ) -> Result<(crate::infra::providers::openai_compat_client::OpenAiCompatClient, String)> {
        let clients = build_clients(config);
        if let Some(prov) = analyzer_cfg
            .provider_override
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Some(client) = clients.get(prov) {
                let model = analyzer_cfg
                    .model_override
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| config.reason_primary.model.clone());
                return Ok((client.clone(), model));
            }
        }
        Self::resolve_summary_client_and_model(session, config)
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
            let session_idx = catalog
                .sessions
                .iter()
                .position(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            let card_id = catalog.sessions[session_idx].card_id.clone();
            let card_ruby_cfg = catalog
                .cards
                .iter()
                .find(|c| c.id == card_id)
                .and_then(|c| c.ruby_analyzer_config.clone());

            let mut synced_card_cfg = false;
            let resolved_cfg = {
                let session = &mut catalog.sessions[session_idx];
                if session.persona_analyzer_config.is_none() {
                    if let Some(cfg) = card_ruby_cfg.clone() {
                        session.persona_analyzer_config = Some(cfg);
                        session.persona_analyzer_enabled = true;
                        session.updated_at = Utc::now().to_rfc3339();
                        synced_card_cfg = true;
                    }
                }
                session
                    .persona_analyzer_config
                    .clone()
                    .or(card_ruby_cfg)
                    .unwrap_or_else(default_universal_persona_analyzer_config)
            };
            if synced_card_cfg {
                let _ = self.save_single_session(&catalog, session_id);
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

        let (session, card, persona, worldbooks, branch_nodes, leaf_id, analyzer_cfg, mut branch_state) =
            {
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
                let branch_nodes = session.path_to_node(leaf_id.as_deref());
                let branch_state = session.resolve_branch_persona_state(leaf_id.as_deref());
                let session_cfg = session.persona_analyzer_config.clone();
                let session_clone = session.clone();
                let card = catalog
                    .cards
                    .iter()
                    .find(|c| c.id == session_clone.card_id)
                    .cloned()
                    .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
                let cfg = session_cfg
                    .or_else(|| card.ruby_analyzer_config.clone())
                    .unwrap_or_else(default_universal_persona_analyzer_config);
                let persona = resolve_effective_persona(&catalog, Some(&session_clone));
                let worldbooks = collect_active_worldbooks(&catalog, &session_clone, Some(&card));
                (
                    session_clone,
                    card,
                    persona,
                    worldbooks,
                    branch_nodes,
                    leaf_id,
                    cfg,
                    branch_state,
                )
            };

        if branch_nodes.is_empty() {
            return Err(AppError::Parse("当前篇章尚无可供分析的剧情节点。".into()));
        }
        let resolved_leaf_id = leaf_id.unwrap_or_else(|| branch_nodes.last().unwrap().id.clone());

        let tasks_to_run: Vec<TheaterPersonaAnalyzerTask> = if let Some(tid) = single_task_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            analyzer_cfg
                .tasks
                .iter()
                .filter(|t| t.id == tid)
                .cloned()
                .collect()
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
                "session": session,
                "ranCount": 0,
                "updatedEntries": [],
            }));
        }

        let (client, model_name) =
            match Self::resolve_persona_analyzer_client_and_model(&session, &analyzer_cfg, config) {
                Ok(pair) => pair,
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

        let mut updated_entries: Vec<TheaterPersonaDossierEntry> = Vec::new();
        let mut completed_bookmarks: Vec<(String, String)> = Vec::new();
        let mut latest_run_ts: Option<u64> = None;
        let mut ran_count = 0usize;

        for task in &tasks_to_run {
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

            let messages = build_persona_analyzer_messages(
                &analyzer_cfg,
                task,
                &card,
                &persona,
                &worldbooks,
                &branch_state,
                latest_stat_data,
                &incremental_turns,
            );
            let thinking = None;
            let mut sampling = crate::domain::stage::SamplingParams::default();
            sampling.temperature = Some(0.35);
            sampling.max_tokens = Some(4096);

            let reply = match client
                .chat_raw_messages_once(&model_name, &messages, Some(&sampling), thinking)
                .await
            {
                Ok(r) => r,
                Err(err) => {
                    let msg = err.to_string();
                    let mut catalog = self.lock_catalog();
                    if let Some(target) = catalog.sessions.iter_mut().find(|s| s.id == session_id) {
                        let mut latest_state =
                            target.resolve_branch_persona_state(Some(resolved_leaf_id.as_str()));
                        latest_state.last_error = Some(msg.clone());
                        target.set_branch_persona_state(&resolved_leaf_id, latest_state);
                        let _ = self.save_single_session(&catalog, session_id);
                    }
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

            let sanitized = sanitize_output(&reply.content, SanitizeProfile::SidecarPlainText);
            if let Some(err_kind) = sanitized.proxy_error {
                let msg = err_kind.sidecar_message().to_string();
                let mut catalog = self.lock_catalog();
                if let Some(target) = catalog.sessions.iter_mut().find(|s| s.id == session_id) {
                    let mut latest_state =
                        target.resolve_branch_persona_state(Some(resolved_leaf_id.as_str()));
                    latest_state.last_error = Some(msg.clone());
                    target.set_branch_persona_state(&resolved_leaf_id, latest_state);
                    let _ = self.save_single_session(&catalog, session_id);
                }
                emit_persona_analyzer_event(
                    event_bus,
                    session_id,
                    "error",
                    Some(&task.display_name),
                    Some(&msg),
                );
                return Err(AppError::Other(msg));
            }
            let (final_content, sanitized_hits) = if analyzer_cfg.sanitize_cliches {
                sanitize_persona_cliches(&sanitized.clean_text)
            } else {
                (sanitized.clean_text.trim().to_string(), 0)
            };
            if final_content.trim().is_empty() {
                continue;
            }

            let now_ts = unix_now_secs();
            latest_run_ts = Some(now_ts);
            if let Some(existing) = branch_state.entries.iter_mut().find(|e| e.task_id == task.id) {
                existing.content = final_content;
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
            ran_count += 1;
        }

        // Replay per-task deltas under the catalog lock against the LATEST branch persona state
        // (and forward-propagate to concurrently created descendant dossier snapshots) so manual
        // `update_persona_dossier_entry` edits made while the LLM ran are never clobbered.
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
            let replay_deltas = |state: &mut TheaterBranchPersonaState| {
                for delta_entry in &updated_entries {
                    if let Some(existing) = state
                        .entries
                        .iter_mut()
                        .find(|e| e.task_id == delta_entry.task_id)
                    {
                        existing.content = delta_entry.content.clone();
                        existing.updated_at = delta_entry.updated_at;
                        existing.source_node_id = delta_entry.source_node_id.clone();
                        existing.sanitized_hits = delta_entry.sanitized_hits;
                    } else {
                        state.entries.push(delta_entry.clone());
                    }
                }
                for (tid, bmark) in &completed_bookmarks {
                    state.task_bookmarks.insert(tid.clone(), bmark.clone());
                }
                if let Some(ts) = latest_run_ts {
                    state.last_run_at = Some(ts);
                }
                state.last_error = None;
            };

            let mut latest_state =
                target.resolve_branch_persona_state(Some(resolved_leaf_id.as_str()));
            replay_deltas(&mut latest_state);
            target.set_branch_persona_state(&resolved_leaf_id, latest_state);

            // Forward-propagate deltas onto any descendant node that already has its own
            // `branch_persona_dossiers` snapshot (e.g. concurrent manual edit on a newer turn).
            let mut descendant_ids: std::collections::HashSet<String> =
                std::collections::HashSet::new();
            let mut queue: std::collections::VecDeque<String> = std::collections::VecDeque::new();
            queue.push_back(resolved_leaf_id.clone());
            while let Some(pid) = queue.pop_front() {
                let children: Vec<String> = target
                    .story_nodes
                    .iter()
                    .filter(|n| n.parent_id.as_deref() == Some(pid.as_str()))
                    .map(|n| n.id.clone())
                    .collect();
                for cid in children {
                    if descendant_ids.insert(cid.clone()) {
                        if let Some(desc_state) = target.branch_persona_dossiers.get_mut(&cid) {
                            replay_deltas(desc_state);
                        }
                        queue.push_back(cid);
                    }
                }
            }

            target.updated_at = Utc::now().to_rfc3339();
            let cloned = target.clone();
            self.save_single_session(&catalog, session_id)?;
            cloned
        };

        emit_persona_analyzer_event(
            event_bus,
            session_id,
            "done",
            tasks_to_run.last().map(|t| t.display_name.as_str()),
            None,
        );

        Ok(json!({
            "ok": true,
            "session": updated_session,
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
        let branch_nodes = updated_session.path_to_node(Some(turn_id));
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
}
