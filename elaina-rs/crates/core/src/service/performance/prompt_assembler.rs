//! Multi-turn SillyTavern-compatible Prompt Assembler and Direct Narrative metadata parser.
//!
//! Assembles true `system` / `user` / `assistant` message arrays from story-tree history,
//! ordered `PromptBlock` slots, `@D` in-chat depth injections, multi-position Worldbook hits,
//! CBS variable expansion, role-merging strategies, and optional Assistant Prefill.

use serde_json::{json, Value};

use crate::domain::stage::{
    CameraCue, CharacterCard, InjectionPosition, LorebookHitTrace, LorebookMatch, LorebookPosition,
    OutputProtocolMode, PrefillMode, PresenceLevel, PromptAssemblyTrace, PromptRole,
    PromptTraceMessage, RegexPlacement, RegexScript, RoleMergeStrategy, SceneDirective, StageBeat,
    StageSurface, TheaterPreset, STAGE_BEAT_SCHEMA_ID,
};
use crate::service::performance::cbs_macros::{
    expand_cbs_macros_stateful, CbsContext, CbsRuntimeState,
};
use crate::service::performance::regex_engine::apply_regex_scripts;
use crate::service::performance::scene_compiler::clean_opening_speech_text;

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
}

fn is_box_drawing_char(ch: char) -> bool {
    matches!(
        ch,
        '┌' | '┐'
            | '└'
            | '┘'
            | '├'
            | '┤'
            | '┬'
            | '┴'
            | '┼'
            | '─'
            | '│'
            | '╔'
            | '╗'
            | '╚'
            | '╝'
            | '╠'
            | '╣'
            | '╦'
            | '╩'
            | '╬'
            | '═'
            | '║'
            | '╭'
            | '╮'
            | '╰'
            | '╯'
            | '━'
            | '┃'
    )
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
            || trimmed.ends_with('│')
            || trimmed.ends_with('┃')
            || trimmed.ends_with('║');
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
            r"(?is)```(?:status|stats|state|statusbar|状态栏)\s*\r?\n[\s\S]*?(?:```|$)",
            r"(?m)(?:^|\n)\s*【(?:状态栏|当前状态|角色状态|属性状态)】\s*\n(?:[^\n]*[:：][^\n]+\n?){2,}",
            r"(?is)\n?\[(?:status|stats|state|statusbar|状态栏|状态)\][\s\S]*$",
            r"(?is)\n?<(?:status|stats|state|statusbar|状态栏)(?:\s[^>]*)?>[\s\S]*$",
        ]
        .iter()
        .filter_map(|p| regex::Regex::new(p).ok())
        .collect()
    });
    let fenced_generic = FENCED_GENERIC_RE.get_or_init(|| {
        regex::Regex::new(r"(?is)```(?:text|txt|plain|markdown|md|yaml|ascii)?[ \t]*\r?\n([\s\S]*?)(?:```|$)")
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
                let inner = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                if looks_like_status_panel_body(inner) {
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

    // Expand character fields once (static prefix ordering preserved for cloud prompt caching)
    let char_desc = expand_cbs_macros_stateful(&card.description, cbs_ctx, cbs_state);
    let char_pers = expand_cbs_macros_stateful(&card.personality, cbs_ctx, cbs_state);
    let char_scenario = expand_cbs_macros_stateful(&card.scenario, cbs_ctx, cbs_state);
    let char_sys = expand_cbs_macros_stateful(&card.system_prompt, cbs_ctx, cbs_state);
    let char_examples = expand_cbs_macros_stateful(&card.mes_example, cbs_ctx, cbs_state);
    let char_post_history =
        expand_cbs_macros_stateful(&card.post_history_instructions, cbs_ctx, cbs_state);
    let expanded_persona_desc =
        expand_cbs_macros_stateful(input.user_persona_description, cbs_ctx, cbs_state);
    let expanded_story_summary =
        expand_cbs_macros_stateful(input.story_summary, cbs_ctx, cbs_state);
    let expanded_author_note = expand_cbs_macros_stateful(input.author_note, cbs_ctx, cbs_state);

    // Partition lorebook hits by position and build diagnostic hit trace
    let mut lore_before: Vec<(i32, String)> = Vec::new();
    let mut lore_after: Vec<(i32, String)> = Vec::new();
    let mut depth_injections: Vec<DepthInjection> = Vec::new();
    let mut lore_traces: Vec<LorebookHitTrace> = Vec::new();

    for item in input.lore_hits {
        let expanded = expand_cbs_macros_stateful(&item.hit.content, cbs_ctx, cbs_state);
        if expanded.trim().is_empty() {
            continue;
        }
        let reason = if item.hit.constant {
            "常驻".to_string()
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
    let user_rx = apply_regex_scripts(
        input.current_user_text,
        input.regex_scripts,
        RegexPlacement::UserInput,
        false,
    );
    applied_regex_names.extend(user_rx.applied_names);
    warnings.extend(user_rx.warnings);
    let effective_user_text = expand_cbs_macros_stateful(&user_rx.output, cbs_ctx, cbs_state);

    // Prepare protocol framing block
    let protocol_block = build_protocol_instruction(preset.output_mode, &card.name, input.voice_lang);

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

        let resolved_content = match ident {
            "worldInfoBefore" => {
                saw_wi_before = true;
                if lore_before_text.is_empty() {
                    String::new()
                } else {
                    format!("# 世界观设定（角色前）\n{lore_before_text}")
                }
            }
            "worldInfoAfter" => {
                saw_wi_after = true;
                if lore_after_text.is_empty() {
                    String::new()
                } else {
                    format!("# 世界观设定（命中典籍）\n{lore_after_text}")
                }
            }
            "personaDescription" | "userPersona" => {
                saw_persona = true;
                if expanded_persona_desc.trim().is_empty() {
                    String::new()
                } else {
                    let pname = input.user_persona_name.trim();
                    let label = if pname.is_empty() { cbs_ctx.user_name } else { pname };
                    format!("# 玩家人设档案 · {label}\n{}", expanded_persona_desc.trim())
                }
            }
            "charDescription" => {
                let mut parts = Vec::new();
                if !char_desc.trim().is_empty() {
                    parts.push(format!("# 角色档案 · {}\n{}", card.name, char_desc.trim()));
                }
                if !char_sys.trim().is_empty() {
                    parts.push(format!("# 卡片补充设定\n{}", char_sys.trim()));
                }
                parts.join("\n\n")
            }
            "charPersonality" => {
                if char_pers.trim().is_empty() {
                    String::new()
                } else {
                    format!("# 性格特征\n{}", char_pers.trim())
                }
            }
            "scenario" => {
                if char_scenario.trim().is_empty() {
                    String::new()
                } else {
                    format!("# 场景背景\n{}", char_scenario.trim())
                }
            }
            "dialogueExamples" => {
                if char_examples.trim().is_empty() {
                    String::new()
                } else {
                    format!("# 对话文风范例\n{}", char_examples.trim())
                }
            }
            "postHistory" => {
                saw_post_history = true;
                let custom = expand_cbs_macros_stateful(&block.content, cbs_ctx, cbs_state);
                let mut parts = Vec::new();
                if !char_post_history.trim().is_empty() {
                    parts.push(char_post_history.trim().to_string());
                }
                if !custom.trim().is_empty() {
                    parts.push(custom.trim().to_string());
                }
                parts.join("\n\n")
            }
            _ => expand_cbs_macros_stateful(&block.content, cbs_ctx, cbs_state),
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
            content: format!("# 玩家人设档案 · {label}\n{}", expanded_persona_desc.trim()),
        });
    }
    if !saw_wi_before && !lore_before_text.is_empty() {
        pre_history.push(DraftMessage {
            role: PromptRole::System,
            source: "世界书（角色前）".into(),
            content: format!("# 世界观设定\n{lore_before_text}"),
        });
    }
    if !saw_wi_after && !lore_after_text.is_empty() {
        pre_history.push(DraftMessage {
            role: PromptRole::System,
            source: "世界书（命中典籍）".into(),
            content: format!("# 本轮命中世界书\n{lore_after_text}"),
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
    if !input.stage_state_note.trim().is_empty() {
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

    // Budget calculation for history messages
    let fixed_chars: usize = pre_history
        .iter()
        .chain(post_history_rel.iter())
        .map(|m| m.content.chars().count())
        .sum::<usize>()
        + depth_injections
            .iter()
            .map(|d| d.content.chars().count())
            .sum::<usize>()
        + effective_user_text.chars().count();
    let total_budget = preset.sampling.context_budget_chars.max(4000);
    let history_budget = total_budget.saturating_sub(fixed_chars);

    // Build true multi-turn chat history from newest backwards within budget
    let mut selected_history: Vec<DraftMessage> = Vec::new();
    let mut used_history_chars = 0usize;
    let mut history_turns_included = 0usize;
    let mut pruned_status_turns = 0usize;

    for (rev_idx, pair) in input.history.iter().rev().enumerate() {
        let mut turn_msgs = Vec::new();
        if let Some(u) = pair.user_text.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let rx = apply_regex_scripts(u, input.regex_scripts, RegexPlacement::PromptOnly, false);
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
            let rx = apply_regex_scripts(
                &candidate_text,
                input.regex_scripts,
                RegexPlacement::PromptOnly,
                false,
            );
            turn_msgs.push(DraftMessage {
                role: PromptRole::Assistant,
                source: format!("历史角色 #{rev_idx}"),
                content: rx.output,
            });
        }
        let turn_chars: usize = turn_msgs.iter().map(|m| m.content.chars().count()).sum();
        if history_turns_included > 0 && used_history_chars + turn_chars > history_budget {
            break;
        }
        used_history_chars += turn_chars;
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
    let expanded_prefill = expand_cbs_macros_stateful(&preset.assistant_prefill, cbs_ctx, cbs_state);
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
    let merged = apply_role_merge(combined, preset.role_merge);
    let total_chars: usize = merged.iter().map(|m| m.content.chars().count()).sum();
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

    applied_regex_names.sort();
    applied_regex_names.dedup();

    let trace = PromptAssemblyTrace {
        preset_id: preset.id.clone(),
        preset_name: preset.name.clone(),
        output_mode: preset.output_mode,
        total_chars,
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
             在全部正文及状态栏写完后，请在最后另起一行附带一段极简舞台标签（不会展示给读者，仅用于驱动立绘与下一轮灵感）：\n\
             <stage mood=\"gentle|happy|surprised|shy|sad|angry|calm|teasing\" camera=\"focus_speaker|wide|close_up|center\" scene=\"可选英文场景标签\" lighting=\"可选光影\" bgm=\"可选氛围\"/>\n\
             <sparks>选项一 | 选项二 | 选项三</sparks>"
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

    if strategy == RoleMergeStrategy::StrictAlternating {
        // Convert non-leading System messages into User-side `[System Note]` blocks
        let mut passed_leading_system = false;
        for m in &mut msgs {
            if m.role != PromptRole::System {
                passed_leading_system = true;
            } else if passed_leading_system {
                m.role = PromptRole::User;
                m.content = format!("[System Note]\n{}", m.content);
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

/// Extract `<think>...</think>`, `<thinking>...</thinking>`, and `<thought>...</thought>`
/// blocks (including trailing unclosed streaming blocks) from raw model output.
/// Returns `(cleaned_prose, extracted_thinking)` so CoT never pollutes visible prose,
/// TTS speech extraction, or subsequent prompt history.
pub fn extract_thinking_blocks(raw: &str) -> (String, Option<String>) {
    let mut text = raw.to_string();
    let mut chunks: Vec<String> = Vec::new();

    // 1. Extract complete closed thinking blocks (case-insensitive).
    for pat in [
        r"(?is)<think\b[^>]*>([\s\S]*?)</think>",
        r"(?is)<thinking\b[^>]*>([\s\S]*?)</thinking>",
        r"(?is)<thought\b[^>]*>([\s\S]*?)</thought>",
    ] {
        if let Ok(re) = regex::Regex::new(pat) {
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
    for pat in [
        r"(?is)<think\b[^>]*>([\s\S]*)$",
        r"(?is)<thinking\b[^>]*>([\s\S]*)$",
        r"(?is)<thought\b[^>]*>([\s\S]*)$",
    ] {
        if let Ok(re) = regex::Regex::new(pat) {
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
    }

    // 3. Trim partial unclosed opening/closing tag prefix at the end of stream buffer.
    for prefix in [
        "<think", "</think", "<thinking", "</thinking", "<thought", "</thought",
    ] {
        if let Some(idx) = text.to_ascii_lowercase().rfind(prefix) {
            if !text[idx..].contains('>') {
                text.truncate(idx);
            }
        }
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

/// Strip `<think>` blocks and incomplete or complete trailing `<stage .../>` / `<sparks>...</sparks>`
/// tags while streaming DirectNarrative prose so readers never see CoT or control markup flicker.
pub fn strip_direct_narrative_tags_for_stream(raw: &str) -> String {
    let (mut text, _) = extract_thinking_blocks(raw);
    // Remove complete <stage .../> or <stage ...>...</stage>
    if let Ok(re) = regex::Regex::new(r"(?is)<stage\b[^>]*(?:/>|>[\s\S]*?</stage>)") {
        text = re.replace_all(&text, "").into_owned();
    }
    // Remove complete <sparks>...</sparks>
    if let Ok(re) = regex::Regex::new(r"(?is)<sparks\b[^>]*>[\s\S]*?</sparks>") {
        text = re.replace_all(&text, "").into_owned();
    }
    // Trim partial unclosed <stage or <sparks tag at the very end of the stream buffer
    for prefix in ["<stage", "<sparks", "</sparks", "</stage"] {
        if let Some(idx) = text.to_ascii_lowercase().rfind(prefix) {
            if !text[idx..].contains('>') {
                text.truncate(idx);
            }
        }
    }
    text.trim_end().to_string()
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

    if let Ok(re) = regex::Regex::new(r"(?is)<stage\b([^>]*?)(?:/>|>[\s\S]*?</stage>)") {
        if let Some(caps) = re.captures(raw) {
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
    }

    let mut sparks: Vec<String> = Vec::new();
    if let Ok(re) = regex::Regex::new(r"(?is)<sparks\b[^>]*>([\s\S]*?)</sparks>") {
        if let Some(caps) = re.captures(raw) {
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
    }
}
