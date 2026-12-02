//! Rolling 25-minute `SharedContextStream` and cross-day `OpenThread` tracker
//! injected into Companion dialogue prompts so the companion shares the user's
//! live desktop timeline instead of speaking blindly.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::VecDeque;

use super::moment::MomentEvent;
use super::signal::{ActivityKind, AmbientSignal};

const ROLLING_WINDOW_MINUTES: i64 = 25;
const MAX_TRAJECTORY_ITEMS: usize = 12;
const MAX_MOMENT_ITEMS: usize = 6;
const MAX_OPEN_THREADS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenThread {
    pub id: String,
    pub topic: String,
    pub opened_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_mentioned_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow_up_hint: Option<String>,
    #[serde(default)]
    pub resolved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrajectorySlice {
    pub activity: ActivityKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sanitized_topic: Option<String>,
    pub started_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default)]
pub struct SharedContextStream {
    latest_signal: Option<AmbientSignal>,
    trajectory: VecDeque<TrajectorySlice>,
    recent_moments: VecDeque<MomentEvent>,
    open_threads: Vec<OpenThread>,
}

impl SharedContextStream {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a sanitized signal and any newly detected moments, pruning items outside 25 min.
    pub fn record(&mut self, signal: AmbientSignal, moments: &[MomentEvent]) {
        let now = signal.observed_at;
        self.prune(now);

        if signal.close_eyes_active {
            // Respect Close-Eyes mode immediately: clear transient desktop trace.
            self.trajectory.clear();
            self.recent_moments.clear();
            self.latest_signal = Some(signal);
            return;
        }

        if !signal.privacy_redacted {
            let merged = if let Some(back) = self.trajectory.back_mut() {
                if back.activity == signal.activity && back.app_label == signal.app_label {
                    back.last_seen_at = now;
                    if signal.sanitized_topic.is_some() {
                        back.sanitized_topic = signal.sanitized_topic.clone();
                    }
                    true
                } else {
                    false
                }
            } else {
                false
            };

            if !merged {
                self.trajectory.push_back(TrajectorySlice {
                    activity: signal.activity,
                    app_label: signal.app_label.clone(),
                    sanitized_topic: signal.sanitized_topic.clone(),
                    started_at: now,
                    last_seen_at: now,
                });
                while self.trajectory.len() > MAX_TRAJECTORY_ITEMS {
                    self.trajectory.pop_front();
                }
            }

            for moment in moments {
                self.recent_moments.push_back(moment.clone());
                while self.recent_moments.len() > MAX_MOMENT_ITEMS {
                    self.recent_moments.pop_front();
                }
            }
        }
        self.latest_signal = Some(signal);
    }

    pub fn upsert_open_thread(&mut self, thread: OpenThread) {
        if let Some(existing) = self.open_threads.iter_mut().find(|t| t.id == thread.id) {
            *existing = thread;
        } else {
            self.open_threads.push(thread);
            if self.open_threads.len() > MAX_OPEN_THREADS {
                // Drop oldest resolved first, else oldest overall.
                if let Some(pos) = self.open_threads.iter().position(|t| t.resolved) {
                    self.open_threads.remove(pos);
                } else {
                    self.open_threads.remove(0);
                }
            }
        }
    }

    pub fn resolve_open_thread(&mut self, id: &str) -> bool {
        if let Some(existing) = self.open_threads.iter_mut().find(|t| t.id == id) {
            existing.resolved = true;
            true
        } else {
            false
        }
    }

    pub fn active_open_threads(&self) -> Vec<&OpenThread> {
        self.open_threads.iter().filter(|t| !t.resolved).collect()
    }

    pub fn latest_signal(&self) -> Option<&AmbientSignal> {
        self.latest_signal.as_ref()
    }

    pub fn recent_moments(&self) -> &VecDeque<MomentEvent> {
        &self.recent_moments
    }

    fn prune(&mut self, now: DateTime<Utc>) {
        let cutoff = now - Duration::minutes(ROLLING_WINDOW_MINUTES);
        while let Some(front) = self.trajectory.front() {
            if front.last_seen_at < cutoff {
                self.trajectory.pop_front();
            } else {
                break;
            }
        }
        while let Some(front) = self.recent_moments.front() {
            if front.detected_at < cutoff {
                self.recent_moments.pop_front();
            } else {
                break;
            }
        }
    }

    /// Compact JSON snapshot (`elaina.shared-context.v1`) for dialogue prompt injection.
    pub fn to_prompt_json(&self, now: DateTime<Utc>) -> Value {
        let active_threads: Vec<Value> = self
            .active_open_threads()
            .into_iter()
            .take(3)
            .map(|t| {
                json!({
                    "topic": t.topic,
                    "ageHours": (now - t.opened_at).num_hours().max(0),
                    "followUpHint": t.follow_up_hint,
                })
            })
            .collect();

        let Some(latest) = &self.latest_signal else {
            if active_threads.is_empty() {
                return Value::Null;
            }
            return json!({
                "schema": "elaina.shared-context.v1",
                "status": "no_ambient_signal",
                "openThreads": active_threads,
            });
        };

        if latest.close_eyes_active {
            return json!({
                "schema": "elaina.shared-context.v1",
                "status": "eyes_closed",
                "openThreads": active_threads,
            });
        }

        let current_minutes = self
            .trajectory
            .back()
            .map(|slice| (now - slice.started_at).num_minutes().max(0))
            .unwrap_or(0);

        let trajectory: Vec<Value> = self
            .trajectory
            .iter()
            .rev()
            .take(5)
            .rev()
            .map(|slice| {
                json!({
                    "activity": slice.activity.label_zh(),
                    "app": slice.app_label,
                    "topic": slice.sanitized_topic,
                    "durationMinutes": (slice.last_seen_at - slice.started_at).num_minutes().max(0),
                    "minutesAgo": (now - slice.last_seen_at).num_minutes().max(0),
                })
            })
            .collect();

        let moments: Vec<Value> = self
            .recent_moments
            .iter()
            .rev()
            .take(3)
            .rev()
            .map(|m| {
                json!({
                    "summary": m.summary_zh,
                    "minutesAgo": (now - m.detected_at).num_minutes().max(0),
                })
            })
            .collect();

        json!({
            "schema": "elaina.shared-context.v1",
            "status": if latest.privacy_redacted { "privacy_redacted" } else { "active" },
            "support": latest.support,
            "currentActivity": if latest.privacy_redacted { Value::Null } else { json!(latest.activity.label_zh()) },
            "currentApp": if latest.privacy_redacted { Value::Null } else { json!(latest.app_label) },
            "currentTopic": if latest.privacy_redacted { Value::Null } else { json!(latest.sanitized_topic) },
            "currentStreakMinutes": current_minutes,
            "inMeetingOrCall": latest.in_meeting_or_call,
            "media": latest.media.as_ref().filter(|m| m.is_playing).map(|m| json!({
                "title": m.title,
                "artist": m.artist,
            })),
            "recentTrajectory": trajectory,
            "recentMoments": moments,
            "openThreads": active_threads,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::perception::SensorSupport;
    use chrono::TimeZone;

    #[test]
    fn rolling_stream_merges_consecutive_slices_and_clears_on_close_eyes() {
        let mut stream = SharedContextStream::new();
        let t0 = Utc.with_ymd_and_hms(2026, 12, 3, 15, 0, 0).unwrap();
        let s1 = AmbientSignal {
            observed_at: t0,
            support: SensorSupport::Supported,
            privacy_redacted: false,
            close_eyes_active: false,
            activity: ActivityKind::Coding,
            app_label: Some("VS Code".into()),
            sanitized_topic: Some("elaina-rs".into()),
            idle_ms: 0,
            in_meeting_or_call: false,
            media: None,
            local_hour: 15,
        };
        let mut s2 = s1.clone();
        s2.observed_at = t0 + Duration::minutes(12);
        stream.record(s1, &[]);
        stream.record(s2, &[]);

        stream.upsert_open_thread(OpenThread {
            id: "t1".into(),
            topic: "昨天调的音频延迟问题".into(),
            opened_at: t0 - Duration::hours(20),
            last_mentioned_at: None,
            follow_up_hint: Some("可以顺口问一句修好了没有".into()),
            resolved: false,
        });

        let snap = stream.to_prompt_json(t0 + Duration::minutes(12));
        assert_eq!(snap["status"], "active");
        assert_eq!(snap["currentStreakMinutes"], 12);
        assert_eq!(snap["recentTrajectory"].as_array().unwrap().len(), 1);
        assert_eq!(snap["openThreads"].as_array().unwrap().len(), 1);

        // Close-Eyes immediately purges trajectory and hides current desktop state.
        let closed = AmbientSignal {
            observed_at: t0 + Duration::minutes(13),
            support: SensorSupport::Supported,
            privacy_redacted: true,
            close_eyes_active: true,
            activity: ActivityKind::Unknown,
            app_label: None,
            sanitized_topic: None,
            idle_ms: 0,
            in_meeting_or_call: false,
            media: None,
            local_hour: 15,
        };
        stream.record(closed, &[]);
        let snap_closed = stream.to_prompt_json(t0 + Duration::minutes(13));
        assert_eq!(snap_closed["status"], "eyes_closed");
        assert!(snap_closed.get("recentTrajectory").is_none());
    }
}
