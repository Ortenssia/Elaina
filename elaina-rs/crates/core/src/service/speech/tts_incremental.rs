//! Incremental speech runtime contracts (Slice 7.1).
//!
//! This module is **additive**: it defines the ordered-speech-segment DTOs,
//! lifecycle events, correlation identities, open provider capability/status
//! contract, and bounded-cache configuration/metrics that the later slices
//! (7.2 planner, 7.3 provider lifecycle, 7.4 renderer playback, 7.5
//! acceptance) build on. It does **not** touch the existing complete-WAV path
//! (`TtsService::synthesize`, `TtsProvider::synthesize`, `MultimodalEvent`, or
//! any command surface) — those remain the production path until the
//! incremental acceptance gates close.
//!
//! Correlation identities (turn / speech / request / provider-job / segment /
//! playback) are carried end-to-end so ordering and lifecycle are never
//! inferred from arrival timing. The renderer and dialogue contracts stay
//! provider-neutral: provider-specific behavior is behind the open speech
//! runtime adapter.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Correlation identities.
// ---------------------------------------------------------------------------

/// Owning dialogue turn. A turn may contain more than one speech.
pub type TurnId = String;
/// A single speech within a turn.
pub type SpeechId = String;
/// A single synthesis request to a provider. One speech may issue several.
pub type RequestId = String;
/// A provider-side job identity used for backend cancellation.
pub type ProviderJobId = String;
/// Ordered segment index within a speech. Lower indices play first.
pub type SegmentId = u32;
/// Identity used to discard late results safely after cancellation.
pub type CancellationId = String;

/// The full correlation bundle carried by every ordered segment and lifecycle
/// event. The renderer uses these (not arrival timing) to order segments and
/// decide lifecycle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeechCorrelation {
    pub turn_id: TurnId,
    pub speech_id: SpeechId,
    pub request_id: RequestId,
    pub segment_id: SegmentId,
    /// Monotonic per-speech sequence for duplicate/out-of-order detection.
    pub sequence: u64,
    pub cancellation_id: CancellationId,
}

// ---------------------------------------------------------------------------
// Ordered speech segment.
// ---------------------------------------------------------------------------

/// An approved, ordered, speakable segment. Audio is referenced by a
/// host-authorized resource (a relative WAV path under the approved cache
/// root), never carried inline as base64 PCM over the semantic control path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeechSegment {
    #[serde(flatten)]
    pub correlation: SpeechCorrelation,
    /// Approved display text for this segment (captioning). Never the raw LLM
    /// stream; the stable-sentence committer (Slice 7.2) validates it.
    pub text: String,
    /// Host-authorized relative audio resource reference
    /// (e.g. `tts_cache/segment_<hash>.wav`).
    pub audio_resource: String,
    /// Estimated duration in milliseconds.
    pub duration_ms: u32,
    /// Optional crossfade with the previous segment in milliseconds.
    pub crossfade_ms: u32,
    /// True once the speech owning this segment is finalized (no further
    /// segments will arrive). Used for the finalized-one-segment exception.
    pub speech_finalized: bool,
}

// ---------------------------------------------------------------------------
// Incremental speech lifecycle events.
// ---------------------------------------------------------------------------

/// Lifecycle events emitted by the incremental speech runtime. These are
/// **additive** to the existing `MultimodalEvent::{TtsSynthesized, TtsError,
/// TtsCancelled}`; the legacy path keeps its events unchanged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IncrementalSpeechEvent {
    /// A new speech turn was begun.
    SpeechStarted {
        turn_id: TurnId,
        speech_id: SpeechId,
    },
    /// A specific ordered segment began playing.
    SegmentStarted {
        turn_id: TurnId,
        speech_id: SpeechId,
        segment_id: SegmentId,
    },
    /// A specific ordered segment finished playing.
    SegmentFinished {
        turn_id: TurnId,
        speech_id: SpeechId,
        segment_id: SegmentId,
    },
    /// Cumulative playback progress.
    Progress {
        turn_id: TurnId,
        speech_id: SpeechId,
        played_ms: u32,
        total_ms: u32,
    },
    /// The whole speech finished.
    SpeechFinished {
        turn_id: TurnId,
        speech_id: SpeechId,
    },
    /// Speech was stopped or interrupted.
    SpeechStopped {
        turn_id: TurnId,
        speech_id: SpeechId,
        reason: StopReason,
    },
    /// A provider job failed; the runtime decides fallback per policy.
    SegmentFailed {
        turn_id: TurnId,
        speech_id: SpeechId,
        segment_id: SegmentId,
        provider: String,
        error: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    /// User-issued stop.
    UserStop,
    /// A replacement superseded this speech.
    Replacement,
    /// An interruption cancelled this speech.
    Interruption,
    /// A renderer/device fault.
    DeviceFault,
}

// ---------------------------------------------------------------------------
// Provider capability + status contract (open, provider-neutral).
// ---------------------------------------------------------------------------

/// Capabilities a provider declares. Existing providers default to the
/// complete-WAV shape; incremental providers declare segment output and
/// streaming. The runtime routes based on these flags, never on provider id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncrementalProviderCapability {
    pub provider_id: String,
    /// Produces ordered segments rather than a single complete WAV.
    pub supports_segment_output: bool,
    /// Backend streaming synthesis (chunked HTTP response, etc.).
    pub supports_backend_streaming: bool,
    /// Backend-side job cancellation (vs. cooperative polling).
    pub supports_cancellation: bool,
    /// Max concurrent inference jobs the provider supports safely.
    pub max_parallelism: u32,
    /// Model lifecycle policy this provider honors.
    pub model_lifecycle: ModelLifecyclePolicy,
    /// Output format identifiers the provider produces (e.g. `["wav"]`).
    pub output_formats: Vec<String>,
}

impl IncrementalProviderCapability {
    /// Default capability for a complete-WAV-only provider. This is what the
    /// existing Style-Bert-VITS2 and GPT-SoVITS adapters declare until Slice
    /// 7.3 upgrades them.
    pub fn legacy_complete_wav(provider_id: impl Into<String>) -> Self {
        Self {
            provider_id: provider_id.into(),
            supports_segment_output: false,
            supports_backend_streaming: false,
            supports_cancellation: false,
            max_parallelism: 1,
            model_lifecycle: ModelLifecyclePolicy::AlwaysHot,
            output_formats: vec!["wav".into()],
        }
    }
}

/// Hot/warm/cold model lifecycle policy. Only the selected primary model is
/// hot by default; backups are warm or cold per measured latency/occupancy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelLifecyclePolicy {
    /// Always resident (current default for both providers).
    AlwaysHot,
    /// Hot while in use, unloaded after an idle timeout.
    HotWithIdleUnload,
    /// Cold-start on demand.
    ColdOnDemand,
}

/// Runtime state of a provider/model. Surfaced in diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelState {
    Hot,
    Warm,
    Cold,
    Failed,
    Unknown,
}

/// A provider/model health snapshot used for circuit-breaker routing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderHealth {
    pub provider_id: String,
    pub model_identity: String,
    pub state: ModelState,
    /// Consecutive failures; the runtime opens the circuit above a threshold.
    pub consecutive_failures: u32,
    /// True while the circuit is open (requests route around the provider).
    pub circuit_open: bool,
}

impl ProviderHealth {
    pub fn healthy(provider_id: impl Into<String>, model_identity: impl Into<String>) -> Self {
        Self {
            provider_id: provider_id.into(),
            model_identity: model_identity.into(),
            state: ModelState::Hot,
            consecutive_failures: 0,
            circuit_open: false,
        }
    }
}

// ---------------------------------------------------------------------------
// Bounded speech cache configuration + metrics (contracts only).
// ---------------------------------------------------------------------------

/// Configurable bounds for the speech cache. The current cache is unbounded
/// (no LRU/TTL/size cap); Slice 7.3 enforces these and Slice 7.5 retires the
/// unbounded behavior only after compatibility evidence closes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeechCacheConfig {
    /// Maximum number of cached files. 0 = unlimited (legacy behavior).
    pub max_files: u32,
    /// Maximum total bytes. 0 = unlimited (legacy behavior).
    pub max_bytes: u64,
    /// TTL in seconds. 0 = no expiry.
    pub ttl_seconds: u64,
    /// Enable segment-level caching in addition to full-output caching.
    pub enable_segment_cache: bool,
}

impl Default for SpeechCacheConfig {
    fn default() -> Self {
        // Conservative defaults; the maintainer tunes these against measured
        // hit rates in Slice 7.3/7.5.
        Self {
            max_files: 2000,
            max_bytes: 1024 * 1024 * 1024, // 1 GiB
            ttl_seconds: 0,
            enable_segment_cache: false,
        }
    }
}

/// Cache metrics reported on demand and in diagnostics.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeechCacheMetrics {
    pub files_full_output: u32,
    pub files_segment: u32,
    pub bytes: u64,
    pub hits_full_output: u64,
    pub hits_segment: u64,
    pub misses: u64,
    pub evictions: u64,
}

/// Speech-runtime metrics snapshot. Filled with `unknown`-as-zero for metrics
/// that cannot yet be observed against the legacy path (Slice 7.1 records
/// baseline; 7.2+ populates real values).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SpeechRuntimeMetrics {
    pub cache: SpeechCacheMetrics,
    /// Provider-id -> health snapshot.
    pub providers: HashMap<String, ProviderHealth>,
    /// Active in-flight speech count.
    pub active_speeches: u32,
    /// Segments synthesized but not yet played.
    pub buffered_segments: u32,
    /// Segments currently playing.
    pub playing_segments: u32,
}

// ---------------------------------------------------------------------------
// Synthesis scheduling policy (Slice 7.2 fills the planner; the contract is
// declared here so the runtime and the planner agree).
// ---------------------------------------------------------------------------

/// Bounded synthesis scheduling policy. Mirrors the planning record's
/// startup-buffer and ahead-buffer invariants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SynthesisSchedulePolicy {
    /// Number of completed segments required before multi-segment playback
    /// may begin. The planning record fixes this at 2 (the two-completed-
    /// segment startup buffer). A finalized one-segment speech is the only
    /// default exception.
    pub startup_buffer_segments: u32,
    /// Minimum completed segments to maintain ahead of the active segment
    /// during playback.
    pub ahead_buffer_segments: u32,
    /// Maximum additional segments permitted in inference beyond the active
    /// and ahead buffers. Default 1; unbounded parallelism is not enabled.
    pub max_extra_in_flight: u32,
}

impl Default for SynthesisSchedulePolicy {
    fn default() -> Self {
        Self {
            startup_buffer_segments: 2,
            ahead_buffer_segments: 1,
            max_extra_in_flight: 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correlation_serializes_with_all_identities() {
        let c = SpeechCorrelation {
            turn_id: "t1".into(),
            speech_id: "s1".into(),
            request_id: "r1".into(),
            segment_id: 0,
            sequence: 1,
            cancellation_id: "c1".into(),
        };
        let json = serde_json::to_string(&c).unwrap();
        for field in [
            "turn_id",
            "speech_id",
            "request_id",
            "segment_id",
            "sequence",
            "cancellation_id",
        ] {
            assert!(json.contains(field), "missing {field}");
        }
        let back: SpeechCorrelation = serde_json::from_str(&json).unwrap();
        assert_eq!(c, back);
    }

    #[test]
    fn segment_audio_is_resource_not_inline() {
        let seg = SpeechSegment {
            correlation: SpeechCorrelation {
                turn_id: "t".into(),
                speech_id: "s".into(),
                request_id: "r".into(),
                segment_id: 1,
                sequence: 2,
                cancellation_id: "c".into(),
            },
            text: "Hi".into(),
            audio_resource: "tts_cache/segment_abc.wav".into(),
            duration_ms: 1200,
            crossfade_ms: 0,
            speech_finalized: false,
        };
        let json = serde_json::to_string(&seg).unwrap();
        assert!(json.contains("\"audio_resource\":\"tts_cache/segment_abc.wav\""));
        // No base64 PCM field exists.
        assert!(!json.contains("pcm"));
        assert!(!json.contains("audio_data"));
    }

    #[test]
    fn legacy_provider_capability_defaults_to_complete_wav() {
        let cap = IncrementalProviderCapability::legacy_complete_wav("style-bert-vits2-jpextra");
        assert!(!cap.supports_segment_output);
        assert!(!cap.supports_backend_streaming);
        assert!(!cap.supports_cancellation);
        assert_eq!(cap.max_parallelism, 1);
        assert_eq!(cap.model_lifecycle, ModelLifecyclePolicy::AlwaysHot);
        assert_eq!(cap.output_formats, vec!["wav".to_string()]);
    }

    #[test]
    fn schedule_policy_defaults_match_planning_record() {
        let p = SynthesisSchedulePolicy::default();
        assert_eq!(p.startup_buffer_segments, 2);
        assert_eq!(p.ahead_buffer_segments, 1);
        assert_eq!(p.max_extra_in_flight, 1);
    }

    #[test]
    fn cache_config_defaults_are_bounded() {
        let c = SpeechCacheConfig::default();
        assert!(c.max_files > 0);
        assert!(c.max_bytes > 0);
        assert!(!c.enable_segment_cache);
    }

    #[test]
    fn provider_health_healthy_starts_hot_with_closed_circuit() {
        let h = ProviderHealth::healthy("p", "m");
        assert_eq!(h.state, ModelState::Hot);
        assert!(!h.circuit_open);
        assert_eq!(h.consecutive_failures, 0);
    }

    #[test]
    fn incremental_events_round_trip() {
        let ev = IncrementalSpeechEvent::SegmentStarted {
            turn_id: "t".into(),
            speech_id: "s".into(),
            segment_id: 3,
        };
        let json = serde_json::to_string(&ev).unwrap();
        let back: IncrementalSpeechEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(ev, back);
    }
}
