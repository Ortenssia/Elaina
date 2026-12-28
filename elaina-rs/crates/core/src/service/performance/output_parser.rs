//! Post-generation LLM output parsing: thinking/CoT block extraction, escaped body
//! recovery, streaming preview state, Direct Narrative metadata/beat parsing, and
//! `stat_data` story-time extraction.
//!
//! Extracted from `prompt_assembler.rs` to separate post-generation output parsing from
//! pre-generation prompt assembly while preserving all public re-exports.

use serde_json::Value;

use crate::domain::stage::{
    CameraCue, PresenceLevel, RegexScript, SceneDirective, StageBeat, StageSurface,
    STAGE_BEAT_SCHEMA_ID,
};
use crate::service::performance::prompt_assembler::strip_status_blocks_for_prompt;
use crate::service::performance::scene_compiler::clean_opening_speech_text;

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
    let (open_close, close_end) =
        crate::service::performance::output_sanitizer::find_matching_close_tag_ci_span(
            text,
            search_from,
            tag_name,
        )?;
    let block_end = close_end + trailing_think_comment_len(&text[close_end..]);
    Some((open_close, block_end))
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
    use serde_json::json;

    #[test]
    fn extract_thinking_blocks_strips_cot_and_keeps_visible_narrative() {
        let raw = "<think>内部分析</think>\n真正的正文内容。";
        let (visible, thinking) = extract_thinking_blocks(raw);
        assert_eq!(visible.trim(), "真正的正文内容。");
        assert_eq!(thinking.as_deref(), Some("内部分析"));
    }

    #[test]
    fn extract_stream_preview_and_thinking_tracks_unclosed_think_wrapper() {
        let mut state = StreamPreviewState::default();
        let (preview1, think1) = state.extract("<think>推理中...", true);
        assert!(preview1.is_empty());
        assert_eq!(think1.as_deref(), Some("推理中..."));

        let (preview2, think2) = state.extract("<think>推理中...</think>台词出现。", true);
        assert_eq!(preview2.trim(), "台词出现。");
        assert_eq!(think2.as_deref(), Some("推理中..."));
    }

    #[test]
    fn parse_direct_narrative_output_extracts_scene_and_emotion_beats() {
        let raw = r#"<stage scene="old_library" mood="happy" />
「终于等到你了。」"#;
        let (beats, _, _, _) = parse_direct_narrative_output(raw, "elaina", "zh", &[]);
        assert!(!beats.is_empty());
        assert!(beats[0].display_text.contains("终于等到你了"));
        assert_eq!(beats[0].emotion, "happy");
        assert_eq!(
            beats[0]
                .scene_directive
                .as_ref()
                .map(|s| s.scene_tag.as_str()),
            Some("old_library")
        );
    }

    #[test]
    fn extract_story_time_label_reads_nested_world_time_fields() {
        let stat = json!({
            "世界": { "天数": 3, "日期": "10月14日", "时段": "黄昏" }
        });
        assert_eq!(
            extract_story_time_label_from_stat_data(&stat).as_deref(),
            Some("第3天 10月14日 黄昏")
        );
    }
}
