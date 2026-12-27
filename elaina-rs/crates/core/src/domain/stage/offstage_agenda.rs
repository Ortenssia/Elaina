//! Increment D — Pure Offstage Autonomous Agendas, Story-Time Crossing & Single-Settlement Engine.
//!
//! Enforces the 5-stage offstage lifecycle (`Intent -> Opportunity -> Action -> Outcome -> MessagePropagation`)
//! with strict invariants:
//! 1. Wall-clock duration, chat turn count, and mere mention NEVER advance story time or settle agendas.
//! 2. Vague time labels (e.g. `"傍晚"`) preserve ordering without fabricating exact minutes.
//! 3. Deterministic idempotent single settlement (`agenda_id::trigger_key::branch_anchor`) checked against
//!    `TheaterMindJournal.settled_agenda_keys` and branch-local replayed agenda status.
//! 4. Only rule-backed agendas with explicit executable preconditions satisfied (non-manual-mode,
//!    non-script-owned, non-interrupted, non-irreversible) advance to `Outcome`. Uncertain plans stay
//!    `Intent`/`Deferred`. Departure NEVER auto-implies arrival; intention NEVER auto-implies payment.
//! 5. Direct witnesses (`disclosed_to`) learn the direct outcome; non-participants and returning absent
//!    players learn ONLY observable world consequences (never private offstage dialogue).

use std::cmp::Ordering;
use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::living_mind::{
    replay_mind_journal_for_path, TheaterMindAgenda, TheaterMindAgendaStatus, TheaterMindDelta,
    TheaterMindDeltaOp, TheaterMindJournal,
};
use super::persona_analyzer::normalize_ontology_npc_key;
use super::universal_state::{TheaterAwarenessLevel, TheaterUniversalWorldState};

pub const OFFSTAGE_ENGINE_ORIGIN: &str = "offstage_engine";

fn now_unix_secs() -> u64 {
    chrono::Utc::now().timestamp().max(0) as u64
}

fn push_unique(vec: &mut Vec<String>, item: String) {
    let trimmed = item.trim();
    if trimmed.is_empty() {
        return;
    }
    if !vec.iter().any(|existing| existing == trimmed) {
        vec.push(trimmed.to_string());
    }
}

/// Explicit 5-stage lifecycle for offstage autonomous agendas.
///
/// Each stage is strictly distinct:
/// - `Intent`: actor formed an intention (does NOT imply payment, action, or outcome).
/// - `Opportunity`: a window or cue opened, awaiting executable preconditions.
/// - `Action`: actor departed or started acting (does NOT auto-imply arrival or completion).
/// - `Outcome`: rule-backed executable preconditions satisfied and settled once.
/// - `MessagePropagation`: post-outcome visibility & report transmission boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OffstageLifecycleStage {
    Intent,
    Opportunity,
    Action,
    Outcome,
    MessagePropagation,
}

impl OffstageLifecycleStage {
    pub fn from_agenda_status(status: TheaterMindAgendaStatus) -> Option<Self> {
        match status {
            TheaterMindAgendaStatus::Intent => Some(Self::Intent),
            TheaterMindAgendaStatus::Opportunity => Some(Self::Opportunity),
            TheaterMindAgendaStatus::Action => Some(Self::Action),
            TheaterMindAgendaStatus::Outcome => Some(Self::Outcome),
            TheaterMindAgendaStatus::Deferred | TheaterMindAgendaStatus::Cancelled => None,
        }
    }

    /// Strict forward lifecycle guard: prevents skipping directly from departure/intent
    /// to fabricated outcomes without an explicit settlement rule.
    pub fn can_transition_without_rule(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Intent, Self::Opportunity)
                | (Self::Opportunity, Self::Action)
                | (Self::Outcome, Self::MessagePropagation)
        )
    }
}

/// Reliable domain triggers that may evaluate offstage agendas.
///
/// Wall-clock duration, chat turn count, and mere prose mention are intentionally
/// NOT valid triggers and NEVER appear here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OffstageTriggerKind {
    #[serde(rename_all = "camelCase")]
    StoryTimeCrossed {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        previous_story_time: Option<String>,
        current_story_time: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        elapsed_story_minutes: Option<i64>,
    },
    #[serde(rename_all = "camelCase")]
    NewsDelivered {
        sender: String,
        recipient: String,
        detail: String,
        reliable: bool,
    },
    #[serde(rename_all = "camelCase")]
    ResourceChanged {
        resource_key: String,
        summary: String,
    },
    #[serde(rename_all = "camelCase")]
    SceneReunion {
        actor_ids: Vec<String>,
        location: String,
    },
}

impl OffstageTriggerKind {
    /// Deterministic compact key segment used inside idempotent `settled_key`.
    pub fn trigger_key(&self) -> String {
        match self {
            Self::StoryTimeCrossed {
                current_story_time,
                elapsed_story_minutes,
                ..
            } => {
                let norm_time = current_story_time.trim().to_ascii_lowercase();
                match elapsed_story_minutes {
                    Some(mins) => format!("time:{norm_time}:{mins}m"),
                    None => format!("time:{norm_time}"),
                }
            }
            Self::NewsDelivered {
                sender,
                recipient,
                reliable,
                ..
            } => format!(
                "news:{}:{}:{}",
                sender.trim().to_ascii_lowercase(),
                recipient.trim().to_ascii_lowercase(),
                if *reliable { "rel" } else { "unrel" }
            ),
            Self::ResourceChanged { resource_key, .. } => {
                format!("res:{}", resource_key.trim().to_ascii_lowercase())
            }
            Self::SceneReunion { location, .. } => {
                format!("reunion:{}", location.trim().to_ascii_lowercase())
            }
        }
    }
}

/// Evaluation input for `evaluate_offstage_agendas`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OffstageEvaluationContext {
    pub node_id: String,
    #[serde(default)]
    pub manual_world_state_mode: bool,
    #[serde(default)]
    pub script_owned_keys: Vec<String>,
    #[serde(default)]
    pub triggers: Vec<OffstageTriggerKind>,
    #[serde(default)]
    pub present_actor_ids: Vec<String>,
    #[serde(default)]
    pub player_present: bool,
    #[serde(default)]
    pub interrupted_agenda_ids: Vec<String>,
}

/// Options for runtime universal-world-state offstage evaluation hooks.
#[derive(Debug, Clone, Default)]
pub struct OffstageNodeEvaluationOptions {
    pub previous_state: Option<TheaterUniversalWorldState>,
    pub script_owned_keys: Vec<String>,
    pub interrupted_agenda_ids: Vec<String>,
    pub extra_triggers: Vec<OffstageTriggerKind>,
    pub player_present_override: Option<bool>,
}

/// Stage-5 message & consequence propagation boundary for a settled offstage agenda.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OffstagePropagationRecord {
    pub agenda_id: String,
    pub outcome_ref: String,
    /// Actors who directly participated / witnessed the offstage event.
    #[serde(default)]
    pub direct_witnesses: Vec<String>,
    /// What direct witnesses know (never exposed to absent non-participants).
    pub direct_witness_summary: String,
    /// Observable world/physical consequence visible to non-participants & returning players.
    pub observable_consequence: String,
    /// Private offstage details/dialogue explicitly withheld from non-witnesses.
    pub private_detail_withheld: bool,
}

/// Observable physical world change emitted by a settled offstage agenda.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OffstageVisibleConsequence {
    pub agenda_id: String,
    pub settled_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location_hint: Option<String>,
    pub observable_summary: String,
    #[serde(default)]
    pub direct_witnesses: Vec<String>,
}

/// Record of an agenda that legitimately advanced to `Outcome` and settled once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OffstageSettledAgenda {
    pub agenda_id: String,
    pub owner_id: String,
    pub status: TheaterMindAgendaStatus,
    pub stage: OffstageLifecycleStage,
    pub settled_key: String,
    pub outcome_ref: String,
    pub trigger_key: String,
    pub visible_consequence: String,
    #[serde(default)]
    pub direct_witnesses: Vec<String>,
    pub propagation: OffstagePropagationRecord,
}

/// Record of an agenda cleanly interrupted before deadline (e.g. player intervention).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OffstageInterruptedAgenda {
    pub agenda_id: String,
    pub owner_id: String,
    pub status: TheaterMindAgendaStatus,
    pub settled_key: String,
    pub reason: String,
}

/// Record of an agenda intentionally NOT settled during evaluation, with audit reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OffstageDeferredAgenda {
    pub agenda_id: String,
    pub owner_id: String,
    pub current_status: TheaterMindAgendaStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<OffstageLifecycleStage>,
    pub reason: String,
}

/// Stage-5 record of an explicit news/report delivery trigger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OffstageNewsPropagation {
    pub sender: String,
    pub recipient: String,
    pub transmitted_detail: String,
    pub reliable: bool,
    pub recorded_for_actor_id: Option<String>,
}

/// Complete deterministic report returned by `evaluate_offstage_agendas`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OffstageSettlementReport {
    pub node_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped_reason: Option<String>,
    #[serde(default)]
    pub settled: Vec<OffstageSettledAgenda>,
    #[serde(default)]
    pub interrupted: Vec<OffstageInterruptedAgenda>,
    #[serde(default)]
    pub deferred: Vec<OffstageDeferredAgenda>,
    #[serde(default)]
    pub visible_consequences: Vec<OffstageVisibleConsequence>,
    #[serde(default)]
    pub news_propagations: Vec<OffstageNewsPropagation>,
    #[serde(default)]
    pub emitted_deltas: Vec<TheaterMindDelta>,
}

impl OffstageSettlementReport {
    /// Return ONLY the knowledge legally visible to `actor_id` (or `"player"`).
    ///
    /// - Direct witnesses receive `direct_witness_summary`.
    /// - Non-participants / absent players receive ONLY `observable_consequence`
    ///   (NEVER private offstage dialogue or private witness summaries).
    pub fn knowledge_for_audience(&self, actor_id: &str) -> Vec<String> {
        let target_key = normalize_ontology_npc_key(actor_id);
        let mut out = Vec::new();
        for settled in &self.settled {
            let is_witness = !target_key.is_empty()
                && settled
                    .direct_witnesses
                    .iter()
                    .any(|w| normalize_ontology_npc_key(w) == target_key);
            if is_witness {
                push_unique(&mut out, settled.propagation.direct_witness_summary.clone());
            } else {
                push_unique(&mut out, settled.propagation.observable_consequence.clone());
            }
        }
        out
    }
}

// ── Story-Time Representation, Ordering & Exact Delta Calculation ─────────────

/// Parsed story-time point that strictly separates concrete clock minutes from
/// vague narrative periods (so vague labels NEVER fabricate exact minutes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoryTimePoint {
    Concrete {
        day_index: Option<i64>,
        relative_day_offset: i64,
        minutes_of_day: i64,
    },
    Vague {
        day_index: Option<i64>,
        relative_day_offset: i64,
        period_rank: u8,
        label: String,
    },
    Unparsed(String),
}

impl StoryTimePoint {
    pub fn is_vague(&self) -> bool {
        matches!(self, Self::Vague { .. })
    }

    pub fn exact_minutes_of_day(&self) -> Option<i64> {
        match self {
            Self::Concrete { minutes_of_day, .. } => Some(*minutes_of_day),
            _ => None,
        }
    }

    fn approx_period_rank(&self) -> Option<u8> {
        match self {
            Self::Vague { period_rank, .. } => Some(*period_rank),
            Self::Concrete { minutes_of_day, .. } => Some(match *minutes_of_day {
                0..=299 => 0,     // 凌晨
                300..=479 => 1,   // 清晨
                480..=689 => 2,   // 上午
                690..=809 => 3,   // 中午
                810..=1019 => 4,  // 下午
                1020..=1139 => 5, // 傍晚/黄昏
                1140..=1349 => 6, // 夜晚
                _ => 7,           // 深夜
            }),
            Self::Unparsed(_) => None,
        }
    }
}

/// Comparison result between two story-time labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoryTimeComparison {
    pub ordering: Option<Ordering>,
    /// Populated ONLY when both endpoints carry concrete clock times.
    /// Always `None` when either endpoint is a vague label such as `"傍晚"`.
    pub exact_minutes: Option<i64>,
    pub has_vague_endpoint: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoryDeadline {
    ExactTime(StoryTimePoint),
    RelativeMinutes(i64),
    Vague(String),
}

fn parse_day_prefix(raw: &str) -> (Option<i64>, i64) {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();

    // Relative day words: 次日 / 翌日 / 明天 / 明日 / next day / tomorrow
    if trimmed.contains("次日")
        || trimmed.contains("翌日")
        || trimmed.contains("明天")
        || trimmed.contains("明日")
        || lower.contains("next day")
        || lower.contains("tomorrow")
    {
        return (None, 1);
    }
    if trimmed.contains("后天") || trimmed.contains("后日") {
        return (None, 2);
    }

    // "第N天" / "第N日"
    if let Some(pos) = trimmed.find('第') {
        let rest = &trimmed[pos + '第'.len_utf8()..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            if let Ok(day) = digits.parse::<i64>() {
                let after = &rest[digits.len()..];
                if after.starts_with('天') || after.starts_with('日') {
                    return (Some(day), 0);
                }
            }
        }
        // Handle Chinese day numbers 第[一二三四五六七八九十]天
        let mut chars = rest.chars();
        if let (Some(num_ch), Some(unit)) = (chars.next(), chars.next()) {
            if unit == '天' || unit == '日' {
                if let Some(d) = zh_small_num(num_ch) {
                    return (Some(d), 0);
                }
            }
        }
    }

    // "Day N" / "day_N" / "D1 "
    if let Some(pos) = lower.find("day") {
        let rest = lower[pos + 3..].trim_start_matches(|c: char| c == ' ' || c == '_' || c == '-');
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            if let Ok(day) = digits.parse::<i64>() {
                return (Some(day), 0);
            }
        }
    }

    (None, 0)
}

fn zh_small_num(ch: char) -> Option<i64> {
    match ch {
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
        '十' => Some(10),
        _ => None,
    }
}

fn parse_vague_period_rank(raw: &str) -> Option<u8> {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.contains("凌晨") || lower.contains("dawn") || lower.contains("early morning") {
        return Some(0);
    }
    if trimmed.contains("清晨")
        || trimmed.contains("早晨")
        || trimmed.contains("早上")
        || lower.contains("morning")
    {
        return Some(1);
    }
    if trimmed.contains("上午") || lower.contains("forenoon") {
        return Some(2);
    }
    if trimmed.contains("中午")
        || trimmed.contains("正午")
        || lower.contains("noon")
        || lower.contains("midday")
    {
        return Some(3);
    }
    if trimmed.contains("下午") || trimmed.contains("午后") || lower.contains("afternoon") {
        return Some(4);
    }
    if trimmed.contains("傍晚")
        || trimmed.contains("黄昏")
        || trimmed.contains("日落")
        || trimmed.contains("薄暮")
        || lower.contains("dusk")
        || lower.contains("evening")
    {
        return Some(5);
    }
    if trimmed.contains("深夜")
        || trimmed.contains("半夜")
        || trimmed.contains("子夜")
        || lower.contains("late night")
        || lower.contains("midnight")
    {
        return Some(7);
    }
    if trimmed.contains("夜晚")
        || trimmed.contains("晚上")
        || trimmed.contains("入夜")
        || trimmed.contains("夜里")
        || lower.contains("night")
    {
        return Some(6);
    }
    None
}

fn parse_concrete_clock_minutes(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();

    // 1. HH:MM or H:MM (including full-width colon '：')
    let normalized_colon = trimmed.replace('：', ":");
    for token in normalized_colon.split(|c: char| c.is_whitespace() || c == ',' || c == '，') {
        if let Some((h_str, m_str)) = token.split_once(':') {
            let h_digits: String = h_str
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            let m_digits: String = m_str.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !h_digits.is_empty() && m_digits.len() == 2 {
                if let (Ok(mut h), Ok(m)) = (h_digits.parse::<i64>(), m_digits.parse::<i64>()) {
                    if (0..=24).contains(&h) && (0..60).contains(&m) {
                        if (lower.contains("pm") || trimmed.contains("下午") || trimmed.contains("晚上"))
                            && h < 12
                        {
                            h += 12;
                        }
                        return Some(h * 60 + m);
                    }
                }
            }
        }
    }

    // 2. Chinese explicit hour/minute: e.g. "18点", "18点30分", "晚上8点", "下午6点半", "18时15分"
    for marker in ['点', '时'] {
        if let Some(pos) = trimmed.find(marker) {
            let before = &trimmed[..pos];
            let after = &trimmed[pos + marker.len_utf8()..];
            let h_digits: String = before
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            let parsed_hour = if !h_digits.is_empty() {
                h_digits.parse::<i64>().ok()
            } else {
                before.chars().last().and_then(zh_small_num)
            };
            if let Some(mut h) = parsed_hour {
                if (0..=24).contains(&h) {
                    if (trimmed.contains("下午")
                        || trimmed.contains("傍晚")
                        || trimmed.contains("晚上")
                        || trimmed.contains("夜"))
                        && h < 12
                    {
                        h += 12;
                    }
                    let m = if after.starts_with('半') {
                        30
                    } else {
                        let m_digits: String =
                            after.chars().take_while(|c| c.is_ascii_digit()).collect();
                        if !m_digits.is_empty() {
                            m_digits.parse::<i64>().unwrap_or(0).clamp(0, 59)
                        } else {
                            0
                        }
                    };
                    return Some(h * 60 + m);
                }
            }
        }
    }

    None
}

/// Parse a story-time label into concrete minutes or an ordered vague period.
/// Vague labels like `"傍晚"` ALWAYS return `StoryTimePoint::Vague` (NEVER fabricated minutes).
pub fn parse_story_time_label(label: &str) -> StoryTimePoint {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return StoryTimePoint::Unparsed(String::new());
    }
    let (day_index, relative_day_offset) = parse_day_prefix(trimmed);
    if let Some(minutes_of_day) = parse_concrete_clock_minutes(trimmed) {
        return StoryTimePoint::Concrete {
            day_index,
            relative_day_offset,
            minutes_of_day,
        };
    }
    if let Some(period_rank) = parse_vague_period_rank(trimmed) {
        return StoryTimePoint::Vague {
            day_index,
            relative_day_offset,
            period_rank,
            label: trimmed.to_string(),
        };
    }
    StoryTimePoint::Unparsed(trimmed.to_string())
}

/// Compare two story-time labels.
///
/// - Concrete vs Concrete -> exact minute delta AND ordering.
/// - Vague vs Vague (or mixed) -> preserves ordering when comparable, but `exact_minutes`
///   is strictly `None` (ZERO fabricated minutes!).
pub fn compare_story_time_labels(prev: &str, curr: &str) -> StoryTimeComparison {
    let p = parse_story_time_label(prev);
    let c = parse_story_time_label(curr);

    match (&p, &c) {
        (
            StoryTimePoint::Concrete {
                day_index: pd,
                relative_day_offset: pro,
                minutes_of_day: pm,
            },
            StoryTimePoint::Concrete {
                day_index: cd,
                relative_day_offset: cro,
                minutes_of_day: cm,
            },
        ) => {
            let day_diff = match (pd, cd) {
                (Some(a), Some(b)) => b - a,
                _ => cro - pro,
            };
            let delta = day_diff * 1440 + (*cm - *pm);
            let ord = if delta > 0 {
                Ordering::Less
            } else if delta < 0 {
                Ordering::Greater
            } else {
                Ordering::Equal
            };
            StoryTimeComparison {
                ordering: Some(ord),
                exact_minutes: Some(delta),
                has_vague_endpoint: false,
            }
        }
        _ => {
            let has_vague = p.is_vague() || c.is_vague();
            let (pd, pro) = match &p {
                StoryTimePoint::Concrete {
                    day_index,
                    relative_day_offset,
                    ..
                }
                | StoryTimePoint::Vague {
                    day_index,
                    relative_day_offset,
                    ..
                } => (*day_index, *relative_day_offset),
                StoryTimePoint::Unparsed(_) => (None, 0),
            };
            let (cd, cro) = match &c {
                StoryTimePoint::Concrete {
                    day_index,
                    relative_day_offset,
                    ..
                }
                | StoryTimePoint::Vague {
                    day_index,
                    relative_day_offset,
                    ..
                } => (*day_index, *relative_day_offset),
                StoryTimePoint::Unparsed(_) => (None, 0),
            };
            let day_diff = match (pd, cd) {
                (Some(a), Some(b)) => b - a,
                _ => cro - pro,
            };
            let ordering = if day_diff > 0 {
                Some(Ordering::Less)
            } else if day_diff < 0 {
                Some(Ordering::Greater)
            } else if let (Some(pr), Some(cr)) = (p.approx_period_rank(), c.approx_period_rank()) {
                Some(pr.cmp(&cr))
            } else {
                None
            };
            StoryTimeComparison {
                ordering,
                exact_minutes: None,
                has_vague_endpoint: has_vague,
            }
        }
    }
}

/// Parse a relative story duration string (e.g. `"2小时"`, `"两小时"`, `"120分钟"`, `"2h"`, `"1小时30分"`, `"半小时"`).
pub fn parse_duration_minutes(spec: &str) -> Option<i64> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();

    // Exact Chinese half-hour / quarter-hour shortcuts
    if trimmed == "半小时" || trimmed == "半个小时" {
        return Some(30);
    }
    if trimmed == "一刻钟" {
        return Some(15);
    }

    let mut total_minutes: i64 = 0;
    let mut matched_any = false;

    // Parse hours: "<num>小时" / "<num>个小时" / "<num>h" / "<num>hr" / "<num>hours"
    for marker in ["个小时", "小时", "hours", "hour", "hrs", "hr", "h"] {
        if let Some(pos) = lower.find(marker) {
            let before = &trimmed[..pos];
            // Ensure ASCII "h" isn't part of a word like "the"
            if marker.is_ascii()
                && before
                    .chars()
                    .last()
                    .is_some_and(|c| c.is_ascii_alphabetic())
            {
                continue;
            }
            let digits: String = before
                .trim_end()
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            let hours = if !digits.is_empty() {
                digits.parse::<i64>().ok()
            } else {
                before.trim_end().chars().last().and_then(zh_small_num)
            };
            if let Some(h) = hours {
                total_minutes += h * 60;
                matched_any = true;
                break;
            }
        }
    }

    // Parse minutes: "<num>分钟" / "<num>分" / "<num>min" / "<num>mins" / "<num>minutes" / "<num>m"
    for marker in ["分钟", "minutes", "minute", "mins", "min", "分", "m"] {
        if let Some(pos) = lower.find(marker) {
            let before = &trimmed[..pos];
            if marker.is_ascii()
                && before
                    .chars()
                    .last()
                    .is_some_and(|c| c.is_ascii_alphabetic())
            {
                continue;
            }
            let digits: String = before
                .trim_end()
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            let mins = if !digits.is_empty() {
                digits.parse::<i64>().ok()
            } else {
                before.trim_end().chars().last().and_then(zh_small_num)
            };
            if let Some(m) = mins {
                total_minutes += m;
                matched_any = true;
                break;
            }
        }
    }

    if matched_any && total_minutes > 0 {
        Some(total_minutes)
    } else {
        None
    }
}

/// Parse an agenda's `story_deadline` / `time_window` into an exact clock, concrete duration, or vague label.
pub fn parse_story_deadline(raw: &str) -> StoryDeadline {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("after:")
        .or_else(|| trimmed.strip_prefix("at:"))
        .or_else(|| trimmed.strip_prefix("in:"))
        .or_else(|| trimmed.strip_prefix("elapsed>="))
        .unwrap_or(trimmed)
        .trim();

    if let Some(mins) = parse_duration_minutes(stripped) {
        return StoryDeadline::RelativeMinutes(mins);
    }
    let parsed_time = parse_story_time_label(stripped);
    if matches!(parsed_time, StoryTimePoint::Concrete { .. }) {
        return StoryDeadline::ExactTime(parsed_time);
    }
    StoryDeadline::Vague(trimmed.to_string())
}

/// Deterministic single-settlement key: `agenda_id::trigger_key::branch_anchor`.
pub fn compute_settled_agenda_key(
    agenda_id: &str,
    trigger_key: &str,
    branch_anchor: &str,
) -> String {
    format!(
        "{}::{}::{}",
        agenda_id.trim(),
        trigger_key.trim(),
        branch_anchor.trim()
    )
}

fn is_script_owned_authority(authority: &str) -> bool {
    let lower = authority.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "script" | "author_script" | "card_script" | "script_owned" | "tavern_script"
    ) || lower.starts_with("script:")
        || lower.starts_with("script_owned:")
}

fn is_uncertain_authority(authority: &str) -> bool {
    let lower = authority.trim().to_ascii_lowercase();
    lower.is_empty()
        || matches!(
            lower.as_str(),
            "uncertain"
                | "speculative"
                | "hypothesis"
                | "rumor"
                | "intent_only"
                | "player_dependent"
                | "unconfirmed"
        )
}

fn is_rule_backed_authority(authority: &str) -> bool {
    let lower = authority.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "world_rule"
            | "author_rule"
            | "routine"
            | "schedule"
            | "npc_routine"
            | "npc_transaction"
            | "commitment_rule"
            | "shop_schedule"
            | "world_clock"
    ) || lower.starts_with("rule:")
}

fn is_major_irreversible_agenda(agenda: &TheaterMindAgenda) -> bool {
    let auth_lower = agenda.authority.trim().to_ascii_lowercase();
    if auth_lower == "author_confirmed_irreversible" {
        return false;
    }
    if auth_lower.contains("irreversible") {
        return true;
    }
    for pre in &agenda.preconditions {
        let p = pre.trim().to_ascii_lowercase();
        if p == "irreversible"
            || p == "major_irreversible"
            || p == "rule:irreversible"
            || p.starts_with("irreversible:")
        {
            return true;
        }
    }
    let intent = agenda.intent.as_str();
    let intent_lower = intent.to_ascii_lowercase();
    intent.contains("永久死亡")
        || intent.contains("彻底毁灭")
        || intent.contains("不可逆")
        || intent_lower.contains("permanent_death")
        || intent_lower.contains("irreversible")
}

fn is_departure_without_arrival(agenda: &TheaterMindAgenda) -> bool {
    agenda.preconditions.iter().any(|p| {
        let low = p.trim().to_ascii_lowercase();
        low == "departure_only" || low == "in_transit" || low == "rule:departure_only"
    })
}

fn is_script_owned_by_context(
    agenda: &TheaterMindAgenda,
    trigger_key: Option<&str>,
    settled_key: Option<&str>,
    script_owned_keys: &[String],
) -> bool {
    if is_script_owned_authority(&agenda.authority) {
        return true;
    }
    for key in script_owned_keys {
        let k = key.trim();
        if k.is_empty() {
            continue;
        }
        if k.eq_ignore_ascii_case(&agenda.id) || k.eq_ignore_ascii_case(&agenda.authority) {
            return true;
        }
        if let Some(sk) = settled_key {
            if k.eq_ignore_ascii_case(sk) {
                return true;
            }
        }
        if let Some(tk) = trigger_key {
            let pair = format!("{}::{}", agenda.id.trim(), tk.trim());
            if k.eq_ignore_ascii_case(&pair) {
                return true;
            }
        }
        if let Some(existing_sk) = agenda.settled_key.as_deref() {
            if k.eq_ignore_ascii_case(existing_sk) {
                return true;
            }
        }
    }
    false
}

fn extract_meta_value(preconditions: &[String], prefixes: &[&str]) -> Option<String> {
    for pre in preconditions {
        let trimmed = pre.trim();
        for prefix in prefixes {
            if let Some(rest) = trimmed.strip_prefix(prefix) {
                let val = rest.trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

fn extract_visible_consequence(agenda: &TheaterMindAgenda) -> String {
    if let Some(explicit) =
        extract_meta_value(&agenda.preconditions, &["observable:", "consequence:"])
    {
        return explicit;
    }
    // Safe fallback: never copy raw private/dialogue annotations into observable output.
    format!("可观察到与「{}」相关的场景状态变化", agenda.id)
}

fn extract_direct_witness_summary(agenda: &TheaterMindAgenda) -> String {
    if let Some(explicit) =
        extract_meta_value(&agenda.preconditions, &["witness_summary:", "outcome_summary:"])
    {
        return explicit;
    }
    agenda.intent.trim().to_string()
}

fn extract_direct_witnesses(agenda: &TheaterMindAgenda, player_present: bool) -> Vec<String> {
    let mut witnesses = Vec::new();
    push_unique(&mut witnesses, agenda.owner_id.clone());
    for t in &agenda.target_ids {
        let low = t.trim().to_ascii_lowercase();
        if !low.starts_with("loc:") && !low.starts_with("loc_") {
            push_unique(&mut witnesses, t.clone());
        }
    }
    for pre in &agenda.preconditions {
        if let Some(w) = pre.trim().strip_prefix("witness:") {
            push_unique(&mut witnesses, w.to_string());
        }
    }
    for existing in &agenda.disclosed_to {
        push_unique(&mut witnesses, existing.clone());
    }
    if !player_present {
        witnesses.retain(|w| {
            let k = normalize_ontology_npc_key(w);
            !matches!(k.as_str(), "player" | "user" | "{{user}}" | "玩家")
        });
    }
    witnesses
}

fn is_metadata_precondition(pre: &str) -> bool {
    let low = pre.trim().to_ascii_lowercase();
    low.starts_with("observable:")
        || low.starts_with("consequence:")
        || low.starts_with("location:")
        || low.starts_with("witness:")
        || low.starts_with("witness_summary:")
        || low.starts_with("outcome_summary:")
        || low.starts_with("private:")
        || low.starts_with("dialogue:")
}

enum PreconditionEval {
    Satisfied { trigger_key: String },
    Deferred { reason: &'static str },
}

fn story_time_trigger_crosses_deadline(
    trigger: &OffstageTriggerKind,
    deadline: &StoryDeadline,
) -> Result<bool, &'static str> {
    let OffstageTriggerKind::StoryTimeCrossed {
        previous_story_time,
        current_story_time,
        elapsed_story_minutes,
    } = trigger
    else {
        return Ok(false);
    };

    let curr_parsed = parse_story_time_label(current_story_time);
    let computed_comparison = previous_story_time
        .as_deref()
        .map(|prev| compare_story_time_labels(prev, current_story_time));

    match deadline {
        StoryDeadline::Vague(_) => Err("vague_time_no_exact_minutes"),
        StoryDeadline::RelativeMinutes(required) => {
            let effective_elapsed = match (
                computed_comparison.and_then(|c| c.exact_minutes),
                *elapsed_story_minutes,
            ) {
                (Some(calc), Some(given)) => Some(calc.min(given)),
                (Some(calc), None) => Some(calc),
                (None, Some(given)) => Some(given),
                (None, None) => None,
            };
            match effective_elapsed {
                Some(elapsed) if elapsed >= *required => Ok(true),
                Some(_) => Err("deadline_not_crossed"),
                None => {
                    if curr_parsed.is_vague()
                        || computed_comparison.is_some_and(|c| c.has_vague_endpoint)
                    {
                        Err("vague_time_no_exact_minutes")
                    } else {
                        Err("deadline_not_crossed")
                    }
                }
            }
        }
        StoryDeadline::ExactTime(target_pt) => {
            if curr_parsed.is_vague() {
                return Err("vague_time_no_exact_minutes");
            }
            let StoryTimePoint::Concrete {
                day_index: td,
                relative_day_offset: tro,
                minutes_of_day: tm,
            } = target_pt
            else {
                return Err("vague_time_no_exact_minutes");
            };
            let StoryTimePoint::Concrete {
                day_index: cd,
                relative_day_offset: cro,
                minutes_of_day: cm,
            } = curr_parsed
            else {
                return Err("deadline_not_crossed");
            };
            let day_cmp = match (cd, *td) {
                (Some(a), Some(b)) => a.cmp(&b),
                _ => cro.cmp(tro),
            };
            let reached = match day_cmp {
                Ordering::Greater => true,
                Ordering::Less => false,
                Ordering::Equal => cm >= *tm,
            };
            // Ensure time did not move backwards compared to previous_story_time.
            let moved_backward = computed_comparison
                .and_then(|c| c.exact_minutes)
                .is_some_and(|delta| delta < 0);
            if reached && !moved_backward {
                Ok(true)
            } else {
                Err("deadline_not_crossed")
            }
        }
    }
}

fn evaluate_agenda_preconditions(
    agenda: &TheaterMindAgenda,
    ctx: &OffstageEvaluationContext,
) -> PreconditionEval {
    // 1. Explicit departure-only / in-transit agendas NEVER jump to Outcome by inference.
    if is_departure_without_arrival(agenda) {
        return PreconditionEval::Deferred {
            reason: "departure_does_not_imply_arrival",
        };
    }

    // 2. Uncertain / speculative plans without executable authority stay Intent/Deferred.
    if is_uncertain_authority(&agenda.authority) {
        return PreconditionEval::Deferred {
            reason: "uncertain_plan",
        };
    }

    let executable_rules: Vec<&str> = agenda
        .preconditions
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && !is_metadata_precondition(s))
        .collect();

    let has_deadline = agenda
        .story_deadline
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());

    // Must have rule-backed authority or explicit `rule:` preconditions.
    let has_explicit_rule_tag = executable_rules
        .iter()
        .any(|r| r.to_ascii_lowercase().starts_with("rule:"));
    if !is_rule_backed_authority(&agenda.authority) && !has_explicit_rule_tag {
        return PreconditionEval::Deferred {
            reason: "uncertain_plan",
        };
    }
    if executable_rules.is_empty() && !has_deadline {
        return PreconditionEval::Deferred {
            reason: "uncertain_plan",
        };
    }

    // Reject natural-language uncertain preconditions (e.g. "可能...", "也许...", "uncertain").
    for rule in &executable_rules {
        let low = rule.to_ascii_lowercase();
        if low.contains("uncertain")
            || low.contains("maybe")
            || low.contains("speculative")
            || rule.contains("可能")
            || rule.contains("也许")
            || rule.contains("或许")
            || rule.contains("待定")
        {
            return PreconditionEval::Deferred {
                reason: "uncertain_plan",
            };
        }
    }

    // If an agenda is in `Action` stage (e.g. actor departed) and has no explicit arrival/completion rule,
    // never infer arrival from departure.
    if agenda.status == TheaterMindAgendaStatus::Action {
        let has_completion_rule = executable_rules.iter().any(|r| {
            let low = r.to_ascii_lowercase();
            low.starts_with("rule:arrival_confirmed")
                || low.starts_with("rule:action_completed")
                || low.starts_with("rule:story_time_deadline")
                || low.starts_with("rule:scene_reunion")
                || low.starts_with("rule:resource_changed")
        });
        if !has_completion_rule {
            return PreconditionEval::Deferred {
                reason: "departure_does_not_imply_arrival",
            };
        }
    }

    let mut matched_trigger_key: Option<String> = None;

    // 3. Evaluate concrete story_deadline if present.
    if let Some(raw_deadline) = agenda
        .story_deadline
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let parsed_deadline = parse_story_deadline(raw_deadline);
        let mut last_err = "no_story_time_trigger";
        let mut crossed_key = None;
        for trigger in &ctx.triggers {
            if matches!(trigger, OffstageTriggerKind::StoryTimeCrossed { .. }) {
                match story_time_trigger_crosses_deadline(trigger, &parsed_deadline) {
                    Ok(true) => {
                        crossed_key = Some(trigger.trigger_key());
                        break;
                    }
                    Ok(false) => {}
                    Err(code) => last_err = code,
                }
            }
        }
        match crossed_key {
            Some(tk) => matched_trigger_key = Some(tk),
            None => return PreconditionEval::Deferred { reason: last_err },
        }
    }

    // 4. Evaluate each executable rule precondition.
    for rule in &executable_rules {
        let low = rule.to_ascii_lowercase();
        if low == "rule:story_time_deadline"
            || low == "story_time_crossed"
            || low == "deadline_crossed"
        {
            if matched_trigger_key.is_none() {
                // Deadline rule requires a concrete StoryTimeCrossed trigger with positive elapsed minutes.
                let mut saw_vague = false;
                let mut found = None;
                for trigger in &ctx.triggers {
                    if let OffstageTriggerKind::StoryTimeCrossed {
                        previous_story_time,
                        current_story_time,
                        elapsed_story_minutes,
                    } = trigger
                    {
                        let cmp = previous_story_time
                            .as_deref()
                            .map(|p| compare_story_time_labels(p, current_story_time));
                        let mins = cmp.and_then(|c| c.exact_minutes).or(*elapsed_story_minutes);
                        if mins.is_some_and(|m| m > 0) {
                            found = Some(trigger.trigger_key());
                            break;
                        }
                        if parse_story_time_label(current_story_time).is_vague()
                            || cmp.is_some_and(|c| c.has_vague_endpoint)
                        {
                            saw_vague = true;
                        }
                    }
                }
                match found {
                    Some(tk) => matched_trigger_key = Some(tk),
                    None => {
                        return PreconditionEval::Deferred {
                            reason: if saw_vague {
                                "vague_time_no_exact_minutes"
                            } else {
                                "deadline_not_crossed"
                            },
                        };
                    }
                }
            }
        } else if low == "rule:player_absent" || low == "player_absent" || low == "offstage_only" {
            if ctx.player_present {
                return PreconditionEval::Deferred {
                    reason: "player_present_blocks_offstage",
                };
            }
        } else if let Some(req_actor) = low.strip_prefix("rule:actor_present:") {
            let req_key = normalize_ontology_npc_key(req_actor);
            let present_match = ctx
                .present_actor_ids
                .iter()
                .any(|a| normalize_ontology_npc_key(a) == req_key)
                || ctx.triggers.iter().any(|t| match t {
                    OffstageTriggerKind::SceneReunion { actor_ids, .. } => actor_ids
                        .iter()
                        .any(|a| normalize_ontology_npc_key(a) == req_key),
                    _ => false,
                });
            if !present_match {
                return PreconditionEval::Deferred {
                    reason: "required_actor_not_present",
                };
            }
        } else if low == "rule:news_delivered" || low.starts_with("rule:news_delivered:") {
            let keyword = rule
                .split_once(':')
                .and_then(|(_, rest)| rest.split_once(':'))
                .map(|(_, kw)| kw.trim())
                .unwrap_or("");
            let mut saw_unreliable = false;
            let mut found = None;
            for trigger in &ctx.triggers {
                if let OffstageTriggerKind::NewsDelivered {
                    recipient,
                    detail,
                    reliable,
                    ..
                } = trigger
                {
                    let recipient_ok = normalize_ontology_npc_key(recipient)
                        == normalize_ontology_npc_key(&agenda.owner_id)
                        || agenda
                            .target_ids
                            .iter()
                            .any(|t| normalize_ontology_npc_key(t) == normalize_ontology_npc_key(recipient));
                    let kw_ok = keyword.is_empty()
                        || detail
                            .to_ascii_lowercase()
                            .contains(&keyword.to_ascii_lowercase());
                    if recipient_ok && kw_ok {
                        if *reliable {
                            found = Some(trigger.trigger_key());
                            break;
                        } else {
                            saw_unreliable = true;
                        }
                    }
                }
            }
            match found {
                Some(tk) => {
                    if matched_trigger_key.is_none() {
                        matched_trigger_key = Some(tk);
                    }
                }
                None => {
                    return PreconditionEval::Deferred {
                        reason: if saw_unreliable {
                            "unreliable_news_only"
                        } else {
                            "precondition_unmet"
                        },
                    };
                }
            }
        } else if low == "rule:resource_changed" || low.starts_with("rule:resource_changed:") {
            let expected_key = rule
                .split_once(':')
                .and_then(|(_, rest)| rest.split_once(':'))
                .map(|(_, k)| k.trim())
                .unwrap_or("");
            let found = ctx.triggers.iter().find_map(|t| match t {
                OffstageTriggerKind::ResourceChanged { resource_key, .. }
                    if expected_key.is_empty()
                        || resource_key.trim().eq_ignore_ascii_case(expected_key) =>
                {
                    Some(t.trigger_key())
                }
                _ => None,
            });
            match found {
                Some(tk) => {
                    if matched_trigger_key.is_none() {
                        matched_trigger_key = Some(tk);
                    }
                }
                None => {
                    return PreconditionEval::Deferred {
                        reason: "precondition_unmet",
                    };
                }
            }
        } else if low == "rule:scene_reunion"
            || low.starts_with("rule:scene_reunion:")
            || low == "rule:arrival_confirmed"
        {
            let expected_loc = rule
                .split_once(':')
                .and_then(|(_, rest)| rest.split_once(':'))
                .map(|(_, l)| l.trim())
                .unwrap_or("");
            let found = ctx.triggers.iter().find_map(|t| match t {
                OffstageTriggerKind::SceneReunion {
                    actor_ids,
                    location,
                } => {
                    let loc_ok = expected_loc.is_empty()
                        || location.trim().eq_ignore_ascii_case(expected_loc);
                    let actor_ok = actor_ids.is_empty()
                        || actor_ids.iter().any(|a| {
                            normalize_ontology_npc_key(a)
                                == normalize_ontology_npc_key(&agenda.owner_id)
                        });
                    (loc_ok && actor_ok).then(|| t.trigger_key())
                }
                _ => None,
            });
            match found {
                Some(tk) => {
                    if matched_trigger_key.is_none() {
                        matched_trigger_key = Some(tk);
                    }
                }
                None => {
                    return PreconditionEval::Deferred {
                        reason: if low == "rule:arrival_confirmed" {
                            "departure_does_not_imply_arrival"
                        } else {
                            "precondition_unmet"
                        },
                    };
                }
            }
        } else if low == "rule:routine_schedule"
            || low == "rule:debt_settlement"
            || low == "rule:shop_close"
            || low == "rule:npc_transaction"
        {
            // Explicit routine/transaction marker; still requires a concrete trigger (e.g. deadline/resource/reunion).
            continue;
        } else {
            // Unknown free-text precondition -> conservative non-settlement!
            return PreconditionEval::Deferred {
                reason: "uncertain_plan",
            };
        }
    }

    match matched_trigger_key {
        Some(trigger_key) => PreconditionEval::Satisfied { trigger_key },
        None => PreconditionEval::Deferred {
            reason: "no_matching_trigger",
        },
    }
}

/// Evaluate offstage autonomous agendas on the active branch (`ancestor_node_ids`).
///
/// Guarantees:
/// - `manual_world_state_mode == true` -> immediate no-op with `skipped_reason = Some("manual_mode")`.
/// - Script-owned agendas (`authority` script-owned or matching `script_owned_keys`) -> never settled.
/// - Interrupted agendas (`interrupted_agenda_ids`) -> cleanly cancelled on this branch only;
///   sibling branches remain unaffected.
/// - Single idempotent settlement checked against `journal.settled_agenda_keys` and branch replay.
/// - Direct witnesses receive witness beliefs (`disclosed_to`); non-participants receive ONLY
///   observable consequences.
pub fn evaluate_offstage_agendas(
    journal: &mut TheaterMindJournal,
    ancestor_node_ids: &[String],
    ctx: &OffstageEvaluationContext,
) -> OffstageSettlementReport {
    let mut report = OffstageSettlementReport {
        node_id: ctx.node_id.clone(),
        ..Default::default()
    };

    // Guard 1: Manual world-state mode -> NEVER auto-settle.
    if ctx.manual_world_state_mode {
        report.skipped_reason = Some("manual_mode".into());
        return report;
    }

    if ctx.node_id.trim().is_empty() {
        report.skipped_reason = Some("missing_node_id".into());
        return report;
    }

    // Ensure `ctx.node_id` is part of the replay path.
    let mut effective_path: Vec<String> = ancestor_node_ids.to_vec();
    if !effective_path.iter().any(|n| n == &ctx.node_id) {
        effective_path.push(ctx.node_id.clone());
    }

    if ctx.triggers.is_empty() && ctx.interrupted_agenda_ids.is_empty() {
        report.skipped_reason = Some("no_triggers".into());
        return report;
    }

    let branch_anchor = ctx.node_id.trim().to_string();
    let interrupted_set: HashSet<String> = ctx
        .interrupted_agenda_ids
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    // Snapshot branch-local actor views before mutating journal.
    let views = replay_mind_journal_for_path(journal, &effective_path, None, true);
    let known_actor_ids: HashSet<String> = journal
        .actors
        .iter()
        .map(|a| a.actor_id.clone())
        .collect();

    let mut actor_revisions: std::collections::HashMap<String, u64> = views
        .iter()
        .map(|v| (v.actor.actor_id.clone(), v.revision))
        .collect();

    let unresolved_conflict_actors: HashSet<String> = journal
        .conflicts
        .iter()
        .filter(|c| !c.resolved)
        .map(|c| c.actor_id.clone())
        .collect();

    let created_at = now_unix_secs();

    // 1. Evaluate agendas per actor on the current branch.
    for view in &views {
        for agenda in &view.agendas {
            // Skip already-terminal agendas on this branch.
            if matches!(
                agenda.status,
                TheaterMindAgendaStatus::Outcome | TheaterMindAgendaStatus::Cancelled
            ) {
                report.deferred.push(OffstageDeferredAgenda {
                    agenda_id: agenda.id.clone(),
                    owner_id: agenda.owner_id.clone(),
                    current_status: agenda.status,
                    stage: OffstageLifecycleStage::from_agenda_status(agenda.status),
                    reason: "already_settled".into(),
                });
                continue;
            }

            // Respect unresolved sync conflicts.
            if unresolved_conflict_actors.contains(&agenda.owner_id) {
                report.deferred.push(OffstageDeferredAgenda {
                    agenda_id: agenda.id.clone(),
                    owner_id: agenda.owner_id.clone(),
                    current_status: agenda.status,
                    stage: OffstageLifecycleStage::from_agenda_status(agenda.status),
                    reason: "unresolved_conflict".into(),
                });
                continue;
            }

            // Script-owned check (before interruption or settlement).
            if is_script_owned_by_context(agenda, None, None, &ctx.script_owned_keys) {
                report.deferred.push(OffstageDeferredAgenda {
                    agenda_id: agenda.id.clone(),
                    owner_id: agenda.owner_id.clone(),
                    current_status: agenda.status,
                    stage: OffstageLifecycleStage::from_agenda_status(agenda.status),
                    reason: "script_owned".into(),
                });
                continue;
            }

            // Interruption handling (e.g. player intervened before deadline).
            if interrupted_set.contains(&agenda.id) {
                let settled_key =
                    compute_settled_agenda_key(&agenda.id, "interrupted", &branch_anchor);
                if journal
                    .settled_agenda_keys
                    .iter()
                    .any(|k| k == &settled_key)
                {
                    report.deferred.push(OffstageDeferredAgenda {
                        agenda_id: agenda.id.clone(),
                        owner_id: agenda.owner_id.clone(),
                        current_status: agenda.status,
                        stage: OffstageLifecycleStage::from_agenda_status(agenda.status),
                        reason: "already_settled".into(),
                    });
                    continue;
                }

                let base_rev = actor_revisions.get(&agenda.owner_id).copied().unwrap_or(0);
                journal.revision += 1;
                let new_rev = journal.revision;
                let request_id = format!("offstage:interrupt:{settled_key}");
                let outcome_ref = format!("interrupted:{}:{}", ctx.node_id, agenda.id);
                let delta = TheaterMindDelta {
                    id: format!("delta:offstage:{}:{}:{}", ctx.node_id, agenda.owner_id, new_rev),
                    node_id: ctx.node_id.clone(),
                    actor_id: agenda.owner_id.clone(),
                    base_revision: base_rev,
                    revision: new_rev,
                    ops: vec![TheaterMindDeltaOp::SettleAgenda {
                        agenda_id: agenda.id.clone(),
                        status: TheaterMindAgendaStatus::Cancelled,
                        outcome_ref: Some(outcome_ref),
                        settled_key: settled_key.clone(),
                        disclosed_to: extract_direct_witnesses(agenda, ctx.player_present),
                    }],
                    request_id: request_id.clone(),
                    origin: OFFSTAGE_ENGINE_ORIGIN.into(),
                    source_fingerprint: None,
                    created_at,
                };
                actor_revisions.insert(agenda.owner_id.clone(), new_rev);
                push_unique(&mut journal.applied_request_ids, request_id);
                push_unique(&mut journal.settled_agenda_keys, settled_key.clone());
                journal.deltas.push(delta.clone());
                report.emitted_deltas.push(delta);
                report.interrupted.push(OffstageInterruptedAgenda {
                    agenda_id: agenda.id.clone(),
                    owner_id: agenda.owner_id.clone(),
                    status: TheaterMindAgendaStatus::Cancelled,
                    settled_key,
                    reason: "interrupted_before_deadline".into(),
                });
                continue;
            }

            // Major irreversible consequences are never auto-settled speculatively.
            if is_major_irreversible_agenda(agenda) {
                report.deferred.push(OffstageDeferredAgenda {
                    agenda_id: agenda.id.clone(),
                    owner_id: agenda.owner_id.clone(),
                    current_status: agenda.status,
                    stage: OffstageLifecycleStage::from_agenda_status(agenda.status),
                    reason: "major_irreversible_blocked".into(),
                });
                continue;
            }

            // Evaluate executable preconditions against triggers.
            let trigger_key = match evaluate_agenda_preconditions(agenda, ctx) {
                PreconditionEval::Satisfied { trigger_key } => trigger_key,
                PreconditionEval::Deferred { reason } => {
                    report.deferred.push(OffstageDeferredAgenda {
                        agenda_id: agenda.id.clone(),
                        owner_id: agenda.owner_id.clone(),
                        current_status: agenda.status,
                        stage: OffstageLifecycleStage::from_agenda_status(agenda.status),
                        reason: reason.into(),
                    });
                    continue;
                }
            };

            let settled_key =
                compute_settled_agenda_key(&agenda.id, &trigger_key, &branch_anchor);

            // Second script-ownership check now that trigger_key & settled_key are known.
            if is_script_owned_by_context(
                agenda,
                Some(&trigger_key),
                Some(&settled_key),
                &ctx.script_owned_keys,
            ) {
                report.deferred.push(OffstageDeferredAgenda {
                    agenda_id: agenda.id.clone(),
                    owner_id: agenda.owner_id.clone(),
                    current_status: agenda.status,
                    stage: OffstageLifecycleStage::from_agenda_status(agenda.status),
                    reason: "script_owned".into(),
                });
                continue;
            }

            // Guard 3: Idempotent single-settlement check.
            if journal
                .settled_agenda_keys
                .iter()
                .any(|k| k == &settled_key)
                || agenda.settled_key.as_deref() == Some(settled_key.as_str())
            {
                report.deferred.push(OffstageDeferredAgenda {
                    agenda_id: agenda.id.clone(),
                    owner_id: agenda.owner_id.clone(),
                    current_status: agenda.status,
                    stage: OffstageLifecycleStage::from_agenda_status(agenda.status),
                    reason: "already_settled".into(),
                });
                continue;
            }

            // All guards passed -> settle cleanly ONCE!
            let direct_witnesses = extract_direct_witnesses(agenda, ctx.player_present);
            let visible_consequence = extract_visible_consequence(agenda);
            let direct_witness_summary = extract_direct_witness_summary(agenda);
            let location_hint = extract_meta_value(&agenda.preconditions, &["location:"]);
            let outcome_ref = format!("outcome:{}:{}", ctx.node_id, agenda.id);

            // Emit owner delta: SettleAgenda + owner direct-witness belief.
            let owner_base_rev = actor_revisions.get(&agenda.owner_id).copied().unwrap_or(0);
            journal.revision += 1;
            let owner_new_rev = journal.revision;
            let owner_req_id = format!("offstage:{settled_key}");
            let owner_delta = TheaterMindDelta {
                id: format!(
                    "delta:offstage:{}:{}:{}",
                    ctx.node_id, agenda.owner_id, owner_new_rev
                ),
                node_id: ctx.node_id.clone(),
                actor_id: agenda.owner_id.clone(),
                base_revision: owner_base_rev,
                revision: owner_new_rev,
                ops: vec![
                    TheaterMindDeltaOp::SettleAgenda {
                        agenda_id: agenda.id.clone(),
                        status: TheaterMindAgendaStatus::Outcome,
                        outcome_ref: Some(outcome_ref.clone()),
                        settled_key: settled_key.clone(),
                        disclosed_to: direct_witnesses.clone(),
                    },
                    TheaterMindDeltaOp::RecordBelief {
                        belief_id: format!("belief:offstage:{}:{}", settled_key, agenda.owner_id),
                        fact_ref: outcome_ref.clone(),
                        level: TheaterAwarenessLevel::Known,
                        believed_detail: direct_witness_summary.clone(),
                        open_question: None,
                        source: "direct_witness:offstage".into(),
                        evidence_ids: Vec::new(),
                        supersedes_belief_id: None,
                    },
                ],
                request_id: owner_req_id.clone(),
                origin: OFFSTAGE_ENGINE_ORIGIN.into(),
                source_fingerprint: None,
                created_at,
            };
            actor_revisions.insert(agenda.owner_id.clone(), owner_new_rev);
            push_unique(&mut journal.applied_request_ids, owner_req_id);
            push_unique(&mut journal.settled_agenda_keys, settled_key.clone());
            journal.deltas.push(owner_delta.clone());
            report.emitted_deltas.push(owner_delta);

            // Emit direct-witness beliefs ONLY for other registered direct witnesses.
            for witness_id in &direct_witnesses {
                if witness_id == &agenda.owner_id
                    || !known_actor_ids.contains(witness_id)
                    || unresolved_conflict_actors.contains(witness_id)
                {
                    continue;
                }
                let w_base_rev = actor_revisions.get(witness_id).copied().unwrap_or(0);
                journal.revision += 1;
                let w_new_rev = journal.revision;
                let w_req_id = format!("offstage:witness:{settled_key}:{witness_id}");
                let witness_delta = TheaterMindDelta {
                    id: format!(
                        "delta:offstage:witness:{}:{}:{}",
                        ctx.node_id, witness_id, w_new_rev
                    ),
                    node_id: ctx.node_id.clone(),
                    actor_id: witness_id.clone(),
                    base_revision: w_base_rev,
                    revision: w_new_rev,
                    ops: vec![TheaterMindDeltaOp::RecordBelief {
                        belief_id: format!("belief:offstage:{settled_key}:{witness_id}"),
                        fact_ref: outcome_ref.clone(),
                        level: TheaterAwarenessLevel::Known,
                        believed_detail: direct_witness_summary.clone(),
                        open_question: None,
                        source: format!("direct_witness:{}", agenda.owner_id),
                        evidence_ids: Vec::new(),
                        supersedes_belief_id: None,
                    }],
                    request_id: w_req_id.clone(),
                    origin: OFFSTAGE_ENGINE_ORIGIN.into(),
                    source_fingerprint: None,
                    created_at,
                };
                actor_revisions.insert(witness_id.clone(), w_new_rev);
                push_unique(&mut journal.applied_request_ids, w_req_id);
                journal.deltas.push(witness_delta.clone());
                report.emitted_deltas.push(witness_delta);
            }

            let propagation = OffstagePropagationRecord {
                agenda_id: agenda.id.clone(),
                outcome_ref: outcome_ref.clone(),
                direct_witnesses: direct_witnesses.clone(),
                direct_witness_summary,
                observable_consequence: visible_consequence.clone(),
                private_detail_withheld: true,
            };

            report.visible_consequences.push(OffstageVisibleConsequence {
                agenda_id: agenda.id.clone(),
                settled_key: settled_key.clone(),
                location_hint,
                observable_summary: visible_consequence.clone(),
                direct_witnesses: direct_witnesses.clone(),
            });

            report.settled.push(OffstageSettledAgenda {
                agenda_id: agenda.id.clone(),
                owner_id: agenda.owner_id.clone(),
                status: TheaterMindAgendaStatus::Outcome,
                stage: OffstageLifecycleStage::Outcome,
                settled_key,
                outcome_ref,
                trigger_key,
                visible_consequence,
                direct_witnesses,
                propagation,
            });
        }
    }

    // 2. Stage-5 explicit `NewsDelivered` propagation (transmits ONLY the stated `detail` to `recipient`).
    for (idx, trigger) in ctx.triggers.iter().enumerate() {
        let OffstageTriggerKind::NewsDelivered {
            sender,
            recipient,
            detail,
            reliable,
        } = trigger
        else {
            continue;
        };
        let detail_trimmed = detail.trim();
        if detail_trimmed.is_empty() {
            continue;
        }
        let recipient_key = normalize_ontology_npc_key(recipient);
        let matched_actor_id = journal
            .actors
            .iter()
            .find(|a| {
                normalize_ontology_npc_key(&a.actor_id) == recipient_key
                    || normalize_ontology_npc_key(&a.canonical_name) == recipient_key
                    || a.aliases
                        .iter()
                        .any(|al| normalize_ontology_npc_key(al) == recipient_key)
            })
            .map(|a| a.actor_id.clone());

        let mut recorded_actor = None;
        if let Some(actor_id) = matched_actor_id {
            if !unresolved_conflict_actors.contains(&actor_id) {
                let req_id = format!(
                    "offstage:news:{}:{}:{idx}",
                    ctx.node_id,
                    trigger.trigger_key()
                );
                if !journal.applied_request_ids.iter().any(|r| r == &req_id) {
                    let base_rev = actor_revisions.get(&actor_id).copied().unwrap_or(0);
                    journal.revision += 1;
                    let new_rev = journal.revision;
                    let delta = TheaterMindDelta {
                        id: format!(
                            "delta:offstage:news:{}:{}:{}",
                            ctx.node_id, actor_id, new_rev
                        ),
                        node_id: ctx.node_id.clone(),
                        actor_id: actor_id.clone(),
                        base_revision: base_rev,
                        revision: new_rev,
                        ops: vec![TheaterMindDeltaOp::RecordBelief {
                            belief_id: format!("belief:news:{}:{}:{idx}", ctx.node_id, actor_id),
                            fact_ref: format!("news:{}:{idx}", ctx.node_id),
                            level: if *reliable {
                                TheaterAwarenessLevel::Known
                            } else {
                                TheaterAwarenessLevel::PartiallyInformed
                            },
                            believed_detail: detail_trimmed.to_string(),
                            open_question: (!*reliable)
                                .then(|| format!("来自「{}」的传闻是否属实？", sender.trim())),
                            source: format!("report:{}", sender.trim()),
                            evidence_ids: Vec::new(),
                            supersedes_belief_id: None,
                        }],
                        request_id: req_id.clone(),
                        origin: OFFSTAGE_ENGINE_ORIGIN.into(),
                        source_fingerprint: None,
                        created_at,
                    };
                    actor_revisions.insert(actor_id.clone(), new_rev);
                    push_unique(&mut journal.applied_request_ids, req_id);
                    journal.deltas.push(delta.clone());
                    report.emitted_deltas.push(delta);
                    recorded_actor = Some(actor_id);
                }
            }
        }

        report.news_propagations.push(OffstageNewsPropagation {
            sender: sender.clone(),
            recipient: recipient.clone(),
            transmitted_detail: detail_trimmed.to_string(),
            reliable: *reliable,
            recorded_for_actor_id: recorded_actor,
        });
    }

    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stage::living_mind::{
        TheaterMindActorRef, THEATER_MIND_JOURNAL_SCHEMA_VERSION,
    };

    fn make_test_journal_with_agenda(agenda: TheaterMindAgenda) -> TheaterMindJournal {
        let owner_id = agenda.owner_id.clone();
        TheaterMindJournal {
            schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
            actors: vec![
                TheaterMindActorRef {
                    actor_id: owner_id.clone(),
                    author_entity_id: None,
                    canonical_name: "面馆老板".into(),
                    aliases: vec!["掌柜".into()],
                    source: "card".into(),
                    first_seen_node_id: Some("n0".into()),
                },
                TheaterMindActorRef {
                    actor_id: "actor_regular".into(),
                    author_entity_id: None,
                    canonical_name: "老主顾".into(),
                    aliases: vec![],
                    source: "card".into(),
                    first_seen_node_id: Some("n0".into()),
                },
            ],
            deltas: vec![TheaterMindDelta {
                id: "d0".into(),
                node_id: "n0".into(),
                actor_id: owner_id,
                base_revision: 0,
                revision: 1,
                ops: vec![TheaterMindDeltaOp::SuggestAction {
                    agenda_id: agenda.id,
                    target_ids: agenda.target_ids,
                    intent: agenda.intent,
                    preconditions: agenda.preconditions,
                    authority: agenda.authority,
                    time_window: agenda.time_window,
                    story_deadline: agenda.story_deadline,
                    status: agenda.status,
                    evidence_ids: vec![],
                    disclosed_to: agenda.disclosed_to,
                }],
                request_id: "req_seed".into(),
                origin: "director".into(),
                source_fingerprint: None,
                created_at: 1,
            }],
            revision: 1,
            ..Default::default()
        }
    }

    #[test]
    fn vague_story_time_preserves_ordering_without_fabricating_minutes() {
        let cmp = compare_story_time_labels("下午", "傍晚");
        assert_eq!(cmp.ordering, Some(Ordering::Less));
        assert_eq!(cmp.exact_minutes, None);
        assert!(cmp.has_vague_endpoint);

        let cmp2 = compare_story_time_labels("18:00", "傍晚");
        assert_eq!(cmp2.exact_minutes, None);
        assert!(cmp2.has_vague_endpoint);

        let concrete = compare_story_time_labels("18:00", "20:00");
        assert_eq!(concrete.ordering, Some(Ordering::Less));
        assert_eq!(concrete.exact_minutes, Some(120));
        assert!(!concrete.has_vague_endpoint);

        let overnight = compare_story_time_labels("第1天 23:00", "第2天 01:00");
        assert_eq!(overnight.exact_minutes, Some(120));
        assert_eq!(parse_duration_minutes("两小时"), Some(120));
        assert_eq!(parse_duration_minutes("1小时30分"), Some(90));
        assert_eq!(parse_duration_minutes("半小时"), Some(30));
    }

    #[test]
    fn manual_mode_and_script_owned_never_settle() {
        let agenda = TheaterMindAgenda {
            id: "agenda_shop_close".into(),
            owner_id: "actor_shopkeeper".into(),
            target_ids: vec!["actor_regular".into()],
            intent: "两小时后打烊".into(),
            preconditions: vec![
                "rule:story_time_deadline".into(),
                "rule:player_absent".into(),
                "observable:卷帘门降了一半".into(),
            ],
            authority: "world_rule".into(),
            story_deadline: Some("2小时".into()),
            status: TheaterMindAgendaStatus::Intent,
            ..Default::default()
        };
        let mut journal = make_test_journal_with_agenda(agenda);
        let path = vec!["n0".to_string(), "n1".to_string()];

        // Manual mode -> skipped_reason = "manual_mode", 0 settlements.
        let manual_ctx = OffstageEvaluationContext {
            node_id: "n1".into(),
            manual_world_state_mode: true,
            script_owned_keys: vec![],
            triggers: vec![OffstageTriggerKind::StoryTimeCrossed {
                previous_story_time: Some("18:00".into()),
                current_story_time: "20:00".into(),
                elapsed_story_minutes: Some(120),
            }],
            present_actor_ids: vec![],
            player_present: false,
            interrupted_agenda_ids: vec![],
        };
        let manual_rep = evaluate_offstage_agendas(&mut journal, &path, &manual_ctx);
        assert_eq!(manual_rep.skipped_reason.as_deref(), Some("manual_mode"));
        assert!(manual_rep.settled.is_empty());
        assert!(journal.settled_agenda_keys.is_empty());

        // Script-owned key -> deferred as script_owned, 0 settlements.
        let script_ctx = OffstageEvaluationContext {
            manual_world_state_mode: false,
            script_owned_keys: vec!["agenda_shop_close".into()],
            ..manual_ctx
        };
        let script_rep = evaluate_offstage_agendas(&mut journal, &path, &script_ctx);
        assert!(script_rep.settled.is_empty());
        assert_eq!(script_rep.deferred.len(), 1);
        assert_eq!(script_rep.deferred[0].reason, "script_owned");
    }

    #[test]
    fn departure_action_and_uncertain_plan_never_auto_settle_to_outcome() {
        let departure_agenda = TheaterMindAgenda {
            id: "agenda_depart_city".into(),
            owner_id: "actor_shopkeeper".into(),
            intent: "动身前往城南进货".into(),
            preconditions: vec!["departure_only".into()],
            authority: "world_rule".into(),
            story_deadline: Some("2小时".into()),
            status: TheaterMindAgendaStatus::Action,
            ..Default::default()
        };
        let mut journal = make_test_journal_with_agenda(departure_agenda);
        let path = vec!["n0".to_string(), "n1".to_string()];
        let ctx = OffstageEvaluationContext {
            node_id: "n1".into(),
            triggers: vec![OffstageTriggerKind::StoryTimeCrossed {
                previous_story_time: Some("18:00".into()),
                current_story_time: "20:00".into(),
                elapsed_story_minutes: Some(120),
            }],
            player_present: false,
            ..Default::default()
        };
        let rep = evaluate_offstage_agendas(&mut journal, &path, &ctx);
        assert!(rep.settled.is_empty());
        assert_eq!(rep.deferred[0].reason, "departure_does_not_imply_arrival");

        // Uncertain plan without executable rules stays Intent.
        let uncertain = TheaterMindAgenda {
            id: "agenda_maybe_pay".into(),
            owner_id: "actor_shopkeeper".into(),
            intent: "也许顺路把欠账结清".into(),
            preconditions: vec!["可能顺路遇到对方".into()],
            authority: "uncertain".into(),
            story_deadline: Some("2小时".into()),
            status: TheaterMindAgendaStatus::Intent,
            ..Default::default()
        };
        let mut j2 = make_test_journal_with_agenda(uncertain);
        let rep2 = evaluate_offstage_agendas(&mut j2, &path, &ctx);
        assert!(rep2.settled.is_empty());
        assert_eq!(rep2.deferred[0].reason, "uncertain_plan");
    }
}
