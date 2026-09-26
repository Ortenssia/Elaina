//! Perception requests run independently of the speech actor's control loop.
use super::*;

pub(super) async fn execute(
    command: MultimodalCommand,
    asr: Arc<AsrService>,
    vision: Arc<VisionService>,
    event_bus: EventBus,
) {
    match command {
        MultimodalCommand::TranscribeAudio {
            causation_id,
            correlation_id,
            pcm_bytes,
        } => {
            let op_bus = event_bus.with_context(
                "engine.multimodal",
                Some("ui.frontend".into()),
                Some(correlation_id.clone()),
                Some(causation_id.clone()),
            );
            emit_multimodal_lifecycle(
                &event_bus,
                EventKind::CapabilityStarted,
                OperationStatus::Started,
                &correlation_id,
                &causation_id,
                serde_json::json!({
                    "capability_id": "capability.speech_recognition"
                }),
                None,
            );
            match asr.transcribe_bytes(&pcm_bytes, 16000).await {
                Ok(text) => {
                    if !text.is_empty() {
                        op_bus.emit(AppEvent::Multimodal(MultimodalEvent::AsrResult {
                            text: text.clone(),
                        }));
                    }
                    emit_multimodal_lifecycle(
                        &event_bus,
                        EventKind::CapabilityFinished,
                        OperationStatus::Finished,
                        &correlation_id,
                        &causation_id,
                        serde_json::json!({
                            "capability_id": "capability.speech_recognition",
                            "text": text
                        }),
                        None,
                    );
                }
                Err(e) => {
                    emit_multimodal_lifecycle(
                        &event_bus,
                        EventKind::CapabilityFailed,
                        OperationStatus::Failed,
                        &correlation_id,
                        &causation_id,
                        serde_json::json!({
                            "capability_id": "capability.speech_recognition"
                        }),
                        Some(ProtocolError::from(&e)),
                    );
                }
            }
        }
        MultimodalCommand::AnalyzeVision {
            causation_id,
            correlation_id,
            instruction,
            image_paths,
            follow_up,
        } => {
            let proactive_capture_path = (follow_up.follow_up_kind
                == crate::interface::VisionFollowUpKind::ProactiveRoast)
                .then(|| follow_up.capture_path.clone())
                .flatten();
            let op_bus = event_bus.with_context(
                "engine.multimodal",
                Some("ui.frontend".into()),
                Some(correlation_id.clone()),
                Some(causation_id.clone()),
            );
            emit_multimodal_lifecycle(
                &event_bus,
                EventKind::CapabilityStarted,
                OperationStatus::Started,
                &correlation_id,
                &causation_id,
                serde_json::json!({
                    "capability_id": "capability.vision_analysis",
                    "image_paths": image_paths,
                    "follow_up_kind": follow_up.follow_up_kind.as_str()
                }),
                None,
            );
            match vision.describe(&instruction, &image_paths).await {
                Ok(summary) => {
                    op_bus.emit(AppEvent::Multimodal(MultimodalEvent::VisionResult {
                        summary: summary.clone(),
                        follow_up_kind: follow_up.follow_up_kind,
                        capture_path: follow_up.capture_path.clone(),
                    }));
                    emit_multimodal_lifecycle(
                        &event_bus,
                        EventKind::CapabilityFinished,
                        OperationStatus::Finished,
                        &correlation_id,
                        &causation_id,
                        serde_json::json!({
                            "capability_id": "capability.vision_analysis",
                            "summary": summary,
                            "follow_up_kind": follow_up.follow_up_kind.as_str(),
                            "capture_path": follow_up.capture_path
                        }),
                        None,
                    );
                }
                Err(e) => {
                    emit_multimodal_lifecycle(
                        &event_bus,
                        EventKind::CapabilityFailed,
                        OperationStatus::Failed,
                        &correlation_id,
                        &causation_id,
                        serde_json::json!({
                            "capability_id": "capability.vision_analysis",
                            "follow_up_kind": follow_up.follow_up_kind.as_str(),
                            "capture_path": follow_up.capture_path
                        }),
                        Some(ProtocolError::from(&e)),
                    );
                }
            }
            if let Some(path) = proactive_capture_path {
                if let Err(error) = crate::service::media::cleanup_capture(&path) {
                    tracing::warn!(
                        capture_path = %path,
                        "Failed to clean proactive vision capture after terminal handling: {error}"
                    );
                }
            }
        }
        _ => unreachable!("only perception commands enter this worker"),
    }
}
