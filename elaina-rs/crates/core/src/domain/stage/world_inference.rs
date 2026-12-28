//! Pure, deterministic, bounded world-inference engine (W1 + W2b curated rules).
//!
//! Design invariants:
//! - Zero I/O, zero LLM requests, zero card script parsing, zero wall-clock time.
//! - Dedicated structured story clock parser (`extract_structured_story_clock`) supporting
//!   committed `stat_data` containers/leaf keys and `universal_state.scene.time_label`,
//!   with verified proleptic Gregorian / UTC weekday math (`1602-08-01 = Thu`, `1602-09-15 = Sun`).
//! - Pre-pairing visibility & resolution filtering (public-intersection required before pairing).
//! - Hard source/search/output bounds: `<= 24` records, `<= 32` pairs, `<= 3` provisional, `<= 1` emitted.
//! - Hard cue budget: `<= 120` Unicode scalar values (and optional `<= 160` token ceiling);
//!   oversized cues are omitted whole and NEVER truncated.
//! - Leaf-free deduplication key (excludes `node_id`) with FIFO `<= 64` suppression history.

use std::collections::HashSet;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const WORLD_INFERENCE_MAX_RECORDS: usize = 24;
pub const WORLD_INFERENCE_MAX_PAIRS: usize = 32;
pub const WORLD_INFERENCE_MAX_PROVISIONAL: usize = 3;
pub const WORLD_INFERENCE_MAX_EMITTED: usize = 1;
pub const WORLD_INFERENCE_MAX_CUE_CHARS: usize = 120;
pub const WORLD_INFERENCE_MAX_CUE_TOKENS: usize = 160;
pub const WORLD_INFERENCE_MAX_SUPPRESSION_KEYS: usize = 64;
pub const WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD: usize = 16;
pub const WORLD_INFERENCE_RULE_VERSION: u32 = 1;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorldCalendarKind {
    IsoGregorian,
    FixtureUtc,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StructuredStoryClock {
    #[serde(default)]
    pub calendar: WorldCalendarKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub month: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day_index: Option<u32>,
    /// 0 = Sunday, 1 = Monday, ..., 6 = Saturday.
    /// Populated ONLY when explicitly stated or backed by a known calendar (`IsoGregorian`/`FixtureUtc`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weekday: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hour: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minute: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vague_label: Option<String>,
    #[serde(default)]
    pub raw_source: String,
}

impl StructuredStoryClock {
    /// Returns true if the clock contains any structured date, day index, or weekday field.
    pub fn has_structured_date(&self) -> bool {
        self.month.is_some()
            || self.day.is_some()
            || self.day_index.is_some()
            || self.weekday.is_some()
    }

    /// Leaf-free occurrence key (same in-story day/batch yields identical key).
    pub fn occurrence_key(&self) -> String {
        if let (Some(y), Some(m), Some(d)) = (self.year, self.month, self.day) {
            format!("{y:04}-{m:02}-{d:02}")
        } else if let (Some(m), Some(d)) = (self.month, self.day) {
            format!("{m:02}-{d:02}")
        } else if let Some(day_idx) = self.day_index {
            format!("day-{day_idx}")
        } else if let Some(wd) = self.weekday {
            format!("wd-{wd}")
        } else if let Some(ref vague) = self.vague_label {
            format!("vague-{}", vague.trim())
        } else {
            "unknown".to_string()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorldAudienceScope {
    #[default]
    Public,
    Restricted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorldPremiseKind {
    AnnualDate,
    MonthlyDay,
    WeeklyWeekday,
    SpecificDate,
    PublicCommitment,
    DisclosedOutcome,
    ResourceShortage,
    DeliveredNews,
    CuratedClaim,
}

impl WorldPremiseKind {
    fn is_calendar(self) -> bool {
        matches!(
            self,
            Self::AnnualDate | Self::MonthlyDay | Self::WeeklyWeekday | Self::SpecificDate
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldPremiseRecord {
    pub id: String,
    pub source_id: String,
    #[serde(default)]
    pub source_revision: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject_id: Option<String>,
    pub kind: WorldPremiseKind,
    #[serde(default)]
    pub audience: WorldAudienceScope,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disclosed_to: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entity_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub month: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_month: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_day: Option<u8>,
    /// 0 = Sunday .. 6 = Saturday.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weekday: Option<u8>,
    #[serde(default)]
    pub resolved: bool,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldCuratedPremise {
    pub id: String,
    pub source_id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldCuratedRuleScope {
    #[serde(default)]
    pub audience: WorldAudienceScope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub era: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldCuratedRule {
    pub id: String,
    #[serde(default)]
    pub card_revision: String,
    pub title: String,
    pub premise_a: WorldCuratedPremise,
    pub premise_b: WorldCuratedPremise,
    #[serde(default)]
    pub scope: WorldCuratedRuleScope,
    #[serde(default)]
    pub triggers: Vec<String>,
    pub weakest_consequence: String,
    #[serde(default)]
    pub invalidating_evidence: Vec<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub approved_by_director: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldInferenceInput {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub node_id: String,
    #[serde(default)]
    pub branch_origin: String,
    #[serde(default)]
    pub source_revision: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clock: Option<StructuredStoryClock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_place: Option<String>,
    #[serde(default)]
    pub scene_text: String,
    #[serde(default)]
    pub audience_actor_keys: Vec<String>,
    #[serde(default)]
    pub restricted_perspective: bool,
    #[serde(default)]
    pub records: Vec<WorldPremiseRecord>,
    #[serde(default)]
    pub curated_rules: Vec<WorldCuratedRule>,
    #[serde(default)]
    pub active_card_revision: String,
    #[serde(default)]
    pub active_source_ids: Vec<String>,
    #[serde(default)]
    pub recent_suppression_keys: Vec<String>,
    #[serde(default)]
    pub extinguished_rule_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strict_token_budget: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorldInferenceReasonCode {
    Disabled,
    NoData,
    UnsupportedClock,
    NotRelevant,
    Resolved,
    NotVisible,
    Duplicate,
    OverBudget,
    UnsafePosition,
    Conflict,
    Adopted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorldInferenceKind {
    Coincidence,
    Dependency,
    Obligation,
    CuratedRule,
}

impl WorldInferenceKind {
    fn as_tag(self) -> &'static str {
        match self {
            Self::Coincidence => "coincidence",
            Self::Dependency => "dependency",
            Self::Obligation => "obligation",
            Self::CuratedRule => "curated_rule",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldInferenceCandidate {
    pub dedup_key: String,
    pub at_node: String,
    pub source_revision: String,
    pub premises: Vec<String>,
    pub kind: WorldInferenceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<String>,
    pub cue: String,
    pub priority_rank: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldInferenceDiagnostic {
    pub enabled: bool,
    pub adopted: bool,
    pub reason_code: WorldInferenceReasonCode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason_detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clock_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<WorldInferenceKind>,
    #[serde(default)]
    pub premises: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cue_chars: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cue_estimated_tokens: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cue_preview: Option<String>,
    #[serde(default)]
    pub inspected_records: usize,
    #[serde(default)]
    pub checked_pairs: usize,
    #[serde(default)]
    pub curated_rules_checked: usize,
    #[serde(default)]
    pub extracted_lore_facts: usize,
    #[serde(default)]
    pub filtered_private_count: usize,
    #[serde(default)]
    pub retained_candidates: usize,
    #[serde(default)]
    pub elapsed_micros: u64,
    #[serde(default)]
    pub extra_model_requests: u32,
}

/// Default concise, spoiler-safe plain-Chinese reason detail for a `WorldInferenceReasonCode`.
pub fn world_inference_default_reason_detail(reason_code: WorldInferenceReasonCode) -> String {
    match reason_code {
        WorldInferenceReasonCode::Disabled => "世界细节推演未启用。".to_string(),
        WorldInferenceReasonCode::NoData => {
            "当前分支未提取到可参与推演的公共事实或已批准导演规则。".to_string()
        }
        WorldInferenceReasonCode::UnsupportedClock => {
            "当前故事时钟缺少结构化日期或有效星期信息，无法可靠推导日程重合。".to_string()
        }
        WorldInferenceReasonCode::NotRelevant => {
            "当日无两条独立且满足条件的公共前提相交。".to_string()
        }
        WorldInferenceReasonCode::Resolved => {
            "相关公开约定或事项已完结，本轮无需再生成提醒。".to_string()
        }
        WorldInferenceReasonCode::NotVisible => {
            "全部候选事实均属于私密/未公开范围，已按知情边界过滤。".to_string()
        }
        WorldInferenceReasonCode::Duplicate => {
            "该公共提示近期已投递，本轮去重跳过。".to_string()
        }
        WorldInferenceReasonCode::OverBudget => {
            "候选提示超出字符或上下文预算上限，已整条跳过。".to_string()
        }
        WorldInferenceReasonCode::UnsafePosition => {
            "历史过短或缺少安全插入位置，已整条跳过。".to_string()
        }
        WorldInferenceReasonCode::Conflict => {
            "检测到与当前事实冲突的失效条件，已跳过该规则。".to_string()
        }
        WorldInferenceReasonCode::Adopted => "已采用公共世界细节提示。".to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldInferenceOutput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate: Option<WorldInferenceCandidate>,
    pub diagnostic: WorldInferenceDiagnostic,
}

// ---------------------------------------------------------------------------
// Proleptic Gregorian / UTC Calendar Math
// ---------------------------------------------------------------------------

fn is_gregorian_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn gregorian_days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_gregorian_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Exact proleptic Gregorian / UTC Rata Die weekday calculation (Howard Hinnant's civil algorithm).
/// Returns `Some(0..=6)` where `0 = Sunday, 1 = Monday, ..., 4 = Thursday, ..., 6 = Saturday`,
/// or `None` if `(year, month, day)` is not a valid Gregorian calendar date.
///
/// Verified anchors:
/// - `gregorian_weekday(1602, 8, 1) == Some(4)` (Thursday)
/// - `gregorian_weekday(1602, 9, 15) == Some(0)` (Sunday)
pub fn gregorian_weekday(year: i32, month: u8, day: u8) -> Option<u8> {
    if !(1..=12).contains(&month) {
        return None;
    }
    let max_day = gregorian_days_in_month(year, month);
    if day == 0 || day > max_day {
        return None;
    }
    let y_orig = i64::from(year);
    let m = i64::from(month);
    let d = i64::from(day);
    let y = if m <= 2 { y_orig - 1 } else { y_orig };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m_adj = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * m_adj + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days_since_unix_epoch = era * 146_097 + doe - 719_468;
    // 1970-01-01 was Thursday (4).
    Some((days_since_unix_epoch + 4).rem_euclid(7) as u8)
}

// ---------------------------------------------------------------------------
// Dedicated Structured Story Clock Parser
// ---------------------------------------------------------------------------

const CLOCK_CONTAINER_KEYS: &[&str] = &[
    "世界",
    "世界状态",
    "世界栏",
    "世界信息",
    "全局信息",
    "当前",
    "日程",
    "时间与轮回",
    "世界时间",
    "时间",
    "日期",
    "场景",
    "系统",
    "状态",
    "world",
    "World",
    "worldState",
    "world_state",
    "time",
    "Time",
    "date",
    "Date",
    "scene",
    "Scene",
    "system",
    "status",
    "current",
    "schedule",
];

const CLOCK_COMBINED_LEAF_KEYS: &[&str] = &[
    "当前时间",
    "日期时间",
    "时间日期",
    "当前日期",
    "日期",
    "时间",
    "datetime",
    "dateTime",
    "current_time",
    "currentTime",
    "date",
    "Date",
    "time",
    "Time",
    "time_label",
    "timeLabel",
];

const CLOCK_WEEKDAY_LEAF_KEYS: &[&str] = &["星期", "周几", "星期几", "weekday", "Weekday", "day_of_week"];
const CLOCK_DAY_INDEX_LEAF_KEYS: &[&str] = &["天数", "当前天数", "第几天", "day_index", "dayIndex", "days"];
const CLOCK_REMAINING_DAYS_KEYS: &[&str] = &["剩余天数", "remaining_days", "remainingDays"];
const CLOCK_PERIOD_LEAF_KEYS: &[&str] = &["时段", "时间段", "时刻", "period", "time_of_day", "timeOfDay"];
const CLOCK_CALENDAR_LEAF_KEYS: &[&str] = &["历法", "日历", "calendar", "Calendar"];

const VAGUE_TIME_TOKENS: &[&str] = &[
    "凌晨",
    "黎明",
    "拂晓",
    "清晨",
    "早晨",
    "早上",
    "上午",
    "正午",
    "中午",
    "午后",
    "下午",
    "傍晚",
    "黄昏",
    "日落",
    "入夜",
    "晚上",
    "夜晚",
    "深夜",
    "午夜",
    "半夜",
    "次日",
    "翌日",
    "明日",
    "昨日",
    "今日",
    "dawn",
    "morning",
    "noon",
    "afternoon",
    "dusk",
    "evening",
    "night",
    "midnight",
    "next day",
];

const FANTASY_CALENDAR_MARKERS: &[&str] = &[
    "星历",
    "纪元",
    "王国历",
    "帝国历",
    "魔法历",
    "神历",
    "圣历",
    "天元",
    "历元",
    "灵历",
    "妖历",
    "仙历",
    "fantasy",
    "custom",
];

fn value_to_scalar_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => {
            let trimmed = s.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
        Value::Number(n) => Some(n.to_string()),
        Value::Array(arr) => arr.first().and_then(value_to_scalar_string),
        _ => None,
    }
}

fn value_to_i32(v: &Value) -> Option<i32> {
    match v {
        Value::Number(n) => n.as_i64().and_then(|x| i32::try_from(x).ok()),
        Value::String(s) => {
            let digits: String = s
                .trim()
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '-')
                .collect();
            digits.parse::<i32>().ok()
        }
        Value::Array(arr) => arr.first().and_then(value_to_i32),
        _ => None,
    }
}

fn parse_calendar_hint(text: &str) -> Option<WorldCalendarKind> {
    let lower = text.to_ascii_lowercase();
    if lower.contains("fixture-utc") || lower.contains("fixture_utc") || lower.contains("utc") {
        return Some(WorldCalendarKind::FixtureUtc);
    }
    if FANTASY_CALENDAR_MARKERS
        .iter()
        .any(|m| text.contains(m) || lower.contains(m))
    {
        return Some(WorldCalendarKind::Unknown);
    }
    if lower.contains("iso")
        || lower.contains("gregorian")
        || text.contains("公历")
        || text.contains("西历")
    {
        return Some(WorldCalendarKind::IsoGregorian);
    }
    None
}

fn parse_explicit_weekday(text: &str) -> Option<u8> {
    let zh_patterns: &[(&[&str], u8)] = &[
        (&["星期日", "星期天", "周日", "周天", "礼拜日", "礼拜天"], 0),
        (&["星期一", "周一", "礼拜一"], 1),
        (&["星期二", "周二", "礼拜二"], 2),
        (&["星期三", "周三", "礼拜三"], 3),
        (&["星期四", "周四", "礼拜四"], 4),
        (&["星期五", "周五", "礼拜五"], 5),
        (&["星期六", "周六", "礼拜六"], 6),
    ];
    for (patterns, wd) in zh_patterns {
        if patterns.iter().any(|p| text.contains(p)) {
            return Some(*wd);
        }
    }

    let trimmed = text.trim();
    match trimmed {
        "日" | "天" | "0" | "7" => return Some(0),
        "一" | "1" => return Some(1),
        "二" | "2" => return Some(2),
        "三" | "3" => return Some(3),
        "四" | "4" => return Some(4),
        "五" | "5" => return Some(5),
        "六" | "6" => return Some(6),
        _ => {}
    }

    // Word-boundary ASCII English weekday match so "sunny" doesn't match "sun".
    for token in text
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|t| !t.is_empty())
    {
        match token.to_ascii_lowercase().as_str() {
            "sunday" | "sun" => return Some(0),
            "monday" | "mon" => return Some(1),
            "tuesday" | "tue" | "tues" => return Some(2),
            "wednesday" | "wed" => return Some(3),
            "thursday" | "thu" | "thur" | "thurs" => return Some(4),
            "friday" | "fri" => return Some(5),
            "saturday" | "sat" => return Some(6),
            _ => {}
        }
    }
    None
}

fn parse_simple_cn_u32(s: &str) -> Option<u32> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if s.chars().all(|c| c.is_ascii_digit()) {
        return s.parse::<u32>().ok();
    }
    let digit = |c: char| -> Option<u32> {
        match c {
            '零' | '〇' => Some(0),
            '一' => Some(1),
            '二' | '两' => Some(2),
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
        if chars[0] == '十' {
            return Some(10);
        }
        return digit(chars[0]);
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

fn parse_day_index_from_str(text: &str) -> Option<u32> {
    // Match `第N天` / `第N日`
    if let Some(start) = text.find('第') {
        let rest = &text[start + '第'.len_utf8()..];
        for end_marker in ['天', '日'] {
            if let Some(end_idx) = rest.find(end_marker) {
                let inner = &rest[..end_idx];
                if let Some(n) = parse_simple_cn_u32(inner) {
                    if n > 0 {
                        return Some(n);
                    }
                }
            }
        }
    }
    // Match `Day N` / `day N`
    let lower = text.to_ascii_lowercase();
    if let Some(pos) = lower.find("day") {
        let after = &lower[pos + 3..];
        let after_trim = after.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '#' || c == ':' || c == '-');
        let digits: String = after_trim.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse::<u32>() {
            if n > 0 {
                return Some(n);
            }
        }
    }
    None
}

fn parse_ymd_from_str(text: &str) -> Option<(i32, u8, u8)> {
    // 1. ASCII `YYYY-MM-DD`, `YYYY/MM/DD`, `YYYY.MM.DD`
    let bytes = text.as_bytes();
    for i in 0..bytes.len() {
        if i + 8 > bytes.len() {
            break;
        }
        if !bytes[i].is_ascii_digit() {
            continue;
        }
        // Avoid matching in the middle of a longer number.
        if i > 0 && bytes[i - 1].is_ascii_digit() {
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
                return Some((y, m, d));
            }
        }
    }

    // 2. Chinese `YYYY年M月D日`
    if let Some(y_pos) = text.find('年') {
        let before_y = &text[..y_pos];
        let y_digits: String = before_y
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        if !y_digits.is_empty() && y_digits.len() <= 4 {
            let after_y = &text[y_pos + '年'.len_utf8()..];
            if let Some(m_pos) = after_y.find('月') {
                let m_str = after_y[..m_pos].trim();
                let after_m = &after_y[m_pos + '月'.len_utf8()..];
                let d_str: String = after_m
                    .trim_start()
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                if let (Ok(y), Ok(m), Ok(d)) = (
                    y_digits.parse::<i32>(),
                    m_str.parse::<u8>(),
                    d_str.parse::<u8>(),
                ) {
                    if (1..=12).contains(&m) && (1..=31).contains(&d) {
                        return Some((y, m, d));
                    }
                }
            }
        }
    }
    None
}

fn parse_md_from_str(text: &str) -> Option<(u8, u8)> {
    // 1. Chinese `M月D日` / `M月D号`
    if let Some(m_pos) = text.find('月') {
        let before_m = &text[..m_pos];
        let m_digits: String = before_m
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        let after_m = &text[m_pos + '月'.len_utf8()..];
        let d_digits: String = after_m
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let (Ok(m), Ok(d)) = (m_digits.parse::<u8>(), d_digits.parse::<u8>()) {
            if (1..=12).contains(&m) && (1..=31).contains(&d) {
                return Some((m, d));
            }
        }
    }

    // 2. ASCII `MM-DD` or `MM/DD` (ensuring not preceded by a digit or `YYYY-`)
    let bytes = text.as_bytes();
    for i in 0..bytes.len() {
        if !bytes[i].is_ascii_digit() {
            continue;
        }
        if i > 0 && (bytes[i - 1].is_ascii_digit() || matches!(bytes[i - 1], b'-' | b'/' | b':')) {
            continue;
        }
        let mut m_end = i;
        while m_end < bytes.len() && bytes[m_end].is_ascii_digit() {
            m_end += 1;
        }
        if !(1..=2).contains(&(m_end - i)) || m_end >= bytes.len() {
            continue;
        }
        let sep = bytes[m_end];
        if !matches!(sep, b'-' | b'/') {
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
        if d_end < bytes.len() && matches!(bytes[d_end], b'-' | b'/' | b':') {
            continue;
        }
        if let (Ok(m), Ok(d)) = (
            text[i..m_end].parse::<u8>(),
            text[d_start..d_end].parse::<u8>(),
        ) {
            if (1..=12).contains(&m) && (1..=31).contains(&d) {
                return Some((m, d));
            }
        }
    }
    None
}

fn parse_hm_from_str(text: &str) -> Option<(u8, u8)> {
    // 1. ASCII `HH:MM`
    let bytes = text.as_bytes();
    for i in 0..bytes.len() {
        if !bytes[i].is_ascii_digit() {
            continue;
        }
        if i > 0 && bytes[i - 1].is_ascii_digit() {
            continue;
        }
        let mut h_end = i;
        while h_end < bytes.len() && bytes[h_end].is_ascii_digit() {
            h_end += 1;
        }
        if !(1..=2).contains(&(h_end - i)) || h_end >= bytes.len() || bytes[h_end] != b':' {
            continue;
        }
        let min_start = h_end + 1;
        let mut min_end = min_start;
        while min_end < bytes.len() && bytes[min_end].is_ascii_digit() {
            min_end += 1;
        }
        if min_end - min_start != 2 {
            continue;
        }
        if let (Ok(h), Ok(min)) = (
            text[i..h_end].parse::<u8>(),
            text[min_start..min_end].parse::<u8>(),
        ) {
            if h <= 23 && min <= 59 {
                return Some((h, min));
            }
        }
    }
    // 2. Chinese `H时M分` / `H点M分`
    for h_sep in ['时', '点'] {
        if let Some(h_pos) = text.find(h_sep) {
            let before_h = &text[..h_pos];
            let h_digits: String = before_h
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            let after_h = &text[h_pos + h_sep.len_utf8()..];
            if let Some(f_pos) = after_h.find('分') {
                let min_digits = after_h[..f_pos].trim();
                if let (Ok(h), Ok(min)) = (h_digits.parse::<u8>(), min_digits.parse::<u8>()) {
                    if h <= 23 && min <= 59 {
                        return Some((h, min));
                    }
                }
            }
        }
    }
    None
}

fn parse_vague_label_from_str(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    for token in VAGUE_TIME_TOKENS {
        if token.is_ascii() {
            if lower
                .split(|c: char| !c.is_ascii_alphabetic() && c != ' ')
                .any(|seg| seg.trim() == *token || lower.contains(token))
            {
                // Avoid partial ASCII matches like "knight" for "night".
                if let Some(idx) = lower.find(token) {
                    let before_ok = idx == 0 || !lower.as_bytes()[idx - 1].is_ascii_alphabetic();
                    let end = idx + token.len();
                    let after_ok =
                        end == lower.len() || !lower.as_bytes()[end].is_ascii_alphabetic();
                    if before_ok && after_ok {
                        return Some((*token).to_string());
                    }
                }
            }
        } else if text.contains(token) {
            return Some((*token).to_string());
        }
    }
    None
}

fn parse_clock_from_text(text: &str, explicit_calendar: Option<WorldCalendarKind>) -> Option<StructuredStoryClock> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }

    let hint = explicit_calendar.or_else(|| parse_calendar_hint(trimmed));
    let mut clock = StructuredStoryClock {
        calendar: hint.unwrap_or(WorldCalendarKind::Unknown),
        raw_source: trimmed.to_string(),
        ..Default::default()
    };

    if let Some((y, m, d)) = parse_ymd_from_str(trimmed) {
        clock.year = Some(y);
        clock.month = Some(m);
        clock.day = Some(d);
        if hint.is_none() && y >= 1000 {
            clock.calendar = WorldCalendarKind::IsoGregorian;
        }
    } else if let Some((m, d)) = parse_md_from_str(trimmed) {
        clock.month = Some(m);
        clock.day = Some(d);
    }

    if let Some(di) = parse_day_index_from_str(trimmed) {
        clock.day_index = Some(di);
    }
    if let Some((h, min)) = parse_hm_from_str(trimmed) {
        clock.hour = Some(h);
        clock.minute = Some(min);
    }
    if let Some(wd) = parse_explicit_weekday(trimmed) {
        clock.weekday = Some(wd);
    }
    if let Some(vague) = parse_vague_label_from_str(trimmed) {
        clock.vague_label = Some(vague);
    }

    finalize_clock_weekday(&mut clock);

    let has_any = clock.has_structured_date()
        || clock.hour.is_some()
        || clock.vague_label.is_some();
    has_any.then_some(clock)
}

fn finalize_clock_weekday(clock: &mut StructuredStoryClock) {
    if clock.weekday.is_some() {
        return;
    }
    if matches!(
        clock.calendar,
        WorldCalendarKind::IsoGregorian | WorldCalendarKind::FixtureUtc
    ) {
        if let (Some(y), Some(m), Some(d)) = (clock.year, clock.month, clock.day) {
            clock.weekday = gregorian_weekday(y, m, d);
        }
    }
}

fn extract_clock_from_map(map: &serde_json::Map<String, Value>) -> Option<StructuredStoryClock> {
    let explicit_calendar = CLOCK_CALENDAR_LEAF_KEYS
        .iter()
        .find_map(|k| map.get(*k).and_then(value_to_scalar_string))
        .and_then(|s| parse_calendar_hint(&s));

    let mut clock = StructuredStoryClock {
        calendar: explicit_calendar.unwrap_or(WorldCalendarKind::Unknown),
        ..Default::default()
    };
    let mut raw_parts: Vec<String> = Vec::new();

    // 1. Combined date/time strings (`当前时间`, `日期`, `时间`, etc.)
    for key in CLOCK_COMBINED_LEAF_KEYS {
        if let Some(val) = map.get(*key) {
            if let Some(sub_obj) = val.as_object() {
                if let Some(sub_clock) = extract_clock_from_map(sub_obj) {
                    merge_clock_fields(&mut clock, &sub_clock);
                    if !sub_clock.raw_source.is_empty() {
                        raw_parts.push(sub_clock.raw_source);
                    }
                }
            } else if let Some(s) = value_to_scalar_string(val) {
                if let Some(parsed) = parse_clock_from_text(&s, explicit_calendar) {
                    merge_clock_fields(&mut clock, &parsed);
                }
                raw_parts.push(format!("{key}:{s}"));
            }
        }
    }

    // 2. Split Year / Month / Day / Hour / Minute fields
    let split_year = ["年", "年份", "year", "Year"]
        .iter()
        .find_map(|k| map.get(*k).and_then(value_to_i32));
    let split_month = ["月", "月份", "month", "Month"]
        .iter()
        .find_map(|k| map.get(*k).and_then(value_to_i32))
        .and_then(|v| u8::try_from(v).ok())
        .filter(|m| (1..=12).contains(m));
    let split_day = ["日", "号", "day_of_month", "dayOfMonth"]
        .iter()
        .find_map(|k| map.get(*k).and_then(value_to_i32))
        .and_then(|v| u8::try_from(v).ok())
        .filter(|d| (1..=31).contains(d));
    let split_hour = ["时", "小时", "hour", "Hour"]
        .iter()
        .find_map(|k| map.get(*k).and_then(value_to_i32))
        .and_then(|v| u8::try_from(v).ok())
        .filter(|h| *h <= 23);
    let split_minute = ["分", "分钟", "minute", "Minute"]
        .iter()
        .find_map(|k| map.get(*k).and_then(value_to_i32))
        .and_then(|v| u8::try_from(v).ok())
        .filter(|m| *m <= 59);

    if clock.year.is_none() {
        if let Some(y) = split_year {
            clock.year = Some(y);
            if explicit_calendar.is_none() && clock.calendar == WorldCalendarKind::Unknown && y >= 1000 {
                clock.calendar = WorldCalendarKind::IsoGregorian;
            }
            raw_parts.push(format!("年:{y}"));
        }
    }
    if clock.month.is_none() {
        if let Some(m) = split_month {
            clock.month = Some(m);
            raw_parts.push(format!("月:{m}"));
        }
    }
    if clock.day.is_none() {
        if let Some(d) = split_day {
            clock.day = Some(d);
            raw_parts.push(format!("日:{d}"));
        }
    }
    if clock.hour.is_none() {
        if let Some(h) = split_hour {
            clock.hour = Some(h);
            raw_parts.push(format!("时:{h}"));
        }
    }
    if clock.minute.is_none() {
        if let Some(min) = split_minute {
            clock.minute = Some(min);
            raw_parts.push(format!("分:{min}"));
        }
    }

    // 3. Explicit weekday (`星期`, `周几`, `weekday`, ...)
    if clock.weekday.is_none() {
        for key in CLOCK_WEEKDAY_LEAF_KEYS {
            if let Some(s) = map.get(*key).and_then(value_to_scalar_string) {
                if let Some(wd) = parse_explicit_weekday(&s) {
                    clock.weekday = Some(wd);
                    raw_parts.push(format!("{key}:{s}"));
                    break;
                }
            }
        }
    }

    // 4. Explicit day counter (`天数`, `第几天`, `day`, ...)
    if clock.day_index.is_none() {
        for key in CLOCK_DAY_INDEX_LEAF_KEYS
            .iter()
            .chain(["day", "Day"].iter())
        {
            if let Some(val) = map.get(*key) {
                if let Some(s) = value_to_scalar_string(val) {
                    // If `day` is paired with `month` (split date), treat numeric `day` as day-of-month, not day_index.
                    if (*key == "day" || *key == "Day") && split_month.is_some() {
                        if clock.day.is_none() {
                            if let Ok(d) = s.parse::<u8>() {
                                if (1..=31).contains(&d) {
                                    clock.day = Some(d);
                                    raw_parts.push(format!("{key}:{d}"));
                                    break;
                                }
                            }
                        }
                        continue;
                    }
                    let parsed_di = parse_day_index_from_str(&s).or_else(|| {
                        s.parse::<u32>().ok().filter(|&n| n > 0)
                    });
                    if let Some(di) = parsed_di {
                        clock.day_index = Some(di);
                        raw_parts.push(format!("{key}:{s}"));
                        break;
                    }
                }
            }
        }
    }

    // 5. Remaining days (`剩余天数`) — preserved as vague/countdown label without fabricating elapsed day_index.
    for key in CLOCK_REMAINING_DAYS_KEYS {
        if let Some(s) = map.get(*key).and_then(value_to_scalar_string) {
            if clock.vague_label.is_none() {
                if s.chars().all(|c| c.is_ascii_digit()) {
                    clock.vague_label = Some(format!("剩余{s}天"));
                } else {
                    clock.vague_label = Some(s.clone());
                }
            }
            raw_parts.push(format!("{key}:{s}"));
            break;
        }
    }

    // 6. Period / vague label (`时段`, `时刻`, ...)
    if clock.vague_label.is_none() {
        for key in CLOCK_PERIOD_LEAF_KEYS {
            if let Some(s) = map.get(*key).and_then(value_to_scalar_string) {
                let label = parse_vague_label_from_str(&s).unwrap_or_else(|| s.clone());
                clock.vague_label = Some(label);
                raw_parts.push(format!("{key}:{s}"));
                break;
            }
        }
    }

    finalize_clock_weekday(&mut clock);

    let has_any = clock.has_structured_date()
        || clock.hour.is_some()
        || clock.vague_label.is_some();
    if !has_any {
        return None;
    }
    clock.raw_source = raw_parts.join(" | ");
    Some(clock)
}

fn merge_clock_fields(dst: &mut StructuredStoryClock, src: &StructuredStoryClock) {
    if dst.calendar == WorldCalendarKind::Unknown && src.calendar != WorldCalendarKind::Unknown {
        dst.calendar = src.calendar;
    }
    if dst.year.is_none() {
        dst.year = src.year;
    }
    if dst.month.is_none() {
        dst.month = src.month;
    }
    if dst.day.is_none() {
        dst.day = src.day;
    }
    if dst.day_index.is_none() {
        dst.day_index = src.day_index;
    }
    if dst.weekday.is_none() {
        dst.weekday = src.weekday;
    }
    if dst.hour.is_none() {
        dst.hour = src.hour;
    }
    if dst.minute.is_none() {
        dst.minute = src.minute;
    }
    if dst.vague_label.is_none() {
        dst.vague_label = src.vague_label.clone();
    }
}

/// Extract a structured story clock from committed `stat_data` and/or `universal_state.scene.time_label`.
///
/// - Supports Chinese & English container keys (`世界`, `世界状态`, `世界栏`, `世界信息`, `全局信息`,
///   `当前`, `日程`, `时间与轮回`, etc.) and leaf keys (`当前时间`, `日期`, `时间`, `星期`,
///   `剩余天数`, split `年`/`月`/`日`).
/// - NEVER uses wall-clock time.
/// - NEVER fabricates minutes or weekdays for vague labels (`傍晚`, `次日`) or unknown calendars.
pub fn extract_structured_story_clock(
    stat_data: Option<&Value>,
    universal_time_label: Option<&str>,
) -> Option<StructuredStoryClock> {
    let mut best: Option<StructuredStoryClock> = None;

    if let Some(obj) = stat_data.and_then(Value::as_object) {
        for container_key in CLOCK_CONTAINER_KEYS {
            if let Some(sub) = obj.get(*container_key).and_then(Value::as_object) {
                if let Some(candidate) = extract_clock_from_map(sub) {
                    if candidate.has_structured_date() {
                        best = Some(candidate);
                        break;
                    } else if best.is_none() {
                        best = Some(candidate);
                    }
                }
            }
        }
        if best.as_ref().is_none_or(|c| !c.has_structured_date()) {
            if let Some(root_candidate) = extract_clock_from_map(obj) {
                if root_candidate.has_structured_date() || best.is_none() {
                    best = Some(root_candidate);
                }
            }
        }
    }

    if let Some(label) = universal_time_label {
        if let Some(u_clock) = parse_clock_from_text(label, None) {
            match best {
                None => best = Some(u_clock),
                Some(ref mut existing) => {
                    if !existing.has_structured_date() && u_clock.has_structured_date() {
                        let mut merged = u_clock;
                        merge_clock_fields(&mut merged, existing);
                        *existing = merged;
                    } else {
                        merge_clock_fields(existing, &u_clock);
                    }
                }
            }
        }
    }

    if let Some(ref mut c) = best {
        finalize_clock_weekday(c);
    }
    best
}

// ---------------------------------------------------------------------------
// Token Estimation, Sanitization, and Suppression Keys
// ---------------------------------------------------------------------------

/// Fast, pure, CJK-aware conservative token estimator for short world cues (`<= 120` chars).
pub fn estimate_world_cue_tokens(cue: &str) -> usize {
    if cue.is_empty() {
        return 0;
    }
    let mut non_ascii = 0usize;
    let mut ascii = 0usize;
    for ch in cue.chars() {
        if ch.is_ascii() {
            ascii += 1;
        } else {
            non_ascii += 1;
        }
    }
    // ~1.2 tokens per non-ASCII char, ~0.35 tokens per ASCII char, rounded up.
    (non_ascii * 12 + ascii * 4 + 9) / 10
}

/// Sanitize and cap curated rules for a single card to `WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD` (8).
pub fn sanitize_world_curated_rules(rules: Vec<WorldCuratedRule>) -> Vec<WorldCuratedRule> {
    let mut out = Vec::with_capacity(rules.len().min(WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD));
    let mut seen_ids = HashSet::new();
    for mut rule in rules {
        if out.len() >= WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD {
            break;
        }
        rule.id = rule.id.trim().to_string();
        if rule.id.is_empty() || !seen_ids.insert(rule.id.clone()) {
            continue;
        }
        rule.card_revision = rule.card_revision.trim().to_string();
        rule.title = rule.title.trim().to_string();
        rule.premise_a.id = rule.premise_a.id.trim().to_string();
        rule.premise_a.source_id = rule.premise_a.source_id.trim().to_string();
        rule.premise_a.text = rule.premise_a.text.trim().to_string();
        rule.premise_b.id = rule.premise_b.id.trim().to_string();
        rule.premise_b.source_id = rule.premise_b.source_id.trim().to_string();
        rule.premise_b.text = rule.premise_b.text.trim().to_string();
        rule.weakest_consequence = rule.weakest_consequence.trim().to_string();
        rule.triggers = rule
            .triggers
            .into_iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();
        rule.invalidating_evidence = rule
            .invalidating_evidence
            .into_iter()
            .map(|e| e.trim().to_string())
            .filter(|e| !e.is_empty())
            .collect();
        out.push(rule);
    }
    out
}

/// Append a leaf-free dedup key to the session suppression history while enforcing FIFO cap `<= 64`.
pub fn push_world_suppression_key(keys: &mut Vec<String>, key: String) {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Some(pos) = keys.iter().position(|existing| existing == trimmed) {
        keys.remove(pos);
    }
    keys.push(trimmed.to_string());
    if keys.len() > WORLD_INFERENCE_MAX_SUPPRESSION_KEYS {
        let excess = keys.len() - WORLD_INFERENCE_MAX_SUPPRESSION_KEYS;
        keys.drain(0..excess);
    }
}

// ---------------------------------------------------------------------------
// Core Pure Evaluation Algorithm
// ---------------------------------------------------------------------------

fn norm_key(s: &str) -> String {
    s.trim().to_ascii_lowercase()
}

fn classify_clock_status(clock: Option<&StructuredStoryClock>) -> String {
    match clock {
        None => "missing".to_string(),
        Some(c) if c.has_structured_date() => "structured".to_string(),
        Some(_) => "vague_only".to_string(),
    }
}

fn is_lore_fact_record(rec: &WorldPremiseRecord) -> bool {
    let id = rec.id.trim();
    let src = rec.source_id.trim();
    id.starts_with("lore:") || id.starts_with("lore_cal:") || src.starts_with("lore:")
}

fn canonical_source_id(source_id: &str) -> String {
    let trimmed = source_id.trim();
    trimmed
        .strip_prefix("lore:")
        .unwrap_or(trimmed)
        .trim()
        .to_ascii_lowercase()
}

#[allow(dead_code)]
fn enclosing_source_entry(source_id: &str) -> String {
    let canon = canonical_source_id(source_id);
    canon
        .split('#')
        .next()
        .unwrap_or(&canon)
        .trim()
        .to_string()
}

fn normalize_premise_text(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

fn is_cn_numeral_char(c: char) -> bool {
    matches!(
        c,
        '零' | '〇' | '一' | '二' | '两' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十'
    )
}

fn is_schedule_separator(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '-' | '*'
                | '•'
                | '·'
                | ':'
                | '：'
                | ','
                | '，'
                | '、'
                | ';'
                | '；'
                | '。'
                | '~'
                | '～'
                | '—'
                | '–'
                | '('
                | ')'
                | '（'
                | '）'
                | '['
                | ']'
                | '【'
                | '】'
        )
}

fn strip_range_connector(s: &str) -> Option<&str> {
    let s = s.trim_start();
    for conn in ["至", "到", "～", "~", "—", "–", "-"] {
        if let Some(rest) = s.strip_prefix(conn) {
            return Some(rest.trim_start());
        }
    }
    None
}

fn strip_leading_digits(s: &str, min_len: usize, max_len: usize) -> Option<&str> {
    let count = s.bytes().take_while(|b| b.is_ascii_digit()).count();
    if count >= min_len && count <= max_len {
        Some(&s[count..])
    } else {
        None
    }
}

fn strip_leading_cn_numeral(s: &str) -> Option<&str> {
    let mut end = 0usize;
    for (idx, ch) in s.char_indices() {
        if is_cn_numeral_char(ch) {
            end = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    (end > 0).then(|| &s[end..])
}

fn strip_leading_date_or_range(s: &str) -> Option<&str> {
    // 1. ASCII YYYY-MM-DD / YYYY/MM/DD / YYYY.MM.DD (with optional range tail)
    if let Some(after_y) = strip_leading_digits(s, 4, 4) {
        if let Some(sep) = after_y.as_bytes().first().copied() {
            if matches!(sep, b'-' | b'/' | b'.') {
                if let Some(after_m) = strip_leading_digits(&after_y[1..], 1, 2) {
                    if after_m.as_bytes().first().copied() == Some(sep) {
                        if let Some(mut rest) = strip_leading_digits(&after_m[1..], 1, 2) {
                            if let Some(after_conn) = strip_range_connector(rest) {
                                if let Some(after_end) = strip_leading_date_or_range(after_conn) {
                                    rest = after_end;
                                } else if let Some(after_ed) =
                                    strip_leading_digits(after_conn, 1, 2)
                                {
                                    rest = after_ed
                                        .strip_prefix('日')
                                        .or_else(|| after_ed.strip_prefix('号'))
                                        .unwrap_or(after_ed);
                                }
                            }
                            return Some(rest);
                        }
                    }
                }
            }
        }
    }

    // 2. Chinese year `YYYY年`
    if let Some(after_y) = strip_leading_digits(s, 1, 4) {
        if let Some(rest) = after_y.strip_prefix('年') {
            return Some(rest);
        }
    }

    // 3. Arabic Chinese month-day (`9月15日`, `9月15-18日`, `9月15日-18日`, `9月28日-10月2日`)
    if let Some(after_m) = strip_leading_digits(s, 1, 2) {
        if let Some(after_yue) = after_m.strip_prefix('月') {
            if let Some(after_d) = strip_leading_digits(after_yue.trim_start(), 1, 2) {
                let mut rest = after_d
                    .strip_prefix('日')
                    .or_else(|| after_d.strip_prefix('号'))
                    .unwrap_or(after_d);
                if let Some(after_conn) = strip_range_connector(rest) {
                    if let Some(after_em) = strip_leading_digits(after_conn, 1, 2)
                        .and_then(|r| r.strip_prefix('月'))
                    {
                        if let Some(after_ed) = strip_leading_digits(after_em.trim_start(), 1, 2) {
                            rest = after_ed
                                .strip_prefix('日')
                                .or_else(|| after_ed.strip_prefix('号'))
                                .unwrap_or(after_ed);
                        }
                    } else if let Some(after_ed) = strip_leading_digits(after_conn, 1, 2) {
                        rest = after_ed
                            .strip_prefix('日')
                            .or_else(|| after_ed.strip_prefix('号'))
                            .unwrap_or(after_ed);
                    }
                }
                return Some(rest);
            }
        }
    }

    // 4. Chinese-numeral month-day (`九月十五日`, `九月十五日至十八日`)
    if let Some(after_m) = strip_leading_cn_numeral(s) {
        if let Some(after_yue) = after_m.strip_prefix('月') {
            if let Some(after_d) = strip_leading_cn_numeral(after_yue.trim_start()) {
                let mut rest = after_d
                    .strip_prefix('日')
                    .or_else(|| after_d.strip_prefix('号'))
                    .unwrap_or(after_d);
                if let Some(after_conn) = strip_range_connector(rest) {
                    if let Some(after_em) = strip_leading_cn_numeral(after_conn)
                        .and_then(|r| r.strip_prefix('月'))
                    {
                        if let Some(after_ed) = strip_leading_cn_numeral(after_em.trim_start()) {
                            rest = after_ed
                                .strip_prefix('日')
                                .or_else(|| after_ed.strip_prefix('号'))
                                .unwrap_or(after_ed);
                        }
                    } else if let Some(after_ed) = strip_leading_cn_numeral(after_conn) {
                        rest = after_ed
                            .strip_prefix('日')
                            .or_else(|| after_ed.strip_prefix('号'))
                            .unwrap_or(after_ed);
                    }
                }
                return Some(rest);
            }
        }
    }

    // 5. Arabic day-of-month (`15日`, `15-18日`, `15日-18日`, `15号`)
    if let Some(after_d) = strip_leading_digits(s, 1, 2) {
        if let Some(rest_day) = after_d
            .strip_prefix('日')
            .or_else(|| after_d.strip_prefix('号'))
        {
            let mut rest = rest_day;
            if let Some(after_conn) = strip_range_connector(rest) {
                if let Some(after_ed) = strip_leading_digits(after_conn, 1, 2) {
                    rest = after_ed
                        .strip_prefix('日')
                        .or_else(|| after_ed.strip_prefix('号'))
                        .unwrap_or(after_ed);
                }
            }
            return Some(rest);
        }
        if let Some(after_conn) = strip_range_connector(after_d) {
            if let Some(after_ed) = strip_leading_digits(after_conn, 1, 2) {
                if let Some(rest) = after_ed
                    .strip_prefix('日')
                    .or_else(|| after_ed.strip_prefix('号'))
                {
                    return Some(rest);
                }
            }
        }
    }

    // 6. Chinese-numeral day-of-month (`十五日`, `十五号`)
    if let Some(after_d) = strip_leading_cn_numeral(s) {
        if let Some(rest) = after_d
            .strip_prefix('日')
            .or_else(|| after_d.strip_prefix('号'))
        {
            return Some(rest);
        }
    }

    // 7. ASCII `MM-DD` / `MM/DD` (with optional range tail)
    if let Some(after_m) = strip_leading_digits(s, 1, 2) {
        if let Some(sep) = after_m.as_bytes().first().copied() {
            if matches!(sep, b'-' | b'/') {
                if let Some(mut rest) = strip_leading_digits(&after_m[1..], 1, 2) {
                    if let Some(after_conn) = strip_range_connector(rest) {
                        if let Some(after_end) = strip_leading_date_or_range(after_conn) {
                            rest = after_end;
                        } else if let Some(after_ed) = strip_leading_digits(after_conn, 1, 2) {
                            rest = after_ed;
                        }
                    }
                    return Some(rest);
                }
            }
        }
    }

    None
}

fn strip_ascii_word_prefix<'a>(s: &'a str, word: &str) -> Option<&'a str> {
    let rest = s.strip_prefix(word)?;
    match rest.as_bytes().first() {
        None => Some(rest),
        Some(b) if !b.is_ascii_alphanumeric() => Some(rest),
        _ => None,
    }
}

/// Extracts a normalized event subject fingerprint from a premise text by stripping leading
/// recurrence markers, calendar dates/ranges, weekdays, generic boilerplate verbs, and
/// punctuation so same-day distinct events (`开学仪式` vs `全城交通管制`) stay distinct while
/// duplicate copies/rephrasings of the same event normalize to the same subject.
fn normalize_event_subject(text: &str) -> String {
    let lower = text.trim().to_ascii_lowercase();
    let mut cur = lower.as_str();

    const CN_SCHEDULE_PREFIXES: &[&str] = &[
        "每星期日", "每星期天", "每星期一", "每星期二", "每星期三", "每星期四", "每星期五", "每星期六",
        "每礼拜日", "每礼拜天", "每礼拜一", "每礼拜二", "每礼拜三", "每礼拜四", "每礼拜五", "每礼拜六",
        "每周日", "每周天", "每周一", "每周二", "每周三", "每周四", "每周五", "每周六",
        "星期日", "星期天", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六",
        "礼拜日", "礼拜天", "礼拜一", "礼拜二", "礼拜三", "礼拜四", "礼拜五", "礼拜六",
        "周日", "周天", "周一", "周二", "周三", "周四", "周五", "周六",
        "每年的", "每月的", "每周的", "每年", "每月", "每周", "每逢", "每到", "逢",
    ];
    const CN_BOILERPLATE_PREFIXES: &[&str] = &[
        "当天", "当日", "全天", "上午", "下午", "早晨", "清晨", "傍晚", "晚间", "夜间",
        "将会", "举行", "举办", "实施", "开展", "召开", "进行", "实行", "推行", "将", "会", "于", "在",
    ];
    const EN_PREFIXES: &[&str] = &[
        "every year", "every month", "every week", "annually", "monthly", "weekly",
        "every", "each", "on",
        "sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday",
        "sun", "mon", "tue", "tues", "wed", "thu", "thur", "thurs", "fri", "sat",
        "january", "february", "march", "april", "may", "june",
        "july", "august", "september", "october", "november", "december",
        "jan", "feb", "mar", "apr", "jun", "jul", "aug", "sep", "sept", "oct", "nov", "dec",
    ];

    loop {
        let before = cur;
        cur = cur.trim_start_matches(is_schedule_separator);

        if let Some(rest) = CN_SCHEDULE_PREFIXES
            .iter()
            .find_map(|p| cur.strip_prefix(p))
        {
            cur = rest;
            continue;
        }
        if let Some(rest) = strip_leading_date_or_range(cur) {
            cur = rest;
            continue;
        }
        if let Some(rest) = EN_PREFIXES
            .iter()
            .find_map(|p| strip_ascii_word_prefix(cur, p))
        {
            cur = rest;
            continue;
        }
        if let Some(rest) = CN_BOILERPLATE_PREFIXES
            .iter()
            .find_map(|p| cur.strip_prefix(p))
        {
            cur = rest;
            continue;
        }
        if cur == before {
            break;
        }
    }

    // Strip embedded temporal markers (e.g. `1602年9月15日教堂周日礼拜` -> `教堂礼拜`) so
    // cross-kind (`WeeklyWeekday` vs `SpecificDate`) records for the same event normalize identically.
    let mut stripped_body = String::with_capacity(cur.len());
    let mut rest_scan = cur;
    const EMBEDDED_CN_TEMPORALS: &[&str] = &[
        "每星期日", "每星期天", "每星期一", "每星期二", "每星期三", "每星期四", "每星期五", "每星期六",
        "每礼拜日", "每礼拜天", "每礼拜一", "每礼拜二", "每礼拜三", "每礼拜四", "每礼拜五", "每礼拜六",
        "每周日", "每周天", "每周一", "每周二", "每周三", "每周四", "每周五", "每周六",
        "星期日", "星期天", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六",
        "礼拜日", "礼拜天", "礼拜一", "礼拜二", "礼拜三", "礼拜四", "礼拜五", "礼拜六",
        "周日", "周天", "周一", "周二", "周三", "周四", "周五", "周六",
        "主日",
    ];
    while !rest_scan.is_empty() {
        if let Some(after_date) = strip_leading_date_or_range(rest_scan) {
            rest_scan = after_date;
            continue;
        }
        if let Some(after_wd) = EMBEDDED_CN_TEMPORALS
            .iter()
            .find_map(|p| rest_scan.strip_prefix(p))
        {
            rest_scan = after_wd;
            continue;
        }
        let prev_is_ascii_alnum = stripped_body
            .chars()
            .next_back()
            .is_some_and(|c| c.is_ascii_alphanumeric());
        if !prev_is_ascii_alnum {
            if let Some(after_en) = EN_PREFIXES
                .iter()
                .find_map(|p| strip_ascii_word_prefix(rest_scan, p))
            {
                rest_scan = after_en;
                continue;
            }
        }
        if let Some(ch) = rest_scan.chars().next() {
            stripped_body.push(ch);
            rest_scan = &rest_scan[ch.len_utf8()..];
        } else {
            break;
        }
    }

    let cleaned: String = stripped_body
        .chars()
        .filter(|c| !is_schedule_separator(*c))
        .collect();
    if cleaned.is_empty() {
        let fallback: String = cur
            .chars()
            .filter(|c| !is_schedule_separator(*c))
            .collect();
        if fallback.is_empty() {
            lower
                .chars()
                .filter(|c| !is_schedule_separator(*c))
                .collect()
        } else {
            fallback
        }
    } else {
        cleaned
    }
}

fn distinct_numeric_discriminator(sa: &str, sb: &str) -> bool {
    let nums_a: Vec<&str> = sa
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .collect();
    let nums_b: Vec<&str> = sb
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .collect();
    !nums_a.is_empty() && !nums_b.is_empty() && nums_a != nums_b
}

fn extract_meaningful_ascii_subject_tokens(text: &str) -> Vec<String> {
    const STOPWORDS: &[&str] = &[
        "the", "and", "for", "with", "from", "into", "that", "this", "every", "each", "annual",
        "annually", "monthly", "weekly", "sunday", "sundays", "monday", "mondays", "tuesday",
        "tuesdays", "wednesday", "wednesdays", "thursday", "thursdays", "friday", "fridays",
        "saturday", "saturdays", "sun", "mon", "tue", "tues", "wed", "thu", "thur", "thurs",
        "fri", "sat", "january", "february", "march", "april", "may", "june", "july", "august",
        "september", "october", "november", "december", "jan", "feb", "mar", "apr", "jun",
        "jul", "aug", "sep", "sept", "oct", "nov", "dec", "day", "event", "public", "open",
        "opens", "held", "hold", "takes", "place",
    ];
    let mut tokens: Vec<String> = Vec::new();
    for raw in text.split(|c: char| !c.is_ascii_alphanumeric()) {
        let tok = raw.to_ascii_lowercase();
        if tok.len() < 3 || tok.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if STOPWORDS.contains(&tok.as_str()) {
            continue;
        }
        if !tokens.contains(&tok) {
            tokens.push(tok);
        }
    }
    tokens
}

fn subjects_are_paraphrases(sa: &str, sb: &str, raw_a: &str, raw_b: &str) -> bool {
    if sa.is_empty() || sb.is_empty() {
        return true;
    }
    if sa == sb {
        return true;
    }
    // Preserve explicitly numbered distinct items (e.g. `公开例行活动0` vs `公开例行活动1`).
    if distinct_numeric_discriminator(sa, sb) {
        return false;
    }
    // Pure ASCII/English subjects must compare word tokens rather than 26-letter character sets.
    if sa.is_ascii() && sb.is_ascii() {
        let toks_a = extract_meaningful_ascii_subject_tokens(raw_a);
        let toks_b = extract_meaningful_ascii_subject_tokens(raw_b);
        if toks_a.is_empty() || toks_b.is_empty() {
            return sa.contains(sb) || sb.contains(sa);
        }
        let set_a: HashSet<&str> = toks_a.iter().map(String::as_str).collect();
        let set_b: HashSet<&str> = toks_b.iter().map(String::as_str).collect();
        let shared = set_a.intersection(&set_b).count();
        let min_toks = set_a.len().min(set_b.len());
        if shared == set_a.len() && shared == set_b.len() {
            return true;
        }
        if shared >= 1 && min_toks == 1 && (sa.contains(sb) || sb.contains(sa)) {
            return true;
        }
        return shared >= 2 && min_toks > 0 && shared * 2 >= min_toks;
    }

    let chars_a: Vec<char> = sa.chars().collect();
    let chars_b: Vec<char> = sb.chars().collect();
    let min_len = chars_a.len().min(chars_b.len());
    if min_len >= 2 && (sa.contains(sb) || sb.contains(sa)) {
        return true;
    }
    // Check shared bigram + strong unique-character overlap (>= 4 shared chars and >= 50% of shorter subject)
    // to catch paraphrases like `圣穗酿造节开市` vs `圣穗节庆典开幕` across entries or calendar kinds,
    // while keeping genuinely distinct same-day events (`开学仪式` vs `全城交通管制`, or even
    // `王城开学仪式` vs `王城交通管制`) cleanly separable.
    let set_a: HashSet<char> = chars_a.iter().copied().collect();
    let set_b: HashSet<char> = chars_b.iter().copied().collect();
    let shared_chars = set_a.intersection(&set_b).count();
    let min_unique = set_a.len().min(set_b.len());
    if shared_chars >= 4 && min_unique > 0 && shared_chars * 2 >= min_unique {
        let bigrams_a: HashSet<(char, char)> =
            chars_a.windows(2).map(|w| (w[0], w[1])).collect();
        let has_shared_bigram = chars_b
            .windows(2)
            .any(|w| bigrams_a.contains(&(w[0], w[1])));
        if has_shared_bigram {
            return true;
        }
    }
    false
}

fn calendar_subjects_equivalent(a: &WorldPremiseRecord, b: &WorldPremiseRecord) -> bool {
    let mut subj_a = normalize_event_subject(&a.text);
    let mut subj_b = normalize_event_subject(&b.text);
    if subj_a.is_empty() || subj_b.is_empty() {
        return true;
    }
    // Strip a shared explicit venue/place token if both records share the same `place` and
    // non-empty event names remain, preventing two distinct events at the same venue from colliding.
    if let (Some(pa), Some(pb)) = (
        a.place.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        b.place.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    ) {
        let pa_norm = pa.to_ascii_lowercase();
        let pb_norm = pb.to_ascii_lowercase();
        if pa_norm == pb_norm && pa_norm.chars().count() >= 2 {
            let sa_stripped = subj_a.replace(&pa_norm, "");
            let sb_stripped = subj_b.replace(&pa_norm, "");
            if !sa_stripped.is_empty() && !sb_stripped.is_empty() {
                subj_a = sa_stripped;
                subj_b = sb_stripped;
            }
        }
    }
    subj_a == subj_b || subjects_are_paraphrases(&subj_a, &subj_b, &a.text, &b.text)
}

/// Checks whether a premise or curated-rule source ID is active given `active_sources`.
/// Matches exact IDs and canonical `lore:` entry/line-claim forms (`"lore_4"`, `"lore:lore_4"`,
/// `"lore_4#L18"`, `"lore:lore_4#L18"`).
/// When `active_sources` tracks exact line-level IDs (`lore:{entry_id}#L...` or `{entry_id}#L...`)
/// for an entry, a line-scoped query (`#L{n}`) requires an exact line match and will NOT fall back
/// to a bare entry-level `lore:{entry_id}` ID.
fn source_is_active(active_sources: &HashSet<String>, source_id: &str) -> bool {
    let trimmed = source_id.trim();
    if trimmed.is_empty() {
        return false;
    }
    if active_sources.contains(trimmed) {
        return true;
    }
    let (base, frag_opt) = match trimmed.split_once('#') {
        Some((b, f)) => (b.trim(), Some(f.trim())),
        None => (trimmed, None),
    };
    let entry_key = base.strip_prefix("lore:").unwrap_or(base).trim();

    if let Some(frag) = frag_opt {
        if !entry_key.is_empty() && !frag.is_empty() {
            let with_lore_frag = format!("lore:{entry_key}#{frag}");
            let plain_frag = format!("{entry_key}#{frag}");
            if active_sources.contains(&with_lore_frag) || active_sources.contains(&plain_frag) {
                return true;
            }
            // If line-level tracking is active for this entry, missing/removed `#L{n}` must NOT
            // be falsely satisfied by a bare entry-level `lore:{entry_key}` ID.
            let prefix_with_lore = format!("lore:{entry_key}#");
            let prefix_plain = format!("{entry_key}#");
            let has_line_level_for_entry = active_sources
                .iter()
                .any(|s| s.starts_with(&prefix_with_lore) || s.starts_with(&prefix_plain));
            if has_line_level_for_entry {
                return false;
            }
        }
        // Backward compatibility: prose-only entries or synthetic tests that only pass entry-level
        // `active_source_ids` (no `#` entries for `entry_key`).
        if !base.is_empty() && active_sources.contains(base) {
            return true;
        }
        if !entry_key.is_empty() {
            let with_lore = format!("lore:{entry_key}");
            if active_sources.contains(entry_key) || active_sources.contains(&with_lore) {
                return true;
            }
        }
        return false;
    }

    if !entry_key.is_empty() {
        let with_lore = format!("lore:{entry_key}");
        if active_sources.contains(entry_key) || active_sources.contains(&with_lore) {
            return true;
        }
        let prefix_with_lore = format!("lore:{entry_key}#");
        let prefix_plain = format!("{entry_key}#");
        if active_sources
            .iter()
            .any(|s| s.starts_with(&prefix_with_lore) || s.starts_with(&prefix_plain))
        {
            return true;
        }
    }
    false
}

/// Strict anti-self-pairing check that allows genuinely distinct sub-claims extracted from
/// different lines of one multi-line lorebook entry (including two distinct events on the same
/// date, e.g. `每年9月15日举行开学仪式` + `每年9月15日实施全城交通管制`), while rejecting
/// identical IDs/sources, matching `subject_id`s, exact text duplicates, or duplicate/paraphrased
/// copies of the same event across calendar kinds or lorebook entries.
fn are_distinct_premises_for_clock(
    a: &WorldPremiseRecord,
    b: &WorldPremiseRecord,
    clock: Option<&StructuredStoryClock>,
) -> bool {
    let a_id = a.id.trim();
    let b_id = b.id.trim();
    if a_id.is_empty() || b_id.is_empty() || a_id == b_id {
        return false;
    }
    let a_src = canonical_source_id(&a.source_id);
    let b_src = canonical_source_id(&b.source_id);
    if a_src.is_empty() || b_src.is_empty() || a_src == b_src {
        return false;
    }
    if let (Some(sa), Some(sb)) = (
        a.subject_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        b.subject_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
    ) {
        if sa.eq_ignore_ascii_case(sb) {
            return false;
        }
    }
    if normalize_premise_text(&a.text) == normalize_premise_text(&b.text) {
        return false;
    }

    let same_date_slot = (a.kind, a.year, a.month, a.day, a.weekday)
        == (b.kind, b.year, b.month, b.day, b.weekday);
    let same_clock_calendar = a.kind.is_calendar()
        && b.kind.is_calendar()
        && clock.is_some_and(|clk| {
            calendar_record_matches_clock(a, clk).0 && calendar_record_matches_clock(b, clk).0
        });
    if same_date_slot || same_clock_calendar {
        if calendar_subjects_equivalent(a, b) {
            return false;
        }
    }
    true
}

#[allow(dead_code)]
fn are_distinct_premises(a: &WorldPremiseRecord, b: &WorldPremiseRecord) -> bool {
    are_distinct_premises_for_clock(a, b, None)
}

fn build_reason_detail(
    reason_code: WorldInferenceReasonCode,
    kind: Option<WorldInferenceKind>,
    clock_status: &str,
    inspected_records: usize,
    eligible_count: usize,
    curated_rules_checked: usize,
    filtered_private_count: usize,
) -> String {
    match reason_code {
        WorldInferenceReasonCode::Disabled => "世界细节推演未启用。".to_string(),
        WorldInferenceReasonCode::Adopted => match kind {
            Some(WorldInferenceKind::CuratedRule) => "已采用导演确认规则提示。".to_string(),
            Some(WorldInferenceKind::Coincidence) => "已采用公共日程重合提示。".to_string(),
            Some(WorldInferenceKind::Dependency) => "已采用公开局势联动提示。".to_string(),
            Some(WorldInferenceKind::Obligation) => "已采用公共临期义务提示。".to_string(),
            None => "已采用公共世界细节提示。".to_string(),
        },
        WorldInferenceReasonCode::UnsupportedClock => match clock_status {
            "missing" => "未从当前分支变量或状态中提取到结构化故事日期。".to_string(),
            "vague_only" => {
                "当前仅检测到模糊时间标签，无法可靠推导星期或日程重合。".to_string()
            }
            _ => "当前故事日期缺少可靠星期信息或历法不支持，无法匹配按星期重复的日程。"
                .to_string(),
        },
        WorldInferenceReasonCode::NotVisible => {
            if eligible_count == 0 {
                if filtered_private_count > 0 {
                    format!(
                        "全部候选事实均属于私密/未公开范围，已按知情边界过滤（共 {filtered_private_count} 条）。"
                    )
                } else {
                    "全部候选事实均属于私密/未公开范围，已按知情边界过滤。".to_string()
                }
            } else {
                format!(
                    "已按知情边界过滤 {filtered_private_count} 条私密事实，剩余公开事实不足两条独立前提。"
                )
            }
        }
        WorldInferenceReasonCode::NoData => match clock_status {
            "missing" if inspected_records == 0 && curated_rules_checked == 0 => {
                "未从当前分支变量或状态中提取到结构化故事日期，且当前无可参与推演的公共事实。"
                    .to_string()
            }
            "missing" => "未从当前分支变量或状态中提取到结构化故事日期。".to_string(),
            "vague_only" => {
                "当前仅检测到模糊时间标签，无法可靠推导星期或日程重合。".to_string()
            }
            _ if inspected_records > 0 => format!(
                "已提取 {inspected_records} 条事实，但当日无两条独立且满足条件的公共前提相交。"
            ),
            _ => "当前分支未提取到可参与推演的公共事实或已批准导演规则。".to_string(),
        },
        WorldInferenceReasonCode::NotRelevant => {
            if curated_rules_checked > 0 {
                format!(
                    "已提取 {inspected_records} 条事实并检查 {curated_rules_checked} 条导演规则，但当日无满足条件的公共前提相交或场景触发命中。"
                )
            } else {
                format!(
                    "已提取 {inspected_records} 条事实，但当日无两条独立且满足条件的公共前提相交。"
                )
            }
        }
        WorldInferenceReasonCode::Duplicate => {
            "该公共提示近期已投递，本轮去重跳过。".to_string()
        }
        WorldInferenceReasonCode::OverBudget => {
            "预算不足或候选提示超出上限，已整条跳过。".to_string()
        }
        WorldInferenceReasonCode::UnsafePosition => {
            "历史过短或缺少安全插入位置，已整条跳过。".to_string()
        }
        WorldInferenceReasonCode::Resolved => {
            "相关公开约定或事项已完结，本轮无需再生成提醒。".to_string()
        }
        WorldInferenceReasonCode::Conflict => {
            "检测到与当前场景或已确认事实冲突的失效条件，已跳过该规则。".to_string()
        }
    }
}

fn places_compatible(record_place: Option<&str>, scene_place: Option<&str>) -> bool {
    let Some(rp) = record_place.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    let Some(sp) = scene_place.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    let rp_l = rp.to_ascii_lowercase();
    let sp_l = sp.to_ascii_lowercase();
    rp_l == sp_l || rp_l.contains(&sp_l) || sp_l.contains(&rp_l)
}

fn record_visible_to_audience(
    record: &WorldPremiseRecord,
    audience_actor_keys: &[String],
) -> bool {
    match record.audience {
        WorldAudienceScope::Public => true,
        WorldAudienceScope::Restricted => {
            // Even when `restricted_perspective == false`, private/restricted records NEVER
            // enter public shared projection unless EVERY actor in the non-empty shared
            // audience is explicitly disclosed.
            if audience_actor_keys.is_empty() || record.disclosed_to.is_empty() {
                return false;
            }
            let disclosed: HashSet<String> = record
                .disclosed_to
                .iter()
                .map(|a| norm_key(a))
                .filter(|a| !a.is_empty())
                .collect();
            audience_actor_keys
                .iter()
                .map(|a| norm_key(a))
                .filter(|a| !a.is_empty())
                .all(|actor| disclosed.contains(&actor))
        }
    }
}

fn month_day_in_range(
    clock_month: u8,
    clock_day: u8,
    start_month: u8,
    start_day: u8,
    end_month: u8,
    end_day: u8,
    allow_year_wrap: bool,
) -> bool {
    let cur = (clock_month, clock_day);
    let start = (start_month, start_day);
    let end = (end_month, end_day);
    if start <= end {
        cur >= start && cur <= end
    } else if allow_year_wrap {
        cur >= start || cur <= end
    } else {
        false
    }
}

fn calendar_record_matches_clock(
    record: &WorldPremiseRecord,
    clock: &StructuredStoryClock,
) -> (bool, bool) {
    // Returns `(matched, unsupported_clock)`.
    if !clock.has_structured_date() {
        return (false, true);
    }
    match record.kind {
        WorldPremiseKind::AnnualDate => {
            let matched = match (record.month, record.day, clock.month, clock.day) {
                (Some(sm), Some(sd), Some(cm), Some(cd)) => {
                    if let Some(ed) = record.end_day {
                        let em = record.end_month.unwrap_or(sm);
                        month_day_in_range(cm, cd, sm, sd, em, ed, true)
                    } else {
                        cm == sm && cd == sd
                    }
                }
                _ => false,
            };
            (matched, false)
        }
        WorldPremiseKind::MonthlyDay => {
            let matched = match (record.day, clock.day) {
                (Some(sd), Some(cd)) => {
                    if let Some(ed) = record.end_day {
                        sd <= ed && cd >= sd && cd <= ed
                    } else {
                        cd == sd
                    }
                }
                _ => false,
            };
            (matched, false)
        }
        WorldPremiseKind::WeeklyWeekday => {
            if record.weekday.is_some() && clock.weekday.is_none() {
                return (false, true);
            }
            let matched = record.weekday.is_some() && record.weekday == clock.weekday;
            (matched, false)
        }
        WorldPremiseKind::SpecificDate => {
            if record.weekday.is_some() && clock.weekday.is_none() {
                return (false, true);
            }
            let has_any = record.month.is_some() || record.day.is_some() || record.weekday.is_some();
            if !has_any {
                return (false, false);
            }
            if let Some(req_year) = record.year {
                if clock.year != Some(req_year) {
                    return (false, false);
                }
            }
            let date_ok = match (record.month, record.day, record.end_day) {
                (Some(sm), Some(sd), Some(ed)) => match (clock.month, clock.day) {
                    (Some(cm), Some(cd)) => {
                        let em = record.end_month.unwrap_or(sm);
                        month_day_in_range(cm, cd, sm, sd, em, ed, false)
                    }
                    _ => false,
                },
                (None, Some(sd), Some(ed)) => match clock.day {
                    Some(cd) => sd <= ed && cd >= sd && cd <= ed,
                    None => false,
                },
                _ => {
                    (record.month.is_none() || record.month == clock.month)
                        && (record.day.is_none() || record.day == clock.day)
                }
            };
            let weekday_ok = record.weekday.is_none() || record.weekday == clock.weekday;
            (date_ok && weekday_ok, false)
        }
        _ => (false, false),
    }
}

fn commitment_matches_clock(record: &WorldPremiseRecord, clock: &StructuredStoryClock) -> bool {
    let has_date = record.month.is_some() || record.day.is_some() || record.weekday.is_some();
    if !has_date {
        return false;
    }
    if let Some(req_year) = record.year {
        if clock.year != Some(req_year) {
            return false;
        }
    }
    let date_ok = match (record.month, record.day, record.end_day) {
        (Some(sm), Some(sd), Some(ed)) => match (clock.month, clock.day) {
            (Some(cm), Some(cd)) => {
                let em = record.end_month.unwrap_or(sm);
                month_day_in_range(cm, cd, sm, sd, em, ed, false)
            }
            _ => false,
        },
        (None, Some(sd), Some(ed)) => match clock.day {
            Some(cd) => sd <= ed && cd >= sd && cd <= ed,
            None => false,
        },
        _ => {
            (record.month.is_none() || record.month == clock.month)
                && (record.day.is_none() || record.day == clock.day)
        }
    };
    date_ok && (record.weekday.is_none() || record.weekday == clock.weekday)
}

fn records_share_context(a: &WorldPremiseRecord, b: &WorldPremiseRecord) -> bool {
    let a_entities: HashSet<String> = a
        .entity_ids
        .iter()
        .map(|e| norm_key(e))
        .filter(|e| !e.is_empty())
        .collect();
    let b_entities: HashSet<String> = b
        .entity_ids
        .iter()
        .map(|e| norm_key(e))
        .filter(|e| !e.is_empty())
        .collect();

    if !a_entities.is_empty() && !b_entities.is_empty() {
        return a_entities.iter().any(|e| b_entities.contains(e));
    }
    if let (Some(ap), Some(bp)) = (
        a.place.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        b.place.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    ) {
        if places_compatible(Some(ap), Some(bp)) {
            return true;
        }
    }
    if !a_entities.is_empty() {
        let b_text_l = b.text.to_ascii_lowercase();
        if a_entities.iter().any(|e| b_text_l.contains(e)) {
            return true;
        }
    }
    if !b_entities.is_empty() {
        let a_text_l = a.text.to_ascii_lowercase();
        if b_entities.iter().any(|e| a_text_l.contains(e)) {
            return true;
        }
    }
    false
}

fn build_dedup_key(
    kind: WorldInferenceKind,
    sorted_premises: &[String],
    occurrence: &str,
    scope_tag: &str,
    branch_origin: &str,
    rule_id: &str,
) -> String {
    let premises_joined = sorted_premises.join("+");
    let branch_norm = branch_origin.trim();
    if rule_id.is_empty() {
        format!(
            "v{WORLD_INFERENCE_RULE_VERSION}|{}|{premises_joined}|{occurrence}|{scope_tag}|{branch_norm}",
            kind.as_tag()
        )
    } else {
        format!(
            "v{WORLD_INFERENCE_RULE_VERSION}|{}|{rule_id}|{premises_joined}|{occurrence}|{scope_tag}|{branch_norm}",
            kind.as_tag()
        )
    }
}

struct ProvisionalEntry {
    priority_rank: u8,
    premises: Vec<String>,
    rule_id: String,
    candidate: WorldInferenceCandidate,
}

fn scope_tag_for(audience: WorldAudienceScope, place: Option<&str>) -> String {
    let aud = match audience {
        WorldAudienceScope::Public => "public",
        WorldAudienceScope::Restricted => "restricted",
    };
    match place.map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) => format!("{aud}:{}", p.to_ascii_lowercase()),
        None => aud.to_string(),
    }
}

/// Identifies `ResourceShortage` records emitted directly from the deterministic Phase 5B
/// resource ledger (distinct from third-party/un-delivered rumor or supplier stock shortages
/// that remain strictly delivery-gated by `DeliveredNews` / `DisclosedOutcome`).
fn is_authoritative_ledger_shortage(rec: &WorldPremiseRecord) -> bool {
    if rec.kind != WorldPremiseKind::ResourceShortage {
        return false;
    }
    let src = rec.source_id.trim().to_ascii_lowercase();
    let id = rec.id.trim().to_ascii_lowercase();
    let subj = rec
        .subject_id
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    src.starts_with("ledger:")
        || src.starts_with("ledger_")
        || src.starts_with("resource_ledger")
        || src.contains("resource_ledger")
        || id.starts_with("ledger:")
        || id.starts_with("ledger_")
        || id.starts_with("resource_ledger")
        || subj.starts_with("ledger:")
        || subj.starts_with("resource_ledger")
}

/// Pure, bounded world-inference evaluation.
///
/// Guarantees:
/// - `extra_model_requests == 0` always.
/// - `inspected_records <= 24`, `checked_pairs <= 32`, `retained_candidates <= 3`, emitted `<= 1`.
/// - Deterministic tie-breaking independent of input slice ordering (within the 24-record / 8-rule caps).
/// - Oversized cues (`> 120` Unicode scalar chars or `> strict_token_budget.min(160)`) are omitted whole.
pub fn evaluate_world_inference(input: &WorldInferenceInput) -> WorldInferenceOutput {
    evaluate_world_inference_with_char_cap(input, None)
}

/// Tier-aware variant of [`evaluate_world_inference`] allowing callers to supply an explicit
/// Unicode char ceiling (`max_cue_chars`) paired with `input.strict_token_budget` (e.g., 512 tok /
/// 768 ch for `Standard` or 1,024 tok / 1,536 ch for `Deep`), while preserving the default 120-char /
/// 160-token ceiling when `max_cue_chars` is `None`.
pub fn evaluate_world_inference_with_char_cap(
    input: &WorldInferenceInput,
    max_cue_chars: Option<usize>,
) -> WorldInferenceOutput {
    let started = Instant::now();

    if !input.enabled {
        return WorldInferenceOutput {
            candidate: None,
            diagnostic: WorldInferenceDiagnostic {
                enabled: false,
                adopted: false,
                reason_code: WorldInferenceReasonCode::Disabled,
                reason_detail: Some(world_inference_default_reason_detail(
                    WorldInferenceReasonCode::Disabled,
                )),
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
                elapsed_micros: started.elapsed().as_micros() as u64,
                extra_model_requests: 0,
            },
        };
    }

    let clock_status = classify_clock_status(input.clock.as_ref());

    if input.records.is_empty() && input.curated_rules.is_empty() {
        let reason_detail = build_reason_detail(
            WorldInferenceReasonCode::NoData,
            None,
            &clock_status,
            0,
            0,
            0,
            0,
        );
        return WorldInferenceOutput {
            candidate: None,
            diagnostic: WorldInferenceDiagnostic {
                enabled: true,
                adopted: false,
                reason_code: WorldInferenceReasonCode::NoData,
                reason_detail: Some(reason_detail),
                clock_status: Some(clock_status),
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
                elapsed_micros: started.elapsed().as_micros() as u64,
                extra_model_requests: 0,
            },
        };
    }

    // 1. Bounded source inspection (`<= 24` records) + deterministic ordering within bounded slice.
    let mut bounded_records: Vec<&WorldPremiseRecord> = input
        .records
        .iter()
        .take(WORLD_INFERENCE_MAX_RECORDS)
        .collect();
    let inspected_records = bounded_records.len();
    let extracted_lore_facts = bounded_records
        .iter()
        .filter(|rec| is_lore_fact_record(rec))
        .count();
    bounded_records.sort_by(|a, b| a.id.cmp(&b.id).then_with(|| a.source_id.cmp(&b.source_id)));

    let active_sources: Option<HashSet<String>> = if input.active_source_ids.is_empty() {
        None
    } else {
        Some(
            input
                .active_source_ids
                .iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
        )
    };

    // Track resolved commitments so closed debt branches suppress dependent shortage-delivery cues.
    let mut resolved_commitments: Vec<&WorldPremiseRecord> = Vec::new();
    let mut saw_resolved = false;
    let mut saw_not_visible = false;
    let mut filtered_private_count = 0usize;
    let mut saw_unsupported_clock = false;
    let mut saw_conflict = false;
    let mut saw_not_relevant = false;

    // 2. Pre-pairing visibility, activation, and resolution filter.
    let mut eligible: Vec<&WorldPremiseRecord> = Vec::with_capacity(bounded_records.len());
    for rec in &bounded_records {
        if rec.id.trim().is_empty() || rec.source_id.trim().is_empty() || rec.text.trim().is_empty() {
            continue;
        }
        if let Some(ref active) = active_sources {
            if !source_is_active(active, &rec.source_id) {
                continue;
            }
        }
        if rec.resolved {
            saw_resolved = true;
            if rec.kind == WorldPremiseKind::PublicCommitment {
                resolved_commitments.push(rec);
            }
            continue;
        }
        if !record_visible_to_audience(rec, &input.audience_actor_keys) {
            saw_not_visible = true;
            filtered_private_count += 1;
            continue;
        }
        if !places_compatible(rec.place.as_deref(), input.scene_place.as_deref()) {
            saw_not_relevant = true;
            continue;
        }
        eligible.push(rec);
    }

    let occurrence = input
        .clock
        .as_ref()
        .map(StructuredStoryClock::occurrence_key)
        .unwrap_or_else(|| "none".to_string());
    let expires = input
        .clock
        .as_ref()
        .filter(|c| c.has_structured_date())
        .map(|c| format!("after:{}", c.occurrence_key()));

    let mut checked_pairs = 0usize;
    let mut curated_rules_checked = 0usize;
    let mut provisional: Vec<ProvisionalEntry> = Vec::new();

    // 3. W2b Approved Curated Rules — dedicated quota (`<= 8` per card), evaluated
    //    independently of auto-pairing (`WORLD_INFERENCE_MAX_PAIRS = 32`) with top priority
    //    so director-approved rules are never starved or crowded out by `>= 9` auto-records.
    let mut bounded_rules: Vec<&WorldCuratedRule> = input
        .curated_rules
        .iter()
        .take(WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD)
        .collect();
    bounded_rules.sort_by(|a, b| {
        a.id.cmp(&b.id)
            .then_with(|| a.premise_a.id.cmp(&b.premise_a.id))
            .then_with(|| a.premise_b.id.cmp(&b.premise_b.id))
    });

    let scene_text_lower = input.scene_text.to_ascii_lowercase();
    let scene_place_lower = input
        .scene_place
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    let committed_record_texts_lower: Vec<String> = bounded_records
        .iter()
        .map(|r| r.text.to_ascii_lowercase())
        .collect();
    let eligible_texts_lower: Vec<String> = eligible
        .iter()
        .map(|r| r.text.to_ascii_lowercase())
        .collect();

    let extinguished_rules: HashSet<String> = input
        .extinguished_rule_ids
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();

    for rule in bounded_rules {
        if curated_rules_checked >= WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD {
            break;
        }
        if !rule.enabled || !rule.approved_by_director {
            continue;
        }
        let rule_id_lower = rule.id.trim().to_ascii_lowercase();
        let rule_id_bare = rule_id_lower.strip_prefix("law:").unwrap_or(&rule_id_lower);
        if !extinguished_rules.is_empty()
            && (extinguished_rules.contains(&rule_id_lower)
                || extinguished_rules.contains(rule_id_bare))
        {
            saw_resolved = true;
            continue;
        }
        if rule.scope.audience != WorldAudienceScope::Public {
            saw_not_visible = true;
            filtered_private_count += 1;
            continue;
        }
        if !input.active_card_revision.trim().is_empty()
            && !rule.card_revision.trim().is_empty()
            && rule.card_revision.trim() != input.active_card_revision.trim()
        {
            continue;
        }
        let pa_id = rule.premise_a.id.trim();
        let pb_id = rule.premise_b.id.trim();
        let pa_src = rule.premise_a.source_id.trim();
        let pb_src = rule.premise_b.source_id.trim();
        let consequence = rule.weakest_consequence.trim();
        if pa_id.is_empty()
            || pb_id.is_empty()
            || pa_src.is_empty()
            || pb_src.is_empty()
            || pa_id == pb_id
            || canonical_source_id(pa_src) == canonical_source_id(pb_src)
            || consequence.is_empty()
        {
            continue;
        }

        curated_rules_checked += 1;

        // Counterfactual premise-source activation check: BOTH sources must be active!
        if let Some(ref active) = active_sources {
            if !source_is_active(active, pa_src) || !source_is_active(active, pb_src) {
                saw_not_relevant = true;
                continue;
            }
        }

        // Invalidating evidence check against scene text & committed facts.
        let invalidated = rule.invalidating_evidence.iter().any(|ev| {
            let pat = ev.trim().to_ascii_lowercase();
            if pat.is_empty() {
                return false;
            }
            scene_text_lower.contains(&pat)
                || committed_record_texts_lower.iter().any(|t| t.contains(&pat))
        });
        if invalidated {
            saw_conflict = true;
            continue;
        }

        // Scope place compatibility check.
        if !places_compatible(rule.scope.place.as_deref(), input.scene_place.as_deref()) {
            saw_not_relevant = true;
            continue;
        }

        // Trigger relevance check (quiet scenes stay quiet when no trigger matches).
        let trigger_matched = !rule.triggers.is_empty()
            && rule.triggers.iter().any(|trig| {
                let t = trig.trim().to_ascii_lowercase();
                if t.is_empty() {
                    return false;
                }
                scene_text_lower.contains(&t)
                    || (!scene_place_lower.is_empty() && scene_place_lower.contains(&t))
                    || eligible_texts_lower.iter().any(|txt| txt.contains(&t))
            });
        if !trigger_matched {
            saw_not_relevant = true;
            continue;
        }

        let mut premises = vec![pa_id.to_string(), pb_id.to_string()];
        premises.sort();
        let scope_tag = scope_tag_for(rule.scope.audience, rule.scope.place.as_deref());
        let dedup_key = build_dedup_key(
            WorldInferenceKind::CuratedRule,
            &premises,
            &occurrence,
            &scope_tag,
            &input.branch_origin,
            rule.id.trim(),
        );
        provisional.push(ProvisionalEntry {
            priority_rank: 0,
            premises: premises.clone(),
            rule_id: rule.id.trim().to_string(),
            candidate: WorldInferenceCandidate {
                dedup_key,
                at_node: input.node_id.clone(),
                source_revision: input.source_revision.clone(),
                premises,
                kind: WorldInferenceKind::CuratedRule,
                expires: expires.clone(),
                cue: consequence.to_string(),
                priority_rank: 0,
            },
        });
    }

    // Pre-collect active commitments for closed-obligation suppression checks.
    let active_commitments: Vec<&WorldPremiseRecord> = eligible
        .iter()
        .copied()
        .filter(|r| r.kind == WorldPremiseKind::PublicCommitment)
        .collect();

    // 4. Auto-pair eligible records (strictly capped at `<= 32` checked pairs; distinct-premise guard).
    let mut paired_ledger_shortage_ids: HashSet<&str> = HashSet::new();
    'pair_loop: for i in 0..eligible.len() {
        for j in (i + 1)..eligible.len() {
            if checked_pairs >= WORLD_INFERENCE_MAX_PAIRS {
                break 'pair_loop;
            }
            let a = eligible[i];
            let b = eligible[j];

            // Strict anti-self-pairing + duplicate-claim guard (allows distinct sub-claims
            // from different lines of one multi-line lorebook entry, while rejecting cross-kind
            // and cross-entry duplicate/paraphrased calendar events matching the same clock date).
            if !are_distinct_premises_for_clock(a, b, input.clock.as_ref()) {
                continue;
            }
            checked_pairs += 1;

            // A. Calendar coincidence (`AnnualDate`, `MonthlyDay`, `WeeklyWeekday`, `SpecificDate`).
            if a.kind.is_calendar() && b.kind.is_calendar() {
                if let Some(ref clk) = input.clock {
                    let (a_match, a_unsup) = calendar_record_matches_clock(a, clk);
                    let (b_match, b_unsup) = calendar_record_matches_clock(b, clk);
                    if a_unsup || b_unsup {
                        saw_unsupported_clock = true;
                    }
                    if a_match && b_match {
                        if calendar_subjects_equivalent(a, b) {
                            continue;
                        }
                        let mut premises = vec![a.id.trim().to_string(), b.id.trim().to_string()];
                        premises.sort();
                        // Deterministic ordering in cue (a is already sorted before b by id).
                        let cue = format!(
                            "同日交汇：{}与{}落在同一天（时段未确认重叠）。",
                            a.text.trim(),
                            b.text.trim()
                        );
                        let scope_tag = scope_tag_for(
                            WorldAudienceScope::Public,
                            input.scene_place.as_deref(),
                        );
                        let dedup_key = build_dedup_key(
                            WorldInferenceKind::Coincidence,
                            &premises,
                            &occurrence,
                            &scope_tag,
                            &input.branch_origin,
                            "",
                        );
                        provisional.push(ProvisionalEntry {
                            priority_rank: 3,
                            premises: premises.clone(),
                            rule_id: String::new(),
                            candidate: WorldInferenceCandidate {
                                dedup_key,
                                at_node: input.node_id.clone(),
                                source_revision: input.source_revision.clone(),
                                premises,
                                kind: WorldInferenceKind::Coincidence,
                                expires: expires.clone(),
                                cue,
                                priority_rank: 3,
                            },
                        });
                    } else {
                        saw_not_relevant = true;
                    }
                } else {
                    saw_unsupported_clock = true;
                }
                continue;
            }

            // B. Delivery-gated Dependency (`DeliveredNews` / `DisclosedOutcome` + `PublicCommitment` / `ResourceShortage`).
            let is_delivery = |k: WorldPremiseKind| {
                matches!(k, WorldPremiseKind::DeliveredNews | WorldPremiseKind::DisclosedOutcome)
            };
            let is_dep_base = |k: WorldPremiseKind| {
                matches!(k, WorldPremiseKind::PublicCommitment | WorldPremiseKind::ResourceShortage)
            };

            let dep_ordered = if is_dep_base(a.kind) && is_delivery(b.kind) {
                Some((a, b))
            } else if is_delivery(a.kind) && is_dep_base(b.kind) {
                Some((b, a))
            } else {
                None
            };

            if let Some((base_rec, deliv_rec)) = dep_ordered {
                if !records_share_context(base_rec, deliv_rec) {
                    saw_not_relevant = true;
                    continue;
                }

                // Closed-obligation guard: if pairing a `ResourceShortage` with `DeliveredNews`,
                // suppress when `deliv_rec` targets an entity whose `PublicCommitment` is resolved
                // and no active `PublicCommitment` shares context with `deliv_rec`.
                if base_rec.kind == WorldPremiseKind::ResourceShortage
                    && !resolved_commitments.is_empty()
                {
                    let touches_resolved_commitment = resolved_commitments
                        .iter()
                        .any(|rc| records_share_context(rc, deliv_rec));
                    let touches_active_commitment = active_commitments
                        .iter()
                        .any(|ac| records_share_context(ac, deliv_rec));
                    if touches_resolved_commitment && !touches_active_commitment {
                        saw_resolved = true;
                        continue;
                    }
                }

                let mut premises = vec![base_rec.id.clone(), deliv_rec.id.clone()];
                premises.sort();
                let dep_priority = if base_rec.kind == WorldPremiseKind::PublicCommitment {
                    1
                } else {
                    2
                };
                let cue = format!(
                    "局势联动：{}，且{}（尚未形成履约或处置定论）。",
                    deliv_rec.text.trim(),
                    base_rec.text.trim()
                );
                let scope_tag = scope_tag_for(
                    WorldAudienceScope::Public,
                    input.scene_place.as_deref(),
                );
                let dedup_key = build_dedup_key(
                    WorldInferenceKind::Dependency,
                    &premises,
                    &occurrence,
                    &scope_tag,
                    &input.branch_origin,
                    "",
                );
                provisional.push(ProvisionalEntry {
                    priority_rank: dep_priority,
                    premises: premises.clone(),
                    rule_id: String::new(),
                    candidate: WorldInferenceCandidate {
                        dedup_key,
                        at_node: input.node_id.clone(),
                        source_revision: input.source_revision.clone(),
                        premises,
                        kind: WorldInferenceKind::Dependency,
                        expires: expires.clone(),
                        cue,
                        priority_rank: dep_priority,
                    },
                });
                continue;
            }

            // C. Imminent Obligation (`PublicCommitment` + matching calendar record on current clock).
            let oblig_ordered = if a.kind == WorldPremiseKind::PublicCommitment && b.kind.is_calendar() {
                Some((a, b))
            } else if b.kind == WorldPremiseKind::PublicCommitment && a.kind.is_calendar() {
                Some((b, a))
            } else {
                None
            };

            if let Some((comm_rec, cal_rec)) = oblig_ordered {
                if let Some(ref clk) = input.clock {
                    let (cal_match, cal_unsup) = calendar_record_matches_clock(cal_rec, clk);
                    if cal_unsup {
                        saw_unsupported_clock = true;
                    }
                    let comm_due = commitment_matches_clock(comm_rec, clk);
                    if cal_match && comm_due {
                        let mut premises = vec![comm_rec.id.clone(), cal_rec.id.clone()];
                        premises.sort();
                        let cue = format!(
                            "临期交汇：{}恰逢{}（具体处置仍待推进）。",
                            comm_rec.text.trim(),
                            cal_rec.text.trim()
                        );
                        let scope_tag = scope_tag_for(
                            WorldAudienceScope::Public,
                            input.scene_place.as_deref(),
                        );
                        let dedup_key = build_dedup_key(
                            WorldInferenceKind::Obligation,
                            &premises,
                            &occurrence,
                            &scope_tag,
                            &input.branch_origin,
                            "",
                        );
                        provisional.push(ProvisionalEntry {
                            priority_rank: 2,
                            premises: premises.clone(),
                            rule_id: String::new(),
                            candidate: WorldInferenceCandidate {
                                dedup_key,
                                at_node: input.node_id.clone(),
                                source_revision: input.source_revision.clone(),
                                premises,
                                kind: WorldInferenceKind::Obligation,
                                expires: expires.clone(),
                                cue,
                                priority_rank: 2,
                            },
                        });
                    } else {
                        saw_not_relevant = true;
                    }
                } else {
                    saw_unsupported_clock = true;
                }
                continue;
            }

            // D. Deterministic Ledger `ResourceShortage` + open `PublicCommitment` sharing context.
            let ledger_shortage_comm = if is_authoritative_ledger_shortage(a)
                && b.kind == WorldPremiseKind::PublicCommitment
            {
                Some((a, b))
            } else if is_authoritative_ledger_shortage(b)
                && a.kind == WorldPremiseKind::PublicCommitment
            {
                Some((b, a))
            } else {
                None
            };

            if let Some((shortage_rec, comm_rec)) = ledger_shortage_comm {
                if records_share_context(shortage_rec, comm_rec) {
                    paired_ledger_shortage_ids.insert(shortage_rec.id.as_str());
                    let mut premises = vec![shortage_rec.id.clone(), comm_rec.id.clone()];
                    premises.sort();
                    let cue = format!(
                        "资源承压：{}；相关契约：{}。",
                        shortage_rec.text.trim(),
                        comm_rec.text.trim()
                    );
                    let scope_tag = scope_tag_for(
                        WorldAudienceScope::Public,
                        input.scene_place.as_deref(),
                    );
                    let dedup_key = build_dedup_key(
                        WorldInferenceKind::Obligation,
                        &premises,
                        &occurrence,
                        &scope_tag,
                        &input.branch_origin,
                        "",
                    );
                    provisional.push(ProvisionalEntry {
                        priority_rank: 2,
                        premises: premises.clone(),
                        rule_id: String::new(),
                        candidate: WorldInferenceCandidate {
                            dedup_key,
                            at_node: input.node_id.clone(),
                            source_revision: input.source_revision.clone(),
                            premises,
                            kind: WorldInferenceKind::Obligation,
                            expires: expires.clone(),
                            cue,
                            priority_rank: 2,
                        },
                    });
                } else {
                    saw_not_relevant = true;
                }
            }
        }
    }

    // 4E. Standalone high-priority deterministic ledger `ResourceShortage` cues
    //     (for depleted ledger accounts not already paired with an open commitment or delivery).
    for rec in &eligible {
        if !is_authoritative_ledger_shortage(rec)
            || paired_ledger_shortage_ids.contains(rec.id.as_str())
        {
            continue;
        }
        let premises = vec![rec.id.trim().to_string()];
        let cue = format!("资源紧缺：{}。", rec.text.trim());
        let scope_tag = scope_tag_for(WorldAudienceScope::Public, input.scene_place.as_deref());
        let dedup_key = build_dedup_key(
            WorldInferenceKind::Dependency,
            &premises,
            &occurrence,
            &scope_tag,
            &input.branch_origin,
            "ledger_shortage",
        );
        provisional.push(ProvisionalEntry {
            priority_rank: 2,
            premises: premises.clone(),
            rule_id: "ledger_shortage".to_string(),
            candidate: WorldInferenceCandidate {
                dedup_key,
                at_node: input.node_id.clone(),
                source_revision: input.source_revision.clone(),
                premises,
                kind: WorldInferenceKind::Dependency,
                expires: expires.clone(),
                cue,
                priority_rank: 2,
            },
        });
    }

    // 5. Priority sort & deterministic tie-breaking across BOTH curated rules and auto-pairs,
    //    then retain at most `WORLD_INFERENCE_MAX_PROVISIONAL` (3) highest-priority candidates.
    provisional.sort_by(|a, b| {
        a.priority_rank
            .cmp(&b.priority_rank)
            .then_with(|| a.premises.cmp(&b.premises))
            .then_with(|| a.rule_id.cmp(&b.rule_id))
            .then_with(|| a.candidate.dedup_key.cmp(&b.candidate.dedup_key))
    });
    let mut seen_dedup = HashSet::new();
    provisional.retain(|entry| seen_dedup.insert(entry.candidate.dedup_key.clone()));
    provisional.truncate(WORLD_INFERENCE_MAX_PROVISIONAL);
    let retained_candidates = provisional.len();

    // 6. Dedup suppression, already-stated check, and hard char/token budget check (emit <= 1).
    let mut saw_duplicate = false;
    let mut saw_over_budget = false;

    for entry in provisional {
        let cand = entry.candidate;

        if input
            .recent_suppression_keys
            .iter()
            .any(|k| k.trim() == cand.dedup_key)
        {
            saw_duplicate = true;
            continue;
        }
        if !input.scene_text.trim().is_empty() && input.scene_text.contains(cand.cue.trim()) {
            saw_duplicate = true;
            continue;
        }

        // Hard Unicode scalar value budget — NEVER truncate conditions/negations; omit whole item!
        let effective_max_chars = max_cue_chars
            .filter(|&c| c > 0)
            .unwrap_or(WORLD_INFERENCE_MAX_CUE_CHARS);
        let cue_chars = cand.cue.chars().count();
        if cue_chars == 0 || cue_chars > effective_max_chars {
            saw_over_budget = true;
            continue;
        }

        let cue_estimated_tokens = estimate_world_cue_tokens(&cand.cue);
        if let Some(strict_cap) = input.strict_token_budget {
            let cap = if max_cue_chars.is_some() {
                strict_cap
            } else {
                strict_cap.min(WORLD_INFERENCE_MAX_CUE_TOKENS)
            };
            if cue_estimated_tokens > cap {
                saw_over_budget = true;
                continue;
            }
        }

        let reason_detail = build_reason_detail(
            WorldInferenceReasonCode::Adopted,
            Some(cand.kind),
            &clock_status,
            inspected_records,
            eligible.len(),
            curated_rules_checked,
            filtered_private_count,
        );
        let diagnostic = WorldInferenceDiagnostic {
            enabled: true,
            adopted: true,
            reason_code: WorldInferenceReasonCode::Adopted,
            reason_detail: Some(reason_detail),
            clock_status: Some(clock_status),
            kind: Some(cand.kind),
            premises: cand.premises.clone(),
            depth: Some(cand.premises.len() as u32),
            cue_chars: Some(cue_chars),
            cue_estimated_tokens: Some(cue_estimated_tokens),
            cue_preview: Some(cand.cue.clone()),
            inspected_records,
            checked_pairs,
            curated_rules_checked,
            extracted_lore_facts,
            filtered_private_count,
            retained_candidates,
            elapsed_micros: started.elapsed().as_micros() as u64,
            extra_model_requests: 0,
        };
        return WorldInferenceOutput {
            candidate: Some(cand),
            diagnostic,
        };
    }

    let resolved_blocked_delivery = !resolved_commitments.is_empty()
        && resolved_commitments.iter().any(|rc| {
            eligible.iter().any(|e| {
                matches!(
                    e.kind,
                    WorldPremiseKind::DeliveredNews | WorldPremiseKind::DisclosedOutcome
                ) && records_share_context(rc, e)
            })
        });

    let reason_code = if saw_over_budget {
        WorldInferenceReasonCode::OverBudget
    } else if saw_duplicate {
        WorldInferenceReasonCode::Duplicate
    } else if saw_conflict {
        WorldInferenceReasonCode::Conflict
    } else if saw_resolved && (eligible.is_empty() || !saw_not_relevant || resolved_blocked_delivery) {
        WorldInferenceReasonCode::Resolved
    } else if saw_not_visible && eligible.is_empty() {
        WorldInferenceReasonCode::NotVisible
    } else if saw_unsupported_clock {
        WorldInferenceReasonCode::UnsupportedClock
    } else if saw_not_relevant || checked_pairs > 0 || curated_rules_checked > 0 {
        WorldInferenceReasonCode::NotRelevant
    } else if saw_not_visible {
        WorldInferenceReasonCode::NotVisible
    } else {
        WorldInferenceReasonCode::NoData
    };

    let reason_detail = build_reason_detail(
        reason_code,
        None,
        &clock_status,
        inspected_records,
        eligible.len(),
        curated_rules_checked,
        filtered_private_count,
    );

    WorldInferenceOutput {
        candidate: None,
        diagnostic: WorldInferenceDiagnostic {
            enabled: true,
            adopted: false,
            reason_code,
            reason_detail: Some(reason_detail),
            clock_status: Some(clock_status),
            kind: None,
            premises: Vec::new(),
            depth: None,
            cue_chars: None,
            cue_estimated_tokens: None,
            cue_preview: None,
            inspected_records,
            checked_pairs,
            curated_rules_checked,
            extracted_lore_facts,
            filtered_private_count,
            retained_candidates,
            elapsed_micros: started.elapsed().as_micros() as u64,
            extra_model_requests: 0,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // -----------------------------------------------------------------------
    // 1. Calendar Math & Structured Story Clock Tests
    // -----------------------------------------------------------------------

    #[test]
    fn gregorian_weekday_proves_fixture_utc_anchors_and_rejects_invalid_dates() {
        // Verified anchors from THEATER_WORLD_SYSTEM_PLAN.md:
        // 1602-08-01 = Thursday (4), 1602-09-15 = Sunday (0).
        assert_eq!(gregorian_weekday(1602, 8, 1), Some(4));
        assert_eq!(gregorian_weekday(1602, 9, 15), Some(0));
        // Modern anchor: 1970-01-01 = Thursday (4), 2024-02-29 = Thursday (4), 2026-12-27 = Sunday (0).
        assert_eq!(gregorian_weekday(1970, 1, 1), Some(4));
        assert_eq!(gregorian_weekday(2024, 2, 29), Some(4));
        assert_eq!(gregorian_weekday(2026, 12, 27), Some(0));
        // Invalid calendar dates return None.
        assert_eq!(gregorian_weekday(1602, 2, 29), None);
        assert_eq!(gregorian_weekday(2025, 13, 1), None);
        assert_eq!(gregorian_weekday(2025, 4, 31), None);
    }

    #[test]
    fn extract_structured_story_clock_supports_chinese_containers_leaf_keys_and_vague_safety() {
        // 1. `世界状态` + `当前时间` ISO date + HH:MM -> verified weekday computed.
        let stat1 = json!({
            "世界状态": {
                "当前时间": "1602-09-15 08:30",
                "历法": "fixture-utc"
            }
        });
        let c1 = extract_structured_story_clock(Some(&stat1), None).expect("clock1");
        assert_eq!(c1.calendar, WorldCalendarKind::FixtureUtc);
        assert_eq!(c1.year, Some(1602));
        assert_eq!(c1.month, Some(9));
        assert_eq!(c1.day, Some(15));
        assert_eq!(c1.weekday, Some(0)); // Sunday!
        assert_eq!(c1.hour, Some(8));
        assert_eq!(c1.minute, Some(30));

        // 2. `世界栏` split `年`/`月`/`日` -> 1602-08-01 Thursday!
        let stat2 = json!({
            "世界栏": {
                "年": 1602,
                "月": 8,
                "日": 1
            }
        });
        let c2 = extract_structured_story_clock(Some(&stat2), None).expect("clock2");
        assert_eq!(c2.calendar, WorldCalendarKind::IsoGregorian);
        assert_eq!(c2.weekday, Some(4)); // Thursday!

        // 3. `时间与轮回` with `第N天` + `傍晚` + `剩余天数` -> NO fabricated hour/minute/weekday!
        let stat3 = json!({
            "时间与轮回": {
                "当前时间": "第3天 傍晚",
                "剩余天数": 4
            }
        });
        let c3 = extract_structured_story_clock(Some(&stat3), None).expect("clock3");
        assert_eq!(c3.day_index, Some(3));
        assert_eq!(c3.vague_label.as_deref(), Some("傍晚"));
        assert_eq!(c3.hour, None);
        assert_eq!(c3.minute, None);
        assert_eq!(c3.weekday, None);

        // 4. `全局信息` with `MM-DD` + `次日` -> retains vague_label without fabricating weekday/minutes.
        let stat4 = json!({
            "全局信息": {
                "日期": "09-15",
                "时段": "次日"
            }
        });
        let c4 = extract_structured_story_clock(Some(&stat4), None).expect("clock4");
        assert_eq!(c4.month, Some(9));
        assert_eq!(c4.day, Some(15));
        assert_eq!(c4.weekday, None);
        assert_eq!(c4.hour, None);
        assert_eq!(c4.minute, None);
        assert_eq!(c4.vague_label.as_deref(), Some("次日"));

        // 5. `世界信息` with explicit `星期` + MVU `[value, desc]` array wrapper.
        let stat5 = json!({
            "世界信息": {
                "日期": ["星历1602年9月15日", "当前历法日期"],
                "星期": ["星期四", "周几"]
            }
        });
        let c5 = extract_structured_story_clock(Some(&stat5), None).expect("clock5");
        assert_eq!(c5.calendar, WorldCalendarKind::Unknown);
        assert_eq!(c5.month, Some(9));
        assert_eq!(c5.day, Some(15));
        assert_eq!(c5.weekday, Some(4)); // explicit weekday preserved!

        // 6. Fantasy calendar without explicit weekday -> weekday stays None (never fabricated).
        let stat6 = json!({
            "当前": {
                "当前时间": "星历1602年9月15日"
            }
        });
        let c6 = extract_structured_story_clock(Some(&stat6), None).expect("clock6");
        assert_eq!(c6.calendar, WorldCalendarKind::Unknown);
        assert_eq!(c6.weekday, None);

        // 7. `日程` with `剩余天数` only + `universal_state.scene.time_label` fallback.
        let stat7 = json!({ "日程": { "剩余天数": 5 } });
        let c7 = extract_structured_story_clock(Some(&stat7), Some("第12天 18:05")).expect("clock7");
        assert_eq!(c7.day_index, Some(12));
        assert_eq!(c7.hour, Some(18));
        assert_eq!(c7.minute, Some(5));

        // 8. Empty / unrelated stat_data returns None (never wall-clock).
        let stat8 = json!({ "世界": { "天气": "微风" } });
        assert_eq!(extract_structured_story_clock(Some(&stat8), None), None);
        assert_eq!(extract_structured_story_clock(None, None), None);
    }

    // -----------------------------------------------------------------------
    // 2. Fixture 1: Sep 15 Festival + Sunday Service + Private Monthly Review
    // -----------------------------------------------------------------------

    #[test]
    fn fixture1_festival_sunday_coincidence_excludes_private_review_and_passes_ablation() {
        let clock = extract_structured_story_clock(
            Some(&json!({ "世界状态": { "当前时间": "1602-09-15", "历法": "fixture-utc" } })),
            None,
        )
        .expect("1602-09-15 clock");
        assert_eq!(clock.weekday, Some(0)); // Sunday

        let festival = WorldPremiseRecord {
            id: "p_festival_sep15".into(),
            source_id: "lore_festival".into(),
            source_revision: "rev1".into(),
            subject_id: None,
            kind: WorldPremiseKind::AnnualDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: Some(9),
            day: Some(15),
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "9月15日公祭开市".into(),
        };
        let service = WorldPremiseRecord {
            id: "p_sunday_service".into(),
            source_id: "lore_church".into(),
            source_revision: "rev1".into(),
            subject_id: None,
            kind: WorldPremiseKind::WeeklyWeekday,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: None,
            day: None,
            end_month: None,
            end_day: None,
            weekday: Some(0),
            resolved: false,
            text: "周日主日礼拜".into(),
        };
        let private_review = WorldPremiseRecord {
            id: "p_private_review_15".into(),
            source_id: "secret_steward_ledger".into(),
            source_revision: "rev1".into(),
            subject_id: None,
            kind: WorldPremiseKind::MonthlyDay,
            audience: WorldAudienceScope::Restricted,
            disclosed_to: vec!["steward".into()],
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: None,
            day: Some(15),
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "每月15日密室审账".into(),
        };

        // (a) Full fixture with `restricted_perspective = false`: private review MUST still be excluded pre-pairing!
        let input_all = WorldInferenceInput {
            enabled: true,
            node_id: "node_1".into(),
            branch_origin: "root".into(),
            source_revision: "rev1".into(),
            clock: Some(clock.clone()),
            scene_place: Some("港城广场".into()),
            scene_text: "晨钟敲响，街道渐渐热闹起来。".into(),
            audience_actor_keys: vec!["player".into(), "npc_guard".into()],
            restricted_perspective: false,
            records: vec![private_review.clone(), service.clone(), festival.clone()],
            ..Default::default()
        };
        let out_all = evaluate_world_inference(&input_all);
        assert!(out_all.diagnostic.adopted);
        assert_eq!(out_all.diagnostic.reason_code, WorldInferenceReasonCode::Adopted);
        assert_eq!(out_all.diagnostic.extra_model_requests, 0);
        let cand_all = out_all.candidate.expect("coincidence candidate");
        assert_eq!(cand_all.kind, WorldInferenceKind::Coincidence);
        assert_eq!(
            cand_all.premises,
            vec!["p_festival_sep15".to_string(), "p_sunday_service".to_string()]
        );
        assert!(!cand_all.cue.contains("密室审账"));
        assert!(cand_all.cue.contains("未确认重叠"));

        // (b) Remove private review -> exact same public coincidence survives!
        let mut input_no_review = input_all.clone();
        input_no_review.records = vec![festival.clone(), service.clone()];
        let out_no_review = evaluate_world_inference(&input_no_review);
        assert_eq!(out_no_review.candidate, Some(cand_all.clone()));

        // (c) Deterministic ordering: reversing records yields exact same output!
        let mut input_reversed = input_no_review.clone();
        input_reversed.records.reverse();
        assert_eq!(evaluate_world_inference(&input_reversed).candidate, Some(cand_all));

        // (d) Counterfactual ablation: remove festival -> service alone + private review cannot pair!
        let mut input_no_festival = input_all.clone();
        input_no_festival.records = vec![service.clone(), private_review.clone()];
        let out_no_festival = evaluate_world_inference(&input_no_festival);
        assert!(!out_no_festival.diagnostic.adopted);
        assert!(out_no_festival.candidate.is_none());

        // (e) Anti-self-pairing: two copies from the same source_id do NOT qualify!
        let mut service_dup = service.clone();
        service_dup.id = "p_sunday_service_copy".into();
        let mut input_self_pair = input_all;
        input_self_pair.records = vec![service, service_dup];
        let out_self = evaluate_world_inference(&input_self_pair);
        assert!(!out_self.diagnostic.adopted);
        assert!(out_self.candidate.is_none());
    }

    // -----------------------------------------------------------------------
    // 3. Fixture 2: Shortage + Lender Delivery Gating + Closed Debt Branch
    // -----------------------------------------------------------------------

    #[test]
    fn fixture2_shortage_lender_delivery_gating_and_closed_debt_branch() {
        let shortage = WorldPremiseRecord {
            id: "p_grain_shortage".into(),
            source_id: "mvu_supplier_stock".into(),
            source_revision: "rev2".into(),
            subject_id: None,
            kind: WorldPremiseKind::ResourceShortage,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: vec!["supplier_a".into(), "grain".into()],
            year: None,
            month: None,
            day: None,
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "供应商库房出现谷物短缺".into(),
        };
        let active_supply_contract = WorldPremiseRecord {
            id: "p_supply_contract".into(),
            source_id: "univ_supply_contract".into(),
            source_revision: "rev2".into(),
            subject_id: None,
            kind: WorldPremiseKind::PublicCommitment,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: vec!["supplier_a".into(), "grain".into()],
            year: None,
            month: None,
            day: None,
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "供货合约仍处于履行期".into(),
        };
        let lender_debt = WorldPremiseRecord {
            id: "p_lender_debt".into(),
            source_id: "univ_lender_debt".into(),
            source_revision: "rev2".into(),
            subject_id: None,
            kind: WorldPremiseKind::PublicCommitment,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: vec!["lender_b".into(), "supplier_a".into()],
            year: None,
            month: None,
            day: None,
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "放贷人持有未结清借款".into(),
        };
        let delivered_report = WorldPremiseRecord {
            id: "p_report_delivered".into(),
            source_id: "news_courier_log".into(),
            source_revision: "rev2".into(),
            subject_id: None,
            kind: WorldPremiseKind::DeliveredNews,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: vec!["lender_b".into()],
            year: None,
            month: None,
            day: None,
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "短缺消息已送达放贷人".into(),
        };

        // (a) Without delivery -> NO lender cue!
        let input_no_delivery = WorldInferenceInput {
            enabled: true,
            node_id: "n_no_deliv".into(),
            branch_origin: "b_main".into(),
            source_revision: "rev2".into(),
            records: vec![
                shortage.clone(),
                active_supply_contract.clone(),
                lender_debt.clone(),
            ],
            ..Default::default()
        };
        let out_no_deliv = evaluate_world_inference(&input_no_delivery);
        assert!(!out_no_deliv.diagnostic.adopted);
        assert!(out_no_deliv.candidate.is_none());

        // (b) With delivery + open debt -> eligible Dependency cue!
        let input_with_delivery = WorldInferenceInput {
            records: vec![
                shortage.clone(),
                active_supply_contract.clone(),
                lender_debt.clone(),
                delivered_report.clone(),
            ],
            ..input_no_delivery.clone()
        };
        let out_with_deliv = evaluate_world_inference(&input_with_delivery);
        assert!(out_with_deliv.diagnostic.adopted);
        let cand = out_with_deliv.candidate.expect("dependency candidate");
        assert_eq!(cand.kind, WorldInferenceKind::Dependency);
        assert!(cand.premises.contains(&"p_report_delivered".to_string()));
        assert!(cand.premises.contains(&"p_lender_debt".to_string()));

        // (c) Closed debt branch (debt resolved = true, supply contract still active) -> lender cue disappears!
        let mut closed_debt = lender_debt;
        closed_debt.resolved = true;
        let input_closed_debt = WorldInferenceInput {
            node_id: "n_closed_debt".into(),
            branch_origin: "b_closed".into(),
            records: vec![shortage, active_supply_contract, closed_debt, delivered_report],
            ..input_no_delivery
        };
        let out_closed = evaluate_world_inference(&input_closed_debt);
        assert!(!out_closed.diagnostic.adopted);
        assert!(out_closed.candidate.is_none());
        assert_eq!(out_closed.diagnostic.reason_code, WorldInferenceReasonCode::Resolved);
    }

    // -----------------------------------------------------------------------
    // 4. Fixture 3: 500-Year War + Longevity Historian Curated Rule
    // -----------------------------------------------------------------------

    #[test]
    fn fixture3_curated_war_longevity_rule_ablation_and_invalidation() {
        let rule = WorldCuratedRule {
            id: "rule_war_witness".into(),
            card_revision: "card_v1".into(),
            title: "五百年战史与长寿证人".into(),
            premise_a: WorldCuratedPremise {
                id: "p_war_500y".into(),
                source_id: "lore_war_500y".into(),
                text: "大战距今五百年，已超出凡人记忆范围".into(),
            },
            premise_b: WorldCuratedPremise {
                id: "p_longevity_folk".into(),
                source_id: "lore_longevity".into(),
                text: "长寿族群中仍有五百岁以上的在世者".into(),
            },
            scope: WorldCuratedRuleScope {
                audience: WorldAudienceScope::Public,
                place: Some("档案馆".into()),
                era: None,
            },
            triggers: vec!["大战".into(), "史官".into(), "档案".into()],
            weakest_consequence: "史官核对五百年前战史时，理论上可能寻找长寿族群亲历者（具体证人是否存在仍未知）。".into(),
            invalidating_evidence: vec!["长寿族群已绝迹".into(), "亲历者均已离世".into()],
            enabled: true,
            approved_by_director: true,
        };

        let base_input = WorldInferenceInput {
            enabled: true,
            node_id: "n_archive_1".into(),
            branch_origin: "root".into(),
            source_revision: "card_v1".into(),
            scene_place: Some("王都档案馆".into()),
            scene_text: "史官翻阅着五百年前大战的残缺档案。".into(),
            curated_rules: vec![rule.clone()],
            active_card_revision: "card_v1".into(),
            active_source_ids: vec!["lore_war_500y".into(), "lore_longevity".into()],
            ..Default::default()
        };

        // (a) Both sources active + director approved + trigger matched -> Adopted!
        let out_ok = evaluate_world_inference(&base_input);
        assert!(out_ok.diagnostic.adopted);
        let cand = out_ok.candidate.expect("curated candidate");
        assert_eq!(cand.kind, WorldInferenceKind::CuratedRule);
        assert_eq!(
            cand.premises,
            vec!["p_longevity_folk".to_string(), "p_war_500y".to_string()]
        );

        // (b) Counterfactual ablation: remove longevity premise source -> cue disappears!
        let mut input_no_longevity = base_input.clone();
        input_no_longevity.active_source_ids = vec!["lore_war_500y".into()];
        let out_ablation = evaluate_world_inference(&input_no_longevity);
        assert!(!out_ablation.diagnostic.adopted);
        assert!(out_ablation.candidate.is_none());

        // (c) Invalidating evidence present in scene -> Conflict, cue disappears!
        let mut input_invalidated = base_input.clone();
        input_invalidated.scene_text = "史官合上档案叹息：长寿族群已绝迹，再无口述可查。".into();
        let out_inv = evaluate_world_inference(&input_invalidated);
        assert!(!out_inv.diagnostic.adopted);
        assert!(out_inv.candidate.is_none());
        assert_eq!(out_inv.diagnostic.reason_code, WorldInferenceReasonCode::Conflict);

        // (d) Unapproved rule never fires!
        let mut unapproved_rule = rule;
        unapproved_rule.approved_by_director = false;
        let mut input_unapproved = base_input;
        input_unapproved.curated_rules = vec![unapproved_rule];
        let out_unapproved = evaluate_world_inference(&input_unapproved);
        assert!(!out_unapproved.diagnostic.adopted);
        assert!(out_unapproved.candidate.is_none());
    }

    // -----------------------------------------------------------------------
    // 5. Fixture 4: Quiet Control, Leaf-Free Dedup, Bounds (24/32/3/1/64), Budget (120)
    // -----------------------------------------------------------------------

    #[test]
    fn fixture4_quiet_control_leaf_free_dedup_bounds_and_hard_budget() {
        // (a) Disabled short-circuits cleanly.
        let out_disabled = evaluate_world_inference(&WorldInferenceInput::default());
        assert!(!out_disabled.diagnostic.enabled);
        assert!(!out_disabled.diagnostic.adopted);
        assert_eq!(out_disabled.diagnostic.reason_code, WorldInferenceReasonCode::Disabled);
        assert_eq!(out_disabled.diagnostic.extra_model_requests, 0);

        // (b) Quiet control with non-matching triggers -> no projection.
        let quiet_input = WorldInferenceInput {
            enabled: true,
            node_id: "n_quiet".into(),
            branch_origin: "root".into(),
            scene_place: Some("旅店房间".into()),
            scene_text: "夜雨轻轻敲打窗棂，桌上的红茶还冒着微温的热气。".into(),
            curated_rules: vec![WorldCuratedRule {
                id: "rule_quiet".into(),
                card_revision: "v1".into(),
                title: "港务管制".into(),
                premise_a: WorldCuratedPremise {
                    id: "pa".into(),
                    source_id: "sa".into(),
                    text: "A".into(),
                },
                premise_b: WorldCuratedPremise {
                    id: "pb".into(),
                    source_id: "sb".into(),
                    text: "B".into(),
                },
                scope: WorldCuratedRuleScope {
                    audience: WorldAudienceScope::Public,
                    place: Some("码头".into()),
                    era: None,
                },
                triggers: vec!["港口".into(), "货船".into()],
                weakest_consequence: "码头入夜后暂停卸货。".into(),
                invalidating_evidence: Vec::new(),
                enabled: true,
                approved_by_director: true,
            }],
            active_card_revision: "v1".into(),
            ..Default::default()
        };
        let out_quiet = evaluate_world_inference(&quiet_input);
        assert!(!out_quiet.diagnostic.adopted);
        assert!(out_quiet.candidate.is_none());

        // (c) Leaf-free dedup across adjacent leaf nodes + FIFO 64 suppression cap.
        let mut dedup_input = WorldInferenceInput {
            enabled: true,
            node_id: "leaf_1".into(),
            branch_origin: "branch_alpha".into(),
            source_revision: "r1".into(),
            clock: extract_structured_story_clock(
                Some(&json!({ "世界": { "当前时间": "1602-09-15" } })),
                None,
            ),
            records: vec![
                WorldPremiseRecord {
                    id: "p_a".into(),
                    source_id: "src_a".into(),
                    source_revision: "r1".into(),
                    subject_id: None,
                    kind: WorldPremiseKind::AnnualDate,
                    audience: WorldAudienceScope::Public,
                    disclosed_to: Vec::new(),
                    place: None,
                    entity_ids: Vec::new(),
                    year: None,
                    month: Some(9),
                    day: Some(15),
                    end_month: None,
                    end_day: None,
                    weekday: None,
                    resolved: false,
                    text: "公祭开市".into(),
                },
                WorldPremiseRecord {
                    id: "p_b".into(),
                    source_id: "src_b".into(),
                    source_revision: "r1".into(),
                    subject_id: None,
                    kind: WorldPremiseKind::WeeklyWeekday,
                    audience: WorldAudienceScope::Public,
                    disclosed_to: Vec::new(),
                    place: None,
                    entity_ids: Vec::new(),
                    year: None,
                    month: None,
                    day: None,
                    end_month: None,
                    end_day: None,
                    weekday: Some(0),
                    resolved: false,
                    text: "周日礼拜".into(),
                },
            ],
            ..Default::default()
        };
        let first = evaluate_world_inference(&dedup_input);
        let first_cand = first.candidate.expect("first leaf adopted");
        assert!(
            !first_cand.dedup_key.contains("leaf_1"),
            "dedup_key must be leaf-free: {}",
            first_cand.dedup_key
        );

        let mut suppression = Vec::new();
        push_world_suppression_key(&mut suppression, first_cand.dedup_key.clone());
        dedup_input.node_id = "leaf_2".into();
        dedup_input.recent_suppression_keys = suppression.clone();
        let second = evaluate_world_inference(&dedup_input);
        assert!(!second.diagnostic.adopted);
        assert_eq!(second.diagnostic.reason_code, WorldInferenceReasonCode::Duplicate);

        // FIFO suppression key cap <= 64.
        for i in 0..80 {
            push_world_suppression_key(&mut suppression, format!("k_{i}"));
        }
        assert_eq!(suppression.len(), WORLD_INFERENCE_MAX_SUPPRESSION_KEYS);
        assert_eq!(suppression.first().map(String::as_str), Some("k_16"));
        assert_eq!(suppression.last().map(String::as_str), Some("k_79"));

        // (d) Hard bounds: 40 records + 12 curated rules -> inspected <= 24, pairs <= 32, retained <= 3, emitted <= 1.
        let many_records: Vec<WorldPremiseRecord> = (0..40)
            .map(|i| WorldPremiseRecord {
                id: format!("r_{i:02}"),
                source_id: format!("s_{i:02}"),
                source_revision: "r1".into(),
                subject_id: None,
                kind: WorldPremiseKind::AnnualDate,
                audience: WorldAudienceScope::Public,
                disclosed_to: Vec::new(),
                place: None,
                entity_ids: Vec::new(),
                year: None,
                month: Some(9),
                day: Some(15),
                end_month: None,
                end_day: None,
                weekday: None,
                resolved: false,
                text: format!("节令规则{i}"),
            })
            .collect();
        let many_rules: Vec<WorldCuratedRule> = (0..(WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD + 4))
            .map(|i| WorldCuratedRule {
                id: format!("cr_{i:02}"),
                card_revision: "r1".into(),
                title: format!("规则{i}"),
                premise_a: WorldCuratedPremise {
                    id: format!("cpa_{i}"),
                    source_id: format!("csa_{i}"),
                    text: "A".into(),
                },
                premise_b: WorldCuratedPremise {
                    id: format!("cpb_{i}"),
                    source_id: format!("csb_{i}"),
                    text: "B".into(),
                },
                scope: WorldCuratedRuleScope::default(),
                triggers: vec!["集市".into()],
                weakest_consequence: format!("集市观察{i}。"),
                invalidating_evidence: Vec::new(),
                enabled: true,
                approved_by_director: true,
            })
            .collect();
        assert_eq!(
            sanitize_world_curated_rules(many_rules.clone()).len(),
            WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD
        );

        let bounded_out = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_bound".into(),
            branch_origin: "root".into(),
            source_revision: "r1".into(),
            clock: dedup_input.clock.clone(),
            scene_text: "集市人流如织。".into(),
            records: many_records,
            curated_rules: many_rules,
            active_card_revision: "r1".into(),
            ..Default::default()
        });
        assert!(bounded_out.diagnostic.inspected_records <= WORLD_INFERENCE_MAX_RECORDS);
        assert!(bounded_out.diagnostic.checked_pairs <= WORLD_INFERENCE_MAX_PAIRS);
        assert!(bounded_out.diagnostic.retained_candidates <= WORLD_INFERENCE_MAX_PROVISIONAL);
        assert!(bounded_out.candidate.is_some());

        // (e) Hard 120 Unicode scalar budget & strict_token_budget: omit whole item, NEVER truncate!
        let oversized_cue: String = "这是一条超过一百二十个字符上限的推演条件且包含不可截断的否定限制".repeat(5);
        assert!(oversized_cue.chars().count() > WORLD_INFERENCE_MAX_CUE_CHARS);
        let oversized_out = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_over".into(),
            branch_origin: "root".into(),
            scene_text: "测试预算触发".into(),
            curated_rules: vec![WorldCuratedRule {
                id: "rule_over".into(),
                card_revision: "v1".into(),
                title: "超长规则".into(),
                premise_a: WorldCuratedPremise {
                    id: "pa".into(),
                    source_id: "sa".into(),
                    text: "A".into(),
                },
                premise_b: WorldCuratedPremise {
                    id: "pb".into(),
                    source_id: "sb".into(),
                    text: "B".into(),
                },
                scope: WorldCuratedRuleScope::default(),
                triggers: vec!["预算".into()],
                weakest_consequence: oversized_cue,
                invalidating_evidence: Vec::new(),
                enabled: true,
                approved_by_director: true,
            }],
            active_card_revision: "v1".into(),
            ..Default::default()
        });
        assert!(!oversized_out.diagnostic.adopted);
        assert!(oversized_out.candidate.is_none());
        assert_eq!(
            oversized_out.diagnostic.reason_code,
            WorldInferenceReasonCode::OverBudget
        );

        // Strict token budget also omits whole item cleanly.
        let mut token_capped = dedup_input;
        token_capped.recent_suppression_keys.clear();
        token_capped.strict_token_budget = Some(8);
        let token_out = evaluate_world_inference(&token_capped);
        assert!(!token_out.diagnostic.adopted);
        assert!(token_out.candidate.is_none());
        assert_eq!(
            token_out.diagnostic.reason_code,
            WorldInferenceReasonCode::OverBudget
        );
    }

    #[test]
    fn curated_rules_have_dedicated_quota_and_are_never_starved_by_auto_pairs() {
        let clock = extract_structured_story_clock(
            Some(&json!({ "世界状态": { "当前时间": "1602-09-15", "历法": "fixture-utc" } })),
            None,
        )
        .expect("1602-09-15 clock");

        // 12 eligible public auto-records => C(12, 2) = 66 > 32 auto-pair cap.
        let records: Vec<WorldPremiseRecord> = (0..12)
            .map(|i| WorldPremiseRecord {
                id: format!("auto_rec_{i:02}"),
                source_id: format!("auto_src_{i:02}"),
                source_revision: "rev1".into(),
                subject_id: None,
                kind: WorldPremiseKind::AnnualDate,
                audience: WorldAudienceScope::Public,
                disclosed_to: Vec::new(),
                place: None,
                entity_ids: Vec::new(),
                year: None,
                month: Some(9),
                day: Some(15),
                end_month: None,
                end_day: None,
                weekday: None,
                resolved: false,
                text: format!("九月十五日公开例行活动{i}"),
            })
            .collect();

        let curated_rule = WorldCuratedRule {
            id: "rule_director_priority".into(),
            card_revision: "rev1".into(),
            title: "导演确认港务规则".into(),
            premise_a: WorldCuratedPremise {
                id: "p_harbor_a".into(),
                source_id: "lore:lore_4#L18".into(),
                text: "九月十五日圣穗酿造节开市".into(),
            },
            premise_b: WorldCuratedPremise {
                id: "p_harbor_b".into(),
                source_id: "lore:lore_4#L36".into(),
                text: "每周日礼拜堂公开礼拜".into(),
            },
            scope: WorldCuratedRuleScope {
                audience: WorldAudienceScope::Public,
                place: Some("港城".into()),
                era: None,
            },
            triggers: vec!["港城".into(), "集市".into()],
            weakest_consequence: "港城集市与礼拜堂同日开放，人流走向可能互相影响。".into(),
            invalidating_evidence: Vec::new(),
            enabled: true,
            approved_by_director: true,
        };

        let mut active_source_ids: Vec<String> = (0..12).map(|i| format!("auto_src_{i:02}")).collect();
        // Provide plain entry key `"lore_4"` to verify flexible active_source_ids matching!
        active_source_ids.push("lore_4".into());

        let out = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_starve".into(),
            branch_origin: "root".into(),
            source_revision: "rev1".into(),
            clock: Some(clock),
            scene_place: Some("港城广场".into()),
            scene_text: "港城集市刚开张，街道渐渐喧闹。".into(),
            records,
            curated_rules: vec![curated_rule],
            active_card_revision: "rev1".into(),
            active_source_ids,
            ..Default::default()
        });

        assert_eq!(out.diagnostic.checked_pairs, WORLD_INFERENCE_MAX_PAIRS);
        assert_eq!(out.diagnostic.curated_rules_checked, 1);
        assert!(out.diagnostic.adopted);
        assert_eq!(out.diagnostic.reason_code, WorldInferenceReasonCode::Adopted);
        assert_eq!(out.diagnostic.kind, Some(WorldInferenceKind::CuratedRule));
        assert_eq!(out.diagnostic.retained_candidates, WORLD_INFERENCE_MAX_PROVISIONAL);
        let cand = out.candidate.expect("director curated rule must be adopted");
        assert_eq!(cand.kind, WorldInferenceKind::CuratedRule);
        assert_eq!(cand.cue, "港城集市与礼拜堂同日开放，人流走向可能互相影响。");
        assert!(out
            .diagnostic
            .reason_detail
            .as_deref()
            .unwrap_or("")
            .contains("导演确认规则"));
    }

    #[test]
    fn multi_line_same_lore_entry_distinct_claims_pair_while_duplicates_rejected() {
        let clock = extract_structured_story_clock(
            Some(&json!({ "世界状态": { "当前时间": "1602-09-15", "历法": "fixture-utc" } })),
            None,
        )
        .expect("1602-09-15 Sunday");

        let festival_l18 = WorldPremiseRecord {
            id: "lore:lore_4:L18".into(),
            source_id: "lore:lore_4#L18".into(),
            source_revision: "rev1".into(),
            subject_id: None,
            kind: WorldPremiseKind::AnnualDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: Some(9),
            day: Some(15),
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "每年9月15日圣穗酿造节开市".into(),
        };
        let service_l36 = WorldPremiseRecord {
            id: "lore:lore_4:L36".into(),
            source_id: "lore:lore_4#L36".into(),
            source_revision: "rev1".into(),
            subject_id: None,
            kind: WorldPremiseKind::WeeklyWeekday,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: None,
            day: None,
            end_month: None,
            end_day: None,
            weekday: Some(0),
            resolved: false,
            text: "每周日礼拜堂公开礼拜".into(),
        };

        // 1. Distinct sub-claims from different lines of `lore_4` pair cleanly even when
        //    `active_source_ids` lists only the enclosing entry ID `"lore_4"`.
        let out_distinct = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_multi".into(),
            branch_origin: "root".into(),
            source_revision: "rev1".into(),
            clock: Some(clock.clone()),
            records: vec![festival_l18.clone(), service_l36],
            active_source_ids: vec!["lore_4".into()],
            ..Default::default()
        });
        assert!(out_distinct.diagnostic.adopted);
        assert_eq!(out_distinct.diagnostic.extracted_lore_facts, 2);
        assert_eq!(out_distinct.diagnostic.checked_pairs, 1);
        let cand = out_distinct.candidate.expect("multi-line distinct claims pair");
        assert_eq!(cand.kind, WorldInferenceKind::Coincidence);
        assert_eq!(
            cand.premises,
            vec!["lore:lore_4:L18".to_string(), "lore:lore_4:L36".to_string()]
        );

        // 2. Duplicate/paraphrase of the SAME Sep 15 annual date from another line of `lore_4` is rejected!
        let festival_dup_line = WorldPremiseRecord {
            id: "lore:lore_4:L22".into(),
            source_id: "lore:lore_4#L22".into(),
            source_revision: "rev1".into(),
            subject_id: None,
            kind: WorldPremiseKind::AnnualDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: Some(9),
            day: Some(15),
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "九月十五日圣穗节庆典开幕".into(),
        };
        let out_dup_same_entry = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_dup1".into(),
            branch_origin: "root".into(),
            source_revision: "rev1".into(),
            clock: Some(clock.clone()),
            records: vec![festival_l18.clone(), festival_dup_line],
            active_source_ids: vec!["lore:lore_4".into()],
            ..Default::default()
        });
        assert!(!out_dup_same_entry.diagnostic.adopted);
        assert!(out_dup_same_entry.candidate.is_none());
        assert_eq!(out_dup_same_entry.diagnostic.checked_pairs, 0);

        // 3. Exact normalized text duplicate even across different sources is rejected!
        let mut festival_same_text_other_src = festival_l18.clone();
        festival_same_text_other_src.id = "lore:lore_9:L1".into();
        festival_same_text_other_src.source_id = "lore:lore_9#L1".into();
        let out_dup_text = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_dup2".into(),
            branch_origin: "root".into(),
            source_revision: "rev1".into(),
            clock: Some(clock),
            records: vec![festival_l18, festival_same_text_other_src],
            ..Default::default()
        });
        assert!(!out_dup_text.diagnostic.adopted);
        assert!(out_dup_text.candidate.is_none());
        assert_eq!(out_dup_text.diagnostic.checked_pairs, 0);
    }

    #[test]
    fn diagnostic_reports_clock_status_reason_detail_and_counts_across_states() {
        // 1. Disabled
        let out_dis = evaluate_world_inference(&WorldInferenceInput::default());
        assert_eq!(out_dis.diagnostic.reason_code, WorldInferenceReasonCode::Disabled);
        assert_eq!(out_dis.diagnostic.clock_status, None);
        assert!(out_dis
            .diagnostic
            .reason_detail
            .as_deref()
            .is_some_and(|s| !s.is_empty()));
        assert_eq!(out_dis.diagnostic.curated_rules_checked, 0);
        assert_eq!(out_dis.diagnostic.extracted_lore_facts, 0);
        assert_eq!(out_dis.diagnostic.filtered_private_count, 0);

        // 2. Missing clock (with no records)
        let out_missing = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            ..Default::default()
        });
        assert_eq!(out_missing.diagnostic.reason_code, WorldInferenceReasonCode::NoData);
        assert_eq!(out_missing.diagnostic.clock_status.as_deref(), Some("missing"));
        assert!(out_missing
            .diagnostic
            .reason_detail
            .as_deref()
            .unwrap_or("")
            .contains("未从当前分支"));

        // 3. Vague-only clock ("傍晚") with calendar records
        let vague_clock = extract_structured_story_clock(None, Some("傍晚")).expect("vague clock");
        let rec_a = WorldPremiseRecord {
            id: "lore:lore_4:L18".into(),
            source_id: "lore:lore_4#L18".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::AnnualDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: Some(9),
            day: Some(15),
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "9月15日酿造节".into(),
        };
        let rec_b = WorldPremiseRecord {
            id: "lore:lore_4:L36".into(),
            source_id: "lore:lore_4#L36".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::WeeklyWeekday,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: None,
            day: None,
            end_month: None,
            end_day: None,
            weekday: Some(0),
            resolved: false,
            text: "周日礼拜".into(),
        };
        let out_vague = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            clock: Some(vague_clock),
            records: vec![rec_a.clone(), rec_b.clone()],
            ..Default::default()
        });
        assert_eq!(
            out_vague.diagnostic.reason_code,
            WorldInferenceReasonCode::UnsupportedClock
        );
        assert_eq!(out_vague.diagnostic.clock_status.as_deref(), Some("vague_only"));
        assert_eq!(out_vague.diagnostic.extracted_lore_facts, 2);
        assert!(out_vague
            .diagnostic
            .reason_detail
            .as_deref()
            .unwrap_or("")
            .contains("模糊时间"));

        // 4. Structured clock with private-only records -> filtered_private_count > 0 & zero leak
        let structured_clock = extract_structured_story_clock(
            Some(&json!({ "世界状态": { "当前时间": "1602-09-15" } })),
            None,
        )
        .expect("structured clock");
        let secret_rec = WorldPremiseRecord {
            id: "lore:lore_4:L37".into(),
            source_id: "lore:lore_4#L37".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::MonthlyDay,
            audience: WorldAudienceScope::Restricted,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: None,
            day: Some(15),
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "每月15日银行绝密核账".into(),
        };
        let out_private = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            clock: Some(structured_clock.clone()),
            audience_actor_keys: vec!["player".into()],
            records: vec![secret_rec],
            ..Default::default()
        });
        assert_eq!(out_private.diagnostic.reason_code, WorldInferenceReasonCode::NotVisible);
        assert_eq!(out_private.diagnostic.clock_status.as_deref(), Some("structured"));
        assert_eq!(out_private.diagnostic.filtered_private_count, 1);
        assert_eq!(out_private.diagnostic.extracted_lore_facts, 1);
        let detail_private = out_private.diagnostic.reason_detail.as_deref().unwrap_or("");
        assert!(detail_private.contains("私密"));
        assert!(!detail_private.contains("银行绝密核账"));

        // 5. Adopted case
        let out_adopted = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            clock: Some(structured_clock),
            records: vec![rec_a, rec_b],
            ..Default::default()
        });
        assert!(out_adopted.diagnostic.adopted);
        assert_eq!(out_adopted.diagnostic.clock_status.as_deref(), Some("structured"));
        assert_eq!(out_adopted.diagnostic.extracted_lore_facts, 2);
        assert_eq!(out_adopted.diagnostic.filtered_private_count, 0);
        assert!(out_adopted
            .diagnostic
            .reason_detail
            .as_deref()
            .unwrap_or("")
            .contains("已采用"));
    }

    #[test]
    fn world_inference_dto_wire_serde_matches_camel_case_and_snake_case_contract() {
        let diag = WorldInferenceDiagnostic {
            enabled: true,
            adopted: true,
            reason_code: WorldInferenceReasonCode::Adopted,
            reason_detail: Some("已采用导演确认规则提示。".into()),
            clock_status: Some("structured".into()),
            kind: Some(WorldInferenceKind::CuratedRule),
            premises: vec!["p_a".into(), "p_b".into()],
            depth: Some(2),
            cue_chars: Some(24),
            cue_estimated_tokens: Some(30),
            cue_preview: Some("观察提示".into()),
            inspected_records: 4,
            checked_pairs: 2,
            curated_rules_checked: 1,
            extracted_lore_facts: 3,
            filtered_private_count: 1,
            retained_candidates: 1,
            elapsed_micros: 120,
            extra_model_requests: 0,
        };
        let v = serde_json::to_value(&diag).unwrap();
        assert_eq!(v["reasonCode"], "adopted");
        assert_eq!(v["reasonDetail"], "已采用导演确认规则提示。");
        assert_eq!(v["clockStatus"], "structured");
        assert_eq!(v["kind"], "curated_rule");
        assert_eq!(v["cueChars"], 24);
        assert_eq!(v["cueEstimatedTokens"], 30);
        assert_eq!(v["cuePreview"], "观察提示");
        assert_eq!(v["inspectedRecords"], 4);
        assert_eq!(v["checkedPairs"], 2);
        assert_eq!(v["curatedRulesChecked"], 1);
        assert_eq!(v["extractedLoreFacts"], 3);
        assert_eq!(v["filteredPrivateCount"], 1);
        assert_eq!(v["retainedCandidates"], 1);
        assert_eq!(v["elapsedMicros"], 120);
        assert_eq!(v["extraModelRequests"], 0);

        let rule = WorldCuratedRule {
            id: "r1".into(),
            card_revision: "rev1".into(),
            title: "T".into(),
            premise_a: WorldCuratedPremise {
                id: "pa".into(),
                source_id: "sa".into(),
                text: "A".into(),
            },
            premise_b: WorldCuratedPremise {
                id: "pb".into(),
                source_id: "sb".into(),
                text: "B".into(),
            },
            scope: WorldCuratedRuleScope {
                audience: WorldAudienceScope::Public,
                place: Some("港城".into()),
                era: None,
            },
            triggers: vec!["港口".into()],
            weakest_consequence: "弱结论".into(),
            invalidating_evidence: vec!["失效条件".into()],
            enabled: true,
            approved_by_director: true,
        };
        let rv = serde_json::to_value(&rule).unwrap();
        assert_eq!(rv["cardRevision"], "rev1");
        assert_eq!(rv["premiseA"]["sourceId"], "sa");
        assert_eq!(rv["premiseB"]["sourceId"], "sb");
        assert_eq!(rv["scope"]["audience"], "public");
        assert_eq!(rv["weakestConsequence"], "弱结论");
        assert_eq!(rv["invalidatingEvidence"][0], "失效条件");
        assert_eq!(rv["approvedByDirector"], true);

        // WorldPremiseRecord new optional fields (`year`, `endMonth`, `endDay`) serde & legacy compatibility.
        let rec_with_range = WorldPremiseRecord {
            id: "lore:e1:L1".into(),
            source_id: "lore:e1#L1".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::SpecificDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: Some(1602),
            month: Some(9),
            day: Some(15),
            end_month: Some(9),
            end_day: Some(18),
            weekday: None,
            resolved: false,
            text: "1602年9月15-18日停战谈判".into(),
        };
        let rec_v = serde_json::to_value(&rec_with_range).unwrap();
        assert_eq!(rec_v["year"], 1602);
        assert_eq!(rec_v["endMonth"], 9);
        assert_eq!(rec_v["endDay"], 18);

        let legacy_json = json!({
            "id": "p_legacy",
            "sourceId": "s_legacy",
            "kind": "annual_date",
            "month": 9,
            "day": 15,
            "text": "9月15日传统集市"
        });
        let legacy_rec: WorldPremiseRecord = serde_json::from_value(legacy_json).unwrap();
        assert_eq!(legacy_rec.year, None);
        assert_eq!(legacy_rec.end_month, None);
        assert_eq!(legacy_rec.end_day, None);
    }

    // -----------------------------------------------------------------------
    // 6. W2d: Year Enforcement, Multi-Day Ranges & Same-Day Distinct Events
    // -----------------------------------------------------------------------

    #[test]
    fn w2d_specific_date_enforces_exact_year_and_multi_day_range() {
        let clock_1602_09_15 = extract_structured_story_clock(
            Some(&json!({ "世界状态": { "当前时间": "1602-09-15", "历法": "fixture-utc" } })),
            None,
        )
        .expect("1602-09-15");
        let clock_1603_09_15 = extract_structured_story_clock(
            Some(&json!({ "世界状态": { "当前时间": "1603-09-15", "历法": "fixture-utc" } })),
            None,
        )
        .expect("1603-09-15");
        let clock_no_year_09_15 = extract_structured_story_clock(
            Some(&json!({ "全局信息": { "日期": "09-15" } })),
            None,
        )
        .expect("09-15");

        let one_off_1602 = WorldPremiseRecord {
            id: "lore:chronicle:L1".into(),
            source_id: "lore:chronicle#L1".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::SpecificDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: Some(1602),
            month: Some(9),
            day: Some(15),
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "1602年9月15日城邦签署临时停战条约".into(),
        };
        let recurring_sep15 = WorldPremiseRecord {
            id: "lore:chronicle:L2".into(),
            source_id: "lore:chronicle#L2".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::AnnualDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: Some(9),
            day: Some(15),
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "每年9月15日港城开市".into(),
        };

        assert_eq!(calendar_record_matches_clock(&one_off_1602, &clock_1602_09_15), (true, false));
        assert_eq!(calendar_record_matches_clock(&one_off_1602, &clock_1603_09_15), (false, false));
        assert_eq!(calendar_record_matches_clock(&one_off_1602, &clock_no_year_09_15), (false, false));

        // End-to-end evaluation: adopts on 1602-09-15, does NOT adopt on 1603-09-15!
        let out_1602 = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_1602".into(),
            branch_origin: "root".into(),
            clock: Some(clock_1602_09_15),
            records: vec![one_off_1602.clone(), recurring_sep15.clone()],
            ..Default::default()
        });
        assert!(out_1602.diagnostic.adopted);
        assert_eq!(out_1602.diagnostic.kind, Some(WorldInferenceKind::Coincidence));

        let out_1603 = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_1603".into(),
            branch_origin: "root".into(),
            clock: Some(clock_1603_09_15),
            records: vec![one_off_1602, recurring_sep15],
            ..Default::default()
        });
        assert!(!out_1603.diagnostic.adopted);
        assert!(out_1603.candidate.is_none());

        // Multi-day SpecificDate range (1602-09-15..=1602-09-18) matches 1602-09-16 but not 1603-09-16 or 1602-09-19.
        let one_off_range = WorldPremiseRecord {
            id: "lore:chronicle:L3".into(),
            source_id: "lore:chronicle#L3".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::SpecificDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: Some(1602),
            month: Some(9),
            day: Some(15),
            end_month: Some(9),
            end_day: Some(18),
            weekday: None,
            resolved: false,
            text: "1602年9月15-18日城邦议会特使会谈".into(),
        };
        let c_1602_16 = extract_structured_story_clock(
            Some(&json!({ "世界状态": { "当前时间": "1602-09-16" } })),
            None,
        )
        .unwrap();
        let c_1602_19 = extract_structured_story_clock(
            Some(&json!({ "世界状态": { "当前时间": "1602-09-19" } })),
            None,
        )
        .unwrap();
        let c_1603_16 = extract_structured_story_clock(
            Some(&json!({ "世界状态": { "当前时间": "1603-09-16" } })),
            None,
        )
        .unwrap();
        assert_eq!(calendar_record_matches_clock(&one_off_range, &c_1602_16), (true, false));
        assert_eq!(calendar_record_matches_clock(&one_off_range, &c_1602_19), (false, false));
        assert_eq!(calendar_record_matches_clock(&one_off_range, &c_1603_16), (false, false));
    }

    #[test]
    fn w2d_multi_day_annual_and_monthly_ranges_match_inclusively() {
        let clock_of = |date: &str| {
            extract_structured_story_clock(
                Some(&json!({ "世界状态": { "当前时间": date, "历法": "fixture-utc" } })),
                None,
            )
            .expect(date)
        };

        // 1. Same-month AnnualDate: 9月15-18日
        let festival_range = WorldPremiseRecord {
            id: "lore:fest:L18".into(),
            source_id: "lore:fest#L18".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::AnnualDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: Some(9),
            day: Some(15),
            end_month: Some(9),
            end_day: Some(18),
            weekday: None,
            resolved: false,
            text: "每年9月15-18日圣穗酿造节".into(),
        };
        assert_eq!(calendar_record_matches_clock(&festival_range, &clock_of("1602-09-14")), (false, false));
        assert_eq!(calendar_record_matches_clock(&festival_range, &clock_of("1602-09-15")), (true, false));
        assert_eq!(calendar_record_matches_clock(&festival_range, &clock_of("1602-09-16")), (true, false));
        assert_eq!(calendar_record_matches_clock(&festival_range, &clock_of("1602-09-18")), (true, false));
        assert_eq!(calendar_record_matches_clock(&festival_range, &clock_of("1602-09-19")), (false, false));
        // Recurs annually across years!
        assert_eq!(calendar_record_matches_clock(&festival_range, &clock_of("1603-09-16")), (true, false));

        // Also works when `end_month` is omitted (`None` defaults to `month`).
        let mut festival_implicit_end_month = festival_range.clone();
        festival_implicit_end_month.end_month = None;
        assert_eq!(calendar_record_matches_clock(&festival_implicit_end_month, &clock_of("1602-09-16")), (true, false));
        assert_eq!(calendar_record_matches_clock(&festival_implicit_end_month, &clock_of("1602-09-19")), (false, false));

        // 2. Cross-month AnnualDate: 9月28日-10月2日
        let cross_month = WorldPremiseRecord {
            id: "lore:autumn:L1".into(),
            source_id: "lore:autumn#L1".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::AnnualDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: Some(9),
            day: Some(28),
            end_month: Some(10),
            end_day: Some(2),
            weekday: None,
            resolved: false,
            text: "每年9月28日-10月2日秋收市集".into(),
        };
        assert_eq!(calendar_record_matches_clock(&cross_month, &clock_of("1602-09-27")), (false, false));
        assert_eq!(calendar_record_matches_clock(&cross_month, &clock_of("1602-09-28")), (true, false));
        assert_eq!(calendar_record_matches_clock(&cross_month, &clock_of("1602-09-30")), (true, false));
        assert_eq!(calendar_record_matches_clock(&cross_month, &clock_of("1602-10-01")), (true, false));
        assert_eq!(calendar_record_matches_clock(&cross_month, &clock_of("1602-10-02")), (true, false));
        assert_eq!(calendar_record_matches_clock(&cross_month, &clock_of("1602-10-03")), (false, false));

        // 3. Year-wrapping AnnualDate: 12月28日-1月3日
        let year_wrap = WorldPremiseRecord {
            id: "lore:winter:L1".into(),
            source_id: "lore:winter#L1".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::AnnualDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: Some(12),
            day: Some(28),
            end_month: Some(1),
            end_day: Some(3),
            weekday: None,
            resolved: false,
            text: "每年12月28日-1月3日岁末灯节".into(),
        };
        assert_eq!(calendar_record_matches_clock(&year_wrap, &clock_of("1602-12-27")), (false, false));
        assert_eq!(calendar_record_matches_clock(&year_wrap, &clock_of("1602-12-30")), (true, false));
        assert_eq!(calendar_record_matches_clock(&year_wrap, &clock_of("1603-01-01")), (true, false));
        assert_eq!(calendar_record_matches_clock(&year_wrap, &clock_of("1603-01-04")), (false, false));

        // 4. MonthlyDay multi-day range: 每月15-18日
        let monthly_range = WorldPremiseRecord {
            id: "lore:port:L5".into(),
            source_id: "lore:port#L5".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::MonthlyDay,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: None,
            day: Some(15),
            end_month: None,
            end_day: Some(18),
            weekday: None,
            resolved: false,
            text: "每月15-18日港口例行清关".into(),
        };
        assert_eq!(calendar_record_matches_clock(&monthly_range, &clock_of("1602-08-14")), (false, false));
        assert_eq!(calendar_record_matches_clock(&monthly_range, &clock_of("1602-08-15")), (true, false));
        assert_eq!(calendar_record_matches_clock(&monthly_range, &clock_of("1602-08-17")), (true, false));
        assert_eq!(calendar_record_matches_clock(&monthly_range, &clock_of("1602-08-18")), (true, false));
        assert_eq!(calendar_record_matches_clock(&monthly_range, &clock_of("1602-08-19")), (false, false));
    }

    #[test]
    fn w2d_same_day_distinct_events_from_same_lore_entry_pair_while_duplicates_rejected() {
        let clock = extract_structured_story_clock(
            Some(&json!({ "世界状态": { "当前时间": "1602-09-15", "历法": "fixture-utc" } })),
            None,
        )
        .expect("1602-09-15");

        let ceremony_l10 = WorldPremiseRecord {
            id: "lore:city_cal:L10".into(),
            source_id: "lore:city_cal#L10".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::AnnualDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: Some(9),
            day: Some(15),
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "每年9月15日举行开学仪式".into(),
        };
        let traffic_l11 = WorldPremiseRecord {
            id: "lore:city_cal:L11".into(),
            source_id: "lore:city_cal#L11".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::AnnualDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: Some(9),
            day: Some(15),
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "每年9月15日实施全城交通管制".into(),
        };
        let bell_l12 = WorldPremiseRecord {
            id: "lore:city_cal:L12".into(),
            source_id: "lore:city_cal#L12".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::AnnualDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: Some(9),
            day: Some(15),
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "每年9月15日钟楼鸣放礼炮".into(),
        };

        // 1. Two distinct events on the same day from L10 & L11 of the same entry pair cleanly!
        let out_distinct = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_same_day".into(),
            branch_origin: "root".into(),
            clock: Some(clock.clone()),
            records: vec![ceremony_l10.clone(), traffic_l11.clone()],
            active_source_ids: vec!["city_cal".into()],
            ..Default::default()
        });
        assert!(out_distinct.diagnostic.adopted);
        assert_eq!(out_distinct.diagnostic.checked_pairs, 1);
        let cand1 = out_distinct.candidate.expect("same-day distinct pair adopted");
        assert_eq!(cand1.kind, WorldInferenceKind::Coincidence);
        assert_eq!(
            cand1.premises,
            vec!["lore:city_cal:L10".to_string(), "lore:city_cal:L11".to_string()]
        );
        assert!(cand1.cue.contains("开学仪式"));
        assert!(cand1.cue.contains("全城交通管制"));
        assert!(cand1.dedup_key.contains("lore:city_cal:L10+lore:city_cal:L11"));

        // 2. A different same-day pair (L10 + L12) gets a distinct dedup_key including its premise IDs!
        let out_other_pair = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_same_day_2".into(),
            branch_origin: "root".into(),
            clock: Some(clock.clone()),
            records: vec![ceremony_l10.clone(), bell_l12],
            active_source_ids: vec!["city_cal".into()],
            recent_suppression_keys: vec![cand1.dedup_key.clone()],
            ..Default::default()
        });
        assert!(out_other_pair.diagnostic.adopted);
        let cand2 = out_other_pair.candidate.expect("second distinct same-day pair");
        assert_ne!(cand1.dedup_key, cand2.dedup_key);
        assert!(cand2.dedup_key.contains("lore:city_cal:L10+lore:city_cal:L12"));

        // 3. Exact duplicate copy of `开学仪式` on another line is rejected!
        let ceremony_dup_exact = WorldPremiseRecord {
            id: "lore:city_cal:L15".into(),
            source_id: "lore:city_cal#L15".into(),
            ..ceremony_l10.clone()
        };
        let out_dup_exact = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_dup_exact".into(),
            branch_origin: "root".into(),
            clock: Some(clock.clone()),
            records: vec![ceremony_l10.clone(), ceremony_dup_exact],
            ..Default::default()
        });
        assert!(!out_dup_exact.diagnostic.adopted);
        assert_eq!(out_dup_exact.diagnostic.checked_pairs, 0);

        // 4. Verb/date-format variant copy of `开学仪式` (`9月15日举办开学仪式` / `九月十五日：开学仪式`)
        //    is ALSO rejected even across different source entries!
        let ceremony_dup_variant = WorldPremiseRecord {
            id: "lore:other_entry:L3".into(),
            source_id: "lore:other_entry#L3".into(),
            text: "九月十五日：举办开学仪式".into(),
            ..ceremony_l10.clone()
        };
        let out_dup_variant = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_dup_variant".into(),
            branch_origin: "root".into(),
            clock: Some(clock),
            records: vec![ceremony_l10, ceremony_dup_variant],
            ..Default::default()
        });
        assert!(!out_dup_variant.diagnostic.adopted);
        assert_eq!(out_dup_variant.diagnostic.checked_pairs, 0);
    }

    // -----------------------------------------------------------------------
    // 7. Phase 5 P0: Cross-Kind / Cross-Entry Calendar Dedup, subject_id, Line-Level source_is_active
    // -----------------------------------------------------------------------

    #[test]
    fn p0_cross_kind_and_cross_entry_same_clock_calendar_duplicates_are_rejected() {
        let clock = extract_structured_story_clock(
            Some(&json!({ "世界状态": { "当前时间": "1602-09-15", "历法": "fixture-utc" } })),
            None,
        )
        .expect("1602-09-15 Sunday");
        assert_eq!(clock.weekday, Some(0));

        // 1. Cross-kind & cross-entry duplicate ("重复礼拜"): WeeklyWeekday vs SpecificDate
        let weekly_chapel = WorldPremiseRecord {
            id: "lore:church_weekly:L1".into(),
            source_id: "lore:church_weekly#L1".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::WeeklyWeekday,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: None,
            day: None,
            end_month: None,
            end_day: None,
            weekday: Some(0),
            resolved: false,
            text: "每周日教堂礼拜".into(),
        };
        let specific_chapel = WorldPremiseRecord {
            id: "lore:town_bulletin:L4".into(),
            source_id: "lore:town_bulletin#L4".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::SpecificDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: Some(1602),
            month: Some(9),
            day: Some(15),
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "1602年9月15日教堂周日礼拜".into(),
        };
        let out_dup_chapel = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_cross_kind_dup".into(),
            branch_origin: "root".into(),
            clock: Some(clock.clone()),
            records: vec![weekly_chapel.clone(), specific_chapel],
            ..Default::default()
        });
        assert!(
            !out_dup_chapel.diagnostic.adopted && out_dup_chapel.candidate.is_none(),
            "cross-kind duplicate Sunday service MUST NOT self-pair: {:?}",
            out_dup_chapel.candidate
        );
        assert_eq!(out_dup_chapel.diagnostic.checked_pairs, 0);

        // 2. Cross-entry paraphrase on same clock date: AnnualDate in entry A vs SpecificDate in entry B
        let festival_a = WorldPremiseRecord {
            id: "lore:guild_charter:L18".into(),
            source_id: "lore:guild_charter#L18".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::AnnualDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: Some(9),
            day: Some(15),
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "每年9月15日圣穗酿造节开市".into(),
        };
        let festival_b = WorldPremiseRecord {
            id: "lore:market_flyer:L2".into(),
            source_id: "lore:market_flyer#L2".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::SpecificDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: Some(1602),
            month: Some(9),
            day: Some(15),
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "1602年9月15日圣穗节庆典开幕".into(),
        };
        let out_dup_fest = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_cross_entry_para".into(),
            branch_origin: "root".into(),
            clock: Some(clock.clone()),
            records: vec![festival_a.clone(), festival_b],
            ..Default::default()
        });
        assert!(
            !out_dup_fest.diagnostic.adopted && out_dup_fest.candidate.is_none(),
            "cross-entry festival paraphrase MUST NOT self-pair"
        );

        // 3. Genuinely distinct cross-kind events STILL pair cleanly!
        let out_distinct = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_cross_kind_ok".into(),
            branch_origin: "root".into(),
            clock: Some(clock.clone()),
            records: vec![weekly_chapel, festival_a],
            ..Default::default()
        });
        assert!(out_distinct.diagnostic.adopted);
        assert_eq!(out_distinct.diagnostic.kind, Some(WorldInferenceKind::Coincidence));

        // 4. English distinct events pair cleanly (no 26-letter overlap false positive),
        //    while English cross-kind paraphrases are rejected!
        let en_fair = WorldPremiseRecord {
            id: "lore:en_fair:L1".into(),
            source_id: "lore:en_fair#L1".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::AnnualDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: Some(9),
            day: Some(15),
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "September 15: Autumn Harvest Fair opens in town square".into(),
        };
        let en_chapel_weekly = WorldPremiseRecord {
            id: "lore:en_chapel:L1".into(),
            source_id: "lore:en_chapel#L1".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::WeeklyWeekday,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: None,
            day: None,
            end_month: None,
            end_day: None,
            weekday: Some(0),
            resolved: false,
            text: "Every Sunday: Chapel morning service".into(),
        };
        let en_chapel_specific = WorldPremiseRecord {
            id: "lore:en_notice:L2".into(),
            source_id: "lore:en_notice#L2".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::SpecificDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: Some(1602),
            month: Some(9),
            day: Some(15),
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "September 15, 1602: Sunday chapel morning worship service".into(),
        };
        let out_en_ok = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_en_ok".into(),
            branch_origin: "root".into(),
            clock: Some(clock.clone()),
            records: vec![en_fair, en_chapel_weekly.clone()],
            ..Default::default()
        });
        assert!(out_en_ok.diagnostic.adopted);
        let out_en_dup = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_en_dup".into(),
            branch_origin: "root".into(),
            clock: Some(clock),
            records: vec![en_chapel_weekly, en_chapel_specific],
            ..Default::default()
        });
        assert!(!out_en_dup.diagnostic.adopted && out_en_dup.candidate.is_none());
    }

    #[test]
    fn p0_subject_id_dedup_and_serde_roundtrip() {
        let clock = extract_structured_story_clock(
            Some(&json!({ "世界状态": { "当前时间": "1602-09-15", "历法": "fixture-utc" } })),
            None,
        )
        .expect("1602-09-15 Sunday");

        let mut rec_a = WorldPremiseRecord {
            id: "p_a".into(),
            source_id: "lore:entry_a#L1".into(),
            source_revision: "r1".into(),
            subject_id: Some("Town_Chapel_Service".into()),
            kind: WorldPremiseKind::WeeklyWeekday,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: None,
            month: None,
            day: None,
            end_month: None,
            end_day: None,
            weekday: Some(0),
            resolved: false,
            text: "每周日晨间钟声祈祷".into(),
        };
        let rec_b = WorldPremiseRecord {
            id: "p_b".into(),
            source_id: "lore:entry_b#L2".into(),
            source_revision: "r1".into(),
            subject_id: Some("  town_chapel_service  ".into()),
            kind: WorldPremiseKind::SpecificDate,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: Some(1602),
            month: Some(9),
            day: Some(15),
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "1602年9月15日圣殿颂歌集会".into(),
        };

        // Matching subject_id (case-insensitive trimmed) MUST prevent pairing even when text differs!
        assert!(!are_distinct_premises(&rec_a, &rec_b));
        let out_same_subj = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_subj_dup".into(),
            branch_origin: "root".into(),
            clock: Some(clock.clone()),
            records: vec![rec_a.clone(), rec_b.clone()],
            ..Default::default()
        });
        assert!(!out_same_subj.diagnostic.adopted);
        assert_eq!(out_same_subj.diagnostic.checked_pairs, 0);

        // Distinct subject_ids pair normally.
        rec_a.subject_id = Some("harbor_bell_ringing".into());
        assert!(are_distinct_premises(&rec_a, &rec_b));
        let out_diff_subj = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_subj_diff".into(),
            branch_origin: "root".into(),
            clock: Some(clock),
            records: vec![rec_a.clone(), rec_b],
            ..Default::default()
        });
        assert!(out_diff_subj.diagnostic.adopted);

        // Serde camelCase wire format (`subjectId`) + omitted when None.
        let v_some = serde_json::to_value(&rec_a).unwrap();
        assert_eq!(v_some["subjectId"], "harbor_bell_ringing");
        rec_a.subject_id = None;
        let v_none = serde_json::to_value(&rec_a).unwrap();
        assert!(v_none.get("subjectId").is_none());
    }

    #[test]
    fn p0_source_is_active_enforces_line_level_precision_when_tracked() {
        // When line-level IDs (`lore:lore_4#L18`) exist for `lore_4`, bare `lore:lore_4`
        // MUST NOT falsely satisfy a missing/removed line `lore:lore_4#L99`.
        let tracked: HashSet<String> = [
            "lore:lore_4".to_string(),
            "lore:lore_4#L18".to_string(),
        ]
        .into_iter()
        .collect();
        assert!(source_is_active(&tracked, "lore:lore_4#L18"));
        assert!(source_is_active(&tracked, "lore_4#L18"));
        assert!(source_is_active(&tracked, "lore:lore_4"));
        assert!(!source_is_active(&tracked, "lore:lore_4#L99"));
        assert!(!source_is_active(&tracked, "lore_4#L99"));

        // Backward compat: when an entry has NO line-level `#` IDs in `active_sources`
        // (e.g. prose-only lore entry or synthetic tests passing `["lore_4"]`), entry-level ID still works.
        let entry_only: HashSet<String> = ["lore_4".to_string()].into_iter().collect();
        assert!(source_is_active(&entry_only, "lore:lore_4#L18"));
        assert!(source_is_active(&entry_only, "lore:lore_4"));
        assert!(!source_is_active(&entry_only, "lore:lore_other#L1"));
    }

    #[test]
    fn phase5_extinguished_rule_ids_suppress_settled_curated_and_world_law_rules() {
        let debt_rule = WorldCuratedRule {
            id: "rule_debt_collection".into(),
            card_revision: "v1".into(),
            title: "逾期租金催收".into(),
            premise_a: WorldCuratedPremise {
                id: "p_rent_contract".into(),
                source_id: "lore:rent".into(),
                text: "每月租金逾期将触发催收".into(),
            },
            premise_b: WorldCuratedPremise {
                id: "p_rent_notice".into(),
                source_id: "lore:landlord".into(),
                text: "房东按月核对欠账".into(),
            },
            scope: WorldCuratedRuleScope {
                audience: WorldAudienceScope::Public,
                place: None,
                era: None,
            },
            triggers: vec!["租金".into(), "欠款".into()],
            weakest_consequence: "逾期租金未清时，房东可能登门核对账目。".into(),
            invalidating_evidence: vec![],
            enabled: true,
            approved_by_director: true,
        };
        let world_law_rule = WorldCuratedRule {
            id: "law:guild_levy".into(),
            card_revision: "v1".into(),
            title: "行会税费规律".into(),
            premise_a: WorldCuratedPremise {
                id: "p_guild_a".into(),
                source_id: "lore:guild".into(),
                text: "行会季度税费未缴将限制出货".into(),
            },
            premise_b: WorldCuratedPremise {
                id: "p_guild_b".into(),
                source_id: "card:main".into(),
                text: "商铺受行会章程约束".into(),
            },
            scope: WorldCuratedRuleScope {
                audience: WorldAudienceScope::Public,
                place: None,
                era: None,
            },
            triggers: vec!["行会".into(), "税费".into()],
            weakest_consequence: "行会税费未结清可能影响商铺出货审批。".into(),
            invalidating_evidence: vec![],
            enabled: true,
            approved_by_director: true,
        };

        // 1. Active before extinguishing.
        let active_input = WorldInferenceInput {
            enabled: true,
            node_id: "n_active".into(),
            branch_origin: "b1".into(),
            scene_text: "谈起本月租金与欠款安排。".into(),
            curated_rules: vec![debt_rule.clone()],
            active_card_revision: "v1".into(),
            active_source_ids: vec!["lore:rent".into(), "lore:landlord".into()],
            ..Default::default()
        };
        let out_active = evaluate_world_inference(&active_input);
        assert!(out_active.diagnostic.adopted);

        // 2. Extinguished direct curated rule ID (case-insensitive + trimmed) -> Resolved, suppressed!
        let out_ext_direct = evaluate_world_inference(&WorldInferenceInput {
            extinguished_rule_ids: vec!["  RULE_DEBT_COLLECTION ".into()],
            ..active_input
        });
        assert!(!out_ext_direct.diagnostic.adopted);
        assert!(out_ext_direct.candidate.is_none());
        assert_eq!(
            out_ext_direct.diagnostic.reason_code,
            WorldInferenceReasonCode::Resolved
        );

        // 3. Extinguished `law:` projected World Law matched by bare ID -> Resolved, suppressed!
        let out_ext_law = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_law".into(),
            branch_origin: "b1".into(),
            scene_text: "码头行会开始核验季度税费。".into(),
            curated_rules: vec![world_law_rule],
            active_card_revision: "v1".into(),
            active_source_ids: vec!["lore:guild".into(), "card:main".into()],
            extinguished_rule_ids: vec!["guild_levy".into()],
            ..Default::default()
        });
        assert!(!out_ext_law.diagnostic.adopted);
        assert_eq!(
            out_ext_law.diagnostic.reason_code,
            WorldInferenceReasonCode::Resolved
        );
    }

    #[test]
    fn phase5_ledger_resource_shortage_emits_bounded_cue_without_breaking_delivery_gating() {
        let ledger_shortage = WorldPremiseRecord {
            id: "ledger_shortage:cash".into(),
            source_id: "ledger:cash".into(),
            source_revision: "r1".into(),
            subject_id: Some("ledger:cash".into()),
            kind: WorldPremiseKind::ResourceShortage,
            audience: WorldAudienceScope::Public,
            disclosed_to: vec![],
            place: None,
            entity_ids: vec!["cash".into(), "rent_debt".into()],
            year: None,
            month: None,
            day: None,
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "可用现金余额仅余 500 G（低于警戒线 1,000 G）".into(),
        };

        // 1. Standalone deterministic ledger ResourceShortage emits cleanly within <=120 chars / <=160 tokens.
        let out_standalone = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_short_1".into(),
            branch_origin: "b_ledger".into(),
            records: vec![ledger_shortage.clone()],
            strict_token_budget: Some(WORLD_INFERENCE_MAX_CUE_TOKENS),
            ..Default::default()
        });
        assert!(out_standalone.diagnostic.adopted);
        let cand_standalone = out_standalone.candidate.expect("standalone ledger shortage cue");
        assert!(cand_standalone.cue.contains("500 G"));
        assert!(cand_standalone.cue.chars().count() <= WORLD_INFERENCE_MAX_CUE_CHARS);
        assert!(
            out_standalone.diagnostic.cue_estimated_tokens.unwrap_or(999)
                <= WORLD_INFERENCE_MAX_CUE_TOKENS
        );

        // 2. Paired with an open PublicCommitment sharing context -> Obligation cue!
        let open_rent = WorldPremiseRecord {
            id: "comm_rent".into(),
            source_id: "univ:rent".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::PublicCommitment,
            audience: WorldAudienceScope::Public,
            disclosed_to: vec![],
            place: None,
            entity_ids: vec!["rent_debt".into()],
            year: None,
            month: None,
            day: None,
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "月底前需支付房租 2,000 G".into(),
        };
        let out_paired = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_short_2".into(),
            branch_origin: "b_ledger".into(),
            records: vec![ledger_shortage.clone(), open_rent],
            strict_token_budget: Some(WORLD_INFERENCE_MAX_CUE_TOKENS),
            ..Default::default()
        });
        assert!(out_paired.diagnostic.adopted);
        let cand_paired = out_paired.candidate.expect("paired ledger shortage cue");
        assert_eq!(cand_paired.kind, WorldInferenceKind::Obligation);
        assert!(cand_paired.cue.contains("500 G"));
        assert!(cand_paired.cue.contains("2,000 G"));
        assert!(cand_paired.cue.chars().count() <= WORLD_INFERENCE_MAX_CUE_CHARS);

        // 3. Oversized ledger shortage (> 120 chars) is omitted whole (NEVER truncated).
        let mut oversized = ledger_shortage;
        oversized.text = "库存现金".repeat(40);
        let out_over = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_short_over".into(),
            branch_origin: "b_ledger".into(),
            records: vec![oversized],
            ..Default::default()
        });
        assert!(!out_over.diagnostic.adopted);
        assert_eq!(out_over.diagnostic.reason_code, WorldInferenceReasonCode::OverBudget);

        // 4. Non-ledger third-party ResourceShortage without delivery stays suppressed!
        let third_party = WorldPremiseRecord {
            id: "p_supplier_grain".into(),
            source_id: "mvu_supplier_stock".into(),
            source_revision: "r1".into(),
            subject_id: None,
            kind: WorldPremiseKind::ResourceShortage,
            audience: WorldAudienceScope::Public,
            disclosed_to: vec![],
            place: None,
            entity_ids: vec!["supplier_a".into()],
            year: None,
            month: None,
            day: None,
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text: "供应商库房出现谷物短缺".into(),
        };
        let out_third_party = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n_third".into(),
            branch_origin: "b_ledger".into(),
            records: vec![third_party],
            ..Default::default()
        });
        assert!(!out_third_party.diagnostic.adopted);
        assert!(out_third_party.candidate.is_none());
    }
}
