//! Multi-turn SillyTavern-compatible Prompt Assembler and Direct Narrative metadata parser.
//!
//! Assembles true `system` / `user` / `assistant` message arrays from story-tree history,
//! ordered `PromptBlock` slots, `@D` in-chat depth injections, multi-position Worldbook hits,
//! CBS variable expansion, role-merging strategies, and optional Assistant Prefill.

use serde_json::{json, Value};

use crate::domain::stage::{
    CameraCue, CharacterCard, InjectionPosition, LorebookEntry, LorebookHitTrace, LorebookMatch,
    LorebookPosition, OutputProtocolMode, PrefillMode, PresenceLevel, PromptAssemblyTrace,
    PromptRole, PromptTraceMessage, RegexPlacement, RegexScript, RoleMergeStrategy,
    SceneDirective, StageBeat, StageSurface, TheaterPreset, STAGE_BEAT_SCHEMA_ID,
};
use crate::service::performance::cbs_macros::{
    expand_cbs_macros_stateful_with_seq, CbsContext, CbsRuntimeState,
};
use crate::service::performance::ejs_template::EjsEvalSession;
use crate::service::performance::history_rag::RecalledHistoryExcerpt;
use crate::service::performance::memory_table::{
    build_memory_table_update_protocol, format_memory_tables_for_prompt, strip_memory_table_tags,
    TheaterMemoryTable,
};
use crate::service::performance::mvu_engine::strip_mvu_tags_for_display_and_history;
use crate::service::performance::regex_engine::{
    apply_regex_scripts, apply_regex_scripts_with_context,
};
use crate::service::performance::scene_compiler::clean_opening_speech_text;
/// Estimate real BPE token count using cached `tiktoken_rs` (`o200k_base` via `gpt-4o`),
/// falling back to a conservative UTF-8 char estimate only for oversized >128 KiB single blobs.
pub fn estimate_prompt_tokens(text: &str) -> usize {
    if text.is_empty() {
        return 0;
    }
    if text.len() > 131_072 {
        return (text.chars().count() / 2).max(1);
    }
    static BPE: std::sync::LazyLock<Option<&'static tiktoken_rs::CoreBPE>> =
        std::sync::LazyLock::new(|| tiktoken_rs::bpe_for_model("gpt-4o").ok());
    match *BPE {
        Some(bpe) => bpe.count_ordinary(text),
        None => ((text.chars().count() as f64) / 2.1).ceil() as usize,
    }
}

#[derive(Debug, Clone)]
pub struct AttributedLoreHit {
    pub worldbook_name: String,
    pub hit: LorebookMatch,
}

#[derive(Debug, Clone)]
pub struct HistoryTurnPair {
    pub node_id: Option<String>,
    pub user_text: Option<String>,
    pub assistant_text: String,
}

#[derive(Debug, Clone)]
pub struct AssembledPrompt {
    pub messages: Vec<Value>,
    pub trace: PromptAssemblyTrace,
    pub prefill_prefix: String,
    pub next_history_window_anchor_node_id: Option<String>,
}

struct DraftMessage {
    role: PromptRole,
    source: String,
    content: String,
}

struct DepthInjection {
    depth: usize,
    order: i32,
    role: PromptRole,
    source: String,
    content: String,
}

pub struct PromptAssemblyInput<'a> {
    pub preset: &'a TheaterPreset,
    pub card: &'a CharacterCard,
    pub history: &'a [HistoryTurnPair],
    pub current_user_text: &'a str,
    pub lore_hits: &'a [AttributedLoreHit],
    pub companion_facts: &'a [String],
    pub stage_state_note: &'a str,
    pub voice_lang: &'a str,
    pub regex_scripts: &'a [RegexScript],
    pub user_persona_name: &'a str,
    pub user_persona_description: &'a str,
    pub story_summary: &'a str,
    pub author_note: &'a str,
    pub author_note_depth: usize,
    pub author_note_role: PromptRole,
    pub prune_old_status_blocks: bool,
    pub keep_recent_status_turns: usize,
    pub hidden_archived_turns: usize,
    pub stat_data: Option<&'a Value>,
    pub all_lorebook_entries: &'a [LorebookEntry],
    pub all_lorebook_book_names: &'a [String],
    pub guided_instruction: Option<&'a str>,
    pub memory_tables: &'a [TheaterMemoryTable],
    pub memory_table_enabled: bool,
    pub memory_table_auto_extract: bool,
    pub recalled_memories: &'a [RecalledHistoryExcerpt],
    pub inject_typography_guide: bool,
    pub history_window_anchor_node_id: Option<&'a str>,
    pub sink_green_light_to_tail: bool,
}

/// Resolve effective lorebook placement for prompt assembly.
/// When `sink_green_light_to_tail` is `true`, non-constant (`!hit.constant`) green-light entries
/// placed at `BeforeChar` or `AfterChar` sink to `@D1` (right before the current user turn, after
/// all cached history) so the leading `System` prefix stays 100% static for KV Cache preservation.
pub fn effective_lorebook_placement(
    hit: &LorebookMatch,
    sink_green_light_to_tail: bool,
) -> (LorebookPosition, usize) {
    if sink_green_light_to_tail
        && !hit.constant
        && matches!(
            hit.position,
            LorebookPosition::BeforeChar | LorebookPosition::AfterChar
        )
    {
        (LorebookPosition::AtDepth, 1)
    } else {
        (hit.position, hit.depth)
    }
}

fn is_box_drawing_char(ch: char) -> bool {
    matches!(ch, '\u{2500}'..='\u{257F}' | '¦' | '｜')
}

fn looks_like_status_panel_body(body: &str) -> bool {
    let mut box_lines = 0usize;
    let mut kv_lines = 0usize;
    let mut code_lines = 0usize;
    let mut non_border_lines = 0usize;

    for raw_line in body.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let box_count = trimmed.chars().filter(|&c| is_box_drawing_char(c)).count();
        let starts_or_ends_pipe = trimmed.starts_with('│')
            || trimmed.starts_with('┃')
            || trimmed.starts_with('║')
            || trimmed.starts_with('¦')
            || trimmed.ends_with('│')
            || trimmed.ends_with('┃')
            || trimmed.ends_with('║')
            || trimmed.ends_with('¦');
        if box_count >= 2 || starts_or_ends_pipe {
            box_lines += 1;
        }

        let inner = trimmed
            .trim_matches(|c: char| is_box_drawing_char(c) || c.is_whitespace())
            .trim();
        if inner.is_empty() || inner.chars().all(|c| matches!(c, '-' | '=' | '_' | '*' | '#' | '~' | '·')) {
            continue;
        }
        non_border_lines += 1;

        let lower = inner.to_ascii_lowercase();
        if lower.starts_with("fn ")
            || lower.starts_with("pub fn ")
            || lower.starts_with("def ")
            || lower.starts_with("class ")
            || lower.starts_with("const ")
            || lower.starts_with("let ")
            || lower.starts_with("import ")
            || lower.starts_with("return ")
            || lower.starts_with("function ")
            || lower.starts_with("#include")
            || inner.contains("=>")
            || inner.ends_with(';')
            || inner.ends_with('{')
        {
            code_lines += 1;
            continue;
        }

        if let Some(colon_idx) = inner.find(':').or_else(|| inner.find('：')) {
            let key = inner[..colon_idx].trim();
            let key_chars = key.chars().count();
            if (1..=32).contains(&key_chars)
                && !key.contains('{')
                && !key.contains('}')
                && !key.contains("::")
                && !key.contains("//")
                && !key.contains("http")
            {
                kv_lines += 1;
            }
        }
    }

    if code_lines >= 2 && box_lines < 3 {
        return false;
    }
    if box_lines >= 3 && non_border_lines >= 2 && (kv_lines >= 1 || body.contains('✦') || body.contains("状态")) {
        return true;
    }
    kv_lines >= 3 && code_lines == 0
}

fn strip_unfenced_box_status_blocks(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return String::new();
    }
    let mut keep = vec![true; lines.len()];
    let mut i = 0usize;
    while i < lines.len() {
        let t = lines[i].trim();
        let is_top_border = (t.starts_with('┌') || t.starts_with('╭') || t.starts_with('╔'))
            && t.chars().filter(|&c| is_box_drawing_char(c)).count() >= 4;
        if !is_top_border {
            i += 1;
            continue;
        }
        // Scan forward while lines belong to the box frame or short blank gaps between stacked boxes
        let mut end = i;
        let mut j = i + 1;
        while j < lines.len() {
            let lt = lines[j].trim();
            let has_box = lt.chars().any(is_box_drawing_char);
            let is_kv_in_box = lt.contains(':') || lt.contains('：') || lt.contains('✦');
            if has_box || (lt.is_empty() && j + 1 < lines.len() && lines[j + 1].trim().chars().any(is_box_drawing_char)) {
                end = j;
                j += 1;
            } else if is_kv_in_box && end + 1 == j && j + 1 < lines.len() && lines[j + 1].trim().chars().any(is_box_drawing_char) {
                end = j;
                j += 1;
            } else {
                break;
            }
        }
        if end > i + 1 {
            let slice = lines[i..=end].join("\n");
            if looks_like_status_panel_body(&slice) {
                for slot in &mut keep[i..=end] {
                    *slot = false;
                }
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }

    lines
        .iter()
        .enumerate()
        .filter_map(|(idx, line)| keep[idx].then_some(*line))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Strip `[STATUS]...[/STATUS]`, `<status>...</status>`, `<details>` status panels,
/// ```` ```status...``` ````, bare fenced Unicode box-drawing / KV status blocks,
/// unfenced box-drawing status panels, and trailing `【状态栏】` sections from older
/// historical assistant replies before sending them to the LLM so repeated status cards
/// do not bloat context or confuse numeric continuity.
pub fn strip_status_blocks_for_prompt(prose: &str) -> String {
    static STATUS_PATTERNS: std::sync::OnceLock<Vec<regex::Regex>> = std::sync::OnceLock::new();
    static FENCED_GENERIC_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static MULTI_BLANK_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();

    let patterns = STATUS_PATTERNS.get_or_init(|| {
        [
            r"(?is)\[(?:status|stats|state|statusbar|状态栏|状态)\][\s\S]*?\[/(?:status|stats|state|statusbar|状态栏|状态)\]",
            r"(?is)<(?:status|stats|state|statusbar|状态栏)(?:\s[^>]*)?>[\s\S]*?</(?:status|stats|state|statusbar|状态栏)>",
            r"(?is)<details(?:\s[^>]*)?>\s*<summary(?:\s[^>]*)?>[^<]*(?:状态|属性|面板|档案|status|stats)[^<]*</summary>[\s\S]*?</details>",
            r"(?m)(?:^|\n)\s*【(?:状态栏|当前状态|角色状态|属性状态)】\s*\n(?:[^\n]*[:：][^\n]+\n?){2,}",
            r"(?is)\n?\[(?:status|stats|state|statusbar|状态栏|状态)\][\s\S]*$",
            r"(?is)\n?<(?:status|stats|state|statusbar|状态栏)(?:\s[^>]*)?>[\s\S]*$",
        ]
        .iter()
        .filter_map(|p| regex::Regex::new(p).ok())
        .collect()
    });
    // Strict open/close paired fence scanner so a preceding ```html / ```rust block can never
    // throw subsequent bare ``` status fences out of phase.
    let fenced_generic = FENCED_GENERIC_RE.get_or_init(|| {
        regex::Regex::new(r"(?is)```([^\r\n`]*)\r?\n([\s\S]*?)(?:```|$)")
            .expect("valid fenced status regex")
    });
    let multi_blank = MULTI_BLANK_RE
        .get_or_init(|| regex::Regex::new(r"\n{3,}").expect("valid blank line regex"));

    let mut cleaned = prose.to_string();
    for re in patterns {
        if re.is_match(&cleaned) {
            cleaned = re.replace_all(&cleaned, "").into_owned();
        }
    }
    if cleaned.contains("```") {
        cleaned = fenced_generic
            .replace_all(&cleaned, |caps: &regex::Captures<'_>| {
                let lang = caps
                    .get(1)
                    .map(|m| m.as_str().trim().to_ascii_lowercase())
                    .unwrap_or_default();
                let inner = caps.get(2).map(|m| m.as_str()).unwrap_or("");
                let is_explicit_status = matches!(
                    lang.as_str(),
                    "status" | "stats" | "state" | "statusbar" | "状态栏"
                );
                let is_generic_text = lang.is_empty()
                    || matches!(
                        lang.as_str(),
                        "text" | "txt" | "plain" | "markdown" | "md" | "yaml" | "ascii"
                    );
                if is_explicit_status || (is_generic_text && looks_like_status_panel_body(inner)) {
                    String::new()
                } else {
                    caps.get(0).map(|m| m.as_str()).unwrap_or("").to_string()
                }
            })
            .into_owned();
    }
    if cleaned.chars().any(is_box_drawing_char) {
        cleaned = strip_unfenced_box_status_blocks(&cleaned);
    }
    cleaned = strip_mvu_tags_for_display_and_history(&cleaned);
    cleaned = strip_memory_table_tags(&cleaned);
    multi_blank.replace_all(&cleaned, "\n\n").trim().to_string()
}

pub fn assemble_theater_prompt(
    input: PromptAssemblyInput<'_>,
    cbs_ctx: &CbsContext<'_>,
    cbs_state: &mut CbsRuntimeState<'_>,
) -> AssembledPrompt {
    let preset = input.preset;
    let card = input.card;
    let mut warnings: Vec<String> = Vec::new();
    let mut applied_regex_names: Vec<String> = Vec::new();
    let mut ejs_eval_count: usize = 0;

    let mut ejs_history_messages: Vec<String> = Vec::with_capacity(input.history.len() * 2 + 1);
    for pair in input.history {
        if let Some(u) = pair.user_text.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            ejs_history_messages.push(u.to_string());
        }
        let a = pair.assistant_text.trim();
        if !a.is_empty() {
            ejs_history_messages.push(a.to_string());
        }
    }
    if !input.current_user_text.trim().is_empty() {
        ejs_history_messages.push(input.current_user_text.trim().to_string());
    }

    let ejs_last_user = cbs_state.last_user_message;
    let ejs_last_char = cbs_state.last_char_message;
    let ejs_stat_data = input.stat_data.or(cbs_state.stat_data);
    let ejs_global_vars_snapshot = cbs_state.global_vars.clone();
    let mut ejs_session = EjsEvalSession::new(
        cbs_ctx.char_name,
        cbs_ctx.user_name,
        ejs_last_user,
        ejs_last_char,
        ejs_stat_data,
        &ejs_global_vars_snapshot,
        input.all_lorebook_entries,
        &preset.prompts,
        &ejs_history_messages,
    )
    .with_lorebook_book_names(input.all_lorebook_book_names);
    let mut cbs_roll_seq: usize = 0;

    let mut expand_field = |raw: &str,
                            cbs_state: &mut CbsRuntimeState<'_>,
                            warnings: &mut Vec<String>,
                            ejs_count: &mut usize,
                            roll_seq: &mut usize|
     -> String {
        let after_ejs = if raw.contains("<%") {
            let res = ejs_session.evaluate_with_globals(
                raw,
                cbs_state.local_vars,
                cbs_state.global_vars,
            );
            if res.evaluated {
                *ejs_count += 1;
            }
            warnings.extend(res.warnings);
            res.output
        } else {
            raw.to_string()
        };
        expand_cbs_macros_stateful_with_seq(&after_ejs, cbs_ctx, cbs_state, roll_seq)
    };

    // Pre-partition lorebook hits by effective placement and sort deterministically by
    // `(order, id)` (and `Reverse(depth), order, id` for `@D`) BEFORE expanding EJS/CBS so
    // init entries (e.g. `order = -2` / `0`) always evaluate before entries reading their vars.
    let mut before_lore_items: Vec<&AttributedLoreHit> = Vec::new();
    let mut after_lore_items: Vec<&AttributedLoreHit> = Vec::new();
    let mut depth_lore_items: Vec<(&AttributedLoreHit, usize, bool)> = Vec::new();
    for item in input.lore_hits {
        let (effective_position, effective_depth) =
            effective_lorebook_placement(&item.hit, input.sink_green_light_to_tail);
        let sunk_to_tail = effective_position != item.hit.position;
        match effective_position {
            LorebookPosition::BeforeChar => before_lore_items.push(item),
            LorebookPosition::AfterChar => after_lore_items.push(item),
            LorebookPosition::AtDepth => depth_lore_items.push((item, effective_depth, sunk_to_tail)),
        }
    }
    before_lore_items.sort_by(|a, b| a.hit.order.cmp(&b.hit.order).then_with(|| a.hit.id.cmp(&b.hit.id)));
    after_lore_items.sort_by(|a, b| a.hit.order.cmp(&b.hit.order).then_with(|| a.hit.id.cmp(&b.hit.id)));
    depth_lore_items.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| a.0.hit.order.cmp(&b.0.hit.order))
            .then_with(|| a.0.hit.id.cmp(&b.0.hit.id))
    });

    let mut depth_injections: Vec<DepthInjection> = Vec::new();
    let mut lore_traces: Vec<LorebookHitTrace> = Vec::new();
    let mut cached_lore_before: Option<String> = None;
    let mut cached_lore_after: Option<String> = None;
    let mut cached_persona_desc: Option<String> = None;
    let mut cached_char_post_history: Option<String> = None;

    let lore_reason = |hit: &LorebookMatch| -> String {
        if hit.constant {
            "常驻".to_string()
        } else if hit.matched_by_sticky {
            "粘滞保持 (Sticky)".to_string()
        } else if hit.matched_by_keyword {
            "关键词".to_string()
        } else if hit.matched_by_recursion {
            "递归触发".to_string()
        } else if hit.matched_by_semantic {
            format!("语义 {:.2}", hit.score)
        } else {
            "命中".to_string()
        }
    };

    // Prepare protocol framing block.
    // For user-imported SillyTavern presets (`!preset.builtin` in DirectNarrative mode),
    // preserve token 0 of the preset's own system prompt untouched and avoid injecting
    // conflicting end-of-turn stage tag mandates.
    let protocol_block =
        if preset.builtin || preset.output_mode == OutputProtocolMode::DirectorNdjson {
            build_protocol_instruction(preset.output_mode, &card.name, input.voice_lang)
        } else {
            String::new()
        };

    // Collect pre-history, post-history, and in-chat blocks from preset prompt stack.
    // Marker slots (`worldInfoBefore`, `charDescription`, `worldInfoAfter`, `postHistory`, etc.)
    // are expanded LAZILY in exact `preset.prompts` order so `setvar`/`<% setvar(...) %>`
    // mutations propagate faithfully from earlier blocks into later markers and worldbooks.
    let mut pre_history: Vec<DraftMessage> = Vec::new();
    let mut post_history_rel: Vec<DraftMessage> = Vec::new();
    let mut saw_history_marker = false;
    let mut saw_wi_before = false;
    let mut saw_wi_after = false;
    let mut saw_persona = false;
    let mut saw_post_history = false;

    if !protocol_block.is_empty() {
        pre_history.push(DraftMessage {
            role: PromptRole::System,
            source: match preset.output_mode {
                OutputProtocolMode::DirectNarrative => "演出标签协议（直出模式）".into(),
                OutputProtocolMode::DirectorNdjson => "NDJSON 导演协议".into(),
            },
            content: protocol_block,
        });
    }

    for block in &preset.prompts {
        if !block.enabled {
            continue;
        }
        let ident = block.identifier.as_str();
        if ident == "chatHistory" {
            saw_history_marker = true;
            continue;
        }

        // Imported SillyTavern presets (`!preset.builtin`) author their own XML/Markdown framing
        // around anchor markers (`worldInfoBefore`, `charDescription`, etc.). Only emit synthetic
        // Chinese Markdown headers for Elaina's builtin presets so imported presets stay 100% raw.
        let use_builtin_headers = preset.builtin;
        let resolved_content = match ident {
            "worldInfoBefore" => {
                saw_wi_before = true;
                let lore_before_text = cached_lore_before.get_or_insert_with(|| {
                    let mut parts = Vec::new();
                    for item in &before_lore_items {
                        let expanded = expand_field(
                            &item.hit.content,
                            cbs_state,
                            &mut warnings,
                            &mut ejs_eval_count,
                            &mut cbs_roll_seq,
                        );
                        let wi_rx = apply_regex_scripts_with_context(
                            &expanded,
                            input.regex_scripts,
                            RegexPlacement::WorldInfo,
                            false,
                            None,
                            Some((cbs_ctx, cbs_state, &mut cbs_roll_seq)),
                        );
                        applied_regex_names.extend(wi_rx.applied_names);
                        warnings.extend(wi_rx.warnings);
                        if wi_rx.output.trim().is_empty() {
                            continue;
                        }
                        lore_traces.push(LorebookHitTrace {
                            worldbook_name: item.worldbook_name.clone(),
                            entry_id: item.hit.id.clone(),
                            entry_name: item.hit.name.clone(),
                            position: LorebookPosition::BeforeChar,
                            depth: item.hit.depth,
                            reason: lore_reason(&item.hit),
                            score: item.hit.score,
                            chars: wi_rx.output.chars().count(),
                        });
                        parts.push(wi_rx.output);
                    }
                    parts.join("\n\n")
                });
                if lore_before_text.is_empty() {
                    String::new()
                } else if use_builtin_headers {
                    format!("# 世界观设定（角色前）\n{lore_before_text}")
                } else {
                    lore_before_text.clone()
                }
            }
            "worldInfoAfter" => {
                saw_wi_after = true;
                let lore_after_text = cached_lore_after.get_or_insert_with(|| {
                    let mut parts = Vec::new();
                    for item in &after_lore_items {
                        let expanded = expand_field(
                            &item.hit.content,
                            cbs_state,
                            &mut warnings,
                            &mut ejs_eval_count,
                            &mut cbs_roll_seq,
                        );
                        let wi_rx = apply_regex_scripts_with_context(
                            &expanded,
                            input.regex_scripts,
                            RegexPlacement::WorldInfo,
                            false,
                            None,
                            Some((cbs_ctx, cbs_state, &mut cbs_roll_seq)),
                        );
                        applied_regex_names.extend(wi_rx.applied_names);
                        warnings.extend(wi_rx.warnings);
                        if wi_rx.output.trim().is_empty() {
                            continue;
                        }
                        lore_traces.push(LorebookHitTrace {
                            worldbook_name: item.worldbook_name.clone(),
                            entry_id: item.hit.id.clone(),
                            entry_name: item.hit.name.clone(),
                            position: LorebookPosition::AfterChar,
                            depth: item.hit.depth,
                            reason: lore_reason(&item.hit),
                            score: item.hit.score,
                            chars: wi_rx.output.chars().count(),
                        });
                        parts.push(wi_rx.output);
                    }
                    parts.join("\n\n")
                });
                if lore_after_text.is_empty() {
                    String::new()
                } else if use_builtin_headers {
                    format!("# 世界观设定（命中典籍）\n{lore_after_text}")
                } else {
                    lore_after_text.clone()
                }
            }
            "personaDescription" | "userPersona" => {
                saw_persona = true;
                let expanded_persona = cached_persona_desc.get_or_insert_with(|| {
                    expand_field(
                        input.user_persona_description,
                        cbs_state,
                        &mut warnings,
                        &mut ejs_eval_count,
                        &mut cbs_roll_seq,
                    )
                });
                if expanded_persona.trim().is_empty() {
                    String::new()
                } else if use_builtin_headers {
                    let pname = input.user_persona_name.trim();
                    let label = if pname.is_empty() { cbs_ctx.user_name } else { pname };
                    format!("# 玩家人设档案 · {label}\n{}", expanded_persona.trim())
                } else {
                    expanded_persona.trim().to_string()
                }
            }
            "charDescription" => {
                let char_desc = expand_field(
                    &card.description,
                    cbs_state,
                    &mut warnings,
                    &mut ejs_eval_count,
                    &mut cbs_roll_seq,
                );
                let char_sys = expand_field(
                    &card.system_prompt,
                    cbs_state,
                    &mut warnings,
                    &mut ejs_eval_count,
                    &mut cbs_roll_seq,
                );
                let mut parts = Vec::new();
                if !char_desc.trim().is_empty() {
                    if use_builtin_headers {
                        parts.push(format!("# 角色档案 · {}\n{}", card.name, char_desc.trim()));
                    } else {
                        parts.push(char_desc.trim().to_string());
                    }
                }
                if !char_sys.trim().is_empty() {
                    if use_builtin_headers {
                        parts.push(format!("# 卡片补充设定\n{}", char_sys.trim()));
                    } else {
                        parts.push(char_sys.trim().to_string());
                    }
                }
                parts.join("\n\n")
            }
            "charPersonality" => {
                let char_pers = expand_field(
                    &card.personality,
                    cbs_state,
                    &mut warnings,
                    &mut ejs_eval_count,
                    &mut cbs_roll_seq,
                );
                if char_pers.trim().is_empty() {
                    String::new()
                } else if use_builtin_headers {
                    format!("# 性格特征\n{}", char_pers.trim())
                } else {
                    char_pers.trim().to_string()
                }
            }
            "scenario" => {
                let char_scenario = expand_field(
                    &card.scenario,
                    cbs_state,
                    &mut warnings,
                    &mut ejs_eval_count,
                    &mut cbs_roll_seq,
                );
                if char_scenario.trim().is_empty() {
                    String::new()
                } else if use_builtin_headers {
                    format!("# 场景背景\n{}", char_scenario.trim())
                } else {
                    char_scenario.trim().to_string()
                }
            }
            "dialogueExamples" => {
                let char_examples = expand_field(
                    &card.mes_example,
                    cbs_state,
                    &mut warnings,
                    &mut ejs_eval_count,
                    &mut cbs_roll_seq,
                );
                if char_examples.trim().is_empty() {
                    String::new()
                } else if use_builtin_headers {
                    format!("# 对话文风范例\n{}", char_examples.trim())
                } else {
                    char_examples.trim().to_string()
                }
            }
            "postHistory" => {
                saw_post_history = true;
                let char_post_history = cached_char_post_history.get_or_insert_with(|| {
                    expand_field(
                        &card.post_history_instructions,
                        cbs_state,
                        &mut warnings,
                        &mut ejs_eval_count,
                        &mut cbs_roll_seq,
                    )
                });
                let custom = expand_field(
                    &block.content,
                    cbs_state,
                    &mut warnings,
                    &mut ejs_eval_count,
                    &mut cbs_roll_seq,
                );
                let mut parts = Vec::new();
                if !char_post_history.trim().is_empty() {
                    parts.push(char_post_history.trim().to_string());
                }
                if !custom.trim().is_empty() {
                    parts.push(custom.trim().to_string());
                }
                parts.join("\n\n")
            }
            _ => expand_field(
                &block.content,
                cbs_state,
                &mut warnings,
                &mut ejs_eval_count,
                &mut cbs_roll_seq,
            ),
        };

        if resolved_content.trim().is_empty() {
            continue;
        }

        if block.injection_position == InjectionPosition::InChat {
            depth_injections.push(DepthInjection {
                depth: block.injection_depth,
                order: block.injection_order,
                role: block.role,
                source: format!("预设「{}」@D{}", block.name, block.injection_depth),
                content: resolved_content,
            });
        } else {
            let msg = DraftMessage {
                role: block.role,
                source: block.name.clone(),
                content: resolved_content,
            };
            if saw_history_marker {
                post_history_rel.push(msg);
            } else {
                pre_history.push(msg);
            }
        }
    }

    // Optional user-enabled semantic punctuation guide for imported/external presets that do not
    // ship their own `『』`/`【】` marking instructions. Inserted into the leading static system
    // prefix (before any user/assistant anchors) so cloud Prompt Cache remains stable across turns.
    if input.inject_typography_guide {
        let already_guided = preset.prompts.iter().any(|b| {
            b.enabled
                && (b.identifier == "typography_guide"
                    || b.content.contains("用『』")
                    || b.content.contains("『...』"))
        });
        if !already_guided {
            let guide_msg = DraftMessage {
                role: PromptRole::System,
                source: "墨韵标点排版约定（可选注入）".into(),
                content: "排版约定（与原有叙事及状态栏格式规则并行，切勿破坏任何标签或状态栏）：角色说出口的台词用“”或「」包裹；动作神态与心理描写可用（）或 *斜体*；剧情中的关键物品、道具、法术或专有名词用『』标出；地点或场景切换抬头可用【】单独成行。".into(),
            };
            let insert_idx = pre_history
                .iter()
                .position(|m| m.role != PromptRole::System)
                .unwrap_or(pre_history.len());
            pre_history.insert(insert_idx, guide_msg);
        }
    }

    // Ensure unmatched worldbook sections, player persona, story summary & stage notes are never silently dropped.
    if !saw_persona {
        let expanded_persona = cached_persona_desc.get_or_insert_with(|| {
            expand_field(
                input.user_persona_description,
                cbs_state,
                &mut warnings,
                &mut ejs_eval_count,
                &mut cbs_roll_seq,
            )
        });
        if !expanded_persona.trim().is_empty() {
            let pname = input.user_persona_name.trim();
            let label = if pname.is_empty() { cbs_ctx.user_name } else { pname };
            pre_history.push(DraftMessage {
                role: PromptRole::System,
                source: format!("玩家人设 · {label}"),
                content: if preset.builtin {
                    format!("# 玩家人设档案 · {label}\n{}", expanded_persona.trim())
                } else {
                    expanded_persona.trim().to_string()
                },
            });
        }
    }
    if !saw_wi_before {
        let lore_before_text = cached_lore_before.get_or_insert_with(|| {
            let mut parts = Vec::new();
            for item in &before_lore_items {
                let expanded = expand_field(
                    &item.hit.content,
                    cbs_state,
                    &mut warnings,
                    &mut ejs_eval_count,
                    &mut cbs_roll_seq,
                );
                let wi_rx = apply_regex_scripts_with_context(
                    &expanded,
                    input.regex_scripts,
                    RegexPlacement::WorldInfo,
                    false,
                    None,
                    Some((cbs_ctx, cbs_state, &mut cbs_roll_seq)),
                );
                applied_regex_names.extend(wi_rx.applied_names);
                warnings.extend(wi_rx.warnings);
                if wi_rx.output.trim().is_empty() {
                    continue;
                }
                lore_traces.push(LorebookHitTrace {
                    worldbook_name: item.worldbook_name.clone(),
                    entry_id: item.hit.id.clone(),
                    entry_name: item.hit.name.clone(),
                    position: LorebookPosition::BeforeChar,
                    depth: item.hit.depth,
                    reason: lore_reason(&item.hit),
                    score: item.hit.score,
                    chars: wi_rx.output.chars().count(),
                });
                parts.push(wi_rx.output);
            }
            parts.join("\n\n")
        });
        if !lore_before_text.is_empty() {
            pre_history.push(DraftMessage {
                role: PromptRole::System,
                source: "世界书（角色前）".into(),
                content: if preset.builtin {
                    format!("# 世界观设定\n{lore_before_text}")
                } else {
                    lore_before_text.clone()
                },
            });
        }
    }
    if !saw_wi_after {
        let lore_after_text = cached_lore_after.get_or_insert_with(|| {
            let mut parts = Vec::new();
            for item in &after_lore_items {
                let expanded = expand_field(
                    &item.hit.content,
                    cbs_state,
                    &mut warnings,
                    &mut ejs_eval_count,
                    &mut cbs_roll_seq,
                );
                let wi_rx = apply_regex_scripts_with_context(
                    &expanded,
                    input.regex_scripts,
                    RegexPlacement::WorldInfo,
                    false,
                    None,
                    Some((cbs_ctx, cbs_state, &mut cbs_roll_seq)),
                );
                applied_regex_names.extend(wi_rx.applied_names);
                warnings.extend(wi_rx.warnings);
                if wi_rx.output.trim().is_empty() {
                    continue;
                }
                lore_traces.push(LorebookHitTrace {
                    worldbook_name: item.worldbook_name.clone(),
                    entry_id: item.hit.id.clone(),
                    entry_name: item.hit.name.clone(),
                    position: LorebookPosition::AfterChar,
                    depth: item.hit.depth,
                    reason: lore_reason(&item.hit),
                    score: item.hit.score,
                    chars: wi_rx.output.chars().count(),
                });
                parts.push(wi_rx.output);
            }
            parts.join("\n\n")
        });
        if !lore_after_text.is_empty() {
            pre_history.push(DraftMessage {
                role: PromptRole::System,
                source: "世界书（命中典籍）".into(),
                content: if preset.builtin {
                    format!("# 本轮命中世界书\n{lore_after_text}")
                } else {
                    lore_after_text.clone()
                },
            });
        }
    }
    // Expand `@D` depth-injected lorebook entries in deterministic `(Reverse(depth), order, id)` order
    // after pre-history blocks so variables set in pre-history blocks/worldbooks propagate cleanly.
    for (item, effective_depth, sunk_to_tail) in &depth_lore_items {
        let expanded = expand_field(
            &item.hit.content,
            cbs_state,
            &mut warnings,
            &mut ejs_eval_count,
            &mut cbs_roll_seq,
        );
        let wi_rx = apply_regex_scripts_with_context(
            &expanded,
            input.regex_scripts,
            RegexPlacement::WorldInfo,
            false,
            None,
            Some((cbs_ctx, cbs_state, &mut cbs_roll_seq)),
        );
        applied_regex_names.extend(wi_rx.applied_names);
        warnings.extend(wi_rx.warnings);
        if wi_rx.output.trim().is_empty() {
            continue;
        }
        lore_traces.push(LorebookHitTrace {
            worldbook_name: item.worldbook_name.clone(),
            entry_id: item.hit.id.clone(),
            entry_name: item.hit.name.clone(),
            position: LorebookPosition::AtDepth,
            depth: *effective_depth,
            reason: lore_reason(&item.hit),
            score: item.hit.score,
            chars: wi_rx.output.chars().count(),
        });
        depth_injections.push(DepthInjection {
            depth: *effective_depth,
            order: item.hit.order,
            role: item.hit.role,
            source: if *sunk_to_tail {
                format!("世界书「{}」@D{}（绿灯沉底）", item.hit.name, effective_depth)
            } else {
                format!("世界书「{}」@D{}", item.hit.name, effective_depth)
            },
            content: wi_rx.output,
        });
    }
    if !input.companion_facts.is_empty() {
        let joined = input
            .companion_facts
            .iter()
            .map(|f| format!("- {f}"))
            .collect::<Vec<_>>()
            .join("\n");
        pre_history.push(DraftMessage {
            role: PromptRole::System,
            source: "主伴侣共享记忆".into(),
            content: format!("# 与主伴侣共享的长期记忆参考\n{joined}"),
        });
    }
    // Only inject synthetic `当前舞台状态` for builtin presets or NDJSON director mode;
    // sink it to `@D1` (order 84, right before history RAG `@D1` at 86 and Memory Ledger `@D1` at 88)
    // so per-turn scene/lighting/weather changes never bust the static pre-history + history KV cache.
    if (preset.builtin || preset.output_mode == OutputProtocolMode::DirectorNdjson)
        && !input.stage_state_note.trim().is_empty()
    {
        depth_injections.push(DepthInjection {
            depth: 1,
            order: 84,
            role: PromptRole::System,
            source: "当前舞台状态 (@D1)".into(),
            content: input.stage_state_note.trim().to_string(),
        });
    }
    let expanded_story_summary = expand_field(
        input.story_summary,
        cbs_state,
        &mut warnings,
        &mut ejs_eval_count,
        &mut cbs_roll_seq,
    );
    if !expanded_story_summary.trim().is_empty() {
        pre_history.push(DraftMessage {
            role: PromptRole::System,
            source: "前情提要 (Story Summary)".into(),
            content: format!("# 前情提要（长期剧情摘要）\n{}", expanded_story_summary.trim()),
        });
    }
    if input.memory_table_enabled && !input.memory_tables.is_empty() {
        let md_tables =
            format_memory_tables_for_prompt(input.memory_tables, input.memory_table_auto_extract);
        if !md_tables.trim().is_empty() {
            // Inject at `@D1` (after all historical turns, right before current user turn) so
            // sidecar table updates NEVER invalidate the Prompt Cache prefix of earlier turns
            // while giving the model maximum recency focus on outfits, map exits, and inventory.
            depth_injections.push(DepthInjection {
                depth: 1,
                order: 88,
                role: PromptRole::System,
                source: "结构化记忆表册 (Memory Ledger @D1)".into(),
                content: format!(
                    "# 结构化记忆表册（当前最新场景、地图、人物状态与背包事实，写作时须严格对齐细节）\n{md_tables}"
                ),
            });
        }
        if input.memory_table_auto_extract {
            let proto = build_memory_table_update_protocol(input.memory_tables);
            if !proto.trim().is_empty() {
                depth_injections.push(DepthInjection {
                    depth: 0,
                    order: 92,
                    role: PromptRole::System,
                    source: "记忆表册自动更新协议 @D0".into(),
                    content: proto,
                });
            }
        }
    }
    if !input.recalled_memories.is_empty() {
        let mut lines = Vec::with_capacity(input.recalled_memories.len());
        for item in input.recalled_memories {
            lines.push(format!("[第 {} 幕原文摘录]\n{}", item.chapter_index, item.excerpt.trim()));
        }
        // Sink per-turn history RAG excerpts to `@D1` (order 86, between stage state 84 and
        // Memory Ledger 88) so dynamic RAG hits never invalidate pre-history or history KV cache.
        depth_injections.push(DepthInjection {
            depth: 1,
            order: 86,
            role: PromptRole::System,
            source: format!("远古剧情精准召回 (RAG · {} 段 @D1)", input.recalled_memories.len()),
            content: format!(
                "# 远古剧情精准召回（当前时间线历史原文片段，供细节核对）\n{}",
                lines.join("\n\n")
            ),
        });
        applied_regex_names.push(format!(
            "历史精准召回 (RAG · {} 段)",
            input.recalled_memories.len()
        ));
    }
    let expanded_author_note = expand_field(
        input.author_note,
        cbs_state,
        &mut warnings,
        &mut ejs_eval_count,
        &mut cbs_roll_seq,
    );
    if !expanded_author_note.trim().is_empty() {
        depth_injections.push(DepthInjection {
            depth: input.author_note_depth,
            order: 85,
            role: input.author_note_role,
            source: format!("作者注释 (@D{})", input.author_note_depth),
            content: format!("[Author's Note]\n{}", expanded_author_note.trim()),
        });
    }
    if !saw_post_history {
        let char_post_history = cached_char_post_history.get_or_insert_with(|| {
            expand_field(
                &card.post_history_instructions,
                cbs_state,
                &mut warnings,
                &mut ejs_eval_count,
                &mut cbs_roll_seq,
            )
        });
        if !char_post_history.trim().is_empty() {
            depth_injections.push(DepthInjection {
                depth: 0,
                order: 95,
                role: PromptRole::System,
                source: "角色卡 Post-History @D0".into(),
                content: char_post_history.clone(),
            });
        }
    }
    if let Some(raw_guide) = input
        .guided_instruction
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let expanded_guide = expand_field(
            raw_guide,
            cbs_state,
            &mut warnings,
            &mut ejs_eval_count,
            &mut cbs_roll_seq,
        );
        if !expanded_guide.trim().is_empty() {
            depth_injections.push(DepthInjection {
                depth: 0,
                order: 99,
                role: PromptRole::System,
                source: "本轮导演引导 (Guided OOC @D0)".into(),
                content: format!(
                    "[本轮导演引导 · 仅对当前这一幕生效，请自然融入叙事，切勿在正文中直接提及本指令]\n{}",
                    expanded_guide.trim()
                ),
            });
        }
    }

    // Apply UserInput regex scripts (at exact ST depth = 0) & CBS macros to current user text.
    let user_rx = apply_regex_scripts_with_context(
        input.current_user_text,
        input.regex_scripts,
        RegexPlacement::UserInput,
        false,
        Some(0),
        Some((cbs_ctx, cbs_state, &mut cbs_roll_seq)),
    );
    applied_regex_names.extend(user_rx.applied_names);
    warnings.extend(user_rx.warnings);
    let effective_user_text = expand_cbs_macros_stateful_with_seq(
        &user_rx.output,
        cbs_ctx,
        cbs_state,
        &mut cbs_roll_seq,
    );

    // Real BPE token-aware budget calculation for history messages (removes 5x CJK/Latin distortion).
    let fixed_tokens: usize = pre_history
        .iter()
        .chain(post_history_rel.iter())
        .map(|m| estimate_prompt_tokens(&m.content).saturating_add(4))
        .sum::<usize>()
        + depth_injections
            .iter()
            .map(|d| estimate_prompt_tokens(&d.content).saturating_add(4))
            .sum::<usize>()
        + estimate_prompt_tokens(&effective_user_text).saturating_add(4);
    let context_budget_tokens = (preset.sampling.context_budget_chars.max(4_000) / 3).max(1_024);
    let output_reserve_tokens =
        compute_output_reserve_tokens(preset.sampling.max_tokens, context_budget_tokens);
    let history_token_budget = context_budget_tokens
        .saturating_sub(fixed_tokens)
        .saturating_sub(output_reserve_tokens);

    // Stride Eviction windowing over multi-turn chat history (preserves KV Cache prefix across turns):
    // 1. If `history_window_anchor_node_id` exists in `input.history`, start from that anchor.
    // 2. If the suffix from that anchor fits within `history_token_budget`, keep that exact anchor
    //    so turns purely append to the tail.
    // 3. Only when the suffix (or full history) exceeds `history_token_budget`, drop a batch of
    //    oldest turns so the remaining history sits at `<= 82%` of `history_token_budget` (keeping
    //    at least the most recent 2 turns unless 2 turns exceed 100% budget; always keeping >= 1).
    struct RenderedHistoryTurn {
        node_id: Option<String>,
        msgs: Vec<DraftMessage>,
        tokens: usize,
        pruned_status: bool,
        applied_regex_names: Vec<String>,
        warnings: Vec<String>,
    }

    let total_history_len = input.history.len();
    let anchor_idx = input
        .history_window_anchor_node_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|anchor| {
            input
                .history
                .iter()
                .position(|pair| pair.node_id.as_deref() == Some(anchor))
        });
    let candidate_start = anchor_idx.unwrap_or(0);

    // Compute exact per-message SillyTavern depth (`depth = (chat.len() - 1) - msg_idx`):
    // current user message = 0, latest AI reply = 1, previous user = 2, 2nd-latest AI = 3, ...
    let candidate_slice = &input.history[candidate_start..];
    let mut msg_depths: Vec<(Option<usize>, Option<usize>)> =
        vec![(None, None); candidate_slice.len()];
    let mut running_depth: usize = if effective_user_text.trim().is_empty() {
        0
    } else {
        1
    };
    for offset in (0..candidate_slice.len()).rev() {
        let pair = &candidate_slice[offset];
        let has_ai = !pair.assistant_text.trim().is_empty();
        let has_user = pair
            .user_text
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());
        let ai_depth = if has_ai {
            let d = running_depth;
            running_depth += 1;
            Some(d)
        } else {
            None
        };
        let user_depth = if has_user {
            let d = running_depth;
            running_depth += 1;
            Some(d)
        } else {
            None
        };
        msg_depths[offset] = (user_depth, ai_depth);
    }

    let mut rendered_turns: Vec<RenderedHistoryTurn> =
        Vec::with_capacity(candidate_slice.len());
    for (offset, pair) in candidate_slice.iter().enumerate() {
        let orig_idx = candidate_start + offset;
        let rev_idx = total_history_len.saturating_sub(1 + orig_idx);
        let (user_st_depth, ai_st_depth) = msg_depths[offset];
        let mut turn_msgs = Vec::new();
        let mut turn_regex_names = Vec::new();
        let mut turn_warnings = Vec::new();
        let mut pruned_status = false;

        if let Some(u) = pair.user_text.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let rx = apply_regex_scripts_with_context(
                u,
                input.regex_scripts,
                RegexPlacement::UserInput,
                false,
                user_st_depth,
                Some((cbs_ctx, cbs_state, &mut cbs_roll_seq)),
            );
            turn_regex_names.extend(rx.applied_names);
            turn_warnings.extend(rx.warnings);
            turn_msgs.push(DraftMessage {
                role: PromptRole::User,
                source: format!("历史玩家 #{rev_idx}"),
                content: rx.output,
            });
        }
        let assistant_trimmed = pair.assistant_text.trim();
        if !assistant_trimmed.is_empty() {
            let candidate_text = if input.prune_old_status_blocks
                && rev_idx >= input.keep_recent_status_turns
            {
                let stripped = strip_status_blocks_for_prompt(assistant_trimmed);
                if stripped.len() < assistant_trimmed.len() && !stripped.is_empty() {
                    pruned_status = true;
                    stripped
                } else {
                    assistant_trimmed.to_string()
                }
            } else {
                assistant_trimmed.to_string()
            };
            let rx = apply_regex_scripts_with_context(
                &candidate_text,
                input.regex_scripts,
                RegexPlacement::AiOutput,
                false,
                ai_st_depth,
                Some((cbs_ctx, cbs_state, &mut cbs_roll_seq)),
            );
            turn_regex_names.extend(rx.applied_names);
            turn_warnings.extend(rx.warnings);
            turn_msgs.push(DraftMessage {
                role: PromptRole::Assistant,
                source: format!("历史角色 #{rev_idx}"),
                content: rx.output,
            });
        }
        let turn_tokens: usize = turn_msgs
            .iter()
            .map(|m| estimate_prompt_tokens(&m.content).saturating_add(4))
            .sum();
        rendered_turns.push(RenderedHistoryTurn {
            node_id: pair.node_id.clone(),
            msgs: turn_msgs,
            tokens: turn_tokens,
            pruned_status,
            applied_regex_names: turn_regex_names,
            warnings: turn_warnings,
        });
    }

    let mut remaining_tokens: usize = rendered_turns.iter().map(|t| t.tokens).sum();
    let mut drop_count = 0usize;
    let total_candidates = rendered_turns.len();
    let overflowed = total_candidates > 1 && remaining_tokens > history_token_budget;
    if overflowed {
        let target_tokens = (history_token_budget.saturating_mul(82)) / 100;
        // 1. Satisfy hard token budget while keeping at least the newest 1 turn.
        while total_candidates - drop_count > 1 && remaining_tokens > history_token_budget {
            remaining_tokens = remaining_tokens.saturating_sub(rendered_turns[drop_count].tokens);
            drop_count += 1;
        }
        // 2. Stride batch eviction: drop additional oldest turns until remaining sits at
        //    <= 82% of `history_token_budget` (while keeping at least the newest 2 turns).
        while total_candidates - drop_count > 2 && remaining_tokens > target_tokens {
            remaining_tokens = remaining_tokens.saturating_sub(rendered_turns[drop_count].tokens);
            drop_count += 1;
        }
    }

    let mut selected_history: Vec<DraftMessage> = Vec::new();
    let mut history_turns_included = 0usize;
    let mut pruned_status_turns = 0usize;
    let mut first_retained_node_id: Option<String> = None;

    for turn in rendered_turns.into_iter().skip(drop_count) {
        if history_turns_included == 0 {
            first_retained_node_id = turn.node_id.clone();
        }
        if turn.pruned_status {
            pruned_status_turns += 1;
        }
        applied_regex_names.extend(turn.applied_regex_names);
        warnings.extend(turn.warnings);
        selected_history.extend(turn.msgs);
        history_turns_included += 1;
    }
    let next_history_window_anchor_node_id = if overflowed || anchor_idx.is_some() {
        first_retained_node_id
    } else {
        None
    };
    if input.hidden_archived_turns > 0 {
        applied_regex_names.push(format!("卷宗归档隐藏 ({} 幕)", input.hidden_archived_turns));
    }
    if pruned_status_turns > 0 {
        applied_regex_names.push(format!("旧状态块减脂 ({} 轮)", pruned_status_turns));
    }

    // Append current user turn
    if !effective_user_text.trim().is_empty() {
        selected_history.push(DraftMessage {
            role: PromptRole::User,
            source: "当前玩家输入".into(),
            content: effective_user_text,
        });
    }

    // Apply `@D` in-chat depth injections onto `selected_history`
    // Depth 0 = after the latest message; depth K = K messages before the end.
    depth_injections.sort_by(|a, b| a.depth.cmp(&b.depth).then_with(|| a.order.cmp(&b.order)));
    // Insert from largest depth to smallest so lower-depth offsets remain exact,
    // or compute insertion slots before materializing.
    let base_len = selected_history.len();
    let mut bucket_at_slot: Vec<Vec<DraftMessage>> = (0..=base_len).map(|_| Vec::new()).collect();
    for inj in depth_injections {
        let slot = base_len.saturating_sub(inj.depth);
        bucket_at_slot[slot].push(DraftMessage {
            role: inj.role,
            source: inj.source,
            content: inj.content,
        });
    }
    let mut chat_with_injections: Vec<DraftMessage> = Vec::with_capacity(base_len + 8);
    for idx in 0..base_len {
        chat_with_injections.append(&mut bucket_at_slot[idx]);
        chat_with_injections.push(selected_history.remove(0));
    }
    chat_with_injections.append(&mut bucket_at_slot[base_len]);

    // Combine pre_history + chat_with_injections + post_history_rel
    let mut combined: Vec<DraftMessage> = Vec::new();
    combined.append(&mut pre_history);
    combined.append(&mut chat_with_injections);
    combined.append(&mut post_history_rel);

    // Optional Assistant Prefill
    let expanded_prefill = expand_field(
        &preset.assistant_prefill,
        cbs_state,
        &mut warnings,
        &mut ejs_eval_count,
        &mut cbs_roll_seq,
    );
    let mut prefill_prefix = String::new();
    if !expanded_prefill.trim().is_empty() {
        match preset.prefill_mode {
            PrefillMode::Disabled => {}
            PrefillMode::AssistantMessage => {
                prefill_prefix = expanded_prefill.clone();
                combined.push(DraftMessage {
                    role: PromptRole::Assistant,
                    source: "Assistant Prefill".into(),
                    content: expanded_prefill,
                });
            }
            PrefillMode::FallbackUserHint => {
                combined.push(DraftMessage {
                    role: PromptRole::User,
                    source: "Prefill 续写引导".into(),
                    content: format!(
                        "（请紧接以下开头自然续写本轮正文，保持衔接顺畅）\n{expanded_prefill}"
                    ),
                });
            }
        }
    }

    // Apply role merge strategy
    let mut merged = apply_role_merge(combined, preset.role_merge);

    // Apply legacy prompt-wide `PromptOnly` regex scripts across outgoing messages.
    // (`WorldInfo` placement=5 scripts run exclusively on worldbook entries above so scripts with
    // `placement: [UserInput, AiOutput, WorldInfo]` never double-execute on chat turns.)
    let has_prompt_only_scripts = input.regex_scripts.iter().any(|s| {
        s.enabled
            && !s.find_regex.trim().is_empty()
            && s.placement.contains(&RegexPlacement::PromptOnly)
            && (!s.markdown_only || s.prompt_only)
    });
    if has_prompt_only_scripts {
        let total_merged = merged.len();
        for (idx, msg) in merged.iter_mut().enumerate() {
            let msg_depth = if msg.role == PromptRole::System {
                None
            } else {
                Some(total_merged.saturating_sub(1 + idx))
            };
            let rx = apply_regex_scripts_with_context(
                &msg.content,
                input.regex_scripts,
                RegexPlacement::PromptOnly,
                false,
                msg_depth,
                Some((cbs_ctx, cbs_state, &mut cbs_roll_seq)),
            );
            msg.content = rx.output;
            applied_regex_names.extend(rx.applied_names);
            warnings.extend(rx.warnings);
        }
    }

    let total_chars: usize = merged.iter().map(|m| m.content.chars().count()).sum();
    let estimated_tokens: usize = merged
        .iter()
        .map(|m| estimate_prompt_tokens(&m.content).saturating_add(4))
        .sum();
    let messages: Vec<Value> = merged
        .iter()
        .map(|m| {
            json!({
                "role": m.role.as_api_str(),
                "content": m.content,
            })
        })
        .collect();
    let trace_messages: Vec<PromptTraceMessage> = merged
        .into_iter()
        .map(|m| PromptTraceMessage {
            role: m.role.as_api_str().to_string(),
            source: m.source,
            content: m.content,
        })
        .collect();

    if ejs_eval_count > 0 {
        applied_regex_names.push(format!("EJS 提示词模板 ({ejs_eval_count} 处)"));
    }
    applied_regex_names.sort();
    applied_regex_names.dedup();

    let trace = PromptAssemblyTrace {
        preset_id: preset.id.clone(),
        preset_name: preset.name.clone(),
        output_mode: preset.output_mode,
        total_chars,
        estimated_tokens,
        context_budget_tokens,
        history_turns_included,
        lorebook_hits: lore_traces,
        applied_regex_names,
        warnings,
        messages: trace_messages,
    };

    AssembledPrompt {
        messages,
        trace,
        prefill_prefix,
        next_history_window_anchor_node_id,
    }
}

/// Compute bounded output token reserve subtracted from `history_token_budget` so
/// strict relays never overflow total context while presets with huge `max_tokens` (e.g. 65535)
/// never starve input history.
pub fn compute_output_reserve_tokens(
    max_tokens: Option<u32>,
    context_budget_tokens: usize,
) -> usize {
    (max_tokens.unwrap_or(2_048) as usize)
        .clamp(1_024, 8_192)
        .min(context_budget_tokens / 4)
}

fn build_protocol_instruction(
    mode: OutputProtocolMode,
    char_name: &str,
    voice_lang: &str,
) -> String {
    match mode {
        OutputProtocolMode::DirectNarrative => format!(
            "# 舞台直出协议\n\
             请直接输出自然、流畅的中文小说正文与角色对白（完全支持 Markdown、颜色标签与角色卡约定的状态栏，无需包裹 JSON）。\n\
             在全部正文及状态栏写完后，请在最后另起一行附带一段极简舞台标签（不会展示给读者，仅用于驱动立绘与氛围）：\n\
             <stage mood=\"gentle|happy|surprised|shy|sad|angry|calm|teasing\" camera=\"focus_speaker|wide|close_up|center\" scene=\"可选英文场景标签\" lighting=\"可选光影\" bgm=\"可选氛围\"/>"
        ),
        OutputProtocolMode::DirectorNdjson => format!(
            "你是多模态视觉小说剧场的演出导演与角色扮演引擎。\n\
             # 输出协议 (NDJSON)\n\
             请输出 1 到 4 行纯 JSON 对象（每行一个对象，不要 Markdown 代码块）：\n\
             1. 演出节拍对象（按顺序 sequence=1..N，最后一个 finalBeat=true）：\n\
             {{\"type\":\"stage_beat\",\"schemaId\":\"{STAGE_BEAT_SCHEMA_ID}\",\"sequence\":1,\"surface\":\"theater\",\"speakerId\":\"{char_name}\",\"displayText\":\"中文对白或精炼描写\",\"speechText\":\"适合{voice_lang}语音朗读的纯台词（旁白请留空）\",\"speechLanguage\":\"{voice_lang}\",\"emotion\":\"gentle|happy|surprised|shy|sad|angry|calm|teasing\",\"motion\":\"none\",\"pauseAfterMs\":280,\"camera\":\"focus_speaker|wide|close_up|center\",\"finalBeat\":true}}\n\
             - 仅当场景或光影发生明显切换时，在第一个节拍加入 \"sceneDirective\":{{\"sceneTag\":\"english_snake_tag\",\"lighting\":\"warm_lamp\",\"bgmMood\":\"soft_rain\",\"promptHint\":\"empty uninhabited architectural anime background, no people, no characters, ...\",\"generateCg\":false}}。\n\
             2. 可选最后附带一行行动灵感：\n\
             {{\"type\":\"sparks\",\"actions\":[\"选项一\",\"选项二\",\"选项三\"]}}"
        ),
    }
}

fn apply_role_merge(
    mut msgs: Vec<DraftMessage>,
    strategy: RoleMergeStrategy,
) -> Vec<DraftMessage> {
    if msgs.is_empty() || strategy == RoleMergeStrategy::Native {
        return msgs;
    }

    if strategy == RoleMergeStrategy::SingleUser {
        let mut system_parts = Vec::new();
        let mut user_parts = Vec::new();
        let mut passed_leading_system = false;
        for m in msgs {
            if !passed_leading_system && m.role == PromptRole::System {
                if !m.content.trim().is_empty() {
                    system_parts.push(m.content);
                }
            } else {
                passed_leading_system = true;
                if !m.content.trim().is_empty() {
                    let prefix = match m.role {
                        PromptRole::Assistant => "[Assistant]\n",
                        PromptRole::System => "[System]\n",
                        PromptRole::User => "",
                    };
                    user_parts.push(format!("{prefix}{}", m.content));
                }
            }
        }
        let mut out = Vec::new();
        if !system_parts.is_empty() {
            out.push(DraftMessage {
                role: PromptRole::System,
                source: "Single-User System".into(),
                content: system_parts.join("\n\n"),
            });
        }
        if !user_parts.is_empty() {
            out.push(DraftMessage {
                role: PromptRole::User,
                source: "Single-User Folded Prompt".into(),
                content: user_parts.join("\n\n"),
            });
        }
        return out;
    }

    if matches!(
        strategy,
        RoleMergeStrategy::MergeConsecutive | RoleMergeStrategy::StrictAlternating
    ) {
        // Keep leading system messages as system, and convert any subsequent mid-chat /
        // post-history / @D system messages in-place to `user` (matching SillyTavern
        // Semi-Strict / Strict semantics so Gemini/Vertex/Anthropic never hoist them to top).
        let mut passed_leading_system = false;
        for m in &mut msgs {
            if m.role != PromptRole::System {
                passed_leading_system = true;
            } else if passed_leading_system {
                m.role = PromptRole::User;
                if strategy == RoleMergeStrategy::StrictAlternating {
                    m.content = format!("[System Note]\n{}", m.content);
                }
            }
        }
    }

    // Merge consecutive same-role messages
    let mut out: Vec<DraftMessage> = Vec::with_capacity(msgs.len());
    for m in msgs {
        if let Some(last) = out.last_mut() {
            if last.role == m.role {
                if !last.content.is_empty() && !m.content.is_empty() {
                    last.content.push_str("\n\n");
                }
                last.content.push_str(&m.content);
                last.source.push_str(" + ");
                last.source.push_str(&m.source);
                continue;
            }
        }
        out.push(m);
    }
    out
}

fn tail_char_start(text: &str, max_tail_bytes: usize) -> usize {
    if text.len() <= max_tail_bytes {
        return 0;
    }
    let mut start = text.len() - max_tail_bytes;
    while start < text.len() && !text.is_char_boundary(start) {
        start += 1;
    }
    start
}

fn unescape_basic_html_entities(input: &str) -> String {
    input
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Detect and recover story prose that a model accidentally stuffed inside a
/// `<think_nya>` / `<report_nya>` / `<think>` tool argument (which SPreset
/// `toolCallFormatter` HTML-escapes into `&lt;/think_nya&gt;\n&lt;game_content&gt;...`).
///
/// Only triggers when there is no real prose outside the thinking wrapper and
/// an unambiguous escaped closing tag or line-start escaped story container tag
/// is found inside. Returns `Some(normalized_raw)` with thinking kept inside
/// `<think_nya>...</think_nya>` and the recovered body unescaped outside.
pub fn recover_escaped_body_from_thinking_wrapper(raw: &str) -> Option<String> {
    if !raw.contains("&lt;") || !raw.contains('<') {
        return None;
    }

    use std::sync::LazyLock;
    static HTML_COMMENT_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)<!--[\s\S]*?-->").expect("valid html comment re")
    });
    static WRAPPER_CLOSED_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?is)<(?:think_nya~?|report_nya~?|think|thinking|thought)\b[^>]*>([\s\S]*?)</(?:think_nya~?|report_nya~?|think|thinking|thought)>(?:\s*<!--\s*</think>\s*-->)?",
        )
        .expect("valid wrapper closed re")
    });
    static WRAPPER_OPEN_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)<(?:think_nya~?|report_nya~?|think|thinking|thought)\b[^>]*>([\s\S]*)$")
            .expect("valid wrapper open re")
    });
    static ESCAPED_CLOSE_THINK_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)&lt;/(?:think_nya~?|report_nya~?|think|thinking|thought)&gt;")
            .expect("valid escaped close think re")
    });
    static ESCAPED_BODY_OPEN_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?im)(?:^|\n)[ \t]*&lt;(?:game_content|game|story_body)\b[^&\n]*&gt;")
            .expect("valid escaped body open re")
    });
    static ESCAPED_BODY_CLOSE_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)&lt;/(?:game_content|game|story_body)&gt;")
            .expect("valid escaped body close re")
    });
    static GAME_CONTENT_OPEN_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)<(?:game_content|story_body)\b[^>]*>")
            .expect("valid game_content open re")
    });
    static GAME_CONTENT_CLOSE_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)</(?:game_content|story_body)>")
            .expect("valid game_content close re")
    });

    // Strip ALL closed and trailing open thinking blocks first to verify whether real
    // visible prose already exists outside thinking wrappers. Collecting every block also
    // ensures a leading raw `<think>...</think>` never masks an escaped body inside a
    // subsequent `<think_nya>...</think_nya>`.
    let mut blocks: Vec<String> = Vec::new();
    let mut remainder = raw.to_string();
    for caps in WRAPPER_CLOSED_RE.captures_iter(raw) {
        if let Some(inner) = caps.get(1) {
            blocks.push(inner.as_str().to_string());
        }
    }
    if WRAPPER_CLOSED_RE.is_match(&remainder) {
        remainder = WRAPPER_CLOSED_RE.replace_all(&remainder, "").into_owned();
    }
    if let Some(caps) = WRAPPER_OPEN_RE.captures(&remainder) {
        if let Some(inner) = caps.get(1) {
            blocks.push(inner.as_str().to_string());
        }
        if let Some(whole) = caps.get(0) {
            remainder.truncate(whole.start());
        }
    }
    if blocks.is_empty() {
        return None;
    }

    let outer_visible = HTML_COMMENT_RE.replace_all(&remainder, "");
    if !outer_visible.trim().is_empty() {
        return None;
    }

    let mut preserved_thinking: Vec<String> = Vec::new();
    let mut recovered_body_escaped: Option<String> = None;

    for inner in &blocks {
        if recovered_body_escaped.is_some() {
            let trimmed = inner.trim();
            if !trimmed.is_empty() {
                preserved_thinking.push(trimmed.to_string());
            }
            continue;
        }

        // Trigger 1: Unbackticked escaped closing think tag inside the thinking body.
        let split_pair: Option<(&str, &str)> = ESCAPED_CLOSE_THINK_RE
            .find_iter(inner)
            .find(|m| {
                let before = &inner[..m.start()];
                !before.ends_with('`')
            })
            .and_then(|m| {
                let tail = inner[m.end()..].trim();
                if tail.is_empty() {
                    None
                } else {
                    Some((&inner[..m.start()], &inner[m.end()..]))
                }
            })
            // Trigger 2: Line-start escaped `<game_content>` / `<game>` / `<story_body>` tag.
            .or_else(|| {
                ESCAPED_BODY_OPEN_RE.find_iter(inner).find_map(|m| {
                    let tag_offset = inner[m.start()..m.end()].find("&lt;")?;
                    let cut = m.start() + tag_offset;
                    let tail = &inner[cut..];
                    let after_open = inner[m.end()..].trim();
                    let has_close = ESCAPED_BODY_CLOSE_RE.is_match(tail);
                    if has_close || after_open.chars().count() >= 40 {
                        Some((&inner[..cut], tail))
                    } else {
                        None
                    }
                })
            });

        if let Some((thinking_part, body_escaped)) = split_pair {
            let t = thinking_part.trim();
            if !t.is_empty() {
                preserved_thinking.push(t.to_string());
            }
            recovered_body_escaped = Some(body_escaped.to_string());
        } else {
            let t = inner.trim();
            if !t.is_empty() {
                preserved_thinking.push(t.to_string());
            }
        }
    }

    let body_escaped = recovered_body_escaped?;
    let mut body = unescape_basic_html_entities(&body_escaped);
    // Strip stray escaped HTML comment closers like `<!--</think>-->` left immediately after `&lt;/think_nya&gt;`.
    body = HTML_COMMENT_RE.replace_all(&body, "").into_owned();
    body = GAME_CONTENT_OPEN_RE.replace_all(&body, "<game>").into_owned();
    body = GAME_CONTENT_CLOSE_RE.replace_all(&body, "</game>").into_owned();
    let body_trimmed = body.trim();
    if body_trimmed.is_empty() {
        return None;
    }

    if preserved_thinking.is_empty() {
        Some(body_trimmed.to_string())
    } else {
        let joined_thinking = preserved_thinking.join("\n\n");
        Some(format!(
            "<think_nya>\n{joined_thinking}\n</think_nya>\n{body_trimmed}"
        ))
    }
}

fn cot_open_tag_re() -> &'static regex::Regex {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)<(cot|[a-z0-9_-]*_cot)(?:\s[^>]*)?>").expect("valid cot open re")
    });
    &RE
}

fn find_matching_close_tag_ci(
    text: &str,
    search_from: usize,
    tag_name: &str,
) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let tag_bytes = tag_name.as_bytes();
    let mut pos = search_from;
    while pos + 2 + tag_bytes.len() < bytes.len() {
        let rel = text[pos..].find("</")?;
        let open_close = pos + rel;
        let name_start = open_close + 2;
        let name_end = name_start + tag_bytes.len();
        if name_end <= bytes.len() && bytes[name_start..name_end].eq_ignore_ascii_case(tag_bytes) {
            let mut cursor = name_end;
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            if cursor < bytes.len() && bytes[cursor] == b'>' {
                return Some((open_close, cursor + 1));
            }
        }
        pos = open_close + 2;
    }
    None
}

fn strip_paired_cot_tags(text: &str, chunks: &mut Vec<String>) -> String {
    if !text.contains('<') {
        return text.to_string();
    }
    let re = cot_open_tag_re();
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    let mut cursor = 0usize;
    let mut found_any = false;
    while cursor < text.len() {
        let Some(caps) = re.captures(&text[cursor..]) else {
            break;
        };
        let Some(whole) = caps.get(0) else {
            break;
        };
        let Some(tag_match) = caps.get(1) else {
            break;
        };
        let block_start = cursor + whole.start();
        let body_start = cursor + whole.end();
        if let Some((body_end, block_end)) =
            find_matching_close_tag_ci(text, body_start, tag_match.as_str())
        {
            found_any = true;
            if block_start > last {
                out.push_str(&text[last..block_start]);
            }
            let body = text[body_start..body_end].trim();
            if !body.is_empty() {
                chunks.push(body.to_string());
            }
            last = block_end;
            cursor = block_end;
        } else {
            cursor = body_start;
        }
    }
    if !found_any {
        return text.to_string();
    }
    if last < text.len() {
        out.push_str(&text[last..]);
    }
    out
}

fn contains_thinking_or_cot_tag_marker(lower: &str) -> bool {
    lower.contains("<think")
        || lower.contains("</think")
        || lower.contains("<report_nya")
        || lower.contains("</report_nya")
        || lower.contains("<cot")
        || lower.contains("</cot")
        || lower.contains("_cot>")
        || lower.contains("_cot ")
        || lower.contains("_cot\t")
        || lower.contains("_cot\n")
        || lower.contains("_cot\r")
}

/// Extract `<think>...</think>`, `<thinking>...</thinking>`, `<thought>...</thought>`,
/// `<think_nya>...</think_nya>`, `<report_nya>...</report_nya>`, `<cot>...</cot>`,
/// and generic `<[a-zA-Z0-9_-]*_cot>...</..._cot>` blocks (including trailing unclosed
/// streaming blocks) from raw model output.
/// Returns `(cleaned_prose, extracted_thinking)` so CoT never pollutes visible prose,
/// TTS speech extraction, or subsequent prompt history.
pub fn extract_thinking_blocks(raw: &str) -> (String, Option<String>) {
    use std::sync::LazyLock;

    static CLOSED_THINK_RES: LazyLock<[regex::Regex; 5]> = LazyLock::new(|| {
        [
            regex::Regex::new(r"(?is)<think\b[^>]*>([\s\S]*?)</think>").expect("valid think re"),
            regex::Regex::new(r"(?is)<thinking\b[^>]*>([\s\S]*?)</thinking>")
                .expect("valid thinking re"),
            regex::Regex::new(r"(?is)<thought\b[^>]*>([\s\S]*?)</thought>")
                .expect("valid thought re"),
            regex::Regex::new(r"(?is)<think_nya~?>([\s\S]*?)</think_nya~?>(?:\s*<!--\s*</think>\s*-->)?")
                .expect("valid think_nya re"),
            regex::Regex::new(r"(?is)<report_nya~?>([\s\S]*?)</report_nya~?>(?:\s*<!--\s*</think>\s*-->)?")
                .expect("valid report_nya re"),
        ]
    });
    static OPEN_THINK_RES: LazyLock<[regex::Regex; 6]> = LazyLock::new(|| {
        [
            regex::Regex::new(r"(?is)<think\b[^>]*>([\s\S]*)$").expect("valid open think re"),
            regex::Regex::new(r"(?is)<thinking\b[^>]*>([\s\S]*)$")
                .expect("valid open thinking re"),
            regex::Regex::new(r"(?is)<thought\b[^>]*>([\s\S]*)$").expect("valid open thought re"),
            regex::Regex::new(r"(?is)<think_nya~?>([\s\S]*)$").expect("valid open think_nya re"),
            regex::Regex::new(r"(?is)<report_nya~?>([\s\S]*)$").expect("valid open report_nya re"),
            regex::Regex::new(r"(?is)<(?:cot|[a-z0-9_-]*_cot)(?:\s[^>]*)?>([\s\S]*)$")
                .expect("valid open cot re"),
        ]
    });
    static PARTIAL_COT_TAIL_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)^</?(?:cot|[a-z0-9_-]*_cot)(?:\s[^>]*)?$")
            .expect("valid partial cot tail re")
    });

    if !raw.contains('<') {
        return (raw.trim_start().to_string(), None);
    }

    let mut text = recover_escaped_body_from_thinking_wrapper(raw)
        .unwrap_or_else(|| raw.to_string());
    let mut chunks: Vec<String> = Vec::new();

    // 1. Extract complete closed thinking & custom CoT blocks (case-insensitive).
    for re in CLOSED_THINK_RES.iter() {
        if re.is_match(&text) {
            for caps in re.captures_iter(&text) {
                if let Some(m) = caps.get(1) {
                    let body = m.as_str().trim();
                    if !body.is_empty() {
                        chunks.push(body.to_string());
                    }
                }
            }
            text = re.replace_all(&text, "").into_owned();
        }
    }
    text = strip_paired_cot_tags(&text, &mut chunks);

    // 2. Extract trailing unclosed thinking / <cot> / <*_cot> block (streaming or truncated).
    for re in OPEN_THINK_RES.iter() {
        if let Some(caps) = re.captures(&text) {
            if let Some(m) = caps.get(1) {
                let body = m.as_str().trim();
                if !body.is_empty() {
                    chunks.push(body.to_string());
                }
            }
            if let Some(whole) = caps.get(0) {
                text.truncate(whole.start());
            }
        }
    }

    // 3. Trim partial unclosed opening/closing tag prefix at the end of stream buffer (tail-only scan).
    let tail_start = tail_char_start(&text, 64);
    let tail_lower = text[tail_start..].to_ascii_lowercase();
    let mut cut_at: Option<usize> = None;
    for prefix in [
        "<think",
        "</think",
        "<thinking",
        "</thinking",
        "<thought",
        "</thought",
        "<think_nya",
        "</think_nya",
        "<report_nya",
        "</report_nya",
        "<cot",
        "</cot",
    ] {
        if let Some(rel) = tail_lower.rfind(prefix) {
            let abs = tail_start + rel;
            if !text[abs..].contains('>') {
                cut_at = Some(cut_at.map_or(abs, |prev| prev.min(abs)));
            }
        }
    }
    if let Some(rel_lt) = text[tail_start..].rfind('<') {
        let abs = tail_start + rel_lt;
        let tail_slice = &text[abs..];
        if !tail_slice.contains('>') && PARTIAL_COT_TAIL_RE.is_match(tail_slice) {
            cut_at = Some(cut_at.map_or(abs, |prev| prev.min(abs)));
        }
    }
    if let Some(idx) = cut_at {
        text.truncate(idx);
    }

    let cleaned = text.trim_start().to_string();
    let combined = if chunks.is_empty() {
        None
    } else {
        Some(chunks.join("\n\n"))
    };
    (cleaned, combined)
}

/// Merge SSE reasoning deltas (`reasoning_content` / `reasoning`) with inline `<think>`
/// blocks into a single deduplicated thinking string.
pub fn combine_thinking_texts(
    sse_reasoning: &str,
    inline_thinking: Option<&str>,
) -> Option<String> {
    let a = sse_reasoning.trim();
    let b = inline_thinking.map(str::trim).unwrap_or("");
    match (a.is_empty(), b.is_empty()) {
        (true, true) => None,
        (false, true) => Some(a.to_string()),
        (true, false) => Some(b.to_string()),
        (false, false) => {
            if a == b || a.contains(b) {
                Some(a.to_string())
            } else if b.contains(a) {
                Some(b.to_string())
            } else {
                Some(format!("{a}\n\n{b}"))
            }
        }
    }
}

fn strip_stream_control_tags_from_cleaned(mut text: String) -> String {
    use std::sync::LazyLock;

    static STAGE_TAG_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)<stage\b[^>]*(?:/>|>[\s\S]*?</stage>)").expect("valid stage re")
    });
    static SPARKS_TAG_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)<sparks\b[^>]*>[\s\S]*?</sparks>").expect("valid sparks re")
    });
    static LEADING_HTML_COMMENT_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)^(?:\s*<!--[\s\S]*?-->\s*)+")
            .expect("valid leading html comment re")
    });

    if !text.contains('<') {
        return text.trim().to_string();
    }

    // Remove complete <stage .../> or <stage ...>...</stage>
    if STAGE_TAG_RE.is_match(&text) {
        text = STAGE_TAG_RE.replace_all(&text, "").into_owned();
    }
    // Remove complete <sparks>...</sparks>
    if SPARKS_TAG_RE.is_match(&text) {
        text = SPARKS_TAG_RE.replace_all(&text, "").into_owned();
    }
    // Remove complete and unclosed trailing MVU update blocks (`<*UpdateVariable*>`, `<*JSONPatch*>`),
    // memory table updates, and card HTML placeholders.
    text = strip_mvu_tags_for_display_and_history(&text);
    text = strip_memory_table_tags(&text);
    if text.trim_start().starts_with("<!--") {
        text = LEADING_HTML_COMMENT_RE.replace(&text, "").into_owned();
    }
    // Trim partial unclosed control/MVU tag at the very end of the stream buffer (before `>` arrives).
    let lower = text.to_ascii_lowercase();
    let mut mvu_cut: Option<usize> = None;
    for prefix in [
        "<updatevariable",
        "<update_variable",
        "<jsonpatch",
        "<memorytableupdate",
        "<statusplaceholderimpl",
        "<createcardplaceholder",
    ] {
        if let Some(idx) = lower.rfind(prefix) {
            mvu_cut = Some(mvu_cut.map_or(idx, |prev| prev.min(idx)));
        }
    }
    if let Some(idx) = mvu_cut {
        text.truncate(idx);
    }
    if let Some(last_lt) = text.rfind('<') {
        if !text[last_lt..].contains('>') {
            let tail_tag = text[last_lt..].to_ascii_lowercase();
            if tail_tag.contains("updatevariable")
                || tail_tag.contains("update_variable")
                || tail_tag.contains("jsonpatch")
                || tail_tag.starts_with("<globalupdate")
                || tail_tag.starts_with("</globalupdate")
                || tail_tag.starts_with("<updatevar")
                || tail_tag.starts_with("</updatevar")
                || tail_tag.starts_with("<gvujson")
                || tail_tag.starts_with("</gvujson")
                || tail_tag.starts_with("<stage")
                || tail_tag.starts_with("</stage")
                || tail_tag.starts_with("<sparks")
                || tail_tag.starts_with("</sparks")
            {
                text.truncate(last_lt);
            }
        }
    }
    text.trim().to_string()
}

/// Stateful incremental stream preview extractor (`O(N)` over long 15k+ character replies).
/// Once a leading `<think>...</think>` or `<think_nya>...</think_nya>` closes without another
/// thinking tag reopening in the tail, locks the thinking boundary so 32ms ticks only slice and
/// strip control tags on the post-thinking prose instead of re-running full-text regex passes.
#[derive(Debug, Default)]
pub struct StreamPreviewState {
    locked_prose_start: Option<usize>,
    locked_thinking: Option<String>,
}

impl StreamPreviewState {
    pub fn extract(&mut self, raw: &str, include_preview: bool) -> (String, Option<String>) {
        if let Some(start) = self.locked_prose_start {
            if start <= raw.len() && raw.is_char_boundary(start) {
                let tail = &raw[start..];
                let tail_lower = tail.to_ascii_lowercase();
                if !contains_thinking_or_cot_tag_marker(&tail_lower) {
                    let preview = if include_preview {
                        strip_stream_control_tags_from_cleaned(tail.trim_start().to_string())
                    } else {
                        String::new()
                    };
                    return (preview, self.locked_thinking.clone());
                }
            }
            // A second thinking/CoT block appeared later in the stream -> fall back to full scan.
            self.locked_prose_start = None;
            self.locked_thinking = None;
        }

        let (cleaned, inline_thinking) = extract_thinking_blocks(raw);
        if inline_thinking.is_some() && !cleaned.is_empty() {
            // If raw starts with a closed leading thinking tag and the remaining tail has no further
            // thinking/CoT tags, cache the byte offset immediately after the closing tag.
            let lower = raw.to_ascii_lowercase();
            let close_end = [
                "</think_nya~>",
                "</think_nya>",
                "</thinking>",
                "</think>",
                "</report_nya~>",
                "</report_nya>",
                "</cot>",
            ]
            .iter()
            .filter_map(|tag| lower.find(tag).map(|i| i + tag.len()))
            .max();
            if let Some(end_idx) = close_end {
                if end_idx <= raw.len() && raw.is_char_boundary(end_idx) {
                    let after = &raw[end_idx..];
                    let after_lower = after.to_ascii_lowercase();
                    if !contains_thinking_or_cot_tag_marker(&after_lower) {
                        self.locked_prose_start = Some(end_idx);
                        self.locked_thinking = inline_thinking.clone();
                    }
                }
            }
        }
        let preview = if include_preview {
            strip_stream_control_tags_from_cleaned(cleaned)
        } else {
            String::new()
        };
        (preview, inline_thinking)
    }
}

/// Single-pass extraction of both stream display preview and inline `<think>` blocks
/// so DirectNarrative streaming avoids running `extract_thinking_blocks` twice per tick.
pub fn extract_stream_preview_and_thinking(
    raw: &str,
    include_preview: bool,
) -> (String, Option<String>) {
    let (cleaned, inline_thinking) = extract_thinking_blocks(raw);
    let preview = if include_preview {
        strip_stream_control_tags_from_cleaned(cleaned)
    } else {
        String::new()
    };
    (preview, inline_thinking)
}

/// Strip `<think>` blocks and incomplete or complete trailing `<stage .../>` / `<sparks>...</sparks>`
/// tags while streaming DirectNarrative prose so readers never see CoT or control markup flicker.
pub fn strip_direct_narrative_tags_for_stream(raw: &str) -> String {
    let (cleaned, _) = extract_thinking_blocks(raw);
    strip_stream_control_tags_from_cleaned(cleaned)
}

/// Parse a completed DirectNarrative response into a single rich `StageBeat` + `sparks`.
pub fn parse_direct_narrative_output(
    raw: &str,
    default_speaker: &str,
    voice_lang: &str,
    regex_scripts: &[RegexScript],
) -> (Vec<StageBeat>, Vec<String>, Vec<String>, Vec<String>) {
    let mut mood = "gentle".to_string();
    let mut camera = CameraCue::FocusSpeaker;
    let mut speech_override: Option<String> = None;
    let mut scene_tag: Option<String> = None;
    let mut lighting: Option<String> = None;
    let mut bgm_mood: Option<String> = None;
    let mut prompt_hint: Option<String> = None;
    let mut generate_cg = false;

    use std::sync::LazyLock;
    static PARSE_STAGE_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)<stage\b([^>]*?)(?:/>|>[\s\S]*?</stage>)")
            .expect("valid parse stage re")
    });
    static PARSE_SPARKS_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)<sparks\b[^>]*>([\s\S]*?)</sparks>")
            .expect("valid parse sparks re")
    });
    static PARSE_OPTIONS_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)<(?:options|choices|suggestions)\b[^>]*>([\s\S]*?)</(?:options|choices|suggestions)>")
            .expect("valid parse options re")
    });
    static PARSE_OPTION_ITEM_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)<(?:option|choice|item)\b[^>]*>([\s\S]*?)</(?:option|choice|item)>")
            .expect("valid parse option item re")
    });
    static STRIP_HTML_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)<[^>]+>").expect("valid strip html re")
    });

    // Extract thinking first (including any escaped story body recovered from inside `<think_nya>`)
    // so `<stage>`, `<sparks>`, `<options>` and prose are always parsed from the real body,
    // never from planning examples inside thinking blocks.
    let (body_without_thinking, _) = extract_thinking_blocks(raw);
    let parse_src = body_without_thinking.as_str();

    if let Some(caps) = PARSE_STAGE_RE.captures(parse_src) {
            let attrs = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            if let Some(v) = extract_xml_attr(attrs, "mood").or_else(|| extract_xml_attr(attrs, "emotion")) {
                if !v.is_empty() {
                    mood = v.to_ascii_lowercase();
                }
            }
            if let Some(v) = extract_xml_attr(attrs, "camera") {
                camera = match v.to_ascii_lowercase().as_str() {
                    "wide" => CameraCue::Wide,
                    "close_up" | "closeup" => CameraCue::CloseUp,
                    "center" => CameraCue::Center,
                    _ => CameraCue::FocusSpeaker,
                };
            }
            speech_override = extract_xml_attr(attrs, "speech").filter(|s| !s.is_empty());
            scene_tag = extract_xml_attr(attrs, "scene")
                .or_else(|| extract_xml_attr(attrs, "sceneTag"))
                .filter(|s| !s.is_empty());
            lighting = extract_xml_attr(attrs, "lighting").filter(|s| !s.is_empty());
            bgm_mood = extract_xml_attr(attrs, "bgm")
                .or_else(|| extract_xml_attr(attrs, "bgmMood"))
                .filter(|s| !s.is_empty());
            prompt_hint = extract_xml_attr(attrs, "promptHint")
                .or_else(|| extract_xml_attr(attrs, "hint"))
                .filter(|s| !s.is_empty());
            generate_cg = extract_xml_attr(attrs, "generateCg")
                .or_else(|| extract_xml_attr(attrs, "cg"))
                .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1");
    }

    let mut sparks: Vec<String> = Vec::new();
    if let Some(caps) = PARSE_SPARKS_RE.captures(parse_src) {
            let inner = caps.get(1).map(|m| m.as_str().trim()).unwrap_or("");
            if inner.starts_with('[') {
                if let Ok(arr) = serde_json::from_str::<Vec<String>>(inner) {
                    sparks = arr
                        .into_iter()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .take(4)
                        .collect();
                }
            } else {
                sparks = inner
                    .split(|c| c == '|' || c == '\n' || c == '｜')
                    .map(|s| s.trim().trim_start_matches(['-', '*', '•', '1', '2', '3', '.', '、', ' ']).trim().to_string())
                    .filter(|s| !s.is_empty())
                    .take(4)
                    .collect();
            }
    }
    if sparks.is_empty() {
        if let Some(caps) = PARSE_OPTIONS_RE.captures(parse_src) {
            let inner = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let tagged: Vec<String> = PARSE_OPTION_ITEM_RE
                .captures_iter(inner)
                .filter_map(|c| c.get(1).map(|m| STRIP_HTML_RE.replace_all(m.as_str(), "").trim().to_string()))
                .filter(|s| !s.is_empty())
                .take(4)
                .collect();
            if !tagged.is_empty() {
                sparks = tagged;
            } else {
                sparks = inner
                    .lines()
                    .map(|line| {
                        STRIP_HTML_RE
                            .replace_all(line, "")
                            .trim()
                            .trim_start_matches(['-', '*', '•', '1', '2', '3', '4', '.', '、', ' '])
                            .trim()
                            .to_string()
                    })
                    .filter(|s| !s.is_empty())
                    .take(4)
                    .collect();
            }
        }
    }

    let cleaned_prose = strip_stream_control_tags_from_cleaned(body_without_thinking);
    let rx_report = apply_regex_scripts(
        &cleaned_prose,
        regex_scripts,
        RegexPlacement::AiOutput,
        true,
    );
    let display_text = if rx_report.output.trim().is_empty() {
        "……".to_string()
    } else {
        rx_report.output.trim().to_string()
    };

    let speech_text = speech_override.unwrap_or_else(|| extract_dialogue_for_tts(&display_text));
    let scene_directive = scene_tag.map(|tag| SceneDirective {
        scene_tag: tag,
        lighting,
        bgm_mood,
        prompt_hint,
        generate_cg,
    });

    let beat = StageBeat {
        schema_id: STAGE_BEAT_SCHEMA_ID.to_string(),
        sequence: 1,
        surface: StageSurface::Theater,
        speaker_id: default_speaker.to_string(),
        display_text,
        speech_text,
        speech_language: voice_lang.to_string(),
        emotion: mood,
        motion: "none".to_string(),
        posture: None,
        pause_after_ms: 260,
        presence_level: PresenceLevel::L3Dialogue,
        camera: Some(camera),
        scene_directive,
        final_beat: true,
    };

    (
        vec![beat],
        sparks,
        rx_report.applied_names,
        rx_report.warnings,
    )
}

fn extract_xml_attr(attrs: &str, name: &str) -> Option<String> {
    let pat = format!(r#"(?i)\b{name}\s*=\s*(?:"([^"]*)"|'([^']*)')"#);
    let re = regex::Regex::new(&pat).ok()?;
    let caps = re.captures(attrs)?;
    caps.get(1)
        .or_else(|| caps.get(2))
        .map(|m| m.as_str().trim().to_string())
}

fn extract_dialogue_for_tts(prose: &str) -> String {
    // Strip [STATUS]...[/STATUS] or <status>...</status> before TTS extraction
    let without_status = strip_status_blocks_for_prompt(prose);
    // Prefer quoted speech lines (`「...」` or `“...”`), fallback to cleaned narration
    let mut quoted = Vec::new();
    if let Ok(re) = regex::Regex::new(r#"[「“"]([^「」“”"\n]{2,140})[」”"]"#) {
        for caps in re.captures_iter(&without_status) {
            if let Some(m) = caps.get(1) {
                let s = m.as_str().trim();
                if !s.is_empty() {
                    quoted.push(s.to_string());
                }
            }
        }
    }
    if !quoted.is_empty() {
        return quoted.join(" ").chars().take(240).collect();
    }
    clean_opening_speech_text(&without_status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stage::{default_direct_narrative_preset, CharacterVisualKind, MemoryScope};
    use std::collections::BTreeMap;

    fn sample_card() -> CharacterCard {
        CharacterCard {
            id: "card_1".into(),
            name: "阮轻梦".into(),
            character_version: String::new(),
            source_update_url: None,
            description: "心理社学姐".into(),
            personality: "温柔带点促狭".into(),
            scenario: "傍晚的旧教学楼活动室".into(),
            first_mes: "学弟，来啦？".into(),
            mes_example: String::new(),
            system_prompt: String::new(),
            creator_notes: String::new(),
            post_history_instructions: "每轮结尾保留 [STATUS] 块。".into(),
            alternate_greetings: Vec::new(),
            tags: Vec::new(),
            visual_kind: CharacterVisualKind::CardAvatar,
            avatar_path: None,
            expression_sprites: BTreeMap::new(),
            voice_binding: None,
            memory_scope: MemoryScope::Isolated,
            lorebook: Vec::new(),
            linked_worldbooks: Vec::new(),
            regex_scripts: Vec::new(),
            tavern_helper_scripts: Vec::new(),
            ruby_analyzer_config: None,
        }
    }

    #[test]
    fn assembles_multi_turn_messages_with_depth_injection_and_prefill() {
        let mut preset = default_direct_narrative_preset();
        preset.role_merge = RoleMergeStrategy::Native;
        preset.prefill_mode = PrefillMode::AssistantMessage;
        preset.assistant_prefill = "（她微微倾身）".into();

        let card = sample_card();
        let history = vec![
            HistoryTurnPair {
                node_id: None,
                user_text: None,
                assistant_text: "学弟，来啦？".into(),
            },
            HistoryTurnPair {
                node_id: None,
                user_text: Some("学姐找我有什么事？".into()),
                assistant_text: "只是想请你喝杯红茶。".into(),
            },
        ];
        let lore_hits = vec![AttributedLoreHit {
            worldbook_name: "学院设定".into(),
            hit: LorebookMatch {
                id: "wb1".into(),
                name: "心理社规则".into(),
                content: "活动室窗户朝西，黄昏光线极佳。".into(),
                priority: 20,
                order: 50,
                position: LorebookPosition::AtDepth,
                depth: 1,
                role: PromptRole::System,
                score: 1.0,
                matched_by_keyword: true,
                matched_by_semantic: false,
                matched_by_recursion: false,
                matched_by_sticky: false,
                constant: false,
            },
        }];

        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "sess_1",
            turn_index: 2,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            global_vars: &mut global,
            last_user_message: "学姐找我有什么事？",
            last_char_message: "只是想请你喝杯红茶。",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history,
                current_user_text: "好呀，什么红茶？",
                lore_hits: &lore_hits,
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "zh",
                regex_scripts: &[],
                user_persona_name: "旅人",
                user_persona_description: "",
                story_summary: "",
                author_note: "",
                author_note_depth: 4,
                author_note_role: PromptRole::System,
                prune_old_status_blocks: false,
                keep_recent_status_turns: 2,
                hidden_archived_turns: 0,
                stat_data: None,
                all_lorebook_entries: &[],
            all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
            },
            &ctx,
            &mut state,
        );

        assert_eq!(assembled.trace.history_turns_included, 2);
        assert_eq!(assembled.trace.lorebook_hits.len(), 1);
        let roles: Vec<&str> = assembled
            .messages
            .iter()
            .filter_map(|m| m.get("role").and_then(Value::as_str))
            .collect();
        // Ends with: @D1 worldbook (system), current user (user), @D0 postHistory (system), prefill (assistant)
        let n = roles.len();
        assert_eq!(roles[n - 4], "system");
        assert_eq!(roles[n - 3], "user");
        assert_eq!(roles[n - 2], "system");
        assert_eq!(roles[n - 1], "assistant");
        assert_eq!(assembled.prefill_prefix, "（她微微倾身）");
    }

    #[test]
    fn parses_direct_narrative_prose_stage_tag_and_sparks() {
        let raw = "（她端起茶杯轻笑）\n「这是伯爵红茶哦，学弟。」\n[STATUS]\n好感: 42\n[/STATUS]\n<stage mood=\"teasing\" camera=\"close_up\" scene=\"clubroom_dusk\"/>\n<sparks>接过茶杯道谢 | 询问红茶的来历 | 望向窗外夕阳</sparks>";
        let (beats, sparks, _, _) = parse_direct_narrative_output(raw, "阮轻梦", "zh", &[]);
        assert_eq!(beats.len(), 1);
        assert_eq!(beats[0].emotion, "teasing");
        assert_eq!(beats[0].camera, Some(CameraCue::CloseUp));
        assert!(beats[0].display_text.contains("[STATUS]"));
        assert!(!beats[0].display_text.contains("<stage"));
        assert!(!beats[0].display_text.contains("<sparks"));
        assert_eq!(beats[0].speech_text, "这是伯爵红茶哦，学弟。");
        assert_eq!(
            beats[0].scene_directive.as_ref().map(|d| d.scene_tag.as_str()),
            Some("clubroom_dusk")
        );
        assert_eq!(sparks.len(), 3);
    }

    #[test]
    fn extracts_closed_and_streaming_unclosed_thinking_blocks_cleanly() {
        let closed = "<think>\n先分析人物心理与场景光影。\n</think>\n（她轻轻合上手中的书卷）\n「久等了。」<stage mood=\"gentle\"/>";
        let (cleaned, think) = extract_thinking_blocks(closed);
        assert_eq!(think.as_deref(), Some("先分析人物心理与场景光影。"));
        assert!(!cleaned.contains("<think"));
        assert!(cleaned.starts_with("（她轻轻合上手中的书卷）"));

        let streaming = "<thinking>正在推演下一句台词的语气……";
        let (stream_prose, stream_think) = extract_thinking_blocks(streaming);
        assert_eq!(stream_prose, "");
        assert_eq!(stream_think.as_deref(), Some("正在推演下一句台词的语气……"));

        let (beats, _, _, _) = parse_direct_narrative_output(closed, "伊蕾娜", "zh", &[]);
        assert!(!beats[0].display_text.contains("先分析人物心理"));
        assert_eq!(beats[0].speech_text, "久等了。");
    }

    #[test]
    fn injects_user_persona_story_summary_and_depth_author_note() {
        let mut preset = default_direct_narrative_preset();
        preset.role_merge = RoleMergeStrategy::Native;
        let card = sample_card();
        let history = vec![
            HistoryTurnPair {
                node_id: None,
                user_text: Some("第一轮输入".into()),
                assistant_text: "第一轮回复".into(),
            },
            HistoryTurnPair {
                node_id: None,
                user_text: Some("第二轮输入".into()),
                assistant_text: "第二轮回复".into(),
            },
        ];
        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "林澄",
            session_id: "sess_p9",
            turn_index: 3,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            global_vars: &mut global,
            last_user_message: "第二轮输入",
            last_char_message: "第二轮回复",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };
        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history,
                current_user_text: "第三轮输入",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "zh",
                regex_scripts: &[],
                user_persona_name: "林澄",
                user_persona_description: "{{user}} 是一名魔导机械系二年级生，随身带着怀表。",
                story_summary: "先前 {{user}} 与 {{char}} 在旧教学楼签下了社团互助契约。",
                author_note: "本幕保持黄昏微雨的细腻抒情节奏，侧重心理博弈。",
                author_note_depth: 2,
                author_note_role: PromptRole::System,
                prune_old_status_blocks: true,
                keep_recent_status_turns: 2,
                hidden_archived_turns: 0,
                stat_data: None,
                all_lorebook_entries: &[],
            all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
            },
            &ctx,
            &mut state,
        );
        let joined: Vec<(&str, &str)> = assembled
            .trace
            .messages
            .iter()
            .map(|m| (m.source.as_str(), m.content.as_str()))
            .collect();
        assert!(joined
            .iter()
            .any(|(_, c)| c.contains("林澄 是一名魔导机械系二年级生")));
        assert!(joined
            .iter()
            .any(|(s, c)| s.contains("前情提要") && c.contains("林澄 与 阮轻梦")));
        let an_pos = joined
            .iter()
            .position(|(s, c)| s.contains("作者注释 (@D2)") && c.contains("黄昏微雨"))
            .expect("author note at @D2 should be present");
        let last_user_pos = joined
            .iter()
            .position(|(s, _)| *s == "当前玩家输入")
            .expect("current user input should be present");
        // Depth 2 inserts 2 messages before the end of history+current_user
        assert!(an_pos < last_user_pos);
    }

    #[test]
    fn prunes_old_status_blocks_while_keeping_recent_turns_intact() {
        let mut preset = default_direct_narrative_preset();
        preset.role_merge = RoleMergeStrategy::Native;
        let card = sample_card();
        let history = vec![
            HistoryTurnPair {
                node_id: None,
                user_text: Some("第一句".into()),
                assistant_text: "第一段正文。\n[STATUS]\n好感: 10\n[/STATUS]".into(),
            },
            HistoryTurnPair {
                node_id: None,
                user_text: Some("第二句".into()),
                assistant_text: "第二段正文。\n[STATUS]\n好感: 20\n[/STATUS]".into(),
            },
            HistoryTurnPair {
                node_id: None,
                user_text: Some("第三句".into()),
                assistant_text: "第三段正文。\n[STATUS]\n好感: 30\n[/STATUS]".into(),
            },
        ];
        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "sess_prune",
            turn_index: 3,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            global_vars: &mut global,
            last_user_message: "第三句",
            last_char_message: "第三段正文。",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };
        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history,
                current_user_text: "第四句",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "zh",
                regex_scripts: &[],
                user_persona_name: "旅人",
                user_persona_description: "",
                story_summary: "",
                author_note: "",
                author_note_depth: 4,
                author_note_role: PromptRole::System,
                prune_old_status_blocks: true,
                keep_recent_status_turns: 2,
                hidden_archived_turns: 4,
                stat_data: None,
                all_lorebook_entries: &[],
            all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
            },
            &ctx,
            &mut state,
        );
        let all_assistant: Vec<&str> = assembled
            .trace
            .messages
            .iter()
            .filter(|m| m.role == "assistant")
            .map(|m| m.content.as_str())
            .collect();
        assert_eq!(all_assistant.len(), 3);
        // Oldest turn (#0) had its [STATUS] pruned; two newest turns kept theirs!
        assert!(all_assistant[0].contains("第一段正文") && !all_assistant[0].contains("好感: 10"));
        assert!(all_assistant[1].contains("好感: 20"));
        assert!(all_assistant[2].contains("好感: 30"));
        assert!(assembled
            .trace
            .applied_regex_names
            .iter()
            .any(|n| n.contains("旧状态块减脂 (1 轮)")));
        assert!(assembled
            .trace
            .applied_regex_names
            .iter()
            .any(|n| n.contains("卷宗归档隐藏 (4 幕)")));
    }

    #[test]
    fn strips_bare_fenced_unicode_box_status_panels_while_preserving_code() {
        let box_turn = "她轻声合上门。\n\n```\n┌────────────────────────────────────┐\n│ ✦ 旅 伴   艾 莉 ✦                  │\n├────────────────────────────────────┤\n│ 🔥 警觉度 (内敛): 15%               │\n│ 🔗 队伍信任阶段: 初识同行           │\n│ 🎭 情绪与内心波动: 冷静观察         │\n└────────────────────────────────────┘\n```";
        let stripped = strip_status_blocks_for_prompt(box_turn);
        assert_eq!(stripped, "她轻声合上门。");

        let code_turn = "这里有一段示例代码：\n```rust\nfn main() {\n    let x = 1;\n    println!(\"{x}\");\n}\n```";
        let kept = strip_status_blocks_for_prompt(code_turn);
        assert!(kept.contains("fn main()"));

        let mixed_turn = "可以看到书页上写着：\n\n```html\n<!DOCTYPE html><html><style>.page{color:#333}</style><body><div>旅人准则</div></body></html>\n```\n\n她轻轻合上书卷。\n\n```\n『 🗓️ 日期: 新历7月15日 | ⏰ 时间: 清晨 06:08 | 📍 地点: 第一图书馆 』\n╔══ ✦ 艾莉 ✦ ══════════════════╗\n┆ 👑 身份: 见习魔女\n┆ 🎭 情绪: 平静观察\n╚══════════════════════════════╝\n```";
        let mixed_stripped = strip_status_blocks_for_prompt(mixed_turn);
        assert!(mixed_stripped.contains("旅人准则"));
        assert!(mixed_stripped.contains("她轻轻合上书卷。"));
        assert!(!mixed_stripped.contains("第一图书馆"));
        assert!(!mixed_stripped.contains("见习魔女"));
    }

    #[test]
    fn imported_preset_keeps_pure_framing_preserves_recency_and_applies_prompt_regexes() {
        use crate::domain::stage::PromptBlock;

        let mut preset = default_direct_narrative_preset();
        preset.id = "preset_imported_demo".into();
        preset.name = "Imported Preset Demo".into();
        preset.builtin = false;
        preset.role_merge = RoleMergeStrategy::MergeConsecutive;
        preset.prompts = vec![
            PromptBlock {
                id: "p_sys".into(),
                name: "Preset Head".into(),
                identifier: "main".into(),
                role: PromptRole::System,
                content: "PRESET_TOKEN_ZERO_HEAD".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 10,
            },
            PromptBlock {
                id: "p_card".into(),
                name: "Char Desc".into(),
                identifier: "charDescription".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 20,
            },
            PromptBlock {
                id: "p_anchor_u".into(),
                name: "Anchor User".into(),
                identifier: "anchor_u".into(),
                role: PromptRole::User,
                content: "ANCHOR_USER_MSG".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 30,
            },
            PromptBlock {
                id: "p_anchor_a".into(),
                name: "Anchor Assistant".into(),
                identifier: "anchor_a".into(),
                role: PromptRole::Assistant,
                content: "ANCHOR_ASSISTANT_MSG".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 31,
            },
            PromptBlock {
                id: "p_hist".into(),
                name: "Chat History".into(),
                identifier: "chatHistory".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 40,
            },
            PromptBlock {
                id: "p_tail_sys".into(),
                name: "Tail Guard".into(),
                identifier: "tail_guard".into(),
                role: PromptRole::System,
                content: "TAIL_POST_HISTORY_GUARD".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 90,
            },
        ];

        let mut card = sample_card();
        card.name = "艾莉".into();
        card.description = "港湾灯塔守望者，随身携带 SECRET_TOKEN。".into();

        let regex_scripts = vec![
            RegexScript {
                id: "rx_hide_plan".into(),
                name: "Hide Old Plan For AI".into(),
                enabled: true,
                find_regex: "/<demo_plan>[\\s\\S]*?<\\/demo_plan>\\s*/gi".into(),
                replace_string: "".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            RegexScript {
                id: "rx_prompt_wide".into(),
                name: "Prompt Wide Guard".into(),
                enabled: true,
                find_regex: "/SECRET_TOKEN/g".into(),
                replace_string: "SAFE_TOKEN".into(),
                placement: vec![RegexPlacement::PromptOnly],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
        ];

        let history = vec![HistoryTurnPair {
            node_id: None,
            user_text: None,
            assistant_text: "<demo_plan>内部规划</demo_plan>\n她点亮了灯塔。".into(),
        }];

        let ctx = CbsContext {
            char_name: "艾莉",
            user_name: "旅人",
            session_id: "s_imported",
            turn_index: 1,
        };
        let mut local_vars = BTreeMap::new();
        let mut global_vars = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local_vars,
            global_vars: &mut global_vars,
            last_user_message: "",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                card: &card,
                preset: &preset,
                lore_hits: &[],
                regex_scripts: &regex_scripts,
                companion_facts: &[],
                stage_state_note: "scene=opening_scene, lighting=warm_dusk",
                user_persona_name: "旅人",
                user_persona_description: "",
                author_note: "",
                author_note_depth: 4,
                author_note_role: PromptRole::System,
                story_summary: "",
                history: &history,
                current_user_text: "我们出发吧。",
                voice_lang: "ja",
                prune_old_status_blocks: true,
                keep_recent_status_turns: 2,
                hidden_archived_turns: 0,
                stat_data: None,
                all_lorebook_entries: &[],
            all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
            },
            &ctx,
            &mut state,
        );

        // 1. Token 0 starts directly with the imported preset's system head (no injected `# 舞台直出协议` or `当前舞台状态`)
        let sys_msg = &assembled.trace.messages[0];
        assert_eq!(sys_msg.role, "system");
        assert!(sys_msg.content.starts_with("PRESET_TOKEN_ZERO_HEAD"));
        assert!(!sys_msg.content.contains("舞台直出协议"));
        assert!(assembled
            .trace
            .messages
            .iter()
            .all(|m| !m.content.contains("opening_scene")));

        // 2. Zero non-leading `system` messages (post-history `TAIL_POST_HISTORY_GUARD` stays at end as `user` without `[System Note]`)
        assert!(assembled.trace.messages[1..]
            .iter()
            .all(|m| m.role != "system"));
        let last_msg = assembled.trace.messages.last().unwrap();
        assert_eq!(last_msg.role, "user");
        assert!(last_msg.content.contains("TAIL_POST_HISTORY_GUARD"));
        assert!(!last_msg.content.contains("[System Note]"));

        // 3. `AiOutput` + `prompt_only` stripped `<demo_plan>` from assistant history
        assert!(assembled
            .trace
            .messages
            .iter()
            .all(|m| !m.content.contains("<demo_plan>")));

        // 4. `PromptOnly` regex applied across character description inside leading system message
        assert!(sys_msg.content.contains("SAFE_TOKEN"));
        assert!(!sys_msg.content.contains("SECRET_TOKEN"));

        // 5. Imported preset emits raw marker payloads without synthetic Chinese `# 角色档案` headers
        assert!(
            !sys_msg.content.contains("# 角色档案"),
            "imported preset must not inject synthetic Chinese Markdown headers"
        );
    }

    #[test]
    fn reports_real_bpe_token_counts_and_budgets_history_by_tokens() {
        let mut preset = default_direct_narrative_preset();
        // 4_500 chars -> 1_500 token budget
        preset.sampling.context_budget_chars = 4_500;
        let card = sample_card();
        let long_turn = "The lantern glows softly along the harbor quay while distant bells ring across the misty water. ".repeat(18);
        let history: Vec<HistoryTurnPair> = (0..6)
            .map(|i| HistoryTurnPair {
                node_id: Some(format!("node_{i}")),
                user_text: Some(format!("Turn {i} user action.")),
                assistant_text: long_turn.clone(),
            })
            .collect();
        let ctx = CbsContext {
            char_name: "Elaina",
            user_name: "Traveler",
            session_id: "s_tok",
            turn_index: 6,
        };
        let mut local_vars = BTreeMap::new();
        let mut global_vars = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local_vars,
            global_vars: &mut global_vars,
            last_user_message: "",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };
        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                card: &card,
                preset: &preset,
                lore_hits: &[],
                regex_scripts: &[],
                companion_facts: &[],
                stage_state_note: "",
                user_persona_name: "Traveler",
                user_persona_description: "",
                author_note: "",
                author_note_depth: 4,
                author_note_role: PromptRole::System,
                story_summary: "",
                history: &history,
                current_user_text: "Continue.",
                voice_lang: "en",
                prune_old_status_blocks: false,
                keep_recent_status_turns: 2,
                hidden_archived_turns: 0,
                stat_data: None,
                all_lorebook_entries: &[],
            all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
            },
            &ctx,
            &mut state,
        );
        assert_eq!(assembled.trace.context_budget_tokens, 1_500);
        assert!(assembled.trace.estimated_tokens > 0);
        assert!(assembled.trace.estimated_tokens <= assembled.trace.context_budget_tokens + 400);
        assert!(assembled.trace.history_turns_included < history.len());
        assert!(assembled.trace.history_turns_included >= 1);
    }

    #[test]
    fn extracts_think_nya_and_preset_options_into_thinking_and_sparks() {
        let raw = "<think_nya>\n内部构思喵\n</think_nya><!-- </think> -->\n<game>\n夜色落在车窗上。\n</game>\n<options>\n<option>乖乖叫一声主人</option>\n<option>抬头反问她的名字</option>\n<option>沉默着移开视线</option>\n</options>";
        let (cleaned, thinking) = extract_thinking_blocks(raw);
        assert_eq!(thinking.as_deref(), Some("内部构思喵"));
        assert!(!cleaned.contains("think_nya"));
        assert!(cleaned.contains("夜色落在车窗上。"));

        let (beats, sparks, _, _) = parse_direct_narrative_output(raw, "林安", "zh", &[]);
        assert_eq!(beats.len(), 1);
        assert_eq!(
            sparks,
            vec![
                "乖乖叫一声主人".to_string(),
                "抬头反问她的名字".to_string(),
                "沉默着移开视线".to_string(),
            ]
        );
    }

    #[test]
    fn injects_optional_typography_guide_into_external_preset_only_when_enabled() {
        use crate::domain::stage::PromptBlock;

        let mut preset = default_direct_narrative_preset();
        preset.builtin = false;
        preset.prompts = vec![
            PromptBlock {
                id: "p_sys".into(),
                name: "Head".into(),
                identifier: "main".into(),
                role: PromptRole::System,
                content: "EXTERNAL_HEAD".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 10,
            },
            PromptBlock {
                id: "p_anchor_u".into(),
                name: "Anchor".into(),
                identifier: "anchor_u".into(),
                role: PromptRole::User,
                content: "ANCHOR_USER".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 20,
            },
            PromptBlock {
                id: "p_hist".into(),
                name: "Chat History".into(),
                identifier: "chatHistory".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 30,
            },
        ];
        let card = sample_card();
        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_typo",
            turn_index: 1,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            global_vars: &mut global,
            last_user_message: "",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        let enabled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &[],
                current_user_text: "看看桌上的胸针",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "zh",
                regex_scripts: &[],
                user_persona_name: "旅人",
                user_persona_description: "",
                story_summary: "",
                author_note: "",
                author_note_depth: 4,
                author_note_role: PromptRole::System,
                prune_old_status_blocks: false,
                keep_recent_status_turns: 2,
                hidden_archived_turns: 0,
                stat_data: None,
                all_lorebook_entries: &[],
            all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
                inject_typography_guide: true,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
            },
            &ctx,
            &mut state,
        );
        assert_eq!(enabled.trace.messages[0].role, "system");
        assert!(enabled.trace.messages[0].content.contains("用『』标出"));
        assert!(enabled.trace.messages[1..]
            .iter()
            .all(|m| m.role != "system"));
    }

    #[test]
    fn injects_memory_tables_at_low_depth_d1_to_preserve_history_cache_prefix() {
        let mut preset = default_direct_narrative_preset();
        preset.role_merge = RoleMergeStrategy::Native;
        let card = sample_card();
        let history = vec![
            HistoryTurnPair {
                node_id: None,
                user_text: Some("第一幕进入大厅".into()),
                assistant_text: "大厅壁炉正暖。".into(),
            },
            HistoryTurnPair {
                node_id: None,
                user_text: Some("第二幕走上楼梯".into()),
                assistant_text: "二楼走廊铺着暗红地毯。".into(),
            },
        ];
        let mut tables = crate::service::performance::default_theater_memory_tables();
        tables[0].rows.push(vec![
            "21:00".into(),
            "二楼走廊".into(),
            "暖黄壁灯".into(),
            "艾莉在侧".into(),
            "寻找书房".into(),
        ]);
        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_mem_d1",
            turn_index: 3,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            global_vars: &mut global,
            last_user_message: "第二幕走上楼梯",
            last_char_message: "二楼走廊铺着暗红地毯。",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };
        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history,
                current_user_text: "推开最深处的木门",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "zh",
                regex_scripts: &[],
                user_persona_name: "旅人",
                user_persona_description: "",
                story_summary: "",
                author_note: "",
                author_note_depth: 4,
                author_note_role: PromptRole::System,
                prune_old_status_blocks: false,
                keep_recent_status_turns: 2,
                hidden_archived_turns: 0,
                stat_data: None,
                all_lorebook_entries: &[],
            all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &tables,
                memory_table_enabled: true,
                memory_table_auto_extract: false,
                recalled_memories: &[],
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
            },
            &ctx,
            &mut state,
        );
        let hist_last_pos = assembled
            .trace
            .messages
            .iter()
            .position(|m| m.content.contains("二楼走廊铺着暗红地毯"))
            .expect("history message present");
        let ledger_pos = assembled
            .trace
            .messages
            .iter()
            .position(|m| m.source.contains("Memory Ledger @D1"))
            .expect("memory ledger injected at @D1");
        let cur_user_pos = assembled
            .trace
            .messages
            .iter()
            .position(|m| m.source == "当前玩家输入")
            .expect("current user input present");
        assert!(
            hist_last_pos < ledger_pos && ledger_pos < cur_user_pos,
            "Memory Ledger must appear AFTER all history turns and BEFORE current user input"
        );
    }

    #[test]
    fn recovers_escaped_story_body_stuffed_inside_think_nya_tool_argument() {
        let raw = "<think_nya>\n喵~本喵先构思一下细节。好，开始写！&lt;/think_nya&gt;\n&lt;game_content&gt;\n车门滑开时，一股凉气从车厢里漫出来。\n&lt;/game_content&gt;\n&lt;options&gt;\n&lt;option&gt;低头系好安全带&lt;/option&gt;\n&lt;option&gt;转头看向窗外梧桐树&lt;/option&gt;\n&lt;/options&gt;\n&lt;summary&gt;\n清晨上车前往学校。\n&lt;/summary&gt;\n</think_nya><!--</think>-->";
        let (cleaned, thinking) = extract_thinking_blocks(raw);
        let think = thinking.expect("real thinking preserved");
        assert!(think.contains("本喵先构思一下细节"));
        assert!(!think.contains("车门滑开时"));
        assert!(cleaned.contains("<game>"));
        assert!(cleaned.contains("车门滑开时，一股凉气从车厢里漫出来。"));
        assert!(!cleaned.contains("&lt;game_content&gt;"));

        let (beats, sparks, _, _) = parse_direct_narrative_output(raw, "旁白", "zh", &[]);
        assert_eq!(beats.len(), 1);
        assert!(beats[0].display_text.contains("车门滑开时"));
        assert_eq!(sparks, vec!["低头系好安全带", "转头看向窗外梧桐树"]);
    }

    #[test]
    fn does_not_false_trigger_recovery_on_backticked_tag_examples_in_thinking() {
        let raw = "<think_nya>\n检查格式：用 `&lt;/think_nya&gt;` 闭合思考，正文写在 `&lt;game&gt;` 里。正在构思中...";
        assert!(recover_escaped_body_from_thinking_wrapper(raw).is_none());
        let (cleaned, thinking) = extract_thinking_blocks(raw);
        assert!(cleaned.is_empty());
        assert!(thinking.unwrap_or_default().contains("检查格式"));
    }

    #[test]
    fn recovers_escaped_body_even_when_preceded_by_separate_think_block() {
        let raw = "<think>\nRaw model pre-reasoning.\n</think>\n<think_nya>\n喵~本喵先梳理人物。&lt;/think_nya&gt;\n&lt;game_content&gt;\n雨滴落在石板路上，灯火在雾里晕开。\n&lt;/game_content&gt;\n&lt;options&gt;\n&lt;option&gt;推开铁门&lt;/option&gt;\n&lt;/options&gt;\n</think_nya>";
        let (cleaned, thinking) = extract_thinking_blocks(raw);
        let think = thinking.expect("combined thinking preserved");
        assert!(think.contains("Raw model pre-reasoning"));
        assert!(think.contains("本喵先梳理人物"));
        assert!(!think.contains("雨滴落在石板路上"));
        assert!(cleaned.contains("<game>"));
        assert!(cleaned.contains("雨滴落在石板路上，灯火在雾里晕开。"));

        let (beats, sparks, _, _) = parse_direct_narrative_output(raw, "旁白", "zh", &[]);
        assert!(beats[0].display_text.contains("雨滴落在石板路上"));
        assert_eq!(sparks, vec!["推开铁门"]);
    }

    #[test]
    fn sinks_non_constant_green_light_lorebook_entries_to_tail_when_enabled() {
        let mut preset = default_direct_narrative_preset();
        preset.role_merge = RoleMergeStrategy::Native;
        let card = sample_card();
        let history = vec![HistoryTurnPair {
            node_id: Some("n1".into()),
            user_text: Some("走进灯塔一层。".into()),
            assistant_text: "木梯发出轻微声响。".into(),
        }];
        let lore_hits = vec![
            AttributedLoreHit {
                worldbook_name: "学院设定".into(),
                hit: LorebookMatch {
                    id: "blue_const".into(),
                    name: "世界法则（蓝灯）".into(),
                    content: "STATIC_BLUE_LIGHT_RULE".into(),
                    priority: 50,
                    order: 10,
                    position: LorebookPosition::BeforeChar,
                    depth: 4,
                    role: PromptRole::System,
                    score: 2.0,
                    matched_by_keyword: false,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: true,
                },
            },
            AttributedLoreHit {
                worldbook_name: "学院设定".into(),
                hit: LorebookMatch {
                    id: "green_dynamic".into(),
                    name: "灯塔秘闻（绿灯）".into(),
                    content: "DYNAMIC_GREEN_LIGHT_LORE".into(),
                    priority: 20,
                    order: 20,
                    position: LorebookPosition::AfterChar,
                    depth: 4,
                    role: PromptRole::System,
                    score: 1.0,
                    matched_by_keyword: true,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: false,
                },
            },
        ];

        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_sink",
            turn_index: 2,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            global_vars: &mut global,
            last_user_message: "",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history,
                current_user_text: "继续上楼。",
                lore_hits: &lore_hits,
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "zh",
                regex_scripts: &[],
                user_persona_name: "旅人",
                user_persona_description: "",
                story_summary: "",
                author_note: "",
                author_note_depth: 4,
                author_note_role: PromptRole::System,
                prune_old_status_blocks: false,
                keep_recent_status_turns: 2,
                hidden_archived_turns: 0,
                stat_data: None,
                all_lorebook_entries: &[],
                all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: true,
            },
            &ctx,
            &mut state,
        );

        let blue_pos = assembled
            .trace
            .messages
            .iter()
            .position(|m| m.content.contains("STATIC_BLUE_LIGHT_RULE"))
            .expect("constant blue-light lore should stay in top prefix");
        let hist_pos = assembled
            .trace
            .messages
            .iter()
            .position(|m| m.content.contains("木梯发出轻微声响"))
            .expect("history message present");
        let green_pos = assembled
            .trace
            .messages
            .iter()
            .position(|m| m.content.contains("DYNAMIC_GREEN_LIGHT_LORE"))
            .expect("green-light lore should be injected at @D1");
        let cur_user_pos = assembled
            .trace
            .messages
            .iter()
            .position(|m| m.source == "当前玩家输入")
            .expect("current user input present");

        assert!(blue_pos < hist_pos, "constant entry must remain before history");
        assert!(
            hist_pos < green_pos && green_pos < cur_user_pos,
            "dynamic green-light entry must sink to @D1 (after history, before current user)"
        );
        let green_trace = assembled
            .trace
            .lorebook_hits
            .iter()
            .find(|h| h.entry_id == "green_dynamic")
            .expect("green hit trace present");
        assert_eq!(green_trace.position, LorebookPosition::AtDepth);
        assert_eq!(green_trace.depth, 1);
    }

    #[test]
    fn stride_eviction_keeps_anchor_stable_on_append_and_evicts_in_batches_on_overflow() {
        let mut preset = default_direct_narrative_preset();
        preset.role_merge = RoleMergeStrategy::Native;
        // 6_000 chars -> 2_000 token total context budget
        preset.sampling.context_budget_chars = 6_000;
        let card = sample_card();
        let make_turn = |i: usize| HistoryTurnPair {
            node_id: Some(format!("node_{i}")),
            user_text: Some(format!("Turn {i}: explore the western corridor.")),
            assistant_text: format!(
                "Turn {i} narrative: {}",
                "The rain patters against the arched library windows while candle flames flicker steadily. "
                    .repeat(8)
            ),
        };

        let ctx = CbsContext {
            char_name: "Elaina",
            user_name: "Traveler",
            session_id: "s_stride",
            turn_index: 12,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            global_vars: &mut global,
            last_user_message: "",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        // 1. Overflow with 12 turns -> batch eviction sets a new anchor well below 100% budget.
        let history_12: Vec<HistoryTurnPair> = (0..12).map(make_turn).collect();
        let run1 = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history_12,
                current_user_text: "Next step.",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "en",
                regex_scripts: &[],
                user_persona_name: "Traveler",
                user_persona_description: "",
                story_summary: "",
                author_note: "",
                author_note_depth: 4,
                author_note_role: PromptRole::System,
                prune_old_status_blocks: false,
                keep_recent_status_turns: 2,
                hidden_archived_turns: 0,
                stat_data: None,
                all_lorebook_entries: &[],
                all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
            },
            &ctx,
            &mut state,
        );
        let anchor_after_overflow = run1
            .next_history_window_anchor_node_id
            .clone()
            .expect("overflow must emit a stride anchor node id");
        assert_ne!(anchor_after_overflow, "node_0");
        assert!(run1.trace.history_turns_included >= 2);
        assert!(run1.trace.history_turns_included < history_12.len());

        // 2. Append 1 more turn while passing `anchor_after_overflow` -> suffix still fits
        //    because batch eviction freed ~18% headroom, so anchor MUST NOT move!
        let mut history_13 = history_12;
        history_13.push(make_turn(12));
        let run2 = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history_13,
                current_user_text: "Another step.",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "en",
                regex_scripts: &[],
                user_persona_name: "Traveler",
                user_persona_description: "",
                story_summary: "",
                author_note: "",
                author_note_depth: 4,
                author_note_role: PromptRole::System,
                prune_old_status_blocks: false,
                keep_recent_status_turns: 2,
                hidden_archived_turns: 0,
                stat_data: None,
                all_lorebook_entries: &[],
                all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
                inject_typography_guide: false,
                history_window_anchor_node_id: Some(anchor_after_overflow.as_str()),
                sink_green_light_to_tail: false,
            },
            &ctx,
            &mut state,
        );
        assert_eq!(
            run2.next_history_window_anchor_node_id.as_deref(),
            Some(anchor_after_overflow.as_str()),
            "appending within stride headroom must preserve the exact anchor for KV cache hit"
        );
        assert_eq!(
            run2.trace.history_turns_included,
            run1.trace.history_turns_included + 1
        );

        // 3. Stale anchor (e.g. after branch rewind) falls back cleanly to full branch.
        let short_branch: Vec<HistoryTurnPair> = (0..2).map(make_turn).collect();
        let run3 = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &short_branch,
                current_user_text: "Rewound turn.",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "en",
                regex_scripts: &[],
                user_persona_name: "Traveler",
                user_persona_description: "",
                story_summary: "",
                author_note: "",
                author_note_depth: 4,
                author_note_role: PromptRole::System,
                prune_old_status_blocks: false,
                keep_recent_status_turns: 2,
                hidden_archived_turns: 0,
                stat_data: None,
                all_lorebook_entries: &[],
                all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
                inject_typography_guide: false,
                history_window_anchor_node_id: Some("deleted_branch_node"),
                sink_green_light_to_tail: false,
            },
            &ctx,
            &mut state,
        );
        assert_eq!(run3.trace.history_turns_included, 2);
        assert_eq!(run3.next_history_window_anchor_node_id, None);
    }

    #[test]
    fn extracts_cot_and_custom_suffix_cot_tags_and_strips_global_update_variable_with_no_leading_gap() {
        let raw = "\n\n<cot>\n全局节奏把控\n</cot>\n<PLOT_COT>\n伏笔回收\n</PLOT_COT>\n<inner_cot phase=\"2\">\n角色心理活动\n</inner_cot>\n<scene-plan_cot>光照细节</scene-plan_cot>\n\n<GlobalUpdateVariable_nsfw_body>\n[{\"op\":\"replace\",\"path\":\"/body/mood\",\"value\":\"shy\"}]\n</GlobalUpdateVariable_nsfw_body>\n\n   \n窗外雪色微明，她指尖轻轻拂过杯沿。\n「醒得比我想象中早呢。」";

        let (cleaned, thinking) = extract_thinking_blocks(raw);
        let think = thinking.expect("all cot variants should be extracted into thinking");
        assert!(think.contains("全局节奏把控"));
        assert!(think.contains("伏笔回收"));
        assert!(think.contains("角色心理活动"));
        assert!(think.contains("光照细节"));
        assert!(!cleaned.contains("_cot"));
        assert!(!cleaned.contains("<cot>"));

        let (preview, stream_think) = extract_stream_preview_and_thinking(raw, true);
        assert!(stream_think.is_some());
        assert_eq!(
            preview,
            "窗外雪色微明，她指尖轻轻拂过杯沿。\n「醒得比我想象中早呢。」"
        );
        assert!(!preview.contains("GlobalUpdateVariable"));
        assert!(!preview.starts_with('\n') && !preview.starts_with(' '));

        let (beats, _, _, _) = parse_direct_narrative_output(raw, "艾莉", "zh", &[]);
        assert_eq!(
            beats[0].display_text,
            "窗外雪色微明，她指尖轻轻拂过杯沿。\n「醒得比我想象中早呢。」"
        );
        assert!(!beats[0].display_text.contains("GlobalUpdateVariable"));
        assert!(!beats[0].display_text.contains("伏笔回收"));

        // History status-block pruning also strips `<GlobalUpdateVariable_*>`.
        let hist_clean = strip_status_blocks_for_prompt(
            "   \n\n<GlobalUpdateVariable_nsfw_body>[{\"op\":\"replace\",\"path\":\"/x\",\"value\":1}]</GlobalUpdateVariable_nsfw_body>\n\n她转过身。",
        );
        assert_eq!(hist_clean, "她转过身。");

        // Streaming unclosed `<inner_cot>` and unclosed `<GlobalUpdateVariable_nsfw_body>` never leak.
        let (p_cot, t_cot) = extract_stream_preview_and_thinking("<inner_cot>推演中……", true);
        assert_eq!(p_cot, "");
        assert_eq!(t_cot.as_deref(), Some("推演中……"));

        let (p_mvu, _) = extract_stream_preview_and_thinking(
            "雨声淅沥。\n<GlobalUpdateVariable_nsfw_body>\n[{\"op\":\"replace\"",
            true,
        );
        assert_eq!(p_mvu, "雨声淅沥。");

        let (p_partial, _) =
            extract_stream_preview_and_thinking("雨声淅沥。\n<GlobalUpdateVariable_ns", true);
        assert_eq!(p_partial, "雨声淅沥。");

        // Incremental StreamPreviewState handles `<cot>` followed by `<plot_cot>` cleanly.
        let mut st = StreamPreviewState::default();
        let (s1, t1) = st.extract("<cot>思考A</cot>\n第一句。", true);
        assert_eq!(s1, "第一句。");
        assert_eq!(t1.as_deref(), Some("思考A"));
        let (s2, t2) = st.extract("<cot>思考A</cot>\n第一句。\n<plot_cot>补思B</plot_cot>\n第二句。", true);
        assert_eq!(s2, "第一句。\n\n第二句。");
        assert!(t2.unwrap_or_default().contains("补思B"));
    }

    #[test]
    fn computes_exact_st_message_depth_and_expands_lorebook_and_prompts_lazily_in_order() {
        use crate::domain::stage::PromptBlock;

        let mut preset = default_direct_narrative_preset();
        preset.builtin = false;
        preset.role_merge = RoleMergeStrategy::Native;
        preset.prompts = vec![
            PromptBlock {
                id: "p_init".into(),
                name: "Init Var".into(),
                identifier: "init_var".into(),
                role: PromptRole::System,
                content: "{{setvar::tone::冷冽}}<% setGlobalVar('g_arc', '第一幕'); %>系统头".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 1,
            },
            PromptBlock {
                id: "p_wi".into(),
                name: "WI Before".into(),
                identifier: "worldInfoBefore".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 2,
            },
            PromptBlock {
                id: "p_char".into(),
                name: "Char Desc".into(),
                identifier: "charDescription".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 3,
            },
            PromptBlock {
                id: "p_hist".into(),
                name: "History".into(),
                identifier: "chatHistory".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 4,
            },
        ];

        let mut card = sample_card();
        card.description = "语气={{getvar::tone}}|篇章={{getglobalvar::g_arc}}|前置={{getvar::wb_init}}".into();

        // Out-of-order lore_hits: `wb_consumer` (order=10) arrives BEFORE `wb_init` (order=-2).
        // Sorting by order before EJS/CBS expansion ensures `wb_init` runs first!
        let lore_hits = vec![
            AttributedLoreHit {
                worldbook_name: "设定".into(),
                hit: LorebookMatch {
                    id: "wb_consumer".into(),
                    name: "读取条目".into(),
                    content: "WI_READ=<%= getvar('wb_init') %> WI_SECRET".into(),
                    priority: 50,
                    order: 10,
                    position: LorebookPosition::BeforeChar,
                    depth: 4,
                    role: PromptRole::System,
                    score: 1.0,
                    matched_by_keyword: true,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: true,
                },
            },
            AttributedLoreHit {
                worldbook_name: "设定".into(),
                hit: LorebookMatch {
                    id: "wb_init".into(),
                    name: "公共函数".into(),
                    content: "<% setvar('wb_init', 'READY'); %>".into(),
                    priority: 10,
                    order: -2,
                    position: LorebookPosition::BeforeChar,
                    depth: 4,
                    role: PromptRole::System,
                    score: 1.0,
                    matched_by_keyword: true,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: true,
                },
            },
        ];

        // 1) `min_depth: Some(1)` on AiOutput MUST match latest AI reply (depth = 1 when current user exists).
        // 2) `min_depth: Some(3)` on AiOutput MUST match 2nd-latest AI reply (depth = 3), NOT latest AI (depth = 1).
        // 3) `WorldInfo` regex runs on worldbook entries and does NOT re-run on chat turns.
        let regex_scripts = vec![
            RegexScript {
                id: "hide_latest_cot".into(),
                name: "Hide CoT minDepth=1".into(),
                enabled: true,
                find_regex: "/<plan>[\\s\\S]*?<\\/plan>/gi".into(),
                replace_string: "".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: Some(1),
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            RegexScript {
                id: "prune_depth3_summary".into(),
                name: "Prune Summary minDepth=3".into(),
                enabled: true,
                find_regex: "/<mini_sum>[\\s\\S]*?<\\/mini_sum>/gi".into(),
                replace_string: "".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: Some(3),
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            RegexScript {
                id: "wi_only".into(),
                name: "WorldInfo Only".into(),
                enabled: true,
                find_regex: "/WI_SECRET/g".into(),
                replace_string: "WI_CLEAN".into(),
                placement: vec![RegexPlacement::WorldInfo],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
        ];

        let history = vec![
            HistoryTurnPair {
                node_id: Some("n0".into()),
                user_text: Some("第一问".into()),
                assistant_text: "旧回复<plan>旧思考</plan><mini_sum>旧总结</mini_sum> WI_SECRET".into(),
            },
            HistoryTurnPair {
                node_id: Some("n1".into()),
                user_text: Some("第二问".into()),
                assistant_text: "最新回复<plan>最新思考</plan><mini_sum>最新总结</mini_sum>".into(),
            },
        ];

        let ctx = CbsContext {
            char_name: "顾清澜",
            user_name: "龙傲天",
            session_id: "s_depth",
            turn_index: 3,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            global_vars: &mut global,
            last_user_message: "当前输入",
            last_char_message: "最新回复",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history,
                current_user_text: "当前输入",
                lore_hits: &lore_hits,
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "zh",
                regex_scripts: &regex_scripts,
                user_persona_name: "龙傲天",
                user_persona_description: "",
                story_summary: "",
                author_note: "",
                author_note_depth: 4,
                author_note_role: PromptRole::System,
                prune_old_status_blocks: false,
                keep_recent_status_turns: 2,
                hidden_archived_turns: 0,
                stat_data: None,
                all_lorebook_entries: &[],
                all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
            },
            &ctx,
            &mut state,
        );

        let all_text: Vec<&str> = assembled.trace.messages.iter().map(|m| m.content.as_str()).collect();
        // 1. Lazy expansion + sorted lorebook init propagated into consumer & charDescription
        assert!(all_text.iter().any(|c| c.contains("WI_READ=READY WI_CLEAN")));
        assert!(all_text.iter().any(|c| c.contains("语气=冷冽|篇章=第一幕|前置=READY")));
        assert_eq!(global.get("g_arc").map(String::as_str), Some("第一幕"));

        // 2. Exact ST depth: latest AI (depth=1) stripped `<plan>` (`minDepth=1`), kept `<mini_sum>` (`minDepth=3`).
        let latest_ai = assembled
            .trace
            .messages
            .iter()
            .find(|m| m.content.contains("最新回复"))
            .expect("latest AI present");
        assert!(!latest_ai.content.contains("最新思考"));
        assert!(latest_ai.content.contains("<mini_sum>最新总结</mini_sum>"));

        // 3. Older AI (depth=3) stripped BOTH `<plan>` and `<mini_sum>`, and kept `WI_SECRET` untouched
        //    because `WorldInfo` regex only runs on worldbook entries, not chat turns!
        let older_ai = assembled
            .trace
            .messages
            .iter()
            .find(|m| m.content.contains("旧回复"))
            .expect("older AI present");
        assert!(!older_ai.content.contains("旧思考"));
        assert!(!older_ai.content.contains("旧总结"));
        assert!(older_ai.content.contains("WI_SECRET"));
    }

    #[test]
    fn sinks_builtin_stage_state_and_rag_to_d1_preserving_prefix_cache_order() {
        let mut preset = default_direct_narrative_preset();
        preset.builtin = true;
        preset.role_merge = RoleMergeStrategy::Native;
        let card = sample_card();
        let history = vec![
            HistoryTurnPair {
                node_id: Some("n1".into()),
                user_text: Some("第一幕进入大厅".into()),
                assistant_text: "大厅壁炉正暖。".into(),
            },
            HistoryTurnPair {
                node_id: Some("n2".into()),
                user_text: Some("第二幕走向露台".into()),
                assistant_text: "夜风掠过栏杆。".into(),
            },
        ];
        let mut tables = crate::service::performance::default_theater_memory_tables();
        tables[0].rows.push(vec![
            "22:00".into(),
            "二楼露台".into(),
            "冷蓝月色".into(),
            "艾莉在侧".into(),
            "眺望远海".into(),
        ]);
        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_d1_sink",
            turn_index: 3,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            global_vars: &mut global,
            last_user_message: "看向远方灯塔",
            last_char_message: "夜风掠过栏杆。",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        let rag_a = vec![RecalledHistoryExcerpt {
            node_id: "old_1".into(),
            chapter_index: 1,
            excerpt: "远古记忆A：港口初遇。".into(),
            score: 0.9,
            matched_by_semantic: true,
        }];
        let rag_b = vec![RecalledHistoryExcerpt {
            node_id: "old_2".into(),
            chapter_index: 2,
            excerpt: "远古记忆B：钟楼誓约。".into(),
            score: 0.92,
            matched_by_semantic: true,
        }];

        let run_a = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history,
                current_user_text: "看向远方灯塔",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "# 当前舞台状态\n- lighting: warm_dusk",
                voice_lang: "zh",
                regex_scripts: &[],
                user_persona_name: "旅人",
                user_persona_description: "",
                story_summary: "",
                author_note: "",
                author_note_depth: 4,
                author_note_role: PromptRole::System,
                prune_old_status_blocks: false,
                keep_recent_status_turns: 2,
                hidden_archived_turns: 0,
                stat_data: None,
                all_lorebook_entries: &[],
                all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &tables,
                memory_table_enabled: true,
                memory_table_auto_extract: false,
                recalled_memories: &rag_a,
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
            },
            &ctx,
            &mut state,
        );

        let run_b = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history,
                current_user_text: "看向远方灯塔",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "# 当前舞台状态\n- lighting: moonlit_storm",
                voice_lang: "zh",
                regex_scripts: &[],
                user_persona_name: "旅人",
                user_persona_description: "",
                story_summary: "",
                author_note: "",
                author_note_depth: 4,
                author_note_role: PromptRole::System,
                prune_old_status_blocks: false,
                keep_recent_status_turns: 2,
                hidden_archived_turns: 0,
                stat_data: None,
                all_lorebook_entries: &[],
                all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &tables,
                memory_table_enabled: true,
                memory_table_auto_extract: false,
                recalled_memories: &rag_b,
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
            },
            &ctx,
            &mut state,
        );

        let hist_last_pos = run_a
            .trace
            .messages
            .iter()
            .position(|m| m.content.contains("夜风掠过栏杆"))
            .expect("last history message present");
        let stage_pos = run_a
            .trace
            .messages
            .iter()
            .position(|m| m.source.contains("当前舞台状态"))
            .expect("stage state at @D1");
        let rag_pos = run_a
            .trace
            .messages
            .iter()
            .position(|m| m.source.contains("远古剧情精准召回"))
            .expect("history RAG at @D1");
        let ledger_pos = run_a
            .trace
            .messages
            .iter()
            .position(|m| m.source.contains("Memory Ledger @D1"))
            .expect("Memory Ledger at @D1");
        let cur_user_pos = run_a
            .trace
            .messages
            .iter()
            .position(|m| m.source == "当前玩家输入")
            .expect("current user input present");

        assert!(
            hist_last_pos < stage_pos
                && stage_pos < rag_pos
                && rag_pos < ledger_pos
                && ledger_pos < cur_user_pos,
            "expected history ({hist_last_pos}) < stage@D1 ({stage_pos}) < RAG@D1 ({rag_pos}) < ledger@D1 ({ledger_pos}) < current_user ({cur_user_pos})"
        );

        // Changing stage_state_note and recalled_memories must leave the entire prefix
        // (pre_history + all historical turns up through hist_last_pos) 100% byte-identical!
        assert_eq!(
            run_a.messages[..=hist_last_pos],
            run_b.messages[..=hist_last_pos],
            "pre_history + historical turns prefix must remain byte-static when stage_state_note or RAG changes"
        );
    }

    #[test]
    fn reserves_bounded_output_tokens_in_history_budget_without_starving_on_huge_max_tokens() {
        assert_eq!(compute_output_reserve_tokens(None, 64_000), 2_048);
        assert_eq!(compute_output_reserve_tokens(Some(512), 64_000), 1_024);
        assert_eq!(compute_output_reserve_tokens(Some(4_096), 64_000), 4_096);
        assert_eq!(compute_output_reserve_tokens(Some(65_535), 64_000), 8_192);
        assert_eq!(compute_output_reserve_tokens(Some(65_535), 2_000), 500);

        let card = sample_card();
        let long_turn = "The storm lantern casts long amber shadows across the archive floor while rain strikes the leaded glass. ".repeat(14);
        let history: Vec<HistoryTurnPair> = (0..18)
            .map(|i| HistoryTurnPair {
                node_id: Some(format!("n_{i}")),
                user_text: Some(format!("Turn {i} prompt.")),
                assistant_text: long_turn.clone(),
            })
            .collect();
        let ctx = CbsContext {
            char_name: "Elaina",
            user_name: "Traveler",
            session_id: "s_reserve",
            turn_index: 18,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            global_vars: &mut global,
            last_user_message: "Continue.",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        // 24_000 chars -> 8_000 context_budget_tokens.
        // max_tokens = 1_024 reserves 1_024; max_tokens = 65_535 reserves capped 2_000 (= 8_000 / 4).
        // Verify huge max_tokens = 65_535 leaves strict room for history (doesn't starve to 1 turn)
        // while reserving more headroom than max_tokens = 1_024.
        let mut preset_small = default_direct_narrative_preset();
        preset_small.sampling.context_budget_chars = 24_000;
        preset_small.sampling.max_tokens = Some(1_024);

        let mut preset_huge = preset_small.clone();
        preset_huge.sampling.max_tokens = Some(65_535);

        let res_small = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset_small,
                card: &card,
                history: &history,
                current_user_text: "Continue.",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "en",
                regex_scripts: &[],
                user_persona_name: "Traveler",
                user_persona_description: "",
                story_summary: "",
                author_note: "",
                author_note_depth: 4,
                author_note_role: PromptRole::System,
                prune_old_status_blocks: false,
                keep_recent_status_turns: 2,
                hidden_archived_turns: 0,
                stat_data: None,
                all_lorebook_entries: &[],
                all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
            },
            &ctx,
            &mut state,
        );
        let res_huge = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset_huge,
                card: &card,
                history: &history,
                current_user_text: "Continue.",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "en",
                regex_scripts: &[],
                user_persona_name: "Traveler",
                user_persona_description: "",
                story_summary: "",
                author_note: "",
                author_note_depth: 4,
                author_note_role: PromptRole::System,
                prune_old_status_blocks: false,
                keep_recent_status_turns: 2,
                hidden_archived_turns: 0,
                stat_data: None,
                all_lorebook_entries: &[],
                all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
            },
            &ctx,
            &mut state,
        );

        assert!(
            res_huge.trace.history_turns_included >= 6,
            "capped output reserve must not starve history on max_tokens=65535 (got {} turns)",
            res_huge.trace.history_turns_included
        );
        assert!(
            res_huge.trace.estimated_tokens <= res_huge.trace.context_budget_tokens - 2_000 + 256,
            "history must leave bounded output reserve headroom"
        );
        assert!(
            res_huge.trace.history_turns_included <= res_small.trace.history_turns_included,
            "larger output reserve must never include more history than smaller reserve"
        );
    }
}
