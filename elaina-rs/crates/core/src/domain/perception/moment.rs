//! Zero-token local `MomentDetector`: identifies meaningful companion moments
//! (focus stretch, focus break, scene shift, music change, late-night drift, return)
//! with strict cooldowns and anti-spam burst filtering.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

use super::signal::{ActivityKind, AmbientSignal, MediaTrackInfo};
use crate::domain::stage::PresenceLevel;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MomentKind {
    FocusStretch {
        activity: ActivityKind,
        minutes: u32,
    },
    FocusBreak {
        previous: ActivityKind,
        minutes: u32,
    },
    SceneShift {
        from: ActivityKind,
        to: ActivityKind,
    },
    MusicChanged {
        track: MediaTrackInfo,
    },
    LateNightDrift {
        local_hour: u8,
        active_minutes: u32,
    },
    ReturnAfterAway {
        away_minutes: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MomentEvent {
    pub kind: MomentKind,
    pub detected_at: DateTime<Utc>,
    pub summary_zh: String,
    pub suggested_presence: PresenceLevel,
    pub cooldown_key: String,
}

#[derive(Debug, Clone)]
pub struct MomentDetector {
    current_activity: Option<ActivityKind>,
    activity_started_at: Option<DateTime<Utc>>,
    away_started_at: Option<DateTime<Utc>>,
    late_night_started_at: Option<DateTime<Utc>>,
    last_track_signature: Option<String>,
    recent_switches: VecDeque<DateTime<Utc>>,
    cooldowns: HashMap<String, DateTime<Utc>>,
}

impl Default for MomentDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl MomentDetector {
    pub fn new() -> Self {
        Self {
            current_activity: None,
            activity_started_at: None,
            away_started_at: None,
            late_night_started_at: None,
            last_track_signature: None,
            recent_switches: VecDeque::new(),
            cooldowns: HashMap::new(),
        }
    }

    pub fn current_streak_minutes(&self, now: DateTime<Utc>) -> u32 {
        self.activity_started_at
            .map(|start| (now - start).num_minutes().max(0) as u32)
            .unwrap_or(0)
    }

    /// Observe one sanitized Tier-0 signal and emit zero or more local moments.
    pub fn observe(&mut self, signal: &AmbientSignal) -> Vec<MomentEvent> {
        let now = signal.observed_at;
        let mut events = Vec::new();

        // Close-eyes or privacy-redacted signals pause all moment generation.
        if signal.close_eyes_active || signal.privacy_redacted {
            return events;
        }

        // Prune switches older than 5 minutes.
        while let Some(&front) = self.recent_switches.front() {
            if now - front > Duration::minutes(5) {
                self.recent_switches.pop_front();
            } else {
                break;
            }
        }

        // 1. Return after away (>= 15 minutes idle -> active).
        if signal.activity == ActivityKind::Idle {
            if self.away_started_at.is_none() {
                self.away_started_at = Some(now);
            }
            self.late_night_started_at = None;
        } else if let Some(away_start) = self.away_started_at.take() {
            let away_minutes = (now - away_start).num_minutes().max(0) as u32;
            if away_minutes >= 15 && self.cooldown_ready("return_after_away", now, 30) {
                events.push(MomentEvent {
                    kind: MomentKind::ReturnAfterAway { away_minutes },
                    detected_at: now,
                    summary_zh: format!("离开约 {away_minutes} 分钟后回到了电脑前"),
                    suggested_presence: PresenceLevel::L2LightRemark,
                    cooldown_key: "return_after_away".into(),
                });
                self.mark_cooldown("return_after_away", now);
            }
        }

        // 2. Activity transitions: FocusBreak & SceneShift.
        let prev_activity = self.current_activity;
        let prev_minutes = self.current_streak_minutes(now);
        if prev_activity != Some(signal.activity) {
            if let Some(prev) = prev_activity {
                self.recent_switches.push_back(now);
                let rapid_switching = self.recent_switches.len() >= 6;

                if prev.is_deep_focus()
                    && prev_minutes >= 25
                    && !signal.activity.is_deep_focus()
                    && !signal.in_meeting_or_call
                    && self.cooldown_ready("focus_break", now, 40)
                {
                    events.push(MomentEvent {
                        kind: MomentKind::FocusBreak {
                            previous: prev,
                            minutes: prev_minutes,
                        },
                        detected_at: now,
                        summary_zh: format!(
                            "连续{}了约 {} 分钟，刚刚切出来歇口气",
                            prev.label_zh(),
                            prev_minutes
                        ),
                        suggested_presence: PresenceLevel::L2LightRemark,
                        cooldown_key: "focus_break".into(),
                    });
                    self.mark_cooldown("focus_break", now);
                } else if !rapid_switching
                    && prev_minutes >= 5
                    && prev != ActivityKind::Unknown
                    && signal.activity != ActivityKind::Unknown
                    && signal.activity != ActivityKind::Idle
                    && self.cooldown_ready("scene_shift", now, 15)
                {
                    events.push(MomentEvent {
                        kind: MomentKind::SceneShift {
                            from: prev,
                            to: signal.activity,
                        },
                        detected_at: now,
                        summary_zh: format!(
                            "从{}切换到了{}",
                            prev.label_zh(),
                            signal.activity.label_zh()
                        ),
                        suggested_presence: PresenceLevel::L0Silent,
                        cooldown_key: "scene_shift".into(),
                    });
                    self.mark_cooldown("scene_shift", now);
                }
            }
            self.current_activity = Some(signal.activity);
            self.activity_started_at = Some(now);
        } else if signal.activity.is_deep_focus() {
            // 3. Long continuous focus stretch (>= 45 min) -> L0 silent companionship or L1 micro-thought.
            let streak = self.current_streak_minutes(now);
            if streak >= 45 && self.cooldown_ready("focus_stretch", now, 50) {
                events.push(MomentEvent {
                    kind: MomentKind::FocusStretch {
                        activity: signal.activity,
                        minutes: streak,
                    },
                    detected_at: now,
                    summary_zh: format!("已经连续专注{}约 {} 分钟", signal.activity.label_zh(), streak),
                    suggested_presence: PresenceLevel::L1MicroThought,
                    cooldown_key: "focus_stretch".into(),
                });
                self.mark_cooldown("focus_stretch", now);
            }
        }

        // 4. Music changed (L0 rhythmic sway / L1 silent resonance).
        if let Some(track) = &signal.media {
            if track.is_playing && !track.title.trim().is_empty() {
                let sig = format!(
                    "{}|{}",
                    track.title.trim().to_lowercase(),
                    track.artist.as_deref().unwrap_or("").trim().to_lowercase()
                );
                if self.last_track_signature.as_deref() != Some(sig.as_str()) {
                    let had_prev = self.last_track_signature.is_some();
                    self.last_track_signature = Some(sig);
                    if had_prev && self.cooldown_ready("music_changed", now, 8) {
                        events.push(MomentEvent {
                            kind: MomentKind::MusicChanged {
                                track: track.clone(),
                            },
                            detected_at: now,
                            summary_zh: format!("背景音乐切到了《{}》", track.title.trim()),
                            suggested_presence: PresenceLevel::L0Silent,
                            cooldown_key: "music_changed".into(),
                        });
                        self.mark_cooldown("music_changed", now);
                    }
                }
            }
        }

        // 5. Late-night drift (00:00–04:59 active for >= 30 minutes).
        let is_late_night = signal.local_hour <= 4;
        if is_late_night && signal.activity != ActivityKind::Idle {
            let start = *self.late_night_started_at.get_or_insert(now);
            let active_minutes = (now - start).num_minutes().max(0) as u32;
            if active_minutes >= 30
                && !signal.in_meeting_or_call
                && self.cooldown_ready("late_night_drift", now, 75)
            {
                events.push(MomentEvent {
                    kind: MomentKind::LateNightDrift {
                        local_hour: signal.local_hour,
                        active_minutes,
                    },
                    detected_at: now,
                    summary_zh: format!("凌晨 {} 点多了，已经醒着忙了约 {} 分钟", signal.local_hour, active_minutes),
                    suggested_presence: PresenceLevel::L1MicroThought,
                    cooldown_key: "late_night_drift".into(),
                });
                self.mark_cooldown("late_night_drift", now);
            }
        } else if !is_late_night {
            self.late_night_started_at = None;
        }

        events
    }

    fn cooldown_ready(&self, key: &str, now: DateTime<Utc>, minutes: i64) -> bool {
        self.cooldowns
            .get(key)
            .map(|last| now - *last >= Duration::minutes(minutes))
            .unwrap_or(true)
    }

    fn mark_cooldown(&mut self, key: &str, now: DateTime<Utc>) {
        self.cooldowns.insert(key.to_string(), now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::perception::SensorSupport;
    use chrono::TimeZone;

    fn sig(at: DateTime<Utc>, activity: ActivityKind, hour: u8) -> AmbientSignal {
        AmbientSignal {
            observed_at: at,
            support: SensorSupport::Supported,
            privacy_redacted: false,
            close_eyes_active: false,
            activity,
            app_label: Some(activity.label_zh().into()),
            sanitized_topic: None,
            idle_ms: if activity == ActivityKind::Idle { 400_000 } else { 0 },
            in_meeting_or_call: activity == ActivityKind::MeetingOrCall,
            media: None,
            local_hour: hour,
        }
    }

    #[test]
    fn detects_focus_stretch_then_focus_break_with_cooldowns() {
        let mut detector = MomentDetector::new();
        let t0 = Utc.with_ymd_and_hms(2026, 12, 3, 14, 0, 0).unwrap();
        assert!(detector.observe(&sig(t0, ActivityKind::Coding, 14)).is_empty());

        let t46 = t0 + Duration::minutes(46);
        let events = detector.observe(&sig(t46, ActivityKind::Coding, 14));
        assert!(events
            .iter()
            .any(|e| matches!(e.kind, MomentKind::FocusStretch { minutes: 46, .. })));

        // Cooldown prevents repeating FocusStretch 2 minutes later.
        assert!(detector
            .observe(&sig(t46 + Duration::minutes(2), ActivityKind::Coding, 14))
            .is_empty());

        // Switching to Browsing emits FocusBreak (natural gap L2 candidate).
        let t50 = t0 + Duration::minutes(50);
        let break_events = detector.observe(&sig(t50, ActivityKind::Browsing, 14));
        assert!(break_events.iter().any(|e| matches!(
            e.kind,
            MomentKind::FocusBreak {
                previous: ActivityKind::Coding,
                minutes: 50
            }
        )));
    }

    #[test]
    fn detects_return_after_away_and_late_night_drift() {
        let mut detector = MomentDetector::new();
        let t0 = Utc.with_ymd_and_hms(2026, 12, 3, 1, 0, 0).unwrap();
        detector.observe(&sig(t0, ActivityKind::Idle, 1));
        let t20 = t0 + Duration::minutes(20);
        let ret = detector.observe(&sig(t20, ActivityKind::Reading, 1));
        assert!(ret
            .iter()
            .any(|e| matches!(e.kind, MomentKind::ReturnAfterAway { away_minutes: 20 })));

        let t55 = t20 + Duration::minutes(35);
        let late = detector.observe(&sig(t55, ActivityKind::Reading, 1));
        assert!(late
            .iter()
            .any(|e| matches!(e.kind, MomentKind::LateNightDrift { local_hour: 1, .. })));
    }
}
