//! Single-source-of-truth LLM & relay output sanitizer for Elaina Theater.
//!
//! Centralizes:
//! - DeepSeek DSML tag/parameter cleanup (preserving narrative prose when wrapped inside
//!   `<｜DSML｜invoke name="game_content">` / narrative parameters while stripping metadata/JSON blocks).
//! - Qwen/OpenAI/Claude leaked tool-call & stop-token stripping (`<tool_call>`, `<function_calls>`,
//!   `<antml:...>`, `<|im_end|>`, `<|eot_id|>`, `<|end_of_text|>`, `<|endoftext|>`, `</s>`).
//! - Orphan leading `...reasoning...</think>` recovery (when assistant prefill stripped `<think>`).
//! - Proxy/relay empty-response card, HTML error page, and raw JSON error envelope detection.
//! - Stateful `StreamSanitizer` with partial-tag tail buffering so raw protocol prefixes never flash.

use std::sync::LazyLock;

use regex::Regex;

use crate::service::performance::memory_table::strip_memory_table_tags;
use crate::service::performance::mvu_engine::strip_mvu_tags_for_display_and_history;
use crate::service::performance::prompt_assembler::{
    extract_thinking_blocks, recover_escaped_body_from_thinking_wrapper,
    strip_status_blocks_for_prompt,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SanitizeProfile {
    /// Incremental streaming display preview: strips protocol/tool/stop/thinking/MVU/control tags
    /// and trims incomplete trailing protocol prefixes.
    MainTurnStream,
    /// Completed main story turn before commit: detects proxy errors, strips leaked model/tool/stop
    /// protocol wrappers, recovers orphan `</think>` & escaped thinking bodies, and extracts thinking
    /// while preserving `<UpdateVariable>`, `<MemoryTableUpdate>`, `<stage>`, `<sparks>`, `<options>`
    /// for downstream commit parsers.
    MainTurnCommit,
    /// Historical context fed back to the LLM: strips protocol/tool/stop/thinking plus MVU/memory
    /// control blocks.
    HistoryContext,
    /// Plain-text sidecars (persona_analyzer, summary, chronicle, impersonate, cg_prompt, workshop):
    /// strict proxy HTML/JSON error rejection + thinking/protocol stripping.
    SidecarPlainText,
    /// Structured sidecars (memory_tables, sparks, visual_dna, chatu8): strict proxy HTML/JSON error
    /// rejection + protocol/thinking stripping while keeping structured JSON/XML bodies intact.
    SidecarStructured,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyErrorKind {
    RelayEmptyCard,
    HtmlErrorPage,
    JsonErrorEnvelope,
}

impl ProxyErrorKind {
    pub fn user_message(self) -> &'static str {
        match self {
            Self::RelayEmptyCard => {
                "上游模型返回空响应（中转站返回了空响应提示卡片），已自动拦截，请重试或切换模型。"
            }
            Self::HtmlErrorPage => {
                "上游中转站返回了错误网页（HTML/CSS 错误页），已自动拦截，请稍后重试或切换渠道。"
            }
            Self::JsonErrorEnvelope => {
                "上游中转站返回了原始 JSON 错误响应而非正文内容，已自动拦截，请检查 API 额度或切换模型。"
            }
        }
    }

    pub fn sidecar_message(self) -> &'static str {
        match self {
            Self::RelayEmptyCard => {
                "上游模型返回空响应（中转站返回了空响应提示卡片），已自动拦截并保留原有档案。建议在「设置 & 模板」切换不易空回的副模型。"
            }
            Self::HtmlErrorPage => {
                "模型返回了原始 HTML/CSS 片段而非纯文本人设档案（常见于中转站错误页或拦截提示），已自动拦截并保留原有档案。"
            }
            Self::JsonErrorEnvelope => {
                "上游中转站返回了原始 JSON 错误响应，已自动拦截并保留原有档案。"
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SanitizedOutput {
    pub clean_text: String,
    pub thinking: Option<String>,
    pub proxy_error: Option<ProxyErrorKind>,
    pub stripped_artifacts: Vec<&'static str>,
}

static DSML_PARAM_PAIRED_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?is)<[｜|]\s*DSML\s*[｜|]\s*parameter\b([^>\r\n]*)>([\s\S]*?)</[｜|]\s*DSML\s*[｜|]\s*parameter\s*>",
    )
    .expect("valid dsml param paired regex")
});

static DSML_SHELL_TAG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)</?[｜|]\s*DSML\s*[｜|][^>\r\n]*>").expect("valid dsml shell regex")
});

static DSML_OPEN_UNCLOSED_TAIL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<[｜|]\s*DSML[^>\r\n]*$").expect("valid dsml unclosed tail regex")
});

static TOOL_CALL_PAIRED_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<tool_call\b[^>]*>[\s\S]*?</tool_call\s*>")
        .expect("valid tool_call paired regex")
});

static TOOL_CALL_OPEN_TAIL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<tool_call\b[^>]*>[\s\S]*$").expect("valid tool_call open tail regex")
});

static FUNCTION_CALLS_PAIRED_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<function_calls\b[^>]*>[\s\S]*?</function_calls\s*>")
        .expect("valid function_calls paired regex")
});

static FUNCTION_CALLS_OPEN_TAIL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<function_calls\b[^>]*>[\s\S]*$")
        .expect("valid function_calls open tail regex")
});

static ANTML_OPEN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<(antml:[a-zA-Z0-9_-]+)(?:\s[^>]*)?>").expect("valid antml open regex")
});

static ANTML_STRAY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)</?antml:[a-zA-Z0-9_-]+(?:\s[^>]*)?/?>").expect("valid antml stray regex")
});

static STOP_TOKENS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)<\|(?:im_end|im_start|eot_id|end_of_text|begin_of_text|endoftext|end)\|>",
    )
    .expect("valid stop tokens regex")
});

static STAGE_TAG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<stage\b[^>]*(?:/>|>[\s\S]*?</stage>)").expect("valid stage re")
});

static SPARKS_TAG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<sparks\b[^>]*>[\s\S]*?</sparks>").expect("valid sparks re")
});

static LEADING_HTML_COMMENT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)^(?:\s*<!--[\s\S]*?-->\s*)+").expect("valid leading html comment re")
});

static ORPHAN_CLOSE_THINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)</(?:think_nya~?|report_nya~?|thinking|thought|think)>")
        .expect("valid orphan close think re")
});

static ANY_OPEN_THINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<(?:think_nya~?|report_nya~?|thinking|thought|think)(?:\s[^>]*)?>")
        .expect("valid any open think re")
});

static HTML_ERROR_STATUS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:\b(?:500|502|503|504|429|403|401|520|521|522|524)\b|bad gateway|service unavailable|gateway time-?out|cloudflare|just a moment|access denied|attention required|nginx/|openresty|error code|internal server error)",
    )
    .expect("valid html error status regex")
});

fn push_artifact(artifacts: &mut Vec<&'static str>, label: &'static str) {
    if !artifacts.contains(&label) {
        artifacts.push(label);
    }
}

static AUX_NYA_BLOCK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?is)<summary_nya~?\b[^>]*>[\s\S]*?</summary_nya~?\s*>|<after_nya~?\b[^>]*>[\s\S]*?</after_nya~?\s*>|<chat_nya~?\b[^>]*>[\s\S]*?</chat_nya~?\s*>|<comment_nya~?\b[^>]*>[\s\S]*?</comment_nya~?\s*>",
    )
    .expect("valid aux nya block regex")
});

fn is_auxiliary_dsml_parameter(attrs: &str) -> bool {
    let lower_attrs = attrs.to_ascii_lowercase();
    let aux_prefixes = [
        "think",
        "thought",
        "reasoning",
        "analysis",
        "plan",
        "cot",
        "summary",
        "recap",
        "report",
        "after",
        "chat_nya",
        "comment",
        "ooc",
        "author_note",
        "meta",
        "status",
        "stat_data",
        "variable",
        "update_variable",
        "json_patch",
        "memory",
        "option",
        "spark",
        "choice",
        "mood",
        "emotion",
        "camera",
        "scene",
        "lighting",
        "bgm",
    ];
    for prefix in aux_prefixes {
        if lower_attrs.contains(&format!("name=\"{prefix}"))
            || lower_attrs.contains(&format!("name='{prefix}"))
        {
            return true;
        }
    }
    false
}

fn is_narrative_dsml_parameter(attrs: &str, inner: &str) -> bool {
    let lower_attrs = attrs.to_ascii_lowercase();
    let narrative_names = [
        "game_content",
        "game",
        "story_body",
        "story",
        "content",
        "prose",
        "text",
        "reply",
        "narrative",
        "message",
        "body",
        "output",
        "response",
        "正文",
        "剧情",
    ];
    if narrative_names.iter().any(|name| {
        lower_attrs.contains(&format!("name=\"{name}\""))
            || lower_attrs.contains(&format!("name='{name}'"))
    }) {
        return true;
    }
    if is_auxiliary_dsml_parameter(attrs) {
        return false;
    }

    let trimmed = inner.trim();
    if trimmed.is_empty() {
        return false;
    }
    // Metadata / JSON / scalar values should be stripped; long natural prose is preserved.
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        return false;
    }
    let char_count = trimmed.chars().count();
    let has_cjk_or_sentence = trimmed
        .chars()
        .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c) || matches!(c, '。' | '！' | '？' | '「' | '“'));
    char_count >= 40 && (has_cjk_or_sentence || trimmed.contains('\n'))
}

fn strip_dsml_artifacts(
    input: &str,
    streaming: bool,
    artifacts: &mut Vec<&'static str>,
) -> String {
    if !input.to_ascii_lowercase().contains("dsml") {
        return input.to_string();
    }
    let mut out = input.to_string();
    if DSML_PARAM_PAIRED_RE.is_match(&out) {
        out = DSML_PARAM_PAIRED_RE
            .replace_all(&out, |caps: &regex::Captures<'_>| {
                let attrs = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                let inner = caps.get(2).map(|m| m.as_str()).unwrap_or("");
                if is_narrative_dsml_parameter(attrs, inner) {
                    inner.to_string()
                } else {
                    String::new()
                }
            })
            .into_owned();
        push_artifact(artifacts, "dsml");
    }
    if DSML_SHELL_TAG_RE.is_match(&out) {
        out = DSML_SHELL_TAG_RE.replace_all(&out, "").into_owned();
        push_artifact(artifacts, "dsml");
    }
    if streaming && DSML_OPEN_UNCLOSED_TAIL_RE.is_match(&out) {
        out = DSML_OPEN_UNCLOSED_TAIL_RE.replace_all(&out, "").into_owned();
        push_artifact(artifacts, "dsml");
    }
    out
}

fn find_matching_close_tag_ci(text: &str, search_from: usize, tag_name: &str) -> Option<usize> {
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
                return Some(cursor + 1);
            }
        }
        pos = open_close + 2;
    }
    None
}

fn strip_antml_blocks(
    input: &str,
    streaming: bool,
    artifacts: &mut Vec<&'static str>,
) -> String {
    if !input.contains("antml:") && !input.contains("ANTML:") {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;
    let mut changed = false;

    while cursor < input.len() {
        let Some(caps) = ANTML_OPEN_RE.captures(&input[cursor..]) else {
            out.push_str(&input[cursor..]);
            break;
        };
        let whole = caps.get(0).unwrap();
        let tag_name = caps.get(1).unwrap().as_str();
        let start = cursor + whole.start();
        let body_start = cursor + whole.end();
        out.push_str(&input[cursor..start]);

        if let Some(block_end) = find_matching_close_tag_ci(input, body_start, tag_name) {
            changed = true;
            cursor = block_end;
        } else if streaming {
            changed = true;
            break;
        } else {
            changed = true;
            cursor = body_start;
        }
    }

    if ANTML_STRAY_RE.is_match(&out) {
        out = ANTML_STRAY_RE.replace_all(&out, "").into_owned();
        changed = true;
    }
    if changed {
        push_artifact(artifacts, "antml");
    }
    out
}

fn strip_model_protocol_artifacts(
    input: &str,
    streaming: bool,
    artifacts: &mut Vec<&'static str>,
) -> String {
    let mut out = strip_dsml_artifacts(input, streaming, artifacts);

    if out.contains('<') {
        if AUX_NYA_BLOCK_RE.is_match(&out) {
            out = AUX_NYA_BLOCK_RE.replace_all(&out, "").into_owned();
            push_artifact(artifacts, "aux_nya");
        }
        if TOOL_CALL_PAIRED_RE.is_match(&out) {
            out = TOOL_CALL_PAIRED_RE.replace_all(&out, "").into_owned();
            push_artifact(artifacts, "tool_call");
        }
        if streaming && TOOL_CALL_OPEN_TAIL_RE.is_match(&out) {
            out = TOOL_CALL_OPEN_TAIL_RE.replace_all(&out, "").into_owned();
            push_artifact(artifacts, "tool_call");
        }
        if FUNCTION_CALLS_PAIRED_RE.is_match(&out) {
            out = FUNCTION_CALLS_PAIRED_RE.replace_all(&out, "").into_owned();
            push_artifact(artifacts, "function_calls");
        }
        if streaming && FUNCTION_CALLS_OPEN_TAIL_RE.is_match(&out) {
            out = FUNCTION_CALLS_OPEN_TAIL_RE
                .replace_all(&out, "")
                .into_owned();
            push_artifact(artifacts, "function_calls");
        }
        out = strip_antml_blocks(&out, streaming, artifacts);
        if STOP_TOKENS_RE.is_match(&out) {
            out = STOP_TOKENS_RE.replace_all(&out, "").into_owned();
            push_artifact(artifacts, "stop_token");
        }
        if out.contains("</s>") {
            out = out.replace("</s>", "");
            push_artifact(artifacts, "stop_token");
        }
    }

    out
}

/// Recover orphan leading `...reasoning...</think>\nProse` when an opening `<think>` tag
/// was consumed by assistant prefill or stripped by an upstream relay.
fn extract_orphan_leading_think(
    input: &str,
    artifacts: &mut Vec<&'static str>,
) -> (String, Option<String>) {
    if !input.contains("</") {
        return (input.to_string(), None);
    }
    let Some(close_match) = ORPHAN_CLOSE_THINK_RE.find(input) else {
        return (input.to_string(), None);
    };
    let before = &input[..close_match.start()];
    if ANY_OPEN_THINK_RE.is_match(before) {
        return (input.to_string(), None);
    }
    let after = &input[close_match.end()..];
    // Only split when there is actual reasoning before the orphan close tag.
    let reasoning = before.trim();
    push_artifact(artifacts, "orphan_close_think");
    (
        after.trim_start().to_string(),
        (!reasoning.is_empty()).then(|| reasoning.to_string()),
    )
}

fn merge_thinking(a: Option<String>, b: Option<String>) -> Option<String> {
    match (a, b) {
        (None, None) => None,
        (Some(x), None) | (None, Some(x)) => {
            let t = x.trim();
            (!t.is_empty()).then(|| t.to_string())
        }
        (Some(x), Some(y)) => {
            let xt = x.trim();
            let yt = y.trim();
            if xt.is_empty() {
                (!yt.is_empty()).then(|| yt.to_string())
            } else if yt.is_empty() || xt.contains(yt) {
                Some(xt.to_string())
            } else if yt.contains(xt) {
                Some(yt.to_string())
            } else {
                Some(format!("{xt}\n\n{yt}"))
            }
        }
    }
}

/// Detect third-party relay empty cards, HTML error pages, and raw JSON error envelopes.
///
/// For `SidecarPlainText` / `SidecarStructured`, any HTML/CSS document is rejected.
/// For `MainTurnCommit`, legitimate character-card HTML/CSS widgets are preserved while
/// unmistakable relay empty cards, Cloudflare/nginx/HTTP error pages, and raw JSON error
/// envelopes are rejected.
pub fn detect_proxy_error(raw: &str, profile: SanitizeProfile) -> Option<ProxyErrorKind> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();

    // 1. Third-party API relay empty-response banners (e.g. 小忆API `响应内容为空`).
    let has_relay_wrapper = lower.contains("<!--")
        || lower.contains("<div")
        || lower.contains("<style")
        || lower.contains("<html")
        || (trimmed.contains("本条免费")
            && (lower.contains("api") || trimmed.contains("交流群")));
    let is_short_bare_empty = trimmed.chars().count() <= 160;
    let relay_empty_phrase = trimmed.contains("响应内容为空")
        || trimmed.contains("上游返回为空")
        || (trimmed.contains("本条免费")
            && (lower.contains("api") || trimmed.contains("交流群")))
        || (lower.contains("<!--")
            && (lower.contains("empty response") || trimmed.contains("内容为空")));
    let has_relay_empty_marker = match profile {
        SanitizeProfile::SidecarPlainText | SanitizeProfile::SidecarStructured => {
            trimmed.len() <= 2048 && relay_empty_phrase
        }
        _ => {
            trimmed.len() <= 2048
                && relay_empty_phrase
                && (has_relay_wrapper || is_short_bare_empty)
        }
    };
    if has_relay_empty_marker {
        return Some(ProxyErrorKind::RelayEmptyCard);
    }

    // 2. Raw JSON error envelope returned as assistant content (`{"error": {"message": ...}}`
    //    or Anthropic `{"type": "error", "error": {"type": "...", "message": "..."}}`).
    if trimmed.starts_with('{') && trimmed.ends_with('}') && trimmed.len() <= 8192 {
        if let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(trimmed)
        {
            if let Some(err_val) = map.get("error") {
                let is_error_envelope = match err_val {
                    serde_json::Value::Object(err_obj) => {
                        err_obj.contains_key("message")
                            || err_obj.contains_key("code")
                            || err_obj.contains_key("type")
                            || err_obj.contains_key("status")
                    }
                    serde_json::Value::String(s) => !s.trim().is_empty(),
                    _ => false,
                };
                let top_type_is_error_or_absent = match map.get("type") {
                    None => true,
                    Some(serde_json::Value::String(t)) => t.eq_ignore_ascii_case("error"),
                    _ => false,
                };
                if is_error_envelope && top_type_is_error_or_absent {
                    return Some(ProxyErrorKind::JsonErrorEnvelope);
                }
            }
        }
    }

    // 3. HTML error pages.
    let has_style_block = lower.contains("<style") && lower.contains("</style>");
    let starts_html_doc = lower.starts_with("<!doctype html") || lower.starts_with("<html");
    let starts_styled_div =
        (lower.starts_with("<!--") && has_style_block) || (lower.starts_with("<div") && has_style_block);

    match profile {
        SanitizeProfile::SidecarPlainText | SanitizeProfile::SidecarStructured => {
            if starts_html_doc || starts_styled_div || has_style_block {
                return Some(ProxyErrorKind::HtmlErrorPage);
            }
        }
        SanitizeProfile::MainTurnCommit => {
            if starts_html_doc && HTML_ERROR_STATUS_RE.is_match(trimmed) {
                return Some(ProxyErrorKind::HtmlErrorPage);
            }
            if starts_styled_div
                && trimmed.len() <= 2048
                && HTML_ERROR_STATUS_RE.is_match(trimmed)
                && !trimmed.contains("StatusPlaceHolderImpl")
                && !trimmed.contains("TavernHelper")
            {
                return Some(ProxyErrorKind::HtmlErrorPage);
            }
        }
        SanitizeProfile::MainTurnStream | SanitizeProfile::HistoryContext => {}
    }

    None
}

/// Trim incomplete trailing protocol/control/thinking tag prefixes during live streaming
/// so raw tokens like `<｜DSML`, `<tool_ca`, `<antml:`, `<|im_`, `<UpdateVar`, `<think`
/// never flash into the UI before the closing `>` arrives.
pub fn trim_partial_streaming_tail(text: &mut String) {
    let tail_start = {
        let mut idx = text.len();
        let mut count = 0usize;
        for (byte_pos, _) in text.char_indices().rev() {
            idx = byte_pos;
            count += 1;
            if count >= 64 {
                break;
            }
        }
        idx
    };

    let Some(rel_lt) = text[tail_start..].rfind('<') else {
        return;
    };
    let abs_lt = tail_start + rel_lt;
    let slice = &text[abs_lt..];
    if slice.contains('>') {
        return;
    }

    let lower = slice.to_ascii_lowercase();
    let is_partial_protocol_tag = lower.starts_with("<｜")
        || lower.starts_with("</｜")
        || lower.starts_with("<|")
        || lower.starts_with("</|")
        || lower.starts_with("<dsml")
        || lower.starts_with("</dsml")
        || lower.starts_with("<tool_c")
        || lower.starts_with("</tool_c")
        || lower.starts_with("<function_c")
        || lower.starts_with("</function_c")
        || lower.starts_with("<antml")
        || lower.starts_with("</antml")
        || lower.starts_with("<update")
        || lower.starts_with("</update")
        || lower.starts_with("<globalupdate")
        || lower.starts_with("</globalupdate")
        || lower.starts_with("<jsonpatch")
        || lower.starts_with("</jsonpatch")
        || lower.starts_with("<gvujson")
        || lower.starts_with("</gvujson")
        || lower.starts_with("<memorytable")
        || lower.starts_with("</memorytable")
        || lower.starts_with("<statusplaceholder")
        || lower.starts_with("<createcardplaceholder")
        || lower.starts_with("<think")
        || lower.starts_with("</think")
        || lower.starts_with("<thought")
        || lower.starts_with("</thought")
        || lower.starts_with("<report_nya")
        || lower.starts_with("</report_nya")
        || lower.starts_with("<cot")
        || lower.starts_with("</cot")
        || lower.starts_with("<stage")
        || lower.starts_with("</stage")
        || lower.starts_with("<sparks")
        || lower.starts_with("</sparks")
        || lower == "<"
        || lower == "</";

    if is_partial_protocol_tag {
        text.truncate(abs_lt);
    }
}

pub(crate) fn strip_stream_display_control_tags(
    input: &str,
    artifacts: &mut Vec<&'static str>,
) -> String {
    let mut text = strip_model_protocol_artifacts(input, true, artifacts);
    if !text.contains('<') {
        return text.trim().to_string();
    }
    if STAGE_TAG_RE.is_match(&text) {
        text = STAGE_TAG_RE.replace_all(&text, "").into_owned();
    }
    if SPARKS_TAG_RE.is_match(&text) {
        text = SPARKS_TAG_RE.replace_all(&text, "").into_owned();
    }
    text = strip_mvu_tags_for_display_and_history(&text);
    text = strip_memory_table_tags(&text);
    if text.trim_start().starts_with("<!--") {
        text = LEADING_HTML_COMMENT_RE.replace(&text, "").into_owned();
    }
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
    trim_partial_streaming_tail(&mut text);
    text.trim().to_string()
}

/// Canonical entry point for sanitizing raw LLM / relay output according to a typed profile.
pub fn sanitize_output(raw: &str, profile: SanitizeProfile) -> SanitizedOutput {
    let mut artifacts = Vec::new();
    let streaming = matches!(profile, SanitizeProfile::MainTurnStream);

    // 1. Check for proxy error cards / HTML error pages / JSON error envelopes before stripping.
    let proxy_error = detect_proxy_error(raw, profile);

    // 2. Strip leaked model/tool/stop protocol tokens (DSML, tool_call, function_calls, antml, stop tokens).
    let after_proto = strip_model_protocol_artifacts(raw, streaming, &mut artifacts);

    // 3. Recover escaped story body from thinking wrapper + orphan leading `</think>` + standard thinking blocks.
    let recovered = recover_escaped_body_from_thinking_wrapper(&after_proto).unwrap_or(after_proto);
    let (after_orphan, orphan_think) = extract_orphan_leading_think(&recovered, &mut artifacts);
    let (after_think, std_think) = extract_thinking_blocks(&after_orphan);
    let thinking = merge_thinking(orphan_think, std_think);

    // Also re-check proxy error on the post-thinking text for sidecars (e.g. `<think>ok</think><div><style>...`).
    let final_proxy_error = proxy_error.or_else(|| detect_proxy_error(&after_think, profile));

    // 4. Profile-specific final cleanup.
    let clean_text = match profile {
        SanitizeProfile::MainTurnStream => {
            strip_stream_display_control_tags(&after_think, &mut artifacts)
        }
        SanitizeProfile::MainTurnCommit => after_think,
        SanitizeProfile::HistoryContext => {
            let no_mvu = strip_mvu_tags_for_display_and_history(&after_think);
            let no_tbl = strip_memory_table_tags(&no_mvu);
            strip_status_blocks_for_prompt(&no_tbl)
        }
        SanitizeProfile::SidecarPlainText | SanitizeProfile::SidecarStructured => {
            after_think.trim().to_string()
        }
    };

    SanitizedOutput {
        clean_text,
        thinking,
        proxy_error: final_proxy_error,
        stripped_artifacts: artifacts,
    }
}

fn contains_thinking_or_cot_marker_lower(lower: &str) -> bool {
    lower.contains("<think")
        || lower.contains("</think")
        || lower.contains("<thought")
        || lower.contains("</thought")
        || lower.contains("<report_nya")
        || lower.contains("<cot")
        || lower.contains("_cot")
}

/// Stateful incremental stream sanitizer (`O(N)` over long 15k+ character replies).
/// Locks the leading thinking boundary once closed so 32ms ticks only sanitize the post-thinking
/// tail while buffering partial protocol tags (`<｜DSML`, `<tool_ca`, `<antml:`, `<|im_`,
/// `<UpdateVar`, `<think`) so they never flicker into the UI.
#[derive(Debug, Default)]
pub struct StreamSanitizer {
    locked_prose_start: Option<usize>,
    locked_thinking: Option<String>,
}

impl StreamSanitizer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn extract(&mut self, raw: &str, include_preview: bool) -> (String, Option<String>) {
        if let Some(start) = self.locked_prose_start {
            if start <= raw.len() && raw.is_char_boundary(start) {
                let tail = &raw[start..];
                let tail_lower = tail.to_ascii_lowercase();
                if !contains_thinking_or_cot_marker_lower(&tail_lower) {
                    let preview = if include_preview {
                        let mut artifacts = Vec::new();
                        strip_stream_display_control_tags(tail.trim_start(), &mut artifacts)
                    } else {
                        String::new()
                    };
                    return (preview, self.locked_thinking.clone());
                }
            }
            self.locked_prose_start = None;
            self.locked_thinking = None;
        }

        let sanitized = sanitize_output(raw, SanitizeProfile::MainTurnStream);
        if sanitized.thinking.is_some() && !sanitized.clean_text.is_empty() {
            let lower = raw.to_ascii_lowercase();
            let close_end = [
                "</think_nya~>",
                "</think_nya>",
                "</thinking>",
                "</thought>",
                "</think>",
                "</report_nya~>",
                "</report_nya>",
                "</cot>",
            ]
            .iter()
            .filter_map(|tag| lower.find(tag).map(|i| i + tag.len()))
            .max();
            if let Some(end_idx) = close_end {
                if end_idx < raw.len() && raw.is_char_boundary(end_idx) {
                    let prefix_before_close = &raw[..end_idx];
                    // Never lock when escaped body recovery was used inside the thinking wrapper.
                    let has_escaped_body = prefix_before_close.contains("&lt;")
                        || prefix_before_close.contains("&#60;");
                    // Only lock if there is no narrative prose before the opening thinking tag.
                    let open_start = [
                        "<think_nya~>",
                        "<think_nya>",
                        "<thinking>",
                        "<thought>",
                        "<think>",
                        "<report_nya~>",
                        "<report_nya>",
                        "<cot>",
                    ]
                    .iter()
                    .filter_map(|tag| lower[..end_idx].find(tag))
                    .min()
                    .or_else(|| ANY_OPEN_THINK_RE.find(prefix_before_close).map(|m| m.start()));
                    let prefix_has_prose = open_start.is_some_and(|start| {
                        !LEADING_HTML_COMMENT_RE
                            .replace(&prefix_before_close[..start], "")
                            .trim()
                            .is_empty()
                    });
                    if !has_escaped_body && !prefix_has_prose {
                        let after = &raw[end_idx..];
                        let after_lower = after.to_ascii_lowercase();
                        let mut dummy_artifacts = Vec::new();
                        let after_has_prose = !strip_stream_display_control_tags(
                            after.trim_start(),
                            &mut dummy_artifacts,
                        )
                        .is_empty();
                        if after_has_prose && !contains_thinking_or_cot_marker_lower(&after_lower) {
                            self.locked_prose_start = Some(end_idx);
                            self.locked_thinking = sanitized.thinking.clone();
                        }
                    }
                }
            }
        }

        let preview = if include_preview {
            sanitized.clean_text
        } else {
            String::new()
        };
        (preview, sanitized.thinking)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dsml_strips_metadata_params_and_shells_while_preserving_game_content_prose() {
        let raw = concat!(
            "<｜DSML｜calls>\n",
            "<｜DSML｜invoke name=\"game_content\" string=\"true\">\n",
            "<｜DSML｜parameter name=\"mood\" string=\"true\">calm</｜DSML｜parameter>\n",
            "<｜DSML｜parameter name=\"game_content\" string=\"true\">\n",
            "电梯在三十四层停下，冷白灯光洒在走廊尽头。\n",
            "</｜DSML｜parameter>\n",
            "</｜DSML｜invoke>\n",
            "</｜DSML｜calls>"
        );
        let res = sanitize_output(raw, SanitizeProfile::MainTurnCommit);
        assert!(res.proxy_error.is_none());
        assert!(res.clean_text.contains("电梯在三十四层停下"));
        assert!(!res.clean_text.contains("DSML"));
        assert!(!res.clean_text.contains("calm"));
        assert!(res.stripped_artifacts.contains(&"dsml"));
    }

    #[test]
    fn dsml_unwraps_direct_invoke_narrative_body() {
        let raw = "<｜DSML｜calls>\n<｜DSML｜invoke name=\"game_content\" string=\"true\">\n电梯在三十四层停下，她轻轻推开了玻璃门。\n</｜DSML｜invoke>\n</｜DSML｜calls>";
        let res = sanitize_output(raw, SanitizeProfile::MainTurnCommit);
        assert_eq!(res.clean_text.trim(), "电梯在三十四层停下，她轻轻推开了玻璃门。");
        assert!(res.stripped_artifacts.contains(&"dsml"));
    }

    #[test]
    fn dsml_strips_meowssiah_summary_after_and_standalone_nya_blocks() {
        let raw = concat!(
            "<｜DSML｜calls>\n",
            "<｜DSML｜invoke name=\"soliumbra_reply\">\n",
            "<｜DSML｜parameter name=\"think_nya\" string=\"true\">先梳理一下世界设定、历史剧情、视角限制与人物小动作，确保本轮贴合语境。</｜DSML｜parameter>\n",
            "<｜DSML｜parameter name=\"game_content\" string=\"true\">\n",
            "她低头看着他的头顶，声线压得很轻：“……怎么了？”\n",
            "</｜DSML｜parameter>\n",
            "<｜DSML｜parameter name=\"summary_nya\" string=\"true\">【时空与在场】洞府藏书阁最深处，深夜，无窗。\n【本轮事件链】他从蒲团起身求抱。\n【定格与伏笔】玉简悬于侧上方持续发光。</｜DSML｜parameter>\n",
            "<｜DSML｜parameter name=\"after_nya\" string=\"true\">对了，本喵特意没让她发现他腿间那点事，小鱼干记得备着喵！🐟</｜DSML｜parameter>\n",
            "</｜DSML｜invoke>\n",
            "</｜DSML｜calls>\n",
            "<summary_nya>【时空与在场】独立外层摘要也必须清理干净。</summary_nya>\n",
            "<after_nya>独立小剧场尾注也必须清理干净喵！</after_nya>"
        );
        let res = sanitize_output(raw, SanitizeProfile::MainTurnCommit);
        assert!(res.clean_text.contains("她低头看着他的头顶"));
        assert!(!res.clean_text.contains("【时空与在场】"));
        assert!(!res.clean_text.contains("小鱼干"));
        assert!(!res.clean_text.contains("独立外层摘要"));
        assert!(!res.clean_text.contains("独立小剧场尾注"));
        assert!(!res.clean_text.contains("先梳理一下世界设定"));
    }

    #[test]
    fn strips_tool_call_function_calls_antml_and_stop_tokens() {
        let raw = "夜风微凉。<tool_call>{\"name\":\"roll\"}</tool_call><function_calls><invoke>x</invoke></function_calls><antml:invoke name=\"bar\">secret</antml:invoke>她回过头来。<|im_end|><|eot_id|><|end_of_text|></s>";
        let res = sanitize_output(raw, SanitizeProfile::MainTurnCommit);
        assert_eq!(res.clean_text, "夜风微凉。她回过头来。");
        assert!(res.stripped_artifacts.contains(&"tool_call"));
        assert!(res.stripped_artifacts.contains(&"function_calls"));
        assert!(res.stripped_artifacts.contains(&"antml"));
        assert!(res.stripped_artifacts.contains(&"stop_token"));
    }

    #[test]
    fn recovers_orphan_leading_close_think_from_prefill() {
        let raw = "先梳理一下当前角色的心理动机与伏笔。\n</think>\n她合上怀表，抬眼望向窗外的雨幕。";
        let res = sanitize_output(raw, SanitizeProfile::MainTurnCommit);
        assert_eq!(res.clean_text, "她合上怀表，抬眼望向窗外的雨幕。");
        assert_eq!(
            res.thinking.as_deref(),
            Some("先梳理一下当前角色的心理动机与伏笔。")
        );
        assert!(res.stripped_artifacts.contains(&"orphan_close_think"));
    }

    #[test]
    fn stream_sanitizer_buffers_partial_protocol_prefixes_without_flashing() {
        let mut sanitizer = StreamSanitizer::new();
        let (p1, _) = sanitizer.extract("夜雨落下。<｜DSML", true);
        assert_eq!(p1, "夜雨落下。");

        let (p2, _) = sanitizer.extract("夜雨落下。<tool_ca", true);
        assert_eq!(p2, "夜雨落下。");

        let (p3, _) = sanitizer.extract("夜雨落下。<antml:", true);
        assert_eq!(p3, "夜雨落下。");

        let (p4, _) = sanitizer.extract("夜雨落下。<|im_", true);
        assert_eq!(p4, "夜雨落下。");

        let (p5, _) = sanitizer.extract("夜雨落下。<UpdateVar", true);
        assert_eq!(p5, "夜雨落下。");

        let (p6, _) = sanitizer.extract("夜雨落下。<think", true);
        assert_eq!(p6, "夜雨落下。");
    }

    #[test]
    fn proxy_error_detection_catches_relay_html_and_json_while_allowing_card_widgets() {
        let relay_empty = "<!-- 响应内容为空,本条免费——小忆API交流群：1107821347 -->\n<div><style>.xy6{position:relative}</style><div>空响应</div></div>";
        assert_eq!(
            detect_proxy_error(relay_empty, SanitizeProfile::MainTurnCommit),
            Some(ProxyErrorKind::RelayEmptyCard)
        );

        let cf_502 = "<!DOCTYPE html><html><head><title>502 Bad Gateway</title></head><body><h1>502 Bad Gateway</h1><center>nginx/1.24</center></body></html>";
        assert_eq!(
            detect_proxy_error(cf_502, SanitizeProfile::MainTurnCommit),
            Some(ProxyErrorKind::HtmlErrorPage)
        );

        let json_err = r#"{"error":{"message":"Upstream quota exceeded","code":429}}"#;
        assert_eq!(
            detect_proxy_error(json_err, SanitizeProfile::MainTurnCommit),
            Some(ProxyErrorKind::JsonErrorEnvelope)
        );

        // Legitimate SillyTavern card HTML/CSS status widget MUST NOT be falsely rejected in MainTurnCommit!
        let card_widget = "<div class=\"hud\"><style>.hud{color:#f5f5f5;padding:8px}</style><div>生命值：100</div></div>";
        assert_eq!(
            detect_proxy_error(card_widget, SanitizeProfile::MainTurnCommit),
            None
        );
        // Sidecars DO reject raw HTML/CSS documents.
        assert_eq!(
            detect_proxy_error(card_widget, SanitizeProfile::SidecarPlainText),
            Some(ProxyErrorKind::HtmlErrorPage)
        );
    }

    #[test]
    fn standalone_aux_nya_blocks_stripped_while_preserving_recap_blocks() {
        let raw = concat!(
            "夜风拂过长廊，灯火微明。\n",
            "<summary_nya>本轮摘要不应出现在正文中</summary_nya>\n",
            "<after_nya>小剧场尾注不应泄露喵</after_nya>\n",
            "<recap>前情提要应保留给角色卡延续剧情</recap>\n",
            "她缓缓转过身。"
        );
        let res = sanitize_output(raw, SanitizeProfile::MainTurnCommit);
        assert!(res.clean_text.contains("夜风拂过长廊"));
        assert!(res.clean_text.contains("她缓缓转过身。"));
        assert!(!res.clean_text.contains("本轮摘要"));
        assert!(!res.clean_text.contains("小剧场尾注"));
        assert!(
            res.clean_text
                .contains("<recap>前情提要应保留给角色卡延续剧情</recap>"),
            "recap block must be preserved for cards/presets relying on it: {}",
            res.clean_text
        );
        assert!(res.stripped_artifacts.contains(&"aux_nya"));
    }

    #[test]
    fn stream_sanitizer_preserves_pre_think_prose_and_escaped_body_across_ticks() {
        // (a) Prose appearing BEFORE a mid-stream <think>...</think> block must never be dropped.
        let mut s1 = StreamSanitizer::new();
        let tick1 = "前文开场段落。\n<think>临时思考一下</think>\n后文第一句。";
        let (p1, t1) = s1.extract(tick1, true);
        assert!(p1.contains("前文开场段落。"), "tick1 dropped pre-think prose: {p1}");
        assert!(p1.contains("后文第一句。"));
        assert_eq!(t1.as_deref(), Some("临时思考一下"));

        let tick2 = "前文开场段落。\n<think>临时思考一下</think>\n后文第一句。后文第二句。";
        let (p2, _) = s1.extract(tick2, true);
        assert!(
            p2.contains("前文开场段落。"),
            "tick2 must not drop pre-think prose via locked_prose_start: {p2}"
        );
        assert!(p2.contains("后文第二句。"));

        // (b) Escaped body inside <think_nya>...&lt;/think_nya&gt;prose</think_nya> must not lock & blank on next tick.
        let mut s2 = StreamSanitizer::new();
        let esc1 = "<think_nya>先整理思路&lt;/think_nya&gt;\n月色落在石桥上，她轻声开口。</think_nya>";
        let (ep1, _) = s2.extract(esc1, true);
        assert!(ep1.contains("月色落在石桥上"), "escaped body must be recovered: {ep1}");
        assert!(
            s2.locked_prose_start.is_none(),
            "escaped body wrapper must not lock prose_start to EOF"
        );
        let esc2 = "<think_nya>先整理思路&lt;/think_nya&gt;\n月色落在石桥上，她轻声开口。</think_nya>\n  ";
        let (ep2, _) = s2.extract(esc2, true);
        assert!(
            ep2.contains("月色落在石桥上"),
            "escaped body must not be blanked on subsequent tick: {ep2}"
        );
    }

    #[test]
    fn detect_proxy_error_bounds_relay_empty_in_long_rp_and_catches_anthropic_json_error() {
        // Long RP chapter casually mentioning "响应内容为空" must NOT trigger RelayEmptyCard.
        let long_rp = format!(
            "{}她盯着终端屏幕上闪烁的「响应内容为空」几个字，皱起眉头继续排查线路。{}",
            "雨点敲打在观测站的玻璃穹顶上，远处的钟楼传来沉闷的报时声。".repeat(25),
            "通讯频道随后恢复了微弱的杂音。".repeat(15)
        );
        assert!(long_rp.len() > 2048);
        assert_eq!(
            detect_proxy_error(&long_rp, SanitizeProfile::MainTurnCommit),
            None
        );

        // Anthropic native JSON error envelope (`{"type":"error","error":{...}}`) MUST be caught.
        let anthropic_err = r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#;
        assert_eq!(
            detect_proxy_error(anthropic_err, SanitizeProfile::MainTurnCommit),
            Some(ProxyErrorKind::JsonErrorEnvelope)
        );
        assert_eq!(
            detect_proxy_error(anthropic_err, SanitizeProfile::SidecarPlainText),
            Some(ProxyErrorKind::JsonErrorEnvelope)
        );
    }
}
