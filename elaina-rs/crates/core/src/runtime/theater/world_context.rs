//! Pure lore calendar/schedule parsing, audience-scope filtering, and
//! `WorldInferencePostRenderContext` preparation for Theater turns.
//!
//! Extracted from `runtime/theater/helpers.rs` to keep world-inference & calendar
//! domain extraction isolated from general Theater runtime glue.

use super::*;

fn is_mostly_ascii(text: &str) -> bool {
    let mut total = 0usize;
    let mut ascii = 0usize;
    for ch in text.chars() {
        if ch.is_whitespace() {
            continue;
        }
        total += 1;
        if ch.is_ascii() {
            ascii += 1;
        }
    }
    total > 0 && ascii * 100 >= total * 85
}

fn contains_ascii_phrase(lower_text: &str, words: &[&str]) -> bool {
    if words.is_empty() {
        return false;
    }
    let tokens: Vec<&str> = lower_text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    tokens.windows(words.len()).any(|w| w == words)
}

fn has_negation_or_conditional_clause(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    const ZH_MARKERS: &[&str] = &[
        "不", "未", "无", "非", "别", "莫", "否", "仅", "只", "除非", "但是", "但", "然而",
        "不过", "却", "否则", "如果", "若", "倘若", "假如", "前提", "例外", "禁止", "不得",
        "取消", "暂停", "延期", "改期", "停办", "作废", "不再",
    ];
    if ZH_MARKERS.iter().any(|m| trimmed.contains(m)) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    const EN_WORDS: &[&str] = &[
        "not",
        "no",
        "never",
        "neither",
        "nor",
        "none",
        "without",
        "unless",
        "except",
        "excepting",
        "only",
        "but",
        "however",
        "although",
        "though",
        "if",
        "provided",
        "cancelled",
        "canceled",
        "postponed",
        "suspended",
    ];
    if EN_WORDS.iter().any(|w| contains_ascii_word(&lower, w)) {
        return true;
    }
    contains_ascii_phrase(&lower, &["called", "off"])
        || contains_ascii_phrase(&lower, &["no", "longer"])
}

fn starts_with_dangling_conditional(text: &str) -> bool {
    let trimmed = text.trim();
    const ZH_PREFIXES: &[&str] = &[
        "如果", "若", "倘若", "假如", "只要", "除非", "虽然", "尽管", "即便", "即使",
    ];
    if ZH_PREFIXES.iter().any(|p| trimmed.starts_with(p)) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    let first_word = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .find(|s| !s.is_empty())
        .unwrap_or("");
    matches!(
        first_word,
        "if" | "unless" | "although" | "though" | "while" | "provided"
    )
}

/// Bounded scene window helper for `WorldInferenceInput::scene_text` (trigger & invalidation
/// scanning only; never emitted as a premise snippet).
fn compact_scene_text_window(raw: &str, max_chars: usize) -> String {
    let collapsed = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = collapsed.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        trimmed.chars().take(max_chars).collect()
    }
}

/// Clause-safe premise snippet compaction.
/// Never slices mid-clause or drops a trailing negation/conditional/exception clause;
/// returns an empty string when no safe complete sentence or clause fits within `max_chars`
/// so callers omit the premise whole rather than distorting its meaning.
pub(super) fn compact_world_premise_snippet(raw: &str, max_chars: usize) -> String {
    let collapsed = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = collapsed.trim();
    if trimmed.is_empty() || max_chars == 0 {
        return String::new();
    }
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }

    // Scan depth-0 sentence and clause boundaries without breaking inside brackets/parentheses
    // or inside English `Month Day, YYYY` dates.
    let mut bracket_depth: usize = 0;
    let mut best_sentence: Option<(usize, usize)> = None; // (end_byte, clause_count)
    let mut best_clause: Option<(usize, usize)> = None; // (end_byte, clause_count)
    let mut clause_count: usize = 0;
    let mut prev_char: Option<char> = None;

    let mut iter = trimmed.char_indices().peekable();
    while let Some((idx, ch)) = iter.next() {
        let next_char = iter.peek().map(|&(_, c)| c);
        match ch {
            '(' | '（' | '[' | '【' | '「' | '《' => {
                bracket_depth += 1;
                prev_char = Some(ch);
                continue;
            }
            ')' | '）' | ']' | '】' | '」' | '》' => {
                bracket_depth = bracket_depth.saturating_sub(1);
                prev_char = Some(ch);
                continue;
            }
            _ => {}
        }

        if bracket_depth == 0 {
            let after_byte = idx + ch.len_utf8();
            let is_ascii_period_boundary = ch == '.'
                && !(prev_char.is_some_and(|p| p.is_ascii_digit())
                    && next_char.is_some_and(|n| n.is_ascii_digit()))
                && next_char.is_none_or(|n| n.is_whitespace());
            let is_sentence_delim =
                matches!(ch, '。' | '！' | '？' | '!' | '?') || is_ascii_period_boundary;
            let is_clause_delim = if matches!(ch, '；' | ';' | '，' | ',') {
                if ch == ',' {
                    let before = &trimmed[..idx];
                    let after = &trimmed[after_byte..];
                    !(ends_with_english_month_day(before) && starts_with_four_digit_year(after))
                } else {
                    true
                }
            } else {
                false
            };

            if is_sentence_delim {
                clause_count += 1;
                let candidate = trimmed[..after_byte].trim();
                if !candidate.is_empty() && candidate.chars().count() <= max_chars {
                    best_sentence = Some((after_byte, clause_count));
                }
            } else if is_clause_delim {
                clause_count += 1;
                let candidate = trimmed[..idx]
                    .trim()
                    .trim_end_matches(['，', ',', '；', ';', '：', ':'])
                    .trim();
                if !candidate.is_empty() && candidate.chars().count() <= max_chars {
                    best_clause = Some((after_byte, clause_count));
                }
            }
        }
        prev_char = Some(ch);
    }

    let (chosen_end, chosen_clauses, is_sentence) = match (best_sentence, best_clause) {
        (Some((se, sc)), _) => (se, sc, true),
        (None, Some((ce, cc))) => (ce, cc, false),
        (None, None) => return String::new(),
    };

    let selected = if is_sentence {
        trimmed[..chosen_end].trim()
    } else {
        trimmed[..chosen_end]
            .trim()
            .trim_end_matches(['，', ',', '；', ';', '：', ':'])
            .trim()
    };
    if selected.is_empty() || selected.chars().count() > max_chars {
        return String::new();
    }

    let remainder = trimmed[chosen_end..].trim();
    if !remainder.is_empty() {
        if has_negation_or_conditional_clause(remainder) {
            return String::new();
        }
        if chosen_clauses == 1 && starts_with_dangling_conditional(selected) {
            return String::new();
        }
    }

    selected.to_string()
}

fn is_cancelled_or_suspended_schedule(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    const ZH_CANCEL_MARKERS: &[&str] = &[
        "已取消",
        "取消",
        "停办",
        "暂停",
        "作废",
        "延期",
        "改期",
        "不再举行",
        "不再举办",
    ];
    if ZH_CANCEL_MARKERS.iter().any(|m| trimmed.contains(m)) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    const EN_CANCEL_WORDS: &[&str] = &["cancelled", "canceled", "postponed", "suspended"];
    if EN_CANCEL_WORDS.iter().any(|w| contains_ascii_word(&lower, w)) {
        return true;
    }
    contains_ascii_phrase(&lower, &["called", "off"])
        || contains_ascii_phrase(&lower, &["no", "longer"])
}

const LORE_CALENDAR_MAX_LINES_PER_ENTRY: usize = 200;
pub(super) const LORE_CALENDAR_MAX_FACTS_PER_ENTRY: usize = 8;

fn is_explicit_public_actor(actor: &str) -> bool {
    let norm = actor.trim().to_ascii_lowercase();
    matches!(
        norm.as_str(),
        "public" | "all" | "everyone" | "公开" | "所有人" | "全员" | "众人" | "全镇" | "全城" | "公众"
    )
}

fn contains_ascii_word(lower_text: &str, word: &str) -> bool {
    lower_text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| tok == word)
}

fn has_private_epistemic_marker(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    const ZH_MARKERS: &[&str] = &[
        "私密", "秘密", "暗中", "内部", "独自", "未公开", "不公开", "机密", "潜入", "暗格",
        "背着", "密谈", "密信", "密室", "私下", "仅限", "保密", "隐瞒", "藏在", "偷偷",
        "暗地", "幕后", "无人知晓", "避开众人", "私信", "窃听", "偷看",
    ];
    if ZH_MARKERS.iter().any(|m| trimmed.contains(m)) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    const EN_MARKERS: &[&str] = &[
        "private",
        "secret",
        "confidential",
        "internal",
        "hidden",
        "covert",
        "offstage",
        "classified",
        "unwitnessed",
    ];
    EN_MARKERS.iter().any(|m| contains_ascii_word(&lower, m))
}

fn is_private_lore_schedule_text(text: &str) -> bool {
    if has_private_epistemic_marker(text) {
        return true;
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    const LORE_EXTRA_ZH_PRIVATE_MARKERS: &[&str] = &[
        "银行",
        "债务核查",
        "展期核查",
        "利息核查",
        "禁止外泄",
        "密谋",
        "内幕",
        "见不得光",
    ];
    if LORE_EXTRA_ZH_PRIVATE_MARKERS
        .iter()
        .any(|m| trimmed.contains(m))
    {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    const LORE_EXTRA_EN_PRIVATE_MARKERS: &[&str] = &[
        "restricted",
        "vault",
        "audit",
        "secretly",
        "covertly",
        "privately",
        "clandestine",
        "illicit",
    ];
    LORE_EXTRA_EN_PRIVATE_MARKERS
        .iter()
        .any(|m| contains_ascii_word(&lower, m))
}

fn is_whole_event_privacy_qualifier_clause(clause: &str) -> bool {
    let trimmed = clause
        .trim()
        .trim_matches(|c: char| {
            matches!(
                c,
                '(' | ')' | '（' | '）' | '[' | ']' | '【' | '】' | '「' | '」' | ' ' | '\t'
            )
        })
        .trim();
    if trimmed.is_empty() {
        return false;
    }
    const ZH_QUALIFIERS: &[&str] = &[
        "不公开",
        "未公开",
        "不对外公开",
        "仅限内部",
        "内部事务",
        "禁止外泄",
        "不得外泄",
        "保密",
        "严格保密",
        "高度机密",
        "绝密",
        "机密",
        "私密",
        "秘密",
    ];
    if ZH_QUALIFIERS.iter().any(|q| trimmed == *q) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    const EN_QUALIFIERS: &[&str] = &[
        "private",
        "private only",
        "confidential",
        "strictly confidential",
        "internal",
        "internal only",
        "restricted",
        "classified",
        "secret",
        "not public",
        "do not disclose",
    ];
    EN_QUALIFIERS.iter().any(|q| lower == *q)
}

fn ends_with_english_month_day(s: &str) -> bool {
    let tokens: Vec<&str> = s
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    let len = tokens.len();
    if len < 2 {
        return false;
    }
    if parse_english_month_name(tokens[len - 2]).is_some()
        && parse_ordinal_day_token(tokens[len - 1]).is_some()
    {
        return true;
    }
    // Also handle `September 15-18, 1602`
    if len >= 3
        && parse_english_month_name(tokens[len - 3]).is_some()
        && parse_ordinal_day_token(tokens[len - 2]).is_some()
        && parse_ordinal_day_token(tokens[len - 1]).is_some()
    {
        return true;
    }
    false
}

fn starts_with_four_digit_year(s: &str) -> bool {
    let trimmed = s.trim_start();
    let digits = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    digits == 4
}

fn split_lore_schedule_clauses(line: &str) -> Vec<(String, Option<char>)> {
    let mut clauses: Vec<(String, Option<char>)> = Vec::new();
    let mut buf = String::new();
    let mut iter = line.char_indices().peekable();
    while let Some((idx, ch)) = iter.next() {
        if matches!(ch, '。' | '；' | ';' | '，' | ',') {
            // Preserve commas inside English `Month Day, YYYY` dates (e.g. `September 15, 1602`).
            if ch == ',' {
                let rest = &line[idx + ch.len_utf8()..];
                if ends_with_english_month_day(&buf) && starts_with_four_digit_year(rest) {
                    buf.push(ch);
                    continue;
                }
            }
            let part = buf.trim();
            if !part.is_empty() {
                clauses.push((part.to_string(), Some(ch)));
            }
            buf.clear();
        } else {
            buf.push(ch);
        }
    }
    let tail = buf.trim();
    if !tail.is_empty() {
        clauses.push((tail.to_string(), None));
    }
    clauses
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LoreScheduleLineClassification {
    pub(super) audience: crate::domain::stage::WorldAudienceScope,
    pub(super) sanitized_text: String,
    pub(super) stripped_private_clauses: usize,
}

pub(super) fn classify_and_sanitize_lore_schedule_line(
    line: &str,
    section_is_private: bool,
) -> LoreScheduleLineClassification {
    use crate::domain::stage::WorldAudienceScope;

    let trimmed = line.trim();
    if trimmed.is_empty() {
        return LoreScheduleLineClassification {
            audience: WorldAudienceScope::Restricted,
            sanitized_text: "[restricted_lore_schedule]".to_string(),
            stripped_private_clauses: 0,
        };
    }

    let clauses = split_lore_schedule_clauses(trimmed);
    let total_clauses = clauses.len().max(1);

    // Fail-closed: an enclosing private/secret/internal heading or entry title forces Restricted.
    if section_is_private {
        return LoreScheduleLineClassification {
            audience: WorldAudienceScope::Restricted,
            sanitized_text: "[restricted_lore_schedule]".to_string(),
            stripped_private_clauses: total_clauses,
        };
    }

    // Identify the core schedule clause(s) carrying the date/weekday + event title/subject.
    let date_idx = clauses
        .iter()
        .position(|(c, _)| parse_lore_line_calendar_fact(c).is_some())
        .unwrap_or(0);
    let mut core_end_idx = date_idx;
    if let Some((date_clause, _)) = clauses.get(date_idx) {
        if normalize_schedule_subject_key(date_clause).is_empty() && date_idx + 1 < clauses.len() {
            core_end_idx = date_idx + 1;
        }
    }

    // Fail-closed: if the core schedule clause(s) themselves carry any private/internal marker,
    // classify the entire record as Restricted.
    if clauses[..=core_end_idx]
        .iter()
        .any(|(c, _)| is_private_lore_schedule_text(c))
    {
        return LoreScheduleLineClassification {
            audience: WorldAudienceScope::Restricted,
            sanitized_text: "[restricted_lore_schedule]".to_string(),
            stripped_private_clauses: total_clauses,
        };
    }

    // Inspect trailing clauses after the core schedule fact:
    // - A bare whole-event visibility qualifier (e.g. `，不公开`, `，禁止外泄`) marks the whole event Restricted.
    // - Any trailing clause with a private marker (e.g. `，亦有商贩借机暗中交易`) drops that clause
    //   and all subsequent clauses elaborating on the secret, leaving only the public schedule clauses.
    let mut keep_until = clauses.len();
    for idx in (core_end_idx + 1)..clauses.len() {
        let clause = &clauses[idx].0;
        if is_whole_event_privacy_qualifier_clause(clause) {
            return LoreScheduleLineClassification {
                audience: WorldAudienceScope::Restricted,
                sanitized_text: "[restricted_lore_schedule]".to_string(),
                stripped_private_clauses: total_clauses,
            };
        }
        if is_private_lore_schedule_text(clause) {
            keep_until = idx;
            break;
        }
    }

    let stripped_private_clauses = clauses.len().saturating_sub(keep_until);
    let mut sanitized = String::new();
    for (idx, (clause, _delim)) in clauses[..keep_until].iter().enumerate() {
        if idx > 0 {
            if let Some(prev_delim) = clauses[idx - 1].1 {
                sanitized.push(prev_delim);
                if matches!(prev_delim, ',' | ';') {
                    sanitized.push(' ');
                }
            } else {
                sanitized.push('，');
            }
        }
        sanitized.push_str(clause.trim());
    }

    let sanitized = sanitized.trim().to_string();
    if sanitized.is_empty() || is_private_lore_schedule_text(&sanitized) {
        return LoreScheduleLineClassification {
            audience: WorldAudienceScope::Restricted,
            sanitized_text: "[restricted_lore_schedule]".to_string(),
            stripped_private_clauses: total_clauses,
        };
    }

    LoreScheduleLineClassification {
        audience: WorldAudienceScope::Public,
        sanitized_text: sanitized,
        stripped_private_clauses,
    }
}

fn strip_ascii_word_prefix<'a>(s: &'a str, word: &str) -> Option<&'a str> {
    if s.len() < word.len() {
        return None;
    }
    let bytes = s.as_bytes();
    if !bytes[..word.len()].eq_ignore_ascii_case(word.as_bytes()) {
        return None;
    }
    if bytes.len() > word.len() && bytes[word.len()].is_ascii_alphanumeric() {
        return None;
    }
    Some(&s[word.len()..])
}

fn strip_leading_cn_or_ascii_num(s: &str, allow_zheng: bool) -> Option<(u8, &str)> {
    let ascii_len = s.bytes().take_while(|b| b.is_ascii_digit()).count();
    if ascii_len > 0 {
        let val = s[..ascii_len].parse::<u8>().ok()?;
        return Some((val, &s[ascii_len..]));
    }
    let cn_len: usize = s
        .chars()
        .take_while(|c| {
            matches!(
                c,
                '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十'
            ) || (allow_zheng && *c == '正')
        })
        .map(char::len_utf8)
        .sum();
    if cn_len > 0 {
        let val = parse_simple_cn_u8(&s[..cn_len])?;
        return Some((val, &s[cn_len..]));
    }
    None
}

fn strip_leading_date_or_weekday_token(s: &str, saw_schedule_cue: bool) -> Option<(&str, bool)> {
    let trimmed = s.trim_start_matches(|c: char| {
        matches!(
            c,
            ' ' | '\t'
                | '：'
                | ':'
                | '-'
                | '–'
                | '—'
                | '~'
                | '～'
                | '，'
                | ','
                | '、'
                | '。'
                | '.'
                | '；'
                | ';'
                | '·'
                | '•'
                | '|'
        )
    });
    if trimmed.is_empty() {
        return None;
    }

    // 1. Chinese weekday with optional leading `每` (`每周日`, `每星期一`, `每礼拜天`, `周日`, ...)
    const ZH_WEEKDAY_TOKENS: &[&str] = &[
        "每星期日", "每星期天", "每星期一", "每星期二", "每星期三", "每星期四", "每星期五",
        "每星期六", "每周日", "每周天", "每周一", "每周二", "每周三", "每周四", "每周五",
        "每周六", "每礼拜日", "每礼拜天", "每礼拜一", "每礼拜二", "每礼拜三", "每礼拜四",
        "每礼拜五", "每礼拜六", "星期日", "星期天", "星期一", "星期二", "星期三", "星期四",
        "星期五", "星期六", "周日", "周天", "周一", "周二", "周三", "周四", "周五", "周六",
        "礼拜日", "礼拜天", "礼拜一", "礼拜二", "礼拜三", "礼拜四", "礼拜五", "礼拜六",
    ];
    for tok in ZH_WEEKDAY_TOKENS {
        if let Some(rest) = trimmed.strip_prefix(tok) {
            return Some((rest, true));
        }
    }

    // 2. Chinese recurrence/temporal cue prefixes (`每年`, `每月`, `每逢`, `逢`, `定于`, `将于`)
    for cue in [
        "每年的", "每年", "每月的", "每月", "每周的", "每周", "每逢", "逢", "定于", "将于",
    ] {
        if let Some(rest) = trimmed.strip_prefix(cue) {
            return Some((rest, true));
        }
    }

    // 3. ASCII `YYYY[-/.]MM[-/.]DD` (+ optional range `~YYYY-MM-DD` / `-MM-DD` / `-DD`)
    {
        let bytes = trimmed.as_bytes();
        let y_len = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
        if y_len == 4 && y_len < bytes.len() && matches!(bytes[y_len], b'-' | b'/' | b'.') {
            let sep = bytes[y_len];
            let m_start = y_len + 1;
            let m_len = bytes[m_start..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count();
            let m_end = m_start + m_len;
            if (1..=2).contains(&m_len) && m_end < bytes.len() && bytes[m_end] == sep {
                let d_start = m_end + 1;
                let d_len = bytes[d_start..]
                    .iter()
                    .take_while(|b| b.is_ascii_digit())
                    .count();
                let d_end = d_start + d_len;
                if (1..=2).contains(&d_len) {
                    if let (Ok(m), Ok(d)) = (
                        trimmed[m_start..m_end].parse::<u8>(),
                        trimmed[d_start..d_end].parse::<u8>(),
                    ) {
                        if (1..=12).contains(&m) && (1..=31).contains(&d) {
                            let mut rest = &trimmed[d_end..];
                            if let Some((_, after_end)) = parse_ascii_date_range_tail(rest, m, d) {
                                rest = after_end;
                            }
                            return Some((rest, true));
                        }
                    }
                }
            }
        }
    }

    // 4. Chinese `[YYYY年]M月D[日|号]` (+ optional range `-18日` / `至18日` / `～9月18日` / `-10月2日`)
    {
        let mut cursor = trimmed;
        let y_len = cursor.bytes().take_while(|b| b.is_ascii_digit()).count();
        if (1..=4).contains(&y_len) {
            if let Some(after_y) = cursor[y_len..].strip_prefix('年') {
                cursor = after_y.trim_start();
            }
        }
        if let Some((m, after_m_num)) = strip_leading_cn_or_ascii_num(cursor, true) {
            if (1..=12).contains(&m) {
                if let Some(after_yue) = after_m_num.strip_prefix('月') {
                    let after_yue = after_yue.trim_start();
                    if let Some((d, after_d)) = strip_leading_cn_or_ascii_num(after_yue, false) {
                        if (1..=31).contains(&d) {
                            let (had_unit, after_unit) =
                                if let Some(r) = after_d.strip_prefix(['日', '号']) {
                                    (true, r)
                                } else {
                                    (false, after_d)
                                };
                            if let Some((_, after_range)) =
                                parse_cn_month_day_range_tail(after_unit, m, d, !had_unit)
                            {
                                return Some((after_range, true));
                            }
                            if had_unit {
                                return Some((after_unit, true));
                            }
                        }
                    }
                }
            }
        }
    }

    // 5. Chinese monthly day `初?D[日|号]` (+ optional range `-18日`)
    {
        let cursor = trimmed.strip_prefix('初').unwrap_or(trimmed);
        if let Some((d, after_d)) = strip_leading_cn_or_ascii_num(cursor, false) {
            if (1..=31).contains(&d) {
                let (had_unit, after_unit) = if let Some(r) = after_d.strip_prefix(['日', '号']) {
                    (true, r)
                } else {
                    (false, after_d)
                };
                if let Some((_, after_range)) =
                    parse_cn_day_only_range_tail(after_unit, d, !had_unit)
                {
                    return Some((after_range, true));
                }
                if had_unit {
                    return Some((after_unit, true));
                }
            }
        }
    }

    // 6. English recurrence cues (`every`, `each`, `monthly`, `weekly`, `annually`, `yearly`)
    for cue in [
        "annually", "yearly", "monthly", "weekly", "every", "each",
    ] {
        if let Some(rest) = strip_ascii_word_prefix(trimmed, cue) {
            return Some((rest, true));
        }
    }
    if saw_schedule_cue {
        for cue in ["month", "on", "the", "day", "of"] {
            if let Some(rest) = strip_ascii_word_prefix(trimmed, cue) {
                return Some((rest, true));
            }
        }
    }

    // 7. English weekday (`Sunday`..`Saturday`, plus short `Sun`..`Sat` after a cue)
    const EN_FULL_WEEKDAYS: &[&str] = &[
        "sundays",
        "sunday",
        "mondays",
        "monday",
        "tuesdays",
        "tuesday",
        "wednesdays",
        "wednesday",
        "thursdays",
        "thursday",
        "fridays",
        "friday",
        "saturdays",
        "saturday",
    ];
    for wd in EN_FULL_WEEKDAYS {
        if let Some(rest) = strip_ascii_word_prefix(trimmed, wd) {
            return Some((rest, true));
        }
    }
    if saw_schedule_cue {
        for wd in ["sun", "mon", "tues", "tue", "wed", "thurs", "thur", "thu", "fri", "sat"] {
            if let Some(rest) = strip_ascii_word_prefix(trimmed, wd) {
                return Some((rest, true));
            }
        }
    }

    // 8. English `Month Day([range])(, YYYY)?` or `Ordinal([range]) (of Month | Month | of every month)`
    let spans = ascii_word_spans(trimmed);
    if !spans.is_empty() && spans[0].0 == 0 {
        if let Some(m) = parse_english_month_name(spans[0].2) {
            if let Some(sp1) = spans.get(1) {
                let gap01 = &trimmed[spans[0].1..sp1.0];
                if gap01.chars().all(|c| c.is_whitespace() || c == '.') {
                    if let Some(d) = parse_ordinal_day_token(sp1.2) {
                        let mut end_idx = 1usize;
                        if let Some((_em, _ed, r_idx)) =
                            parse_english_range_after_day(trimmed, &spans, 1, m, d)
                        {
                            end_idx = r_idx;
                        }
                        if let Some(yr_sp) = spans.get(end_idx + 1) {
                            let gap_y = &trimmed[spans[end_idx].1..yr_sp.0];
                            if yr_sp.2.len() == 4
                                && yr_sp.2.bytes().all(|b| b.is_ascii_digit())
                                && gap_y.chars().all(|c| c.is_whitespace() || c == ',')
                            {
                                end_idx += 1;
                            }
                        }
                        return Some((&trimmed[spans[end_idx].1..], true));
                    }
                }
            }
        }
        if let Some(d) = parse_ordinal_day_token(spans[0].2) {
            let mut end_idx = 0usize;
            if let Some((_ed, r_idx)) = parse_english_day_only_range_after(trimmed, &spans, 0, d) {
                end_idx = r_idx;
            }
            if let Some(next_sp) = spans.get(end_idx + 1) {
                if next_sp.2.eq_ignore_ascii_case("of") {
                    if let Some(after_of) = spans.get(end_idx + 2) {
                        if parse_english_month_name(after_of.2).is_some() {
                            let mut final_idx = end_idx + 2;
                            if let Some(yr_sp) = spans.get(final_idx + 1) {
                                if yr_sp.2.len() == 4 && yr_sp.2.bytes().all(|b| b.is_ascii_digit())
                                {
                                    final_idx += 1;
                                }
                            }
                            return Some((&trimmed[spans[final_idx].1..], true));
                        }
                        if (after_of.2.eq_ignore_ascii_case("every")
                            || after_of.2.eq_ignore_ascii_case("each"))
                            && spans
                                .get(end_idx + 3)
                                .is_some_and(|sp| sp.2.eq_ignore_ascii_case("month"))
                        {
                            return Some((&trimmed[spans[end_idx + 3].1..], true));
                        }
                    }
                } else if parse_english_month_name(next_sp.2).is_some() {
                    let mut final_idx = end_idx + 1;
                    if let Some(yr_sp) = spans.get(final_idx + 1) {
                        if yr_sp.2.len() == 4 && yr_sp.2.bytes().all(|b| b.is_ascii_digit()) {
                            final_idx += 1;
                        }
                    }
                    return Some((&trimmed[spans[final_idx].1..], true));
                }
            }
        }
    }

    None
}

pub(super) fn normalize_schedule_subject_key(sanitized_text: &str) -> String {
    let mut cursor = sanitized_text.trim();
    let mut stripped_any_temporal = false;
    for _ in 0..8 {
        if let Some((rest, matched)) =
            strip_leading_date_or_weekday_token(cursor, stripped_any_temporal)
        {
            if rest.len() == cursor.len() {
                break;
            }
            cursor = rest;
            stripped_any_temporal |= matched;
        } else {
            break;
        }
    }

    cursor = cursor.trim_start_matches(|c: char| {
        matches!(
            c,
            ' ' | '\t'
                | '：'
                | ':'
                | '-'
                | '–'
                | '—'
                | '~'
                | '～'
                | '，'
                | ','
                | '、'
                | '。'
                | '.'
                | '；'
                | ';'
                | '·'
                | '•'
                | '|'
        )
    });
    if stripped_any_temporal {
        if let Some(rest) = cursor.strip_prefix('的') {
            if !rest.trim().is_empty() {
                cursor = rest.trim_start();
            }
        }
        const ZH_GENERIC_SCHEDULE_VERBS: &[&str] = &[
            "举行", "举办", "实施", "进行", "开展", "召开", "开启", "开始", "施行", "实行", "例行",
        ];
        for verb in ZH_GENERIC_SCHEDULE_VERBS {
            if let Some(rest) = cursor.strip_prefix(verb) {
                if !rest.trim().is_empty() {
                    cursor = rest.trim_start();
                    break;
                }
            }
        }
        const EN_GENERIC_SCHEDULE_VERBS: &[&str] = &[
            "holds", "hold", "held", "hosts", "host", "conducts", "conduct", "enforces", "enforce",
            "runs", "run",
        ];
        for verb in EN_GENERIC_SCHEDULE_VERBS {
            if let Some(rest) = strip_ascii_word_prefix(cursor, verb) {
                if !rest.trim().is_empty() {
                    cursor = rest.trim_start();
                    break;
                }
            }
        }
    }

    cursor
        .chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .take(48)
        .collect()
}

fn has_explicit_public_event_marker(
    evt: &crate::domain::stage::universal_state::TheaterUniversalEventRecord,
) -> bool {
    if evt.participants.iter().any(|p| is_explicit_public_actor(p)) {
        return true;
    }
    let summary = evt.summary.trim();
    if summary.is_empty() {
        return false;
    }
    const ZH_PUBLIC_MARKERS: &[&str] = &[
        "公开", "公告", "布告", "通告", "宣读", "宣布", "正式送达", "已送达", "张贴", "公示",
        "广播", "大庭广众", "当众", "全镇", "全城", "公开发布", "公函", "告示",
    ];
    if ZH_PUBLIC_MARKERS.iter().any(|m| summary.contains(m)) {
        return true;
    }
    let lower = summary.to_ascii_lowercase();
    const EN_PUBLIC_MARKERS: &[&str] = &[
        "public",
        "announced",
        "announcement",
        "proclaimed",
        "notice",
        "broadcast",
        "delivered",
    ];
    EN_PUBLIC_MARKERS
        .iter()
        .any(|m| contains_ascii_word(&lower, m))
}

pub(super) fn push_normalized_actor_keys(out: &mut Vec<String>, actor: &str, player_name: Option<&str>) {
    let actor_key = normalize_ontology_npc_key(actor);
    let actor_raw = actor.trim().to_ascii_lowercase();
    if !actor_key.is_empty() && !out.contains(&actor_key) {
        out.push(actor_key);
    }
    if !actor_raw.is_empty() && !out.contains(&actor_raw) {
        out.push(actor_raw);
    }
    if crate::domain::stage::universal_state::is_player_actor(actor, player_name) {
        if !out.iter().any(|k| k == "player") {
            out.push("player".to_string());
        }
        if let Some(pn) = player_name {
            let pk = normalize_ontology_npc_key(pn);
            if !pk.is_empty() && !out.contains(&pk) {
                out.push(pk);
            }
        }
    }
}

fn actor_matches_audience_keys(
    actor: &str,
    player_name: Option<&str>,
    audience_actor_keys: &[String],
) -> bool {
    let mut keys = Vec::new();
    push_normalized_actor_keys(&mut keys, actor, player_name);
    keys.iter()
        .any(|k| audience_actor_keys.iter().any(|ak| ak == k))
}

pub(super) fn commitment_world_audience(
    commitment: &crate::domain::stage::universal_state::TheaterUniversalCommitment,
    audience_actor_keys: &[String],
    visibility_scope: &TheaterSceneVisibilityScope,
    player_name: Option<&str>,
    combined_text: &str,
    restricted_blocked: bool,
) -> (crate::domain::stage::WorldAudienceScope, Vec<String>) {
    use crate::domain::stage::universal_state::TheaterAwarenessLevel;
    use crate::domain::stage::WorldAudienceScope;

    // Strict fail-closed: missing epistemic provenance NEVER defaults to Public!
    if commitment.epistemic.is_empty() || restricted_blocked {
        return (WorldAudienceScope::Restricted, Vec::new());
    }

    let mut known_disclosed_to: Vec<String> = Vec::new();
    let mut has_explicit_public_known = false;
    let mut has_any_non_known = false;
    let mut has_blocking_non_known = false;

    for view in &commitment.epistemic {
        match view.level {
            TheaterAwarenessLevel::Known => {
                if is_explicit_public_actor(&view.actor) {
                    has_explicit_public_known = true;
                } else {
                    push_normalized_actor_keys(&mut known_disclosed_to, &view.actor, player_name);
                }
            }
            TheaterAwarenessLevel::PartiallyInformed
            | TheaterAwarenessLevel::Unaware
            | TheaterAwarenessLevel::Misled => {
                has_any_non_known = true;
                if !visibility_scope.presence_known
                    || audience_actor_keys.is_empty()
                    || actor_matches_audience_keys(&view.actor, player_name, audience_actor_keys)
                {
                    has_blocking_non_known = true;
                }
            }
        }
    }

    let has_private_text = has_private_epistemic_marker(combined_text)
        || has_private_epistemic_marker(&commitment.status_note);

    // If any present actor (or unknown presence) is Unaware/Misled/PartiallyInformed, fail-closed.
    if has_blocking_non_known {
        return (WorldAudienceScope::Restricted, Vec::new());
    }

    // Explicit public audience entry with `Known`, no private/secret markers, and no blocking actors.
    if has_explicit_public_known
        && !has_private_text
        && (!has_any_non_known || visibility_scope.presence_known)
    {
        return (WorldAudienceScope::Public, Vec::new());
    }

    // When `presence_known == false`, NEVER treat a non-public commitment as public or disclosed.
    if !visibility_scope.presence_known {
        return (WorldAudienceScope::Restricted, Vec::new());
    }

    let all_present_known = !audience_actor_keys.is_empty()
        && audience_actor_keys
            .iter()
            .all(|ak| known_disclosed_to.iter().any(|dk| dk == ak));

    if all_present_known && !has_private_text && !visibility_scope.restricted {
        (WorldAudienceScope::Public, known_disclosed_to)
    } else if all_present_known && !has_private_text {
        (WorldAudienceScope::Restricted, known_disclosed_to)
    } else {
        (WorldAudienceScope::Restricted, Vec::new())
    }
}

pub(super) fn recent_event_world_audience(
    evt: &crate::domain::stage::universal_state::TheaterUniversalEventRecord,
    audience_actor_keys: &[String],
    visibility_scope: &TheaterSceneVisibilityScope,
    player_name: Option<&str>,
    restricted_blocked: bool,
) -> (crate::domain::stage::WorldAudienceScope, Vec<String>) {
    use crate::domain::stage::WorldAudienceScope;

    if restricted_blocked
        || has_private_epistemic_marker(&evt.summary)
        || has_private_epistemic_marker(&evt.location_name)
    {
        return (WorldAudienceScope::Restricted, Vec::new());
    }

    if has_explicit_public_event_marker(evt) {
        return (WorldAudienceScope::Public, Vec::new());
    }

    // Without explicit public visibility/announcement, require known scene presence
    // and explicit witness provenance covering the present audience.
    if !visibility_scope.presence_known || evt.participants.is_empty() {
        return (WorldAudienceScope::Restricted, Vec::new());
    }

    let mut witness_keys: Vec<String> = Vec::new();
    for participant in &evt.participants {
        push_normalized_actor_keys(&mut witness_keys, participant, player_name);
    }

    if !audience_actor_keys.is_empty()
        && audience_actor_keys
            .iter()
            .all(|ak| witness_keys.iter().any(|wk| wk == ak))
    {
        (WorldAudienceScope::Public, witness_keys)
    } else {
        (WorldAudienceScope::Restricted, witness_keys)
    }
}

fn is_markdown_table_separator(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() || !trimmed.contains('-') {
        return false;
    }
    trimmed
        .chars()
        .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn strip_markdown_line_prefix(raw_trimmed: &str) -> String {
    let mut s = raw_trimmed.trim();

    // Strip blockquote prefixes (`> `).
    while let Some(rest) = s.strip_prefix('>') {
        s = rest.trim_start();
    }

    // Handle Markdown table rows (`| col1 | col2 |`).
    if s.starts_with('|') && s.ends_with('|') && s.len() >= 2 {
        let cells: Vec<String> = s
            .trim_matches('|')
            .split('|')
            .map(|c| {
                c.trim()
                    .replace("**", "")
                    .replace("__", "")
                    .replace('`', "")
            })
            .filter(|c| !c.is_empty())
            .collect();
        return cells.join("：");
    }

    // Strip unordered bullet prefixes (`- `, `* `, `+ `, `• `, `· `, `— `).
    for prefix in ["- ", "* ", "+ ", "• ", "· ", "— ", "– "] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.trim_start();
            break;
        }
    }
    if s.starts_with('-') || s.starts_with('*') || s.starts_with('•') {
        let mut chars = s.chars();
        let first = chars.next();
        let rest = chars.as_str();
        if matches!(first, Some('-') | Some('*') | Some('•'))
            && !rest.starts_with('*')
            && !rest.starts_with('-')
        {
            s = rest.trim_start();
        }
    }

    // Strip numbered list prefixes (`1. `, `1) `, `1、`, `(1) `, `（1）`).
    if let Some(rest) = s
        .strip_prefix('(')
        .or_else(|| s.strip_prefix('（'))
    {
        let digits_len = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
        if (1..=3).contains(&digits_len) {
            let after_digits = &rest[digits_len..];
            if let Some(after_close) = after_digits
                .strip_prefix(')')
                .or_else(|| after_digits.strip_prefix('）'))
            {
                s = after_close.trim_start();
            }
        }
    } else {
        let digits_len = s.bytes().take_while(|b| b.is_ascii_digit()).count();
        if (1..=3).contains(&digits_len) {
            let after_digits = &s[digits_len..];
            if let Some(after_sep) = after_digits
                .strip_prefix(". ")
                .or_else(|| after_digits.strip_prefix(") "))
                .or_else(|| after_digits.strip_prefix('、'))
                .or_else(|| after_digits.strip_prefix("）"))
            {
                s = after_sep.trim_start();
            }
        }
    }

    s.replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .trim()
        .to_string()
}

pub(super) fn detect_lore_section_heading(raw_trimmed: &str) -> Option<(u8, String)> {
    let trimmed = raw_trimmed.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('#') {
        let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
        let level = hashes.clamp(1, 6) as u8;
        let heading = trimmed[hashes..].trim();
        return (!heading.is_empty()).then(|| (level, heading.to_string()));
    }
    if trimmed.chars().count() <= 40 {
        if (trimmed.starts_with('【') && trimmed.ends_with('】'))
            || (trimmed.starts_with('[') && trimmed.ends_with(']'))
            || (trimmed.starts_with('「') && trimmed.ends_with('」'))
        {
            let inner = trimmed
                .trim_start_matches(['【', '[', '「'])
                .trim_end_matches(['】', ']', '」'])
                .trim();
            return (!inner.is_empty()).then(|| (7, inner.to_string()));
        }
        if (trimmed.starts_with("**") && trimmed.ends_with("**") && trimmed.len() > 4)
            || (trimmed.starts_with("__") && trimmed.ends_with("__") && trimmed.len() > 4)
        {
            let inner = trimmed[2..trimmed.len() - 2].trim();
            if !inner.is_empty() && !inner.contains('：') && !inner.contains(':') {
                return Some((7, inner.to_string()));
            }
        }
        if (trimmed.ends_with('：') || trimmed.ends_with(':'))
            && !trimmed.starts_with(['-', '*', '+', '•', '|'])
        {
            let inner = trimmed.trim_end_matches(['：', ':']).trim();
            if !inner.is_empty() && inner.chars().count() <= 24 {
                return Some((7, inner.to_string()));
            }
        }
    }
    None
}

fn parse_simple_cn_u8(s: &str) -> Option<u8> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if s.chars().all(|c| c.is_ascii_digit()) {
        return s.parse::<u8>().ok();
    }
    let digit = |c: char| -> Option<u8> {
        match c {
            '一' | '正' => Some(1),
            '二' => Some(2),
            '三' => Some(3),
            '四' => Some(4),
            '五' => Some(5),
            '六' => Some(6),
            '七' => Some(7),
            '八' => Some(8),
            '九' => Some(9),
            _ => None,
        }
    };
    let chars: Vec<char> = s.chars().collect();
    if chars.len() == 1 {
        return if chars[0] == '十' {
            Some(10)
        } else {
            digit(chars[0])
        };
    }
    if let Some(pos) = chars.iter().position(|&c| c == '十') {
        let tens = if pos == 0 {
            1
        } else if pos == 1 {
            digit(chars[0])?
        } else {
            return None;
        };
        let ones = if pos + 1 == chars.len() {
            0
        } else if pos + 2 == chars.len() {
            digit(chars[pos + 1])?
        } else {
            return None;
        };
        return Some(tens * 10 + ones);
    }
    None
}

fn parse_english_month_name(tok: &str) -> Option<u8> {
    match tok.trim().to_ascii_lowercase().as_str() {
        "january" | "jan" => Some(1),
        "february" | "feb" => Some(2),
        "march" | "mar" => Some(3),
        "april" | "apr" => Some(4),
        "may" => Some(5),
        "june" | "jun" => Some(6),
        "july" | "jul" => Some(7),
        "august" | "aug" => Some(8),
        "september" | "sep" | "sept" => Some(9),
        "october" | "oct" => Some(10),
        "november" | "nov" => Some(11),
        "december" | "dec" => Some(12),
        _ => None,
    }
}

fn parse_ordinal_day_token(tok: &str) -> Option<u8> {
    let lower = tok.trim().to_ascii_lowercase();
    let trimmed = lower
        .strip_suffix("st")
        .or_else(|| lower.strip_suffix("nd"))
        .or_else(|| lower.strip_suffix("rd"))
        .or_else(|| lower.strip_suffix("th"))
        .unwrap_or(&lower);
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    trimmed
        .parse::<u8>()
        .ok()
        .filter(|d| (1..=31).contains(d))
}

fn ascii_word_spans(text: &str) -> Vec<(usize, usize, &str)> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphanumeric() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_alphanumeric() {
                i += 1;
            }
            out.push((start, i, &text[start..i]));
        } else {
            i += 1;
        }
    }
    out
}

fn is_cn_or_ascii_range_gap(gap: &str) -> bool {
    let trimmed = gap.trim();
    !trimmed.is_empty()
        && trimmed
            .chars()
            .all(|c| matches!(c, '-' | '–' | '—' | '~' | '～' | ' '))
        && trimmed
            .chars()
            .any(|c| matches!(c, '-' | '–' | '—' | '~' | '～'))
}

fn is_valid_day_boundary_after_cn_num(rest: &str) -> bool {
    match rest.chars().next() {
        None => true,
        Some(c) => matches!(
            c,
            ' ' | '\t'
                | '：'
                | ':'
                | '，'
                | ','
                | '。'
                | '；'
                | ';'
                | '）'
                | ')'
                | '】'
                | ']'
                | '」'
                | '、'
        ),
    }
}

fn parse_cn_month_day_range_tail<'a>(
    rest_after_start: &'a str,
    start_month: u8,
    start_day: u8,
    require_unit: bool,
) -> Option<((u8, u8), &'a str)> {
    let trimmed = rest_after_start.trim_start();
    let after_conn = trimmed
        .strip_prefix(['-', '–', '—', '~', '～', '至', '到'])?
        .trim_start();
    // Strip optional repeated `YYYY年` on the right-hand side (`1602年9月15日-1602年9月18日`).
    let mut rhs = after_conn;
    let y_len = rhs.bytes().take_while(|b| b.is_ascii_digit()).count();
    if (1..=4).contains(&y_len) {
        if let Some(after_y) = rhs[y_len..].strip_prefix('年') {
            rhs = after_y.trim_start();
        }
    }

    // 1. Cross-month or explicit month on RHS: `9月18日` / `10月2日`
    if let Some((end_m, after_m)) = strip_leading_cn_or_ascii_num(rhs, true) {
        if (1..=12).contains(&end_m) {
            if let Some(after_yue) = after_m.strip_prefix('月') {
                let after_yue = after_yue.trim_start();
                if let Some((end_d, after_d)) = strip_leading_cn_or_ascii_num(after_yue, false) {
                    if (1..=31).contains(&end_d) && (end_m != start_month || end_d >= start_day) {
                        if let Some(after_unit) = after_d.strip_prefix(['日', '号']) {
                            return Some(((end_m, end_d), after_unit));
                        }
                        if !require_unit && is_valid_day_boundary_after_cn_num(after_d) {
                            return Some(((end_m, end_d), after_d));
                        }
                    }
                }
            }
        }
    }

    // 2. Same-month day on RHS: `18日` / `18号`
    if let Some((end_d, after_d)) = strip_leading_cn_or_ascii_num(rhs, false) {
        if (1..=31).contains(&end_d) && end_d >= start_day {
            if let Some(after_unit) = after_d.strip_prefix(['日', '号']) {
                return Some(((start_month, end_d), after_unit));
            }
            if !require_unit && is_valid_day_boundary_after_cn_num(after_d) {
                return Some(((start_month, end_d), after_d));
            }
        }
    }

    None
}

fn parse_cn_day_only_range_tail<'a>(
    rest_after_start: &'a str,
    start_day: u8,
    require_unit: bool,
) -> Option<(u8, &'a str)> {
    let trimmed = rest_after_start.trim_start();
    let rhs = trimmed
        .strip_prefix(['-', '–', '—', '~', '～', '至', '到'])?
        .trim_start();
    let (end_d, after_d) = strip_leading_cn_or_ascii_num(rhs, false)?;
    if !(1..=31).contains(&end_d) || end_d < start_day {
        return None;
    }
    if let Some(after_unit) = after_d.strip_prefix(['日', '号']) {
        return Some((end_d, after_unit));
    }
    if !require_unit && is_valid_day_boundary_after_cn_num(after_d) {
        return Some((end_d, after_d));
    }
    None
}

fn parse_ascii_date_range_tail<'a>(
    rest_after_start: &'a str,
    start_month: u8,
    start_day: u8,
) -> Option<((u8, u8), &'a str)> {
    let trimmed = rest_after_start.trim_start();
    let rhs = if let Some(r) = trimmed.strip_prefix(['~', '～', '–', '—', '-', '至', '到']) {
        r.trim_start()
    } else if let Some(r) = strip_ascii_word_prefix(trimmed, "to") {
        r.trim_start()
    } else {
        return None;
    };

    let bytes = rhs.as_bytes();
    let first_len = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    if first_len == 0 {
        return None;
    }

    // 1. `YYYY[-/.]MM[-/.]DD`
    if first_len == 4 && first_len < bytes.len() && matches!(bytes[first_len], b'-' | b'/' | b'.') {
        let sep = bytes[first_len];
        let m_start = first_len + 1;
        let m_len = bytes[m_start..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        let m_end = m_start + m_len;
        if (1..=2).contains(&m_len) && m_end < bytes.len() && bytes[m_end] == sep {
            let d_start = m_end + 1;
            let d_len = bytes[d_start..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count();
            let d_end = d_start + d_len;
            if (1..=2).contains(&d_len) {
                if let (Ok(em), Ok(ed)) = (
                    rhs[m_start..m_end].parse::<u8>(),
                    rhs[d_start..d_end].parse::<u8>(),
                ) {
                    if (1..=12).contains(&em)
                        && (1..=31).contains(&ed)
                        && (em != start_month || ed >= start_day)
                    {
                        return Some(((em, ed), &rhs[d_end..]));
                    }
                }
            }
        }
    }

    // 2. `MM[-/.]DD`
    if (1..=2).contains(&first_len)
        && first_len < bytes.len()
        && matches!(bytes[first_len], b'-' | b'/' | b'.')
    {
        let sep = bytes[first_len];
        let d_start = first_len + 1;
        let d_len = bytes[d_start..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        let d_end = d_start + d_len;
        if (1..=2).contains(&d_len) && (d_end == bytes.len() || bytes[d_end] != sep) {
            if let (Ok(em), Ok(ed)) = (
                rhs[..first_len].parse::<u8>(),
                rhs[d_start..d_end].parse::<u8>(),
            ) {
                if (1..=12).contains(&em)
                    && (1..=31).contains(&ed)
                    && (em != start_month || ed >= start_day)
                {
                    return Some(((em, ed), &rhs[d_end..]));
                }
            }
        }
    }

    // 3. Bare `DD` (same month)
    if (1..=2).contains(&first_len) {
        let after_d = &rhs[first_len..];
        let boundary_ok = match after_d.chars().next() {
            None => true,
            Some(c) => {
                !c.is_ascii_alphanumeric() && !matches!(c, ':' | '-' | '/' | '.' | '年' | '月')
            }
        };
        if boundary_ok {
            if let Ok(ed) = rhs[..first_len].parse::<u8>() {
                if (1..=31).contains(&ed) && ed >= start_day {
                    return Some(((start_month, ed), after_d));
                }
            }
        }
    }

    None
}

fn parse_english_range_after_day(
    text: &str,
    spans: &[(usize, usize, &str)],
    day_span_idx: usize,
    start_month: u8,
    start_day: u8,
) -> Option<(u8, u8, usize)> {
    let next_sp = spans.get(day_span_idx + 1)?;
    let gap = &text[spans[day_span_idx].1..next_sp.0];
    let rhs_idx = if is_cn_or_ascii_range_gap(gap) {
        day_span_idx + 1
    } else if gap.chars().all(char::is_whitespace)
        && (next_sp.2.eq_ignore_ascii_case("to")
            || next_sp.2.eq_ignore_ascii_case("through")
            || next_sp.2.eq_ignore_ascii_case("thru"))
    {
        day_span_idx + 2
    } else {
        return None;
    };

    let rhs_sp = spans.get(rhs_idx)?;
    if let Some(em) = parse_english_month_name(rhs_sp.2) {
        let day2_sp = spans.get(rhs_idx + 1)?;
        let gap2 = &text[rhs_sp.1..day2_sp.0];
        if gap2.chars().all(|c| c.is_whitespace() || c == '.') {
            let ed = parse_ordinal_day_token(day2_sp.2)?;
            if em != start_month || ed >= start_day {
                return Some((em, ed, rhs_idx + 1));
            }
        }
        return None;
    }

    let ed = parse_ordinal_day_token(rhs_sp.2)?;
    if ed >= start_day {
        return Some((start_month, ed, rhs_idx));
    }
    None
}

fn parse_english_day_only_range_after(
    text: &str,
    spans: &[(usize, usize, &str)],
    day_span_idx: usize,
    start_day: u8,
) -> Option<(u8, usize)> {
    let next_sp = spans.get(day_span_idx + 1)?;
    let gap = &text[spans[day_span_idx].1..next_sp.0];
    let rhs_idx = if is_cn_or_ascii_range_gap(gap) {
        day_span_idx + 1
    } else if gap.chars().all(char::is_whitespace)
        && (next_sp.2.eq_ignore_ascii_case("to")
            || next_sp.2.eq_ignore_ascii_case("through")
            || next_sp.2.eq_ignore_ascii_case("thru"))
    {
        day_span_idx + 2
    } else {
        return None;
    };
    let rhs_sp = spans.get(rhs_idx)?;
    let ed = parse_ordinal_day_token(rhs_sp.2)?;
    if ed >= start_day {
        Some((ed, rhs_idx))
    } else {
        None
    }
}

fn parse_lore_specific_date(text: &str) -> Option<(i32, u8, u8, Option<u8>, Option<u8>)> {
    // 1. ASCII `YYYY-MM-DD`, `YYYY/MM/DD`, `YYYY.MM.DD` (+ optional range `~YYYY-MM-DD` / `-MM-DD` / `-DD`)
    let bytes = text.as_bytes();
    for i in 0..bytes.len() {
        if i + 8 > bytes.len() {
            break;
        }
        if !bytes[i].is_ascii_digit() || (i > 0 && bytes[i - 1].is_ascii_digit()) {
            continue;
        }
        let mut j = i;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        if j - i != 4 || j >= bytes.len() {
            continue;
        }
        let sep = bytes[j];
        if !matches!(sep, b'-' | b'/' | b'.') {
            continue;
        }
        let m_start = j + 1;
        let mut m_end = m_start;
        while m_end < bytes.len() && bytes[m_end].is_ascii_digit() {
            m_end += 1;
        }
        if !(1..=2).contains(&(m_end - m_start)) || m_end >= bytes.len() || bytes[m_end] != sep {
            continue;
        }
        let d_start = m_end + 1;
        let mut d_end = d_start;
        while d_end < bytes.len() && bytes[d_end].is_ascii_digit() {
            d_end += 1;
        }
        if !(1..=2).contains(&(d_end - d_start)) {
            continue;
        }
        if let (Ok(y), Ok(m), Ok(d)) = (
            text[i..j].parse::<i32>(),
            text[m_start..m_end].parse::<u8>(),
            text[d_start..d_end].parse::<u8>(),
        ) {
            if (1..=12).contains(&m) && (1..=31).contains(&d) {
                let (end_month, end_day) =
                    match parse_ascii_date_range_tail(&text[d_end..], m, d) {
                        Some(((em, ed), _)) => (Some(em), Some(ed)),
                        None => (None, None),
                    };
                return Some((y, m, d, end_month, end_day));
            }
        }
    }

    // 2. Chinese `YYYY年M月D日` / `YYYY年M月D号` (+ optional multi-day range)
    for (y_pos, _) in text.match_indices('年') {
        let before_y = &text[..y_pos];
        let y_digits: String = before_y
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        if y_digits.is_empty() || y_digits.len() > 4 {
            continue;
        }
        let after_y = &text[y_pos + '年'.len_utf8()..];
        let Some(m_pos) = after_y.find('月') else {
            continue;
        };
        let m_str = after_y[..m_pos].trim();
        let after_m = &after_y[m_pos + '月'.len_utf8()..];
        let after_m_trim = after_m.trim_start();
        let d_digits: String = after_m_trim
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        let rest_after_d = &after_m_trim[d_digits.len()..];
        let (Ok(y), Ok(m), Ok(d)) = (
            y_digits.parse::<i32>(),
            m_str.parse::<u8>(),
            d_digits.parse::<u8>(),
        ) else {
            continue;
        };
        if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
            continue;
        }
        if let Some(after_unit) = rest_after_d.strip_prefix(['日', '号']) {
            let (end_month, end_day) = match parse_cn_month_day_range_tail(after_unit, m, d, false)
            {
                Some(((em, ed), _)) => (Some(em), Some(ed)),
                None => (None, None),
            };
            return Some((y, m, d, end_month, end_day));
        }
        if let Some(((em, ed), _)) = parse_cn_month_day_range_tail(rest_after_d, m, d, true) {
            return Some((y, m, d, Some(em), Some(ed)));
        }
    }

    // 3. English `September 15, 1602` / `September 15-18, 1602` / `15 September 1602`
    let spans = ascii_word_spans(text);
    for i in 0..spans.len() {
        if let Some(m) = parse_english_month_name(spans[i].2) {
            if let Some(day_sp) = spans.get(i + 1) {
                let gap_md = &text[spans[i].1..day_sp.0];
                if gap_md.chars().all(|c| c.is_whitespace() || c == '.') {
                    if let Some(d) = parse_ordinal_day_token(day_sp.2) {
                        let (end_month, end_day, last_idx) =
                            match parse_english_range_after_day(text, &spans, i + 1, m, d) {
                                Some((em, ed, r_idx)) => (Some(em), Some(ed), r_idx),
                                None => (None, None, i + 1),
                            };
                        if let Some(yr_sp) = spans.get(last_idx + 1) {
                            let gap_y = &text[spans[last_idx].1..yr_sp.0];
                            if yr_sp.2.len() == 4
                                && yr_sp.2.bytes().all(|b| b.is_ascii_digit())
                                && gap_y.chars().all(|c| c.is_whitespace() || c == ',')
                            {
                                if let Ok(y) = yr_sp.2.parse::<i32>() {
                                    return Some((y, m, d, end_month, end_day));
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some(d) = parse_ordinal_day_token(spans[i].2) {
            let (end_day_opt, last_day_idx) =
                match parse_english_day_only_range_after(text, &spans, i, d) {
                    Some((ed, r_idx)) => (Some(ed), r_idx),
                    None => (None, i),
                };
            let month_idx = if spans
                .get(last_day_idx + 1)
                .is_some_and(|sp| sp.2.eq_ignore_ascii_case("of"))
            {
                last_day_idx + 2
            } else {
                last_day_idx + 1
            };
            if let Some(m_sp) = spans.get(month_idx) {
                if let Some(m) = parse_english_month_name(m_sp.2) {
                    if let Some(yr_sp) = spans.get(month_idx + 1) {
                        let gap_y = &text[m_sp.1..yr_sp.0];
                        if yr_sp.2.len() == 4
                            && yr_sp.2.bytes().all(|b| b.is_ascii_digit())
                            && gap_y.chars().all(|c| c.is_whitespace() || c == ',')
                        {
                            if let Ok(y) = yr_sp.2.parse::<i32>() {
                                let end_month = end_day_opt.map(|_| m);
                                return Some((y, m, d, end_month, end_day_opt));
                            }
                        }
                    }
                }
            }
        }
    }

    None
}

fn parse_lore_annual_date(text: &str) -> Option<(u8, u8, Option<u8>, Option<u8>)> {
    // 1. Scan EVERY occurrence of Chinese `M月D日` / `M月D号` / `M月D-D2日` / `M月D日-M2月D2日` / `九月十五日`
    for (m_pos, _) in text.match_indices('月') {
        let before_m = &text[..m_pos];
        let m_ascii: String = before_m
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        let month_opt = if !m_ascii.is_empty() {
            m_ascii.parse::<u8>().ok().filter(|m| (1..=12).contains(m))
        } else {
            let m_cn: String = before_m
                .chars()
                .rev()
                .take_while(|c| matches!(c, '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十' | '正'))
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            parse_simple_cn_u8(&m_cn).filter(|m| (1..=12).contains(m))
        };
        let Some(m) = month_opt else {
            continue;
        };

        let after_m = text[m_pos + '月'.len_utf8()..].trim_start();
        let d_ascii: String = after_m
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        let (day_opt, rest_after_d) = if !d_ascii.is_empty() {
            (
                d_ascii.parse::<u8>().ok().filter(|d| (1..=31).contains(d)),
                &after_m[d_ascii.len()..],
            )
        } else {
            let d_cn: String = after_m
                .chars()
                .take_while(|c| matches!(c, '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十'))
                .collect();
            let rest = &after_m[d_cn.len()..];
            (
                parse_simple_cn_u8(&d_cn).filter(|d| (1..=31).contains(d)),
                rest,
            )
        };
        let Some(d) = day_opt else {
            continue;
        };
        // Direct `日`/`号` + optional multi-day range (`-18日`, `至18日`, `～9月18日`, `-10月2日`).
        if let Some(after_unit) = rest_after_d.strip_prefix(['日', '号']) {
            let (end_month, end_day) = match parse_cn_month_day_range_tail(after_unit, m, d, false)
            {
                Some(((em, ed), _)) => (Some(em), Some(ed)),
                None => (None, None),
            };
            return Some((m, d, end_month, end_day));
        }
        // Range without unit on start day (`9月15-18日`, `9月15～18日`, `9月28-10月2日`).
        if let Some(((em, ed), _)) = parse_cn_month_day_range_tail(rest_after_d, m, d, true) {
            return Some((m, d, Some(em), Some(ed)));
        }
    }

    // 2. English `September 15`, `September 15-18`, `September 28 - October 2`, `15th of September`, `15-18 September`
    let spans = ascii_word_spans(text);
    for i in 0..spans.len() {
        if let Some(m) = parse_english_month_name(spans[i].2) {
            if let Some(next_sp) = spans.get(i + 1) {
                let gap = &text[spans[i].1..next_sp.0];
                if gap.chars().all(|c| c.is_whitespace() || c == '.') {
                    if let Some(d) = parse_ordinal_day_token(next_sp.2) {
                        let (end_month, end_day) =
                            match parse_english_range_after_day(text, &spans, i + 1, m, d) {
                                Some((em, ed, _)) => (Some(em), Some(ed)),
                                None => (None, None),
                            };
                        return Some((m, d, end_month, end_day));
                    }
                }
            }
        }
        if let Some(d) = parse_ordinal_day_token(spans[i].2) {
            let (end_day_opt, last_day_idx) =
                match parse_english_day_only_range_after(text, &spans, i, d) {
                    Some((ed, r_idx)) => (Some(ed), r_idx),
                    None => (None, i),
                };
            if let Some(next_sp) = spans.get(last_day_idx + 1) {
                if next_sp.2.eq_ignore_ascii_case("of") {
                    if let Some(month_sp) = spans.get(last_day_idx + 2) {
                        if let Some(m) = parse_english_month_name(month_sp.2) {
                            return Some((m, d, end_day_opt.map(|_| m), end_day_opt));
                        }
                    }
                } else if let Some(m) = parse_english_month_name(next_sp.2) {
                    return Some((m, d, end_day_opt.map(|_| m), end_day_opt));
                }
            }
        }
    }

    None
}

fn parse_lore_monthly_day(text: &str) -> Option<(u8, Option<u8>)> {
    // 1. Chinese `每月15日` / `每月15-18日` / `每月15日-18日` / `每月十五日` / `每逢15日` / `逢15日`
    for prefix in ["每月", "每逢", "逢"] {
        for (pos, _) in text.match_indices(prefix) {
            let after = text[pos + prefix.len()..].trim_start();
            let after = after.strip_prefix('初').unwrap_or(after);
            let d_ascii: String = after
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            let (day_opt, rest) = if !d_ascii.is_empty() {
                (
                    d_ascii.parse::<u8>().ok().filter(|d| (1..=31).contains(d)),
                    &after[d_ascii.len()..],
                )
            } else {
                let d_cn: String = after
                    .chars()
                    .take_while(|c| matches!(c, '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十'))
                    .collect();
                let r = &after[d_cn.len()..];
                (parse_simple_cn_u8(&d_cn).filter(|d| (1..=31).contains(d)), r)
            };
            let Some(d) = day_opt else {
                continue;
            };
            if let Some(after_unit) = rest.strip_prefix(['日', '号']) {
                let end_day = parse_cn_day_only_range_tail(after_unit, d, false).map(|(ed, _)| ed);
                return Some((d, end_day));
            }
            if let Some((ed, _)) = parse_cn_day_only_range_tail(rest, d, true) {
                return Some((d, Some(ed)));
            }
            // Enumeration separator `、` (e.g. `每月1、15日`) is NOT a contiguous range.
            if let Some(after_enum) = rest.strip_prefix('、') {
                let tail = after_enum.trim_start();
                let n = tail.bytes().take_while(|b| b.is_ascii_digit()).count();
                if n > 0 && (tail[n..].starts_with('日') || tail[n..].starts_with('号')) {
                    return Some((d, None));
                }
            }
        }
    }

    // 2. English `15th of every month` / `15th-18th of every month` / `monthly on the 15th`
    let lower = text.to_ascii_lowercase();
    if lower.contains("every month")
        || lower.contains("each month")
        || contains_ascii_word(&lower, "monthly")
    {
        let spans = ascii_word_spans(&lower);
        for (idx, sp) in spans.iter().enumerate() {
            let tok = sp.2;
            if let Some(d) = parse_ordinal_day_token(tok) {
                let has_ordinal_suffix = tok.ends_with("st")
                    || tok.ends_with("nd")
                    || tok.ends_with("rd")
                    || tok.ends_with("th");
                let prev_is_day_or_the = idx > 0
                    && matches!(spans[idx - 1].2, "day" | "the" | "on");
                let (end_day, end_idx) =
                    match parse_english_day_only_range_after(&lower, &spans, idx, d) {
                        Some((ed, r_idx)) => (Some(ed), r_idx),
                        None => (None, idx),
                    };
                let next_is_of = spans.get(end_idx + 1).map(|s| s.2) == Some("of");
                if has_ordinal_suffix || prev_is_day_or_the || next_is_of {
                    return Some((d, end_day));
                }
            }
        }
    }

    None
}

fn parse_lore_weekly_weekday(text: &str) -> Option<u8> {
    // 1. Chinese weekday patterns (explicitly excluding `"礼拜堂"` since only `"礼拜日"/"礼拜天"/"礼拜一".."礼拜六"` match).
    const ZH_WEEKDAYS: &[(&[&str], u8)] = &[
        (&["星期日", "星期天", "周日", "周天", "礼拜日", "礼拜天"], 0),
        (&["星期一", "周一", "礼拜一"], 1),
        (&["星期二", "周二", "礼拜二"], 2),
        (&["星期三", "周三", "礼拜三"], 3),
        (&["星期四", "周四", "礼拜四"], 4),
        (&["星期五", "周五", "礼拜五"], 5),
        (&["星期六", "周六", "礼拜六"], 6),
    ];
    for (patterns, wd) in ZH_WEEKDAYS {
        if patterns.iter().any(|p| text.contains(p)) {
            return Some(*wd);
        }
    }

    // 2. English weekday patterns (word-boundary matched to avoid `"sunny"` matching `"sun"`).
    let tokens: Vec<String> = text
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_ascii_lowercase())
        .collect();
    for (idx, tok) in tokens.iter().enumerate() {
        let full_wd = match tok.as_str() {
            "sunday" | "sundays" => Some(0),
            "monday" | "mondays" => Some(1),
            "tuesday" | "tuesdays" => Some(2),
            "wednesday" | "wednesdays" => Some(3),
            "thursday" | "thursdays" => Some(4),
            "friday" | "fridays" => Some(5),
            "saturday" | "saturdays" => Some(6),
            _ => None,
        };
        if let Some(wd) = full_wd {
            return Some(wd);
        }
        // Short English abbreviations (`sun`/`mon`/...) only with explicit schedule cue word.
        let short_wd = match tok.as_str() {
            "sun" => Some(0),
            "mon" => Some(1),
            "tue" | "tues" => Some(2),
            "wed" => Some(3),
            "thu" | "thur" | "thurs" => Some(4),
            "fri" => Some(5),
            "sat" => Some(6),
            _ => None,
        };
        if let Some(wd) = short_wd {
            let preceded_by_cue = idx > 0
                && matches!(
                    tokens[idx - 1].as_str(),
                    "every" | "each" | "on" | "weekly"
                );
            if preceded_by_cue {
                return Some(wd);
            }
        }
    }

    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ParsedLoreCalendarFact {
    pub(super) kind: crate::domain::stage::WorldPremiseKind,
    pub(super) year: Option<i32>,
    pub(super) month: Option<u8>,
    pub(super) day: Option<u8>,
    pub(super) end_month: Option<u8>,
    pub(super) end_day: Option<u8>,
    pub(super) weekday: Option<u8>,
}

pub(super) fn parse_lore_line_calendar_fact(cleaned_line: &str) -> Option<ParsedLoreCalendarFact> {
    use crate::domain::stage::WorldPremiseKind;

    if let Some((y, m, d, end_month, end_day)) = parse_lore_specific_date(cleaned_line) {
        return Some(ParsedLoreCalendarFact {
            kind: WorldPremiseKind::SpecificDate,
            year: Some(y),
            month: Some(m),
            day: Some(d),
            end_month,
            end_day,
            weekday: None,
        });
    }
    if let Some((m, d, end_month, end_day)) = parse_lore_annual_date(cleaned_line) {
        return Some(ParsedLoreCalendarFact {
            kind: WorldPremiseKind::AnnualDate,
            year: None,
            month: Some(m),
            day: Some(d),
            end_month,
            end_day,
            weekday: None,
        });
    }
    if let Some((d, end_day)) = parse_lore_monthly_day(cleaned_line) {
        return Some(ParsedLoreCalendarFact {
            kind: WorldPremiseKind::MonthlyDay,
            year: None,
            month: None,
            day: Some(d),
            end_month: None,
            end_day,
            weekday: None,
        });
    }
    if let Some(wd) = parse_lore_weekly_weekday(cleaned_line) {
        return Some(ParsedLoreCalendarFact {
            kind: WorldPremiseKind::WeeklyWeekday,
            year: None,
            month: None,
            day: None,
            end_month: None,
            end_day: None,
            weekday: Some(wd),
        });
    }
    None
}

fn extract_lore_calendar_records_from_text(
    entry_id: &str,
    entry_name: &str,
    content: &str,
    card_revision: &str,
    max_remaining: usize,
) -> Vec<crate::domain::stage::WorldPremiseRecord> {
    use crate::domain::stage::{WorldAudienceScope, WorldPremiseRecord};
    use std::collections::HashSet;

    if max_remaining == 0 {
        return Vec::new();
    }
    let entry_cap = max_remaining.min(LORE_CALENDAR_MAX_FACTS_PER_ENTRY);
    let entry_key = if !entry_id.trim().is_empty() {
        entry_id.trim()
    } else if !entry_name.trim().is_empty() {
        entry_name.trim()
    } else {
        "entry"
    };

    let entry_title_private = is_private_lore_schedule_text(entry_name.trim());
    let mut heading_stack: Vec<(u8, bool)> = Vec::new();
    let mut current_section_private = entry_title_private;
    let mut out: Vec<WorldPremiseRecord> = Vec::new();
    let mut seen_keys: HashSet<(
        u8,
        Option<i32>,
        Option<u8>,
        Option<u8>,
        Option<u8>,
        Option<u8>,
        Option<u8>,
        bool,
        String,
    )> = HashSet::new();
    let mut _stripped_private_clauses_total: usize = 0;

    for (line_idx, raw_line) in content
        .lines()
        .take(LORE_CALENDAR_MAX_LINES_PER_ENTRY)
        .enumerate()
    {
        if out.len() >= entry_cap {
            break;
        }
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || is_markdown_table_separator(trimmed) {
            continue;
        }

        // Maintain hierarchical heading stack so child headings beneath a private parent
        // (e.g. `### 九月安排` under `## 银行内部日程`) inherit `private = true`.
        if let Some((level, heading)) = detect_lore_section_heading(trimmed) {
            while heading_stack.last().is_some_and(|&(lvl, _)| lvl >= level) {
                heading_stack.pop();
            }
            heading_stack.push((level, is_private_lore_schedule_text(&heading)));
            current_section_private =
                entry_title_private || heading_stack.iter().any(|&(_, is_priv)| is_priv);
            // If the heading itself doesn't carry a schedule fact, move on cleanly.
            if parse_lore_line_calendar_fact(&heading).is_none() {
                continue;
            }
        }

        let cleaned = strip_markdown_line_prefix(trimmed);
        if cleaned.is_empty() {
            continue;
        }
        // Skip cancelled/postponed/suspended schedules rather than emitting active unresolved events.
        if is_cancelled_or_suspended_schedule(&cleaned) {
            continue;
        }
        let Some(initial_fact) = parse_lore_line_calendar_fact(&cleaned) else {
            continue;
        };

        let classification =
            classify_and_sanitize_lore_schedule_line(&cleaned, current_section_private);
        _stripped_private_clauses_total += classification.stripped_private_clauses;

        let is_private = classification.audience == WorldAudienceScope::Restricted;
        // Re-parse on the sanitized public clause(s) when Public so no date from a dropped
        // private trailing clause can leak into the fact.
        let fact = if is_private {
            initial_fact
        } else {
            if is_cancelled_or_suspended_schedule(&classification.sanitized_text) {
                continue;
            }
            match parse_lore_line_calendar_fact(&classification.sanitized_text) {
                Some(public_fact) => public_fact,
                None => continue,
            }
        };

        let kind_tag = match fact.kind {
            crate::domain::stage::WorldPremiseKind::SpecificDate => 1,
            crate::domain::stage::WorldPremiseKind::AnnualDate => 2,
            crate::domain::stage::WorldPremiseKind::MonthlyDay => 3,
            crate::domain::stage::WorldPremiseKind::WeeklyWeekday => 4,
            _ => 0,
        };
        let subject_key = if is_private {
            normalize_schedule_subject_key(&cleaned)
        } else {
            normalize_schedule_subject_key(&classification.sanitized_text)
        };
        if !seen_keys.insert((
            kind_tag,
            fact.year,
            fact.month,
            fact.day,
            fact.end_month,
            fact.end_day,
            fact.weekday,
            is_private,
            subject_key,
        )) {
            continue;
        }

        let line_no = line_idx + 1;
        let (audience, text) = if is_private {
            (
                WorldAudienceScope::Restricted,
                "[restricted_lore_schedule]".to_string(),
            )
        } else {
            let snippet_cap = if is_mostly_ascii(&classification.sanitized_text) {
                56
            } else {
                36
            };
            let snippet =
                compact_world_premise_snippet(&classification.sanitized_text, snippet_cap);
            if snippet.is_empty() {
                continue;
            }
            (WorldAudienceScope::Public, snippet)
        };

        out.push(WorldPremiseRecord {
            id: format!("lore:{entry_key}:L{line_no}"),
            source_id: format!("lore:{entry_key}#L{line_no}"),
            source_revision: card_revision.to_string(),
            subject_id: None,
            kind: fact.kind,
            audience,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: fact.year,
            month: fact.month,
            day: fact.day,
            end_month: fact.end_month,
            end_day: fact.end_day,
            weekday: fact.weekday,
            resolved: false,
            text,
        });
    }

    // Fallback: if body lines contained no schedule facts, check the entry title once (`L0`).
    if out.is_empty() && !entry_name.trim().is_empty() {
        let cleaned_title = strip_markdown_line_prefix(entry_name.trim());
        if !is_cancelled_or_suspended_schedule(&cleaned_title) {
            if let Some(initial_fact) = parse_lore_line_calendar_fact(&cleaned_title) {
                let classification =
                    classify_and_sanitize_lore_schedule_line(&cleaned_title, false);
                let is_private = classification.audience == WorldAudienceScope::Restricted;
                let fact_opt = if is_private {
                    Some(initial_fact)
                } else if is_cancelled_or_suspended_schedule(&classification.sanitized_text) {
                    None
                } else {
                    parse_lore_line_calendar_fact(&classification.sanitized_text)
                };
                if let Some(fact) = fact_opt {
                    let (audience, text) = if is_private {
                        (
                            WorldAudienceScope::Restricted,
                            "[restricted_lore_schedule]".to_string(),
                        )
                    } else {
                        let snippet_cap = if is_mostly_ascii(&classification.sanitized_text) {
                            56
                        } else {
                            36
                        };
                        (
                            WorldAudienceScope::Public,
                            compact_world_premise_snippet(
                                &classification.sanitized_text,
                                snippet_cap,
                            ),
                        )
                    };
                    if !text.is_empty() {
                        out.push(WorldPremiseRecord {
                            id: format!("lore:{entry_key}:L0"),
                            source_id: format!("lore:{entry_key}#L0"),
                            source_revision: card_revision.to_string(),
                            subject_id: None,
                            kind: fact.kind,
                            audience,
                            disclosed_to: Vec::new(),
                            place: None,
                            entity_ids: Vec::new(),
                            year: fact.year,
                            month: fact.month,
                            day: fact.day,
                            end_month: fact.end_month,
                            end_day: fact.end_day,
                            weekday: fact.weekday,
                            resolved: false,
                            text,
                        });
                    }
                }
            }
        }
    }

    out
}

#[allow(dead_code)]
pub(super) fn extract_activated_lore_calendar_records(
    hit: &AttributedLoreHit,
    card_revision: &str,
    max_remaining: usize,
) -> Vec<crate::domain::stage::WorldPremiseRecord> {
    extract_lore_calendar_records_from_text(
        &hit.hit.id,
        &hit.hit.name,
        &hit.hit.content,
        card_revision,
        max_remaining,
    )
}

pub(super) struct WorldInferencePostRenderContext {
    node_id: String,
    branch_origin: String,
    source_revision: String,
    active_card_revision: String,
    card_id: String,
    clock: Option<crate::domain::stage::StructuredStoryClock>,
    scene_place: Option<String>,
    scene_text: String,
    audience_actor_keys: Vec<String>,
    restricted_perspective: bool,
    base_records: Vec<crate::domain::stage::WorldPremiseRecord>,
    base_active_source_ids: Vec<String>,
    curated_rules: Vec<crate::domain::stage::WorldCuratedRule>,
    extinguished_rule_ids: Vec<String>,
    recent_suppression_keys: Vec<String>,
    world_cue_max_tokens: usize,
    world_cue_max_chars: usize,
}

impl WorldInferencePostRenderContext {
    pub(super) fn evaluate(
        &self,
        rendered_lorebook_hits: &[crate::service::performance::prompt_assembler::RenderedLorebookHit],
        card_description_rendered: bool,
    ) -> crate::domain::stage::WorldInferenceOutput {
        use crate::domain::stage::{
            evaluate_world_inference_with_char_cap, WorldInferenceInput,
            WORLD_INFERENCE_MAX_RECORDS,
        };

        let mut active_source_ids = self.base_active_source_ids.clone();
        let mut push_active_source = |src: String| {
            let t = src.trim();
            if !t.is_empty() && !active_source_ids.iter().any(|existing| existing == t) {
                active_source_ids.push(t.to_string());
            }
        };
        if card_description_rendered && !self.card_id.trim().is_empty() {
            push_active_source(format!("card:{}", self.card_id.trim()));
        }

        let mut records = self.base_records.clone();

        // Multi-line / multi-fact calendar premises from ACTUALLY rendered, post-CBS/EJS/regex,
        // consumed-outlet lorebook hits only (skipping synthetic Theater `__elaina_*` hits;
        // strictly bounded by `WORLD_INFERENCE_MAX_RECORDS`, zero full-book scan).
        for hit in rendered_lorebook_hits {
            let eid = hit.entry_id.trim();
            if eid.starts_with("__elaina_") || hit.rendered_content.trim().is_empty() {
                continue;
            }
            if !eid.is_empty() {
                push_active_source(format!("lore:{eid}"));
            }
            let remaining = WORLD_INFERENCE_MAX_RECORDS.saturating_sub(records.len());
            if remaining == 0 {
                continue;
            }
            let extracted = extract_lore_calendar_records_from_text(
                &hit.entry_id,
                &hit.entry_name,
                &hit.rendered_content,
                &self.active_card_revision,
                remaining,
            );
            for rec in extracted {
                push_active_source(rec.source_id.clone());
                records.push(rec);
            }
        }

        let world_input = WorldInferenceInput {
            enabled: true,
            node_id: self.node_id.clone(),
            branch_origin: self.branch_origin.clone(),
            source_revision: self.source_revision.clone(),
            clock: self.clock.clone(),
            scene_place: self.scene_place.clone(),
            scene_text: self.scene_text.clone(),
            audience_actor_keys: self.audience_actor_keys.clone(),
            restricted_perspective: self.restricted_perspective,
            records,
            curated_rules: self.curated_rules.clone(),
            extinguished_rule_ids: self.extinguished_rule_ids.clone(),
            active_card_revision: self.active_card_revision.clone(),
            active_source_ids,
            recent_suppression_keys: self.recent_suppression_keys.clone(),
            strict_token_budget: Some(self.world_cue_max_tokens),
        };

        evaluate_world_inference_with_char_cap(&world_input, Some(self.world_cue_max_chars))
    }
}

/// Prepares the bounded read-only non-lore context for post-render world-inference evaluation.
/// Returns `None` immediately when `session.world_inference_enabled == false` (zero overhead).
#[allow(clippy::too_many_arguments)]
pub(super) fn prepare_world_inference_context(
    session: &TheaterSession,
    card: &CharacterCard,
    persona: &UserPersona,
    ordered_stage_ids: &[&str],
    visible_context_turns: &[TheaterTurn],
    user_text: &str,
    branch_leaf_id: Option<&str>,
    active_stat_data: Option<&Value>,
    branch_universal_state: Option<&crate::domain::stage::universal_state::TheaterUniversalWorldState>,
    visibility_scope: &TheaterSceneVisibilityScope,
    restricted_concealed_tokens: &[String],
    restricted_unaware_tokens: &[String],
    card_curated_rules: &[crate::domain::stage::WorldCuratedRule],
    card_world_laws: &[crate::domain::stage::WorldLawItem],
    recent_suppression_keys: &[String],
) -> Option<WorldInferencePostRenderContext> {
    use crate::domain::stage::{
        collect_extinguished_rule_and_agenda_ids, extract_structured_story_clock,
        project_ledger_world_premises, project_world_laws_to_curated_rules_with_budget,
        replay_mind_journal_for_path, replay_resource_ledger_for_path, TheaterMindAgendaStatus,
        WorldAudienceScope, WorldPremiseKind, WorldPremiseRecord,
        WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD, WORLD_INFERENCE_MAX_RECORDS,
    };

    if !session.world_inference_enabled {
        return None;
    }

    let universal_time_label = branch_universal_state.and_then(|s| {
        let t = s.scene.time_label.trim();
        (!t.is_empty()).then_some(t)
    });
    let clock = extract_structured_story_clock(active_stat_data, universal_time_label);

    let scene_place = branch_universal_state.and_then(|s| {
        let loc = s.scene.current_location_name.trim();
        (!loc.is_empty()).then(|| loc.to_string())
    });

    // Bounded scene text window: current user input + latest 2 visible turns (no full history scan).
    let mut scene_parts: Vec<String> = Vec::new();
    for turn in visible_context_turns.iter().rev().take(2).rev() {
        if let Some(u) = turn.user_input.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            scene_parts.push(compact_scene_text_window(u, 220));
        }
        let prose: String = turn
            .beats
            .iter()
            .map(|b| b.display_text.trim())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if !prose.is_empty() {
            scene_parts.push(compact_scene_text_window(&prose, 280));
        }
    }
    if !user_text.trim().is_empty() {
        scene_parts.push(compact_scene_text_window(user_text, 240));
    }
    let scene_text = scene_parts.join("\n");

    let mut audience_actor_keys: Vec<String> = Vec::new();
    let player_key = normalize_ontology_npc_key(&persona.name);
    if !player_key.is_empty() {
        audience_actor_keys.push(player_key);
    }
    if !audience_actor_keys.iter().any(|k| k == "player") {
        audience_actor_keys.push("player".to_string());
    }
    for k in &visibility_scope.present_actor_keys {
        if !k.is_empty() && !audience_actor_keys.contains(k) {
            audience_actor_keys.push(k.clone());
        }
    }

    let mut active_source_ids: Vec<String> = Vec::new();
    let mut push_active_source = |src: String| {
        let t = src.trim();
        if !t.is_empty() && !active_source_ids.iter().any(|existing| existing == t) {
            active_source_ids.push(t.to_string());
        }
    };
    push_active_source(card.id.clone());
    if branch_universal_state.is_some() {
        push_active_source("universal_state".to_string());
    }

    let mut records: Vec<WorldPremiseRecord> = Vec::new();
    let source_revision = format!(
        "{}:{}:{}",
        card.character_version.trim(),
        branch_leaf_id.unwrap_or("root"),
        session.mind_journal.as_ref().map_or(0, |j| j.revision),
    );

    // 1. Public commitments from `branch_universal_state.commitments` (read-only, fail-closed, capped).
    if let Some(univ) = branch_universal_state {
        for commitment in univ.commitments.iter().take(10) {
            if records.len() >= WORLD_INFERENCE_MAX_RECORDS {
                break;
            }
            let title = commitment.title.trim();
            let detail = commitment.detail.trim();
            if title.is_empty() && detail.is_empty() {
                continue;
            }
            let raw_combined = if !title.is_empty() && !detail.is_empty() {
                format!("{title}（{detail}）")
            } else if !title.is_empty() {
                title.to_string()
            } else {
                detail.to_string()
            };
            let comm_cap = if is_mostly_ascii(&raw_combined) { 64 } else { 44 };
            let combined_text = compact_world_premise_snippet(&raw_combined, comm_cap);
            if combined_text.is_empty() {
                continue;
            }
            let restricted_blocked = visibility_scope.restricted
                && (text_matches_any_blocked_token_ci(&raw_combined, restricted_concealed_tokens)
                    || text_matches_any_blocked_token_ci(
                        &raw_combined,
                        restricted_unaware_tokens,
                    )
                    || text_matches_any_blocked_token_ci(
                        &combined_text,
                        restricted_concealed_tokens,
                    )
                    || text_matches_any_blocked_token_ci(
                        &combined_text,
                        restricted_unaware_tokens,
                    ));
            let (audience, disclosed_to) = commitment_world_audience(
                commitment,
                &audience_actor_keys,
                visibility_scope,
                Some(&persona.name),
                &raw_combined,
                restricted_blocked,
            );
            let comm_id = commitment.id.trim();
            let src_id = format!("univ_state:commitment:{comm_id}");
            push_active_source(src_id.clone());

            let redacted_private =
                audience == WorldAudienceScope::Restricted && disclosed_to.is_empty();
            let deadline_clock = (!redacted_private && !commitment.deadline.trim().is_empty())
                .then(|| extract_structured_story_clock(None, Some(&commitment.deadline)))
                .flatten();

            records.push(WorldPremiseRecord {
                id: format!("univ_comm:{comm_id}"),
                source_id: src_id,
                source_revision: source_revision.clone(),
                subject_id: None,
                kind: WorldPremiseKind::PublicCommitment,
                audience,
                disclosed_to,
                place: None,
                entity_ids: if redacted_private {
                    Vec::new()
                } else {
                    commitment.parties.clone()
                },
                year: None,
                month: deadline_clock.as_ref().and_then(|c| c.month),
                day: deadline_clock.as_ref().and_then(|c| c.day),
                end_month: None,
                end_day: None,
                weekday: deadline_clock.as_ref().and_then(|c| c.weekday),
                resolved: commitment.status.is_closed(),
                text: if redacted_private {
                    "[restricted_commitment]".to_string()
                } else {
                    combined_text
                },
            });

            // `PartiallyInformed` actors NEVER receive full `commitment.detail`.
            // Only emit a strictly scoped partial record using `known_detail` when non-empty,
            // non-private, and distinct from the full secret `detail`.
            for view in &commitment.epistemic {
                if records.len() >= WORLD_INFERENCE_MAX_RECORDS {
                    break;
                }
                if view.level
                    != crate::domain::stage::universal_state::TheaterAwarenessLevel::PartiallyInformed
                {
                    continue;
                }
                let believed = view.known_detail.trim();
                if believed.is_empty()
                    || (!detail.is_empty() && (believed == detail || believed.contains(detail)))
                    || (!view.blind_spot.trim().is_empty()
                        && believed.contains(view.blind_spot.trim()))
                    || has_private_epistemic_marker(believed)
                {
                    continue;
                }
                if visibility_scope.restricted
                    && (text_matches_any_blocked_token_ci(believed, restricted_concealed_tokens)
                        || text_matches_any_blocked_token_ci(believed, restricted_unaware_tokens))
                {
                    continue;
                }
                let mut partial_disclosed = Vec::new();
                push_normalized_actor_keys(
                    &mut partial_disclosed,
                    &view.actor,
                    Some(&persona.name),
                );
                let actor_slug = normalize_ontology_npc_key(&view.actor);
                if partial_disclosed.is_empty() || actor_slug.is_empty() {
                    continue;
                }
                let partial_cap = if is_mostly_ascii(believed) { 64 } else { 44 };
                let partial_text = compact_world_premise_snippet(believed, partial_cap);
                if partial_text.is_empty() {
                    continue;
                }
                let partial_clock = extract_structured_story_clock(None, Some(believed));
                let partial_src_id = format!("univ_state:commitment:{comm_id}:partial:{actor_slug}");
                push_active_source(partial_src_id.clone());
                records.push(WorldPremiseRecord {
                    id: format!("univ_comm:{comm_id}:partial:{actor_slug}"),
                    source_id: partial_src_id,
                    source_revision: source_revision.clone(),
                    subject_id: None,
                    kind: WorldPremiseKind::PublicCommitment,
                    audience: WorldAudienceScope::Restricted,
                    disclosed_to: partial_disclosed,
                    place: None,
                    entity_ids: vec![actor_slug],
                    year: None,
                    month: partial_clock.as_ref().and_then(|c| c.month),
                    day: partial_clock.as_ref().and_then(|c| c.day),
                    end_month: None,
                    end_day: None,
                    weekday: partial_clock.as_ref().and_then(|c| c.weekday),
                    resolved: commitment.status.is_closed(),
                    text: partial_text,
                });
            }
        }
    }

    // 2. Disclosed `Outcome` agendas from `session.mind_journal` along the active ancestor path.
    // Strictly read-only (`include_director_only = false`); NEVER settles agendas and NEVER reads
    // `ImplicitHypothesis` / `director_only` interpretations.
    if let Some(ref journal) = session.mind_journal {
        let ancestor_ids: Vec<String> = ordered_stage_ids
            .iter()
            .map(|id| (*id).to_string())
            .collect();
        let actor_views = replay_mind_journal_for_path(journal, &ancestor_ids, None, false);
        'agenda_scan: for view in actor_views {
            for agenda in view.agendas {
                if records.len() >= WORLD_INFERENCE_MAX_RECORDS {
                    break 'agenda_scan;
                }
                if agenda.status != TheaterMindAgendaStatus::Outcome
                    || agenda.disclosed_to.is_empty()
                {
                    continue;
                }
                let raw_text = agenda
                    .outcome_ref
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| agenda.intent.trim());
                let outcome_cap = if is_mostly_ascii(raw_text) { 64 } else { 44 };
                let text = compact_world_premise_snippet(raw_text, outcome_cap);
                if text.is_empty() {
                    continue;
                }
                let restricted_blocked = visibility_scope.restricted
                    && (text_matches_any_blocked_token_ci(raw_text, restricted_concealed_tokens)
                        || text_matches_any_blocked_token_ci(raw_text, restricted_unaware_tokens)
                        || text_matches_any_blocked_token_ci(&text, restricted_concealed_tokens)
                        || text_matches_any_blocked_token_ci(&text, restricted_unaware_tokens));
                let has_private_marker =
                    has_private_epistemic_marker(raw_text) || has_private_epistemic_marker(&text);

                let mut is_public_disclosure = false;
                let mut normalized_disclosed: Vec<String> = Vec::new();
                for target in &agenda.disclosed_to {
                    if is_explicit_public_actor(target) {
                        is_public_disclosure = true;
                    } else {
                        push_normalized_actor_keys(
                            &mut normalized_disclosed,
                            target,
                            Some(&persona.name),
                        );
                    }
                }

                let (audience, disclosed_to, redacted_private) =
                    if restricted_blocked || has_private_marker {
                        (WorldAudienceScope::Restricted, Vec::new(), true)
                    } else if is_public_disclosure {
                        (WorldAudienceScope::Public, Vec::new(), false)
                    } else if !visibility_scope.presence_known || normalized_disclosed.is_empty() {
                        (WorldAudienceScope::Restricted, Vec::new(), true)
                    } else {
                        (WorldAudienceScope::Restricted, normalized_disclosed, false)
                    };

                let entities = if redacted_private {
                    Vec::new()
                } else {
                    let mut e = vec![agenda.owner_id.clone()];
                    e.extend(agenda.target_ids.clone());
                    e
                };
                let src_id = format!("mind_journal:outcome:{}", agenda.id.trim());
                push_active_source(src_id.clone());
                records.push(WorldPremiseRecord {
                    id: format!("mind_outcome:{}", agenda.id.trim()),
                    source_id: src_id,
                    source_revision: source_revision.clone(),
                    subject_id: None,
                    kind: WorldPremiseKind::DisclosedOutcome,
                    audience,
                    disclosed_to,
                    place: None,
                    entity_ids: entities,
                    year: None,
                    month: None,
                    day: None,
                    end_month: None,
                    end_day: None,
                    weekday: None,
                    resolved: false,
                    text: if redacted_private {
                        "[restricted_outcome]".to_string()
                    } else {
                        text
                    },
                });
            }
        }
    }

    // 3. Recent world events from `branch_universal_state.scene.recent_events` (fail-closed, capped).
    if let Some(univ) = branch_universal_state {
        for (idx, evt) in univ.scene.recent_events.iter().rev().take(8).enumerate() {
            if records.len() >= WORLD_INFERENCE_MAX_RECORDS {
                break;
            }
            let evt_cap = if is_mostly_ascii(&evt.summary) { 64 } else { 44 };
            let summary = compact_world_premise_snippet(&evt.summary, evt_cap);
            if summary.is_empty() {
                continue;
            }
            let restricted_blocked = visibility_scope.restricted
                && (text_matches_any_blocked_token_ci(&evt.summary, restricted_concealed_tokens)
                    || text_matches_any_blocked_token_ci(&evt.summary, restricted_unaware_tokens)
                    || text_matches_any_blocked_token_ci(&summary, restricted_concealed_tokens)
                    || text_matches_any_blocked_token_ci(&summary, restricted_unaware_tokens));
            let (audience, disclosed_to) = recent_event_world_audience(
                evt,
                &audience_actor_keys,
                visibility_scope,
                Some(&persona.name),
                restricted_blocked,
            );
            let evt_id = if evt.id.trim().is_empty() {
                format!("evt_{idx}")
            } else {
                evt.id.trim().to_string()
            };
            let src_id = format!("univ_state:event:{evt_id}");
            push_active_source(src_id.clone());
            let redacted_private =
                audience == WorldAudienceScope::Restricted && disclosed_to.is_empty();
            records.push(WorldPremiseRecord {
                id: format!("univ_evt:{evt_id}"),
                source_id: src_id,
                source_revision: source_revision.clone(),
                subject_id: None,
                kind: WorldPremiseKind::DeliveredNews,
                audience,
                disclosed_to,
                place: if redacted_private {
                    None
                } else {
                    (!evt.location_name.trim().is_empty())
                        .then(|| evt.location_name.trim().to_string())
                },
                entity_ids: if redacted_private {
                    Vec::new()
                } else {
                    evt.participants.clone()
                },
                year: None,
                month: None,
                day: None,
                end_month: None,
                end_day: None,
                weekday: None,
                resolved: false,
                text: if redacted_private {
                    "[restricted_event]".to_string()
                } else {
                    summary
                },
            });
        }
    }

    let mut curated_rules: Vec<_> = card_curated_rules
        .iter()
        .take(WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD)
        .cloned()
        .collect();

    // Project cached per-card World Laws (Phase 5A) into curated rules scoped to current scene +
    // user text, keeping manual director rules prioritized first and strictly bounded by
    // `WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD`.
    if !card_world_laws.is_empty() && curated_rules.len() < WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD {
        let mut law_scene_ctx = String::new();
        if let Some(ref place) = scene_place {
            law_scene_ctx.push_str(place);
            law_scene_ctx.push('\n');
        }
        law_scene_ctx.push_str(&scene_text);
        if !user_text.trim().is_empty() {
            law_scene_ctx.push('\n');
            law_scene_ctx.push_str(user_text.trim());
        }
        let tier_profile = session.budget_tier.profile();
        let projected_laws = project_world_laws_to_curated_rules_with_budget(
            card_world_laws,
            &law_scene_ctx,
            tier_profile.world_cue_max_chars,
            tier_profile.world_cue_max_tokens,
        );
        for rule in projected_laws {
            if curated_rules.len() >= WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD {
                break;
            }
            if curated_rules
                .iter()
                .any(|existing| existing.id.eq_ignore_ascii_case(&rule.id))
            {
                continue;
            }
            if rule.premise_a.source_id.starts_with("world_law:") {
                push_active_source(rule.premise_a.source_id.clone());
            }
            if rule.premise_b.source_id.starts_with("world_law:") {
                push_active_source(rule.premise_b.source_id.clone());
            }
            curated_rules.push(rule);
        }
    }

    // Replay Lean Phase 5B deterministic resource/obligation ledger along active branch path:
    // - Merge `ResourceShortage` records & activate their `source_id`s.
    // - Mark matching commitments as resolved from `resolved_commitment_keys`.
    // - Collect `extinguished_rule_ids` so settled/fulfilled debt/collection rules stop firing.
    let mut extinguished_rule_ids: Vec<String> = Vec::new();
    if let Some(ref ledger_journal) = session.resource_ledger {
        let mut ancestor_ids: Vec<String> = ordered_stage_ids
            .iter()
            .map(|id| (*id).to_string())
            .collect();
        if ancestor_ids.is_empty() {
            if let Some(lid) = branch_leaf_id.filter(|s| !s.trim().is_empty()) {
                ancestor_ids.push(lid.to_string());
            }
        }
        if let Ok(ledger_state) = replay_resource_ledger_for_path(ledger_journal, &ancestor_ids) {
            let (ledger_records, resolved_commitment_keys) =
                project_ledger_world_premises(&ledger_state, branch_leaf_id.unwrap_or("root"));
            let (ext_rules, _ext_agendas) =
                collect_extinguished_rule_and_agenda_ids(&ledger_state);
            for rid in ext_rules {
                if !extinguished_rule_ids
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(&rid))
                {
                    extinguished_rule_ids.push(rid);
                }
            }
            if !resolved_commitment_keys.is_empty() {
                for rec in &mut records {
                    if rec.kind != WorldPremiseKind::PublicCommitment || rec.resolved {
                        continue;
                    }
                    let id_low = rec.id.to_ascii_lowercase();
                    let src_low = rec.source_id.to_ascii_lowercase();
                    let text_low = rec.text.to_ascii_lowercase();
                    let matched = resolved_commitment_keys.iter().any(|key| {
                        let k = key.trim().to_ascii_lowercase();
                        !k.is_empty()
                            && (id_low == k
                                || id_low.ends_with(&format!(":{k}"))
                                || src_low.ends_with(&format!(":{k}"))
                                || text_low.contains(&k))
                    });
                    if matched {
                        rec.resolved = true;
                    }
                }
            }
            for rec in ledger_records {
                push_active_source(rec.source_id.clone());
                if records.len() < WORLD_INFERENCE_MAX_RECORDS {
                    records.push(rec);
                } else if let Some(slot) = records
                    .iter()
                    .rposition(|existing| existing.kind != WorldPremiseKind::ResourceShortage)
                {
                    records[slot] = rec;
                }
            }
        }
    }

    let tier_profile = session.budget_tier.profile();
    Some(WorldInferencePostRenderContext {
        node_id: branch_leaf_id.unwrap_or("root").to_string(),
        branch_origin: ordered_stage_ids.first().copied().unwrap_or("root").to_string(),
        source_revision,
        active_card_revision: card.character_version.trim().to_string(),
        card_id: card.id.clone(),
        clock,
        scene_place,
        scene_text,
        audience_actor_keys,
        restricted_perspective: visibility_scope.restricted,
        base_records: records,
        base_active_source_ids: active_source_ids,
        curated_rules,
        extinguished_rule_ids,
        recent_suppression_keys: recent_suppression_keys.to_vec(),
        world_cue_max_tokens: tier_profile.world_cue_max_tokens,
        world_cue_max_chars: tier_profile.world_cue_max_chars,
    })
}

/// Bounded read-only adapter for W2a/W2b world-inference evaluation against post-render
/// `RenderedLorebookHit`s and `card_description_rendered`.
///
/// - Returns `None` immediately when `session.world_inference_enabled == false` (zero overhead).
/// - Inspects strictly `<= WORLD_INFERENCE_MAX_RECORDS` (24) read-only records without scanning
///   full card lorebooks or reading `ImplicitHypothesis`/`director_only` mind interpretations.
/// - Never mutates or settles `mind_journal` agendas.
#[allow(clippy::too_many_arguments, dead_code)]
pub(super) fn build_world_inference_for_turn(
    session: &TheaterSession,
    card: &CharacterCard,
    persona: &UserPersona,
    ordered_stage_ids: &[&str],
    visible_context_turns: &[TheaterTurn],
    user_text: &str,
    branch_leaf_id: Option<&str>,
    active_stat_data: Option<&Value>,
    branch_universal_state: Option<&crate::domain::stage::universal_state::TheaterUniversalWorldState>,
    visibility_scope: &TheaterSceneVisibilityScope,
    restricted_concealed_tokens: &[String],
    restricted_unaware_tokens: &[String],
    rendered_lorebook_hits: &[crate::service::performance::prompt_assembler::RenderedLorebookHit],
    card_description_rendered: bool,
    card_curated_rules: &[crate::domain::stage::WorldCuratedRule],
    recent_suppression_keys: &[String],
) -> Option<crate::domain::stage::WorldInferenceOutput> {
    let ctx = prepare_world_inference_context(
        session,
        card,
        persona,
        ordered_stage_ids,
        visible_context_turns,
        user_text,
        branch_leaf_id,
        active_stat_data,
        branch_universal_state,
        visibility_scope,
        restricted_concealed_tokens,
        restricted_unaware_tokens,
        card_curated_rules,
        &[],
        recent_suppression_keys,
    )?;
    Some(ctx.evaluate(rendered_lorebook_hits, card_description_rendered))
}

