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
    expand_cbs_macros_stateful, CbsContext, CbsRuntimeState,
};
use crate::service::performance::ejs_template::EjsEvalSession;
use crate::service::performance::history_rag::RecalledHistoryExcerpt;
use crate::service::performance::memory_table::{
    build_memory_table_update_protocol, format_memory_tables_for_prompt, strip_memory_table_tags,
    TheaterMemoryTable,
};
use crate::service::performance::mvu_engine::strip_mvu_tags_for_display_and_history;
use crate::service::performance::regex_engine::{
    apply_regex_scripts, apply_regex_scripts_with_depth,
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
    pub user_text: Option<String>,
    pub assistant_text: String,
}

#[derive(Debug, Clone)]
pub struct AssembledPrompt {
    pub messages: Vec<Value>,
    pub trace: PromptAssemblyTrace,
    pub prefill_prefix: String,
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
    pub guided_instruction: Option<&'a str>,
    pub memory_tables: &'a [TheaterMemoryTable],
    pub memory_table_enabled: bool,
    pub memory_table_auto_extract: bool,
    pub recalled_memories: &'a [RecalledHistoryExcerpt],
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
    let ejs_global_vars = cbs_state.global_vars.clone();
    let mut ejs_session = EjsEvalSession::new(
        cbs_ctx.char_name,
        cbs_ctx.user_name,
        ejs_last_user,
        ejs_last_char,
        ejs_stat_data,
        &ejs_global_vars,
        input.all_lorebook_entries,
        &preset.prompts,
        &ejs_history_messages,
    );
    let mut expand_field = |raw: &str,
                            cbs_state: &mut CbsRuntimeState<'_>,
                            warnings: &mut Vec<String>,
                            ejs_count: &mut usize|
     -> String {
        let after_ejs = if raw.contains("<%") {
            let res = ejs_session.evaluate(raw, cbs_state.local_vars);
            if res.evaluated {
                *ejs_count += 1;
            }
            warnings.extend(res.warnings);
            res.output
        } else {
            raw.to_string()
        };
        expand_cbs_macros_stateful(&after_ejs, cbs_ctx, cbs_state)
    };

    // Expand character fields once (static prefix ordering preserved for cloud prompt caching)
    let char_desc = expand_field(&card.description, cbs_state, &mut warnings, &mut ejs_eval_count);
    let char_pers = expand_field(&card.personality, cbs_state, &mut warnings, &mut ejs_eval_count);
    let char_scenario = expand_field(&card.scenario, cbs_state, &mut warnings, &mut ejs_eval_count);
    let char_sys = expand_field(&card.system_prompt, cbs_state, &mut warnings, &mut ejs_eval_count);
    let char_examples = expand_field(&card.mes_example, cbs_state, &mut warnings, &mut ejs_eval_count);
    let char_post_history = expand_field(
        &card.post_history_instructions,
        cbs_state,
        &mut warnings,
        &mut ejs_eval_count,
    );
    let expanded_persona_desc = expand_field(
        input.user_persona_description,
        cbs_state,
        &mut warnings,
        &mut ejs_eval_count,
    );
    let expanded_story_summary = expand_field(
        input.story_summary,
        cbs_state,
        &mut warnings,
        &mut ejs_eval_count,
    );
    let expanded_author_note = expand_field(
        input.author_note,
        cbs_state,
        &mut warnings,
        &mut ejs_eval_count,
    );

    // Partition lorebook hits by position and build diagnostic hit trace
    let mut lore_before: Vec<(i32, String)> = Vec::new();
    let mut lore_after: Vec<(i32, String)> = Vec::new();
    let mut depth_injections: Vec<DepthInjection> = Vec::new();
    let mut lore_traces: Vec<LorebookHitTrace> = Vec::new();

    for item in input.lore_hits {
        let expanded = expand_field(
            &item.hit.content,
            cbs_state,
            &mut warnings,
            &mut ejs_eval_count,
        );
        if expanded.trim().is_empty() {
            continue;
        }
        let reason = if item.hit.constant {
            "常驻".to_string()
        } else if item.hit.matched_by_sticky {
            "粘滞保持 (Sticky)".to_string()
        } else if item.hit.matched_by_keyword {
            "关键词".to_string()
        } else if item.hit.matched_by_recursion {
            "递归触发".to_string()
        } else if item.hit.matched_by_semantic {
            format!("语义 {:.2}", item.hit.score)
        } else {
            "命中".to_string()
        };
        lore_traces.push(LorebookHitTrace {
            worldbook_name: item.worldbook_name.clone(),
            entry_id: item.hit.id.clone(),
            entry_name: item.hit.name.clone(),
            position: item.hit.position,
            depth: item.hit.depth,
            reason,
            score: item.hit.score,
            chars: expanded.chars().count(),
        });
        match item.hit.position {
            LorebookPosition::BeforeChar => lore_before.push((item.hit.order, expanded)),
            LorebookPosition::AfterChar => lore_after.push((item.hit.order, expanded)),
            LorebookPosition::AtDepth => depth_injections.push(DepthInjection {
                depth: item.hit.depth,
                order: item.hit.order,
                role: item.hit.role,
                source: format!("世界书「{}」@D{}", item.hit.name, item.hit.depth),
                content: expanded,
            }),
        }
    }
    lore_before.sort_by_key(|(order, _)| *order);
    lore_after.sort_by_key(|(order, _)| *order);

    let lore_before_text = lore_before
        .into_iter()
        .map(|(_, c)| c)
        .collect::<Vec<_>>()
        .join("\n\n");
    let lore_after_text = lore_after
        .into_iter()
        .map(|(_, c)| c)
        .collect::<Vec<_>>()
        .join("\n\n");

    // Apply UserInput regex scripts to current user text
    let user_rx = apply_regex_scripts_with_depth(
        input.current_user_text,
        input.regex_scripts,
        RegexPlacement::UserInput,
        false,
        Some(0),
    );
    applied_regex_names.extend(user_rx.applied_names);
    warnings.extend(user_rx.warnings);
    let effective_user_text = expand_cbs_macros_stateful(&user_rx.output, cbs_ctx, cbs_state);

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

    // Collect pre-history, post-history, and in-chat blocks from preset prompt stack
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
                if expanded_persona_desc.trim().is_empty() {
                    String::new()
                } else if use_builtin_headers {
                    let pname = input.user_persona_name.trim();
                    let label = if pname.is_empty() { cbs_ctx.user_name } else { pname };
                    format!("# 玩家人设档案 · {label}\n{}", expanded_persona_desc.trim())
                } else {
                    expanded_persona_desc.trim().to_string()
                }
            }
            "charDescription" => {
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
                if char_pers.trim().is_empty() {
                    String::new()
                } else if use_builtin_headers {
                    format!("# 性格特征\n{}", char_pers.trim())
                } else {
                    char_pers.trim().to_string()
                }
            }
            "scenario" => {
                if char_scenario.trim().is_empty() {
                    String::new()
                } else if use_builtin_headers {
                    format!("# 场景背景\n{}", char_scenario.trim())
                } else {
                    char_scenario.trim().to_string()
                }
            }
            "dialogueExamples" => {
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
                let custom =
                    expand_field(&block.content, cbs_state, &mut warnings, &mut ejs_eval_count);
                let mut parts = Vec::new();
                if !char_post_history.trim().is_empty() {
                    parts.push(char_post_history.trim().to_string());
                }
                if !custom.trim().is_empty() {
                    parts.push(custom.trim().to_string());
                }
                parts.join("\n\n")
            }
            _ => expand_field(&block.content, cbs_state, &mut warnings, &mut ejs_eval_count),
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

    // Ensure unmatched worldbook sections, player persona, story summary & stage notes are never silently dropped.
    if !saw_persona && !expanded_persona_desc.trim().is_empty() {
        let pname = input.user_persona_name.trim();
        let label = if pname.is_empty() { cbs_ctx.user_name } else { pname };
        pre_history.push(DraftMessage {
            role: PromptRole::System,
            source: format!("玩家人设 · {label}"),
            content: if preset.builtin {
                format!("# 玩家人设档案 · {label}\n{}", expanded_persona_desc.trim())
            } else {
                expanded_persona_desc.trim().to_string()
            },
        });
    }
    if !saw_wi_before && !lore_before_text.is_empty() {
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
    if !saw_wi_after && !lore_after_text.is_empty() {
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
    // imported SillyTavern presets manage their own anchors/time/scene framing and must
    // not have a mid-chat system block inserted after pre-history user/assistant anchors.
    if (preset.builtin || preset.output_mode == OutputProtocolMode::DirectorNdjson)
        && !input.stage_state_note.trim().is_empty()
    {
        pre_history.push(DraftMessage {
            role: PromptRole::System,
            source: "当前舞台状态".into(),
            content: input.stage_state_note.trim().to_string(),
        });
    }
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
            pre_history.push(DraftMessage {
                role: PromptRole::System,
                source: "结构化记忆表册 (Memory Ledger)".into(),
                content: format!("# 结构化记忆表册（当前剧情事实）\n{md_tables}"),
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
        pre_history.push(DraftMessage {
            role: PromptRole::System,
            source: format!("远古剧情精准召回 (RAG · {} 段)", input.recalled_memories.len()),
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
    if !expanded_author_note.trim().is_empty() {
        depth_injections.push(DepthInjection {
            depth: input.author_note_depth,
            order: 85,
            role: input.author_note_role,
            source: format!("作者注释 (@D{})", input.author_note_depth),
            content: format!("[Author's Note]\n{}", expanded_author_note.trim()),
        });
    }
    if !saw_post_history && !char_post_history.trim().is_empty() {
        depth_injections.push(DepthInjection {
            depth: 0,
            order: 95,
            role: PromptRole::System,
            source: "角色卡 Post-History @D0".into(),
            content: char_post_history,
        });
    }
    if let Some(raw_guide) = input
        .guided_instruction
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let expanded_guide = expand_field(raw_guide, cbs_state, &mut warnings, &mut ejs_eval_count);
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
    let history_token_budget = context_budget_tokens.saturating_sub(fixed_tokens);

    // Build true multi-turn chat history from newest backwards within real token budget
    let mut selected_history: Vec<DraftMessage> = Vec::new();
    let mut used_history_tokens = 0usize;
    let mut history_turns_included = 0usize;
    let mut pruned_status_turns = 0usize;

    for (rev_idx, pair) in input.history.iter().rev().enumerate() {
        let mut turn_msgs = Vec::new();
        if let Some(u) = pair.user_text.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let rx = apply_regex_scripts_with_depth(
                u,
                input.regex_scripts,
                RegexPlacement::UserInput,
                false,
                Some(rev_idx + 1),
            );
            applied_regex_names.extend(rx.applied_names);
            warnings.extend(rx.warnings);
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
                    pruned_status_turns += 1;
                    stripped
                } else {
                    assistant_trimmed.to_string()
                }
            } else {
                assistant_trimmed.to_string()
            };
            let rx = apply_regex_scripts_with_depth(
                &candidate_text,
                input.regex_scripts,
                RegexPlacement::AiOutput,
                false,
                Some(rev_idx),
            );
            applied_regex_names.extend(rx.applied_names);
            warnings.extend(rx.warnings);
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
        if history_turns_included > 0 && used_history_tokens + turn_tokens > history_token_budget {
            break;
        }
        used_history_tokens += turn_tokens;
        history_turns_included += 1;
        // Prepend turn_msgs in reverse order because we reverse at the end
        for msg in turn_msgs.into_iter().rev() {
            selected_history.push(msg);
        }
    }
    selected_history.reverse();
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

    // Apply prompt-wide `PromptOnly` regex scripts across all outgoing messages
    // (covering system / character card / worldbook / history / current user prompt).
    let has_prompt_only_scripts = input.regex_scripts.iter().any(|s| {
        s.enabled
            && !s.find_regex.trim().is_empty()
            && s.placement.contains(&RegexPlacement::PromptOnly)
            && (!s.markdown_only || s.prompt_only)
    });
    if has_prompt_only_scripts {
        for msg in &mut merged {
            let rx = apply_regex_scripts(
                &msg.content,
                input.regex_scripts,
                RegexPlacement::PromptOnly,
                false,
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
    }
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

/// Extract `<think>...</think>`, `<thinking>...</thinking>`, and `<thought>...</thought>`
/// blocks (including trailing unclosed streaming blocks) from raw model output.
/// Returns `(cleaned_prose, extracted_thinking)` so CoT never pollutes visible prose,
/// TTS speech extraction, or subsequent prompt history.
pub fn extract_thinking_blocks(raw: &str) -> (String, Option<String>) {
    use std::sync::LazyLock;

    static CLOSED_THINK_RES: LazyLock<[regex::Regex; 3]> = LazyLock::new(|| {
        [
            regex::Regex::new(r"(?is)<think\b[^>]*>([\s\S]*?)</think>").expect("valid think re"),
            regex::Regex::new(r"(?is)<thinking\b[^>]*>([\s\S]*?)</thinking>")
                .expect("valid thinking re"),
            regex::Regex::new(r"(?is)<thought\b[^>]*>([\s\S]*?)</thought>")
                .expect("valid thought re"),
        ]
    });
    static OPEN_THINK_RES: LazyLock<[regex::Regex; 3]> = LazyLock::new(|| {
        [
            regex::Regex::new(r"(?is)<think\b[^>]*>([\s\S]*)$").expect("valid open think re"),
            regex::Regex::new(r"(?is)<thinking\b[^>]*>([\s\S]*)$")
                .expect("valid open thinking re"),
            regex::Regex::new(r"(?is)<thought\b[^>]*>([\s\S]*)$").expect("valid open thought re"),
        ]
    });

    if !raw.contains('<') {
        return (raw.trim_start_matches(['\r', '\n']).to_string(), None);
    }

    let mut text = raw.to_string();
    let mut chunks: Vec<String> = Vec::new();

    // 1. Extract complete closed thinking blocks (case-insensitive).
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

    // 2. Extract trailing unclosed <think> / <thinking> / <thought> block (streaming or truncated).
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
        "<think", "</think", "<thinking", "</thinking", "<thought", "</thought",
    ] {
        if let Some(rel) = tail_lower.rfind(prefix) {
            let abs = tail_start + rel;
            if !text[abs..].contains('>') {
                cut_at = Some(cut_at.map_or(abs, |prev| prev.min(abs)));
            }
        }
    }
    if let Some(idx) = cut_at {
        text.truncate(idx);
    }

    let cleaned = text.trim_start_matches(['\r', '\n']).to_string();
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

    if !text.contains('<') {
        return text.trim_end().to_string();
    }

    // Remove complete <stage .../> or <stage ...>...</stage>
    if STAGE_TAG_RE.is_match(&text) {
        text = STAGE_TAG_RE.replace_all(&text, "").into_owned();
    }
    // Remove complete <sparks>...</sparks>
    if SPARKS_TAG_RE.is_match(&text) {
        text = SPARKS_TAG_RE.replace_all(&text, "").into_owned();
    }
    // Remove complete MVU update blocks, memory table updates & card HTML placeholders
    text = strip_mvu_tags_for_display_and_history(&text);
    text = strip_memory_table_tags(&text);
    // Trim partial unclosed control/MVU tag at the very end of the stream buffer.
    // Unclosed multi-line MVU/table blocks may span hundreds of chars, so scan from the last '<' or tail.
    let lower = text.to_ascii_lowercase();
    let mut mvu_cut: Option<usize> = None;
    for prefix in [
        "<updatevariable",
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
    let tail_start = tail_char_start(&text, 64);
    let tail_lower = text[tail_start..].to_ascii_lowercase();
    let mut ctrl_cut: Option<usize> = None;
    for prefix in ["<stage", "<sparks", "</sparks", "</stage"] {
        if let Some(rel) = tail_lower.rfind(prefix) {
            let abs = tail_start + rel;
            if !text[abs..].contains('>') {
                ctrl_cut = Some(ctrl_cut.map_or(abs, |prev| prev.min(abs)));
            }
        }
    }
    if let Some(idx) = ctrl_cut {
        text.truncate(idx);
    }
    text.trim_end().to_string()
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

    if let Some(caps) = PARSE_STAGE_RE.captures(raw) {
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
    if let Some(caps) = PARSE_SPARKS_RE.captures(raw) {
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

    let cleaned_prose = strip_direct_narrative_tags_for_stream(raw);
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
                user_text: None,
                assistant_text: "学弟，来啦？".into(),
            },
            HistoryTurnPair {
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
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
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
                user_text: Some("第一轮输入".into()),
                assistant_text: "第一轮回复".into(),
            },
            HistoryTurnPair {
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
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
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
                user_text: Some("第一句".into()),
                assistant_text: "第一段正文。\n[STATUS]\n好感: 10\n[/STATUS]".into(),
            },
            HistoryTurnPair {
                user_text: Some("第二句".into()),
                assistant_text: "第二段正文。\n[STATUS]\n好感: 20\n[/STATUS]".into(),
            },
            HistoryTurnPair {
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
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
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
            },
        ];

        let history = vec![HistoryTurnPair {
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
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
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
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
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
}
