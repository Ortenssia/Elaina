use super::*;

pub(super) const COMMAND_CAPACITY: usize = 64;
pub(super) const PERCEPTION_CONCURRENCY: usize = 2;

pub(super) struct QueuedCommand {
    pub command: MultimodalCommand,
    pub _permit: Option<tokio::sync::OwnedSemaphorePermit>,
}

/// Fire-and-forget callers still receive a correlated terminal failure on overload.
pub(super) fn reject(bus: &EventBus, command: &MultimodalCommand, reason: &str) {
    let (cause, correlation, payload) = match command {
        MultimodalCommand::TranscribeAudio {
            causation_id,
            correlation_id,
            ..
        } => (
            causation_id,
            correlation_id,
            serde_json::json!({"capability_id": "capability.speech_recognition"}),
        ),
        MultimodalCommand::AnalyzeVision {
            causation_id,
            correlation_id,
            follow_up,
            ..
        } => {
            if follow_up.follow_up_kind == crate::interface::VisionFollowUpKind::ProactiveRoast {
                if let Some(path) = &follow_up.capture_path {
                    if let Err(error) = crate::service::media::cleanup_capture(path) {
                        tracing::warn!(%error, "Failed to clean rejected perception capture");
                    }
                }
            }
            (
                causation_id,
                correlation_id,
                serde_json::json!({
                    "capability_id": "capability.vision_analysis",
                    "follow_up_kind": follow_up.follow_up_kind.as_str(),
                    "capture_path": follow_up.capture_path,
                }),
            )
        }
        MultimodalCommand::SynthesizeSpeech {
            causation_id,
            correlation_id,
            turn_id,
            session_id,
            surface_mode,
            standalone,
            voice_language,
            ..
        } => (
            causation_id,
            correlation_id,
            serde_json::json!({
                "capability_id": "capability.speech_synthesis", "turn_id": turn_id,
                "session_id": session_id, "surface_mode": surface_mode,
                "standalone": standalone, "voice_language": voice_language,
            }),
        ),
        // Stream admission methods return Result; their owner closes the turn.
        _ => return,
    };
    emit_multimodal_lifecycle(
        bus,
        EventKind::CapabilityFailed,
        OperationStatus::Failed,
        correlation,
        cause,
        payload,
        Some(ProtocolError::new(
            crate::interface::ProtocolErrorKind::Conflict,
            "multimodal.busy",
            reason,
        )),
    );
}
