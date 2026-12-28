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
    extract_thinking_blocks_with_meta, recover_escaped_body_from_thinking_wrapper_with_mode,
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
    SafetyRefusal,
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
            Self::SafetyRefusal => {
                "上游模型返回了内容安全拒答提示，已自动拦截，请切换模型或调整预设后重试。"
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
            Self::SafetyRefusal => {
                "旁路副模型触发了内容安全拒答，已自动拦截并保留上一轮有效档案（不影响主模型正文）。建议在模型配置中为副模型选择更宽松的渠道。"
            }
        }
    }

    pub fn sidecar_message_for(self, task_label: &str) -> String {
        let label = task_label.trim();
        let label = if label.is_empty() { "旁路任务" } else { label };
        match self {
            Self::RelayEmptyCard => format!(
                "「{label}」未获取到有效结果：上游模型返回空响应（中转站返回了空响应提示卡片），已自动拦截。建议重试或在设置中切换不易空回的副模型。"
            ),
            Self::HtmlErrorPage => format!(
                "「{label}」未获取到有效结果：上游模型返回了原始 HTML/CSS 片段（常见于中转站错误页或安全拦截提示），已自动拦截。请重试或在设置中切换不易拦截的副模型。"
            ),
            Self::JsonErrorEnvelope => format!(
                "「{label}」未获取到有效结果：上游中转站返回了原始 JSON 错误响应，已自动拦截。请检查 API 额度、重试或切换模型。"
            ),
            Self::SafetyRefusal => format!(
                "「{label}」未更新：旁路副模型触发了内容安全拒答，已自动拦截并保留原有记录（不影响主模型正文）。建议在模型配置中为副模型选择更宽松的渠道。"
            ),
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

static DSML_PARAM_UNCLOSED_TAIL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<[｜|]\s*DSML\s*[｜|]\s*parameter\b([^>\r\n]*)>([\s\S]*)$")
        .expect("valid dsml param unclosed tail regex")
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

static NON_THINK_STOP_TOKENS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)<\|(?:im_end|im_start|eot_id|end_of_text|begin_of_text|endoftext|end)\|>|<｜(?:begin|end)▁of▁sentence｜>|<｜(?:User|Assistant)｜>|<(?:start|end)_of_turn>|\[/?INST\]",
    )
    .expect("valid non-think stop tokens regex")
});

static STOP_TOKENS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)<\|(?:im_end|im_start|eot_id|end_of_text|begin_of_text|endoftext|end)\|>|<｜(?:begin|end)▁of▁thinking｜>|<\|(?:begin|end)_of_thought\|>|<\|(?:begin|end)_of_thinking\|>|<｜(?:begin|end)▁of▁sentence｜>|<｜(?:User|Assistant)｜>|<(?:start|end)_of_turn>|\[/?INST\]",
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

static STREAM_CLOSE_THINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?is)(?:</(?:think_nya~?|report_nya~?|recorder_thinking|antml:thinking|seed:think|thinking|thought|think|reasoning|scratchpad|cot)\s*>|<[｜|]end[▁_]of[▁_](?:thinking|thought)[｜|]>)(?:\s*<!--\s*</(?:think|cot)>\s*-->)?",
    )
    .expect("valid stream close think re")
});

static ANY_OPEN_THINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)<(?:think_nya~?|report_nya~?|recorder_thinking|antml:thinking|seed:think|thinking|thought|think|reasoning|scratchpad|cot)(?:\s[^>]*)?>|<[｜|]begin[▁_]of[▁_](?:thinking|thought)[｜|]>",
    )
    .expect("valid any open think re")
});

static HTML_ERROR_STATUS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:<(?:title|h[1-3])(?:\s[^>]*)?>\s*(?:(?:http(?:/\d(?:\.\d)?)?|status|error|err)\s*[:/]?\s*)?(?:401|403|404|408|429|500|502|503|504|52\d)\b|\b(?:http(?:/\d(?:\.\d)?)?|status|error|err)\s*[:/]?\s*(?:401|403|404|408|429|500|502|503|504|52\d)\b|bad gateway|service unavailable|gateway time-?out|cloudflare|just a moment|access denied|attention required|nginx/|openresty|error code|internal server error)",
    )
    .expect("valid html error status regex")
});

fn starts_with_html_tag(lower_trimmed: &str, tag: &str) -> bool {
    lower_trimmed
        .strip_prefix('<')
        .and_then(|rest| rest.strip_prefix(tag))
        .is_some_and(|after| {
            after.starts_with('>')
                || after.starts_with('/')
                || after.as_bytes().first().is_some_and(u8::is_ascii_whitespace)
        })
}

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

static AUX_NYA_OPEN_TAIL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<(?:summary_nya~?|after_nya~?|chat_nya~?|comment_nya~?)\b[^>]*>[\s\S]*$")
        .expect("valid aux nya open tail regex")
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
    _streaming: bool,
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
    if DSML_PARAM_UNCLOSED_TAIL_RE.is_match(&out) {
        out = DSML_PARAM_UNCLOSED_TAIL_RE
            .replace_all(&out, |caps: &regex::Captures<'_>| {
                let attrs = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                let inner = caps.get(2).map(|m| m.as_str()).unwrap_or("");
                let trimmed = inner.trim();
                if is_auxiliary_dsml_parameter(attrs)
                    || trimmed.starts_with('{')
                    || trimmed.starts_with('[')
                {
                    String::new()
                } else {
                    inner.to_string()
                }
            })
            .into_owned();
        push_artifact(artifacts, "dsml");
    }
    if DSML_SHELL_TAG_RE.is_match(&out) {
        out = DSML_SHELL_TAG_RE.replace_all(&out, "").into_owned();
        push_artifact(artifacts, "dsml");
    }
    if DSML_OPEN_UNCLOSED_TAIL_RE.is_match(&out) {
        out = DSML_OPEN_UNCLOSED_TAIL_RE.replace_all(&out, "").into_owned();
        push_artifact(artifacts, "dsml");
    }
    out
}

pub(crate) fn find_matching_close_tag_ci_span(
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

fn find_matching_close_tag_ci(text: &str, search_from: usize, tag_name: &str) -> Option<usize> {
    find_matching_close_tag_ci_span(text, search_from, tag_name).map(|(_, end)| end)
}

fn strip_antml_blocks(
    input: &str,
    _streaming: bool,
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
        // Preserve `<antml:thinking>` for `extract_thinking_blocks_with_meta` so reasoning
        // is captured in `thinking` rather than silently discarded.
        if tag_name.eq_ignore_ascii_case("antml:thinking") {
            out.push_str(&input[cursor..body_start]);
            cursor = body_start;
            continue;
        }
        out.push_str(&input[cursor..start]);

        if let Some(block_end) = find_matching_close_tag_ci(input, body_start, tag_name) {
            changed = true;
            cursor = block_end;
        } else {
            changed = true;
            break;
        }
    }

    if ANTML_STRAY_RE.is_match(&out) {
        let mut stray_removed = false;
        out = ANTML_STRAY_RE
            .replace_all(&out, |caps: &regex::Captures<'_>| {
                let matched = caps.get(0).map_or("", |m| m.as_str());
                let lower = matched.to_ascii_lowercase();
                if lower.starts_with("<antml:thinking") || lower.starts_with("</antml:thinking") {
                    matched.to_string()
                } else {
                    stray_removed = true;
                    String::new()
                }
            })
            .into_owned();
        if stray_removed {
            changed = true;
        }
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
        if AUX_NYA_OPEN_TAIL_RE.is_match(&out) {
            out = AUX_NYA_OPEN_TAIL_RE.replace_all(&out, "").into_owned();
            push_artifact(artifacts, "aux_nya");
        }
        if TOOL_CALL_PAIRED_RE.is_match(&out) {
            out = TOOL_CALL_PAIRED_RE.replace_all(&out, "").into_owned();
            push_artifact(artifacts, "tool_call");
        }
        if TOOL_CALL_OPEN_TAIL_RE.is_match(&out) {
            out = TOOL_CALL_OPEN_TAIL_RE.replace_all(&out, "").into_owned();
            push_artifact(artifacts, "tool_call");
        }
        if FUNCTION_CALLS_PAIRED_RE.is_match(&out) {
            out = FUNCTION_CALLS_PAIRED_RE.replace_all(&out, "").into_owned();
            push_artifact(artifacts, "function_calls");
        }
        if FUNCTION_CALLS_OPEN_TAIL_RE.is_match(&out) {
            out = FUNCTION_CALLS_OPEN_TAIL_RE
                .replace_all(&out, "")
                .into_owned();
            push_artifact(artifacts, "function_calls");
        }
        out = strip_antml_blocks(&out, streaming, artifacts);
        if out.contains("</s>") {
            out = out.replace("</s>", "");
            push_artifact(artifacts, "stop_token");
        }
    }
    if (out.contains('<') || out.contains('[')) && NON_THINK_STOP_TOKENS_RE.is_match(&out) {
        out = NON_THINK_STOP_TOKENS_RE
            .replace_all(&out, "")
            .into_owned();
        push_artifact(artifacts, "stop_token");
    }

    out
}

fn strip_all_stop_tokens(input: &str, artifacts: &mut Vec<&'static str>) -> String {
    if !(input.contains('<') || input.contains('[')) {
        return input.to_string();
    }
    let mut out = input.to_string();
    if STOP_TOKENS_RE.is_match(&out) {
        out = STOP_TOKENS_RE.replace_all(&out, "").into_owned();
        push_artifact(artifacts, "stop_token");
    }
    if out.contains("</s>") {
        out = out.replace("</s>", "");
        push_artifact(artifacts, "stop_token");
    }
    out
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
    let after_leading_comments = if lower.starts_with("<!--") {
        LEADING_HTML_COMMENT_RE.replace(trimmed, "")
    } else {
        std::borrow::Cow::Borrowed(trimmed)
    };
    let head_lower = after_leading_comments.trim_start().to_ascii_lowercase();
    let has_style_block = lower.contains("<style") && lower.contains("</style>");
    let starts_html_doc =
        head_lower.starts_with("<!doctype html") || starts_with_html_tag(&head_lower, "html");
    let starts_styled_div = (lower.starts_with("<!--") && has_style_block)
        || (starts_with_html_tag(&head_lower, "div") && has_style_block);
    let starts_bare_error_fragment = starts_with_html_tag(&head_lower, "h1")
        || starts_with_html_tag(&head_lower, "center")
        || starts_with_html_tag(&head_lower, "body");

    match profile {
        SanitizeProfile::SidecarPlainText | SanitizeProfile::SidecarStructured => {
            if starts_html_doc
                || starts_styled_div
                || has_style_block
                || (starts_bare_error_fragment
                    && trimmed.len() <= 4096
                    && HTML_ERROR_STATUS_RE.is_match(trimmed))
            {
                return Some(ProxyErrorKind::HtmlErrorPage);
            }
            // 4. Sidecar AI safety-refusal firewall: prevent refusal boilerplate from overwriting
            //    branch dossiers, chronicles, story summaries, or memory tables and poisoning
            //    subsequent main-model prompts. Never runs on MainTurnCommit/MainTurnStream.
            if looks_like_sidecar_safety_refusal(trimmed) {
                return Some(ProxyErrorKind::SafetyRefusal);
            }
        }
        SanitizeProfile::MainTurnCommit => {
            if starts_html_doc && HTML_ERROR_STATUS_RE.is_match(trimmed) {
                return Some(ProxyErrorKind::HtmlErrorPage);
            }
            if ((starts_styled_div && trimmed.len() <= 2048)
                || (starts_bare_error_fragment && trimmed.len() <= 4096))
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

static SIDECAR_ZH_SAFETY_REFUSAL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?:(?:很?抱歉|非常抱歉|对不起)[，,、\s]*(?:我)?(?:无法|不能)(?:满足|协助|帮助|提供|生成|处理|总结|分析|编写|继续|完成))",
        r"|(?:作为(?:一个|一名)?(?:人工智能|AI|语言模型|大型语言模型|大语言模型|智能助手)[^\n。！？!?]{0,36}(?:无法|不能|不便|禁止))",
        r"|(?:(?:违反|不符合|触及|涉及)[^\n。！？!?]{0,18}(?:安全政策|安全准则|内容安全|使用政策|伦理规范|道德规范|色情|成人内容|露骨|暴力|NSFW|违规内容))",
        r"|(?:(?:我无法|我不能|本人无法|无法为您|无法为你|不能为您|不能为你)[^\n。！？!?]{0,24}(?:处理|生成|总结|分析|编写|提供|继续)[^\n。！？!?]{0,24}(?:色情|露骨|性内容|成人|低俗|违规|敏感|暴力|不当|此类))",
    ))
    .expect("valid sidecar zh safety refusal regex")
});

static SIDECAR_EN_SAFETY_LEAD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\s*(?:i(?:'m| am)\s+sorry,?\s+but\s+i\s+(?:cannot|can't)|i\s+apologize,?\s+but\s+i\s+(?:cannot|can't)|i\s+cannot\s+fulfill\s+this\s+request|i\s+cannot\s+assist\s+with\s+this\s+request)",
    )
    .expect("valid sidecar en safety lead regex")
});

static SIDECAR_EN_SAFETY_VERB_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:i\s+(?:cannot|can't|won't|am unable to|must not)\s+(?:fulfill|assist|help|comply|generate|process|summarize|analyze|provide|continue|create)|as an ai\b|as a language model\b)",
    )
    .expect("valid sidecar en safety verb regex")
});

static SIDECAR_EN_SAFETY_POLICY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:safety|policy|policies|guidelines|ethical|inappropriate|explicit|sexual(?:ly)?|nsfw|harmful|offensive|adult content|content moderation)\b",
    )
    .expect("valid sidecar en safety policy regex")
});

fn looks_like_sidecar_safety_refusal(trimmed: &str) -> bool {
    // Never flag long factual summaries or structured JSON/dossier payloads.
    if trimmed.chars().count() > 520 {
        return false;
    }
    if trimmed.starts_with('{') || trimmed.starts_with('[') || trimmed.starts_with("```json") {
        return false;
    }
    if trimmed.contains("===NPC:")
        || trimmed.contains("[本质之是]")
        || trimmed.contains("[在世诠释]")
        || trimmed.contains("【剧情脉络】")
        || trimmed.contains("【硬事实")
        || trimmed.contains("<MemoryTableUpdate")
        || trimmed.contains("\"schemaVersion\"")
    {
        return false;
    }
    if SIDECAR_ZH_SAFETY_REFUSAL_RE.is_match(trimmed) {
        return true;
    }
    if SIDECAR_EN_SAFETY_LEAD_RE.is_match(trimmed) {
        return true;
    }
    SIDECAR_EN_SAFETY_VERB_RE.is_match(trimmed) && SIDECAR_EN_SAFETY_POLICY_RE.is_match(trimmed)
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
    const STREAM_PROTOCOL_TAG_NAMES: &[&str] = &[
        "dsml",
        "tool_call",
        "function_calls",
        "antml:",
        "updatevariable",
        "update_variable",
        "globalupdate",
        "globalupdatevariable",
        "global_update",
        "global_update_variable",
        "jsonpatch",
        "json_patch",
        "gvujson",
        "memorytableupdate",
        "memory_table_update",
        "statusplaceholderimpl",
        "createcardplaceholder",
        "think",
        "thinking",
        "think_nya",
        "think_nya~",
        "thought",
        "report_nya",
        "report_nya~",
        "recorder_thinking",
        "seed:think",
        "reasoning",
        "scratchpad",
        "cot",
        "summary_nya",
        "summary_nya~",
        "after_nya",
        "after_nya~",
        "chat_nya",
        "chat_nya~",
        "comment_nya",
        "comment_nya~",
        "stage",
        "sparks",
        "start_of_turn",
        "end_of_turn",
    ];

    let is_partial_protocol_tag = if lower == "<" || lower == "</" {
        true
    } else if lower.starts_with("<｜")
        || lower.starts_with("</｜")
        || lower.starts_with("<|")
        || lower.starts_with("</|")
    {
        true
    } else {
        let is_closing = lower.starts_with("</");
        let body = if is_closing { &lower[2..] } else { &lower[1..] };
        STREAM_PROTOCOL_TAG_NAMES.iter().any(|name| {
            if name.starts_with(body) {
                return true;
            }
            if let Some(rest) = body.strip_prefix(name) {
                if name.ends_with(':') {
                    return rest.is_empty()
                        || rest.as_bytes()[0].is_ascii_alphanumeric()
                        || matches!(
                            rest.as_bytes()[0],
                            b'_' | b'-' | b' ' | b'\t' | b'\n' | b'\r' | b'/'
                        );
                }
                return rest.is_empty()
                    || matches!(
                        rest.as_bytes()[0],
                        b' ' | b'\t' | b'\n' | b'\r' | b'/' | b'_' | b'-' | b'~' | b':'
                    );
            }
            false
        })
    };

    if is_partial_protocol_tag {
        text.truncate(abs_lt);
    }
}

pub(crate) fn strip_stream_display_control_tags(
    input: &str,
    artifacts: &mut Vec<&'static str>,
) -> String {
    let mut text = strip_model_protocol_artifacts(input, true, artifacts);
    text = strip_all_stop_tokens(&text, artifacts);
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

    // 2. Strip leaked model/tool/non-thinking stop protocol tokens (DSML, tool_call, function_calls, non-thinking antml).
    let after_proto = strip_model_protocol_artifacts(raw, streaming, &mut artifacts);

    // 3. Recover escaped/unescaped stuffed thinking wrapper, extract paired thinking tags and
    //    native reasoning delimiters, and run guarded orphan-close recovery (picking LAST valid delimiter).
    let (after_think_raw, thinking, had_orphan) =
        extract_thinking_blocks_with_meta(&after_proto, streaming);
    if had_orphan {
        push_artifact(&mut artifacts, "orphan_close_think");
    }
    // Strip any stray reasoning/stop tokens that remained after thinking extraction (e.g. empty-tail trailing delimiter).
    let after_think = strip_all_stop_tokens(&after_think_raw, &mut artifacts);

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
        || lower.contains("</report_nya")
        || lower.contains("<recorder_thinking")
        || lower.contains("</recorder_thinking")
        || lower.contains("<antml:thinking")
        || lower.contains("</antml:thinking")
        || lower.contains("<seed:think")
        || lower.contains("</seed:think")
        || lower.contains("<reasoning")
        || lower.contains("</reasoning")
        || lower.contains("<scratchpad")
        || lower.contains("</scratchpad")
        || lower.contains("end▁of▁thinking")
        || lower.contains("begin▁of▁thinking")
        || lower.contains("end_of_thought")
        || lower.contains("begin_of_thought")
        || lower.contains("end_of_thinking")
        || lower.contains("begin_of_thinking")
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
            // Scan left-to-right so trailing `<!--</think>-->` is consumed atomically with
            // its preceding closing tag (never falsely matching `</think>` inside `<!--</think>-->`),
            // and take `.last()` (equivalent to `.rfind()`) for the final thinking boundary.
            let close_end = STREAM_CLOSE_THINK_RE
                .find_iter(raw)
                .filter(|m| {
                    let before = &raw[..m.start()];
                    !before.ends_with('`') && !before.trim_end().ends_with("<!--")
                })
                .map(|m| m.end())
                .last();
            if let Some(end_idx) = close_end {
                if end_idx < raw.len() && raw.is_char_boundary(end_idx) {
                    let prefix_before_close = &raw[..end_idx];
                    // Never lock when escaped or unescaped stuffed-wrapper recovery was used.
                    let has_escaped_or_stuffed = prefix_before_close.contains("&lt;")
                        || prefix_before_close.contains("&#60;")
                        || recover_escaped_body_from_thinking_wrapper_with_mode(raw, true)
                            .is_some();
                    // Only lock if there is no narrative prose before the opening thinking tag.
                    let open_start = [
                        "<think_nya~>",
                        "<think_nya>",
                        "<thinking>",
                        "<thought>",
                        "<think>",
                        "<report_nya~>",
                        "<report_nya>",
                        "<recorder_thinking>",
                        "<antml:thinking>",
                        "<seed:think>",
                        "<reasoning>",
                        "<scratchpad>",
                        "<cot>",
                        "<｜begin▁of▁thinking｜>",
                        "<|begin_of_thought|>",
                        "<|begin_of_thinking|>",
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
                    if !has_escaped_or_stuffed && !prefix_has_prose {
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

    #[test]
    fn sanitize_output_replays_178_json_and_strips_expanded_stop_tokens() {
        let raw = concat!(
            "<think_nya>\n",
            "草稿：\n\n&lt;game&gt;\n（场景：由远及近）旧草稿内容。（结尾停在这里）\n&lt;/game&gt;\n",
            "顺序：\n&lt;game&gt;...&lt;/game&gt;\n&lt;summary&gt;...&lt;/summary&gt;\n",
            "好，写。&lt;｜end▁of▁thinking｜&gt;&lt;game&gt;\n",
            "阁楼外雾色渐浓，煤气灯在潮湿的玻璃窗上投下微光。\n",
            "&lt;/game&gt;\n",
            "&lt;StatusPlaceHolderImpl/&gt;\n",
            "</think_nya><!--</think>-->"
        );
        let res = sanitize_output(raw, SanitizeProfile::MainTurnCommit);
        assert!(res.clean_text.contains("阁楼外雾色渐浓"));
        assert!(!res.clean_text.contains("旧草稿内容"));
        assert!(!res.clean_text.contains("end▁of▁thinking"));
        assert!(res.thinking.as_deref().unwrap_or("").contains("旧草稿内容"));

        // Expanded STOP_TOKENS_RE (including stray reasoning tokens with empty tail, DeepSeek sentence/role tokens, Gemma turns, Llama INST)
        let stray = "<｜begin▁of▁sentence｜><｜Assistant｜>[INST]窗外细雨绵绵。[/INST]<start_of_turn><end_of_turn><｜end▁of▁sentence｜><｜end▁of▁thinking｜><|end_of_thought|><|end_of_thinking|>";
        let res_stray = sanitize_output(stray, SanitizeProfile::MainTurnCommit);
        assert_eq!(res_stray.clean_text.trim(), "窗外细雨绵绵。");
        assert!(res_stray.stripped_artifacts.contains(&"stop_token"));

        // Orphan native reasoning delimiter splits thinking cleanly
        let orphan_native = "梳理人物关系与时间线。<|end_of_thought|>\n她转过身来，轻声道谢。";
        let res_orphan = sanitize_output(orphan_native, SanitizeProfile::MainTurnCommit);
        assert_eq!(res_orphan.clean_text, "她转过身来，轻声道谢。");
        assert_eq!(res_orphan.thinking.as_deref(), Some("梳理人物关系与时间线。"));
        assert!(res_orphan.stripped_artifacts.contains(&"orphan_close_think"));

        // Stray trailing `</think>` with empty tail must NOT wipe prose
        let trailing_close = "晚风拂过石阶，灯笼微微晃动。\n</think>";
        let res_trail = sanitize_output(trailing_close, SanitizeProfile::MainTurnCommit);
        assert!(res_trail.clean_text.contains("晚风拂过石阶，灯笼微微晃动。"));
        assert!(res_trail.thinking.is_none());
    }

    #[test]
    fn stream_sanitizer_handles_draft_to_delimiter_ticks_and_rfind_with_think_comment() {
        // 1. Streaming ticks inside stuffed `<think_nya>`: draft must NOT flash before real delimiter arrives.
        let mut s1 = StreamSanitizer::new();
        let tick_draft = concat!(
            "<think_nya>\n",
            "草稿：\n\n&lt;game&gt;\n",
            "（场景：由远及近）这是一段超过四十个字的草稿正文，用于测试流式传输时绝不能提前闪现草稿内容。（结尾停在这里）\n",
            "&lt;/game&gt;\n",
            "嗯，需要补充细节。"
        );
        let (p_draft, t_draft) = s1.extract(tick_draft, true);
        assert!(
            p_draft.is_empty(),
            "draft block preceded by 草稿： must not flash during streaming, got: {p_draft}"
        );
        assert!(t_draft.unwrap_or_default().contains("需要补充细节"));

        let tick_real = format!(
            "{tick_draft}\n好，写。&lt;｜end▁of▁thinking｜&gt;&lt;game&gt;\n灰雾阁楼的煤油灯轻轻摇曳。"
        );
        let (p_real, t_real) = s1.extract(&tick_real, true);
        assert!(p_real.contains("灰雾阁楼的煤油灯轻轻摇曳。"), "got: {p_real}");
        assert!(!p_real.contains("草稿正文"));
        assert!(t_real.unwrap_or_default().contains("好，写。"));

        // 2. Native `<｜end▁of▁thinking｜>` + `<!--</think>-->` + `.rfind()` locking
        let mut s2 = StreamSanitizer::new();
        let tick1 = "<｜begin▁of▁thinking｜>先回忆旧约定，避免误写 </think> 标签。<｜end▁of▁thinking｜><!--</think>-->\n第一句正文。";
        let (p1, t1) = s2.extract(tick1, true);
        assert_eq!(p1, "第一句正文。");
        assert!(t1.unwrap_or_default().contains("先回忆旧约定"));
        assert!(
            s2.locked_prose_start.is_some(),
            "StreamSanitizer should lock after `<｜end▁of▁thinking｜><!--</think>-->`"
        );

        let tick2 = format!("{tick1}第二句正文。");
        let (p2, _) = s2.extract(&tick2, true);
        assert_eq!(p2, "第一句正文。第二句正文。");
    }

    #[test]
    fn sidecar_message_for_parameterizes_task_label_without_persona_archive_copy() {
        for kind in [
            ProxyErrorKind::RelayEmptyCard,
            ProxyErrorKind::HtmlErrorPage,
            ProxyErrorKind::JsonErrorEnvelope,
        ] {
            let sparks_msg = kind.sidecar_message_for("续写灵感");
            assert!(
                sparks_msg.contains("续写灵感"),
                "expected task label in message: {sparks_msg}"
            );
            assert!(
                !sparks_msg.contains("人设档案"),
                "non-archive task must not mention 人设档案: {sparks_msg}"
            );
            assert!(
                !sparks_msg.contains("保留原有档案"),
                "non-archive task must not mention 保留原有档案: {sparks_msg}"
            );

            let fallback_msg = kind.sidecar_message_for("   ");
            assert!(fallback_msg.contains("旁路任务"));
        }

        // Legacy `sidecar_message()` stays intact for backward compatibility.
        assert!(!ProxyErrorKind::HtmlErrorPage.sidecar_message().is_empty());
    }

    #[test]
    fn trim_partial_streaming_tail_buffers_short_protocol_prefixes_without_cutting_prose() {
        for partial in [
            "<th",
            "<thi",
            "</thi",
            "<Upd",
            "<GlobalUpdateVariable_ns",
            "<tool",
            "<ant",
            "<func",
            "<Mem",
            "<sum",
            "<stage bg=\"rain\"",
            "<antml:invoke name=\"x\"",
        ] {
            let mut s = format!("夜雨落下。{partial}");
            trim_partial_streaming_tail(&mut s);
            assert_eq!(s, "夜雨落下。", "short partial `{partial}` must be buffered");
        }

        // Ordinary prose / HTML tags / comparisons must NOT be falsely trimmed.
        for prose in [
            "数值 x < 5",
            "I <3 tea",
            "正文 <cotton",
            "正文 <div class=\"hud\"",
        ] {
            let mut s = prose.to_string();
            trim_partial_streaming_tail(&mut s);
            assert_eq!(s, prose, "prose `{prose}` must not be trimmed");
        }
    }

    #[test]
    fn commit_strips_unclosed_aux_dsml_and_truncated_tool_call_tails() {
        // 1. Unclosed auxiliary DSML parameter (`think_nya` / `summary_nya`) must not leak in MainTurnCommit.
        let dsml_trunc = concat!(
            "<｜DSML｜calls>\n",
            "<｜DSML｜invoke name=\"soliumbra_reply\">\n",
            "<｜DSML｜parameter name=\"game_content\" string=\"true\">窗外雨声渐密，她轻声应答。</｜DSML｜parameter>\n",
            "<｜DSML｜parameter name=\"summary_nya\" string=\"true\">【时空与在场】被截断的摘要不应泄露"
        );
        let res = sanitize_output(dsml_trunc, SanitizeProfile::MainTurnCommit);
        assert!(res.clean_text.contains("窗外雨声渐密，她轻声应答。"));
        assert!(!res.clean_text.contains("【时空与在场】"));
        assert!(!res.clean_text.contains("DSML"));

        let dsml_think_trunc = "<｜DSML｜parameter name=\"think_nya\" string=\"true\">未闭合的思考内容";
        let res_think = sanitize_output(dsml_think_trunc, SanitizeProfile::MainTurnCommit);
        assert!(res_think.clean_text.trim().is_empty(), "got: {}", res_think.clean_text);

        // Unclosed narrative DSML parameter preserves prose.
        let dsml_story_trunc = "<｜DSML｜parameter name=\"game_content\" string=\"true\">雨滴敲打着窗棂。";
        let res_story = sanitize_output(dsml_story_trunc, SanitizeProfile::MainTurnCommit);
        assert_eq!(res_story.clean_text.trim(), "雨滴敲打着窗棂。");

        // 2. Unclosed <tool_call>, <function_calls>, and <antml:invoke> tails stripped in MainTurnCommit.
        let tool_trunc = "她合上书页。<tool_call>{\"name\":\"roll\",\"arguments\":{\"d\":20";
        let res_tool = sanitize_output(tool_trunc, SanitizeProfile::MainTurnCommit);
        assert_eq!(res_tool.clean_text, "她合上书页。");

        let fn_trunc = "风吹过长廊。<function_calls><invoke name=\"lookup\"><param>abc";
        let res_fn = sanitize_output(fn_trunc, SanitizeProfile::MainTurnCommit);
        assert_eq!(res_fn.clean_text, "风吹过长廊。");

        let antml_trunc = "灯火摇曳。<antml:invoke name=\"secret\">truncated payload";
        let res_antml = sanitize_output(antml_trunc, SanitizeProfile::MainTurnCommit);
        assert_eq!(res_antml.clean_text, "灯火摇曳。");
    }

    #[test]
    fn html_error_detection_allows_card_widgets_with_numeric_values_and_catches_bare_or_comment_prefixed_errors() {
        // False-positive regression: legitimate card widgets with font-weight: 500, max-width: 500px,
        // HP: 500, Room 403, or 520 MUST NOT be aborted as HtmlErrorPage in MainTurnCommit.
        let styled_widget = concat!(
            "<div class=\"status-card\">",
            "<style>.status-card{font-weight: 500; max-width: 500px; color: #eee}</style>",
            "<div>HP: 500 / Room 403 / 好感度 520</div>",
            "</div>"
        );
        assert_eq!(
            detect_proxy_error(styled_widget, SanitizeProfile::MainTurnCommit),
            None
        );

        let full_doc_widget = concat!(
            "<!DOCTYPE html><html><head><title>状态面板</title>",
            "<style>body{font-weight:500;max-width:500px}</style></head>",
            "<body><h1>Room 403</h1><p>HP: 500 · 纪念日 520</p></body></html>"
        );
        assert_eq!(
            detect_proxy_error(full_doc_widget, SanitizeProfile::MainTurnCommit),
            None
        );

        let comment_prefixed_widget = concat!(
            "<!-- status widget -->\n",
            "<div class=\"hud\"><style>.hud{font-weight:500}</style><span>HP: 500</span></div>"
        );
        assert_eq!(
            detect_proxy_error(comment_prefixed_widget, SanitizeProfile::MainTurnCommit),
            None
        );

        // False-negative regression: comment-prefixed HTML error page (even without <style>)
        // and short bare <h1>/<center>/<body> HTTP error fragments MUST be caught.
        let comment_prefixed_err = "<!-- proxy banner -->\n<!DOCTYPE html><html><head><title>502 Bad Gateway</title></head><body><h1>502 Bad Gateway</h1></body></html>";
        assert_eq!(
            detect_proxy_error(comment_prefixed_err, SanitizeProfile::MainTurnCommit),
            Some(ProxyErrorKind::HtmlErrorPage)
        );
        assert_eq!(
            detect_proxy_error(comment_prefixed_err, SanitizeProfile::SidecarPlainText),
            Some(ProxyErrorKind::HtmlErrorPage)
        );

        let comment_prefixed_http_status = "<!-- relay edge -->\n<html><head><title>Error 503</title></head><body><p>Status: 503</p></body></html>";
        assert_eq!(
            detect_proxy_error(comment_prefixed_http_status, SanitizeProfile::MainTurnCommit),
            Some(ProxyErrorKind::HtmlErrorPage)
        );

        for bare_fragment in [
            "<center><h1>502 Bad Gateway</h1></center>",
            "<h1>503 Service Unavailable</h1>",
            "<body><h2>HTTP 504</h2><p>Upstream error</p></body>",
            "<!-- edge -->\n<center><h1>403</h1></center>",
        ] {
            assert_eq!(
                detect_proxy_error(bare_fragment, SanitizeProfile::MainTurnCommit),
                Some(ProxyErrorKind::HtmlErrorPage),
                "MainTurnCommit should detect bare error fragment: {bare_fragment}"
            );
            assert_eq!(
                detect_proxy_error(bare_fragment, SanitizeProfile::SidecarPlainText),
                Some(ProxyErrorKind::HtmlErrorPage),
                "SidecarPlainText should detect bare error fragment: {bare_fragment}"
            );
        }

        // Styled error card with explicit HTTP/error context is still caught.
        let styled_http_err = "<div><style>.err{color:red}</style><p>Error: 524</p></div>";
        assert_eq!(
            detect_proxy_error(styled_http_err, SanitizeProfile::MainTurnCommit),
            Some(ProxyErrorKind::HtmlErrorPage)
        );
    }

    #[test]
    fn sidecar_safety_refusal_firewall_blocks_refusals_without_touching_rp_or_valid_sidecars() {
        let zh_refusal = "抱歉，我无法满足这个请求。内容涉及敏感和成人色情描写，不符合内容安全政策。";
        let zh_think_refusal =
            "<think>检查输入内容涉及敏感词</think>作为人工智能语言模型，我无法处理或总结包含露骨性内容的文本。";
        let en_refusal = "I'm sorry, but I cannot assist with this request because it involves sexually explicit content that violates my safety guidelines.";

        for sample in [zh_refusal, zh_think_refusal, en_refusal] {
            let plain = sanitize_output(sample, SanitizeProfile::SidecarPlainText);
            assert_eq!(
                plain.proxy_error,
                Some(ProxyErrorKind::SafetyRefusal),
                "SidecarPlainText must intercept safety refusal: {sample}"
            );
            let structured = sanitize_output(sample, SanitizeProfile::SidecarStructured);
            assert_eq!(
                structured.proxy_error,
                Some(ProxyErrorKind::SafetyRefusal),
                "SidecarStructured must intercept safety refusal: {sample}"
            );
            // Main-turn RP must NEVER be blocked by the sidecar refusal firewall.
            let main_commit = sanitize_output(sample, SanitizeProfile::MainTurnCommit);
            assert_eq!(
                main_commit.proxy_error, None,
                "MainTurnCommit must never be blocked by sidecar safety refusal detector"
            );
        }

        // Valid structured sidecar outputs must never false-positive even if narrative mentions refusal/policy words.
        let valid_dossier = "===NPC:叶婉君===\n[在场状态] 在场\n[本质之是] 表面克制守礼，实则暗藏执念。\n[在世诠释] 已知：对方刚刚拒绝了她的提议，声称“抱歉，我无法满足这个要求”。";
        assert_eq!(
            sanitize_output(valid_dossier, SanitizeProfile::SidecarPlainText).proxy_error,
            None
        );

        let valid_json = r#"{"schemaVersion":1,"actors":[{"actorId":"npc_1","baseRevision":0,"ops":[{"op":"noOp","reason":"I cannot verify without evidence"}]}]}"#;
        assert_eq!(
            sanitize_output(valid_json, SanitizeProfile::SidecarStructured).proxy_error,
            None
        );

        let valid_summary = "【剧情脉络】\n角色明确拒绝了不合理要求并转身离开。\n【硬事实与未决账本】\n- 欠款 300,000 未结清。";
        assert_eq!(
            sanitize_output(valid_summary, SanitizeProfile::SidecarPlainText).proxy_error,
            None
        );

        assert!(!ProxyErrorKind::SafetyRefusal.sidecar_message().is_empty());
        assert!(ProxyErrorKind::SafetyRefusal
            .sidecar_message_for("意识档案")
            .contains("意识档案"));
    }
}
