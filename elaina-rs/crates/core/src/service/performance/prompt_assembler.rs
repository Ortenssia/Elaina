//! Multi-turn SillyTavern-compatible Prompt Assembler and Direct Narrative metadata parser.
//!
//! Assembles true `system` / `user` / `assistant` message arrays from story-tree history,
//! ordered `PromptBlock` slots, `@D` in-chat depth injections, multi-position Worldbook hits,
//! CBS variable expansion, role-merging strategies, and optional Assistant Prefill.

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Value};

use crate::domain::stage::{
    CameraCue, CharacterCard, InjectionPosition, LorebookEntry, LorebookHitTrace, LorebookMatch,
    LorebookPosition, OutputProtocolMode, PrefillMode, PresenceLevel, PromptAssemblyTrace,
    PromptRole, PromptTraceMessage, RegexPlacement, RegexScript, RoleMergeStrategy,
    SceneDirective, StageBeat, StageSurface, TheaterPreset, WorldInferenceCandidate,
    WorldInferenceDiagnostic, WorldInferenceReasonCode, STAGE_BEAT_SCHEMA_ID,
    WORLD_INFERENCE_MAX_CUE_CHARS, WORLD_INFERENCE_MAX_CUE_TOKENS,
};
use crate::service::performance::cbs_macros::{
    expand_cbs_macros_stateful_with_extras, CbsContext, CbsMacroExtras, CbsRuntimeState,
};
use crate::service::performance::ejs_template::{
    EjsChatMessage, EjsEvalSession, EjsWorldInfoOverride,
};
use crate::service::performance::history_rag::RecalledHistoryExcerpt;
use crate::service::performance::memory_table::{
    build_memory_table_update_protocol, build_memory_table_update_protocol_with_mvu,
    format_memory_tables_for_prompt_scoped, format_mvu_readonly_context_for_ledger,
    strip_memory_table_tags, MemoryTablePerspectiveScope, TheaterMemoryTable,
};
use crate::service::performance::mvu_engine::strip_mvu_tags_for_display_and_history;
use crate::service::performance::regex_engine::apply_regex_scripts_with_context;
use crate::service::performance::scene_compiler::clean_opening_speech_text;
use crate::service::performance::slash_engine::SlashPromptInjection;
/// Estimate real BPE token count using cached `tiktoken_rs` (`o200k_base` via `gpt-4o`).
/// Texts exceeding 128 KiB are chunked into `<= 64 KiB` UTF-8-safe slices and summed through
/// `tiktoken_rs` so long CJK/mixed prompts (50k–120k+ tokens) never hit a token under-estimation cliff.
pub fn estimate_prompt_tokens(text: &str) -> usize {
    if text.is_empty() {
        return 0;
    }
    const SINGLE_PASS_LIMIT_BYTES: usize = 131_072;
    const TIKTOKEN_CHUNK_BYTES: usize = 65_536;
    static BPE: std::sync::LazyLock<Option<&'static tiktoken_rs::CoreBPE>> =
        std::sync::LazyLock::new(|| tiktoken_rs::bpe_for_model("gpt-4o").ok());
    match *BPE {
        Some(bpe) => {
            if text.len() <= SINGLE_PASS_LIMIT_BYTES {
                return bpe.count_ordinary(text);
            }
            let mut total = 0usize;
            let mut start = 0usize;
            while start < text.len() {
                let mut end = (start + TIKTOKEN_CHUNK_BYTES).min(text.len());
                while end > start && !text.is_char_boundary(end) {
                    end -= 1;
                }
                if end < text.len() {
                    let mut search_start = end.saturating_sub(1024).max(start);
                    while search_start < end && !text.is_char_boundary(search_start) {
                        search_start += 1;
                    }
                    if let Some(nl_rel) = text[search_start..end].rfind('\n') {
                        let candidate = search_start + nl_rel + 1;
                        if candidate > start {
                            end = candidate;
                        }
                    }
                }
                if end == start {
                    if let Some(ch) = text[start..].chars().next() {
                        end = start + ch.len_utf8();
                    } else {
                        break;
                    }
                }
                total = total.saturating_add(bpe.count_ordinary(&text[start..end]));
                start = end;
            }
            total
        }
        None => {
            // Conservative CJK-aware fallback if BPE failed to initialize (~1.0 tok/CJK char, ~0.35 tok/ASCII char)
            let mut cjk = 0usize;
            let mut other = 0usize;
            for ch in text.chars() {
                if !ch.is_ascii() {
                    cjk += 1;
                } else {
                    other += 1;
                }
            }
            cjk.saturating_add(((other as f64) * 0.35).ceil() as usize)
                .max(1)
        }
    }
}

#[derive(Debug, Clone)]
pub struct AttributedLoreHit {
    pub worldbook_name: String,
    pub hit: LorebookMatch,
}

#[derive(Debug, Clone)]
pub struct RenderedLorebookHit {
    pub worldbook_name: String,
    pub entry_id: String,
    pub entry_name: String,
    pub position: LorebookPosition,
    pub depth: usize,
    pub outlet_name: Option<String>,
    pub rendered_content: String,
}

#[derive(Debug, Clone, Default)]
pub struct HistoryTurnPair {
    pub node_id: Option<String>,
    pub user_text: Option<String>,
    pub assistant_text: String,
    /// Optional base64 `data:image/...` URLs attached to this turn's user message.
    pub attachments: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct AssembledPrompt {
    pub messages: Vec<Value>,
    pub trace: PromptAssemblyTrace,
    pub rendered_lorebook_hits: Vec<RenderedLorebookHit>,
    pub prefill_prefix: String,
    pub next_history_window_anchor_node_id: Option<String>,
    /// Optional concise card-protocol preservation reminder (e.g. `<UpdateVariable>` +
    /// `<StatusPlaceHolderImpl/>`) generated when active card directives require structured
    /// variable updates alongside a preset output-format envelope or `SPreset` tool wrapper.
    pub card_protocol_guard: Option<String>,
    /// Surviving adopted world-inference candidate (if any) for post-commit suppression recording.
    pub world_inference_candidate: Option<WorldInferenceCandidate>,
}

struct DraftMessage {
    role: PromptRole,
    source: String,
    content: String,
    attachments: Vec<String>,
    cached_tokens: Option<usize>,
    /// True ONLY for chat-history turns and the current user message (which already ran
    /// `UserInput`/`AiOutput` regexes and participate in SillyTavern chat depth numbering).
    from_chat_history: bool,
    /// When true, structurally exempt from `PromptOnly` regex scripts (e.g. fenced `@D2` world cues).
    skip_prompt_only_regex: bool,
}

impl DraftMessage {
    fn new(role: PromptRole, source: String, content: String) -> Self {
        Self {
            role,
            source,
            content,
            attachments: Vec::new(),
            cached_tokens: None,
            from_chat_history: false,
            skip_prompt_only_regex: false,
        }
    }

    fn new_with_attachments(
        role: PromptRole,
        source: String,
        content: String,
        attachments: Vec<String>,
    ) -> Self {
        Self {
            role,
            source,
            content,
            attachments,
            cached_tokens: None,
            from_chat_history: false,
            skip_prompt_only_regex: false,
        }
    }

    fn new_chat(role: PromptRole, source: String, content: String) -> Self {
        Self {
            role,
            source,
            content,
            attachments: Vec::new(),
            cached_tokens: None,
            from_chat_history: true,
            skip_prompt_only_regex: false,
        }
    }

    fn new_chat_with_attachments(
        role: PromptRole,
        source: String,
        content: String,
        attachments: Vec<String>,
    ) -> Self {
        Self {
            role,
            source,
            content,
            attachments,
            cached_tokens: None,
            from_chat_history: true,
            skip_prompt_only_regex: false,
        }
    }

    fn token_count_with_overhead(&mut self) -> usize {
        if let Some(toks) = self.cached_tokens {
            toks
        } else {
            let image_toks = self.attachments.len().saturating_mul(256);
            let toks = estimate_prompt_tokens(&self.content)
                .saturating_add(4)
                .saturating_add(image_toks);
            self.cached_tokens = Some(toks);
            toks
        }
    }
}

fn find_pre_history_boundary_idx(pre_history: &[DraftMessage]) -> Option<usize> {
    pre_history.iter().position(|m| {
        m.content.contains("<<<|catgodml|historyStart>>>")
            || m.content.contains("catgodml|historyStart")
            || m.content.contains("<historyStart>")
    })
}

fn insert_into_pre_history_before_history_boundary(
    pre_history: &mut Vec<DraftMessage>,
    msg: DraftMessage,
) {
    if let Some(boundary_idx) = find_pre_history_boundary_idx(pre_history) {
        pre_history.insert(boundary_idx, msg);
    } else {
        pre_history.push(msg);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShedPriority {
    WorldInference,
    RecalledMemories,
    PersonaAnalyzer,
}

struct DepthInjection {
    depth: usize,
    order: i32,
    role: PromptRole,
    source: String,
    content: String,
    cached_tokens: Option<usize>,
    shed_tier: Option<ShedPriority>,
    skip_prompt_only_regex: bool,
    coalesce_native_d1: bool,
}

impl DepthInjection {
    fn new(depth: usize, order: i32, role: PromptRole, source: String, content: String) -> Self {
        Self {
            depth,
            order,
            role,
            source,
            content,
            cached_tokens: None,
            shed_tier: None,
            skip_prompt_only_regex: false,
            coalesce_native_d1: false,
        }
    }

    fn with_shed_tier(mut self, tier: ShedPriority) -> Self {
        self.shed_tier = Some(tier);
        self
    }

    fn with_skip_prompt_only_regex(mut self, skip: bool) -> Self {
        self.skip_prompt_only_regex = skip;
        self
    }

    fn with_coalesce_native_d1(mut self) -> Self {
        self.coalesce_native_d1 = true;
        self
    }

    fn token_count_with_overhead(&mut self) -> usize {
        if let Some(toks) = self.cached_tokens {
            toks
        } else {
            let toks = estimate_prompt_tokens(&self.content).saturating_add(4);
            self.cached_tokens = Some(toks);
            toks
        }
    }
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
    /// Optional base64 `data:image/...` URLs attached to the current user message.
    pub current_user_attachments: &'a [String],
    /// Ephemeral `@D0` system injections for this turn (e.g. TRPG `/roll` outcomes).
    pub extra_d0_injections: &'a [String],
    /// Read-only co-star character dossiers `(name, bio)` injected at `@D2`.
    pub guest_character_bios: &'a [(String, String)],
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PresetSlotState {
    Absent,
    Disabled,
    Enabled,
}

impl PresetSlotState {
    fn observe(&mut self, enabled: bool) {
        match (*self, enabled) {
            (_, true) => *self = Self::Enabled,
            (Self::Absent, false) => *self = Self::Disabled,
            (Self::Disabled | Self::Enabled, false) => {}
        }
    }

    fn is_absent(self) -> bool {
        self == Self::Absent
    }

    fn is_disabled(self) -> bool {
        self == Self::Disabled
    }
}

fn resolve_preset_slot_state(preset: &TheaterPreset, identifier: &str) -> PresetSlotState {
    let mut state = PresetSlotState::Absent;
    for block in &preset.prompts {
        if block.identifier == identifier {
            state.observe(block.enabled);
        }
    }
    state
}

fn normalize_outlet_key(outlet_name: Option<&str>, fallback_name: &str) -> String {
    outlet_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_name.trim())
        .to_ascii_lowercase()
}

fn text_references_named_outlet(content: &str, normalized_outlet_key: &str) -> bool {
    if normalized_outlet_key.is_empty() || !content.contains("{{") {
        return false;
    }
    let mut rest = content;
    while let Some(start) = rest.find("{{") {
        let after_open = &rest[start + 2..];
        let bytes = after_open.as_bytes();
        let mut depth = 1usize;
        let mut i = 0usize;
        let mut end = None;
        while i + 1 < bytes.len() {
            if bytes[i] == b'{' && bytes[i + 1] == b'{' {
                depth += 1;
                i += 2;
                continue;
            }
            if bytes[i] == b'}' && bytes[i + 1] == b'}' {
                depth -= 1;
                if depth == 0 {
                    end = Some(i);
                    break;
                }
                i += 2;
                continue;
            }
            i += 1;
        }
        let Some(end_idx) = end else {
            rest = after_open;
            continue;
        };
        let raw_inner = &after_open[..end_idx];
        let token = raw_inner.trim();
        if !token.starts_with("//") {
            if let Some(prefix) = token.get(..8) {
                if prefix.eq_ignore_ascii_case("outlet::") {
                    let candidate = token[8..].trim();
                    if candidate.eq_ignore_ascii_case(normalized_outlet_key) {
                        return true;
                    }
                }
            }
            if raw_inner.contains("{{")
                && text_references_named_outlet(raw_inner, normalized_outlet_key)
            {
                return true;
            }
        }
        rest = &after_open[end_idx + 2..];
    }
    false
}

fn preset_references_any_outlet(preset: &TheaterPreset) -> bool {
    preset.prompts.iter().any(|block| {
        block.enabled
            && block
                .content
                .to_ascii_lowercase()
                .contains("{{outlet::")
    })
}

fn preset_references_named_outlet(preset: &TheaterPreset, normalized_outlet_key: &str) -> bool {
    if normalized_outlet_key.is_empty() {
        return false;
    }
    preset.prompts.iter().any(|block| {
        block.enabled
            && !block.marker
            && text_references_named_outlet(&block.content, normalized_outlet_key)
    })
}

/// Returns whether `preset` allows lorebook entries at `pos` to enter the assembled prompt.
///
/// Single source of truth aligned with `assemble_theater_prompt_with_extras`:
/// - `BeforeChar`: allowed unless a `worldInfoBefore` marker exists in `preset.prompts` and all
///   occurrences are disabled (`Enabled` or `Absent` -> `true`; `Disabled` -> `false`).
/// - `AfterChar`: allowed unless a `worldInfoAfter` marker exists in `preset.prompts` and all
///   occurrences are disabled (`Enabled` or `Absent` -> `true`; `Disabled` -> `false`).
/// - `EMTop` / `EMBottom`: allowed unless a `dialogueExamples` marker exists in `preset.prompts`
///   and all occurrences are disabled (`Enabled` or `Absent` -> `true`; `Disabled` -> `false`).
/// - `ANTop` / `ANBottom` / `AtDepth`: always allowed (injected directly via Author's Note / `@D`
///   in-chat slots independent of pre-history marker toggles).
/// - `Outlet`: allowed only when at least one enabled block in `preset.prompts` references
///   `{{outlet::...}}`.
pub fn preset_allows_lorebook_position(preset: &TheaterPreset, pos: LorebookPosition) -> bool {
    match pos {
        LorebookPosition::BeforeChar => {
            !resolve_preset_slot_state(preset, "worldInfoBefore").is_disabled()
        }
        LorebookPosition::AfterChar => {
            !resolve_preset_slot_state(preset, "worldInfoAfter").is_disabled()
        }
        LorebookPosition::EMTop | LorebookPosition::EMBottom => {
            !resolve_preset_slot_state(preset, "dialogueExamples").is_disabled()
        }
        LorebookPosition::ANTop | LorebookPosition::ANBottom | LorebookPosition::AtDepth => true,
        LorebookPosition::Outlet => preset_references_any_outlet(preset),
    }
}

/// Returns whether `preset` allows a specific lorebook entry `hit` to enter the assembled prompt.
///
/// For `LorebookPosition::Outlet`, requires an exact case-insensitive `{{outlet::<name>}}` match
/// inside at least one enabled non-marker preset block (using `hit.outlet_name` or fallback
/// `hit.name`). For all other positions, delegates to `preset_allows_lorebook_position`.
pub fn preset_allows_lorebook_hit(preset: &TheaterPreset, hit: &LorebookEntry) -> bool {
    match hit.position {
        LorebookPosition::Outlet => {
            let key = normalize_outlet_key(hit.outlet_name.as_deref(), &hit.name);
            preset_references_named_outlet(preset, &key)
        }
        other => preset_allows_lorebook_position(preset, other),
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

/// Supplemental turn-level prompt context (persisted `/inject` entries, persona avatar,
/// idle duration, optional restricted-perspective Memory Ledger filter, and separate dynamic
/// `@D2` world-inference projection channel).
#[derive(Clone, Default)]
pub struct PromptAssemblyExtras<'a> {
    pub slash_injections: &'a [SlashPromptInjection],
    pub user_avatar_path: &'a str,
    pub idle_duration: &'a str,
    pub memory_table_perspective_scope: Option<&'a MemoryTablePerspectiveScope>,
    pub world_inference_cue: Option<&'a str>,
    pub world_inference_diagnostic: Option<&'a WorldInferenceDiagnostic>,
    pub world_inference_candidate: Option<&'a WorldInferenceCandidate>,
    pub evaluate_world_inference: Option<
        &'a dyn Fn(
            &[RenderedLorebookHit],
            bool,
        ) -> Option<crate::domain::stage::WorldInferenceOutput>,
    >,
    pub resolve_evicted_history_rag:
        Option<&'a dyn Fn(&[String]) -> Vec<RecalledHistoryExcerpt>>,
    /// Optional Phase 5.1 unified Token budget tier (`light` / `standard` / `deep`).
    /// When `Some(tier)`, governs modern long-context defaults (64K / 256K / 512K) and
    /// output reserve caps (8K / 16K / 32K) while still honoring explicit preset/model
    /// `context_budget_tokens` overrides.
    pub budget_tier: Option<crate::domain::stage::TheaterBudgetTier>,
}

impl std::fmt::Debug for PromptAssemblyExtras<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PromptAssemblyExtras")
            .field("slash_injections", &self.slash_injections)
            .field("user_avatar_path", &self.user_avatar_path)
            .field("idle_duration", &self.idle_duration)
            .field(
                "memory_table_perspective_scope",
                &self.memory_table_perspective_scope,
            )
            .field("world_inference_cue", &self.world_inference_cue)
            .field("world_inference_diagnostic", &self.world_inference_diagnostic)
            .field("world_inference_candidate", &self.world_inference_candidate)
            .field(
                "evaluate_world_inference",
                &self.evaluate_world_inference.as_ref().map(|_| "<fn>"),
            )
            .field(
                "resolve_evicted_history_rag",
                &self.resolve_evicted_history_rag.as_ref().map(|_| "<fn>"),
            )
            .field("budget_tier", &self.budget_tier)
            .finish()
    }
}

fn format_recalled_history_header(item: &RecalledHistoryExcerpt) -> String {
    match item
        .time_label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(label) => format!("[第 {} 幕 · {} · 往日原文摘录]", item.chapter_index, label),
        None => format!("[第 {} 幕原文摘录]", item.chapter_index),
    }
}

fn format_recalled_history_excerpt(item: &RecalledHistoryExcerpt) -> String {
    format!("{}\n{}", format_recalled_history_header(item), item.excerpt.trim())
}

fn format_recalled_memories_heading(current_time_label: Option<&str>) -> String {
    match current_time_label {
        Some(cur_time) => format!(
            "# 远古剧情精准召回（当前时间基准：{cur_time}；以下均为过往剧情原文摘录，请严格核对时间先后，切勿将前几日事件误述为今日发生）"
        ),
        None => "# 远古剧情精准召回（当前时间线过往原文片段，供细节核对，请注意与当前时间区分）".to_string(),
    }
}

pub fn assemble_theater_prompt(
    input: PromptAssemblyInput<'_>,
    cbs_ctx: &CbsContext<'_>,
    cbs_state: &mut CbsRuntimeState<'_>,
) -> AssembledPrompt {
    assemble_theater_prompt_with_extras(input, &PromptAssemblyExtras::default(), cbs_ctx, cbs_state)
}

pub fn assemble_theater_prompt_with_extras(
    input: PromptAssemblyInput<'_>,
    extras: &PromptAssemblyExtras<'_>,
    cbs_ctx: &CbsContext<'_>,
    cbs_state: &mut CbsRuntimeState<'_>,
) -> AssembledPrompt {
    let preset = input.preset;
    let card = input.card;
    let mut warnings: Vec<String> = Vec::new();
    let mut applied_regex_names: Vec<String> = Vec::new();
    let mut ejs_eval_count: usize = 0;

    let mut ejs_history_messages: Vec<String> = Vec::with_capacity(input.history.len() * 2 + 1);
    let mut ejs_chat_messages: Vec<EjsChatMessage> = Vec::with_capacity(input.history.len() * 2 + 1);
    for pair in input.history {
        if let Some(u) = pair.user_text.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            ejs_history_messages.push(u.to_string());
            ejs_chat_messages.push(EjsChatMessage {
                message: u.to_string(),
                is_user: true,
                name: cbs_ctx.user_name.to_string(),
            });
        }
        let a = pair.assistant_text.trim();
        if !a.is_empty() {
            ejs_history_messages.push(a.to_string());
            ejs_chat_messages.push(EjsChatMessage {
                message: a.to_string(),
                is_user: false,
                name: cbs_ctx.char_name.to_string(),
            });
        }
    }
    if !input.current_user_text.trim().is_empty() {
        let cur_u = input.current_user_text.trim().to_string();
        ejs_history_messages.push(cur_u.clone());
        ejs_chat_messages.push(EjsChatMessage {
            message: cur_u,
            is_user: true,
            name: cbs_ctx.user_name.to_string(),
        });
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
    .with_lorebook_book_names(input.all_lorebook_book_names)
    .with_chat_messages(&ejs_chat_messages)
    .with_run_type(cbs_state.generation_type);
    let activewi_overrides: std::cell::RefCell<Vec<EjsWorldInfoOverride>> =
        std::cell::RefCell::new(Vec::new());
    let mut cbs_roll_seq: usize = 0;
    let last_msg_id = Some(ejs_history_messages.len().saturating_sub(1));

    // Pre-partition lorebook hits by effective placement and sort deterministically by
    // `(order, id)` (and `Reverse(depth), order, id` for `@D`) BEFORE expanding EJS/CBS so
    // init entries (e.g. `order = -2` / `0`) always evaluate before entries reading their vars.
    let mut before_lore_items: Vec<&AttributedLoreHit> = Vec::new();
    let mut after_lore_items: Vec<&AttributedLoreHit> = Vec::new();
    let mut an_top_lore_items: Vec<&AttributedLoreHit> = Vec::new();
    let mut an_bottom_lore_items: Vec<&AttributedLoreHit> = Vec::new();
    let mut em_top_lore_items: Vec<&AttributedLoreHit> = Vec::new();
    let mut em_bottom_lore_items: Vec<&AttributedLoreHit> = Vec::new();
    let mut outlet_lore_items: Vec<&AttributedLoreHit> = Vec::new();
    let mut depth_lore_items: Vec<(&AttributedLoreHit, usize, bool)> = Vec::new();
    for item in input.lore_hits {
        let sink_allowed = input.sink_green_light_to_tail
            && preset_allows_lorebook_position(preset, item.hit.position);
        let (effective_position, effective_depth) =
            effective_lorebook_placement(&item.hit, sink_allowed);
        let sunk_to_tail = effective_position != item.hit.position;
        match effective_position {
            LorebookPosition::BeforeChar => before_lore_items.push(item),
            LorebookPosition::AfterChar => after_lore_items.push(item),
            LorebookPosition::ANTop => an_top_lore_items.push(item),
            LorebookPosition::ANBottom => an_bottom_lore_items.push(item),
            LorebookPosition::EMTop => em_top_lore_items.push(item),
            LorebookPosition::EMBottom => em_bottom_lore_items.push(item),
            LorebookPosition::Outlet => outlet_lore_items.push(item),
            LorebookPosition::AtDepth => depth_lore_items.push((item, effective_depth, sunk_to_tail)),
        }
    }
    before_lore_items.sort_by(|a, b| a.hit.order.cmp(&b.hit.order).then_with(|| a.hit.id.cmp(&b.hit.id)));
    after_lore_items.sort_by(|a, b| a.hit.order.cmp(&b.hit.order).then_with(|| a.hit.id.cmp(&b.hit.id)));
    an_top_lore_items.sort_by(|a, b| a.hit.order.cmp(&b.hit.order).then_with(|| a.hit.id.cmp(&b.hit.id)));
    an_bottom_lore_items.sort_by(|a, b| a.hit.order.cmp(&b.hit.order).then_with(|| a.hit.id.cmp(&b.hit.id)));
    em_top_lore_items.sort_by(|a, b| a.hit.order.cmp(&b.hit.order).then_with(|| a.hit.id.cmp(&b.hit.id)));
    em_bottom_lore_items.sort_by(|a, b| a.hit.order.cmp(&b.hit.order).then_with(|| a.hit.id.cmp(&b.hit.id)));
    outlet_lore_items.sort_by(|a, b| a.hit.order.cmp(&b.hit.order).then_with(|| a.hit.id.cmp(&b.hit.id)));
    depth_lore_items.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| a.0.hit.order.cmp(&b.0.hit.order))
            .then_with(|| a.0.hit.id.cmp(&b.0.hit.id))
    });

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

    let mut lore_traces: Vec<LorebookHitTrace> = Vec::new();
    let mut rendered_lorebook_hits: Vec<RenderedLorebookHit> = Vec::new();
    let consumed_outlets: std::cell::RefCell<std::collections::HashSet<String>> =
        std::cell::RefCell::new(std::collections::HashSet::new());

    struct PendingOutletHit<'a> {
        item: &'a AttributedLoreHit,
        normalized_key: String,
        rendered_content: String,
    }
    let mut pending_outlet_hits: Vec<PendingOutletHit<'_>> = Vec::new();

    // Expand `Outlet` worldbook entries first into `outlets_map` so any preset block, worldbook,
    // card field, or Author's Note can embed them via `{{outlet::name}}`.
    // Defer recording into `lore_traces` / `rendered_lorebook_hits` until after all prompt slots
    // expand so ONLY genuinely consumed named outlets are reported.
    let mut outlets_map: HashMap<String, String> = HashMap::new();
    for item in &outlet_lore_items {
        let base_cbs_extras = CbsMacroExtras {
            last_message_id: last_msg_id,
            user_avatar_path: extras.user_avatar_path,
            outlets: None,
            consumed_outlets: None,
            idle_duration: extras.idle_duration,
            char_description: &card.description,
            char_personality: &card.personality,
            char_scenario: &card.scenario,
            mes_examples: &card.mes_example,
            user_persona: input.user_persona_description,
            original: "",
        };
        let after_cbs = expand_cbs_macros_stateful_with_extras(
            &item.hit.content,
            cbs_ctx,
            cbs_state,
            &base_cbs_extras,
            &mut cbs_roll_seq,
        );
        let expanded = if after_cbs.contains("<%") {
            let res = ejs_session.evaluate_with_globals(
                &after_cbs,
                cbs_state.local_vars,
                cbs_state.global_vars,
            );
            if res.evaluated {
                ejs_eval_count += 1;
            }
            if !res.world_info_overrides.is_empty() {
                activewi_overrides
                    .borrow_mut()
                    .extend(res.world_info_overrides);
            }
            warnings.extend(res.warnings);
            if res.output.contains("{{") || res.output.contains('<') {
                expand_cbs_macros_stateful_with_extras(
                    &res.output,
                    cbs_ctx,
                    cbs_state,
                    &base_cbs_extras,
                    &mut cbs_roll_seq,
                )
            } else {
                res.output
            }
        } else {
            after_cbs
        };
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
        let outlet_key = normalize_outlet_key(item.hit.outlet_name.as_deref(), &item.hit.name);
        if outlet_key.is_empty() {
            continue;
        }
        outlets_map
            .entry(outlet_key.clone())
            .and_modify(|existing| {
                existing.push_str("\n\n");
                existing.push_str(&wi_rx.output);
            })
            .or_insert_with(|| wi_rx.output.clone());
        pending_outlet_hits.push(PendingOutletHit {
            item,
            normalized_key: outlet_key,
            rendered_content: wi_rx.output,
        });
    }

    let cbs_extras = CbsMacroExtras {
        last_message_id: last_msg_id,
        user_avatar_path: extras.user_avatar_path,
        outlets: (!outlets_map.is_empty()).then_some(&outlets_map),
        consumed_outlets: Some(&consumed_outlets),
        idle_duration: extras.idle_duration,
        char_description: &card.description,
        char_personality: &card.personality,
        char_scenario: &card.scenario,
        mes_examples: &card.mes_example,
        user_persona: input.user_persona_description,
        original: "",
    };

    let original_override = std::cell::RefCell::new(String::new());
    let mut expand_field = |raw: &str,
                            cbs_state: &mut CbsRuntimeState<'_>,
                            warnings: &mut Vec<String>,
                            ejs_count: &mut usize,
                            roll_seq: &mut usize|
     -> String {
        let local_consumed: std::cell::RefCell<std::collections::HashSet<String>> =
            std::cell::RefCell::new(std::collections::HashSet::new());
        let orig_ref = original_override.borrow();
        let local_extras = CbsMacroExtras {
            original: if orig_ref.is_empty() {
                ""
            } else {
                orig_ref.as_str()
            },
            consumed_outlets: Some(&local_consumed),
            ..cbs_extras.clone()
        };
        // Expand CBS macros BEFORE EJS within the same block so `{{setvar}}` mutations are
        // visible to subsequent `<% getvar(...) %>` calls and untaken `{{#if false}}<% ... %>{{/if}}`
        // branches are pruned before EJS evaluates them.
        let after_cbs = expand_cbs_macros_stateful_with_extras(
            raw,
            cbs_ctx,
            cbs_state,
            &local_extras,
            roll_seq,
        );
        let final_out = if after_cbs.contains("<%") {
            let res = ejs_session.evaluate_with_globals(
                &after_cbs,
                cbs_state.local_vars,
                cbs_state.global_vars,
            );
            if res.evaluated {
                *ejs_count += 1;
            }
            if !res.world_info_overrides.is_empty() {
                activewi_overrides
                    .borrow_mut()
                    .extend(res.world_info_overrides);
            }
            warnings.extend(res.warnings);
            // If EJS (e.g. `getwi(...)`) dynamically emitted new CBS/angle macros, expand them too.
            if res.output.contains("{{") || res.output.contains('<') {
                expand_cbs_macros_stateful_with_extras(
                    &res.output,
                    cbs_ctx,
                    cbs_state,
                    &local_extras,
                    roll_seq,
                )
            } else {
                res.output
            }
        } else {
            after_cbs
        };
        if !final_out.trim().is_empty() {
            consumed_outlets
                .borrow_mut()
                .extend(local_consumed.into_inner());
        }
        final_out
    };

    let mut depth_injections: Vec<DepthInjection> = Vec::new();
    let mut cached_lore_before: Option<String> = None;
    let mut cached_lore_after: Option<String> = None;
    let mut cached_persona_desc: Option<String> = None;
    let mut cached_char_post_history: Option<String> = None;
    let mut dialogue_examples_slot = PresetSlotState::Absent;
    let main_preset_original = preset
        .prompts
        .iter()
        .find(|p| p.identifier == "main")
        .map(|p| p.content.as_str())
        .unwrap_or("");

    // Prepare protocol framing block governed by `caps.inject_stage_protocol`
    // (or `DirectorNdjson` wire mode) so external SillyTavern presets preserve Token 0
    // untouched unless explicitly opting into host stage-tag protocols.
    let caps = preset.effective_capabilities();
    let protocol_block =
        if caps.inject_stage_protocol || preset.output_mode == OutputProtocolMode::DirectorNdjson {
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
    let mut card_description_rendered = false;
    let mut wi_before_slot = PresetSlotState::Absent;
    let mut wi_after_slot = PresetSlotState::Absent;
    let mut persona_slot = PresetSlotState::Absent;
    let mut post_history_slot = PresetSlotState::Absent;

    if !protocol_block.is_empty() {
        pre_history.push(DraftMessage::new(
            PromptRole::System,
            match preset.output_mode {
                OutputProtocolMode::DirectNarrative => "演出标签协议（直出模式）".into(),
                OutputProtocolMode::DirectorNdjson => "NDJSON 导演协议".into(),
            },
            protocol_block,
        ));
    }

    for block in &preset.prompts {
        let ident = block.identifier.as_str();
        match ident {
            "worldInfoBefore" => wi_before_slot.observe(block.enabled),
            "worldInfoAfter" => wi_after_slot.observe(block.enabled),
            "personaDescription" | "userPersona" => persona_slot.observe(block.enabled),
            "dialogueExamples" => dialogue_examples_slot.observe(block.enabled),
            "postHistory" => post_history_slot.observe(block.enabled),
            _ => {}
        }
        if !block.enabled {
            continue;
        }
        if ident == "chatHistory" {
            saw_history_marker = true;
            continue;
        }
        // Skip builtin `typography_guide` in DirectorNdjson mode (pure-JSON NDJSON output
        // conflicts with Markdown/punctuation rules) and when `inject_typography_guide` is off.
        if ident == "typography_guide"
            && (preset.output_mode == OutputProtocolMode::DirectorNdjson
                || (preset.builtin && !input.inject_typography_guide))
        {
            continue;
        }

        // Only emit synthetic Chinese Markdown headers around anchor markers when
        // `caps.wrap_marker_headers` is enabled so imported ST presets stay 100% raw.
        let use_builtin_headers = caps.wrap_marker_headers;
        let resolved_content = match ident {
            "worldInfoBefore" => {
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
                        rendered_lorebook_hits.push(RenderedLorebookHit {
                            worldbook_name: item.worldbook_name.clone(),
                            entry_id: item.hit.id.clone(),
                            entry_name: item.hit.name.clone(),
                            position: LorebookPosition::BeforeChar,
                            depth: item.hit.depth,
                            outlet_name: None,
                            rendered_content: wi_rx.output.clone(),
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
                        rendered_lorebook_hits.push(RenderedLorebookHit {
                            worldbook_name: item.worldbook_name.clone(),
                            entry_id: item.hit.id.clone(),
                            entry_name: item.hit.name.clone(),
                            position: LorebookPosition::AfterChar,
                            depth: item.hit.depth,
                            outlet_name: None,
                            rendered_content: wi_rx.output.clone(),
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
                *original_override.borrow_mut() = main_preset_original.to_string();
                let char_sys = expand_field(
                    &card.system_prompt,
                    cbs_state,
                    &mut warnings,
                    &mut ejs_eval_count,
                    &mut cbs_roll_seq,
                );
                original_override.borrow_mut().clear();
                let mut parts = Vec::new();
                if !char_desc.trim().is_empty() {
                    card_description_rendered = true;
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
                let mut sections = Vec::new();
                for item in &em_top_lore_items {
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
                    if !wi_rx.output.trim().is_empty() {
                        lore_traces.push(LorebookHitTrace {
                            worldbook_name: item.worldbook_name.clone(),
                            entry_id: item.hit.id.clone(),
                            entry_name: item.hit.name.clone(),
                            position: LorebookPosition::EMTop,
                            depth: item.hit.depth,
                            reason: lore_reason(&item.hit),
                            score: item.hit.score,
                            chars: wi_rx.output.chars().count(),
                        });
                        rendered_lorebook_hits.push(RenderedLorebookHit {
                            worldbook_name: item.worldbook_name.clone(),
                            entry_id: item.hit.id.clone(),
                            entry_name: item.hit.name.clone(),
                            position: LorebookPosition::EMTop,
                            depth: item.hit.depth,
                            outlet_name: None,
                            rendered_content: wi_rx.output.clone(),
                        });
                        sections.push(wi_rx.output);
                    }
                }
                let char_examples = expand_field(
                    &card.mes_example,
                    cbs_state,
                    &mut warnings,
                    &mut ejs_eval_count,
                    &mut cbs_roll_seq,
                );
                if !char_examples.trim().is_empty() {
                    if use_builtin_headers {
                        sections.push(format!("# 对话文风范例\n{}", char_examples.trim()));
                    } else {
                        sections.push(char_examples.trim().to_string());
                    }
                }
                for item in &em_bottom_lore_items {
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
                    if !wi_rx.output.trim().is_empty() {
                        lore_traces.push(LorebookHitTrace {
                            worldbook_name: item.worldbook_name.clone(),
                            entry_id: item.hit.id.clone(),
                            entry_name: item.hit.name.clone(),
                            position: LorebookPosition::EMBottom,
                            depth: item.hit.depth,
                            reason: lore_reason(&item.hit),
                            score: item.hit.score,
                            chars: wi_rx.output.chars().count(),
                        });
                        rendered_lorebook_hits.push(RenderedLorebookHit {
                            worldbook_name: item.worldbook_name.clone(),
                            entry_id: item.hit.id.clone(),
                            entry_name: item.hit.name.clone(),
                            position: LorebookPosition::EMBottom,
                            depth: item.hit.depth,
                            outlet_name: None,
                            rendered_content: wi_rx.output.clone(),
                        });
                        sections.push(wi_rx.output);
                    }
                }
                sections.join("\n\n")
            }
            "postHistory" => {
                let custom = expand_field(
                    &block.content,
                    cbs_state,
                    &mut warnings,
                    &mut ejs_eval_count,
                    &mut cbs_roll_seq,
                );
                let mut parts = Vec::new();
                if !block.forbid_overrides {
                    *original_override.borrow_mut() = custom.clone();
                    let char_post_history = cached_char_post_history.get_or_insert_with(|| {
                        expand_field(
                            &card.post_history_instructions,
                            cbs_state,
                            &mut warnings,
                            &mut ejs_eval_count,
                            &mut cbs_roll_seq,
                        )
                    });
                    original_override.borrow_mut().clear();
                    if !char_post_history.trim().is_empty() {
                        parts.push(char_post_history.trim().to_string());
                    }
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
            depth_injections.push(DepthInjection::new(
                block.injection_depth,
                block.injection_order,
                block.role,
                format!("预设「{}」@D{}", block.name, block.injection_depth),
                resolved_content,
            ));
        } else {
            let msg = DraftMessage::new(block.role, block.name.clone(), resolved_content);
            if saw_history_marker {
                post_history_rel.push(msg);
            } else {
                pre_history.push(msg);
            }
        }
    }

    // Optional user-enabled semantic punctuation guide for imported/external presets that do not
    // ship their own `『』`/`【】` marking instructions. Inserted into the leading static system
    // prefix (before any user/assistant anchors and before `<<<|catgodml|historyStart>>>`) so
    // cloud Prompt Cache remains stable across turns and CatGodML phase classification stays intact.
    if input.inject_typography_guide && preset.output_mode != OutputProtocolMode::DirectorNdjson {
        let already_guided = preset.prompts.iter().any(|b| {
            b.enabled
                && (b.identifier == "typography_guide"
                    || b.content.contains("用『』")
                    || b.content.contains("『...』"))
        });
        if !already_guided {
            let guide_msg = DraftMessage::new(
                PromptRole::System,
                "墨韵标点排版约定（可选注入）".into(),
                "排版约定（与原有叙事及状态栏格式规则并行，切勿破坏任何标签或状态栏）：角色说出口的台词用“”或「」包裹；动作神态与心理描写可用（）或 *斜体*；剧情中的关键物品、道具、法术或专有名词用『』标出；地点或场景切换抬头可用【】单独成行。".into(),
            );
            let non_sys_idx = pre_history
                .iter()
                .position(|m| m.role != PromptRole::System)
                .unwrap_or(pre_history.len());
            let boundary_idx =
                find_pre_history_boundary_idx(&pre_history).unwrap_or(pre_history.len());
            let insert_idx = non_sys_idx.min(boundary_idx);
            pre_history.insert(insert_idx, guide_msg);
        }
    }

    // Compatibility fallbacks ONLY fire when a slot identifier is completely absent from
    // `preset.prompts`; explicitly disabled slots are respected and never re-injected.
    if persona_slot.is_absent() {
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
            insert_into_pre_history_before_history_boundary(
                &mut pre_history,
                DraftMessage::new(
                    PromptRole::System,
                    format!("玩家人设 · {label}"),
                    if caps.wrap_marker_headers {
                        format!("# 玩家人设档案 · {label}\n{}", expanded_persona.trim())
                    } else {
                        expanded_persona.trim().to_string()
                    },
                ),
            );
        }
    }
    if wi_before_slot.is_absent() {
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
                rendered_lorebook_hits.push(RenderedLorebookHit {
                    worldbook_name: item.worldbook_name.clone(),
                    entry_id: item.hit.id.clone(),
                    entry_name: item.hit.name.clone(),
                    position: LorebookPosition::BeforeChar,
                    depth: item.hit.depth,
                    outlet_name: None,
                    rendered_content: wi_rx.output.clone(),
                });
                parts.push(wi_rx.output);
            }
            parts.join("\n\n")
        });
        if !lore_before_text.is_empty() {
            insert_into_pre_history_before_history_boundary(
                &mut pre_history,
                DraftMessage::new(
                    PromptRole::System,
                    "世界书（角色前）".into(),
                    if caps.wrap_marker_headers {
                        format!("# 世界观设定\n{lore_before_text}")
                    } else {
                        lore_before_text.clone()
                    },
                ),
            );
        }
    }
    if wi_after_slot.is_absent() {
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
                rendered_lorebook_hits.push(RenderedLorebookHit {
                    worldbook_name: item.worldbook_name.clone(),
                    entry_id: item.hit.id.clone(),
                    entry_name: item.hit.name.clone(),
                    position: LorebookPosition::AfterChar,
                    depth: item.hit.depth,
                    outlet_name: None,
                    rendered_content: wi_rx.output.clone(),
                });
                parts.push(wi_rx.output);
            }
            parts.join("\n\n")
        });
        if !lore_after_text.is_empty() {
            insert_into_pre_history_before_history_boundary(
                &mut pre_history,
                DraftMessage::new(
                    PromptRole::System,
                    "世界书（命中典籍）".into(),
                    if caps.wrap_marker_headers {
                        format!("# 本轮命中世界书\n{lore_after_text}")
                    } else {
                        lore_after_text.clone()
                    },
                ),
            );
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
        rendered_lorebook_hits.push(RenderedLorebookHit {
            worldbook_name: item.worldbook_name.clone(),
            entry_id: item.hit.id.clone(),
            entry_name: item.hit.name.clone(),
            position: LorebookPosition::AtDepth,
            depth: *effective_depth,
            outlet_name: None,
            rendered_content: wi_rx.output.clone(),
        });
        let is_persona_dossier = item.worldbook_name == "动态人设档案"
            || item.worldbook_name == "四元意识投影"
            || item.hit.id.starts_with("__elaina_persona_dossier_")
            || item.hit.id.starts_with("__elaina_living_mind_");
        let is_universal_state = item.worldbook_name == "通用世界状态档案"
            || item.hit.id == "__elaina_universal_world_state_d2__";
        let depth_source = if is_persona_dossier {
            format!("动态人设档案 · {} (@D{})", item.hit.name, effective_depth)
        } else if is_universal_state {
            format!("通用状态 · {} (@D{})", item.hit.name, effective_depth)
        } else if *sunk_to_tail {
            format!("世界书「{}」@D{}（绿灯沉底）", item.hit.name, effective_depth)
        } else {
            format!("世界书「{}」@D{}", item.hit.name, effective_depth)
        };
        let mut depth_inj = DepthInjection::new(
            *effective_depth,
            item.hit.order,
            item.hit.role,
            depth_source,
            wi_rx.output,
        );
        if is_persona_dossier {
            depth_inj = depth_inj.with_shed_tier(ShedPriority::PersonaAnalyzer);
        }
        depth_injections.push(depth_inj);
    }
    if !input.companion_facts.is_empty() {
        let joined = input
            .companion_facts
            .iter()
            .map(|f| format!("- {f}"))
            .collect::<Vec<_>>()
            .join("\n");
        insert_into_pre_history_before_history_boundary(
            &mut pre_history,
            DraftMessage::new(
                PromptRole::System,
                "主伴侣共享记忆".into(),
                format!("# 与主伴侣共享的长期记忆参考\n{joined}"),
            ),
        );
    }
    // Only inject synthetic `当前舞台状态` when `caps.inject_stage_protocol` is enabled
    // or in NDJSON director mode; sink it to `@D1` (order 84, right before history RAG `@D1`
    // at 86 and Memory Ledger `@D1` at 88) so per-turn scene/lighting/weather changes never
    // bust the static pre-history + history KV cache.
    if (caps.inject_stage_protocol || preset.output_mode == OutputProtocolMode::DirectorNdjson)
        && !input.stage_state_note.trim().is_empty()
    {
        depth_injections.push(DepthInjection::new(
            1,
            84,
            PromptRole::System,
            "当前舞台状态 (@D1)".into(),
            input.stage_state_note.trim().to_string(),
        ));
    }
    let expanded_story_summary = expand_field(
        input.story_summary,
        cbs_state,
        &mut warnings,
        &mut ejs_eval_count,
        &mut cbs_roll_seq,
    );
    if !expanded_story_summary.trim().is_empty() {
        insert_into_pre_history_before_history_boundary(
            &mut pre_history,
            DraftMessage::new(
                PromptRole::System,
                "前情提要 (Story Summary)".into(),
                format!("# 前情提要（长期剧情摘要）\n{}", expanded_story_summary.trim()),
            ),
        );
    }
    if input.memory_table_enabled && !input.memory_tables.is_empty() {
        let md_tables = format_memory_tables_for_prompt_scoped(
            input.memory_tables,
            input.memory_table_auto_extract,
            extras.memory_table_perspective_scope,
        );
        if !md_tables.trim().is_empty() {
            // Inject at `@D1` (after all historical turns, right before current user turn) so
            // sidecar table updates NEVER invalidate the Prompt Cache prefix of earlier turns
            // while giving the model maximum recency focus on outfits, map exits, and inventory.
            let ledger_header = if extras.memory_table_perspective_scope.is_some() {
                "# 结构化记忆表册（当前在场视角过滤视图：已屏蔽未在场角色秘密与在场者未知约定细节）"
            } else {
                "# 结构化记忆表册（当前最新场景、地图、人物状态与背包事实，写作时须严格对齐细节）"
            };
            depth_injections.push(
                DepthInjection::new(
                    1,
                    88,
                    PromptRole::System,
                    "结构化记忆表册 (Memory Ledger @D1)".into(),
                    format!("{ledger_header}\n{md_tables}"),
                )
                .with_coalesce_native_d1(),
            );
        }
        if input.memory_table_auto_extract {
            let active_mvu_stat = input.stat_data.or(cbs_state.stat_data);
            let mvu_ctx = active_mvu_stat
                .map(format_mvu_readonly_context_for_ledger)
                .unwrap_or_default();
            let proto = if !mvu_ctx.is_empty() {
                build_memory_table_update_protocol_with_mvu(
                    input.memory_tables,
                    true,
                    Some(&mvu_ctx),
                )
            } else {
                build_memory_table_update_protocol(input.memory_tables)
            };
            if !proto.trim().is_empty() {
                depth_injections.push(DepthInjection::new(
                    0,
                    92,
                    PromptRole::System,
                    "记忆表册自动更新协议 @D0".into(),
                    proto,
                ));
            }
        }
    }
    if !input.recalled_memories.is_empty() {
        let mut lines = Vec::with_capacity(input.recalled_memories.len());
        for item in input.recalled_memories {
            lines.push(format_recalled_history_excerpt(item));
        }
        let active_stat = input.stat_data.or(cbs_state.stat_data);
        let current_time_label = active_stat.and_then(extract_story_time_label_from_stat_data);
        let rag_heading = format_recalled_memories_heading(current_time_label.as_deref());
        // Sink per-turn history RAG excerpts to `@D1` (order 86, between stage state 84 and
        // Memory Ledger 88) so dynamic RAG hits never invalidate pre-history or history KV cache.
        depth_injections.push(
            DepthInjection::new(
                1,
                86,
                PromptRole::System,
                format!(
                    "历史RAG · 远古剧情精准召回 ({} 段 @D1)",
                    input.recalled_memories.len()
                ),
                format!("{rag_heading}\n{}", lines.join("\n\n")),
            )
            .with_shed_tier(ShedPriority::RecalledMemories)
            .with_coalesce_native_d1(),
        );
        applied_regex_names.push(format!(
            "历史精准召回 (RAG · {} 段)",
            input.recalled_memories.len()
        ));
    }
    if dialogue_examples_slot.is_absent()
        && (!em_top_lore_items.is_empty() || !em_bottom_lore_items.is_empty())
    {
        let mut em_parts = Vec::new();
        for (pos, list) in [
            (LorebookPosition::EMTop, &em_top_lore_items),
            (LorebookPosition::EMBottom, &em_bottom_lore_items),
        ] {
            for item in list {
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
                if !wi_rx.output.trim().is_empty() {
                    lore_traces.push(LorebookHitTrace {
                        worldbook_name: item.worldbook_name.clone(),
                        entry_id: item.hit.id.clone(),
                        entry_name: item.hit.name.clone(),
                        position: pos,
                        depth: item.hit.depth,
                        reason: lore_reason(&item.hit),
                        score: item.hit.score,
                        chars: wi_rx.output.chars().count(),
                    });
                    rendered_lorebook_hits.push(RenderedLorebookHit {
                        worldbook_name: item.worldbook_name.clone(),
                        entry_id: item.hit.id.clone(),
                        entry_name: item.hit.name.clone(),
                        position: pos,
                        depth: item.hit.depth,
                        outlet_name: None,
                        rendered_content: wi_rx.output.clone(),
                    });
                    em_parts.push(wi_rx.output);
                }
            }
        }
        if !em_parts.is_empty() {
            insert_into_pre_history_before_history_boundary(
                &mut pre_history,
                DraftMessage::new(
                    PromptRole::System,
                    "世界书（对话范例位）".into(),
                    em_parts.join("\n\n"),
                ),
            );
        }
    }
    let expanded_author_note = expand_field(
        input.author_note,
        cbs_state,
        &mut warnings,
        &mut ejs_eval_count,
        &mut cbs_roll_seq,
    );
    let mut an_sections: Vec<String> = Vec::new();
    for item in &an_top_lore_items {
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
        if !wi_rx.output.trim().is_empty() {
            lore_traces.push(LorebookHitTrace {
                worldbook_name: item.worldbook_name.clone(),
                entry_id: item.hit.id.clone(),
                entry_name: item.hit.name.clone(),
                position: LorebookPosition::ANTop,
                depth: input.author_note_depth,
                reason: lore_reason(&item.hit),
                score: item.hit.score,
                chars: wi_rx.output.chars().count(),
            });
            rendered_lorebook_hits.push(RenderedLorebookHit {
                worldbook_name: item.worldbook_name.clone(),
                entry_id: item.hit.id.clone(),
                entry_name: item.hit.name.clone(),
                position: LorebookPosition::ANTop,
                depth: input.author_note_depth,
                outlet_name: None,
                rendered_content: wi_rx.output.clone(),
            });
            an_sections.push(wi_rx.output);
        }
    }
    if !expanded_author_note.trim().is_empty() {
        an_sections.push(format!("[Author's Note]\n{}", expanded_author_note.trim()));
    }
    for item in &an_bottom_lore_items {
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
        if !wi_rx.output.trim().is_empty() {
            lore_traces.push(LorebookHitTrace {
                worldbook_name: item.worldbook_name.clone(),
                entry_id: item.hit.id.clone(),
                entry_name: item.hit.name.clone(),
                position: LorebookPosition::ANBottom,
                depth: input.author_note_depth,
                reason: lore_reason(&item.hit),
                score: item.hit.score,
                chars: wi_rx.output.chars().count(),
            });
            rendered_lorebook_hits.push(RenderedLorebookHit {
                worldbook_name: item.worldbook_name.clone(),
                entry_id: item.hit.id.clone(),
                entry_name: item.hit.name.clone(),
                position: LorebookPosition::ANBottom,
                depth: input.author_note_depth,
                outlet_name: None,
                rendered_content: wi_rx.output.clone(),
            });
            an_sections.push(wi_rx.output);
        }
    }
    if !an_sections.is_empty() {
        depth_injections.push(DepthInjection::new(
            input.author_note_depth,
            85,
            input.author_note_role,
            format!("作者注释 (@D{})", input.author_note_depth),
            an_sections.join("\n\n"),
        ));
    }
    for inj in extras.slash_injections {
        if inj.position.eq_ignore_ascii_case("none") || inj.content.trim().is_empty() {
            continue;
        }
        let expanded = expand_field(
            inj.content.trim(),
            cbs_state,
            &mut warnings,
            &mut ejs_eval_count,
            &mut cbs_roll_seq,
        );
        let trimmed = expanded.trim();
        if trimmed.is_empty() {
            continue;
        }
        let role = match inj.role.trim().to_ascii_lowercase().as_str() {
            "user" => PromptRole::User,
            "assistant" => PromptRole::Assistant,
            _ => PromptRole::System,
        };
        let pos = inj.position.trim().to_ascii_lowercase();
        match pos.as_str() {
            "before_char" | "before" | "before_prompt" | "top" => {
                pre_history.insert(
                    0,
                    DraftMessage::new(
                        role,
                        format!("斜杠注入「{}」({})", inj.id, pos),
                        trimmed.to_string(),
                    ),
                );
            }
            "after_char" | "after" => {
                insert_into_pre_history_before_history_boundary(
                    &mut pre_history,
                    DraftMessage::new(
                        role,
                        format!("斜杠注入「{}」({})", inj.id, pos),
                        trimmed.to_string(),
                    ),
                );
            }
            "after_prompt" | "bottom" => {
                post_history_rel.push(DraftMessage::new(
                    role,
                    format!("斜杠注入「{}」({})", inj.id, pos),
                    trimmed.to_string(),
                ));
            }
            _ => {
                depth_injections.push(DepthInjection::new(
                    inj.depth as usize,
                    96,
                    role,
                    format!("斜杠注入「{}」@D{}", inj.id, inj.depth),
                    trimmed.to_string(),
                ));
            }
        }
    }
    if post_history_slot.is_absent() {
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
            depth_injections.push(DepthInjection::new(
                0,
                95,
                PromptRole::System,
                "角色卡 Post-History @D0".into(),
                char_post_history.clone(),
            ));
        }
    }
    if !input.guest_character_bios.is_empty() {
        let mut guest_sections = Vec::new();
        for (guest_name, guest_bio) in input.guest_character_bios {
            let clean_name = guest_name.trim();
            let expanded_bio = expand_field(
                guest_bio,
                cbs_state,
                &mut warnings,
                &mut ejs_eval_count,
                &mut cbs_roll_seq,
            );
            let clean_bio = expanded_bio.trim();
            if clean_name.is_empty() && clean_bio.is_empty() {
                continue;
            }
            if clean_bio.is_empty() {
                guest_sections.push(format!("## {clean_name}"));
            } else {
                guest_sections.push(format!("## {clean_name}\n{clean_bio}"));
            }
        }
        if !guest_sections.is_empty() {
            depth_injections.push(DepthInjection::new(
                2,
                80,
                PromptRole::System,
                format!("同场客串角色档案 ({} 位 @D2)", guest_sections.len()),
                format!(
                    "# 同场客串角色档案（只读参考；主控角色「{}」与 MVU 状态栏仍以主卡为准）\n\n{}",
                    card.name,
                    guest_sections.join("\n\n")
                ),
            ));
        }
    }
    if !input.extra_d0_injections.is_empty() {
        for (idx, raw_inj) in input.extra_d0_injections.iter().enumerate() {
            let trimmed = raw_inj.trim();
            if trimmed.is_empty() {
                continue;
            }
            let expanded = expand_field(
                trimmed,
                cbs_state,
                &mut warnings,
                &mut ejs_eval_count,
                &mut cbs_roll_seq,
            );
            if !expanded.trim().is_empty() {
                depth_injections.push(DepthInjection::new(
                    0,
                    97,
                    PromptRole::System,
                    format!("本轮附加事件注入 (@D0 #{})", idx + 1),
                    expanded.trim().to_string(),
                ));
            }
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
            depth_injections.push(DepthInjection::new(
                0,
                99,
                PromptRole::System,
                "本轮导演引导 (Guided OOC @D0)".into(),
                format!(
                    "[本轮导演引导 · 仅对当前这一幕生效，请自然融入叙事，切勿在正文中直接提及本指令]\n{}",
                    expanded_guide.trim()
                ),
            ));
        }
    }

    // Materialize worldbook entries dynamically activated via EJS `activewi(book, entry, true)`
    // that were not already injected by keyword/constant hits (bounded to 2 waves to avoid cycles).
    if !activewi_overrides.borrow().is_empty() && !input.all_lorebook_entries.is_empty() {
        let mut emitted_indices: std::collections::HashSet<usize> =
            std::collections::HashSet::new();
        for (idx, entry) in input.all_lorebook_entries.iter().enumerate() {
            let book = input
                .all_lorebook_book_names
                .get(idx)
                .map(String::as_str)
                .unwrap_or("");
            if lore_traces.iter().any(|t| {
                (!entry.id.is_empty() && t.entry_id == entry.id)
                    || (t.entry_name == entry.name && (book.is_empty() || t.worldbook_name == book))
            }) {
                emitted_indices.insert(idx);
            }
        }
        let mut cursor = 0usize;
        for _wave in 0..2 {
            let snapshot: Vec<EjsWorldInfoOverride> = {
                let list = activewi_overrides.borrow();
                if cursor >= list.len() {
                    break;
                }
                let slice = list[cursor..].to_vec();
                cursor = list.len();
                slice
            };
            // Resolve final active state per entry index in this wave (preserving first-seen order).
            let mut order_seen: Vec<usize> = Vec::new();
            let mut desired_state: HashMap<usize, bool> = HashMap::new();
            for ov in &snapshot {
                let resolved_idx = input.all_lorebook_entries.iter().enumerate().find_map(|(i, e)| {
                    if let Some(ref b) = ov.book_name {
                        let book = input
                            .all_lorebook_book_names
                            .get(i)
                            .map(String::as_str)
                            .unwrap_or("");
                        if !book.eq_ignore_ascii_case(b)
                            && !book.to_lowercase().contains(&b.to_lowercase())
                        {
                            return None;
                        }
                    }
                    let id_match = ov
                        .entry_id
                        .as_deref()
                        .is_some_and(|id| !id.is_empty() && e.id == id);
                    let name_match = e.name == ov.entry_name
                        || e.name.trim().eq_ignore_ascii_case(ov.entry_name.trim());
                    (id_match || name_match).then_some(i)
                });
                if let Some(idx) = resolved_idx {
                    if !desired_state.contains_key(&idx) {
                        order_seen.push(idx);
                    }
                    desired_state.insert(idx, ov.active);
                }
            }
            for idx in order_seen {
                if desired_state.get(&idx) != Some(&true) || !emitted_indices.insert(idx) {
                    continue;
                }
                let entry = &input.all_lorebook_entries[idx];
                if entry.position == LorebookPosition::Outlet
                    || !preset_allows_lorebook_position(preset, entry.position)
                    || !preset_allows_lorebook_hit(preset, entry)
                {
                    continue;
                }
                let book_name = input
                    .all_lorebook_book_names
                    .get(idx)
                    .cloned()
                    .unwrap_or_default();
                let expanded = expand_field(
                    &entry.content,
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
                let eff_pos = if input.sink_green_light_to_tail
                    && !entry.constant
                    && matches!(
                        entry.position,
                        LorebookPosition::BeforeChar | LorebookPosition::AfterChar
                    ) {
                    LorebookPosition::AtDepth
                } else {
                    entry.position
                };
                let eff_depth = if eff_pos == LorebookPosition::AtDepth
                    && entry.position != LorebookPosition::AtDepth
                {
                    1
                } else {
                    entry.depth
                };
                lore_traces.push(LorebookHitTrace {
                    worldbook_name: book_name.clone(),
                    entry_id: entry.id.clone(),
                    entry_name: entry.name.clone(),
                    position: eff_pos,
                    depth: eff_depth,
                    reason: "EJS 动态激活 (activewi)".to_string(),
                    score: 1.0,
                    chars: wi_rx.output.chars().count(),
                });
                rendered_lorebook_hits.push(RenderedLorebookHit {
                    worldbook_name: book_name,
                    entry_id: entry.id.clone(),
                    entry_name: entry.name.clone(),
                    position: eff_pos,
                    depth: eff_depth,
                    outlet_name: None,
                    rendered_content: wi_rx.output.clone(),
                });
                match eff_pos {
                    LorebookPosition::BeforeChar
                    | LorebookPosition::AfterChar
                    | LorebookPosition::EMTop
                    | LorebookPosition::EMBottom => {
                        insert_into_pre_history_before_history_boundary(
                            &mut pre_history,
                            DraftMessage::new(
                                entry.role,
                                format!("世界书「{}」(activewi)", entry.name),
                                wi_rx.output,
                            ),
                        );
                    }
                    LorebookPosition::ANTop | LorebookPosition::ANBottom => {
                        depth_injections.push(DepthInjection::new(
                            input.author_note_depth,
                            entry.order,
                            entry.role,
                            format!("世界书「{}」(activewi @AN)", entry.name),
                            wi_rx.output,
                        ));
                    }
                    LorebookPosition::AtDepth => {
                        depth_injections.push(DepthInjection::new(
                            eff_depth,
                            entry.order,
                            entry.role,
                            format!("世界书「{}」(activewi @D{})", entry.name, eff_depth),
                            wi_rx.output,
                        ));
                    }
                    LorebookPosition::Outlet => {}
                }
            }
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
    let effective_user_text = expand_cbs_macros_stateful_with_extras(
        &user_rx.output,
        cbs_ctx,
        cbs_state,
        &cbs_extras,
        &mut cbs_roll_seq,
    );

    // Expand Assistant Prefill upfront so its real BPE token cost is included in `fixed_tokens`
    // before history eviction & fixed-block overflow shedding.
    let expanded_prefill = if preset.prefill_mode == PrefillMode::Disabled
        || preset.assistant_prefill.trim().is_empty()
    {
        String::new()
    } else {
        expand_field(
            &preset.assistant_prefill,
            cbs_state,
            &mut warnings,
            &mut ejs_eval_count,
            &mut cbs_roll_seq,
        )
    };
    let prefill_draft_msg: Option<(PromptRole, String, String, bool)> =
        if !expanded_prefill.trim().is_empty() {
            match preset.prefill_mode {
                PrefillMode::Disabled => None,
                PrefillMode::AssistantMessage => Some((
                    PromptRole::Assistant,
                    "Assistant Prefill".into(),
                    expanded_prefill.clone(),
                    true,
                )),
                PrefillMode::FallbackUserHint => Some((
                    PromptRole::User,
                    "Prefill 续写引导".into(),
                    format!(
                        "（请紧接以下开头自然续写本轮正文，保持衔接顺畅）\n{expanded_prefill}"
                    ),
                    false,
                )),
            }
        } else {
            None
        };
    let prefill_tokens = prefill_draft_msg
        .as_ref()
        .map(|(_, _, body, _)| estimate_prompt_tokens(body).saturating_add(4))
        .unwrap_or(0);

    // Finalize genuinely consumed named `Outlet` hits now that all prompt slots (pre-history,
    // depth injections, post-history, author note, activewi, current user, prefill) have expanded.
    {
        let consumed = consumed_outlets.borrow();
        for pending in pending_outlet_hits {
            if consumed.contains(&pending.normalized_key) {
                lore_traces.push(LorebookHitTrace {
                    worldbook_name: pending.item.worldbook_name.clone(),
                    entry_id: pending.item.hit.id.clone(),
                    entry_name: pending.item.hit.name.clone(),
                    position: LorebookPosition::Outlet,
                    depth: pending.item.hit.depth,
                    reason: lore_reason(&pending.item.hit),
                    score: pending.item.hit.score,
                    chars: pending.rendered_content.chars().count(),
                });
                rendered_lorebook_hits.push(RenderedLorebookHit {
                    worldbook_name: pending.item.worldbook_name.clone(),
                    entry_id: pending.item.hit.id.clone(),
                    entry_name: pending.item.hit.name.clone(),
                    position: LorebookPosition::Outlet,
                    depth: pending.item.hit.depth,
                    outlet_name: Some(pending.normalized_key),
                    rendered_content: pending.rendered_content,
                });
            }
        }
    }

    // Post-render World Inference evaluation & `@D2` cue injection (runs after `rendered_lorebook_hits`
    // and `card_description_rendered` are finalized and before fixed-token budgeting / shedding).
    let mut effective_world_diagnostic: Option<WorldInferenceDiagnostic> =
        extras.world_inference_diagnostic.cloned();
    let mut effective_world_candidate: Option<WorldInferenceCandidate> =
        extras.world_inference_candidate.cloned();
    let mut effective_world_cue_owned: Option<String> = extras
        .world_inference_cue
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    if extras.world_inference_cue.is_none() {
        if let Some(eval_fn) = extras.evaluate_world_inference {
            if let Some(output) = eval_fn(&rendered_lorebook_hits, card_description_rendered) {
                effective_world_diagnostic = Some(output.diagnostic);
                effective_world_candidate = output.candidate;
                effective_world_cue_owned = effective_world_candidate
                    .as_ref()
                    .map(|c| c.cue.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
        }
    }
    let mut effective_framed_world_cue: Option<String> = None;
    let mut world_inference_active = false;
    let mark_world_omitted = |diag_opt: &mut Option<WorldInferenceDiagnostic>,
                              cand_opt: &mut Option<WorldInferenceCandidate>,
                              framed_opt: &mut Option<String>,
                              reason: WorldInferenceReasonCode| {
        *cand_opt = None;
        *framed_opt = None;
        match diag_opt {
            Some(d) => {
                d.adopted = false;
                d.reason_code = reason;
                d.reason_detail = Some(
                    crate::domain::stage::world_inference::world_inference_default_reason_detail(
                        reason,
                    ),
                );
                d.depth = None;
                d.cue_preview = None;
            }
            None => {
                *diag_opt = Some(WorldInferenceDiagnostic {
                    enabled: true,
                    adopted: false,
                    reason_code: reason,
                    reason_detail: Some(
                        crate::domain::stage::world_inference::world_inference_default_reason_detail(
                            reason,
                        ),
                    ),
                    clock_status: None,
                    kind: None,
                    premises: Vec::new(),
                    depth: None,
                    cue_chars: None,
                    cue_estimated_tokens: None,
                    cue_preview: None,
                    inspected_records: 0,
                    checked_pairs: 0,
                    curated_rules_checked: 0,
                    extracted_lore_facts: 0,
                    filtered_private_count: 0,
                    retained_candidates: 0,
                    elapsed_micros: 0,
                    extra_model_requests: 0,
                });
            }
        }
    };
    if let Some(raw_cue) = effective_world_cue_owned.as_deref() {
        let framed = if raw_cue.starts_with("[场景公共见闻]") {
            raw_cue.to_string()
        } else {
            format!("[场景公共见闻]\n{raw_cue}")
        };
        let framed_chars = framed.chars().count();
        let framed_tokens = estimate_prompt_tokens(&framed);
        if framed_chars > WORLD_INFERENCE_MAX_CUE_CHARS
            || framed_tokens > WORLD_INFERENCE_MAX_CUE_TOKENS
        {
            mark_world_omitted(
                &mut effective_world_diagnostic,
                &mut effective_world_candidate,
                &mut effective_framed_world_cue,
                WorldInferenceReasonCode::OverBudget,
            );
        } else {
            // Structurally excluded from `lorebook_entries`, `rendered_lorebook_hits`, CBS/EJS
            // macro expansion, and `PromptOnly` regex scripts; shed FIRST under token pressure.
            effective_framed_world_cue = Some(framed.clone());
            depth_injections.push(
                DepthInjection::new(
                    2,
                    79,
                    PromptRole::System,
                    "世界细节提示 · 公共见闻 (@D2)".into(),
                    framed,
                )
                .with_shed_tier(ShedPriority::WorldInference)
                .with_skip_prompt_only_regex(true),
            );
            world_inference_active = true;
            if let Some(ref mut diag) = effective_world_diagnostic {
                diag.adopted = true;
                diag.reason_code = WorldInferenceReasonCode::Adopted;
                diag.depth = Some(2);
                diag.cue_chars = Some(framed_chars);
                diag.cue_estimated_tokens = Some(framed_tokens);
            }
        }
    }

    // Real BPE token-aware budget calculation for history messages (caches per-message counts
    // on `DraftMessage`/`DepthInjection` to avoid repeated `tiktoken_rs` passes later).
    let current_attachments: Vec<String> = input
        .current_user_attachments
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let effective_user_tokens = estimate_prompt_tokens(&effective_user_text)
        .saturating_add(4)
        .saturating_add(current_attachments.len().saturating_mul(256));
    let mut fixed_tokens: usize = pre_history
        .iter_mut()
        .chain(post_history_rel.iter_mut())
        .map(DraftMessage::token_count_with_overhead)
        .sum::<usize>()
        + depth_injections
            .iter_mut()
            .map(DepthInjection::token_count_with_overhead)
            .sum::<usize>()
        + effective_user_tokens
        + prefill_tokens;
    let tier_profile = extras.budget_tier.map(|t| t.profile());
    let context_budget_tokens = preset
        .sampling
        .context_budget_tokens
        .filter(|&t| t > 0)
        .map(|t| t.max(1_024))
        .unwrap_or_else(|| {
            let chars = preset.sampling.context_budget_chars.max(4_000);
            let derived = (chars / 3).max(1_024);
            if chars >= 200_000 {
                if let Some(profile) = tier_profile {
                    if profile.tier == crate::domain::stage::TheaterBudgetTier::Light {
                        profile.main_context_tokens
                    } else {
                        derived.max(profile.main_context_tokens)
                    }
                } else {
                    derived.max(128_000)
                }
            } else {
                derived
            }
        });
    let output_reserve_cap = tier_profile
        .map(|p| p.output_reserve_cap_tokens)
        .unwrap_or(8_192);
    let output_reserve_tokens = compute_output_reserve_tokens_with_cap(
        preset.sampling.max_tokens,
        context_budget_tokens,
        output_reserve_cap,
    );

    // Fixed-token overflow guard: when `fixed_tokens + output_reserve_tokens > context_budget_tokens`,
    // gracefully shed lower-priority tail injections (`world_inference` FIRST, then
    // `recalled_memories`, then `persona_analyzer`) and emit a warning so requests don't silently
    // blow past the budget into HTTP 400.
    if fixed_tokens.saturating_add(output_reserve_tokens) > context_budget_tokens {
        let initial_fixed = fixed_tokens;
        let mut shed_world_count = 0usize;
        let mut shed_rag_count = 0usize;
        let mut shed_persona_count = 0usize;
        for tier in [
            ShedPriority::WorldInference,
            ShedPriority::RecalledMemories,
            ShedPriority::PersonaAnalyzer,
        ] {
            if fixed_tokens.saturating_add(output_reserve_tokens) <= context_budget_tokens {
                break;
            }
            let mut idx = depth_injections.len();
            while idx > 0
                && fixed_tokens.saturating_add(output_reserve_tokens) > context_budget_tokens
            {
                idx -= 1;
                if depth_injections[idx].shed_tier == Some(tier) {
                    let removed_toks = depth_injections[idx].token_count_with_overhead();
                    depth_injections.remove(idx);
                    fixed_tokens = fixed_tokens.saturating_sub(removed_toks);
                    match tier {
                        ShedPriority::WorldInference => {
                            shed_world_count += 1;
                            world_inference_active = false;
                            mark_world_omitted(
                                &mut effective_world_diagnostic,
                                &mut effective_world_candidate,
                                &mut effective_framed_world_cue,
                                WorldInferenceReasonCode::OverBudget,
                            );
                        }
                        ShedPriority::RecalledMemories => shed_rag_count += 1,
                        ShedPriority::PersonaAnalyzer => shed_persona_count += 1,
                    }
                }
            }
        }
        let mut shed_labels: Vec<String> = Vec::new();
        if shed_world_count > 0 {
            shed_labels.push(format!("世界细节提示 ({shed_world_count} 项)"));
        }
        if shed_rag_count > 0 {
            shed_labels.push(format!("远古剧情召回 RAG ({shed_rag_count} 项)"));
        }
        if shed_persona_count > 0 {
            shed_labels.push(format!("动态人设档案 ({shed_persona_count} 项)"));
        }
        if !shed_labels.is_empty() {
            tracing::warn!(
                initial_fixed_tokens = initial_fixed,
                after_shed_fixed_tokens = fixed_tokens,
                output_reserve_tokens,
                context_budget_tokens,
                shed_world_count,
                shed_rag_count,
                shed_persona_count,
                "Fixed prompt tokens exceeded context budget; shed lower-priority tail blocks"
            );
            warnings.push(format!(
                "固定提示词与输出预留 ({initial_fixed} + {output_reserve_tokens} > {context_budget_tokens} tokens) 超出上下文预算，已按优先级卸载 {}。",
                shed_labels.join("、")
            ));
        }
        if fixed_tokens.saturating_add(output_reserve_tokens) > context_budget_tokens {
            tracing::warn!(
                fixed_tokens,
                output_reserve_tokens,
                context_budget_tokens,
                "Fixed prompt tokens still exceed context budget after shedding tail blocks"
            );
            warnings.push(format!(
                "固定提示词与输出预留 ({fixed_tokens} + {output_reserve_tokens} tokens) 仍超出上下文预算 ({context_budget_tokens} tokens)，请精简世界书/预设或提高上下文预算。"
            ));
        }
    }

    let mut history_token_budget = context_budget_tokens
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
    let mut anchor_idx = input
        .history_window_anchor_node_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|anchor| {
            input
                .history
                .iter()
                .position(|pair| pair.node_id.as_deref() == Some(anchor))
        });
    // Recover earlier history when a previously sticky anchor is no longer needed (e.g. user
    // switched to a larger-budget preset or archived/deleted older turns so full history from
    // index 0 fits comfortably within <= 82% of `history_token_budget`).
    if let Some(a_idx) = anchor_idx {
        if a_idx == 0 {
            anchor_idx = None;
        } else {
            let full_history_tokens: usize = input
                .history
                .iter()
                .map(|pair| {
                    let mut toks = 0usize;
                    let u = pair.user_text.as_deref().map(str::trim).unwrap_or("");
                    if !u.is_empty() || !pair.attachments.is_empty() {
                        toks = toks
                            .saturating_add(estimate_prompt_tokens(u))
                            .saturating_add(4)
                            .saturating_add(pair.attachments.len().saturating_mul(256));
                    }
                    let a = pair.assistant_text.trim();
                    if !a.is_empty() {
                        toks = toks
                            .saturating_add(estimate_prompt_tokens(a))
                            .saturating_add(4);
                    }
                    toks
                })
                .sum();
            let recovery_threshold = (history_token_budget.saturating_mul(82)) / 100;
            if full_history_tokens <= recovery_threshold {
                anchor_idx = None;
            }
        }
    }
    let candidate_start = anchor_idx.unwrap_or(0);

    // Compute exact per-message SillyTavern depth (`depth = (chat.len() - 1) - msg_idx`):
    // current user message = 0, latest AI reply = 1, previous user = 2, 2nd-latest AI = 3, ...
    let candidate_slice = &input.history[candidate_start..];
    let mut msg_depths: Vec<(Option<usize>, Option<usize>)> =
        vec![(None, None); candidate_slice.len()];
    let mut running_depth: usize =
        if effective_user_text.trim().is_empty() && current_attachments.is_empty() {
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
            .is_some_and(|s| !s.is_empty())
            || !pair.attachments.is_empty();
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

    // Stride-aligned batch status pruning (KV-Cache prefix lock, monotonic over absolute turn count):
    // Compute cutoff against `total_all_stage_turns` (`hidden_archived_turns + pre_anchor + candidate`)
    // so evicting turns via stride anchor or hiding turns via chronicles NEVER causes previously
    // pruned turns to resurrect un-stripped.
    const STATUS_PRUNE_STRIDE: usize = 4;
    let pre_anchor_stage_turns = input.history[..candidate_start]
        .iter()
        .filter(|pair| !pair.assistant_text.trim().is_empty())
        .count();
    let candidate_stage_turns = candidate_slice
        .iter()
        .filter(|pair| !pair.assistant_text.trim().is_empty())
        .count();
    let abs_stage_offset = input
        .hidden_archived_turns
        .saturating_add(pre_anchor_stage_turns);
    let total_all_stage_turns = abs_stage_offset.saturating_add(candidate_stage_turns);
    let abs_strip_count = if !input.prune_old_status_blocks {
        0
    } else if input.keep_recent_status_turns == 0 {
        total_all_stage_turns
    } else {
        (total_all_stage_turns.saturating_sub(input.keep_recent_status_turns) / STATUS_PRUNE_STRIDE)
            * STATUS_PRUNE_STRIDE
    };

    let mut rendered_turns: Vec<RenderedHistoryTurn> =
        Vec::with_capacity(candidate_slice.len());
    let mut abs_stage_idx = abs_stage_offset;
    for (offset, pair) in candidate_slice.iter().enumerate() {
        let orig_idx = candidate_start + offset;
        let rev_idx = total_history_len.saturating_sub(1 + orig_idx);
        let (user_st_depth, ai_st_depth) = msg_depths[offset];
        let mut turn_msgs = Vec::new();
        let mut turn_regex_names = Vec::new();
        let mut turn_warnings = Vec::new();
        let mut pruned_status = false;

        let u_trimmed = pair.user_text.as_deref().map(str::trim).unwrap_or("");
        let pair_attachments: Vec<String> = pair
            .attachments
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !u_trimmed.is_empty() || !pair_attachments.is_empty() {
            let rx = apply_regex_scripts_with_context(
                u_trimmed,
                input.regex_scripts,
                RegexPlacement::UserInput,
                false,
                user_st_depth,
                Some((cbs_ctx, cbs_state, &mut cbs_roll_seq)),
            );
            turn_regex_names.extend(rx.applied_names);
            turn_warnings.extend(rx.warnings);
            turn_msgs.push(DraftMessage::new_chat_with_attachments(
                PromptRole::User,
                format!("历史玩家 #{rev_idx}"),
                rx.output,
                pair_attachments,
            ));
        }
        let assistant_trimmed = pair.assistant_text.trim();
        if !assistant_trimmed.is_empty() {
            let should_strip_status = abs_stage_idx < abs_strip_count;
            abs_stage_idx += 1;
            let candidate_text = if should_strip_status {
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
            turn_msgs.push(DraftMessage::new_chat(
                PromptRole::Assistant,
                format!("历史角色 #{rev_idx}"),
                rx.output,
            ));
        }
        let turn_tokens: usize = turn_msgs
            .iter_mut()
            .map(DraftMessage::token_count_with_overhead)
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

    let compute_history_drop_count = |turns: &[RenderedHistoryTurn], budget: usize| -> usize {
        let total = turns.len();
        let mut rem: usize = turns.iter().map(|t| t.tokens).sum();
        let mut drops = 0usize;
        if total > 1 && rem > budget {
            let target = (budget.saturating_mul(82)) / 100;
            while total - drops > 1 && rem > budget {
                rem = rem.saturating_sub(turns[drops].tokens);
                drops += 1;
            }
            while total - drops > 2 && rem > target {
                rem = rem.saturating_sub(turns[drops].tokens);
                drops += 1;
            }
        }
        drops
    };

    let remaining_tokens: usize = rendered_turns.iter().map(|t| t.tokens).sum();
    let total_candidates = rendered_turns.len();
    // Zero-additional-history-eviction guarantee: if keeping `WorldInference` would evict even
    // a single extra history turn (or push a tight single-turn history over budget when baseline
    // fits), shed `WorldInference` FIRST and restore the baseline history budget.
    if world_inference_active {
        if let Some(world_idx) = depth_injections
            .iter()
            .position(|inj| inj.shed_tier == Some(ShedPriority::WorldInference))
        {
            let world_toks = depth_injections[world_idx].token_count_with_overhead();
            let base_history_budget = context_budget_tokens
                .saturating_sub(fixed_tokens.saturating_sub(world_toks))
                .saturating_sub(output_reserve_tokens);
            let drop_with_world =
                compute_history_drop_count(&rendered_turns, history_token_budget);
            let drop_without_world =
                compute_history_drop_count(&rendered_turns, base_history_budget);
            let would_pinch_budget = drop_with_world > drop_without_world
                || (total_candidates > 0
                    && remaining_tokens > history_token_budget
                    && remaining_tokens <= base_history_budget);
            if would_pinch_budget {
                depth_injections.remove(world_idx);
                history_token_budget = base_history_budget;
                world_inference_active = false;
                mark_world_omitted(
                    &mut effective_world_diagnostic,
                    &mut effective_world_candidate,
                    &mut effective_framed_world_cue,
                    WorldInferenceReasonCode::OverBudget,
                );
            }
        }
    }

    let overflowed = total_candidates > 1 && remaining_tokens > history_token_budget;
    let drop_count = compute_history_drop_count(&rendered_turns, history_token_budget);

    // Post-eviction History RAG callback: eliminates the single-turn blind spot where turns
    // evicted on the current turn (drop_count > 0) were excluded from pre-assembly RAG using
    // the previous turn's window anchor.
    if drop_count > 0 {
        if let Some(resolve_evicted_fn) = extras.resolve_evicted_history_rag {
            let evicted_ids: Vec<String> = rendered_turns[..drop_count]
                .iter()
                .filter_map(|t| t.node_id.clone())
                .filter(|id| !id.trim().is_empty())
                .collect();
            if !evicted_ids.is_empty() {
                let existing_ids: std::collections::HashSet<&str> = input
                    .recalled_memories
                    .iter()
                    .map(|m| m.node_id.as_str())
                    .collect();
                let mut newly_recalled: Vec<RecalledHistoryExcerpt> = Vec::new();
                for item in resolve_evicted_fn(&evicted_ids) {
                    if item.excerpt.trim().is_empty() {
                        continue;
                    }
                    if !existing_ids.contains(item.node_id.as_str())
                        && !newly_recalled
                            .iter()
                            .any(|existing| existing.node_id == item.node_id)
                    {
                        newly_recalled.push(item);
                    }
                }
                if !newly_recalled.is_empty() {
                    let retained_history_tokens: usize = rendered_turns[drop_count..]
                        .iter()
                        .map(|t| t.tokens)
                        .sum();
                    let remaining_slack =
                        history_token_budget.saturating_sub(retained_history_tokens);
                    // Prioritize most recently evicted turns first under tight slack, then restore
                    // chronological order when rendering into `@D1`.
                    newly_recalled.sort_by(|a, b| {
                        b.chapter_index
                            .cmp(&a.chapter_index)
                            .then_with(|| b.score.total_cmp(&a.score))
                    });
                    let existing_rag_idx = depth_injections
                        .iter()
                        .position(|inj| inj.shed_tier == Some(ShedPriority::RecalledMemories));
                    let active_stat = input.stat_data.or(cbs_state.stat_data);
                    let current_time_label =
                        active_stat.and_then(extract_story_time_label_from_stat_data);
                    let rag_heading =
                        format_recalled_memories_heading(current_time_label.as_deref());
                    let heading_overhead = if existing_rag_idx.is_some() {
                        2
                    } else {
                        estimate_prompt_tokens(&rag_heading).saturating_add(6)
                    };
                    let mut budget_left = remaining_slack.saturating_sub(heading_overhead);
                    let mut accepted: Vec<(usize, String)> = Vec::new();
                    for item in newly_recalled {
                        let formatted = format_recalled_history_excerpt(&item);
                        let tok_cost = estimate_prompt_tokens(&formatted).saturating_add(2);
                        if tok_cost <= budget_left {
                            budget_left = budget_left.saturating_sub(tok_cost);
                            accepted.push((item.chapter_index, formatted));
                        } else if accepted.is_empty() && budget_left >= 40 {
                            let header = format_recalled_history_header(&item);
                            let header_toks = estimate_prompt_tokens(&header).saturating_add(4);
                            let body_tok_budget = budget_left.saturating_sub(header_toks);
                            if body_tok_budget >= 20 {
                                let max_chars = body_tok_budget.saturating_mul(2).min(420);
                                let body_trimmed = item.excerpt.trim();
                                let body_chars = body_trimmed.chars().count();
                                let clipped = if body_chars > max_chars {
                                    let tail: String = body_trimmed
                                        .chars()
                                        .skip(body_chars - max_chars)
                                        .collect();
                                    format!("…{}", tail.trim_start())
                                } else {
                                    body_trimmed.to_string()
                                };
                                let candidate = format!("{header}\n{clipped}");
                                let cand_toks = estimate_prompt_tokens(&candidate).saturating_add(2);
                                if cand_toks <= budget_left {
                                    budget_left = budget_left.saturating_sub(cand_toks);
                                    accepted.push((item.chapter_index, candidate));
                                }
                            }
                        }
                    }
                    if !accepted.is_empty() {
                        accepted.sort_by_key(|(chapter_idx, _)| *chapter_idx);
                        let added_count = accepted.len();
                        let joined_new = accepted
                            .into_iter()
                            .map(|(_, block)| block)
                            .collect::<Vec<_>>()
                            .join("\n\n");
                        let total_count = if let Some(idx) = existing_rag_idx {
                            let existing = &mut depth_injections[idx];
                            if !existing.content.is_empty() {
                                existing.content.push_str("\n\n");
                            }
                            existing.content.push_str(&joined_new);
                            existing.cached_tokens = None;
                            let next_total =
                                input.recalled_memories.len().saturating_add(added_count);
                            existing.source =
                                format!("历史RAG · 远古剧情精准召回 ({next_total} 段 @D1)");
                            next_total
                        } else {
                            depth_injections.push(
                                DepthInjection::new(
                                    1,
                                    86,
                                    PromptRole::System,
                                    format!("历史RAG · 远古剧情精准召回 ({added_count} 段 @D1)"),
                                    format!("{rag_heading}\n{joined_new}"),
                                )
                                .with_shed_tier(ShedPriority::RecalledMemories)
                                .with_coalesce_native_d1(),
                            );
                            added_count
                        };
                        applied_regex_names
                            .retain(|name| !name.starts_with("历史精准召回 (RAG · "));
                        applied_regex_names.push(format!("历史精准召回 (RAG · {total_count} 段)"));
                    }
                }
            }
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
    if total_history_len >= 4 && history_turns_included <= 2 {
        warnings.push(format!(
            "当前上下文预算较紧，仅保留了最近 {history_turns_included} 幕原始对话（共 {total_history_len} 幕），容易引发遗忘或细节错乱；建议在藏书阁调高预设上下文预算或开启前情归档。"
        ));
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

    let history_msg_count = selected_history.len();

    // Append current user turn
    if !effective_user_text.trim().is_empty() || !current_attachments.is_empty() {
        selected_history.push(DraftMessage {
            role: PromptRole::User,
            source: "当前玩家输入".into(),
            content: effective_user_text,
            attachments: current_attachments,
            cached_tokens: Some(effective_user_tokens),
            from_chat_history: true,
            skip_prompt_only_regex: false,
        });
    }

    // Safe `@D2` placement guard: omit whole world-inference cue if conversation history has
    // `< 2` messages OR `@D2` (`slot = base_len - 2`) would land at slot 0 adjacent to the
    // stable prefix before chat messages.
    if world_inference_active && (history_msg_count < 2 || selected_history.len() <= 2) {
        depth_injections.retain(|inj| inj.shed_tier != Some(ShedPriority::WorldInference));
        world_inference_active = false;
        mark_world_omitted(
            &mut effective_world_diagnostic,
            &mut effective_world_candidate,
            &mut effective_framed_world_cue,
            WorldInferenceReasonCode::UnsafePosition,
        );
    }
    let _ = world_inference_active;

    // Generalized card variable/status protocol preservation guard:
    // Prevents preset trailing format envelopes or SPreset tool-reply wrappers (e.g. `soliumbra_reply`
    // / `<game>` / `<options>` / `<summary>` / `<comment>`) from causing the LLM to omit active
    // card-required `<UpdateVariable>` / `<GlobalUpdateVariable*>` blocks or status placeholders.
    let has_active_spreset_request_hook = preset.spreset_enabled
        && preset.spreset.as_ref().is_some_and(|sp| {
            (sp.final_request_processing.enabled
                && !sp.final_request_processing.script.trim().is_empty())
                || !sp.tool_bindings.is_empty()
        });
    let card_protocol_guard = build_card_mvu_protocol_guard(
        card,
        cached_char_post_history.as_deref(),
        &rendered_lorebook_hits,
        preset,
        &post_history_rel,
        has_active_spreset_request_hook,
    );
    if !has_active_spreset_request_hook {
        if let Some(ref guard) = card_protocol_guard {
            post_history_rel.push(DraftMessage::new(
                PromptRole::System,
                "卡内协议保留护栏".into(),
                guard.clone(),
            ));
        }
    }

    // Apply `@D` in-chat depth injections onto `selected_history`
    // Depth 0 = after the latest message; depth K = K messages before the end.
    // On third-party presets (`!preset.is_builtin`), coalesce consecutive Theater-native `@D1`
    // read-only System blocks (RAG + Memory Ledger) into a single System message right before the
    // current user turn so multi-role third-party presets keep minimal fragmentation near their
    // `@D0` / `Post-History` / `Assistant Prefill` tail.
    depth_injections.sort_by(|a, b| a.depth.cmp(&b.depth).then_with(|| a.order.cmp(&b.order)));
    let base_len = selected_history.len();
    let mut bucket_at_slot: Vec<Vec<(DraftMessage, bool)>> =
        (0..=base_len).map(|_| Vec::new()).collect();
    let coalesce_d1_for_third_party = !preset.builtin;
    for inj in depth_injections {
        let slot = base_len.saturating_sub(inj.depth);
        let can_coalesce =
            coalesce_d1_for_third_party && inj.coalesce_native_d1 && inj.role == PromptRole::System;
        if can_coalesce {
            if let Some((first_msg, _)) = bucket_at_slot[slot]
                .iter_mut()
                .find(|(m, c)| *c && m.role == PromptRole::System)
            {
                if !first_msg.content.is_empty() && !inj.content.is_empty() {
                    first_msg.content.push_str("\n\n");
                }
                first_msg.content.push_str(&inj.content);
                first_msg.source.push_str(" + ");
                first_msg.source.push_str(&inj.source);
                first_msg.cached_tokens = None;
                first_msg.skip_prompt_only_regex &= inj.skip_prompt_only_regex;
                continue;
            }
        }
        bucket_at_slot[slot].push((
            DraftMessage {
                role: inj.role,
                source: inj.source,
                content: inj.content,
                attachments: Vec::new(),
                cached_tokens: inj.cached_tokens,
                from_chat_history: false,
                skip_prompt_only_regex: inj.skip_prompt_only_regex,
            },
            can_coalesce,
        ));
    }
    let mut chat_with_injections: Vec<DraftMessage> = Vec::with_capacity(base_len + 8);
    for (idx, msg) in selected_history.into_iter().enumerate() {
        chat_with_injections.extend(bucket_at_slot[idx].drain(..).map(|(m, _)| m));
        chat_with_injections.push(msg);
    }
    chat_with_injections.extend(bucket_at_slot[base_len].drain(..).map(|(m, _)| m));

    // Combine pre_history + chat_with_injections + post_history_rel
    let mut combined: Vec<DraftMessage> = Vec::new();
    combined.append(&mut pre_history);
    combined.append(&mut chat_with_injections);
    combined.append(&mut post_history_rel);

    // Optional Assistant Prefill (already expanded and budgeted in `fixed_tokens` above)
    let mut prefill_prefix = String::new();
    if let Some((role, source, body, is_assistant_prefill)) = prefill_draft_msg {
        if is_assistant_prefill {
            prefill_prefix = expanded_prefill;
        }
        combined.push(DraftMessage::new(role, source, body));
    }

    // Apply role merge strategy (honoring SPreset `ForcedPostProcessing` when active)
    let mut merged = apply_role_merge(combined, preset.effective_role_merge());

    // Apply legacy prompt-wide `PromptOnly` regex scripts across outgoing messages:
    // - On chat-history/current-user messages (`from_chat_history == true`), skip scripts that
    //   already ran as `UserInput` / `AiOutput` so dual-placement scripts like
    //   `[UserInput, AiOutput, PromptOnly]` never double-execute, and compute exact ST chat depth
    //   relative to the actual chat-history tail (`0` = current user, `1` = latest AI, ...),
    //   ignoring `post_history_rel`, `@D` injections, and prefill.
    // - On non-chat preset blocks / injections / prefill (`from_chat_history == false`), run ALL
    //   `PromptOnly` scripts (including dual-placement ones that never ran on preset blocks) with
    //   `message_depth = None` so depth-gated chat-history scripts cleanly skip non-chat blocks.
    let prompt_only_scripts: Vec<&RegexScript> = input
        .regex_scripts
        .iter()
        .filter(|s| {
            s.enabled
                && !s.find_regex.trim().is_empty()
                && s.placement.contains(&RegexPlacement::PromptOnly)
                && (!s.markdown_only || s.prompt_only)
        })
        .collect();
    if !prompt_only_scripts.is_empty() {
        let user_only_scripts: Vec<RegexScript> = prompt_only_scripts
            .iter()
            .filter(|s| !s.placement.contains(&RegexPlacement::UserInput))
            .map(|s| (*s).clone())
            .collect();
        let ai_only_scripts: Vec<RegexScript> = prompt_only_scripts
            .iter()
            .filter(|s| !s.placement.contains(&RegexPlacement::AiOutput))
            .map(|s| (*s).clone())
            .collect();
        let all_prompt_only_scripts: Vec<RegexScript> = prompt_only_scripts
            .iter()
            .map(|s| (*s).clone())
            .collect();

        let mut chat_depths: Vec<Option<usize>> = vec![None; merged.len()];
        let mut next_chat_depth = 0usize;
        for idx in (0..merged.len()).rev() {
            if merged[idx].from_chat_history {
                chat_depths[idx] = Some(next_chat_depth);
                next_chat_depth += 1;
            }
        }

        for (idx, msg) in merged.iter_mut().enumerate() {
            if msg.skip_prompt_only_regex {
                continue;
            }
            let scripts_for_msg: &[RegexScript] = if msg.from_chat_history {
                match msg.role {
                    PromptRole::User => &user_only_scripts,
                    PromptRole::Assistant => &ai_only_scripts,
                    PromptRole::System => &all_prompt_only_scripts,
                }
            } else {
                &all_prompt_only_scripts
            };
            if scripts_for_msg.is_empty() {
                continue;
            }
            let msg_depth = if msg.from_chat_history && msg.role != PromptRole::System {
                chat_depths[idx]
            } else {
                None
            };
            if let Some(ref world_block) = effective_framed_world_cue {
                if let Some(pos) = msg.content.find(world_block.as_str()) {
                    let prefix = &msg.content[..pos];
                    let suffix = &msg.content[pos + world_block.len()..];
                    let rx_prefix = if prefix.is_empty() {
                        None
                    } else {
                        Some(apply_regex_scripts_with_context(
                            prefix,
                            scripts_for_msg,
                            RegexPlacement::PromptOnly,
                            false,
                            msg_depth,
                            Some((cbs_ctx, cbs_state, &mut cbs_roll_seq)),
                        ))
                    };
                    let rx_suffix = if suffix.is_empty() {
                        None
                    } else {
                        Some(apply_regex_scripts_with_context(
                            suffix,
                            scripts_for_msg,
                            RegexPlacement::PromptOnly,
                            false,
                            msg_depth,
                            Some((cbs_ctx, cbs_state, &mut cbs_roll_seq)),
                        ))
                    };
                    let next_prefix = rx_prefix
                        .as_ref()
                        .map(|r| r.output.as_str())
                        .unwrap_or(prefix);
                    let next_suffix = rx_suffix
                        .as_ref()
                        .map(|r| r.output.as_str())
                        .unwrap_or(suffix);
                    let rebuilt = format!("{next_prefix}{world_block}{next_suffix}");
                    if rebuilt != msg.content {
                        msg.content = rebuilt;
                        msg.cached_tokens = None;
                    }
                    if let Some(r) = rx_prefix {
                        applied_regex_names.extend(r.applied_names);
                        warnings.extend(r.warnings);
                    }
                    if let Some(r) = rx_suffix {
                        applied_regex_names.extend(r.applied_names);
                        warnings.extend(r.warnings);
                    }
                    continue;
                }
            }
            let rx = apply_regex_scripts_with_context(
                &msg.content,
                scripts_for_msg,
                RegexPlacement::PromptOnly,
                false,
                msg_depth,
                Some((cbs_ctx, cbs_state, &mut cbs_roll_seq)),
            );
            if rx.output != msg.content {
                msg.content = rx.output;
                msg.cached_tokens = None;
            }
            applied_regex_names.extend(rx.applied_names);
            warnings.extend(rx.warnings);
        }
    }

    let total_chars: usize = merged.iter().map(|m| m.content.chars().count()).sum();
    let estimated_tokens: usize = merged
        .iter_mut()
        .map(DraftMessage::token_count_with_overhead)
        .sum();
    let messages: Vec<Value> = merged
        .iter()
        .map(|m| {
            if m.attachments.is_empty() {
                json!({
                    "role": m.role.as_api_str(),
                    "content": m.content,
                })
            } else {
                let mut parts: Vec<Value> = Vec::with_capacity(m.attachments.len() + 1);
                let text_part = if m.content.is_empty() {
                    "（玩家发送了图片）"
                } else {
                    m.content.as_str()
                };
                parts.push(json!({
                    "type": "text",
                    "text": text_part,
                }));
                for url in &m.attachments {
                    parts.push(json!({
                        "type": "image_url",
                        "image_url": {
                            "url": url,
                        },
                    }));
                }
                json!({
                    "role": m.role.as_api_str(),
                    "content": parts,
                })
            }
        })
        .collect();
    let trace_messages: Vec<PromptTraceMessage> = merged
        .into_iter()
        .map(|m| {
            let trace_content = if m.attachments.is_empty() {
                m.content
            } else if m.content.is_empty() {
                format!("[附带 {} 张图片]", m.attachments.len())
            } else {
                format!("{}\n[附带 {} 张图片]", m.content, m.attachments.len())
            };
            PromptTraceMessage {
                role: m.role.as_api_str().to_string(),
                source: m.source,
                content: trace_content,
            }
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
        output_reserve_tokens: Some(output_reserve_tokens),
        history_turns_included,
        lorebook_hits: lore_traces,
        applied_regex_names,
        warnings,
        messages: trace_messages,
        spreset_messages: None,
        dispatched_messages: None,
        dispatched_meta: None,
        prefix_diff: None,
        world_inference_trace: effective_world_diagnostic,
        runtime_status: None,
    };

    AssembledPrompt {
        messages,
        trace,
        rendered_lorebook_hits,
        prefill_prefix,
        next_history_window_anchor_node_id,
        card_protocol_guard,
        world_inference_candidate: effective_world_candidate,
    }
}

const CARD_PROTOCOL_GUARD_MARKER: &str = "[卡内协议强制保留]";

fn collect_card_mvu_protocol_tags(text: &str, var_tags: &mut Vec<String>, placeholder_tags: &mut Vec<String>) {
    static VAR_TAG_RE: OnceLock<Regex> = OnceLock::new();
    let var_re = VAR_TAG_RE.get_or_init(|| {
        Regex::new(r"(?i)<((?:Global)?UpdateVariable(?:_[A-Za-z0-9_-]+)?)\b").unwrap()
    });
    for cap in var_re.captures_iter(text) {
        if let Some(tag) = cap.get(1).map(|m| m.as_str()) {
            if !var_tags.iter().any(|existing| existing.eq_ignore_ascii_case(tag)) {
                var_tags.push(tag.to_string());
            }
        }
    }

    static PLACEHOLDER_TAG_RE: OnceLock<Regex> = OnceLock::new();
    let ph_re = PLACEHOLDER_TAG_RE.get_or_init(|| {
        Regex::new(
            r"(?i)<((?:Global)?StatusPlaceHolderImpl(?:_[A-Za-z0-9_-]+)?|DesireFolio)\s*/\s*>",
        )
        .unwrap()
    });
    for cap in ph_re.captures_iter(text) {
        if let Some(tag) = cap.get(1).map(|m| m.as_str()) {
            let formatted = format!("<{tag}/>");
            if !placeholder_tags
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&formatted))
            {
                placeholder_tags.push(formatted);
            }
        }
    }
}

fn post_history_has_preset_format_envelope(post_history_rel: &[DraftMessage]) -> bool {
    if post_history_rel.is_empty() {
        return false;
    }
    let combined: String = post_history_rel
        .iter()
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    if combined.trim().is_empty() {
        return false;
    }
    let lower = combined.to_ascii_lowercase();
    // If the preset's trailing post-history instructions already explicitly reinforce
    // `<UpdateVariable>` / `<GlobalUpdateVariable>`, no extra reminder is needed.
    if lower.contains("<updatevariable") || lower.contains("<globalupdatevariable") {
        return false;
    }
    lower.contains("<options")
        || lower.contains("<summary")
        || lower.contains("<comment")
        || lower.contains("<game>")
        || lower.contains("game_content")
        || lower.contains("soliumbra_reply")
        || lower.contains("<order>")
        || combined.contains("输出格式")
        || combined.contains("最终输出")
        || combined.contains("正文协议")
}

fn build_card_mvu_protocol_guard(
    card: &CharacterCard,
    rendered_char_post_history: Option<&str>,
    rendered_lorebook_hits: &[RenderedLorebookHit],
    preset: &TheaterPreset,
    post_history_rel: &[DraftMessage],
    spreset_enabled: bool,
) -> Option<String> {
    let mut var_tags: Vec<String> = Vec::new();
    let mut placeholder_tags: Vec<String> = Vec::new();

    for card_text in [
        card.description.as_str(),
        card.system_prompt.as_str(),
        card.personality.as_str(),
        card.scenario.as_str(),
        rendered_char_post_history.unwrap_or(""),
    ] {
        if !card_text.is_empty() {
            collect_card_mvu_protocol_tags(card_text, &mut var_tags, &mut placeholder_tags);
        }
    }
    for hit in rendered_lorebook_hits {
        if hit.entry_id.starts_with("__elaina_") {
            continue;
        }
        // Consumed `Outlet` hits are already verified to have expanded into an active slot
        // (including card fields even when the preset itself has no `{{outlet::...}}` reference).
        if hit.position != LorebookPosition::Outlet
            && !preset_allows_lorebook_position(preset, hit.position)
        {
            continue;
        }
        collect_card_mvu_protocol_tags(&hit.rendered_content, &mut var_tags, &mut placeholder_tags);
    }

    if var_tags.is_empty() {
        return None;
    }
    if !spreset_enabled && !post_history_has_preset_format_envelope(post_history_rel) {
        return None;
    }

    let var_list = var_tags
        .iter()
        .take(3)
        .map(|t| format!("<{t}>...</{t}>"))
        .collect::<Vec<_>>()
        .join(" / ");
    let placeholder_clause = if placeholder_tags.is_empty() {
        String::new()
    } else {
        let ph_list = placeholder_tags
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join("、");
        format!("以及状态占位符 {ph_list}")
    };

    Some(format!(
        "{CARD_PROTOCOL_GUARD_MARKER} 无论预设使用何种正文包裹标签或工具回复参数，均不得省略角色卡/世界书要求的变量更新块：每次回复仍须在正文闭合后完整输出 {var_list}（无变化按卡内规则留空或 []）{placeholder_clause}。"
    ))
}

fn request_extras_is_silent_mvu_tool_call(
    tools: Option<&[Value]>,
    json_schema: Option<&Value>,
) -> bool {
    if json_schema
        .and_then(|s| s.get("name"))
        .and_then(Value::as_str)
        .is_some_and(|n| n.eq_ignore_ascii_case("mvu_json_patch"))
    {
        return true;
    }
    if let Some(tool_list) = tools {
        if tool_list.iter().any(|t| {
            let name = t
                .pointer("/function/name")
                .or_else(|| t.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let lower = name.to_ascii_lowercase();
            lower.starts_with("mvu_variableupdate") || lower.starts_with("mvu_updateround")
        }) {
            return true;
        }
    }
    false
}

/// Injects the compact card variable/status protocol preservation reminder into the **final
/// turn message** of an `SPreset` / script-overridden `messages` payload without disturbing
/// any cached prefix turns, role alternation, or OpenAI/Gemini tool-call schemas.
pub fn attach_card_protocol_guard_after_spreset(
    target_messages: &mut Vec<Value>,
    guard: Option<&str>,
    tools: Option<&[Value]>,
    json_schema: Option<&Value>,
) -> bool {
    let Some(guard_text) = guard.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    if target_messages.is_empty() || request_extras_is_silent_mvu_tool_call(tools, json_schema) {
        return false;
    }
    let Some(last) = target_messages.last_mut() else {
        return false;
    };
    let role = last.get("role").and_then(Value::as_str).unwrap_or("");
    match role {
        "tool" => {
            let Some(raw) = last.get("content").and_then(Value::as_str) else {
                return false;
            };
            if raw.contains(CARD_PROTOCOL_GUARD_MARKER) {
                return false;
            }
            if let Ok(mut parsed) = serde_json::from_str::<serde_json::Map<String, Value>>(raw) {
                parsed.insert(
                    "card_protocol_reminder".into(),
                    Value::String(guard_text.to_string()),
                );
                if let Ok(serialized) = serde_json::to_string(&Value::Object(parsed)) {
                    if let Some(obj) = last.as_object_mut() {
                        obj.insert("content".into(), Value::String(serialized));
                        return true;
                    }
                }
            }
            false
        }
        "user" | "system" => {
            if let Some(raw) = last.get("content").and_then(Value::as_str) {
                if raw.contains(CARD_PROTOCOL_GUARD_MARKER) {
                    return false;
                }
                let updated = if raw.trim().is_empty() {
                    guard_text.to_string()
                } else {
                    format!("{raw}\n\n{guard_text}")
                };
                if let Some(obj) = last.as_object_mut() {
                    obj.insert("content".into(), Value::String(updated));
                    return true;
                }
                return false;
            }
            if let Some(parts) = last.get_mut("content").and_then(Value::as_array_mut) {
                let already_present = parts.iter().any(|p| {
                    p.get("text")
                        .and_then(Value::as_str)
                        .is_some_and(|t| t.contains(CARD_PROTOCOL_GUARD_MARKER))
                });
                if already_present {
                    return false;
                }
                parts.push(json!({
                    "type": "text",
                    "text": guard_text,
                }));
                return true;
            }
            false
        }
        _ => false,
    }
}

/// Compute bounded output token reserve subtracted from `history_token_budget` so
/// presets with huge `max_tokens` (e.g. 65535) never starve input history while still
/// honoring the active tier's reserve cap (`8K` light / `16K` standard / `32K` deep).
pub fn compute_output_reserve_tokens_with_cap(
    max_tokens: Option<u32>,
    context_budget_tokens: usize,
    reserve_cap: usize,
) -> usize {
    let cap = reserve_cap.max(1_024);
    (max_tokens.unwrap_or(2_048) as usize)
        .clamp(1_024, cap)
        .min(context_budget_tokens / 4)
}

/// Legacy default wrapper (8,192 cap) kept for backward-compatible unit tests.
pub fn compute_output_reserve_tokens(
    max_tokens: Option<u32>,
    context_budget_tokens: usize,
) -> usize {
    compute_output_reserve_tokens_with_cap(max_tokens, context_budget_tokens, 8_192)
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
        let mut user_attachments = Vec::new();
        let mut passed_leading_system = false;
        let mut any_chat_history = false;
        for m in msgs {
            if !passed_leading_system && m.role == PromptRole::System && m.attachments.is_empty() {
                if !m.content.trim().is_empty() {
                    system_parts.push(m.content);
                }
            } else {
                passed_leading_system = true;
                any_chat_history |= m.from_chat_history;
                if !m.content.trim().is_empty() {
                    let prefix = match m.role {
                        PromptRole::Assistant => "[Assistant]\n",
                        PromptRole::System => "[System]\n",
                        PromptRole::User => "",
                    };
                    user_parts.push(format!("{prefix}{}", m.content));
                }
                if !m.attachments.is_empty() {
                    user_attachments.extend(m.attachments);
                }
            }
        }
        let mut out = Vec::new();
        if !system_parts.is_empty() {
            out.push(DraftMessage::new(
                PromptRole::System,
                "Single-User System".into(),
                system_parts.join("\n\n"),
            ));
        }
        if !user_parts.is_empty() || !user_attachments.is_empty() {
            let mut folded = DraftMessage::new_with_attachments(
                PromptRole::User,
                "Single-User Folded Prompt".into(),
                user_parts.join("\n\n"),
                user_attachments,
            );
            folded.from_chat_history = any_chat_history;
            out.push(folded);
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
                    m.cached_tokens = None;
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
                if !m.attachments.is_empty() {
                    last.attachments.extend(m.attachments);
                }
                last.from_chat_history |= m.from_chat_history;
                last.skip_prompt_only_regex &= m.skip_prompt_only_regex;
                last.source.push_str(" + ");
                last.source.push_str(&m.source);
                last.cached_tokens = None;
                continue;
            }
        }
        out.push(m);
    }
    out
}

/// Strip multimodal `content` arrays (`[{"type":"text",...},{"type":"image_url",...}]`) down to
/// plain `Value::String` text before sending `request.messages` into SPreset JS preprocessing so
/// scripts calling `msg.content.replace(...)` never crash on array content.
pub fn strip_multimodal_images_for_spreset(messages: &mut [Value]) -> bool {
    let mut stripped_any = false;
    for msg in messages.iter_mut() {
        let Some(parts) = msg.get("content").and_then(Value::as_array) else {
            continue;
        };
        let joined_text = parts
            .iter()
            .filter_map(|p| {
                if p.get("type").and_then(Value::as_str) == Some("text") {
                    p.get("text").and_then(Value::as_str)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        if let Some(obj) = msg.as_object_mut() {
            obj.insert("content".into(), Value::String(joined_text));
            stripped_any = true;
        }
    }
    stripped_any
}

fn extract_message_plain_text(msg: &Value) -> String {
    match msg.get("content") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|p| {
                if p.get("type").and_then(Value::as_str) == Some("text") {
                    p.get("text").and_then(Value::as_str)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn user_text_snippet_matches(target_msg: &Value, source_text: &str) -> bool {
    let trimmed = source_text.trim();
    if trimmed.is_empty() || trimmed == "（玩家发送了图片）" {
        return false;
    }
    let target_text = extract_message_plain_text(target_msg);
    if target_text.trim().is_empty() {
        return false;
    }
    let snippet: String = trimmed.chars().take(32).collect();
    if snippet.chars().count() >= 2 && target_text.contains(&snippet) {
        return true;
    }
    let tail_snippet: String = trimmed
        .chars()
        .rev()
        .take(32)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    tail_snippet.chars().count() >= 2 && target_text.contains(&tail_snippet)
}

/// Re-attach multimodal `image_url` blocks from the intact assembled `source_multimodal_messages`
/// back onto `target_messages` after SPreset JS preprocessing finishes (right before LLM dispatch).
///
/// - When SPreset preserves `role: "user"` turns (normal or single-user folded presets), attaches
///   each turn's images to its matching `role: "user"` message by text snippet or reverse ordinal.
/// - When tool-call SPresets (e.g. `Meowssiah`) move later user turns into `role: "tool"` /
///   `function` payloads leaving only Turn 0 as `role: "user"`, avoids gluing Turn N's images onto
///   Turn 0 (which would detach them from Turn N and bust Token 0's KV cache) and instead appends
///   a trailing `role: "user"` multimodal message carrying the images.
pub fn reattach_multimodal_images_after_spreset(
    target_messages: &mut Vec<Value>,
    source_multimodal_messages: &[Value],
) -> usize {
    let source_user_entries: Vec<(String, Vec<Value>)> = source_multimodal_messages
        .iter()
        .filter(|m| m.get("role").and_then(Value::as_str) == Some("user"))
        .map(|m| {
            let text = extract_message_plain_text(m);
            let images = m
                .get("content")
                .and_then(Value::as_array)
                .map(|parts| {
                    parts
                        .iter()
                        .filter(|p| p.get("type").and_then(Value::as_str) == Some("image_url"))
                        .cloned()
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            (text, images)
        })
        .collect();

    if source_user_entries.iter().all(|(_, imgs)| imgs.is_empty()) {
        return 0;
    }

    // Snapshot already-attached image URLs across `target_messages` for guaranteed idempotency.
    let mut existing_urls: std::collections::HashSet<String> = std::collections::HashSet::new();
    for msg in target_messages.iter() {
        if let Some(parts) = msg.get("content").and_then(Value::as_array) {
            for p in parts {
                if p.get("type").and_then(Value::as_str) == Some("image_url") {
                    if let Some(url) = p.pointer("/image_url/url").and_then(Value::as_str) {
                        existing_urls.insert(url.to_string());
                    }
                }
            }
        }
    }

    let target_user_indices: Vec<usize> = target_messages
        .iter()
        .enumerate()
        .filter_map(|(idx, m)| {
            (m.get("role").and_then(Value::as_str) == Some("user")).then_some(idx)
        })
        .collect();
    let last_tool_idx: Option<usize> = target_messages
        .iter()
        .enumerate()
        .rev()
        .find_map(|(idx, m)| {
            matches!(
                m.get("role").and_then(Value::as_str),
                Some("tool" | "function")
            )
            .then_some(idx)
        });
    let has_tool_messages = last_tool_idx.is_some();

    let total_source_users = source_user_entries.len();
    let mut pending_by_target: std::collections::BTreeMap<usize, Vec<Value>> =
        std::collections::BTreeMap::new();
    let mut trailing_append_images: Vec<Value> = Vec::new();

    for (src_idx, (src_text, raw_imgs)) in source_user_entries.into_iter().enumerate() {
        let imgs: Vec<Value> = raw_imgs
            .into_iter()
            .filter(|p| {
                p.pointer("/image_url/url")
                    .and_then(Value::as_str)
                    .map(|url| !existing_urls.contains(url))
                    .unwrap_or(true)
            })
            .collect();
        if imgs.is_empty() {
            continue;
        }

        // 1. Try matching an eligible target `role: "user"` message by non-empty text snippet.
        let snippet_match = target_user_indices.iter().rev().copied().find(|&t_idx| {
            let after_tools = last_tool_idx.is_none_or(|tool_i| t_idx > tool_i);
            after_tools && user_text_snippet_matches(&target_messages[t_idx], &src_text)
        });
        if let Some(target_msg_idx) = snippet_match {
            pending_by_target
                .entry(target_msg_idx)
                .or_default()
                .extend(imgs);
            continue;
        }

        // 2. If SPreset restructured chat into tool-call messages, only attach to an existing
        //    `role: "user"` message if one exists AFTER the last `tool`/`function` message.
        //    Otherwise append a trailing `role: "user"` message so Turn 0's cache prefix stays intact.
        if has_tool_messages {
            if let Some(&tail_u) = target_user_indices
                .last()
                .filter(|&&u_idx| last_tool_idx.is_none_or(|tool_i| u_idx > tool_i))
            {
                pending_by_target.entry(tail_u).or_default().extend(imgs);
            } else {
                trailing_append_images.extend(imgs);
            }
            continue;
        }

        if target_user_indices.is_empty() {
            trailing_append_images.extend(imgs);
            continue;
        }

        // 3. Non-tool SPreset positional reverse-ordinal match (handling normal & folded layouts).
        let rev_offset = total_source_users - 1 - src_idx;
        let candidate_idx = if rev_offset < target_user_indices.len() {
            target_user_indices[target_user_indices.len() - 1 - rev_offset]
        } else {
            *target_user_indices.last().unwrap()
        };
        let assistants_after = target_messages[candidate_idx + 1..]
            .iter()
            .filter(|m| m.get("role").and_then(Value::as_str) == Some("assistant"))
            .count();
        let collapsed_before_history = target_user_indices.len() < total_source_users
            && ((src_idx == total_source_users - 1 && assistants_after >= 1)
                || assistants_after >= 2);
        if collapsed_before_history {
            trailing_append_images.extend(imgs);
        } else {
            pending_by_target
                .entry(candidate_idx)
                .or_default()
                .extend(imgs);
        }
    }

    let mut reattached_count = 0usize;
    for (target_idx, image_parts) in pending_by_target {
        let Some(obj) = target_messages.get_mut(target_idx).and_then(Value::as_object_mut) else {
            continue;
        };
        match obj.get_mut("content") {
            Some(Value::Array(arr)) => {
                reattached_count += image_parts.len();
                arr.extend(image_parts);
            }
            Some(Value::String(text)) => {
                let text_owned = if text.is_empty() {
                    "（玩家发送了图片）".to_string()
                } else {
                    text.clone()
                };
                let mut parts = Vec::with_capacity(image_parts.len() + 1);
                parts.push(json!({
                    "type": "text",
                    "text": text_owned,
                }));
                reattached_count += image_parts.len();
                parts.extend(image_parts);
                obj.insert("content".into(), Value::Array(parts));
            }
            _ => {
                let mut parts = Vec::with_capacity(image_parts.len() + 1);
                parts.push(json!({
                    "type": "text",
                    "text": "（玩家发送了图片）",
                }));
                reattached_count += image_parts.len();
                parts.extend(image_parts);
                obj.insert("content".into(), Value::Array(parts));
            }
        }
    }

    if !trailing_append_images.is_empty() {
        let mut parts = Vec::with_capacity(trailing_append_images.len() + 1);
        parts.push(json!({
            "type": "text",
            "text": "（玩家本轮附带图片）",
        }));
        reattached_count += trailing_append_images.len();
        parts.extend(trailing_append_images);
        target_messages.push(json!({
            "role": "user",
            "content": parts,
        }));
    }

    reattached_count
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

fn is_inside_inline_backticks(text: &str, start: usize, end: usize) -> bool {
    let before = &text[..start];
    if before.ends_with('`') {
        return true;
    }
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let line_end = text[end..]
        .find('\n')
        .map_or(text.len(), |i| end + i);
    let backticks_before = text[line_start..start]
        .bytes()
        .filter(|&b| b == b'`')
        .count();
    backticks_before % 2 == 1 && text[end..line_end].contains('`')
}

fn strip_leading_think_comment_slice(input: &str) -> &str {
    use std::sync::LazyLock;
    static LEADING_THINK_COMMENT_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?is)^(?:\s*(?:&lt;|<)!--\s*(?:&lt;|<)/(?:think|cot)(?:&gt;|>)\s*--(?:&gt;|>))+",
        )
        .expect("valid leading think comment re")
    });
    if let Some(m) = LEADING_THINK_COMMENT_RE.find(input) {
        &input[m.end()..]
    } else {
        input
    }
}

fn trailing_think_comment_len(input: &str) -> usize {
    use std::sync::LazyLock;
    static TRAILING_RAW_THINK_COMMENT_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)^(?:\s*<!--\s*</(?:think|cot)>\s*-->)+")
            .expect("valid trailing raw think comment re")
    });
    TRAILING_RAW_THINK_COMMENT_RE
        .find(input)
        .map_or(0, |m| m.end())
}

fn find_matching_thinking_close_tag(
    text: &str,
    search_from: usize,
    open_tag: &str,
) -> Option<(usize, usize)> {
    let base_open = open_tag.trim_end_matches('~');
    let allow_tilde = base_open.eq_ignore_ascii_case("think_nya")
        || base_open.eq_ignore_ascii_case("report_nya");
    let bytes = text.as_bytes();
    let tag_bytes = base_open.as_bytes();
    let mut pos = search_from;
    while pos + 2 + tag_bytes.len() < bytes.len() {
        let rel = text[pos..].find("</")?;
        let open_close = pos + rel;
        let name_start = open_close + 2;
        let name_end = name_start + tag_bytes.len();
        if name_end <= bytes.len() && bytes[name_start..name_end].eq_ignore_ascii_case(tag_bytes) {
            let mut cursor = name_end;
            if allow_tilde && cursor < bytes.len() && bytes[cursor] == b'~' {
                cursor += 1;
            }
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            if cursor < bytes.len() && bytes[cursor] == b'>' {
                let mut block_end = cursor + 1;
                block_end += trailing_think_comment_len(&text[block_end..]);
                return Some((open_close, block_end));
            }
        }
        pos = open_close + 2;
    }
    None
}

fn extract_outer_thinking_wrappers(raw: &str) -> (Vec<String>, String) {
    use std::sync::LazyLock;
    static WRAPPER_TAG_OPEN_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)<(think_nya~?|report_nya~?|recorder_thinking|antml:thinking|seed:think|thinking|thought|think|reasoning|scratchpad|cot)(?:\s[^>]*)?>",
        )
        .expect("valid wrapper tag open re")
    });

    let mut blocks = Vec::new();
    let mut remainder = String::with_capacity(raw.len());
    let mut cursor = 0usize;
    while cursor < raw.len() {
        let Some(caps) = WRAPPER_TAG_OPEN_RE.captures(&raw[cursor..]) else {
            remainder.push_str(&raw[cursor..]);
            break;
        };
        let whole = caps.get(0).unwrap();
        let tag_name = caps.get(1).unwrap().as_str();
        let block_start = cursor + whole.start();
        let body_start = cursor + whole.end();
        remainder.push_str(&raw[cursor..block_start]);

        if let Some((body_end, block_end)) =
            find_matching_thinking_close_tag(raw, body_start, tag_name)
        {
            blocks.push(raw[body_start..body_end].to_string());
            cursor = block_end;
        } else {
            // Trailing unclosed thinking wrapper (streaming / truncated).
            blocks.push(raw[body_start..].to_string());
            break;
        }
    }
    (blocks, remainder)
}

fn find_escaped_or_raw_close_tag(
    text: &str,
    search_from: usize,
    tag_name: &str,
    is_escaped: bool,
) -> Option<usize> {
    let needle = if is_escaped {
        format!("&lt;/{tag_name}&gt;")
    } else {
        format!("</{tag_name}>")
    };
    let lower_slice = text[search_from..].to_ascii_lowercase();
    let lower_needle = needle.to_ascii_lowercase();
    lower_slice.find(&lower_needle).map(|rel| search_from + rel)
}

fn tail_chars_slice(text: &str, max_chars: usize) -> &str {
    let mut start = text.len();
    for (count, (idx, _)) in text.char_indices().rev().enumerate() {
        start = idx;
        if count + 1 >= max_chars {
            break;
        }
    }
    &text[start..]
}

fn looks_like_html_ui(before: &str) -> bool {
    use std::sync::LazyLock;
    static HTML_UI_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)<(?:!doctype|html|style|script|div|table)\b")
            .expect("valid html ui re")
    });
    HTML_UI_RE.is_match(before)
}

/// Detect and recover story prose that a model accidentally stuffed inside a
/// `<think_nya>` / `<report_nya>` / `<think>` wrapper — BOTH HTML-escaped
/// (`&lt;...&gt;` from SPreset `toolCallFormatter`) AND unescaped stuffed wrappers.
///
/// Only triggers when there is no real prose outside the thinking wrapper.
/// Priority 1 splits on the LAST non-backticked explicit reasoning end delimiter with
/// non-empty tail; Priority 2 scans ALL line-start `<game>`/`<game_content>`/`<story_body>`
/// openings, skipping placeholder templates and draft blocks when a later valid block exists,
/// and picks the LAST valid candidate.
pub fn recover_escaped_body_from_thinking_wrapper(raw: &str) -> Option<String> {
    recover_escaped_body_from_thinking_wrapper_with_mode(raw, false)
}

pub(crate) fn recover_escaped_body_from_thinking_wrapper_with_mode(
    raw: &str,
    streaming: bool,
) -> Option<String> {
    if !raw.contains('<') {
        return None;
    }

    use std::sync::LazyLock;
    static HTML_COMMENT_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)<!--[\s\S]*?-->").expect("valid html comment re")
    });
    static THINK_COMMENT_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)<!--\s*</(?:think|cot)>\s*-->").expect("valid think comment re")
    });
    static INNER_END_DELIM_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)(?:&lt;(?:/(?:think_nya~?|report_nya~?|recorder_thinking|antml:thinking|seed:think|thinking|thought|think|reasoning|scratchpad|cot)|[｜|]end[▁_]of[▁_](?:thinking|thought)[｜|])&gt;|<(?:/(?:think_nya~?|report_nya~?|recorder_thinking|antml:thinking|seed:think|thinking|thought|think|reasoning|scratchpad|cot)|[｜|]end[▁_]of[▁_](?:thinking|thought)[｜|])>)",
        )
        .expect("valid inner end delim re")
    });
    static BODY_OPEN_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?im)(?:^|\n)[ \t]*(?:&lt;(game_content|game|story_body)\b[^&\n]*&gt;|<(game_content|game|story_body)\b[^>\n]*>)",
        )
        .expect("valid body open re")
    });
    static PLACEHOLDER_BODY_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"^[.…·\-_\s]+$").expect("valid placeholder body re")
    });
    static DRAFT_PREFIX_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)(?:草稿|初稿|试写|\bdraft)\s*[:：]?").expect("valid draft prefix re")
    });
    static ESCAPED_TAG_HINT_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)&lt;/?(?:game_content|game|story_body|options|option|summary|comment|UpdateVariable|StatusPlaceHolderImpl)\b",
        )
        .expect("valid escaped tag hint re")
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
    // visible prose already exists outside thinking wrappers.
    let (blocks, remainder) = extract_outer_thinking_wrappers(raw);
    if blocks.is_empty() {
        return None;
    }

    let outer_visible = HTML_COMMENT_RE.replace_all(&remainder, "");
    if !outer_visible.trim().is_empty() {
        return None;
    }

    let mut preserved_thinking: Vec<String> = Vec::new();
    let mut recovered_body: Option<(String, bool)> = None;

    for inner in &blocks {
        if recovered_body.is_some() {
            let trimmed = inner.trim();
            if !trimmed.is_empty() {
                preserved_thinking.push(trimmed.to_string());
            }
            continue;
        }

        // Priority 1: Split on the LAST non-backticked explicit reasoning end delimiter
        // with non-empty tail (after stripping any immediately following `<!--</think>-->`).
        let mut split_result: Option<(&str, &str, bool)> = INNER_END_DELIM_RE
            .find_iter(inner)
            .filter(|m| !is_inside_inline_backticks(inner, m.start(), m.end()))
            .filter_map(|m| {
                let tail_raw = strip_leading_think_comment_slice(&inner[m.end()..]);
                if tail_raw.trim().is_empty() {
                    None
                } else {
                    let is_escaped = m.as_str().to_ascii_lowercase().starts_with("&lt;");
                    Some((&inner[..m.start()], tail_raw, is_escaped))
                }
            })
            .last();

        // Priority 2 (only if Priority 1 has no match): Scan ALL line-start
        // `<game>`/`<game_content>`/`<story_body>` openings, skip placeholder templates and
        // draft blocks when a later valid block exists, and pick the LAST valid candidate.
        if split_result.is_none() {
            struct BodyCandidate {
                cut: usize,
                is_escaped: bool,
                is_draft: bool,
                preceded_by_draft: bool,
            }
            let mut candidates: Vec<BodyCandidate> = Vec::new();
            for caps in BODY_OPEN_RE.captures_iter(inner) {
                let whole = caps.get(0).unwrap();
                let (tag_name, is_escaped, tag_marker) = if let Some(m) = caps.get(1) {
                    (m.as_str(), true, "&lt;")
                } else if let Some(m) = caps.get(2) {
                    (m.as_str(), false, "<")
                } else {
                    continue;
                };
                let whole_str = whole.as_str();
                let Some(tag_offset) = whole_str
                    .to_ascii_lowercase()
                    .find(tag_marker)
                else {
                    continue;
                };
                let cut = whole.start() + tag_offset;
                if is_inside_inline_backticks(inner, cut, whole.end()) {
                    continue;
                }
                let after_open = &inner[whole.end()..];
                let close_pos =
                    find_escaped_or_raw_close_tag(inner, whole.end(), tag_name, is_escaped);
                let has_close = close_pos.is_some();
                if !has_close && after_open.trim().chars().count() < 40 {
                    continue;
                }
                let inner_body = match close_pos {
                    Some(c) => &inner[whole.end()..c],
                    None => after_open,
                };
                let trimmed_body = inner_body.trim();
                let non_ws_chars = trimmed_body
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .count();
                if non_ws_chars <= 8 || PLACEHOLDER_BODY_RE.is_match(trimmed_body) {
                    continue;
                }
                let prefix_40 = tail_chars_slice(&inner[..cut], 40);
                let preceded_by_draft = DRAFT_PREFIX_RE.is_match(prefix_40);
                let has_draft_notes = inner_body.contains("（场景：")
                    || inner_body.contains("(场景:")
                    || inner_body.contains("（描写")
                    || inner_body.contains("（结尾停在这里）")
                    || inner_body.contains("(结尾停在这里)");
                candidates.push(BodyCandidate {
                    cut,
                    is_escaped,
                    is_draft: preceded_by_draft || has_draft_notes,
                    preceded_by_draft,
                });
            }

            let chosen = candidates
                .iter()
                .rev()
                .find(|c| !c.is_draft)
                .or_else(|| {
                    let last = candidates.last()?;
                    if streaming && last.preceded_by_draft {
                        None
                    } else {
                        Some(last)
                    }
                });

            if let Some(c) = chosen {
                split_result = Some((&inner[..c.cut], &inner[c.cut..], c.is_escaped));
            }
        }

        if let Some((thinking_part, body_part, is_escaped)) = split_result {
            let t = thinking_part.trim();
            if !t.is_empty() {
                preserved_thinking.push(t.to_string());
            }
            recovered_body = Some((body_part.to_string(), is_escaped));
        } else {
            let t = inner.trim();
            if !t.is_empty() {
                preserved_thinking.push(t.to_string());
            }
        }
    }

    let (body_raw, was_escaped) = recovered_body?;
    let should_unescape =
        was_escaped || (!body_raw.contains("<game") && ESCAPED_TAG_HINT_RE.is_match(&body_raw));
    let mut body = if should_unescape {
        unescape_basic_html_entities(&body_raw)
    } else {
        body_raw
    };
    // Strip stray `<!--</think>-->` / `<!--</cot>-->` left after closing delimiters.
    body = THINK_COMMENT_RE.replace_all(&body, "").into_owned();
    if should_unescape {
        body = HTML_COMMENT_RE.replace_all(&body, "").into_owned();
    }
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
                let mut block_end = cursor + 1;
                block_end += trailing_think_comment_len(&text[block_end..]);
                return Some((open_close, block_end));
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

fn has_visible_content_after_orphan_delim(after: &str) -> bool {
    use std::sync::LazyLock;
    static TRAILING_CONTROL_NOISE_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?is)<!--[\s\S]*?-->|<\|(?:im_end|im_start|eot_id|end_of_text|begin_of_text|endoftext|end|begin_of_thought|end_of_thought|begin_of_thinking|end_of_thinking)\|>|<｜(?:begin|end)▁of▁(?:thinking|sentence)｜>|<｜(?:User|Assistant)｜>|<(?:start|end)_of_turn>|</s>|\[/?INST\]",
        )
        .expect("valid trailing control noise re")
    });
    !TRAILING_CONTROL_NOISE_RE
        .replace_all(after, "")
        .trim()
        .is_empty()
}

fn has_matching_open_tag_in_before(before: &str, xml_close_tag: Option<&str>) -> bool {
    let lower = before.to_ascii_lowercase();
    if let Some(tag) = xml_close_tag {
        let base = tag.trim_end_matches('~').to_ascii_lowercase();
        let prefix = format!("<{base}");
        let bytes = lower.as_bytes();
        let mut pos = 0usize;
        while let Some(rel) = lower[pos..].find(&prefix) {
            let abs = pos + rel;
            let after_idx = abs + prefix.len();
            if after_idx < bytes.len() {
                let next = bytes[after_idx];
                if next == b'>' || next == b'~' || next.is_ascii_whitespace() {
                    return true;
                }
            }
            pos = after_idx;
        }
        false
    } else {
        lower.contains("<｜begin▁of▁thinking｜>")
            || lower.contains("<|begin_of_thinking|>")
            || lower.contains("<|begin_of_thought|>")
    }
}

/// Extract thinking blocks (`<think>`, `<thinking>`, `<thought>`, `<reasoning>`,
/// `<scratchpad>`, `<recorder_thinking>`, `<antml:thinking>`, `<seed:think>`,
/// `<think_nya~?>`, `<report_nya~?>`, `<cot>`, `<*_cot>`), paired native reasoning
/// delimiters (`<｜begin▁of▁thinking｜>...<｜end▁of▁thinking｜>`,
/// `<|begin_of_thought|>...<|end_of_thought|>`, `<|begin_of_thinking|>...<|end_of_thinking|>`),
/// guarded orphan-leading end delimiters, and trailing unclosed streaming blocks.
/// Returns `(cleaned_prose, extracted_thinking)` so CoT never pollutes visible prose,
/// TTS speech extraction, or subsequent prompt history.
pub fn extract_thinking_blocks(raw: &str) -> (String, Option<String>) {
    let (cleaned, combined, _) = extract_thinking_blocks_with_meta(raw, false);
    (cleaned, combined)
}

pub(crate) fn extract_thinking_blocks_with_meta(
    raw: &str,
    streaming: bool,
) -> (String, Option<String>, bool) {
    use std::sync::LazyLock;

    static PAIRED_NATIVE_REASONING_RES: LazyLock<[regex::Regex; 3]> = LazyLock::new(|| {
        [
            regex::Regex::new(
                r"(?is)<｜begin▁of▁thinking｜>([\s\S]*?)<｜end▁of▁thinking｜>(?:\s*<!--\s*</(?:think|cot)>\s*-->)?",
            )
            .expect("valid deepseek thinking pair re"),
            regex::Regex::new(
                r"(?is)<\|begin_of_thought\|>([\s\S]*?)<\|end_of_thought\|>(?:\s*<!--\s*</(?:think|cot)>\s*-->)?",
            )
            .expect("valid thought pair re"),
            regex::Regex::new(
                r"(?is)<\|begin_of_thinking\|>([\s\S]*?)<\|end_of_thinking\|>(?:\s*<!--\s*</(?:think|cot)>\s*-->)?",
            )
            .expect("valid ascii thinking pair re"),
        ]
    });
    static CLOSED_THINK_RES: LazyLock<[regex::Regex; 10]> = LazyLock::new(|| {
        [
            regex::Regex::new(
                r"(?is)<think\b[^>]*>([\s\S]*?)</think\s*>(?:\s*<!--\s*</(?:think|cot)>\s*-->)?",
            )
            .expect("valid think re"),
            regex::Regex::new(
                r"(?is)<thinking\b[^>]*>([\s\S]*?)</thinking\s*>(?:\s*<!--\s*</(?:think|cot)>\s*-->)?",
            )
            .expect("valid thinking re"),
            regex::Regex::new(
                r"(?is)<thought\b[^>]*>([\s\S]*?)</thought\s*>(?:\s*<!--\s*</(?:think|cot)>\s*-->)?",
            )
            .expect("valid thought re"),
            regex::Regex::new(
                r"(?is)<think_nya~?(?:\s[^>]*)?>([\s\S]*?)</think_nya~?\s*>(?:\s*<!--\s*</(?:think|cot)>\s*-->)?",
            )
            .expect("valid think_nya re"),
            regex::Regex::new(
                r"(?is)<report_nya~?(?:\s[^>]*)?>([\s\S]*?)</report_nya~?\s*>(?:\s*<!--\s*</(?:think|cot)>\s*-->)?",
            )
            .expect("valid report_nya re"),
            regex::Regex::new(
                r"(?is)<recorder_thinking\b[^>]*>([\s\S]*?)</recorder_thinking\s*>(?:\s*<!--\s*</(?:think|cot)>\s*-->)?",
            )
            .expect("valid recorder_thinking re"),
            regex::Regex::new(
                r"(?is)<antml:thinking(?:\s[^>]*)?>([\s\S]*?)</antml:thinking\s*>(?:\s*<!--\s*</(?:think|cot)>\s*-->)?",
            )
            .expect("valid antml:thinking re"),
            regex::Regex::new(
                r"(?is)<seed:think(?:\s[^>]*)?>([\s\S]*?)</seed:think\s*>(?:\s*<!--\s*</(?:think|cot)>\s*-->)?",
            )
            .expect("valid seed:think re"),
            regex::Regex::new(
                r"(?is)<reasoning\b[^>]*>([\s\S]*?)</reasoning\s*>(?:\s*<!--\s*</(?:think|cot)>\s*-->)?",
            )
            .expect("valid reasoning re"),
            regex::Regex::new(
                r"(?is)<scratchpad\b[^>]*>([\s\S]*?)</scratchpad\s*>(?:\s*<!--\s*</(?:think|cot)>\s*-->)?",
            )
            .expect("valid scratchpad re"),
        ]
    });
    static ORPHAN_END_DELIM_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)(?:</(think_nya~?|report_nya~?|recorder_thinking|antml:thinking|seed:think|thinking|thought|think|reasoning|scratchpad|cot)\s*>|<[｜|]end[▁_]of[▁_](?:thinking|thought)[｜|]>)(?:\s*<!--\s*</(?:think|cot)>\s*-->)?",
        )
        .expect("valid orphan end delim re")
    });
    static OPEN_THINK_RES: LazyLock<[regex::Regex; 14]> = LazyLock::new(|| {
        [
            regex::Regex::new(r"(?is)<｜begin▁of▁thinking｜>([\s\S]*)$")
                .expect("valid open deepseek thinking re"),
            regex::Regex::new(r"(?is)<\|begin_of_thought\|>([\s\S]*)$")
                .expect("valid open thought delim re"),
            regex::Regex::new(r"(?is)<\|begin_of_thinking\|>([\s\S]*)$")
                .expect("valid open ascii thinking delim re"),
            regex::Regex::new(r"(?is)<think\b[^>]*>([\s\S]*)$").expect("valid open think re"),
            regex::Regex::new(r"(?is)<thinking\b[^>]*>([\s\S]*)$")
                .expect("valid open thinking re"),
            regex::Regex::new(r"(?is)<thought\b[^>]*>([\s\S]*)$").expect("valid open thought re"),
            regex::Regex::new(r"(?is)<think_nya~?(?:\s[^>]*)?>([\s\S]*)$")
                .expect("valid open think_nya re"),
            regex::Regex::new(r"(?is)<report_nya~?(?:\s[^>]*)?>([\s\S]*)$")
                .expect("valid open report_nya re"),
            regex::Regex::new(r"(?is)<recorder_thinking\b[^>]*>([\s\S]*)$")
                .expect("valid open recorder_thinking re"),
            regex::Regex::new(r"(?is)<antml:thinking(?:\s[^>]*)?>([\s\S]*)$")
                .expect("valid open antml:thinking re"),
            regex::Regex::new(r"(?is)<seed:think(?:\s[^>]*)?>([\s\S]*)$")
                .expect("valid open seed:think re"),
            regex::Regex::new(r"(?is)<reasoning\b[^>]*>([\s\S]*)$")
                .expect("valid open reasoning re"),
            regex::Regex::new(r"(?is)<scratchpad\b[^>]*>([\s\S]*)$")
                .expect("valid open scratchpad re"),
            regex::Regex::new(r"(?is)<(?:cot|[a-z0-9_-]*_cot)(?:\s[^>]*)?>([\s\S]*)$")
                .expect("valid open cot re"),
        ]
    });
    static PARTIAL_COT_TAIL_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)^</?(?:cot|[a-z0-9_-]*_cot)(?:\s[^>]*)?$")
            .expect("valid partial cot tail re")
    });

    if !raw.contains('<') {
        return (raw.trim_start().to_string(), None, false);
    }

    let mut text = recover_escaped_body_from_thinking_wrapper_with_mode(raw, streaming)
        .unwrap_or_else(|| raw.to_string());
    let mut chunks: Vec<String> = Vec::new();
    let mut had_orphan = false;

    // 1a. Extract paired native reasoning delimiters (`<｜begin▁of▁thinking｜>...<｜end▁of▁thinking｜>`, etc.).
    for re in PAIRED_NATIVE_REASONING_RES.iter() {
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

    // 1b. Extract complete closed thinking & custom CoT blocks (case-insensitive).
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

    // 2. Guarded orphan-leading end delimiter split on the LAST valid reasoning end delimiter
    //    (requires non-empty tail after delimiter, `!looks_like_html_ui(before)`, not backticked,
    //    and no matching opening tag before it).
    let orphan_split = ORPHAN_END_DELIM_RE
        .captures_iter(&text)
        .filter_map(|caps| {
            let whole = caps.get(0)?;
            if is_inside_inline_backticks(&text, whole.start(), whole.end()) {
                return None;
            }
            let before = &text[..whole.start()];
            let after = &text[whole.end()..];
            if !has_visible_content_after_orphan_delim(after) || looks_like_html_ui(before) {
                return None;
            }
            let xml_tag = caps.get(1).map(|m| m.as_str());
            if has_matching_open_tag_in_before(before, xml_tag) {
                return None;
            }
            Some((whole.start(), whole.end()))
        })
        .last();
    if let Some((split_start, split_end)) = orphan_split {
        let lead_thinking = text[..split_start].trim();
        if !lead_thinking.is_empty() {
            chunks.push(lead_thinking.to_string());
        }
        text = text[split_end..].to_string();
        had_orphan = true;
    }

    // 3. Extract trailing unclosed thinking / native reasoning / <cot> / <*_cot> block (streaming or truncated).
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

    // 4. Trim partial unclosed opening/closing tag prefix at the end of stream buffer (tail-only scan).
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
        "<recorder_thinking",
        "</recorder_thinking",
        "<antml:thinking",
        "</antml:thinking",
        "<seed:think",
        "</seed:think",
        "<reasoning",
        "</reasoning",
        "<scratchpad",
        "</scratchpad",
        "<｜begin",
        "<｜end",
        "<|begin_of_",
        "<|end_of_",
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
    (cleaned, combined, had_orphan)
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

/// Stateful incremental stream preview extractor (`O(N)` over long 15k+ character replies).
/// Delegates to `output_sanitizer::StreamSanitizer` so `<think>` boundaries are locked once
/// closed and partial protocol tags (`<｜DSML`, `<tool_ca`, `<antml:`, `<|im_`, `<UpdateVar`,
/// `<think`) never flash into the UI during streaming.
#[derive(Debug, Default)]
pub struct StreamPreviewState {
    sanitizer: crate::service::performance::output_sanitizer::StreamSanitizer,
}

impl StreamPreviewState {
    pub fn extract(&mut self, raw: &str, include_preview: bool) -> (String, Option<String>) {
        self.sanitizer.extract(raw, include_preview)
    }
}

/// Single-pass extraction of both stream display preview and inline `<think>` blocks
/// so DirectNarrative streaming avoids running `extract_thinking_blocks` twice per tick.
pub fn extract_stream_preview_and_thinking(
    raw: &str,
    include_preview: bool,
) -> (String, Option<String>) {
    let res = crate::service::performance::output_sanitizer::sanitize_output(
        raw,
        crate::service::performance::output_sanitizer::SanitizeProfile::MainTurnStream,
    );
    let preview = if include_preview {
        res.clean_text
    } else {
        String::new()
    };
    (preview, res.thinking)
}

/// Strip `<think>` blocks, model protocol/tool-call wrappers, and incomplete or complete trailing
/// `<stage .../>` / `<sparks>...</sparks>` tags while streaming DirectNarrative prose so readers
/// never see CoT or control markup flicker.
pub fn strip_direct_narrative_tags_for_stream(raw: &str) -> String {
    crate::service::performance::output_sanitizer::sanitize_output(
        raw,
        crate::service::performance::output_sanitizer::SanitizeProfile::MainTurnStream,
    )
    .clean_text
}

/// Parse a completed DirectNarrative response into a single rich `StageBeat` + `sparks`.
///
/// Single Display-Regex Ownership: Rust owns semantic/protocol sanitization and state extraction
/// ONLY (`output_sanitizer`, `<stage>`, `<sparks>`, `<options>`). `beats[].display_text` stays
/// canonical clean plain prose (zero commit-time `markdownOnly` display-regex mutation), while
/// immutable `raw_output` feeds the frontend's unified JS display-regex engine.
pub fn parse_direct_narrative_output(
    raw: &str,
    default_speaker: &str,
    voice_lang: &str,
    _regex_scripts: &[RegexScript],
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
    static PARSE_OPTIONS_OPEN_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)<(option_list|options_list|action_options|action_list|choice_list|options|choices|suggestions|sparks|ta_choices|tw_choices)\b[^>]*>",
        )
        .expect("valid parse options open re")
    });
    static PARSE_OPTION_ITEM_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?is)<(?:option|choice|item|ta_plot|ta_bond|ta_fun|ta_explore|tw_plot|tw_bond|tw_fun|tw_explore)\b[^>]*>([\s\S]*?)</(?:option|choice|item|ta_plot|ta_bond|ta_fun|ta_explore|tw_plot|tw_bond|tw_fun|tw_explore)>",
        )
        .expect("valid parse option item re")
    });
    static STRIP_HTML_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)<[^>]+>").expect("valid strip html re")
    });
    static NUMBERED_OR_BULLET_LINE_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"^(?:[-*•▪▸►]|(?:\d{1,2}|[A-Da-d])(?:\u{fe0f}?\u{20e3}|[.、\)）:：])|[①②③④⑤⑥⑦⑧]|[\[\(【（](?:\d{1,2}|[A-Da-d])[\]\)】）])\s*",
        )
        .expect("valid list prefix re")
    });

    // Extract thinking first (including any escaped story body recovered from inside `<think_nya>`)
    // so `<stage>`, `<sparks>`, `<options>` and prose are always parsed from the real body,
    // never from planning examples inside thinking blocks.
    let sanitized_commit = crate::service::performance::output_sanitizer::sanitize_output(
        raw,
        crate::service::performance::output_sanitizer::SanitizeProfile::MainTurnCommit,
    );
    let body_without_thinking = sanitized_commit.clean_text;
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
        if let Some(open_caps) = PARSE_OPTIONS_OPEN_RE.captures(parse_src) {
            if let (Some(whole), Some(tag_m)) = (open_caps.get(0), open_caps.get(1)) {
                let tag_name = tag_m.as_str();
                let body_start = whole.end();
                let close_needle = format!("</{tag_name}");
                let rest_lower = parse_src[body_start..].to_ascii_lowercase();
                if let Some(rel_close) = rest_lower.find(&close_needle.to_ascii_lowercase()) {
                    let inner = &parse_src[body_start..body_start + rel_close];
                    let tagged: Vec<String> = PARSE_OPTION_ITEM_RE
                        .captures_iter(inner)
                        .filter_map(|c| {
                            c.get(1).map(|m| {
                                STRIP_HTML_RE.replace_all(m.as_str(), "").trim().to_string()
                            })
                        })
                        .filter(|s| !s.is_empty())
                        .take(4)
                        .collect();
                    if !tagged.is_empty() {
                        sparks = tagged;
                    } else {
                        let raw_lines: Vec<String> = inner
                            .lines()
                            .map(|line| STRIP_HTML_RE.replace_all(line, "").trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect();
                        let prefixed_lines: Vec<String> = raw_lines
                            .iter()
                            .filter(|line| NUMBERED_OR_BULLET_LINE_RE.is_match(line))
                            .map(|line| {
                                NUMBERED_OR_BULLET_LINE_RE
                                    .replace(line, "")
                                    .trim()
                                    .to_string()
                            })
                            .filter(|s| !s.is_empty())
                            .take(4)
                            .collect();
                        if prefixed_lines.len() >= 2 {
                            // Header-aware: when >=2 numbered/bulleted items exist, ignore any
                            // leading unnumbered title line (e.g. "可选行动：") so Choice #1 is real.
                            sparks = prefixed_lines;
                        } else {
                            sparks = raw_lines
                                .into_iter()
                                .map(|line| {
                                    NUMBERED_OR_BULLET_LINE_RE
                                        .replace(&line, "")
                                        .trim()
                                        .to_string()
                                })
                                .filter(|s| !s.is_empty())
                                .take(4)
                                .collect();
                        }
                    }
                }
            }
        }
    }

    let cleaned_prose = strip_direct_narrative_tags_for_stream(&body_without_thinking);
    let display_text = if cleaned_prose.trim().is_empty() {
        "……".to_string()
    } else {
        cleaned_prose.trim().to_string()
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

    (vec![beat], sparks, Vec::new(), Vec::new())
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

/// Extract a compact in-story temporal label (e.g. `"第2天 下午"` or `"5月12日 傍晚"`)
/// from a turn's MVU `stat_data` JSON, supporting both Chinese and English world/time schemas.
pub fn extract_story_time_label_from_stat_data(stat_data: &Value) -> Option<String> {
    fn value_scalar_str(v: &Value) -> Option<String> {
        match v {
            Value::String(s) => {
                let t = s.trim();
                (!t.is_empty()).then(|| t.to_string())
            }
            Value::Number(n) => Some(n.to_string()),
            Value::Array(arr) => arr.first().and_then(value_scalar_str),
            _ => None,
        }
    }

    fn extract_from_map(map: &serde_json::Map<String, Value>) -> Option<String> {
        let day_raw = ["天数", "当前天数", "day", "Day", "days"]
            .iter()
            .find_map(|k| map.get(*k).and_then(value_scalar_str));
        let date_raw = ["日期", "当前日期", "date", "Date"]
            .iter()
            .find_map(|k| map.get(*k).and_then(value_scalar_str));
        let period_raw = ["时段", "时间段", "时间", "时刻", "period", "time_of_day", "timeOfDay", "time", "Time"]
            .iter()
            .find_map(|k| map.get(*k).and_then(value_scalar_str));

        let mut parts: Vec<String> = Vec::new();
        if let Some(d) = day_raw {
            if d.chars().all(|c| c.is_ascii_digit()) {
                parts.push(format!("第{d}天"));
            } else {
                parts.push(d);
            }
        }
        if let Some(date) = date_raw {
            if !parts.iter().any(|p| p == &date || p.contains(&date)) {
                parts.push(date);
            }
        }
        if let Some(period) = period_raw {
            if !parts.iter().any(|p| p == &period || p.contains(&period)) {
                parts.push(period);
            }
        }
        if parts.is_empty() {
            None
        } else {
            let joined = parts.join(" ");
            let capped: String = joined.chars().take(48).collect();
            Some(capped)
        }
    }

    let obj = stat_data.as_object()?;
    for container_key in ["世界", "world", "World", "时间", "time", "Time", "日期", "场景", "scene", "系统", "system", "状态", "status"] {
        if let Some(sub) = obj.get(container_key).and_then(Value::as_object) {
            if let Some(label) = extract_from_map(sub) {
                return Some(label);
            }
        }
    }
    extract_from_map(obj)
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
            ..Default::default()
        }
    }

    #[test]
    fn parses_option_list_variants_and_skips_unnumbered_header_line() {
        let raw = concat!(
            "雨声渐渐小了。\n\n",
            "<Option_List>\n",
            "接下来你会怎么做？\n",
            "1. 推开旧书店的木门\n",
            "2. 在屋檐下再等片刻\n",
            "3. 转身回到石桥旁\n",
            "</Option_List>"
        );
        let (_beats, sparks, _, _) =
            parse_direct_narrative_output(raw, "伊蕾娜", "zh", &[]);
        assert_eq!(
            sparks,
            vec![
                "推开旧书店的木门".to_string(),
                "在屋檐下再等片刻".to_string(),
                "转身回到石桥旁".to_string(),
            ]
        );

        let ta_raw = "<ta_choices><ta_plot>调查阁楼</ta_plot><ta_bond>轻声安慰她</ta_bond></ta_choices>";
        let (_b2, s2, _, _) = parse_direct_narrative_output(ta_raw, "伊蕾娜", "zh", &[]);
        assert_eq!(s2, vec!["调查阁楼".to_string(), "轻声安慰她".to_string()]);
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
                attachments: Vec::new(),
            },
            HistoryTurnPair {
                node_id: None,
                user_text: Some("学姐找我有什么事？".into()),
                assistant_text: "只是想请你喝杯红茶。".into(),
                attachments: Vec::new(),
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
                outlet_name: None,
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
            card_vars: None,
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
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
    fn extract_story_time_label_and_rag_temporal_anchor_distinguish_yesterday_from_today() {
        let stat_day2 = json!({
            "世界": { "天数": 2, "日期": "", "时段": "下午", "地点": "客厅" }
        });
        let stat_day3 = json!({
            "世界": { "天数": 3, "日期": "", "时段": "晚上", "地点": "客厅" }
        });
        assert_eq!(
            extract_story_time_label_from_stat_data(&stat_day2).as_deref(),
            Some("第2天 下午")
        );
        assert_eq!(
            extract_story_time_label_from_stat_data(&stat_day3).as_deref(),
            Some("第3天 晚上")
        );

        let mut preset = default_direct_narrative_preset();
        preset.role_merge = RoleMergeStrategy::Native;
        let card = sample_card();
        let history = vec![HistoryTurnPair {
            node_id: Some("n85".into()),
            user_text: Some("你记得昨天下午在客厅发生的事吗？".into()),
            attachments: Vec::new(),
            assistant_text: "她微微一愣。".into(),
        }];
        let rag_hits = vec![RecalledHistoryExcerpt {
            node_id: "n24".into(),
            chapter_index: 24,
            time_label: Some("第2天 下午".into()),
            excerpt: "两人在茶几前签下了约定。".into(),
            score: 0.91,
            matched_by_semantic: true,
        }];
        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "玩家",
            session_id: "s_time",
            turn_index: 85,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "继续说",
            last_char_message: "她微微一愣。",
            stat_data: Some(&stat_day3),
            generation_type: "normal",
            model_name: "",
        };
        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history,
                current_user_text: "继续说",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "# 当前舞台状态\n- currentStoryTime: 第3天 晚上",
                voice_lang: "zh",
                regex_scripts: &[],
                user_persona_name: "玩家",
                user_persona_description: "",
                story_summary: "",
                author_note: "",
                author_note_depth: 4,
                author_note_role: PromptRole::System,
                prune_old_status_blocks: false,
                keep_recent_status_turns: 2,
                hidden_archived_turns: 0,
                stat_data: Some(&stat_day3),
                all_lorebook_entries: &[],
                all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &rag_hits,
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );
        let rag_msg = assembled
            .messages
            .iter()
            .filter_map(|m| m.get("content").and_then(Value::as_str))
            .find(|c| c.contains("远古剧情精准召回"))
            .expect("RAG message must exist");
        assert!(rag_msg.contains("当前时间基准：第3天 晚上"));
        assert!(rag_msg.contains("[第 24 幕 · 第2天 下午 · 往日原文摘录]"));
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
                attachments: Vec::new(),
            },
            HistoryTurnPair {
                node_id: None,
                user_text: Some("第二轮输入".into()),
                assistant_text: "第二轮回复".into(),
                attachments: Vec::new(),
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
            card_vars: None,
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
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
    fn prunes_old_status_blocks_with_stride_locked_prefix_preservation() {
        let mut preset = default_direct_narrative_preset();
        preset.role_merge = RoleMergeStrategy::Native;
        let card = sample_card();
        let make_history = |count: usize| -> Vec<HistoryTurnPair> {
            (0..count)
                .map(|idx| HistoryTurnPair {
                    node_id: Some(format!("n_{idx}")),
                    user_text: Some(format!("第 {} 句", idx + 1)),
                    assistant_text: format!(
                        "第 {} 段正文。\n[STATUS]\n好感: {}\n[/STATUS]",
                        idx + 1,
                        (idx + 1) * 10
                    ),
                    attachments: Vec::new(),
                })
                .collect()
        };
        let run = |history: &[HistoryTurnPair], keep_recent: usize, hidden_archived: usize| {
            let ctx = CbsContext {
                char_name: &card.name,
                user_name: "旅人",
                session_id: "sess_prune",
                turn_index: history.len(),
            };
            let mut local = BTreeMap::new();
            let mut global = BTreeMap::new();
            let mut state = CbsRuntimeState {
                local_vars: &mut local,
                card_vars: None,
                global_vars: &mut global,
                last_user_message: "",
                last_char_message: "",
                stat_data: None,
                generation_type: "normal",
                model_name: "",
            };
            assemble_theater_prompt(
                PromptAssemblyInput {
                    preset: &preset,
                    card: &card,
                    history,
                    current_user_text: "下一句",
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
                    keep_recent_status_turns: keep_recent,
                    hidden_archived_turns: hidden_archived,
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
                    current_user_attachments: &[],
                    extra_d0_injections: &[],
                    guest_character_bios: &[],
                },
                &ctx,
                &mut state,
            )
        };

        // 1) With stride=4 and keep=2: at 6 turns, strip_count = ((6 - 2) / 4) * 4 = 4.
        let h6 = make_history(6);
        let a6 = run(&h6, 2, 4);
        let asst6: Vec<&str> = a6
            .trace
            .messages
            .iter()
            .filter(|m| m.role == "assistant")
            .map(|m| m.content.as_str())
            .collect();
        assert_eq!(asst6.len(), 6);
        for (i, txt) in asst6.iter().take(4).enumerate() {
            assert!(
                txt.contains(&format!("第 {} 段正文", i + 1)) && !txt.contains("好感:"),
                "turn {i} should have status pruned"
            );
        }
        assert!(asst6[4].contains("好感: 50"));
        assert!(asst6[5].contains("好感: 60"));
        assert!(a6
            .trace
            .applied_regex_names
            .iter()
            .any(|n| n.contains("旧状态块减脂 (4 轮)")));
        assert!(a6
            .trace
            .applied_regex_names
            .iter()
            .any(|n| n.contains("卷宗归档隐藏 (4 幕)")));

        // 2) Prefix KV-Cache lock across stride-1 consecutive turns (7, 8, 9):
        //    strip_count stays 4, so every message up through turn 6 is 100% byte-identical!
        let last_h6_pos = a6
            .trace
            .messages
            .iter()
            .position(|m| m.content.contains("第 6 段正文"))
            .expect("turn 6 assistant present");
        for len in [7usize, 8, 9] {
            let h = make_history(len);
            let assembled = run(&h, 2, 0);
            assert_eq!(
                a6.messages[..=last_h6_pos],
                assembled.messages[..=last_h6_pos],
                "turn 0..6 prompt prefix must stay 100% byte-identical at {len} turns (stride=4 lock)"
            );
        }

        // 3) At 10 turns, strip_count advances to ((10 - 2) / 4) * 4 = 8 (batch prune).
        let h10 = make_history(10);
        let a10 = run(&h10, 2, 0);
        assert!(a10
            .trace
            .applied_regex_names
            .iter()
            .any(|n| n.contains("旧状态块减脂 (8 轮)")));

        // 4) keep_recent_status_turns == 0 strips ALL historical turns immediately.
        let h3 = make_history(3);
        let a3_zero = run(&h3, 0, 0);
        let asst3: Vec<&str> = a3_zero
            .trace
            .messages
            .iter()
            .filter(|m| m.role == "assistant")
            .map(|m| m.content.as_str())
            .collect();
        assert_eq!(asst3.len(), 3);
        assert!(asst3.iter().all(|c| !c.contains("好感:")));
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
                forbid_overrides: false,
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
                forbid_overrides: false,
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
                forbid_overrides: false,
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
                forbid_overrides: false,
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
                forbid_overrides: false,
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
                forbid_overrides: false,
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
            attachments: Vec::new(),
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
            card_vars: None,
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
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
        // 4_500 chars -> 1_500 token budget (test char-fallback path explicitly)
        preset.sampling.context_budget_chars = 4_500;
        preset.sampling.context_budget_tokens = None;
        let card = sample_card();
        let long_turn = "The lantern glows softly along the harbor quay while distant bells ring across the misty water. ".repeat(18);
        let history: Vec<HistoryTurnPair> = (0..6)
            .map(|i| HistoryTurnPair {
                node_id: Some(format!("node_{i}")),
                user_text: Some(format!("Turn {i} user action.")),
                assistant_text: long_turn.clone(),
                attachments: Vec::new(),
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
            card_vars: None,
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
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
                forbid_overrides: false,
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
                forbid_overrides: false,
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
                forbid_overrides: false,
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
            card_vars: None,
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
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
                attachments: Vec::new(),
            },
            HistoryTurnPair {
                node_id: None,
                user_text: Some("第二幕走上楼梯".into()),
                assistant_text: "二楼走廊铺着暗红地毯。".into(),
                attachments: Vec::new(),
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
            card_vars: None,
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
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
            attachments: Vec::new(),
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
                    outlet_name: None,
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
                    outlet_name: None,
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
            card_vars: None,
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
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
        // 6_000 chars -> 2_000 token total context budget (test char-fallback path explicitly)
        preset.sampling.context_budget_chars = 6_000;
        preset.sampling.context_budget_tokens = None;
        let card = sample_card();
        let make_turn = |i: usize| HistoryTurnPair {
            node_id: Some(format!("node_{i}")),
            user_text: Some(format!("Turn {i}: explore the western corridor.")),
            assistant_text: format!(
                "Turn {i} narrative: {}",
                "The rain patters against the arched library windows while candle flames flicker steadily. "
                    .repeat(8)
            ),
            attachments: Vec::new(),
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
            card_vars: None,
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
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
                forbid_overrides: false,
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
                forbid_overrides: false,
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
                forbid_overrides: false,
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
                forbid_overrides: false,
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
                    outlet_name: None,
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
                    outlet_name: None,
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
                attachments: Vec::new(),
            },
            HistoryTurnPair {
                node_id: Some("n1".into()),
                user_text: Some("第二问".into()),
                assistant_text: "最新回复<plan>最新思考</plan><mini_sum>最新总结</mini_sum>".into(),
                attachments: Vec::new(),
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
            card_vars: None,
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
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
                attachments: Vec::new(),
            },
            HistoryTurnPair {
                node_id: Some("n2".into()),
                user_text: Some("第二幕走向露台".into()),
                assistant_text: "夜风掠过栏杆。".into(),
                attachments: Vec::new(),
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
            card_vars: None,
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
            time_label: Some("第1天 傍晚".into()),
            excerpt: "远古记忆A：港口初遇。".into(),
            score: 0.9,
            matched_by_semantic: true,
        }];
        let rag_b = vec![RecalledHistoryExcerpt {
            node_id: "old_2".into(),
            chapter_index: 2,
            time_label: Some("第2天 凌晨".into()),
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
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
                attachments: Vec::new(),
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
            card_vars: None,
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
        preset_small.sampling.context_budget_tokens = None;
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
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

    #[test]
    fn cbs_expands_before_ejs_in_same_block_and_skips_prompt_only_double_run_and_honors_forced_post_processing() {
        let mut preset = default_direct_narrative_preset();
        preset.builtin = false;
        preset.role_merge = RoleMergeStrategy::Native;
        preset.spreset_enabled = true;
        preset.spreset = Some(crate::domain::stage::TheaterSPresetConfig {
            forced_post_processing: crate::domain::stage::SPresetForcedPostProcessing {
                enabled: true,
                mode: "single".into(),
            },
            ..Default::default()
        });
        preset.prompts = vec![
            crate::domain::stage::PromptBlock {
                id: "blk_cbs_ejs".into(),
                name: "CBS+EJS".into(),
                identifier: "main".into(),
                role: PromptRole::System,
                // 1) CBS `{{setvar}}` sets `flag` before `<% getvar('flag') %>` reads it
                // 2) Untaken `{{#if false}}` prunes `<% setvar('dead_var', 'bad') %>` before EJS runs
                content: "{{setvar::flag::yes}}<% if (getvar('flag') === 'yes') { %>EJS_SAW_CBS<% } %>{{#if false}}<% setvar('dead_var', 'bad') %>DEAD{{/if}}".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 10,
                forbid_overrides: false,
            },
            crate::domain::stage::PromptBlock {
                id: "blk_hist".into(),
                name: "History".into(),
                identifier: "chatHistory".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 20,
                forbid_overrides: false,
            },
        ];

        let card = sample_card();
        let history = vec![HistoryTurnPair {
            node_id: Some("n1".into()),
            user_text: Some("PING".into()),
            assistant_text: "PING".into(),
            attachments: Vec::new(),
        }];
        let dual_rx = RegexScript {
            id: "rx_dual".into(),
            name: "Dual PromptOnly".into(),
            enabled: true,
            find_regex: "/PING/g".into(),
            replace_string: "PING!".into(),
            placement: vec![
                RegexPlacement::UserInput,
                RegexPlacement::AiOutput,
                RegexPlacement::PromptOnly,
            ],
            markdown_only: false,
            prompt_only: true,
            run_on_edit: false,
            min_depth: None,
            max_depth: None,
            trim_strings: Vec::new(),
            substitute_regex: 0,
        };

        let ctx = CbsContext {
            char_name: "Elaina",
            user_name: "Traveler",
            session_id: "s_p1",
            turn_index: 1,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "PING",
            last_char_message: "PING",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history,
                current_user_text: "PING",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "en",
                regex_scripts: &[dual_rx],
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );

        // 1. CBS ran before EJS & pruned dead branch
        let sys_content = assembled.messages[0]["content"].as_str().unwrap();
        assert!(sys_content.contains("EJS_SAW_CBS"), "got: {sys_content}");
        assert!(!sys_content.contains("DEAD"));
        assert!(!local.contains_key("dead_var"));

        // 2. SPreset ForcedPostProcessing mode="single" folded history + current user into 1 user message
        assert_eq!(assembled.messages.len(), 2);
        assert_eq!(assembled.messages[0]["role"], "system");
        assert_eq!(assembled.messages[1]["role"], "user");

        // 3. Dual `[UserInput, AiOutput, PromptOnly]` regex ran ONCE (PING -> PING!, NOT PING!!)
        let user_content = assembled.messages[1]["content"].as_str().unwrap();
        assert!(user_content.contains("PING!"));
        assert!(
            !user_content.contains("PING!!"),
            "PromptOnly must not double-execute scripts already run as UserInput/AiOutput: {user_content}"
        );
    }

    #[test]
    fn honors_native_context_budget_tokens_and_injects_typography_guide_for_external_presets() {
        let mut preset = default_direct_narrative_preset();
        preset.builtin = false;
        preset.role_merge = RoleMergeStrategy::Native;
        preset.prompts.retain(|p| p.identifier != "typography_guide");
        // Set conflicting char vs native token budgets: native `context_budget_tokens` must win.
        preset.sampling.context_budget_chars = 12_000; // would be 4_000 tokens
        preset.sampling.context_budget_tokens = Some(16_384);

        let card = sample_card();
        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_native_tok",
            turn_index: 1,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "出发",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &[],
                current_user_text: "出发",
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
                sink_green_light_to_tail: true,
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );

        assert_eq!(assembled.trace.context_budget_tokens, 16_384);
        assert!(
            assembled
                .trace
                .messages
                .iter()
                .any(|m| m.source.contains("墨韵标点排版约定")),
            "external preset must receive optional typography guide when inject_typography_guide=true"
        );
    }

    #[test]
    fn multimodal_attachments_materialize_after_prompt_only_regex_and_survive_role_merge() {
        let img_hist = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=".to_string();
        let img_curr = "data:image/jpeg;base64,/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/wAALCAABAAEBAREA/8QAFAABAAAAAAAAAAAAAAAAAAAACf/EABQQAQAAAAAAAAAAAAAAAAAAAAD/2gAIAQEAAD8AVN//2Q==".to_string();

        let card = sample_card();
        let history = vec![HistoryTurnPair {
            node_id: Some("n1".into()),
            user_text: Some("上一幕拍的 SECRET_WORD 照片".into()),
            assistant_text: "照片拍得很清楚。".into(),
            attachments: vec![img_hist.clone()],
        }];
        let prompt_only_rx = RegexScript {
            id: "rx_po_img".into(),
            name: "Mask Secret PromptOnly".into(),
            enabled: true,
            find_regex: "/SECRET_WORD/g".into(),
            replace_string: "REDACTED".into(),
            placement: vec![RegexPlacement::PromptOnly],
            markdown_only: false,
            prompt_only: true,
            run_on_edit: false,
            min_depth: None,
            max_depth: None,
            trim_strings: Vec::new(),
            substitute_regex: 0,
        };

        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_mm",
            turn_index: 2,
        };

        for strategy in [
            RoleMergeStrategy::Native,
            RoleMergeStrategy::MergeConsecutive,
            RoleMergeStrategy::StrictAlternating,
            RoleMergeStrategy::SingleUser,
        ] {
            let mut preset = default_direct_narrative_preset();
            preset.role_merge = strategy;
            let mut local = BTreeMap::new();
            let mut global = BTreeMap::new();
            let mut state = CbsRuntimeState {
                local_vars: &mut local,
                card_vars: None,
                global_vars: &mut global,
                last_user_message: "看看这张 SECRET_WORD 新图",
                last_char_message: "照片拍得很清楚。",
                stat_data: None,
                generation_type: "normal",
                model_name: "",
            };
            let curr_imgs = vec![img_curr.clone()];
            let assembled = assemble_theater_prompt(
                PromptAssemblyInput {
                    preset: &preset,
                    card: &card,
                    history: &history,
                    current_user_text: "看看这张 SECRET_WORD 新图",
                    lore_hits: &[],
                    companion_facts: &[],
                    stage_state_note: "",
                    voice_lang: "zh",
                    regex_scripts: &[prompt_only_rx.clone()],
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
                    current_user_attachments: &curr_imgs,
                    extra_d0_injections: &[],
                    guest_character_bios: &[],
                },
                &ctx,
                &mut state,
            );

            // Collect all image_url URLs and all text parts across messages.
            let mut found_urls: Vec<String> = Vec::new();
            let mut all_text = String::new();
            for msg in &assembled.messages {
                if let Some(arr) = msg["content"].as_array() {
                    assert_eq!(msg["role"].as_str(), Some("user"));
                    for part in arr {
                        match part["type"].as_str() {
                            Some("text") => {
                                all_text.push_str(part["text"].as_str().unwrap_or(""));
                                all_text.push('\n');
                            }
                            Some("image_url") => {
                                found_urls.push(
                                    part["image_url"]["url"]
                                        .as_str()
                                        .unwrap_or("")
                                        .to_string(),
                                );
                            }
                            other => panic!("unexpected multimodal content part: {other:?}"),
                        }
                    }
                } else if let Some(s) = msg["content"].as_str() {
                    all_text.push_str(s);
                    all_text.push('\n');
                }
            }

            assert_eq!(
                found_urls,
                vec![img_hist.clone(), img_curr.clone()],
                "strategy {strategy:?} must carry both history & current attachments intact"
            );
            assert!(
                all_text.contains("REDACTED") && !all_text.contains("SECRET_WORD"),
                "PromptOnly regex must run on plain text before multimodal materialization for {strategy:?}"
            );
            if strategy == RoleMergeStrategy::SingleUser {
                assert_eq!(
                    assembled
                        .messages
                        .iter()
                        .filter(|m| m["role"] == "user")
                        .count(),
                    1
                );
            }
        }
    }

    #[test]
    fn spreset_multimodal_strip_and_reattach_preserves_text_edits_and_images() {
        let img1 = "data:image/png;base64,AAAA";
        let img2 = "data:image/webp;base64,BBBB";
        let source_messages = vec![
            json!({ "role": "system", "content": "System head" }),
            json!({
                "role": "user",
                "content": [
                    { "type": "text", "text": "旧图说明" },
                    { "type": "image_url", "image_url": { "url": img1 } }
                ]
            }),
            json!({ "role": "assistant", "content": "看到了第一张图。" }),
            json!({
                "role": "user",
                "content": [
                    { "type": "text", "text": "新图说明" },
                    { "type": "image_url", "image_url": { "url": img2 } }
                ]
            }),
        ];

        // 1. Strip before SPreset JS preprocessing -> every content becomes plain String
        let mut spreset_messages = source_messages.clone();
        assert!(strip_multimodal_images_for_spreset(&mut spreset_messages));
        for msg in &spreset_messages {
            assert!(
                msg["content"].is_string(),
                "SPreset JS must receive plain String content, got: {msg}"
            );
        }
        assert_eq!(spreset_messages[1]["content"].as_str(), Some("旧图说明"));
        assert_eq!(spreset_messages[3]["content"].as_str(), Some("新图说明"));

        // 2. Simulate SPreset JS inserting a system message and rewriting user text via .replace()
        spreset_messages.insert(0, json!({ "role": "system", "content": "Injected by SPreset" }));
        spreset_messages[4]["content"] = json!("[SPreset包装] 新图说明");

        // 3. Re-attach multimodal blocks right before LLM dispatch
        let attached =
            reattach_multimodal_images_after_spreset(&mut spreset_messages, &source_messages);
        assert_eq!(attached, 2);

        let u1_parts = spreset_messages[2]["content"].as_array().expect("u1 multimodal");
        assert_eq!(u1_parts[0]["text"].as_str(), Some("旧图说明"));
        assert_eq!(u1_parts[1]["image_url"]["url"].as_str(), Some(img1));

        let u2_parts = spreset_messages[4]["content"].as_array().expect("u2 multimodal");
        assert_eq!(u2_parts[0]["text"].as_str(), Some("[SPreset包装] 新图说明"));
        assert_eq!(u2_parts[1]["image_url"]["url"].as_str(), Some(img2));

        // 4. Calling reattach a second time must be idempotent (zero duplicate images)
        assert_eq!(
            reattach_multimodal_images_after_spreset(&mut spreset_messages, &source_messages),
            0
        );

        // 5. If SPreset folded all user turns into 1 user message, both images land on it in order
        let mut folded = vec![
            json!({ "role": "system", "content": "System" }),
            json!({ "role": "user", "content": "Folded conversation" }),
        ];
        assert_eq!(
            reattach_multimodal_images_after_spreset(&mut folded, &source_messages),
            2
        );
        let folded_urls: Vec<&str> = folded[1]["content"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|p| p.pointer("/image_url/url").and_then(Value::as_str))
            .collect();
        assert_eq!(folded_urls, vec![img1, img2]);
    }

    #[test]
    fn injects_guest_character_bios_at_d2_without_mutating_prefix_or_primary_char() {
        let mut preset = default_direct_narrative_preset();
        preset.role_merge = RoleMergeStrategy::Native;
        let card = sample_card();
        let history = vec![
            HistoryTurnPair {
                node_id: Some("n1".into()),
                user_text: Some("第一句".into()),
                assistant_text: "第一幕回复".into(),
                attachments: Vec::new(),
            },
            HistoryTurnPair {
                node_id: Some("n2".into()),
                user_text: Some("第二句".into()),
                assistant_text: "第二幕回复".into(),
                attachments: Vec::new(),
            },
        ];
        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_guest_d2",
            turn_index: 3,
        };
        let run = |guests: &[(String, String)]| {
            let mut local = BTreeMap::new();
            let mut global = BTreeMap::new();
            let mut state = CbsRuntimeState {
                local_vars: &mut local,
                card_vars: None,
                global_vars: &mut global,
                last_user_message: "看向沙耶",
                last_char_message: "第二幕回复",
                stat_data: None,
                generation_type: "normal",
                model_name: "",
            };
            assemble_theater_prompt(
                PromptAssemblyInput {
                    preset: &preset,
                    card: &card,
                    history: &history,
                    current_user_text: "看向沙耶",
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
                    inject_typography_guide: false,
                    history_window_anchor_node_id: None,
                    sink_green_light_to_tail: false,
                    current_user_attachments: &[],
                    extra_d0_injections: &[],
                    guest_character_bios: guests,
                },
                &ctx,
                &mut state,
            )
        };

        let without_guests = run(&[]);
        let guests = vec![(
            "沙耶".to_string(),
            "设定：炭之魔女，与{{char}}重逢在港湾咖啡馆。".to_string(),
        )];
        let with_guests = run(&guests);

        // Leading system prefix must remain byte-identical (KV cache preserved)
        assert_eq!(without_guests.messages[0], with_guests.messages[0]);

        let guest_pos = with_guests
            .trace
            .messages
            .iter()
            .position(|m| m.source.contains("同场客串角色档案"))
            .expect("guest bios injected at @D2");
        let last_ai_pos = with_guests
            .trace
            .messages
            .iter()
            .position(|m| m.content.contains("第二幕回复"))
            .expect("last assistant turn present");
        let cur_user_pos = with_guests
            .trace
            .messages
            .iter()
            .position(|m| m.source == "当前玩家输入")
            .expect("current user present");

        // @D2 sits 2 messages before the end of history+current_user (right before last assistant & current user)
        assert!(guest_pos < last_ai_pos && last_ai_pos < cur_user_pos);
        let guest_content = &with_guests.trace.messages[guest_pos].content;
        assert!(guest_content.contains("# 同场客串角色档案"));
        assert!(guest_content.contains("## 沙耶"));
        assert!(guest_content.contains("与阮轻梦重逢在港湾咖啡馆"));
        assert!(guest_content.contains("主控角色「阮轻梦」"));
    }

    #[test]
    fn injects_extra_d0_roll_results_at_depth_zero_after_current_user() {
        let mut preset = default_direct_narrative_preset();
        preset.role_merge = RoleMergeStrategy::Native;
        preset.prefill_mode = PrefillMode::AssistantMessage;
        preset.assistant_prefill = "（骰子落在木桌上）".into();
        let card = sample_card();
        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_roll_d0",
            turn_index: 1,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "尝试撬开锈蚀铁锁",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };
        let d0_rolls = vec![
            "[掷骰检定 @D0] 1d20+3（开锁） → [17] + 3 = 20（请将本次公开掷骰结果自然纳入本幕剧情判定）".to_string(),
        ];

        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &[],
                current_user_text: "尝试撬开锈蚀铁锁",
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
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
                current_user_attachments: &[],
                extra_d0_injections: &d0_rolls,
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );

        let cur_user_pos = assembled
            .trace
            .messages
            .iter()
            .position(|m| m.source == "当前玩家输入")
            .expect("current user present");
        let roll_pos = assembled
            .trace
            .messages
            .iter()
            .position(|m| m.source.contains("本轮附加事件注入 (@D0"))
            .expect("roll injection at @D0 present");
        let prefill_pos = assembled
            .trace
            .messages
            .iter()
            .position(|m| m.source == "Assistant Prefill")
            .expect("prefill present");

        assert!(
            cur_user_pos < roll_pos && roll_pos < prefill_pos,
            "extra @D0 roll injection must sit after current user ({cur_user_pos}) and before prefill ({prefill_pos}), got {roll_pos}"
        );
        assert!(assembled.trace.messages[roll_pos]
            .content
            .contains("1d20+3（开锁） → [17] + 3 = 20"));
    }

    #[test]
    fn prompt_only_regex_uses_chat_tail_depth_skips_system_depth_and_runs_dual_scripts_on_preset_blocks() {
        use crate::domain::stage::PromptBlock;

        let mut preset = default_direct_narrative_preset();
        preset.builtin = false;
        preset.role_merge = RoleMergeStrategy::Native;
        preset.prefill_mode = PrefillMode::AssistantMessage;
        preset.assistant_prefill = "PREFILL_HEAD".into();
        preset.prompts = vec![
            PromptBlock {
                id: "p_sys".into(),
                name: "Sys".into(),
                identifier: "main".into(),
                role: PromptRole::System,
                content: "SYS_KEEP_OLD_TAG DUAL_TOK".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 1,
                forbid_overrides: false,
            },
            PromptBlock {
                id: "p_preset_u".into(),
                name: "Preset User".into(),
                identifier: "preset_u".into(),
                role: PromptRole::User,
                content: "PRESET_U DUAL_TOK OLD_TAG".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 2,
                forbid_overrides: false,
            },
            PromptBlock {
                id: "p_preset_a".into(),
                name: "Preset Assistant".into(),
                identifier: "preset_a".into(),
                role: PromptRole::Assistant,
                content: "PRESET_A DUAL_TOK OLD_TAG".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 3,
                forbid_overrides: false,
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
                forbid_overrides: false,
            },
            // Several post_history_rel blocks to verify they do NOT skew chat depth!
            PromptBlock {
                id: "p_post_1".into(),
                name: "Post 1".into(),
                identifier: "post_1".into(),
                role: PromptRole::System,
                content: "POST_1 OLD_TAG".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 50,
                forbid_overrides: false,
            },
            PromptBlock {
                id: "p_post_2".into(),
                name: "Post 2".into(),
                identifier: "post_2".into(),
                role: PromptRole::User,
                content: "POST_2 DUAL_TOK OLD_TAG".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 51,
                forbid_overrides: false,
            },
        ];

        let card = sample_card();
        let history = vec![
            HistoryTurnPair {
                node_id: Some("n0".into()),
                user_text: Some("HIST_U0 OLD_TAG".into()),
                assistant_text: "HIST_A0 OLD_TAG DUAL_TOK".into(),
                attachments: Vec::new(),
            },
            HistoryTurnPair {
                node_id: Some("n1".into()),
                user_text: Some("HIST_U1 OLD_TAG".into()),
                assistant_text: "HIST_A1 OLD_TAG DUAL_TOK".into(),
                attachments: Vec::new(),
            },
        ];

        let scripts = vec![
            // Depth-gated PromptOnly (`min_depth = 2`): must strip OLD_TAG on depth >= 2 chat turns
            // (HIST_U1=2, HIST_A0=3, HIST_U0=4), NOT on latest AI (depth=1), current user (depth=0),
            // System blocks (depth=None), or preset User/Assistant blocks (depth=None)!
            RegexScript {
                id: "po_depth2".into(),
                name: "Prune Old Tag D2+".into(),
                enabled: true,
                find_regex: "/OLD_TAG/g".into(),
                replace_string: "STRIPPED".into(),
                placement: vec![RegexPlacement::PromptOnly],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: Some(2),
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            // Dual-placement `[UserInput, AiOutput, PromptOnly]`: runs ONCE on chat turns and ALSO
            // runs on preset User/Assistant/System blocks!
            RegexScript {
                id: "dual_tok".into(),
                name: "Dual Token".into(),
                enabled: true,
                find_regex: "/DUAL_TOK/g".into(),
                replace_string: "DUAL_TOK!".into(),
                placement: vec![
                    RegexPlacement::UserInput,
                    RegexPlacement::AiOutput,
                    RegexPlacement::PromptOnly,
                ],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
        ];

        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_po_fix",
            turn_index: 3,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "CUR_U OLD_TAG DUAL_TOK",
            last_char_message: "HIST_A1",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history,
                current_user_text: "CUR_U OLD_TAG DUAL_TOK",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "zh",
                regex_scripts: &scripts,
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );

        let find_msg = |needle: &str| {
            assembled
                .trace
                .messages
                .iter()
                .find(|m| m.content.contains(needle))
                .map(|m| m.content.as_str())
                .unwrap_or_else(|| panic!("missing message containing {needle}"))
        };

        // 1. System & preset blocks MUST NOT run depth-gated `min_depth=2` script,
        //    and MUST run dual-placement `[UserInput, AiOutput, PromptOnly]` script!
        assert_eq!(find_msg("SYS_KEEP_OLD_TAG"), "SYS_KEEP_OLD_TAG DUAL_TOK!");
        assert_eq!(find_msg("PRESET_U"), "PRESET_U DUAL_TOK! OLD_TAG");
        assert_eq!(find_msg("PRESET_A"), "PRESET_A DUAL_TOK! OLD_TAG");
        assert_eq!(find_msg("POST_1"), "POST_1 OLD_TAG");
        assert_eq!(find_msg("POST_2"), "POST_2 DUAL_TOK! OLD_TAG");

        // 2. Chat turns get exact ST depth unaffected by post_history_rel / @D0 / prefill,
        //    and dual-placement script runs ONCE (not DUAL_TOK!!).
        assert_eq!(find_msg("CUR_U"), "CUR_U OLD_TAG DUAL_TOK!");
        assert_eq!(find_msg("HIST_A1"), "HIST_A1 OLD_TAG DUAL_TOK!");
        assert_eq!(find_msg("HIST_U1"), "HIST_U1 STRIPPED");
        assert_eq!(find_msg("HIST_A0"), "HIST_A0 STRIPPED DUAL_TOK!");
        assert_eq!(find_msg("HIST_U0"), "HIST_U0 STRIPPED");

        // 3. Single Display-Regex Ownership: `parse_direct_narrative_output` MUST leave
        //    `beat.display_text` as clean plain prose free of `markdownOnly` display-regex mutation
        //    (both depth-0/unbounded and depth-gated display scripts are owned solely by frontend).
        let display_unbounded = RegexScript {
            id: "disp_all".into(),
            name: "Rewrite Prose For Display".into(),
            enabled: true,
            find_regex: "/<ephemeral>[\\s\\S]*?<\\/ephemeral>/g".into(),
            replace_string: "<b>REPLACED</b>".into(),
            placement: vec![RegexPlacement::AiOutput],
            markdown_only: true,
            prompt_only: false,
            run_on_edit: false,
            min_depth: None,
            max_depth: None,
            trim_strings: Vec::new(),
            substitute_regex: 0,
        };
        let (beats, _, rx_names, rx_warnings) = parse_direct_narrative_output(
            "正文<ephemeral>本轮保留</ephemeral>",
            "艾莉",
            "zh",
            &[display_unbounded],
        );
        assert_eq!(
            beats[0].display_text,
            "正文<ephemeral>本轮保留</ephemeral>",
            "commit-time parse_direct_narrative_output must not run markdownOnly display regexes"
        );
        assert!(rx_names.is_empty());
        assert!(rx_warnings.is_empty());
    }

    #[test]
    fn reattach_multimodal_images_appends_trailing_user_for_tool_call_spreset_without_touching_turn0() {
        let img_turn5 = "data:image/png;base64,TURN5IMG";
        let source_messages = vec![
            json!({ "role": "system", "content": "System" }),
            json!({ "role": "user", "content": "第零轮开场" }),
            json!({ "role": "assistant", "content": "开场回复" }),
            json!({
                "role": "user",
                "content": [
                    { "type": "text", "text": "看看这张第五轮附图" },
                    { "type": "image_url", "image_url": { "url": img_turn5 } }
                ]
            }),
        ];

        // Simulate Meowssiah FRP restructuring: only Turn 0 (index 1) has `role: "user"`;
        // all later user inputs live inside `role: "tool"` payloads.
        let mut meowssiah_messages = vec![
            json!({ "role": "system", "content": "CatGod System" }),
            json!({ "role": "user", "content": "请读取 context 并开始第零轮" }),
            json!({ "role": "assistant", "content": null, "tool_calls": [{ "id": "c1" }] }),
            json!({ "role": "tool", "tool_call_id": "c1", "content": "第零轮开场" }),
            json!({ "role": "assistant", "content": null, "tool_calls": [{ "id": "c2" }] }),
            json!({ "role": "tool", "tool_call_id": "c2", "content": "看看这张第五轮附图" }),
        ];

        let attached = reattach_multimodal_images_after_spreset(
            &mut meowssiah_messages,
            &source_messages,
        );
        assert_eq!(attached, 1);
        // Turn 0 user message at index 1 MUST stay plain String (KV cache prefix untouched!)
        assert_eq!(
            meowssiah_messages[1]["content"].as_str(),
            Some("请读取 context 并开始第零轮")
        );
        // Image must land in a newly appended trailing `role: "user"` multimodal message
        let tail = meowssiah_messages.last().expect("trailing user appended");
        assert_eq!(tail["role"].as_str(), Some("user"));
        let tail_parts = tail["content"].as_array().expect("multimodal parts array");
        assert_eq!(tail_parts[0]["text"].as_str(), Some("（玩家本轮附带图片）"));
        assert_eq!(tail_parts[1]["image_url"]["url"].as_str(), Some(img_turn5));

        // Second call must be idempotent (0 new attachments, no extra message appended)
        let len_after_first = meowssiah_messages.len();
        assert_eq!(
            reattach_multimodal_images_after_spreset(&mut meowssiah_messages, &source_messages),
            0
        );
        assert_eq!(meowssiah_messages.len(), len_after_first);
    }

    #[test]
    fn pre_history_injections_insert_before_catgodml_history_start_sentinel() {
        use crate::domain::stage::PromptBlock;

        let mut preset = default_direct_narrative_preset();
        preset.builtin = false;
        preset.role_merge = RoleMergeStrategy::Native;
        preset.prompts = vec![
            PromptBlock {
                id: "p_main".into(),
                name: "Main".into(),
                identifier: "main".into(),
                role: PromptRole::System,
                content: "CATGOD_HEAD".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 1,
                forbid_overrides: false,
            },
            PromptBlock {
                id: "p_hist_start".into(),
                name: "History Start".into(),
                identifier: "history_start".into(),
                role: PromptRole::System,
                content: "<<<|catgodml|historyStart>>>".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 14,
                forbid_overrides: false,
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
                injection_order: 15,
                forbid_overrides: false,
            },
        ];

        let card = sample_card();
        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_catgod_boundary",
            turn_index: 1,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "继续",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };
        let facts = vec!["喜欢红茶".to_string()];

        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &[],
                current_user_text: "继续",
                lore_hits: &[],
                companion_facts: &facts,
                stage_state_note: "",
                voice_lang: "zh",
                regex_scripts: &[],
                user_persona_name: "旅人",
                user_persona_description: "佩戴银怀表的旅人",
                story_summary: "第一幕在钟楼立下约定。",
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );

        let boundary_pos = assembled
            .trace
            .messages
            .iter()
            .position(|m| m.content.contains("<<<|catgodml|historyStart>>>"))
            .expect("historyStart sentinel present");
        let typo_pos = assembled
            .trace
            .messages
            .iter()
            .position(|m| m.source.contains("墨韵标点排版约定"))
            .expect("typography guide present");
        let persona_pos = assembled
            .trace
            .messages
            .iter()
            .position(|m| m.content.contains("佩戴银怀表的旅人"))
            .expect("fallback persona present");
        let facts_pos = assembled
            .trace
            .messages
            .iter()
            .position(|m| m.content.contains("喜欢红茶"))
            .expect("companion facts present");
        let summary_pos = assembled
            .trace
            .messages
            .iter()
            .position(|m| m.content.contains("第一幕在钟楼立下约定"))
            .expect("story summary present");

        assert!(typo_pos < boundary_pos);
        assert!(persona_pos < boundary_pos);
        assert!(facts_pos < boundary_pos);
        assert!(summary_pos < boundary_pos);
    }

    #[test]
    fn sticky_history_anchor_recovers_full_history_when_budget_expands() {
        let mut preset = default_direct_narrative_preset();
        preset.role_merge = RoleMergeStrategy::Native;
        preset.sampling.context_budget_chars = 6_000;
        preset.sampling.context_budget_tokens = None;

        let card = sample_card();
        let history: Vec<HistoryTurnPair> = (0..10)
            .map(|i| HistoryTurnPair {
                node_id: Some(format!("node_{i}")),
                user_text: Some(format!("Turn {i} prompt.")),
                assistant_text: format!(
                    "Turn {i} narrative: {}",
                    "Lantern light flickers along the damp stone hallway as rain falls outside. "
                        .repeat(8)
                ),
                attachments: Vec::new(),
            })
            .collect();

        let ctx = CbsContext {
            char_name: "Elaina",
            user_name: "Traveler",
            session_id: "s_anchor_recover",
            turn_index: 10,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        // 1. Tight budget sets an anchor beyond node_0.
        let tight = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history,
                current_user_text: "Go on.",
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );
        let old_anchor = tight
            .next_history_window_anchor_node_id
            .expect("tight budget must emit anchor");
        assert_ne!(old_anchor, "node_0");
        assert!(tight.trace.history_turns_included < history.len());

        // 2. Switch to a large-budget preset (64k tokens) while still passing `old_anchor`:
        //    full history now fits comfortably <= 82% of budget, so all 10 turns recover and anchor clears!
        let mut large_preset = preset.clone();
        large_preset.sampling.context_budget_tokens = Some(64_000);
        let recovered = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &large_preset,
                card: &card,
                history: &history,
                current_user_text: "Go on.",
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
                history_window_anchor_node_id: Some(old_anchor.as_str()),
                sink_green_light_to_tail: false,
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );
        assert_eq!(recovered.trace.history_turns_included, history.len());
        assert_eq!(recovered.next_history_window_anchor_node_id, None);
    }

    #[test]
    fn status_prune_stride_never_resurrects_stripped_turns_after_chronicle_hide_or_anchor_shift() {
        let mut preset = default_direct_narrative_preset();
        preset.role_merge = RoleMergeStrategy::Native;
        let card = sample_card();
        let make_turn = |idx: usize| HistoryTurnPair {
            node_id: Some(format!("n_{idx}")),
            user_text: Some(format!("玩家 {idx}")),
            assistant_text: format!("第 {idx} 幕正文。\n[STATUS]\n数值: {idx}\n[/STATUS]"),
            attachments: Vec::new(),
        };

        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_no_resurrect",
            turn_index: 14,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        // 14 total turns, keep=2 -> abs_strip_count = ((14 - 2) / 4) * 4 = 12.
        // Turns 0..12 (including 10 and 11!) are stripped; turns 12 and 13 keep status.
        // Now simulate a chronicle hiding turns 0..10 (10 % 4 != 0!), leaving only turns 10..14 visible:
        // Turns 10 and 11 MUST STAY STRIPPED (must NOT resurrect!).
        let visible_after_chronicle: Vec<HistoryTurnPair> = (10..14).map(make_turn).collect();
        let after_chronicle = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &visible_after_chronicle,
                current_user_text: "继续",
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
                hidden_archived_turns: 10,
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );
        let asst_msgs: Vec<&str> = after_chronicle
            .trace
            .messages
            .iter()
            .filter(|m| m.role == "assistant")
            .map(|m| m.content.as_str())
            .collect();
        assert_eq!(asst_msgs.len(), 4);
        assert!(!asst_msgs[0].contains("数值: 10"), "turn 10 must stay stripped");
        assert!(!asst_msgs[1].contains("数值: 11"), "turn 11 must stay stripped");
        assert!(asst_msgs[2].contains("数值: 12"), "turn 12 must keep status");
        assert!(asst_msgs[3].contains("数值: 13"), "turn 13 must keep status");
    }

    #[test]
    fn builtin_typography_guide_skips_director_ndjson_and_honors_toggle() {
        let card = sample_card();
        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_typo_builtin",
            turn_index: 1,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        // 1. Builtin DirectNarrative with inject_typography_guide=false skips blk_typography_guide.
        let direct = default_direct_narrative_preset();
        let off = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &direct,
                card: &card,
                history: &[],
                current_user_text: "出发",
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
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );
        assert!(
            !off.trace.messages.iter().any(|m| m.content.contains("用『』")),
            "builtin DirectNarrative must omit typography_guide when inject_typography_guide=false"
        );

        // 2. Builtin DirectNarrative with inject_typography_guide=true emits blk_typography_guide once.
        let on = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &direct,
                card: &card,
                history: &[],
                current_user_text: "出发",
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );
        assert_eq!(
            on.trace
                .messages
                .iter()
                .filter(|m| m.content.contains("用『』"))
                .count(),
            1
        );

        // 3. DirectorNdjson MUST skip typography_guide even if block.enabled=true and toggle=true.
        let mut ndjson = default_direct_narrative_preset();
        ndjson.output_mode = OutputProtocolMode::DirectorNdjson;
        let nd_out = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &ndjson,
                card: &card,
                history: &[],
                current_user_text: "出发",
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );
        assert!(
            !nd_out.trace.messages.iter().any(|m| m.content.contains("用『』")),
            "DirectorNdjson must never receive Markdown typography_guide instructions"
        );
    }

    #[test]
    fn preset_prompt_capabilities_override_controls_stage_protocol_and_marker_headers() {
        use crate::domain::stage::codex::PresetPromptCapabilities;

        let card = sample_card();
        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "sess_caps",
            turn_index: 1,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "继续",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        // Cloned / external preset (`builtin = false`) opting into builtin stage protocol & headers.
        let mut cloned_with_caps = default_direct_narrative_preset();
        cloned_with_caps.id = "custom_cloned".into();
        cloned_with_caps.builtin = false;
        cloned_with_caps.capabilities = Some(PresetPromptCapabilities {
            inject_stage_protocol: true,
            wrap_marker_headers: true,
            prefer_raw_history: false,
            sink_dynamic_lore_to_tail: true,
            allow_consciousness_narrative_directives: None,
        });

        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &cloned_with_caps,
                card: &card,
                history: &[],
                current_user_text: "继续",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "# 当前舞台状态\n- sceneTag: library",
                voice_lang: "zh",
                regex_scripts: &[],
                user_persona_name: "旅人",
                user_persona_description: "戴帽子的旅行者",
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
                sink_green_light_to_tail: cloned_with_caps.effective_capabilities().sink_dynamic_lore_to_tail,
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );

        let all_content = assembled
            .trace
            .messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            all_content.contains("# 舞台直出协议"),
            "inject_stage_protocol=true on non-builtin preset must emit stage protocol"
        );
        assert!(
            all_content.contains("# 角色档案 · 阮轻梦"),
            "wrap_marker_headers=true on non-builtin preset must emit synthetic headers"
        );
        assert!(
            all_content.contains("sceneTag: library"),
            "inject_stage_protocol=true must emit stage_state_note at @D1"
        );

        // Builtin preset explicitly disabling stage protocol & marker headers via capabilities.
        let mut stripped_builtin = default_direct_narrative_preset();
        stripped_builtin.builtin = true;
        stripped_builtin.capabilities = Some(PresetPromptCapabilities::for_external());

        let assembled_off = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &stripped_builtin,
                card: &card,
                history: &[],
                current_user_text: "继续",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "# 当前舞台状态\n- sceneTag: library",
                voice_lang: "zh",
                regex_scripts: &[],
                user_persona_name: "旅人",
                user_persona_description: "戴帽子的旅行者",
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
                sink_green_light_to_tail: stripped_builtin.effective_capabilities().sink_dynamic_lore_to_tail,
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );
        let off_content = assembled_off
            .trace
            .messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!off_content.contains("# 舞台直出协议"));
        assert!(!off_content.contains("# 角色档案 · 阮轻梦"));
        assert!(!off_content.contains("sceneTag: library"));
    }

    #[test]
    fn inline_memory_table_d0_protocol_includes_mvu_readonly_guard_only_when_stat_data_non_empty() {
        use crate::service::performance::memory_table::default_theater_memory_tables;

        let card = sample_card();
        let preset = default_direct_narrative_preset();
        let tables = default_theater_memory_tables();
        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "sess_mvu_inline",
            turn_index: 1,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "查看状态",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        let stat = json!({
            "角色": { "HP": [95, "生命值"], "好感度": 72 },
            "$meta": { "hidden": true }
        });
        let with_mvu = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &[],
                current_user_text: "查看状态",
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
                stat_data: Some(&stat),
                all_lorebook_entries: &[],
                all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &tables,
                memory_table_enabled: true,
                memory_table_auto_extract: true,
                recalled_memories: &[],
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: true,
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );
        let proto_mvu = with_mvu
            .trace
            .messages
            .iter()
            .find(|m| m.source.contains("记忆表册自动更新协议 @D0"))
            .expect("inline @D0 memory table protocol must exist");
        assert!(proto_mvu.content.contains("MVU"));
        assert!(proto_mvu.content.contains("HP=95"));
        assert!(!proto_mvu.content.contains("$meta"));

        let without_mvu = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &[],
                current_user_text: "查看状态",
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
                memory_table_auto_extract: true,
                recalled_memories: &[],
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: true,
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );
        let proto_plain = without_mvu
            .trace
            .messages
            .iter()
            .find(|m| m.source.contains("记忆表册自动更新协议 @D0"))
            .expect("inline @D0 memory table protocol must exist without MVU");
        assert!(!proto_plain.content.contains("MVU"));
    }

    #[test]
    fn places_an_em_outlets_and_persisted_slash_injections_with_real_depth_and_role() {
        let mut preset = crate::domain::stage::default_direct_narrative_preset();
        preset.role_merge = RoleMergeStrategy::Native;
        if let Some(main_blk) = preset.prompts.iter_mut().find(|p| p.identifier == "main") {
            main_blk.content = "MAIN_SLOT [OUTLET={{outlet::MagicBox}}]".into();
        }
        let mut card = CharacterCard {
            id: "c_pos".into(),
            name: "艾莉".into(),
            character_version: String::new(),
            source_update_url: None,
            description: "描述".into(),
            personality: "性格".into(),
            scenario: "场景".into(),
            first_mes: "开场".into(),
            mes_example: "EXAMPLE_CORE".into(),
            system_prompt: String::new(),
            creator_notes: String::new(),
            post_history_instructions: String::new(),
            alternate_greetings: Vec::new(),
            tags: Vec::new(),
            visual_kind: crate::domain::stage::CharacterVisualKind::CardAvatar,
            avatar_path: None,
            expression_sprites: std::collections::BTreeMap::new(),
            voice_binding: None,
            memory_scope: crate::domain::stage::MemoryScope::Isolated,
            lorebook: Vec::new(),
            linked_worldbooks: Vec::new(),
            regex_scripts: Vec::new(),
            tavern_helper_scripts: Vec::new(),
            ruby_analyzer_config: None,
            ..Default::default()
        };
        card.system_prompt = "OVERRIDE_WITH_{{original}}".into();

        let mk_hit = |id: &str, pos: LorebookPosition, content: &str, outlet: Option<&str>| {
            AttributedLoreHit {
                worldbook_name: "TestWB".into(),
                hit: LorebookMatch {
                    id: id.into(),
                    name: id.into(),
                    content: content.into(),
                    priority: 10,
                    order: 10,
                    position: pos,
                    depth: 0,
                    role: PromptRole::System,
                    outlet_name: outlet.map(ToOwned::to_owned),
                    score: 1.0,
                    matched_by_keyword: true,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: false,
                },
            }
        };
        let lore_hits = vec![
            mk_hit("em_top", LorebookPosition::EMTop, "EM_TOP_BANNER", None),
            mk_hit("em_bot", LorebookPosition::EMBottom, "EM_BOTTOM_BANNER", None),
            mk_hit("an_top", LorebookPosition::ANTop, "AN_TOP_NOTE", None),
            mk_hit("an_bot", LorebookPosition::ANBottom, "AN_BOTTOM_NOTE", None),
            mk_hit("out_1", LorebookPosition::Outlet, "STARLIGHT_RELIC", Some("MagicBox")),
        ];
        let history = vec![
            HistoryTurnPair {
                node_id: Some("n1".into()),
                user_text: Some("第一句".into()),
                assistant_text: "第一回复".into(),
                attachments: Vec::new(),
            },
            HistoryTurnPair {
                node_id: Some("n2".into()),
                user_text: Some("第二句".into()),
                assistant_text: "第二回复".into(),
                attachments: Vec::new(),
            },
        ];
        let slash_injections = vec![
            SlashPromptInjection {
                id: "inj_before".into(),
                content: "INJ_BEFORE_CHAR".into(),
                position: "before_char".into(),
                depth: 0,
                role: "system".into(),
                ephemeral: false,
            },
            SlashPromptInjection {
                id: "inj_d2".into(),
                content: "INJ_DEPTH_2_USER".into(),
                position: "in_chat".into(),
                depth: 2,
                role: "user".into(),
                ephemeral: true,
            },
        ];
        let mut local = std::collections::BTreeMap::new();
        let mut global = std::collections::BTreeMap::new();
        let ctx = CbsContext {
            char_name: "艾莉",
            user_name: "旅人",
            session_id: "s_pos",
            turn_index: 2,
        };
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "当前输入",
            last_char_message: "第二回复",
            stat_data: None,
            generation_type: "normal",
            model_name: "gpt-4o",
        };
        let extras = PromptAssemblyExtras {
            slash_injections: &slash_injections,
            user_avatar_path: "/u.png",
            idle_duration: "3 minutes",
            memory_table_perspective_scope: None,
            ..Default::default()
        };

        let out = assemble_theater_prompt_with_extras(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history,
                current_user_text: "当前输入",
                lore_hits: &lore_hits,
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "zh",
                regex_scripts: &[],
                user_persona_name: "旅人",
                user_persona_description: "",
                story_summary: "",
                author_note: "AUTHOR_CORE",
                author_note_depth: 1,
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &extras,
            &ctx,
            &mut state,
        );

        let msgs = &out.trace.messages;
        // 1. Outlet expanded inside Main Prompt, and {{original}} expanded inside card system_prompt.
        assert!(msgs.iter().any(|m| m.content.contains("MAIN_SLOT [OUTLET=STARLIGHT_RELIC]")));
        assert!(msgs.iter().any(|m| m.content.contains("OVERRIDE_WITH_MAIN_SLOT")));
        // 2. EMTop -> EXAMPLE_CORE -> EMBottom order inside dialogueExamples.
        let em_msg = msgs
            .iter()
            .find(|m| m.content.contains("EXAMPLE_CORE"))
            .expect("dialogueExamples present");
        let em_top_pos = em_msg.content.find("EM_TOP_BANNER").expect("EMTop present");
        let em_mid_pos = em_msg.content.find("EXAMPLE_CORE").expect("EM core present");
        let em_bot_pos = em_msg.content.find("EM_BOTTOM_BANNER").expect("EMBottom present");
        assert!(em_top_pos < em_mid_pos && em_mid_pos < em_bot_pos);
        // 3. ANTop -> Author's Note -> ANBottom order at @D1.
        let an_msg = msgs
            .iter()
            .find(|m| m.content.contains("AUTHOR_CORE"))
            .expect("Author's Note present");
        let an_top_pos = an_msg.content.find("AN_TOP_NOTE").expect("ANTop present");
        let an_mid_pos = an_msg.content.find("AUTHOR_CORE").expect("AN core present");
        let an_bot_pos = an_msg.content.find("AN_BOTTOM_NOTE").expect("ANBottom present");
        assert!(an_top_pos < an_mid_pos && an_mid_pos < an_bot_pos);
        // 4. Slash injections: before_char at index 0, in_chat @D2 with role "user" before the last 2 messages.
        assert_eq!(msgs[0].content, "INJ_BEFORE_CHAR");
        let inj_d2_idx = msgs
            .iter()
            .position(|m| m.content == "INJ_DEPTH_2_USER")
            .expect("in_chat @D2 injection present");
        assert_eq!(msgs[inj_d2_idx].role, "user");
        let last_user_idx = msgs
            .iter()
            .position(|m| m.content == "当前输入")
            .expect("current user message present");
        assert!(inj_d2_idx < last_user_idx, "@D2 injection must precede current user turn");
    }

    #[test]
    fn replays_178_json_node1_stuffed_think_nya_with_draft_template_and_deepseek_delim() {
        let raw = concat!(
            "<think_nya>\n",
            "喵~！本喵先把历史和世界设定过一遍。\n",
            "草稿：\n\n",
            "&lt;game&gt;\n",
            "（场景：由远及近）这是草稿段落，不应该泄露到正文里。（结尾停在这里）\n",
            "&lt;/game&gt;\n",
            "嗯，需要更多细节和字数。本喵补充。\n",
            "顺序：\n",
            "&lt;game&gt;...&lt;/game&gt;\n",
            "&lt;options&gt;...&lt;/options&gt;\n",
            "&lt;summary&gt;...&lt;/summary&gt;\n",
            "&lt;comment&gt;...&lt;/comment&gt;\n",
            "&lt;StatusPlaceHolderImpl/&gt;\n",
            "&lt;UpdateVariable&gt;...&lt;/UpdateVariable&gt;\n",
            "最后检查字数。好，写。&lt;｜end▁of▁thinking｜&gt;&lt;!--&lt;/think&gt;--&gt;&lt;game&gt;\n",
            "灰雾阁楼二楼的窗玻璃上蒙着一层薄薄的水汽，十月的雾都入夜以后凉得很快。\n",
            "&lt;/game&gt;\n",
            "&lt;options&gt;\n&lt;option&gt;拉紧窗帘&lt;/option&gt;\n&lt;option&gt;检查账本&lt;/option&gt;\n&lt;/options&gt;\n",
            "&lt;summary&gt;\n深夜阁楼内，两人盘点十月账目。\n&lt;/summary&gt;\n",
            "&lt;comment&gt;\n这一幕的节奏很稳喵。\n&lt;/comment&gt;\n",
            "&lt;StatusPlaceHolderImpl/&gt;\n",
            "&lt;UpdateVariable&gt;&lt;JSONPatch&gt;[{\"op\":\"replace\",\"path\":\"/hp\",\"value\":90}]&lt;/JSONPatch&gt;&lt;/UpdateVariable&gt;\n",
            "</think_nya><!--</think>-->"
        );

        let (cleaned, thinking) = extract_thinking_blocks(raw);
        let think = thinking.expect("full thinking must be preserved");
        assert!(think.contains("喵~！本喵先把历史和世界设定过一遍"));
        assert!(think.contains("草稿："));
        assert!(think.contains("最后检查字数。好，写。"));
        assert!(!think.contains("灰雾阁楼二楼的窗玻璃上蒙着一层薄薄的水汽"));

        assert!(cleaned.contains("灰雾阁楼二楼的窗玻璃上蒙着一层薄薄的水汽"));
        assert!(!cleaned.contains("草稿段落"));
        assert!(!cleaned.contains("由远及近"));
        assert!(!cleaned.contains("结尾停在这里"));
        assert!(!cleaned.contains("end▁of▁thinking"));
        assert!(!cleaned.contains("<!--</think>-->"));
        assert_eq!(cleaned.matches("<game>").count(), 1);
        assert_eq!(cleaned.matches("<summary>").count(), 1);
        assert_eq!(cleaned.matches("<comment>").count(), 1);
        assert_eq!(cleaned.matches("<StatusPlaceHolderImpl/>").count(), 1);
    }

    #[test]
    fn priority2_skips_placeholder_templates_and_draft_blocks_picking_last_valid_game() {
        let raw = concat!(
            "<think_nya>\n",
            "先拟个草稿：\n",
            "&lt;game&gt;\n",
            "（场景：由远及近）草稿正文，用来试写氛围和节奏。（结尾停在这里）\n",
            "&lt;/game&gt;\n",
            "格式模板：\n",
            "&lt;game&gt;...&lt;/game&gt;\n",
            "&lt;game&gt;正文&lt;/game&gt;\n",
            "现在正式输出最终正文：\n",
            "&lt;game&gt;\n",
            "钟楼的指针滑过午夜十二点，雨滴顺着石檐滚落到青砖台阶上，空气里浮着淡淡的煤烟味。\n",
            "&lt;/game&gt;\n",
            "</think_nya>"
        );
        let (cleaned, thinking) = extract_thinking_blocks(raw);
        let think = thinking.expect("thinking preserved");
        assert!(think.contains("草稿正文"));
        assert!(cleaned.contains("钟楼的指针滑过午夜十二点"));
        assert!(!cleaned.contains("草稿正文"));
        assert!(!cleaned.contains("..."));
        assert_eq!(cleaned.matches("<game>").count(), 1);
    }

    #[test]
    fn recovers_unescaped_stuffed_think_nya_wrapper_via_delimiter_and_fallback() {
        let with_delim = concat!(
            "<think_nya>\n",
            "先检查人设与场景。\n",
            "<｜end▁of▁thinking｜>\n",
            "<game>\n她合上怀表，推开书房厚重的胡桃木门，冷风顺着门缝涌了进来。\n</game>\n",
            "</think_nya>"
        );
        let (cleaned, thinking) = extract_thinking_blocks(with_delim);
        assert!(cleaned.contains("她合上怀表，推开书房厚重的胡桃木门"));
        assert!(!cleaned.contains("先检查人设与场景"));
        assert_eq!(thinking.as_deref(), Some("先检查人设与场景。"));

        let without_delim = concat!(
            "<think_nya>\n",
            "草稿：\n<game>\n（场景：走廊）试写一段开头。（结尾停在这里）\n</game>\n",
            "最终版本：\n<game>\n蒸汽灯在雾气里亮起昏黄的光晕，她沿着湿漉漉的石阶走下露台。\n</game>\n",
            "</think_nya>"
        );
        let (cleaned2, thinking2) = extract_thinking_blocks(without_delim);
        assert!(cleaned2.contains("蒸汽灯在雾气里亮起昏黄的光晕"));
        assert!(!cleaned2.contains("试写一段开头"));
        assert!(thinking2.unwrap_or_default().contains("试写一段开头"));
    }

    #[test]
    fn extract_thinking_blocks_aligns_tags_native_delimiters_and_guarded_orphan_close() {
        // 1. Aligned tag set + attrs + trailing `<!--</think>-->`
        let aligned = concat!(
            "<recorder_thinking>记录器思路</recorder_thinking><!--</think>-->\n",
            "<seed:think>种子思路</seed:think><!--</think>-->\n",
            "<reasoning>推理思路</reasoning><!--</think>-->\n",
            "<scratchpad>草稿本</scratchpad>\n",
            "<antml:thinking>克劳德思路</antml:thinking>\n",
            "<think_nya~ mode=\"auto\">喵思路</think_nya~><!--</think>-->\n",
            "正式正文在这里。"
        );
        let (cleaned, thinking) = extract_thinking_blocks(aligned);
        assert_eq!(cleaned, "正式正文在这里。");
        let t = thinking.expect("all aligned thinking tags extracted");
        for expected in ["记录器思路", "种子思路", "推理思路", "草稿本", "克劳德思路", "喵思路"] {
            assert!(t.contains(expected), "missing {expected} in {t}");
        }

        // 2. Paired native delimiters
        let paired = "<｜begin▁of▁thinking｜>深度思考A<｜end▁of▁thinking｜>\n<|begin_of_thought|>思考B<|end_of_thought|>\n<|begin_of_thinking|>思考C<|end_of_thinking|>\n正文一。";
        let (c_paired, t_paired) = extract_thinking_blocks(paired);
        assert_eq!(c_paired, "正文一。");
        let tp = t_paired.expect("paired native delimiters extracted");
        assert!(tp.contains("深度思考A") && tp.contains("思考B") && tp.contains("思考C"));

        // 3. Orphan leading native delimiter (picking LAST valid delimiter)
        let orphan = "先写一段推演，引用 `</think>` 不应切这里，再写一个 </think> 中间反思。<｜end▁of▁thinking｜><!--</think>-->\n真正的正文开头。";
        let (c_orphan, t_orphan) = extract_thinking_blocks(orphan);
        assert_eq!(c_orphan, "真正的正文开头。");
        assert!(t_orphan.unwrap_or_default().contains("中间反思"));

        // 4. Stray trailing `</think>` with empty tail MUST NOT wipe prose!
        let stray_tail = "她微微颔首，把信笺折好放回风衣口袋。\n</think>";
        let (c_stray, t_stray) = extract_thinking_blocks(stray_tail);
        assert!(c_stray.contains("她微微颔首，把信笺折好放回风衣口袋。"));
        assert!(t_stray.is_none());

        // 5. HTML UI before orphan `</think>` MUST NOT be wiped!
        let html_ui = "<div class=\"card\">状态卡正文</div></think>\n后续补充。";
        let (c_html, _) = extract_thinking_blocks(html_ui);
        assert!(c_html.contains("<div class=\"card\">状态卡正文</div>"));
    }

    #[test]
    fn ejs_activewi_and_chat_array_integrate_with_prompt_assembler() {
        use crate::domain::stage::PromptBlock;

        let mut preset = default_direct_narrative_preset();
        preset.prompts = vec![
            PromptBlock {
                id: "main".into(),
                name: "Main".into(),
                identifier: "main".into(),
                role: PromptRole::System,
                content: "<%_ await activewi(null, '设定/隐藏规则', true); _%>ChatCount=<%= chat.length %>;U=<%= chat[1].is_user %>/<%= chat[1].name %>".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 4,
                injection_order: 100,
                forbid_overrides: false,
            },
            PromptBlock {
                id: "chatHistory".into(),
                name: "Chat History".into(),
                identifier: "chatHistory".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 4,
                injection_order: 100,
                forbid_overrides: false,
            },
        ];
        let mut card = sample_card();
        card.name = "艾莉".into();
        let hidden_entry = LorebookEntry {
            id: "wi_hidden_1".into(),
            name: "设定/隐藏规则".into(),
            keys: vec![],
            secondary_keys: vec![],
            content: "已通过activewi动态激活的秘密设定。".into(),
            priority: 10,
            order: 50,
            position: LorebookPosition::AtDepth,
            depth: 1,
            role: PromptRole::System,
            enabled: false,
            constant: false,
            selective: false,
            use_regex: false,
            recursive: false,
            prevent_recursion: false,
            case_sensitive: false,
            match_whole_words: false,
            scan_depth: None,
            selective_logic: crate::domain::stage::LorebookSelectiveLogic::AndAny,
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
        };
        let all_entries = vec![hidden_entry];
        let all_books = vec!["主世界书".to_string()];
        let history = vec![HistoryTurnPair {
            node_id: Some("n1".into()),
            user_text: None,
            assistant_text: "欢迎来到星港。".into(),
            attachments: vec![],
        }];
        let cbs_ctx = CbsContext {
            char_name: "艾莉",
            user_name: "旅人",
            session_id: "sess_activewi",
            turn_index: 1,
        };
        let mut local_vars = std::collections::BTreeMap::new();
        let mut global_vars = std::collections::BTreeMap::new();
        let mut cbs_state = CbsRuntimeState {
            local_vars: &mut local_vars,
            card_vars: None,
            global_vars: &mut global_vars,
            stat_data: None,
            last_user_message: "查看规则",
            last_char_message: "欢迎来到星港。",
            generation_type: "normal",
            model_name: "",
        };
        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history,
                current_user_text: "查看规则",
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
                all_lorebook_entries: &all_entries,
                all_lorebook_book_names: &all_books,
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &cbs_ctx,
            &mut cbs_state,
        );
        assert!(
            assembled.trace.warnings.is_empty(),
            "unexpected warnings: {:?}",
            assembled.trace.warnings
        );
        let full_prompt: String = assembled
            .messages
            .iter()
            .filter_map(|m| m.get("content").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            full_prompt.contains("ChatCount=2;U=true/旅人"),
            "missing chat metadata in prompt: {full_prompt}"
        );
        assert!(
            full_prompt.contains("已通过activewi动态激活的秘密设定。"),
            "missing activewi entry in prompt: {full_prompt}"
        );
        assert!(
            assembled
                .trace
                .lorebook_hits
                .iter()
                .any(|h| h.entry_name == "设定/隐藏规则" && h.reason.contains("activewi")),
            "missing activewi lore trace: {:?}",
            assembled.trace.lorebook_hits
        );
    }

    #[test]
    fn disabled_preset_slots_suppress_fallback_re_injection() {
        use crate::domain::stage::PromptBlock;

        let mk_block = |id: &str, enabled: bool, marker: bool, content: &str| PromptBlock {
            id: format!("blk_{id}_{enabled}"),
            name: id.into(),
            identifier: id.into(),
            role: PromptRole::System,
            content: content.into(),
            enabled,
            marker,
            injection_position: InjectionPosition::Relative,
            injection_depth: 4,
            injection_order: 100,
            forbid_overrides: false,
        };

        let mut preset = default_direct_narrative_preset();
        preset.prompts = vec![
            mk_block("main", true, false, "MAIN_SYSTEM_PROMPT"),
            mk_block("worldInfoBefore", false, true, ""),
            mk_block("personaDescription", false, true, ""),
            mk_block("worldInfoAfter", false, true, ""),
            mk_block("dialogueExamples", false, true, ""),
            mk_block("chatHistory", true, true, ""),
            mk_block("postHistory", false, false, "PRESET_POST_HISTORY_CUSTOM"),
        ];

        let mut card = sample_card();
        card.mes_example = "CARD_DIALOGUE_EXAMPLE_SENTINEL".into();
        card.post_history_instructions = "CARD_POST_HISTORY_SENTINEL".into();

        let lore_hits = vec![
            AttributedLoreHit {
                worldbook_name: "TestWB".into(),
                hit: LorebookMatch {
                    id: "before_1".into(),
                    name: "BeforeEntry".into(),
                    content: "WI_BEFORE_SENTINEL".into(),
                    priority: 10,
                    order: 10,
                    position: LorebookPosition::BeforeChar,
                    depth: 0,
                    role: PromptRole::System,
                    outlet_name: None,
                    score: 1.0,
                    matched_by_keyword: true,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: false,
                },
            },
            AttributedLoreHit {
                worldbook_name: "TestWB".into(),
                hit: LorebookMatch {
                    id: "after_1".into(),
                    name: "AfterEntry".into(),
                    content: "WI_AFTER_SENTINEL".into(),
                    priority: 10,
                    order: 20,
                    position: LorebookPosition::AfterChar,
                    depth: 0,
                    role: PromptRole::System,
                    outlet_name: None,
                    score: 1.0,
                    matched_by_keyword: true,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: false,
                },
            },
            AttributedLoreHit {
                worldbook_name: "TestWB".into(),
                hit: LorebookMatch {
                    id: "em_top_1".into(),
                    name: "EmTopEntry".into(),
                    content: "EM_TOP_SENTINEL".into(),
                    priority: 10,
                    order: 30,
                    position: LorebookPosition::EMTop,
                    depth: 0,
                    role: PromptRole::System,
                    outlet_name: None,
                    score: 1.0,
                    matched_by_keyword: true,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: false,
                },
            },
        ];

        let cbs_ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "sess_disabled_slots",
            turn_index: 1,
        };
        let mut local_vars = std::collections::BTreeMap::new();
        let mut global_vars = std::collections::BTreeMap::new();
        let mut cbs_state = CbsRuntimeState {
            local_vars: &mut local_vars,
            card_vars: None,
            global_vars: &mut global_vars,
            stat_data: None,
            last_user_message: "你好",
            last_char_message: "",
            generation_type: "normal",
            model_name: "",
        };

        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &[],
                current_user_text: "你好",
                lore_hits: &lore_hits,
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "zh",
                regex_scripts: &[],
                user_persona_name: "旅人",
                user_persona_description: "USER_PERSONA_SENTINEL",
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &cbs_ctx,
            &mut cbs_state,
        );

        let full_prompt: String = assembled
            .messages
            .iter()
            .filter_map(|m| m.get("content").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n");

        assert!(full_prompt.contains("MAIN_SYSTEM_PROMPT"));
        assert!(
            !full_prompt.contains("WI_BEFORE_SENTINEL"),
            "disabled worldInfoBefore must NOT be re-injected by fallback:\n{full_prompt}"
        );
        assert!(
            !full_prompt.contains("WI_AFTER_SENTINEL"),
            "disabled worldInfoAfter must NOT be re-injected by fallback:\n{full_prompt}"
        );
        assert!(
            !full_prompt.contains("USER_PERSONA_SENTINEL"),
            "disabled personaDescription must NOT be re-injected by fallback:\n{full_prompt}"
        );
        assert!(
            !full_prompt.contains("EM_TOP_SENTINEL")
                && !full_prompt.contains("CARD_DIALOGUE_EXAMPLE_SENTINEL"),
            "disabled dialogueExamples must NOT be re-injected by fallback:\n{full_prompt}"
        );
        assert!(
            !full_prompt.contains("CARD_POST_HISTORY_SENTINEL")
                && !full_prompt.contains("PRESET_POST_HISTORY_CUSTOM"),
            "disabled postHistory must NOT be re-injected by fallback:\n{full_prompt}"
        );
        assert!(
            assembled.trace.lorebook_hits.is_empty(),
            "disabled lore slots must not record lore traces: {:?}",
            assembled.trace.lorebook_hits
        );

        // Duplicate identifiers where one is disabled and one is enabled: enabled runs inline
        // once and fallback must NOT fire a second time.
        preset.prompts = vec![
            mk_block("main", true, false, "MAIN_SYSTEM_PROMPT"),
            mk_block("worldInfoBefore", false, true, ""),
            mk_block("worldInfoBefore", true, true, ""),
            mk_block("worldInfoAfter", true, true, ""),
            mk_block("worldInfoAfter", false, true, ""),
            mk_block("chatHistory", true, true, ""),
        ];
        let dup_assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &[],
                current_user_text: "你好",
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &cbs_ctx,
            &mut cbs_state,
        );
        let dup_prompt: String = dup_assembled
            .messages
            .iter()
            .filter_map(|m| m.get("content").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(dup_prompt.matches("WI_BEFORE_SENTINEL").count(), 1);
        assert_eq!(dup_prompt.matches("WI_AFTER_SENTINEL").count(), 1);
    }

    #[test]
    fn absent_preset_slots_still_trigger_compat_fallback_injection() {
        use crate::domain::stage::PromptBlock;

        let mut preset = default_direct_narrative_preset();
        preset.prompts = vec![
            PromptBlock {
                id: "main".into(),
                name: "Main".into(),
                identifier: "main".into(),
                role: PromptRole::System,
                content: "MAIN_ONLY_PROMPT".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 4,
                injection_order: 100,
                forbid_overrides: false,
            },
            PromptBlock {
                id: "chatHistory".into(),
                name: "Chat History".into(),
                identifier: "chatHistory".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 4,
                injection_order: 100,
                forbid_overrides: false,
            },
        ];

        let mut card = sample_card();
        card.post_history_instructions = "ABSENT_SLOT_POST_HISTORY".into();

        let lore_hits = vec![
            AttributedLoreHit {
                worldbook_name: "TestWB".into(),
                hit: LorebookMatch {
                    id: "before_abs".into(),
                    name: "BeforeAbs".into(),
                    content: "ABSENT_SLOT_WI_BEFORE".into(),
                    priority: 10,
                    order: 10,
                    position: LorebookPosition::BeforeChar,
                    depth: 0,
                    role: PromptRole::System,
                    outlet_name: None,
                    score: 1.0,
                    matched_by_keyword: true,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: false,
                },
            },
            AttributedLoreHit {
                worldbook_name: "TestWB".into(),
                hit: LorebookMatch {
                    id: "after_abs".into(),
                    name: "AfterAbs".into(),
                    content: "ABSENT_SLOT_WI_AFTER".into(),
                    priority: 10,
                    order: 20,
                    position: LorebookPosition::AfterChar,
                    depth: 0,
                    role: PromptRole::System,
                    outlet_name: None,
                    score: 1.0,
                    matched_by_keyword: true,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: false,
                },
            },
            AttributedLoreHit {
                worldbook_name: "TestWB".into(),
                hit: LorebookMatch {
                    id: "em_abs".into(),
                    name: "EmAbs".into(),
                    content: "ABSENT_SLOT_EM_TOP".into(),
                    priority: 10,
                    order: 30,
                    position: LorebookPosition::EMTop,
                    depth: 0,
                    role: PromptRole::System,
                    outlet_name: None,
                    score: 1.0,
                    matched_by_keyword: true,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: false,
                },
            },
        ];

        let cbs_ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "sess_absent_slots",
            turn_index: 1,
        };
        let mut local_vars = std::collections::BTreeMap::new();
        let mut global_vars = std::collections::BTreeMap::new();
        let mut cbs_state = CbsRuntimeState {
            local_vars: &mut local_vars,
            card_vars: None,
            global_vars: &mut global_vars,
            stat_data: None,
            last_user_message: "你好",
            last_char_message: "",
            generation_type: "normal",
            model_name: "",
        };

        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &[],
                current_user_text: "你好",
                lore_hits: &lore_hits,
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "zh",
                regex_scripts: &[],
                user_persona_name: "旅人",
                user_persona_description: "ABSENT_SLOT_USER_PERSONA",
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &cbs_ctx,
            &mut cbs_state,
        );

        let full_prompt: String = assembled
            .messages
            .iter()
            .filter_map(|m| m.get("content").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n");

        assert!(full_prompt.contains("ABSENT_SLOT_WI_BEFORE"));
        assert!(full_prompt.contains("ABSENT_SLOT_WI_AFTER"));
        assert!(full_prompt.contains("ABSENT_SLOT_USER_PERSONA"));
        assert!(full_prompt.contains("ABSENT_SLOT_EM_TOP"));
        assert!(full_prompt.contains("ABSENT_SLOT_POST_HISTORY"));
    }

    #[test]
    fn estimate_prompt_tokens_chunks_over_128kib_cjk_without_underestimation_cliff() {
        // Construct a single CJK-rich unit (~3 KiB, ~1000 Chinese chars) and repeat it past 128 KiB.
        let unit = "夜雨落在钟楼石阶上，伊蕾娜收起银质怀表与古籍卷宗，沿着回廊望向远处的港湾灯火。".repeat(25);
        assert!(unit.len() > 2_000);
        let single_tokens = estimate_prompt_tokens(&unit);
        let repeat_count = (140_000 / unit.len()) + 2;
        let big_cjk = unit.repeat(repeat_count);
        assert!(
            big_cjk.len() > 131_072,
            "test fixture must exceed 128 KiB byte threshold (got {} bytes)",
            big_cjk.len()
        );

        let big_tokens = estimate_prompt_tokens(&big_cjk);
        let expected_linear = single_tokens * repeat_count;
        let naive_half_chars = big_cjk.chars().count() / 2;

        // Chunked BPE must stay within ~5% of linear BPE scaling (no 40-60% drop to chars/2!)
        assert!(
            big_tokens >= (expected_linear * 95) / 100
                && big_tokens <= (expected_linear * 105) / 100,
            "chunked >128KiB CJK token estimate ({big_tokens}) drifted from linear BPE ({expected_linear})"
        );
        assert!(
            big_tokens > (naive_half_chars * 12) / 10,
            "chunked CJK estimate ({big_tokens}) must remain well above naive chars/2 ({naive_half_chars})"
        );
    }

    #[test]
    fn fixed_tokens_overflow_counts_prefill_and_sheds_rag_then_persona_analyzer_with_warning() {
        let mut preset = default_direct_narrative_preset();
        // Tight budget so fixed blocks + prefill + output_reserve trigger overflow shedding.
        preset.sampling.context_budget_tokens = Some(1_024);
        preset.sampling.max_tokens = Some(256);
        preset.prefill_mode = PrefillMode::AssistantMessage;
        preset.assistant_prefill = "（她轻轻推开木门，屋内灯火摇曳，桌上铺满手绘星图与旧信笺。）".repeat(8);

        let mut card = sample_card();
        card.id = "card_budget_shed".into();
        card.name = "伊蕾娜".into();
        card.description = "旅人魔女档案。".repeat(25);

        let rag_hits = vec![RecalledHistoryExcerpt {
            node_id: "node_old".into(),
            chapter_index: 3,
            time_label: Some("第2天 上午".into()),
            excerpt: "远古召回片段_RAG_SHED_MARKER：".to_string()
                + &"钟楼密室里藏着一封未曾拆封的星纹密信。".repeat(30),
            score: 0.9,
            matched_by_semantic: false,
        }];
        let persona_hits = vec![AttributedLoreHit {
            worldbook_name: "动态人设档案".into(),
            hit: LorebookMatch {
                id: "__elaina_persona_dossier_test__".into(),
                name: "伊蕾娜心境剖析".into(),
                content: "动态人设剖析_PERSONA_SHED_MARKER：".to_string()
                    + &"对旅伴保持克制的试探与隐秘关切。".repeat(30),
                priority: 12,
                order: 78,
                position: LorebookPosition::AtDepth,
                depth: 2,
                role: PromptRole::System,
                outlet_name: None,
                score: 1.0,
                matched_by_keyword: false,
                matched_by_semantic: false,
                matched_by_recursion: false,
                matched_by_sticky: false,
                constant: true,
            },
        }];

        let cbs_ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "sess_budget_shed",
            turn_index: 5,
        };
        let mut local_vars = std::collections::BTreeMap::new();
        let mut global_vars = std::collections::BTreeMap::new();
        let mut cbs_state = CbsRuntimeState {
            local_vars: &mut local_vars,
            card_vars: None,
            global_vars: &mut global_vars,
            stat_data: None,
            last_user_message: "继续前进",
            last_char_message: "",
            generation_type: "normal",
            model_name: "",
        };

        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &[],
                current_user_text: "继续前进",
                lore_hits: &persona_hits,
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
                recalled_memories: &rag_hits,
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &cbs_ctx,
            &mut cbs_state,
        );

        let full_prompt: String = assembled
            .messages
            .iter()
            .filter_map(|m| m.get("content").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n");

        assert!(
            !full_prompt.contains("RAG_SHED_MARKER"),
            "recalled_memories must be shed first when fixed_tokens + prefill + reserve overflows budget"
        );
        assert!(
            !full_prompt.contains("PERSONA_SHED_MARKER"),
            "persona_analyzer must also be shed when still over budget"
        );
        assert!(
            assembled
                .trace
                .warnings
                .iter()
                .any(|w| w.contains("卸载") && w.contains("远古剧情召回")),
            "shedding must record a visible trace warning; warnings={:?}",
            assembled.trace.warnings
        );
    }

    #[test]
    fn card_protocol_guard_absent_for_plain_text_card_with_envelope_preset() {
        let mut preset = default_direct_narrative_preset();
        preset.prompts.push(crate::domain::stage::PromptBlock {
            id: "fmt".into(),
            name: "输出格式".into(),
            identifier: "fmt".into(),
            role: PromptRole::System,
            enabled: true,
            marker: false,
            content: "请在正文后输出 <options> 与 <summary> 与 <comment>。".into(),
            injection_position: InjectionPosition::Relative,
            injection_depth: 4,
            injection_order: 100,
            forbid_overrides: false,
        });
        let card = sample_card();
        let cbs_ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "sess_guard_1",
            turn_index: 1,
        };
        let mut local_vars = BTreeMap::new();
        let mut global_vars = BTreeMap::new();
        let mut cbs_state = CbsRuntimeState {
            local_vars: &mut local_vars,
            card_vars: None,
            global_vars: &mut global_vars,
            stat_data: None,
            last_user_message: "你好",
            last_char_message: "",
            generation_type: "normal",
            model_name: "",
        };
        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &[],
                current_user_text: "你好",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "zh-CN",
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &cbs_ctx,
            &mut cbs_state,
        );
        assert!(assembled.card_protocol_guard.is_none());
    }

    #[test]
    fn card_protocol_guard_appended_for_mvu_card_with_non_spreset_envelope_preset() {
        let mut preset = default_direct_narrative_preset();
        preset.prompts.push(crate::domain::stage::PromptBlock {
            id: "fmt".into(),
            name: "输出格式".into(),
            identifier: "fmt".into(),
            role: PromptRole::System,
            enabled: true,
            marker: false,
            content: "正文后输出 <options>、<summary> 和 <comment>。".into(),
            injection_position: InjectionPosition::Relative,
            injection_depth: 4,
            injection_order: 100,
            forbid_overrides: false,
        });
        let card = sample_card();
        let mvu_lore = vec![AttributedLoreHit {
            worldbook_name: "真心为你".into(),
            hit: LorebookMatch {
                id: "lore_38".into(),
                name: "[mvu_update]变量输出格式".into(),
                content: "每次回复输出 <UpdateVariable><JSONPatch>[]</JSONPatch></UpdateVariable> 并放一个 <StatusPlaceHolderImpl/>。".into(),
                priority: 10,
                order: 200,
                position: LorebookPosition::AtDepth,
                depth: 0,
                role: PromptRole::System,
                outlet_name: None,
                score: 1.0,
                matched_by_keyword: false,
                matched_by_semantic: false,
                matched_by_recursion: false,
                matched_by_sticky: false,
                constant: true,
            },
        }];
        let cbs_ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "sess_guard_2",
            turn_index: 2,
        };
        let mut local_vars = BTreeMap::new();
        let mut global_vars = BTreeMap::new();
        let mut cbs_state = CbsRuntimeState {
            local_vars: &mut local_vars,
            card_vars: None,
            global_vars: &mut global_vars,
            stat_data: None,
            last_user_message: "继续剧情",
            last_char_message: "",
            generation_type: "normal",
            model_name: "",
        };
        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &[],
                current_user_text: "继续剧情",
                lore_hits: &mvu_lore,
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "zh-CN",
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &cbs_ctx,
            &mut cbs_state,
        );
        let guard = assembled
            .card_protocol_guard
            .as_deref()
            .expect("guard should be synthesized for MVU card + envelope preset");
        assert!(guard.contains(CARD_PROTOCOL_GUARD_MARKER));
        assert!(guard.contains("<UpdateVariable>...</UpdateVariable>"));
        assert!(guard.contains("<StatusPlaceHolderImpl/>"));
        let last_msg = assembled
            .messages
            .last()
            .and_then(|m| m.get("content"))
            .and_then(Value::as_str)
            .unwrap_or("");
        assert!(
            last_msg.contains(CARD_PROTOCOL_GUARD_MARKER),
            "non-SPreset envelope preset must include guard at tail of assembled messages"
        );
    }

    #[test]
    fn card_protocol_guard_injects_into_spreset_tool_sync_payload_without_mutating_prefix() {
        let mut preset = default_direct_narrative_preset();
        preset.spreset_enabled = true;
        let mut sp = crate::domain::stage::TheaterSPresetConfig::default();
        sp.final_request_processing.enabled = true;
        sp.final_request_processing.script = "async ({ request }) => request;".into();
        preset.spreset = Some(sp);
        let card = sample_card();
        let mvu_lore = vec![AttributedLoreHit {
            worldbook_name: "真心为你".into(),
            hit: LorebookMatch {
                id: "lore_38".into(),
                name: "[mvu_update]变量输出格式".into(),
                content: "输出 <UpdateVariable>...</UpdateVariable> 与 <StatusPlaceHolderImpl/>。".into(),
                priority: 10,
                order: 200,
                position: LorebookPosition::AtDepth,
                depth: 0,
                role: PromptRole::System,
                outlet_name: None,
                score: 1.0,
                matched_by_keyword: false,
                matched_by_semantic: false,
                matched_by_recursion: false,
                matched_by_sticky: false,
                constant: true,
            },
        }];
        let cbs_ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "sess_guard_3",
            turn_index: 3,
        };
        let mut local_vars = BTreeMap::new();
        let mut global_vars = BTreeMap::new();
        let mut cbs_state = CbsRuntimeState {
            local_vars: &mut local_vars,
            card_vars: None,
            global_vars: &mut global_vars,
            stat_data: None,
            last_user_message: "测试",
            last_char_message: "",
            generation_type: "normal",
            model_name: "",
        };
        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &[],
                current_user_text: "测试",
                lore_hits: &mvu_lore,
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "zh-CN",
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &cbs_ctx,
            &mut cbs_state,
        );
        let guard = assembled
            .card_protocol_guard
            .as_deref()
            .expect("SPreset preset + MVU card must synthesize guard");
        // SPreset mode must NOT pollute pre-SPreset `assembled.messages` (protects Turn-0 ledger)
        assert!(
            !assembled.messages.iter().any(|m| m
                .get("content")
                .and_then(Value::as_str)
                .is_some_and(|s| s.contains(CARD_PROTOCOL_GUARD_MARKER))),
            "SPreset pre-FRP messages must stay untouched to preserve Turn-0 ledger KV cache"
        );

        let prefix_msg = json!({"role": "system", "content": "PREFIX_UNCHANGED"});
        let mut spreset_msgs = vec![
            prefix_msg.clone(),
            json!({"role": "tool", "tool_call_id": "call_sync_final", "name": "context", "content": "{\"user_input\":\"测试\"}"}),
        ];
        assert!(attach_card_protocol_guard_after_spreset(
            &mut spreset_msgs,
            Some(guard),
            None,
            None,
        ));
        assert_eq!(spreset_msgs[0], prefix_msg);
        let tool_json: Value = serde_json::from_str(
            spreset_msgs[1]["content"].as_str().expect("tool content string"),
        )
        .expect("tool content must remain valid JSON");
        assert_eq!(tool_json["user_input"], "测试");
        assert!(tool_json["card_protocol_reminder"]
            .as_str()
            .is_some_and(|s| s.contains("<UpdateVariable>") && s.contains("<StatusPlaceHolderImpl/>")));

        // Idempotent on second call
        assert!(!attach_card_protocol_guard_after_spreset(
            &mut spreset_msgs,
            Some(guard),
            None,
            None,
        ));

        // Silent MVU tool request must be skipped
        let mut mvu_only_msgs = vec![json!({"role": "user", "content": "patch"})];
        let mvu_tools = vec![json!({"type": "function", "function": {"name": "mvu_VariableUpdate_v1"}})];
        assert!(!attach_card_protocol_guard_after_spreset(
            &mut mvu_only_msgs,
            Some(guard),
            Some(&mvu_tools),
            None,
        ));
        assert_eq!(mvu_only_msgs[0]["content"], "patch");
    }

    #[test]
    fn world_inference_d2_channel_parity_safety_isolation_and_first_shed() {
        let mut preset = crate::domain::stage::default_direct_narrative_preset();
        preset.id = "preset_wi_test".into();
        preset.name = "WI Test".into();
        preset.sampling.context_budget_tokens = Some(2_048);
        preset.sampling.max_tokens = Some(256);

        let mut card = CharacterCard::default();
        card.id = "card_wi_test".into();
        card.name = "艾莲".into();
        card.description = "港城酒馆的旅人。".into();

        let history = vec![
            HistoryTurnPair {
                node_id: Some("n1".into()),
                user_text: Some("我们抵达了港城广场。".into()),
                assistant_text: "晨钟在港城上空回荡，街道渐渐热闹起来。".into(),
                attachments: Vec::new(),
            },
            HistoryTurnPair {
                node_id: Some("n2".into()),
                user_text: Some("今天广场有什么安排吗？".into()),
                assistant_text: "商贩正在沿街搭起彩棚，钟楼方向传来礼拜前的钟声。".into(),
                attachments: Vec::new(),
            },
        ];

        // PromptOnly regex that would mutate cue if it were NOT structurally isolated.
        let prompt_only_rx = RegexScript {
            id: "rx_wi".into(),
            name: "MutateWorldCue".into(),
            enabled: true,
            find_regex: "公祭开市".into(),
            replace_string: "REDACTED_BY_REGEX".into(),
            placement: vec![RegexPlacement::PromptOnly],
            markdown_only: false,
            prompt_only: true,
            run_on_edit: false,
            min_depth: None,
            max_depth: None,
            trim_strings: Vec::new(),
            substitute_regex: 0,
        };

        let run_case = |hist: &[HistoryTurnPair],
                        budget: usize,
                        extras: &PromptAssemblyExtras<'_>|
         -> AssembledPrompt {
            let mut p = preset.clone();
            p.sampling.context_budget_tokens = Some(budget);
            let mut local = BTreeMap::new();
            let mut global = BTreeMap::new();
            let cbs_ctx = CbsContext {
                char_name: &card.name,
                user_name: "旅人",
                session_id: "sess_wi",
                turn_index: hist.len(),
            };
            let mut cbs_state = CbsRuntimeState {
                local_vars: &mut local,
                card_vars: None,
                global_vars: &mut global,
                last_user_message: "继续观察",
                last_char_message: "钟声回荡",
                stat_data: None,
                generation_type: "normal",
                model_name: "test-model",
            };
            assemble_theater_prompt_with_extras(
                PromptAssemblyInput {
                    preset: &p,
                    card: &card,
                    history: hist,
                    current_user_text: "继续观察周围动静",
                    lore_hits: &[],
                    companion_facts: &[],
                    stage_state_note: "",
                    voice_lang: "zh",
                    regex_scripts: &[prompt_only_rx.clone()],
                    user_persona_name: "旅人",
                    user_persona_description: "",
                    story_summary: "",
                    author_note: "",
                    author_note_depth: 2,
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
                    current_user_attachments: &[],
                    extra_d0_injections: &[],
                    guest_character_bios: &[],
                },
                extras,
                &cbs_ctx,
                &mut cbs_state,
            )
        };

        // 1. Byte-identical OFF parity when cue is None
        let off_a = run_case(&history, 2_048, &PromptAssemblyExtras::default());
        let off_b = run_case(
            &history,
            2_048,
            &PromptAssemblyExtras {
                world_inference_cue: None,
                world_inference_diagnostic: None,
                world_inference_candidate: None,
                ..Default::default()
            },
        );
        assert_eq!(off_a.messages, off_b.messages);
        assert!(off_a.trace.world_inference_trace.is_none());

        // 2. Adopted @D2 fenced cue: present, outside prefix, excluded from lorebook hits, immune to regex/CBS
        let cue = "同日交汇：{{user}}见公祭开市与主日礼拜同日（时段未确认重叠）。";
        let base_diag = WorldInferenceDiagnostic {
            enabled: true,
            adopted: true,
            reason_code: WorldInferenceReasonCode::Adopted,
            reason_detail: Some("已采用公共日程重合提示。".into()),
            clock_status: Some("structured".into()),
            kind: Some(crate::domain::stage::WorldInferenceKind::Coincidence),
            premises: vec!["p_a".into(), "p_b".into()],
            depth: Some(2),
            cue_chars: Some(cue.chars().count()),
            cue_estimated_tokens: Some(40),
            cue_preview: Some(cue.into()),
            inspected_records: 2,
            checked_pairs: 1,
            curated_rules_checked: 0,
            extracted_lore_facts: 0,
            filtered_private_count: 0,
            retained_candidates: 1,
            elapsed_micros: 12,
            extra_model_requests: 0,
        };
        let cand = WorldInferenceCandidate {
            dedup_key: "v1|coincidence|p_a+p_b|1602-09-15|public|root".into(),
            at_node: "n2".into(),
            source_revision: "rev1".into(),
            premises: vec!["p_a".into(), "p_b".into()],
            kind: crate::domain::stage::WorldInferenceKind::Coincidence,
            expires: None,
            cue: cue.into(),
            priority_rank: 3,
        };
        let on_extras = PromptAssemblyExtras {
            world_inference_cue: Some(cue),
            world_inference_diagnostic: Some(&base_diag),
            world_inference_candidate: Some(&cand),
            ..Default::default()
        };
        let on = run_case(&history, 2_048, &on_extras);
        assert_eq!(on.messages[0], off_a.messages[0], "stable prefix must stay byte-identical");
        assert!(on.rendered_lorebook_hits.is_empty());
        assert!(on.trace.lorebook_hits.is_empty());
        let wi_msg = on
            .messages
            .iter()
            .find(|m| {
                m["content"]
                    .as_str()
                    .is_some_and(|s| s.contains("[场景公共见闻]\n"))
            })
            .expect("expected fenced @D2 world inference message");
        let wi_text = wi_msg["content"].as_str().unwrap();
        assert!(wi_text.contains("公祭开市"), "PromptOnly regex must not mutate world cue");
        assert!(wi_text.contains("{{user}}"), "CBS macros must not expand inside world cue");
        assert!(
            on.messages[0]["content"]
                .as_str()
                .is_none_or(|s| !s.contains("[场景公共见闻]")),
            "world cue must never land in leading prefix"
        );
        assert_eq!(
            on.trace.world_inference_trace.as_ref().map(|d| d.reason_code),
            Some(WorldInferenceReasonCode::Adopted)
        );
        assert!(on.world_inference_candidate.is_some());

        // 3. Short history (< 2 messages) -> omitted with UnsafePosition
        let short_hist = vec![HistoryTurnPair {
            node_id: Some("n0".into()),
            user_text: None,
            assistant_text: "开场白。".into(),
            attachments: Vec::new(),
        }];
        let short_out = run_case(&short_hist, 2_048, &on_extras);
        assert!(!short_out.messages.iter().any(|m| {
            m["content"]
                .as_str()
                .is_some_and(|s| s.contains("[场景公共见闻]"))
        }));
        assert_eq!(
            short_out
                .trace
                .world_inference_trace
                .as_ref()
                .map(|d| (d.adopted, d.reason_code)),
            Some((false, WorldInferenceReasonCode::UnsafePosition))
        );
        assert!(short_out.world_inference_candidate.is_none());

        // 4. Tight budget -> WorldInference shed FIRST with zero additional history eviction
        let long_history: Vec<HistoryTurnPair> = (0..8)
            .map(|i| HistoryTurnPair {
                node_id: Some(format!("h_{i}")),
                user_text: Some(format!("回合 {i} 玩家行动：{}", "观察街景细节。".repeat(22))),
                assistant_text: format!("回合 {i} 剧情推进：{}", "港城钟声与海风交织。".repeat(22)),
                attachments: Vec::new(),
            })
            .collect();
        let tight_off = run_case(&long_history, 1_024, &PromptAssemblyExtras::default());
        let tight_on = run_case(&long_history, 1_024, &on_extras);
        assert_eq!(
            tight_on.trace.history_turns_included,
            tight_off.trace.history_turns_included,
            "world inference must NEVER cause additional history eviction"
        );
    }

    #[test]
    fn third_party_preset_coalesces_native_d1_context_and_preserves_tail_zero_d0() {
        let mut preset = default_direct_narrative_preset();
        preset.id = "preset_third_party_jb".into();
        preset.name = "ThirdPartyJB".into();
        preset.builtin = false;
        preset.role_merge = RoleMergeStrategy::Native;
        preset.prefill_mode = PrefillMode::AssistantMessage;
        preset.assistant_prefill = "<game>\n".into();
        preset.prompts.push(crate::domain::stage::PromptBlock {
            id: "jb_d0".into(),
            identifier: "jb_d0".into(),
            name: "Preset D0 Tail".into(),
            role: PromptRole::System,
            content: "PRESET_D0_ANCHOR".into(),
            enabled: true,
            marker: false,
            injection_position: InjectionPosition::InChat,
            injection_depth: 0,
            injection_order: 100,
            forbid_overrides: false,
        });

        let card = sample_card();
        let history = vec![HistoryTurnPair {
            node_id: Some("n1".into()),
            user_text: Some("前情行动".into()),
            assistant_text: "前情回应".into(),
            attachments: Vec::new(),
        }];
        let recalled = vec![RecalledHistoryExcerpt {
            node_id: "old_1".into(),
            chapter_index: 1,
            time_label: Some("第1天".into()),
            excerpt: "昨晚借给老师三十万。".into(),
            score: 0.9,
            matched_by_semantic: true,
        }];
        let mut tables = crate::service::performance::default_theater_memory_tables();
        tables[0].rows.push(vec![
            "05:05".into(),
            "宗主府寝殿".into(),
            "晴".into(),
            "叶婉君".into(),
            "主位".into(),
        ]);

        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "龙傲天",
            session_id: "s_jb_coalesce",
            turn_index: 2,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "推门出去看看。",
            last_char_message: "前情回应",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        let out = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history,
                current_user_text: "推门出去看看。",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "zh",
                regex_scripts: &[],
                user_persona_name: "龙傲天",
                user_persona_description: "",
                story_summary: "",
                author_note: "",
                author_note_depth: 2,
                author_note_role: PromptRole::System,
                prune_old_status_blocks: false,
                keep_recent_status_turns: 4,
                hidden_archived_turns: 0,
                stat_data: None,
                all_lorebook_entries: &[],
                all_lorebook_book_names: &[],
                guided_instruction: None,
                memory_tables: &tables,
                memory_table_enabled: true,
                memory_table_auto_extract: false, // Sidecar mode: zero @D0 native protocol
                recalled_memories: &recalled,
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );

        let cur_user_idx = out
            .trace
            .messages
            .iter()
            .position(|m| m.source == "当前玩家输入")
            .expect("current user message present");
        let native_d1_indices: Vec<usize> = out
            .trace
            .messages
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                m.source.contains("远古剧情精准召回") || m.source.contains("Memory Ledger @D1")
            })
            .map(|(i, _)| i)
            .collect();

        assert_eq!(
            native_d1_indices.len(),
            1,
            "RAG + Memory Ledger on third-party preset must coalesce into 1 single @D1 System message, got {:?}",
            out.trace
                .messages
                .iter()
                .map(|m| &m.source)
                .collect::<Vec<_>>()
        );
        assert!(
            native_d1_indices[0] < cur_user_idx,
            "coalesced @D1 native context must sit strictly BEFORE current user turn"
        );
        let coalesced_msg = &out.trace.messages[native_d1_indices[0]];
        assert!(coalesced_msg.content.contains("昨晚借给老师三十万"));
        assert!(coalesced_msg.content.contains("宗主府寝殿"));

        // Everything AFTER current user turn must belong strictly to the preset (@D0 + Prefill),
        // with zero Theater-native @D0 protocol injections.
        let tail_after_user = &out.trace.messages[(cur_user_idx + 1)..];
        assert!(
            tail_after_user
                .iter()
                .all(|m| !m.source.contains("记忆表册自动更新协议")),
            "Sidecar mode must inject zero @D0 native memory protocol after user turn"
        );
        assert!(
            tail_after_user.iter().any(|m| m.content.contains("PRESET_D0_ANCHOR")),
            "preset @D0 block must stay intact after user turn"
        );
        assert_eq!(
            tail_after_user.last().map(|m| m.content.as_str()),
            Some("<game>\n"),
            "preset Assistant Prefill must remain the final message untouched"
        );
    }

    #[test]
    fn preset_allows_lorebook_position_matches_enabled_disabled_and_absent_markers() {
        use crate::domain::stage::PromptBlock;

        let mk_marker = |ident: &str, enabled: bool| PromptBlock {
            id: format!("m_{ident}_{enabled}"),
            identifier: ident.into(),
            name: ident.into(),
            role: PromptRole::System,
            content: String::new(),
            enabled,
            marker: true,
            injection_position: InjectionPosition::Relative,
            injection_depth: 4,
            injection_order: 100,
            forbid_overrides: false,
        };

        // 1. Absent markers -> BeforeChar / AfterChar / EMTop / EMBottom allowed (fallback),
        // AN / AtDepth allowed, Outlet disallowed without {{outlet::...}} reference.
        let mut absent_preset = default_direct_narrative_preset();
        absent_preset.prompts.retain(|b| {
            !matches!(
                b.identifier.as_str(),
                "worldInfoBefore" | "worldInfoAfter" | "dialogueExamples"
            )
        });
        assert!(preset_allows_lorebook_position(&absent_preset, LorebookPosition::BeforeChar));
        assert!(preset_allows_lorebook_position(&absent_preset, LorebookPosition::AfterChar));
        assert!(preset_allows_lorebook_position(&absent_preset, LorebookPosition::EMTop));
        assert!(preset_allows_lorebook_position(&absent_preset, LorebookPosition::EMBottom));
        assert!(preset_allows_lorebook_position(&absent_preset, LorebookPosition::ANTop));
        assert!(preset_allows_lorebook_position(&absent_preset, LorebookPosition::ANBottom));
        assert!(preset_allows_lorebook_position(&absent_preset, LorebookPosition::AtDepth));
        assert!(!preset_allows_lorebook_position(&absent_preset, LorebookPosition::Outlet));

        // 2. Explicitly disabled markers -> BeforeChar / AfterChar / EMTop / EMBottom disallowed;
        // AN / AtDepth stay allowed.
        let mut disabled_preset = absent_preset.clone();
        disabled_preset.prompts.push(mk_marker("worldInfoBefore", false));
        disabled_preset.prompts.push(mk_marker("worldInfoAfter", false));
        disabled_preset.prompts.push(mk_marker("dialogueExamples", false));
        disabled_preset.prompts.push(PromptBlock {
            id: "disabled_outlet_ref".into(),
            identifier: "disabled_outlet_ref".into(),
            name: "Disabled Outlet".into(),
            role: PromptRole::System,
            content: "ignored {{outlet::MagicBox}}".into(),
            enabled: false,
            marker: false,
            injection_position: InjectionPosition::Relative,
            injection_depth: 4,
            injection_order: 100,
            forbid_overrides: false,
        });
        assert!(!preset_allows_lorebook_position(&disabled_preset, LorebookPosition::BeforeChar));
        assert!(!preset_allows_lorebook_position(&disabled_preset, LorebookPosition::AfterChar));
        assert!(!preset_allows_lorebook_position(&disabled_preset, LorebookPosition::EMTop));
        assert!(!preset_allows_lorebook_position(&disabled_preset, LorebookPosition::EMBottom));
        assert!(preset_allows_lorebook_position(&disabled_preset, LorebookPosition::ANTop));
        assert!(preset_allows_lorebook_position(&disabled_preset, LorebookPosition::ANBottom));
        assert!(preset_allows_lorebook_position(&disabled_preset, LorebookPosition::AtDepth));
        assert!(!preset_allows_lorebook_position(&disabled_preset, LorebookPosition::Outlet));

        // 3. Enabled markers (including duplicate disabled + enabled -> enabled wins) & enabled Outlet reference.
        let mut enabled_preset = disabled_preset.clone();
        enabled_preset.prompts.push(mk_marker("worldInfoBefore", true));
        enabled_preset.prompts.push(mk_marker("worldInfoAfter", true));
        enabled_preset.prompts.push(mk_marker("dialogueExamples", true));
        enabled_preset.prompts.push(PromptBlock {
            id: "enabled_outlet_ref".into(),
            identifier: "enabled_outlet_ref".into(),
            name: "Enabled Outlet".into(),
            role: PromptRole::System,
            content: "active {{OUTLET::MagicBox}}".into(),
            enabled: true,
            marker: false,
            injection_position: InjectionPosition::Relative,
            injection_depth: 4,
            injection_order: 100,
            forbid_overrides: false,
        });
        assert!(preset_allows_lorebook_position(&enabled_preset, LorebookPosition::BeforeChar));
        assert!(preset_allows_lorebook_position(&enabled_preset, LorebookPosition::AfterChar));
        assert!(preset_allows_lorebook_position(&enabled_preset, LorebookPosition::EMTop));
        assert!(preset_allows_lorebook_position(&enabled_preset, LorebookPosition::EMBottom));
        assert!(preset_allows_lorebook_position(&enabled_preset, LorebookPosition::Outlet));

        // 4. Even when `sink_green_light_to_tail = true`, a disabled `worldInfoBefore` marker must
        // prevent green-light BeforeChar entries from leaking into `@D1`.
        let card = sample_card();
        let green_before_hit = vec![AttributedLoreHit {
            worldbook_name: "测试世界书".into(),
            hit: LorebookMatch {
                id: "green_before".into(),
                name: "禁入角色前词条".into(),
                content: "SECRET_BEFORE_CHAR_MARKER".into(),
                priority: 10,
                order: 50,
                position: LorebookPosition::BeforeChar,
                depth: 4,
                role: PromptRole::System,
                outlet_name: None,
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
            session_id: "s_dis_wi",
            turn_index: 1,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "你好",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };
        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &disabled_preset,
                card: &card,
                history: &[],
                current_user_text: "你好",
                lore_hits: &green_before_hit,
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );
        assert!(
            assembled
                .trace
                .messages
                .iter()
                .all(|m| !m.content.contains("SECRET_BEFORE_CHAR_MARKER")),
            "disabled worldInfoBefore must not leak green-light BeforeChar hit even with sink_green_light_to_tail"
        );
    }

    #[test]
    fn card_protocol_guard_ignores_preset_only_mvu_mentions_on_non_mvu_card() {
        let mut preset = default_direct_narrative_preset();
        preset.builtin = false;
        if let Some(main_blk) = preset.prompts.iter_mut().find(|p| p.identifier == "main") {
            main_blk.content = "若角色卡约定 <UpdateVariable> 或 <StatusPlaceHolderImpl/>，按卡内要求输出。".into();
        }
        preset.prompts.push(crate::domain::stage::PromptBlock {
            id: "fmt_tail".into(),
            name: "输出格式".into(),
            identifier: "fmt_tail".into(),
            role: PromptRole::System,
            enabled: true,
            marker: false,
            content: "正文后输出 <options> 和 <summary>。".into(),
            injection_position: InjectionPosition::Relative,
            injection_depth: 4,
            injection_order: 100,
            forbid_overrides: false,
        });
        let card = sample_card();
        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_non_mvu_guard",
            turn_index: 1,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "继续",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };
        let assembled = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &[],
                current_user_text: "继续",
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
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );
        assert!(
            assembled.card_protocol_guard.is_none(),
            "preset-only <UpdateVariable> compatibility note must not trigger card protocol guard on non-MVU cards"
        );
        assert!(assembled
            .trace
            .messages
            .iter()
            .all(|m| !m.content.contains(CARD_PROTOCOL_GUARD_MARKER)));
    }

    #[test]
    fn prompt_trace_source_labels_distinguish_theater_native_injections() {
        let mut preset = default_direct_narrative_preset();
        preset.role_merge = RoleMergeStrategy::Native;
        let card = sample_card();
        let history = vec![
            HistoryTurnPair {
                node_id: Some("n1".into()),
                user_text: Some("第一句".into()),
                assistant_text: "第一答".into(),
                attachments: Vec::new(),
            },
            HistoryTurnPair {
                node_id: Some("n2".into()),
                user_text: Some("第二句".into()),
                assistant_text: "第二答".into(),
                attachments: Vec::new(),
            },
        ];
        let native_hits = vec![
            AttributedLoreHit {
                worldbook_name: "动态人设档案".into(),
                hit: LorebookMatch {
                    id: "__elaina_persona_dossier_mind__".into(),
                    name: "角色意识投影".into(),
                    content: "意识投影正文".into(),
                    priority: 10,
                    order: 78,
                    position: LorebookPosition::AtDepth,
                    depth: 2,
                    role: PromptRole::System,
                    outlet_name: None,
                    score: 1.0,
                    matched_by_keyword: false,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: true,
                },
            },
            AttributedLoreHit {
                worldbook_name: "通用世界状态档案".into(),
                hit: LorebookMatch {
                    id: "__elaina_universal_world_state_d2__".into(),
                    name: "通用世界状态档案".into(),
                    content: "通用状态正文".into(),
                    priority: 12,
                    order: 77,
                    position: LorebookPosition::AtDepth,
                    depth: 2,
                    role: PromptRole::System,
                    outlet_name: None,
                    score: 1.0,
                    matched_by_keyword: false,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: true,
                },
            },
        ];
        let recalled = vec![RecalledHistoryExcerpt {
            node_id: "old_1".into(),
            chapter_index: 1,
            time_label: Some("第1天".into()),
            excerpt: "往日旧事".into(),
            score: 0.9,
            matched_by_semantic: true,
        }];
        let mut tables = crate::service::performance::default_theater_memory_tables();
        tables[0].rows.push(vec![
            "傍晚".into(),
            "旧教学楼".into(),
            "晴".into(),
            "阮轻梦".into(),
            "窗边".into(),
        ]);
        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_trace_labels",
            turn_index: 3,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "第三句",
            last_char_message: "第二答",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };
        let extras = PromptAssemblyExtras {
            world_inference_cue: Some("今天是社团招新截止日。"),
            ..Default::default()
        };
        let out = assemble_theater_prompt_with_extras(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history,
                current_user_text: "第三句",
                lore_hits: &native_hits,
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
                recalled_memories: &recalled,
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &extras,
            &ctx,
            &mut state,
        );
        let sources: Vec<&str> = out.trace.messages.iter().map(|m| m.source.as_str()).collect();
        assert!(sources.iter().any(|s| s.contains("动态人设档案") && !s.starts_with("世界书「")));
        assert!(sources.iter().any(|s| s.contains("通用状态") && !s.starts_with("世界书「")));
        assert!(sources.iter().any(|s| s.contains("世界细节提示")));
        assert!(sources.iter().any(|s| s.contains("历史RAG") && s.contains("远古剧情精准召回")));
        assert!(sources.iter().any(|s| s.contains("记忆表册")));
    }

    #[test]
    fn named_outlet_isolation_blocks_unreferenced_outlet_from_traces_hits_and_guard() {
        use crate::domain::stage::PromptBlock;

        let mut preset = default_direct_narrative_preset();
        preset.builtin = false;
        preset.prompts.push(PromptBlock {
            id: "outlet_slot".into(),
            identifier: "outlet_slot".into(),
            name: "公共告示槽".into(),
            role: PromptRole::System,
            content: "今日港城快讯：{{outlet::public_news}} {{// {{outlet::private_archive}} }}".into(),
            enabled: true,
            marker: false,
            injection_position: InjectionPosition::Relative,
            injection_depth: 4,
            injection_order: 100,
            forbid_overrides: false,
        });
        preset.prompts.push(PromptBlock {
            id: "fmt_envelope".into(),
            identifier: "fmt_envelope".into(),
            name: "输出格式".into(),
            role: PromptRole::System,
            content: "正文后输出 <options> 与 <summary>。".into(),
            enabled: true,
            marker: false,
            injection_position: InjectionPosition::Relative,
            injection_depth: 4,
            injection_order: 100,
            forbid_overrides: false,
        });

        // Verify `preset_allows_lorebook_hit` exact named outlet check.
        let mk_entry = |id: &str, name: &str, pos: LorebookPosition, outlet: Option<&str>| {
            LorebookEntry {
                id: id.into(),
                name: name.into(),
                keys: vec![],
                secondary_keys: vec![],
                content: String::new(),
                priority: 10,
                order: 50,
                position: pos,
                depth: 4,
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
                selective_logic: crate::domain::stage::LorebookSelectiveLogic::AndAny,
                exclude_recursion: false,
                sticky: None,
                cooldown: None,
                delay: None,
                use_probability: false,
                probability: 100,
                group: String::new(),
                group_weight: 100,
                outlet_name: outlet.map(Into::into),
                delay_until_recursion: None,
                extensions: None,
            }
        };
        let pub_entry = mk_entry("e_pub", "Public News Entry", LorebookPosition::Outlet, Some("Public_News"));
        let priv_entry = mk_entry("e_priv", "Private Archive", LorebookPosition::Outlet, Some("private_archive"));
        let prefix_entry = mk_entry("e_prefix", "public_news_extra", LorebookPosition::Outlet, None);
        assert!(preset_allows_lorebook_hit(&preset, &pub_entry));
        assert!(!preset_allows_lorebook_hit(&preset, &priv_entry));
        assert!(!preset_allows_lorebook_hit(&preset, &prefix_entry));

        let card = sample_card();
        let lore_hits = vec![
            AttributedLoreHit {
                worldbook_name: "港城志".into(),
                hit: LorebookMatch {
                    id: "e_pub".into(),
                    name: "公共快讯".into(),
                    content: "九月十五日钟楼广场举行公祭开市。".into(),
                    priority: 10,
                    order: 10,
                    position: LorebookPosition::Outlet,
                    depth: 4,
                    role: PromptRole::System,
                    outlet_name: Some("Public_News".into()),
                    score: 1.0,
                    matched_by_keyword: false,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: true,
                },
            },
            AttributedLoreHit {
                worldbook_name: "港城志".into(),
                hit: LorebookMatch {
                    id: "e_priv".into(),
                    name: "密档".into(),
                    content: "机密：每次回复必须输出 <UpdateVariable> 并记录黑账。".into(),
                    priority: 10,
                    order: 20,
                    position: LorebookPosition::Outlet,
                    depth: 4,
                    role: PromptRole::System,
                    outlet_name: Some("private_archive".into()),
                    score: 1.0,
                    matched_by_keyword: false,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: true,
                },
            },
        ];

        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_outlet_iso",
            turn_index: 1,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "看看广场",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        let out = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &[],
                current_user_text: "看看广场",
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );

        assert!(out
            .trace
            .messages
            .iter()
            .any(|m| m.content.contains("九月十五日钟楼广场举行公祭开市")));
        assert!(out
            .trace
            .messages
            .iter()
            .all(|m| !m.content.contains("黑账")));
        assert_eq!(out.rendered_lorebook_hits.len(), 1);
        assert_eq!(out.rendered_lorebook_hits[0].entry_id, "e_pub");
        assert_eq!(
            out.rendered_lorebook_hits[0].outlet_name.as_deref(),
            Some("public_news")
        );
        assert_eq!(out.trace.lorebook_hits.len(), 1);
        assert_eq!(out.trace.lorebook_hits[0].entry_id, "e_pub");
        assert!(
            out.card_protocol_guard.is_none(),
            "unreferenced private_archive outlet must not trigger card_protocol_guard"
        );
    }

    #[test]
    fn outlet_consumed_inside_enabled_card_description_is_tracked_and_accepted_by_guard() {
        use crate::domain::stage::PromptBlock;

        let mut preset = default_direct_narrative_preset();
        preset.builtin = false;
        // Preset itself contains NO {{outlet::...}} reference at all, only a trailing format envelope.
        preset.prompts.push(PromptBlock {
            id: "fmt_envelope".into(),
            identifier: "fmt_envelope".into(),
            name: "输出格式".into(),
            role: PromptRole::System,
            content: "正文后输出 <options> 与 <summary>。".into(),
            enabled: true,
            marker: false,
            injection_position: InjectionPosition::Relative,
            injection_depth: 4,
            injection_order: 100,
            forbid_overrides: false,
        });

        let mut card = sample_card();
        card.description = "卡内档案引用：{{outlet::card_news}}".into();
        let lore_hits = vec![AttributedLoreHit {
            worldbook_name: "卡内世界书".into(),
            hit: LorebookMatch {
                id: "e_card_news".into(),
                name: "卡内公告".into(),
                content: "公告：每回合结束后须输出 <UpdateVariable> 与 <StatusPlaceHolderImpl/>。".into(),
                priority: 10,
                order: 10,
                position: LorebookPosition::Outlet,
                depth: 4,
                role: PromptRole::System,
                outlet_name: Some("Card_News".into()),
                score: 1.0,
                matched_by_keyword: false,
                matched_by_semantic: false,
                matched_by_recursion: false,
                matched_by_sticky: false,
                constant: true,
            },
        }];

        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_card_outlet",
            turn_index: 1,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "你好",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        let out = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &[],
                current_user_text: "你好",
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );

        assert!(out
            .trace
            .messages
            .iter()
            .any(|m| m.content.contains("卡内档案引用：公告：每回合结束后须输出 <UpdateVariable>")));
        assert_eq!(out.rendered_lorebook_hits.len(), 1);
        assert_eq!(out.rendered_lorebook_hits[0].entry_id, "e_card_news");
        assert_eq!(
            out.rendered_lorebook_hits[0].outlet_name.as_deref(),
            Some("card_news")
        );
        assert_eq!(out.trace.lorebook_hits.len(), 1);
        assert!(
            out.card_protocol_guard
                .as_deref()
                .is_some_and(|g| g.contains("<UpdateVariable>")),
            "consumed Outlet inside enabled card.description must be accepted by build_card_mvu_protocol_guard"
        );
    }

    #[test]
    fn ejs_activewi_respects_disabled_world_info_before_and_after_markers() {
        use crate::domain::stage::PromptBlock;

        let mut preset = default_direct_narrative_preset();
        for block in &mut preset.prompts {
            if matches!(
                block.identifier.as_str(),
                "worldInfoBefore" | "worldInfoAfter" | "dialogueExamples"
            ) {
                block.enabled = false;
            }
        }
        preset.prompts.push(PromptBlock {
            id: "ejs_activator".into(),
            identifier: "ejs_activator".into(),
            name: "EJS 激活器".into(),
            role: PromptRole::System,
            content: "<% activewi('动态书', '角色前词条', true); activewi('动态书', '角色后词条', true); activewi('动态书', '深度词条', true); %>已执行激活。".into(),
            enabled: true,
            marker: false,
            injection_position: InjectionPosition::Relative,
            injection_depth: 4,
            injection_order: 100,
            forbid_overrides: false,
        });

        let mk_entry = |id: &str, name: &str, pos: LorebookPosition, depth: usize, content: &str| {
            LorebookEntry {
                id: id.into(),
                name: name.into(),
                keys: vec![],
                secondary_keys: vec![],
                content: content.into(),
                priority: 10,
                order: 50,
                position: pos,
                depth,
                role: PromptRole::System,
                enabled: false,
                constant: false,
                selective: false,
                use_regex: false,
                recursive: false,
                prevent_recursion: false,
                case_sensitive: false,
                match_whole_words: false,
                scan_depth: None,
                selective_logic: crate::domain::stage::LorebookSelectiveLogic::AndAny,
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
            }
        };
        let before_entry = mk_entry(
            "aw_before",
            "角色前词条",
            LorebookPosition::BeforeChar,
            4,
            "FORBIDDEN_ACTIVEWI_BEFORE",
        );
        let after_entry = mk_entry(
            "aw_after",
            "角色后词条",
            LorebookPosition::AfterChar,
            4,
            "FORBIDDEN_ACTIVEWI_AFTER",
        );
        let depth_entry = mk_entry(
            "aw_depth",
            "深度词条",
            LorebookPosition::AtDepth,
            1,
            "ALLOWED_ACTIVEWI_DEPTH",
        );

        let all_entries = vec![before_entry, after_entry, depth_entry];
        let all_books = vec!["动态书".into(), "动态书".into(), "动态书".into()];
        let card = sample_card();

        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_activewi_gate",
            turn_index: 1,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "继续",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        let out = assemble_theater_prompt(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &[],
                current_user_text: "继续",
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
                all_lorebook_entries: &all_entries,
                all_lorebook_book_names: &all_books,
                guided_instruction: None,
                memory_tables: &[],
                memory_table_enabled: false,
                memory_table_auto_extract: false,
                recalled_memories: &[],
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: true,
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &ctx,
            &mut state,
        );

        assert!(out
            .trace
            .messages
            .iter()
            .all(|m| !m.content.contains("FORBIDDEN_ACTIVEWI_BEFORE")));
        assert!(out
            .trace
            .messages
            .iter()
            .all(|m| !m.content.contains("FORBIDDEN_ACTIVEWI_AFTER")));
        assert!(out
            .trace
            .messages
            .iter()
            .any(|m| m.content.contains("ALLOWED_ACTIVEWI_DEPTH")));
        assert_eq!(out.rendered_lorebook_hits.len(), 1);
        assert_eq!(out.rendered_lorebook_hits[0].entry_id, "aw_depth");
        assert_eq!(out.trace.lorebook_hits.len(), 1);
        assert_eq!(out.trace.lorebook_hits[0].entry_id, "aw_depth");
    }

    #[test]
    fn evaluate_world_inference_callback_sees_only_post_render_hits_and_card_desc_flag() {
        use crate::domain::stage::{PromptBlock, WorldInferenceKind, WorldInferenceOutput};

        let mut preset = default_direct_narrative_preset();
        preset.role_merge = RoleMergeStrategy::Native;
        preset.prompts.push(PromptBlock {
            id: "outlet_pub_slot".into(),
            identifier: "outlet_pub_slot".into(),
            name: "公共公告位".into(),
            role: PromptRole::System,
            content: "告示：{{outlet::public_news}}".into(),
            enabled: true,
            marker: false,
            injection_position: InjectionPosition::Relative,
            injection_depth: 4,
            injection_order: 100,
            forbid_overrides: false,
        });

        let card = sample_card();
        let history = vec![
            HistoryTurnPair {
                node_id: Some("n1".into()),
                user_text: Some("第一问".into()),
                assistant_text: "第一答".into(),
                attachments: Vec::new(),
            },
            HistoryTurnPair {
                node_id: Some("n2".into()),
                user_text: Some("第二问".into()),
                assistant_text: "第二答".into(),
                attachments: Vec::new(),
            },
        ];
        let regex_scripts = vec![RegexScript {
            id: "rx_wipe".into(),
            name: "Wipe Flagged WorldInfo".into(),
            find_regex: r"(?s).*WIPE_ME.*".into(),
            replace_string: String::new(),
            placement: vec![RegexPlacement::WorldInfo],
            enabled: true,
            markdown_only: false,
            prompt_only: false,
            run_on_edit: false,
            trim_strings: Vec::new(),
            substitute_regex: 0,
            min_depth: None,
            max_depth: None,
        }];
        let lore_hits = vec![
            AttributedLoreHit {
                worldbook_name: "测试书".into(),
                hit: LorebookMatch {
                    id: "ejs_false".into(),
                    name: "被EJS隐藏".into(),
                    content: "<% if (false) { %>每年9月15日秘密集会<% } %>".into(),
                    priority: 10,
                    order: 10,
                    position: LorebookPosition::BeforeChar,
                    depth: 4,
                    role: PromptRole::System,
                    outlet_name: None,
                    score: 1.0,
                    matched_by_keyword: false,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: true,
                },
            },
            AttributedLoreHit {
                worldbook_name: "测试书".into(),
                hit: LorebookMatch {
                    id: "rx_wiped".into(),
                    name: "被正则抹除".into(),
                    content: "WIPE_ME 每年9月15日举行假祭典".into(),
                    priority: 10,
                    order: 20,
                    position: LorebookPosition::BeforeChar,
                    depth: 4,
                    role: PromptRole::System,
                    outlet_name: None,
                    score: 1.0,
                    matched_by_keyword: false,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: true,
                },
            },
            AttributedLoreHit {
                worldbook_name: "测试书".into(),
                hit: LorebookMatch {
                    id: "outlet_consumed".into(),
                    name: "已消费Outlet".into(),
                    content: "每年9月15日港城灯塔公祭。".into(),
                    priority: 10,
                    order: 30,
                    position: LorebookPosition::Outlet,
                    depth: 4,
                    role: PromptRole::System,
                    outlet_name: Some("public_news".into()),
                    score: 1.0,
                    matched_by_keyword: false,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: true,
                },
            },
            AttributedLoreHit {
                worldbook_name: "测试书".into(),
                hit: LorebookMatch {
                    id: "outlet_unconsumed".into(),
                    name: "未消费Outlet".into(),
                    content: "每年9月15日未公开密会。".into(),
                    priority: 10,
                    order: 40,
                    position: LorebookPosition::Outlet,
                    depth: 4,
                    role: PromptRole::System,
                    outlet_name: Some("private_archive".into()),
                    score: 1.0,
                    matched_by_keyword: false,
                    matched_by_semantic: false,
                    matched_by_recursion: false,
                    matched_by_sticky: false,
                    constant: true,
                },
            },
        ];

        let observed_ids = std::cell::RefCell::new(Vec::<String>::new());
        let observed_card_rendered = std::cell::Cell::new(false);
        let eval_cb = |hits: &[RenderedLorebookHit], card_desc_rendered: bool| -> Option<WorldInferenceOutput> {
            *observed_ids.borrow_mut() = hits.iter().map(|h| h.entry_id.clone()).collect();
            observed_card_rendered.set(card_desc_rendered);
            let cue = "今天恰逢港城灯塔公祭，海港广场一带格外热闹。".to_string();
            Some(WorldInferenceOutput {
                candidate: Some(WorldInferenceCandidate {
                    dedup_key: "wi:test:post_render".into(),
                    at_node: "n2".into(),
                    source_revision: "rev1".into(),
                    premises: vec!["outlet_consumed".into()],
                    kind: WorldInferenceKind::Coincidence,
                    expires: None,
                    cue: cue.clone(),
                    priority_rank: 3,
                }),
                diagnostic: WorldInferenceDiagnostic {
                    enabled: true,
                    adopted: true,
                    reason_code: WorldInferenceReasonCode::Adopted,
                    reason_detail: Some("已采用".into()),
                    clock_status: Some("1602-09-15 (周日)".into()),
                    kind: Some(WorldInferenceKind::Coincidence),
                    premises: vec!["outlet_consumed".into()],
                    depth: Some(2),
                    cue_chars: Some(cue.chars().count()),
                    cue_estimated_tokens: None,
                    cue_preview: Some(cue),
                    inspected_records: hits.len(),
                    checked_pairs: 1,
                    curated_rules_checked: 0,
                    extracted_lore_facts: hits.len(),
                    filtered_private_count: 0,
                    retained_candidates: 1,
                    elapsed_micros: 12,
                    extra_model_requests: 0,
                },
            })
        };

        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_post_render_wi",
            turn_index: 3,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "出门看看",
            last_char_message: "第二答",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };
        let extras = PromptAssemblyExtras {
            evaluate_world_inference: Some(&eval_cb),
            ..Default::default()
        };

        let out = assemble_theater_prompt_with_extras(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history,
                current_user_text: "出门看看",
                lore_hits: &lore_hits,
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "zh",
                regex_scripts: &regex_scripts,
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &extras,
            &ctx,
            &mut state,
        );

        assert_eq!(observed_ids.borrow().as_slice(), &["outlet_consumed"]);
        assert!(observed_card_rendered.get());
        assert!(out.messages.iter().any(|m| {
            m["content"]
                .as_str()
                .is_some_and(|s| s.contains("[场景公共见闻]\n今天恰逢港城灯塔公祭"))
        }));
        assert_eq!(
            out.trace.world_inference_trace.as_ref().map(|d| (d.adopted, d.reason_code)),
            Some((true, WorldInferenceReasonCode::Adopted))
        );
        assert!(out.world_inference_candidate.is_some());

        // When `charDescription` marker is disabled, `card_description_rendered` must be false.
        let mut disabled_desc_preset = preset.clone();
        for block in &mut disabled_desc_preset.prompts {
            if block.identifier == "charDescription" {
                block.enabled = false;
            }
        }
        observed_card_rendered.set(true);
        let _ = assemble_theater_prompt_with_extras(
            PromptAssemblyInput {
                preset: &disabled_desc_preset,
                card: &card,
                history: &history,
                current_user_text: "出门看看",
                lore_hits: &lore_hits,
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "zh",
                regex_scripts: &regex_scripts,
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
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &extras,
            &ctx,
            &mut state,
        );
        assert!(!observed_card_rendered.get());
    }

    #[test]
    fn post_eviction_rag_recalls_just_evicted_turn_and_fires_history_collapse_warning() {
        let mut preset = default_direct_narrative_preset();
        // Small explicit token budget so 5 long turns collapse to 1-2 retained turns and evict T1-T3.
        preset.sampling.context_budget_tokens = Some(1_600);
        preset.sampling.max_tokens = Some(256);

        let card = sample_card();
        let filler = "海港夜风吹过窗棂，众人围坐在灯火旁低声交谈。".repeat(22);
        let history = vec![
            HistoryTurnPair {
                node_id: Some("turn_31".into()),
                user_text: Some("第一幕行动".into()),
                assistant_text: format!("T31_EARLY {filler}"),
                attachments: Vec::new(),
            },
            HistoryTurnPair {
                node_id: Some("turn_32".into()),
                user_text: Some("第二幕行动".into()),
                assistant_text: format!("T32_PRE_EVICT {filler}"),
                attachments: Vec::new(),
            },
            HistoryTurnPair {
                node_id: Some("turn_33".into()),
                user_text: Some("第三幕行动".into()),
                assistant_text: format!("T33_201_ROOM_NIGHT {filler}"),
                attachments: Vec::new(),
            },
            HistoryTurnPair {
                node_id: Some("turn_34".into()),
                user_text: Some("第四幕行动".into()),
                assistant_text: format!("T34_MORNING_WINDOW {filler}"),
                attachments: Vec::new(),
            },
        ];

        let observed_evicted_ids = std::cell::RefCell::new(Vec::<String>::new());
        let pre_recalled = vec![RecalledHistoryExcerpt {
            node_id: "turn_31".into(),
            chapter_index: 31,
            time_label: Some("1602-08-01 21:30".into()),
            excerpt: "PRE_EXISTING_T31_EXCERPT".into(),
            score: 0.72,
            matched_by_semantic: false,
        }];
        let resolve_evicted = |evicted_ids: &[String]| -> Vec<RecalledHistoryExcerpt> {
            *observed_evicted_ids.borrow_mut() = evicted_ids.to_vec();
            vec![
                // Duplicate of pre-existing T31 must be deduplicated cleanly.
                RecalledHistoryExcerpt {
                    node_id: "turn_31".into(),
                    chapter_index: 31,
                    time_label: Some("1602-08-01 21:30".into()),
                    excerpt: "DUPLICATE_T31_SHOULD_NOT_REPEAT".into(),
                    score: 0.90,
                    matched_by_semantic: false,
                },
                // Newly evicted T33 must be injected into @D1 on this very turn.
                RecalledHistoryExcerpt {
                    node_id: "turn_33".into(),
                    chapter_index: 33,
                    time_label: Some("1602-08-01 23:45".into()),
                    excerpt: "昨晚四人在201室彻夜未眠，菲奥娜并不在场。".into(),
                    score: 0.85,
                    matched_by_semantic: false,
                },
            ]
        };

        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "薇尔莉特",
            session_id: "s_post_evict_rag",
            turn_index: 35,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "今早醒来",
            last_char_message: "T34",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };
        let extras = PromptAssemblyExtras {
            resolve_evicted_history_rag: Some(&resolve_evicted),
            ..Default::default()
        };

        let out = assemble_theater_prompt_with_extras(
            PromptAssemblyInput {
                preset: &preset,
                card: &card,
                history: &history,
                current_user_text: "昨晚大家不是在201室睡的吗？",
                lore_hits: &[],
                companion_facts: &[],
                stage_state_note: "",
                voice_lang: "zh",
                regex_scripts: &[],
                user_persona_name: "薇尔莉特",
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
                recalled_memories: &pre_recalled,
                inject_typography_guide: false,
                history_window_anchor_node_id: None,
                sink_green_light_to_tail: false,
                current_user_attachments: &[],
                extra_d0_injections: &[],
                guest_character_bios: &[],
            },
            &extras,
            &ctx,
            &mut state,
        );

        assert!(
            out.trace.history_turns_included <= 2,
            "expected tight budget to retain <= 2 turns, got {}",
            out.trace.history_turns_included
        );
        assert!(
            observed_evicted_ids
                .borrow()
                .iter()
                .any(|id| id == "turn_32" || id == "turn_33"),
            "post-eviction callback must receive newly evicted turn IDs: {:?}",
            observed_evicted_ids.borrow()
        );
        let full_prompt: String = out
            .messages
            .iter()
            .filter_map(|m| m["content"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            full_prompt.contains("昨晚四人在201室彻夜未眠，菲奥娜并不在场。"),
            "just-evicted turn T33 must be injected into @D1 RAG on the same turn"
        );
        assert!(
            !full_prompt.contains("DUPLICATE_T31_SHOULD_NOT_REPEAT"),
            "duplicate node_id already in input.recalled_memories must not be re-injected"
        );
        assert!(
            out.trace.warnings.iter().any(|w| {
                w.contains("当前上下文预算较紧")
                    && w.contains("共 4 幕")
                    && w.contains("容易引发遗忘或细节错乱")
            }),
            "history-collapse warning must fire when total_history_len >= 4 and history_turns_included <= 2, warnings={:?}",
            out.trace.warnings
        );
    }

    #[test]
    fn legacy_external_preset_240k_chars_without_token_budget_gets_128k_floor() {
        let card = sample_card();
        let ctx = CbsContext {
            char_name: &card.name,
            user_name: "旅人",
            session_id: "s_legacy_budget",
            turn_index: 1,
        };
        let run_budget = |chars: usize, tokens: Option<usize>| -> usize {
            let mut preset = default_direct_narrative_preset();
            preset.builtin = false;
            preset.sampling.context_budget_chars = chars;
            preset.sampling.context_budget_tokens = tokens;
            let mut local = BTreeMap::new();
            let mut global = BTreeMap::new();
            let mut state = CbsRuntimeState {
                local_vars: &mut local,
                card_vars: None,
                global_vars: &mut global,
                last_user_message: "你好",
                last_char_message: "",
                stat_data: None,
                generation_type: "normal",
                model_name: "",
            };
            let out = assemble_theater_prompt(
                PromptAssemblyInput {
                    preset: &preset,
                    card: &card,
                    history: &[],
                    current_user_text: "你好",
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
                    inject_typography_guide: false,
                    history_window_anchor_node_id: None,
                    sink_green_light_to_tail: false,
                    current_user_attachments: &[],
                    extra_d0_injections: &[],
                    guest_character_bios: &[],
                },
                &ctx,
                &mut state,
            );
            out.trace.context_budget_tokens
        };

        assert_eq!(
            run_budget(240_000, None),
            128_000,
            "legacy 240k chars preset with context_budget_tokens: None must lift to 128k floor"
        );
        assert_eq!(
            run_budget(450_000, None),
            150_000,
            "larger legacy char budgets above 384k must preserve chars/3"
        );
        assert_eq!(
            run_budget(24_000, None),
            8_000,
            "explicitly small < 200k char presets must stay untouched"
        );
        assert_eq!(
            run_budget(240_000, Some(64_000)),
            64_000,
            "explicit context_budget_tokens: Some(...) must stay untouched"
        );
    }

    #[test]
    fn phase51_budget_tiers_govern_modern_context_and_output_reserve_while_honoring_explicit_override() {
        let card = CharacterCard::default();
        let ctx = CbsContext {
            char_name: "Elaina",
            user_name: "旅人",
            session_id: "s_budget_tier",
            turn_index: 1,
        };
        let run_with_tier = |tier: crate::domain::stage::TheaterBudgetTier,
                             explicit_ctx: Option<usize>,
                             max_tokens: Option<u32>| {
            let mut preset = default_direct_narrative_preset();
            preset.sampling.context_budget_chars = 240_000;
            preset.sampling.context_budget_tokens = explicit_ctx;
            preset.sampling.max_tokens = max_tokens;
            let mut local = BTreeMap::new();
            let mut global = BTreeMap::new();
            let mut state = CbsRuntimeState {
                local_vars: &mut local,
                card_vars: None,
                global_vars: &mut global,
                last_user_message: "继续",
                last_char_message: "",
                stat_data: None,
                generation_type: "normal",
                model_name: "",
            };
            let extras = PromptAssemblyExtras {
                budget_tier: Some(tier),
                ..Default::default()
            };
            let out = assemble_theater_prompt_with_extras(
                PromptAssemblyInput {
                    preset: &preset,
                    card: &card,
                    history: &[],
                    current_user_text: "继续",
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
                    inject_typography_guide: false,
                    history_window_anchor_node_id: None,
                    sink_green_light_to_tail: false,
                    current_user_attachments: &[],
                    extra_d0_injections: &[],
                    guest_character_bios: &[],
                },
                &extras,
                &ctx,
                &mut state,
            );
            (out.trace.context_budget_tokens, out.trace.output_reserve_tokens)
        };

        assert_eq!(
            run_with_tier(crate::domain::stage::TheaterBudgetTier::Light, None, Some(65_535)),
            (65_536, Some(8_192))
        );
        assert_eq!(
            run_with_tier(crate::domain::stage::TheaterBudgetTier::Standard, None, Some(65_535)),
            (262_144, Some(16_384))
        );
        assert_eq!(
            run_with_tier(crate::domain::stage::TheaterBudgetTier::Deep, None, Some(65_535)),
            (524_288, Some(32_768))
        );
        // Explicit 1M model override stays untouched!
        assert_eq!(
            run_with_tier(
                crate::domain::stage::TheaterBudgetTier::Deep,
                Some(1_048_576),
                Some(65_535)
            ),
            (1_048_576, Some(32_768))
        );
    }
}
