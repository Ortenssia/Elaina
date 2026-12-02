//! Runtime `PerceptionHub`: coordinates Tier-0 OS samples, `PrivacyGuard`,
//! local `MomentDetector`, and rolling `SharedContextStream`.

use chrono::{DateTime, Utc};
use serde_json::{json, Value};

use crate::domain::perception::{
    sanitize_sample, AmbientSignal, MomentDetector, MomentEvent, OpenThread, PrivacyGuard,
    RawEnvironmentSample, SharedContextStream,
};
use crate::interface::command::AppCommand;
use crate::{AppError, Result};

#[derive(Debug, Default)]
pub struct PerceptionHub {
    pub privacy: PrivacyGuard,
    pub detector: MomentDetector,
    pub stream: SharedContextStream,
}

impl PerceptionHub {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn observe(
        &mut self,
        sample: &RawEnvironmentSample,
        now: DateTime<Utc>,
        local_hour: u8,
    ) -> (AmbientSignal, Vec<MomentEvent>) {
        let signal = sanitize_sample(sample, &self.privacy, now, local_hour);
        let moments = self.detector.observe(&signal);
        self.stream.record(signal.clone(), &moments);
        (signal, moments)
    }

    pub fn set_close_eyes(&mut self, enabled: bool, now: DateTime<Utc>, local_hour: u8) {
        self.privacy.close_eyes = enabled;
        if enabled {
            let masked = AmbientSignal {
                observed_at: now,
                support: self
                    .stream
                    .latest_signal()
                    .map(|s| s.support)
                    .unwrap_or_default(),
                privacy_redacted: true,
                close_eyes_active: true,
                activity: crate::domain::perception::ActivityKind::Unknown,
                app_label: None,
                sanitized_topic: None,
                idle_ms: 0,
                in_meeting_or_call: false,
                media: None,
                local_hour,
            };
            self.stream.record(masked, &[]);
        }
    }

    pub fn prompt_snapshot(&self, now: DateTime<Utc>) -> Value {
        self.stream.to_prompt_json(now)
    }

    pub fn status_snapshot(&self, now: DateTime<Utc>) -> Value {
        json!({
            "closeEyes": self.privacy.close_eyes,
            "customBlacklist": self.privacy.custom_blacklist,
            "sharedContext": self.stream.to_prompt_json(now),
            "openThreads": self.stream.active_open_threads(),
        })
    }
}

impl super::AppRuntime {
    pub(in crate::runtime) fn dispatch_perception_read(&self, scope: &str) -> Option<Result<Value>> {
        if scope != "ambient_perception" {
            return None;
        }
        let posture = self
            .presence
            .lock()
            .map(|p| p.current_posture)
            .unwrap_or_default();
        Some(
            self.perception
                .lock()
                .map(|hub| {
                    let mut snap = hub.status_snapshot(Utc::now());
                    snap["currentPosture"] = json!(posture);
                    snap
                })
                .map_err(|_| AppError::Other("PerceptionHub lock poisoned".into())),
        )
    }

    pub(in crate::runtime) fn dispatch_perception_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        match action {
            "set_close_eyes" => {
                let Some(enabled) = command.payload.get("enabled").and_then(Value::as_bool) else {
                    return Some(Err(AppError::Parse(
                        "set_close_eyes requires boolean 'enabled'".into(),
                    )));
                };
                let now = Utc::now();
                let hour = self
                    .lumos
                    .read()
                    .map(|e| e.state.time_context.local_hour)
                    .unwrap_or(12);
                let result = self
                    .perception
                    .lock()
                    .map(|mut hub| {
                        hub.set_close_eyes(enabled, now, hour);
                        hub.status_snapshot(now)
                    })
                    .map_err(|_| AppError::Other("PerceptionHub lock poisoned".into()));
                if let Ok(mut snap) = result {
                    let posture = if enabled {
                        crate::engine::presence::CompanionPosture::EyesClosed
                    } else {
                        crate::engine::presence::CompanionPosture::IdleCalm
                    };
                    if let Ok(mut presence) = self.presence.lock() {
                        presence.current_posture = posture;
                    }
                    snap["currentPosture"] = json!(posture);
                    self.event_bus.emit_object(
                        crate::interface::ObjectEvent::new(
                            crate::interface::new_protocol_id("evt"),
                            "engine.presence",
                            crate::interface::EventKind::StateChanged,
                        )
                        .with_payload(json!({
                            "posture": posture,
                            "presenceLevel": crate::domain::stage::PresenceLevel::L0Silent,
                            "microThought": Value::Null,
                            "moodHint": Value::Null,
                            "closeEyes": enabled,
                        })),
                    );
                    Some(Ok(snap))
                } else {
                    Some(result)
                }
            }
            "update_privacy_blacklist" => {
                let Some(items) = command
                    .payload
                    .get("blacklist")
                    .and_then(Value::as_array)
                else {
                    return Some(Err(AppError::Parse(
                        "update_privacy_blacklist requires array 'blacklist'".into(),
                    )));
                };
                let cleaned: Vec<String> = items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty() && s.len() <= 128)
                    .take(64)
                    .collect();
                let now = Utc::now();
                Some(
                    self.perception
                        .lock()
                        .map(|mut hub| {
                            hub.privacy.custom_blacklist = cleaned;
                            hub.status_snapshot(now)
                        })
                        .map_err(|_| AppError::Other("PerceptionHub lock poisoned".into())),
                )
            }
            "upsert_open_thread" => {
                let topic = command
                    .payload
                    .get("topic")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("");
                if topic.is_empty() || topic.chars().count() > 200 {
                    return Some(Err(AppError::Parse(
                        "upsert_open_thread requires non-empty 'topic' (<= 200 chars)".into(),
                    )));
                }
                let id = command
                    .payload
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| crate::interface::new_protocol_id("thread"));
                let follow_up_hint = command
                    .payload
                    .get("follow_up_hint")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let now = Utc::now();
                Some(
                    self.perception
                        .lock()
                        .map(|mut hub| {
                            hub.stream.upsert_open_thread(OpenThread {
                                id,
                                topic: topic.to_string(),
                                opened_at: now,
                                last_mentioned_at: None,
                                follow_up_hint,
                                resolved: false,
                            });
                            hub.status_snapshot(now)
                        })
                        .map_err(|_| AppError::Other("PerceptionHub lock poisoned".into())),
                )
            }
            "resolve_open_thread" => {
                let id = command
                    .payload
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("");
                if id.is_empty() {
                    return Some(Err(AppError::Parse(
                        "resolve_open_thread requires non-empty 'id'".into(),
                    )));
                }
                let now = Utc::now();
                Some(
                    self.perception
                        .lock()
                        .map(|mut hub| {
                            let resolved = hub.stream.resolve_open_thread(id);
                            json!({
                                "resolved": resolved,
                                "status": hub.status_snapshot(now),
                            })
                        })
                        .map_err(|_| AppError::Other("PerceptionHub lock poisoned".into())),
                )
            }
            _ => None,
        }
    }
}
