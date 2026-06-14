//! Renderer command families.
//!
//! Commands flow from the host/supervisor to the renderer. Every command is
//! carried in a versioned [`crate::Envelope`]; this module defines the
//! strongly-typed bodies for each command `kind`.
//!
//! Protocol rules reflected here:
//! - No per-frame transforms, mouth values, raw pointer samples, or hit-region
//!   geometry may cross the process boundary.
//! - Speech control messages carry `turn_id`, `speech_id`, ordered
//!   `segment_id`, sequence, cancellation identity, and timing/envelope
//!   metadata. The renderer must not infer ordering or lifecycle from arrival
//!   timing alone.
//! - The semantic JSON control protocol must not carry base64 PCM or other
//!   large audio payloads.

use serde::{Deserialize, Serialize};

/// A command message body. The discriminant string is the envelope `kind`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "payload", rename_all = "snake_case")]
pub enum Command {
    /// Initial handshake. Establishes the session and protocol version.
    Handshake(Handshake),
    /// Replace the renderer scene atomically with a full snapshot.
    ///
    /// This is the recovery and resynchronization mechanism.
    ApplySceneSnapshot(crate::snapshot::SceneSnapshot),
    /// Load a character. The host resolves and authorizes the bundle root.
    LoadCharacter(LoadCharacter),
    /// Switch the active outfit of the current character.
    SetOutfit(SetOutfit),
    /// Update the character mood/expression state.
    SetMood(SetMood),
    /// Show or hide the character.
    SetVisibility(SetVisibility),
    /// Update the durable layout (window position/size/anchor).
    SetLayout(SetLayout),
    /// Atomically update the shared window, character, and bubble layout.
    SetPresentationLayout(crate::snapshot::PresentationLayoutSnapshot),
    /// Point gaze at a target (normalized or absolute as declared).
    SetGazeTarget(SetGazeTarget),
    /// Play a named motion once.
    PlayMotion(PlayMotion),
    /// Begin a new speech turn. Must precede any AppendSpeechSegment.
    BeginSpeech(BeginSpeech),
    /// Append an ordered, approved speech segment. Carries resource reference
    /// and timing/envelope metadata; never base64 PCM.
    AppendSpeechSegment(AppendSpeechSegment),
    /// Mark the speech as finalized; no further segments will arrive.
    CommitSpeech(CommitSpeech),
    /// Stop the active speech and cancel queued work.
    StopSpeech(StopSpeech),
    /// Show a text bubble.
    ShowBubble(ShowBubble),
    /// Hide the text bubble.
    HideBubble(HideBubble),
    /// Change platform window mode (overlay / safe-normal / hidden, etc.).
    SetPlatformMode(SetPlatformMode),
    /// Request a metrics snapshot.
    RequestMetrics(RequestMetrics),
    /// Request a clean shutdown.
    Shutdown(Shutdown),
}

/// Command discriminant labels, mirrored from [`Command`] for the envelope
/// `kind` field and for compatibility tests.
pub mod kind {
    pub const HANDSHAKE: &str = "handshake";
    pub const APPLY_SCENE_SNAPSHOT: &str = "apply_scene_snapshot";
    pub const LOAD_CHARACTER: &str = "load_character";
    pub const SET_OUTFIT: &str = "set_outfit";
    pub const SET_MOOD: &str = "set_mood";
    pub const SET_VISIBILITY: &str = "set_visibility";
    pub const SET_LAYOUT: &str = "set_layout";
    pub const SET_PRESENTATION_LAYOUT: &str = "set_presentation_layout";
    pub const SET_GAZE_TARGET: &str = "set_gaze_target";
    pub const PLAY_MOTION: &str = "play_motion";
    pub const BEGIN_SPEECH: &str = "begin_speech";
    pub const APPEND_SPEECH_SEGMENT: &str = "append_speech_segment";
    pub const COMMIT_SPEECH: &str = "commit_speech";
    pub const STOP_SPEECH: &str = "stop_speech";
    pub const SHOW_BUBBLE: &str = "show_bubble";
    pub const HIDE_BUBBLE: &str = "hide_bubble";
    pub const SET_PLATFORM_MODE: &str = "set_platform_mode";
    pub const REQUEST_METRICS: &str = "request_metrics";
    pub const SHUTDOWN: &str = "shutdown";
}

/// Re-export of the command kind label as a string for envelope construction.
pub type CommandKind = &'static str;

/// Correlation identities and metadata shared by speech-control commands.
///
/// The renderer must use these fields, not arrival timing, to order speech
/// segments and decide lifecycle. A stop carries the same `turn_id`/`speech_id`
/// as the speech it cancels so the renderer can match late segments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeechControl {
    /// Owning dialogue turn.
    pub turn_id: String,
    /// A single speech within a turn.
    pub speech_id: String,
    /// The request identity used for provider-side cancellation.
    pub request_id: String,
    /// Ordered segment index within the speech. Lower indices play first.
    pub segment_id: u32,
    /// Monotonic sequence for duplicate/out-of-order detection.
    pub sequence: u64,
    /// Optional cancellation identity for late-result discard.
    pub cancellation_id: String,
    /// Timing and envelope metadata in provider-neutral units (millis).
    pub timing: SpeechTiming,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SpeechTiming {
    /// Estimated segment duration in milliseconds.
    pub duration_ms: u32,
    /// Optional lead-in silence in milliseconds.
    pub lead_in_ms: u32,
    /// Optional crossfade duration with the previous segment in milliseconds.
    pub crossfade_ms: u32,
    /// Optional envelope samples count for lip-sync (count only, not raw PCM).
    pub envelope_hint: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handshake {
    pub session_id: String,
    pub protocol_version: crate::envelope::ProtocolVersion,
    pub host_name: String,
    pub host_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadCharacter {
    /// Approved bundle root, resolved by the host. Relative resource references
    /// inside the bundle are resolved against this root.
    pub bundle_root: String,
    /// Optional specific bundle manifest name.
    pub bundle_manifest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetOutfit {
    pub outfit_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetMood {
    pub mood: String,
    /// Blend weight 0..=1000 (per-mille) for expression blending.
    pub weight_permille: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetVisibility {
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetLayout {
    pub anchor_x: i32,
    pub anchor_y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetGazeTarget {
    /// Normalized screen target [-1000..1000] per axis.
    pub x_permille: i32,
    pub y_permille: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayMotion {
    pub motion_group: String,
    pub motion_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BeginSpeech {
    /// See [`SpeechControl`].
    #[serde(flatten)]
    pub control: SpeechControl,
    /// Approved display text for the bubble; never the raw LLM stream.
    pub display_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppendSpeechSegment {
    #[serde(flatten)]
    pub control: SpeechControl,
    /// Host-authorized relative resource reference for this segment's audio.
    /// Never base64 PCM.
    pub audio_resource: String,
    /// Text this segment speaks (for captioning only).
    pub segment_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitSpeech {
    pub turn_id: String,
    pub speech_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StopSpeech {
    pub turn_id: String,
    pub speech_id: String,
    pub cancellation_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowBubble {
    pub text: String,
    /// Display duration hint in millis. 0 = until hidden.
    pub duration_ms: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HideBubble {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetPlatformMode {
    pub mode: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestMetrics {
    /// Optional category filter; empty = all.
    pub category: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shutdown {
    pub reason: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_round_trips_through_json() {
        let cmd = Command::SetMood(SetMood {
            mood: "happy".into(),
            weight_permille: 800,
        });
        let json = serde_json::to_string(&cmd).unwrap();
        let back: Command = serde_json::from_str(&json).unwrap();
        assert_eq!(cmd, back);
        // The tag is exactly the kind string used in envelopes.
        assert!(json.contains("\"kind\":\"set_mood\""));
    }

    #[test]
    fn speech_control_carries_all_correlation_fields() {
        let body = BeginSpeech {
            control: SpeechControl {
                turn_id: "t1".into(),
                speech_id: "s1".into(),
                request_id: "r1".into(),
                segment_id: 0,
                sequence: 1,
                cancellation_id: "c1".into(),
                timing: SpeechTiming {
                    duration_ms: 1200,
                    lead_in_ms: 0,
                    crossfade_ms: 0,
                    envelope_hint: 24,
                },
            },
            display_text: "Hello.".into(),
        };
        let json = serde_json::to_string(&body).unwrap();
        for field in [
            "turn_id",
            "speech_id",
            "request_id",
            "segment_id",
            "sequence",
            "cancellation_id",
            "timing",
        ] {
            assert!(json.contains(field), "missing field {field} in {json}");
        }
    }

    #[test]
    fn speech_segment_audio_is_resource_not_payload() {
        let seg = AppendSpeechSegment {
            control: SpeechControl {
                turn_id: "t".into(),
                speech_id: "s".into(),
                request_id: "r".into(),
                segment_id: 1,
                sequence: 2,
                cancellation_id: "c".into(),
                timing: SpeechTiming::default(),
            },
            audio_resource: "speech://segment-1".into(),
            segment_text: "Hi".into(),
        };
        let json = serde_json::to_string(&seg).unwrap();
        assert!(json.contains("\"audio_resource\":\"speech://segment-1\""));
        // No base64 PCM field exists on the segment.
        assert!(!json.contains("pcm"));
        assert!(!json.contains("audio_data"));
    }

    #[test]
    fn layout_command_round_trips_with_revision() {
        let mut layout = crate::snapshot::PresentationLayoutSnapshot::default();
        layout.revision = 9;
        layout.window.width = 800;
        let command = Command::SetPresentationLayout(layout);
        let json = serde_json::to_string(&command).unwrap();
        let back: Command = serde_json::from_str(&json).unwrap();
        assert_eq!(back, command);
        assert!(json.contains("\"kind\":\"set_presentation_layout\""));
    }
}
