//! Pure L0–L3 Presence Engine for Surface A (Breathing Desktop Companion).
//!
//! Enforces the ~90% silent / ~10% natural-gap companionship philosophy:
//! - L0 (`L0Silent`): continuous posture, gaze, and breathing state matching live activity.
//! - L1 (`L1MicroThought`): zero-token 2-3s poetic micro-thought bubble, capped by AttentionBudget.
//! - L2 (`L2LightRemark`): natural-gap gentle remark trigger (e.g., FocusBreak, ReturnAfterAway),
//!   strictly suppressed during meetings, close-eyes, privacy redaction, or active conversation.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

use crate::domain::perception::{ActivityKind, AmbientSignal, MomentEvent, MomentKind};
use crate::domain::stage::PresenceLevel;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionPosture {
    IdleCalm,
    FocusedAccompany,
    MusicSway,
    LateNightDrowsy,
    EyesClosed,
    Listening,
    CuriouslyWatching,
}

impl Default for CompanionPosture {
    fn default() -> Self {
        Self::IdleCalm
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresenceDecision {
    pub posture: CompanionPosture,
    pub presence_level: PresenceLevel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub micro_thought: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light_remark_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mood_hint: Option<String>,
    pub posture_changed: bool,
}

#[derive(Debug, Clone)]
pub struct AttentionBudget {
    l1_timestamps: VecDeque<DateTime<Utc>>,
    l2_timestamps: VecDeque<DateTime<Utc>>,
    pub max_l1_per_hour: usize,
    pub max_l2_per_hour: usize,
    pub min_minutes_after_dialogue: i64,
}

impl Default for AttentionBudget {
    fn default() -> Self {
        Self {
            l1_timestamps: VecDeque::new(),
            l2_timestamps: VecDeque::new(),
            max_l1_per_hour: 2,
            max_l2_per_hour: 1,
            min_minutes_after_dialogue: 8,
        }
    }
}

impl AttentionBudget {
    fn prune(&mut self, now: DateTime<Utc>) {
        let cutoff = now - Duration::hours(1);
        while self.l1_timestamps.front().is_some_and(|&t| t < cutoff) {
            self.l1_timestamps.pop_front();
        }
        while self.l2_timestamps.front().is_some_and(|&t| t < cutoff) {
            self.l2_timestamps.pop_front();
        }
    }

    pub fn allow_l1(&mut self, now: DateTime<Utc>, last_dialogue_at: Option<DateTime<Utc>>) -> bool {
        self.prune(now);
        if self.in_dialogue_afterglow(now, last_dialogue_at) {
            return false;
        }
        self.l1_timestamps.len() < self.max_l1_per_hour
    }

    pub fn record_l1(&mut self, now: DateTime<Utc>) {
        self.prune(now);
        self.l1_timestamps.push_back(now);
    }

    pub fn allow_l2(&mut self, now: DateTime<Utc>, last_dialogue_at: Option<DateTime<Utc>>) -> bool {
        self.prune(now);
        if self.in_dialogue_afterglow(now, last_dialogue_at) {
            return false;
        }
        self.l2_timestamps.len() < self.max_l2_per_hour
    }

    pub fn record_l2(&mut self, now: DateTime<Utc>) {
        self.prune(now);
        self.l2_timestamps.push_back(now);
    }

    fn in_dialogue_afterglow(
        &self,
        now: DateTime<Utc>,
        last_dialogue_at: Option<DateTime<Utc>>,
    ) -> bool {
        last_dialogue_at.is_some_and(|last| now - last < Duration::minutes(self.min_minutes_after_dialogue))
    }
}

#[derive(Debug, Clone, Default)]
pub struct PresenceEngine {
    pub current_posture: CompanionPosture,
    pub budget: AttentionBudget,
    pub last_dialogue_at: Option<DateTime<Utc>>,
}

impl PresenceEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mark_dialogue_turn(&mut self, at: DateTime<Utc>) {
        self.last_dialogue_at = Some(at);
    }

    pub fn evaluate(
        &mut self,
        signal: &AmbientSignal,
        moments: &[MomentEvent],
        now: DateTime<Utc>,
    ) -> PresenceDecision {
        let posture = derive_posture(signal);
        let posture_changed = posture != self.current_posture;
        self.current_posture = posture;

        let mood_hint = match posture {
            CompanionPosture::LateNightDrowsy => Some("Tired".into()),
            CompanionPosture::MusicSway => Some("Gentle".into()),
            CompanionPosture::CuriouslyWatching => Some("Curious".into()),
            _ => None,
        };

        // Hard suppression zones: Close-Eyes, Privacy Redacted, or In Meeting/Call.
        if signal.close_eyes_active || signal.privacy_redacted || signal.in_meeting_or_call {
            return PresenceDecision {
                posture,
                presence_level: PresenceLevel::L0Silent,
                micro_thought: None,
                light_remark_hint: None,
                mood_hint,
                posture_changed,
            };
        }

        // Check natural-gap L2 moments first (only when user is not in deep focus).
        for moment in moments {
            if moment.suggested_presence == PresenceLevel::L2LightRemark
                && !signal.activity.is_deep_focus()
                && self.budget.allow_l2(now, self.last_dialogue_at)
            {
                self.budget.record_l2(now);
                return PresenceDecision {
                    posture,
                    presence_level: PresenceLevel::L2LightRemark,
                    micro_thought: Some(micro_thought_for_moment(&moment.kind)),
                    light_remark_hint: Some(moment.summary_zh.clone()),
                    mood_hint,
                    posture_changed,
                };
            }
        }

        // Otherwise check zero-token L1 micro-thoughts.
        for moment in moments {
            if matches!(
                moment.suggested_presence,
                PresenceLevel::L1MicroThought | PresenceLevel::L2LightRemark
            ) && self.budget.allow_l1(now, self.last_dialogue_at)
            {
                self.budget.record_l1(now);
                return PresenceDecision {
                    posture,
                    presence_level: PresenceLevel::L1MicroThought,
                    micro_thought: Some(micro_thought_for_moment(&moment.kind)),
                    light_remark_hint: None,
                    mood_hint,
                    posture_changed,
                };
            }
        }

        // Default ~90% case: quiet L0 breathing presence.
        PresenceDecision {
            posture,
            presence_level: PresenceLevel::L0Silent,
            micro_thought: None,
            light_remark_hint: None,
            mood_hint,
            posture_changed,
        }
    }
}

fn derive_posture(signal: &AmbientSignal) -> CompanionPosture {
    if signal.close_eyes_active || signal.privacy_redacted {
        return CompanionPosture::EyesClosed;
    }
    if signal.in_meeting_or_call {
        return CompanionPosture::Listening;
    }
    if signal.local_hour <= 4 && signal.activity != ActivityKind::Idle {
        return CompanionPosture::LateNightDrowsy;
    }
    if signal.media.as_ref().is_some_and(|m| m.is_playing)
        || signal.activity == ActivityKind::MusicListening
    {
        return CompanionPosture::MusicSway;
    }
    if signal.activity.is_deep_focus() {
        return CompanionPosture::FocusedAccompany;
    }
    if matches!(signal.activity, ActivityKind::Gaming | ActivityKind::MediaWatching) {
        return CompanionPosture::CuriouslyWatching;
    }
    CompanionPosture::IdleCalm
}

fn micro_thought_for_moment(kind: &MomentKind) -> String {
    match kind {
        MomentKind::FocusStretch { .. } => "……好专注呢，我先安静陪着你。".into(),
        MomentKind::FocusBreak { .. } => "忙完一阵了？稍微活动下肩膀吧。".into(),
        MomentKind::LateNightDrift { .. } => "夜深了，有点困了呢……".into(),
        MomentKind::ReturnAfterAway { .. } => "欢迎回来。".into(),
        MomentKind::MusicChanged { track } => format!("♪ {}", track.title.trim()),
        MomentKind::SceneShift { .. } => "换了件事做呢。".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::perception::SensorSupport;
    use chrono::TimeZone;

    fn make_signal(
        at: DateTime<Utc>,
        activity: ActivityKind,
        hour: u8,
        close_eyes: bool,
        in_meeting: bool,
    ) -> AmbientSignal {
        AmbientSignal {
            observed_at: at,
            support: SensorSupport::Supported,
            privacy_redacted: close_eyes,
            close_eyes_active: close_eyes,
            activity,
            app_label: None,
            sanitized_topic: None,
            idle_ms: 0,
            in_meeting_or_call: in_meeting,
            media: None,
            local_hour: hour,
        }
    }

    #[test]
    fn close_eyes_and_meeting_force_silent_posture_even_on_moments() {
        let mut engine = PresenceEngine::new();
        let t0 = Utc.with_ymd_and_hms(2026, 12, 3, 15, 0, 0).unwrap();
        let moment = MomentEvent {
            kind: MomentKind::FocusBreak {
                previous: ActivityKind::Coding,
                minutes: 40,
            },
            detected_at: t0,
            summary_zh: "休息一下".into(),
            suggested_presence: PresenceLevel::L2LightRemark,
            cooldown_key: "focus_break".into(),
        };

        let closed = engine.evaluate(&make_signal(t0, ActivityKind::Browsing, 15, true, false), &[moment.clone()], t0);
        assert_eq!(closed.posture, CompanionPosture::EyesClosed);
        assert_eq!(closed.presence_level, PresenceLevel::L0Silent);
        assert!(closed.micro_thought.is_none());

        let meeting = engine.evaluate(&make_signal(t0, ActivityKind::MeetingOrCall, 15, false, true), &[moment], t0);
        assert_eq!(meeting.posture, CompanionPosture::Listening);
        assert_eq!(meeting.presence_level, PresenceLevel::L0Silent);
    }

    #[test]
    fn attention_budget_caps_remarks_and_respects_dialogue_afterglow() {
        let mut engine = PresenceEngine::new();
        let t0 = Utc.with_ymd_and_hms(2026, 12, 3, 15, 0, 0).unwrap();
        engine.mark_dialogue_turn(t0);

        let moment = MomentEvent {
            kind: MomentKind::FocusBreak {
                previous: ActivityKind::Coding,
                minutes: 35,
            },
            detected_at: t0 + Duration::minutes(3),
            summary_zh: "刚刚停下来".into(),
            suggested_presence: PresenceLevel::L2LightRemark,
            cooldown_key: "focus_break".into(),
        };
        // Within 8-minute dialogue afterglow -> stays L0 silent.
        let suppressed = engine.evaluate(
            &make_signal(t0 + Duration::minutes(3), ActivityKind::Browsing, 15, false, false),
            &[moment.clone()],
            t0 + Duration::minutes(3),
        );
        assert_eq!(suppressed.presence_level, PresenceLevel::L0Silent);

        // After 10 minutes -> permits L2 light remark once, then caps hourly L2.
        let t10 = t0 + Duration::minutes(10);
        let allowed = engine.evaluate(
            &make_signal(t10, ActivityKind::Browsing, 15, false, false),
            &[moment.clone()],
            t10,
        );
        assert_eq!(allowed.presence_level, PresenceLevel::L2LightRemark);
        assert!(allowed.micro_thought.is_some());

        let t12 = t0 + Duration::minutes(12);
        let second = engine.evaluate(
            &make_signal(t12, ActivityKind::Browsing, 15, false, false),
            &[moment],
            t12,
        );
        // L2 cap hit; degrades to L1 micro-thought instead of speaking again.
        assert_eq!(second.presence_level, PresenceLevel::L1MicroThought);
    }

    #[test]
    fn late_night_signal_selects_drowsy_posture_and_tired_mood() {
        let mut engine = PresenceEngine::new();
        let t = Utc.with_ymd_and_hms(2026, 12, 3, 2, 15, 0).unwrap();
        let decision = engine.evaluate(&make_signal(t, ActivityKind::Coding, 2, false, false), &[], t);
        assert_eq!(decision.posture, CompanionPosture::LateNightDrowsy);
        assert_eq!(decision.mood_hint.as_deref(), Some("Tired"));
    }
}
