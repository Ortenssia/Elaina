//! Renderer event families.
//!
//! Events flow from the renderer to the host/supervisor. Every event is
//! carried in a versioned [`crate::Envelope`]; this module defines the
//! strongly-typed bodies for each event `kind`.

use serde::{Deserialize, Serialize};

/// A renderer event body. The discriminant string is the envelope `kind`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "payload", rename_all = "snake_case")]
pub enum Event {
    /// Renderer is ready after startup and capability discovery.
    Ready(Ready),
    /// Declares renderer capabilities and platform support states.
    CapabilitySnapshot(CapabilitySnapshot),
    /// Scene snapshot was applied successfully.
    SceneApplied(SceneApplied),
    /// Character finished loading.
    CharacterLoaded(CharacterLoaded),
    /// A semantic hit was detected on the character.
    Hit(Hit),
    /// A drag operation started.
    DragStarted(DragStarted),
    /// A drag operation moved.
    DragMoved(DragMoved),
    /// A drag operation finished.
    DragFinished(DragFinished),
    /// The renderer proposed an absolute shared layout during or after a
    /// native interaction.
    PresentationLayoutChanged(PresentationLayoutChanged),
    /// Speech playback started.
    SpeechStarted(SpeechLifecycle),
    /// A specific ordered speech segment started playing.
    SpeechSegmentStarted(SpeechSegment),
    /// A specific ordered speech segment finished playing.
    SpeechSegmentFinished(SpeechSegment),
    /// Speech progress (cumulative playback).
    SpeechProgress(SpeechProgress),
    /// The whole speech finished.
    SpeechFinished(SpeechLifecycle),
    /// Speech was stopped or interrupted.
    SpeechStopped(SpeechLifecycle),
    /// Periodic or on-demand metrics.
    Metrics(Metrics),
    /// A recoverable fault (e.g. device loss under retry budget).
    RecoverableFault(Fault),
    /// A fatal fault requiring restart or fallback.
    FatalFault(Fault),
    /// Shutdown completed.
    ShutdownComplete(ShutdownComplete),
}

/// Event kind labels used as envelope `kind`.
pub mod kind {
    pub const READY: &str = "ready";
    pub const CAPABILITY_SNAPSHOT: &str = "capability_snapshot";
    pub const SCENE_APPLIED: &str = "scene_applied";
    pub const CHARACTER_LOADED: &str = "character_loaded";
    pub const HIT: &str = "hit";
    pub const DRAG_STARTED: &str = "drag_started";
    pub const DRAG_MOVED: &str = "drag_moved";
    pub const DRAG_FINISHED: &str = "drag_finished";
    pub const PRESENTATION_LAYOUT_CHANGED: &str = "presentation_layout_changed";
    pub const SPEECH_STARTED: &str = "speech_started";
    pub const SPEECH_SEGMENT_STARTED: &str = "speech_segment_started";
    pub const SPEECH_SEGMENT_FINISHED: &str = "speech_segment_finished";
    pub const SPEECH_PROGRESS: &str = "speech_progress";
    pub const SPEECH_FINISHED: &str = "speech_finished";
    pub const SPEECH_STOPPED: &str = "speech_stopped";
    pub const METRICS: &str = "metrics";
    pub const RECOVERABLE_FAULT: &str = "recoverable_fault";
    pub const FATAL_FAULT: &str = "fatal_fault";
    pub const SHUTDOWN_COMPLETE: &str = "shutdown_complete";
}

/// Re-export of the event kind label as a string for envelope construction.
pub type EventKind = &'static str;

/// Platform support state. Every capability reports one of these rather than
/// silently assuming a platform behavior. Mirrors the ENGINEERING_GUIDE
/// mandatory rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupportState {
    Supported,
    Degraded,
    Unsupported,
    Unknown,
}

impl Default for SupportState {
    fn default() -> Self {
        SupportState::Unknown
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Ready {
    pub session_id: String,
    pub renderer_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CapabilitySnapshot {
    /// GPU backend in use (d3d12 / vulkan / metal / gles / unknown).
    pub gpu_backend: String,
    /// Window mode actually active (overlay / safe_normal / hidden).
    pub window_mode: String,
    pub transparency: SupportState,
    pub always_on_top: SupportState,
    pub click_through: SupportState,
    pub drag: SupportState,
    pub audio_playback: SupportState,
    pub lip_sync: SupportState,
    pub layer_shell: SupportState,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SceneApplied {
    pub sequence: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CharacterLoaded {
    pub bundle_root: String,
    pub node_count: u32,
    pub texture_count: u32,
}

/// A semantic hit zone name. The renderer performs local z-aware hit testing
/// and emits the semantic name; no geometry crosses the boundary.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Hit {
    pub zone: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DragStarted {
    pub origin_x: i32,
    pub origin_y: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DragMoved {
    pub delta_x: i32,
    pub delta_y: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DragFinished {
    pub final_x: i32,
    pub final_y: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresentationLayoutChanged {
    pub layout: crate::snapshot::PresentationLayoutSnapshot,
    pub base_revision: u64,
    pub source: String,
    pub interaction_id: String,
    pub preview_sequence: u64,
    pub committed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SpeechLifecycle {
    pub turn_id: String,
    pub speech_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SpeechSegment {
    pub turn_id: String,
    pub speech_id: String,
    pub segment_id: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SpeechProgress {
    pub turn_id: String,
    pub speech_id: String,
    pub played_ms: u32,
    pub total_ms: u32,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Metrics {
    pub frame_p50_ms: f64,
    pub frame_p95_ms: f64,
    pub present_count: u64,
    pub idle_visible_cpu_permille: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Fault {
    pub code: String,
    pub message: String,
    pub recoverable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ShutdownComplete {
    pub reason: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_round_trips_through_json() {
        let ev = Event::CapabilitySnapshot(CapabilitySnapshot {
            gpu_backend: "vulkan".into(),
            window_mode: "safe_normal".into(),
            transparency: SupportState::Degraded,
            always_on_top: SupportState::Unsupported,
            click_through: SupportState::Supported,
            drag: SupportState::Supported,
            audio_playback: SupportState::Supported,
            lip_sync: SupportState::Unknown,
            layer_shell: SupportState::Unsupported,
        });
        let json = serde_json::to_string(&ev).unwrap();
        let back: Event = serde_json::from_str(&json).unwrap();
        assert_eq!(ev, back);
        assert!(json.contains("\"kind\":\"capability_snapshot\""));
        assert!(json.contains("\"transparency\":\"degraded\""));
    }

    #[test]
    fn support_state_serializes_as_snake_case() {
        let s = serde_json::to_string(&SupportState::Unsupported).unwrap();
        assert_eq!(s, "\"unsupported\"");
    }

    #[test]
    fn layout_event_round_trips_with_revision() {
        let mut layout = crate::snapshot::PresentationLayoutSnapshot::default();
        layout.revision = 5;
        let event = Event::PresentationLayoutChanged(PresentationLayoutChanged {
            base_revision: layout.revision,
            layout,
            source: "renderer.native".into(),
            interaction_id: "native-drag-1".into(),
            preview_sequence: 3,
            committed: false,
        });
        let json = serde_json::to_string(&event).unwrap();
        let back: Event = serde_json::from_str(&json).unwrap();
        assert_eq!(back, event);
        assert!(json.contains("\"kind\":\"presentation_layout_changed\""));
    }
}
