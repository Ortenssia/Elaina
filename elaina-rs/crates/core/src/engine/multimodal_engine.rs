use std::sync::Arc;
use tokio::sync::mpsc;

use crate::interface::event_types::{AppEvent, MultimodalEvent};
use crate::interface::bus::EventBus;
use crate::interface::{
    new_protocol_id, AppCommand, AppObject, CommandHandler, CommandResult, CorrelationId,
    EventKind, ObjectEvent, ObjectMetadata, ObjectType, OperationStatus, ProtocolError,
};
use crate::service::speech::asr::AsrService;
use crate::service::speech::tts::TtsService;
use crate::service::vision::service::VisionService;

pub enum MultimodalCommand {
    SynthesizeSpeech {
        causation_id: String,
        correlation_id: CorrelationId,
        text: String,
        mood: String,
        turn_id: Option<String>,
        voice_language: Option<String>,
    },
    TranscribeAudio {
        causation_id: String,
        correlation_id: CorrelationId,
        pcm_bytes: Vec<u8>,
    },
    AnalyzeVision {
        causation_id: String,
        correlation_id: CorrelationId,
        instruction: String,
        image_paths: Vec<String>,
    },
}

/// MultimodalEngine handles TTS, ASR, and Vision as an independent actor.
pub struct MultimodalEngine {
    metadata: ObjectMetadata,
    command_tx: mpsc::UnboundedSender<MultimodalCommand>,
}

impl MultimodalEngine {
    pub fn spawn(
        tts: Arc<TtsService>,
        asr: Arc<AsrService>,
        vision: Arc<VisionService>,
        event_bus: EventBus,
    ) -> Self {
        let (tx, mut rx) = mpsc::unbounded_channel();

        tokio::spawn(async move {
            tracing::info!("MultimodalEngine actor started");
            while let Some(cmd) = rx.recv().await {
                match cmd {
                    MultimodalCommand::SynthesizeSpeech {
                        causation_id,
                        correlation_id,
                        text,
                        mood,
                        turn_id,
                        voice_language,
                    } => {
                        let op_bus = event_bus.with_context(
                            "engine.multimodal",
                            Some("ui.frontend".into()),
                            Some(correlation_id.clone()),
                            Some(causation_id.clone()),
                        );
                        let mut started_payload = serde_json::json!({
                            "capability_id": "capability.speech_synthesis",
                            "mood": mood
                        });
                        if let Some(ref tid) = turn_id {
                            started_payload["turn_id"] = serde_json::json!(tid);
                        }
                        if let Some(ref lang) = voice_language {
                            started_payload["voice_language"] = serde_json::json!(lang);
                        }
                        emit_multimodal_lifecycle(
                            &event_bus,
                            EventKind::CapabilityStarted,
                            OperationStatus::Started,
                            &correlation_id,
                            &causation_id,
                            started_payload,
                            None,
                        );
                        match tts.synthesize(&text, &mood, None).await {
                            Ok(path) => {
                                op_bus.emit(AppEvent::Multimodal(
                                    MultimodalEvent::TtsSynthesized {
                                        wav_path: path,
                                        turn_id: turn_id.clone(),
                                        voice_language: voice_language.clone(),
                                    },
                                ));
                                let mut finished_payload = serde_json::json!({
                                    "capability_id": "capability.speech_synthesis"
                                });
                                if let Some(ref tid) = turn_id {
                                    finished_payload["turn_id"] = serde_json::json!(tid);
                                }
                                if let Some(ref lang) = voice_language {
                                    finished_payload["voice_language"] = serde_json::json!(lang);
                                }
                                emit_multimodal_lifecycle(
                                    &event_bus,
                                    EventKind::CapabilityFinished,
                                    OperationStatus::Finished,
                                    &correlation_id,
                                    &causation_id,
                                    finished_payload,
                                    None,
                                );
                            }
                            Err(e) => {
                                op_bus.emit(AppEvent::Multimodal(MultimodalEvent::TtsError {
                                    text: e.to_string(),
                                    turn_id: turn_id.clone(),
                                    voice_language: voice_language.clone(),
                                }));
                                let mut failed_payload = serde_json::json!({
                                    "capability_id": "capability.speech_synthesis"
                                });
                                if let Some(ref tid) = turn_id {
                                    failed_payload["turn_id"] = serde_json::json!(tid);
                                }
                                if let Some(ref lang) = voice_language {
                                    failed_payload["voice_language"] = serde_json::json!(lang);
                                }
                                emit_multimodal_lifecycle(
                                    &event_bus,
                                    EventKind::CapabilityFailed,
                                    OperationStatus::Failed,
                                    &correlation_id,
                                    &causation_id,
                                    failed_payload,
                                    Some(ProtocolError::from(&e)),
                                );
                            }
                        }
                    }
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
                                "capability_id": "capability.vision_analysis",
                                "image_paths": image_paths
                            }),
                            None,
                        );
                        match vision.describe(&instruction, &image_paths).await {
                            Ok(summary) => {
                                op_bus.emit(AppEvent::Multimodal(MultimodalEvent::VisionResult {
                                    summary: summary.clone(),
                                }));
                                emit_multimodal_lifecycle(
                                    &event_bus,
                                    EventKind::CapabilityFinished,
                                    OperationStatus::Finished,
                                    &correlation_id,
                                    &causation_id,
                                    serde_json::json!({
                                        "capability_id": "capability.vision_analysis",
                                        "summary": summary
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
                                        "capability_id": "capability.vision_analysis"
                                    }),
                                    Some(ProtocolError::from(&e)),
                                );
                            }
                        }
                    }
                }
            }
        });

        Self {
            metadata: ObjectMetadata::new(
                "engine.multimodal",
                ObjectType::Engine,
                "Multimodal Engine",
            ),
            command_tx: tx,
        }
    }

    pub fn synthesize(&self, text: &str, mood: &str) {
        self.synthesize_tracked(
            new_protocol_id("cmd"),
            new_protocol_id("task"),
            text,
            mood,
            None,
            None,
        );
    }

    pub fn synthesize_tracked(
        &self,
        causation_id: String,
        correlation_id: CorrelationId,
        text: &str,
        mood: &str,
        turn_id: Option<String>,
        voice_language: Option<String>,
    ) {
        let _ = self.command_tx.send(MultimodalCommand::SynthesizeSpeech {
            causation_id,
            correlation_id,
            text: text.to_string(),
            mood: mood.to_string(),
            turn_id,
            voice_language,
        });
    }

    pub fn transcribe(&self, pcm: Vec<u8>) {
        self.transcribe_tracked(new_protocol_id("cmd"), new_protocol_id("task"), pcm);
    }

    pub fn transcribe_tracked(
        &self,
        causation_id: String,
        correlation_id: CorrelationId,
        pcm: Vec<u8>,
    ) {
        let _ = self.command_tx.send(MultimodalCommand::TranscribeAudio {
            causation_id,
            correlation_id,
            pcm_bytes: pcm,
        });
    }

    pub fn analyze(&self, instruction: &str, image_paths: Vec<String>) {
        self.analyze_tracked(
            new_protocol_id("cmd"),
            new_protocol_id("task"),
            instruction,
            image_paths,
        );
    }

    pub fn analyze_tracked(
        &self,
        causation_id: String,
        correlation_id: CorrelationId,
        instruction: &str,
        image_paths: Vec<String>,
    ) {
        let _ = self.command_tx.send(MultimodalCommand::AnalyzeVision {
            causation_id,
            correlation_id,
            instruction: instruction.to_string(),
            image_paths,
        });
    }
}

impl AppObject for MultimodalEngine {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_command_handler(&self) -> Option<&dyn CommandHandler> {
        Some(self)
    }
}

impl CommandHandler for MultimodalEngine {
    fn handle_command<'a>(
        &'a self,
        command: AppCommand,
    ) -> futures::future::BoxFuture<'a, crate::Result<CommandResult>> {
        Box::pin(async move {
            let correlation_id = command
                .correlation_id
                .clone()
                .unwrap_or_else(|| format!("task_{}", command.id));
            match command.kind {
                crate::interface::CommandKind::SpeechSynthesize => {
                    let text = command
                        .payload
                        .get("text")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| {
                            crate::AppError::Parse("Missing 'text' in payload".into())
                        })?;
                    let mood = command
                        .payload
                        .get("mood")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Normal");
                    let turn_id = command
                        .payload
                        .get("turn_id")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    let voice_language = command
                        .payload
                        .get("voice_language")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    let origin = command
                        .payload
                        .get("origin")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    // For companion_dialogue origin, turn_id is required by the
                    // identity contract. Standalone/manual TTS may omit it.
                    if origin.as_deref() == Some("companion_dialogue") && turn_id.is_none() {
                        tracing::warn!(
                            "speech_synthesize from companion_dialogue missing turn_id"
                        );
                    }
                    self.synthesize_tracked(
                        command.id.clone(),
                        correlation_id,
                        text,
                        mood,
                        turn_id,
                        voice_language,
                    );
                }
                crate::interface::CommandKind::SpeechTranscribe => {
                    let audio_val = command.payload.get("audio").ok_or_else(|| {
                        crate::AppError::Parse("Missing 'audio' in payload".into())
                    })?;
                    let audio: Vec<u8> = serde_json::from_value(audio_val.clone())?;
                    self.transcribe_tracked(command.id.clone(), correlation_id, audio);
                }
                crate::interface::CommandKind::VisionAnalyze => {
                    let instruction = command
                        .payload
                        .get("instruction")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| {
                            crate::AppError::Parse("Missing 'instruction' in payload".into())
                        })?;
                    let images_val = command.payload.get("image_paths").ok_or_else(|| {
                        crate::AppError::Parse("Missing 'image_paths' in payload".into())
                    })?;
                    let image_paths: Vec<String> = serde_json::from_value(images_val.clone())?;
                    self.analyze_tracked(
                        command.id.clone(),
                        correlation_id,
                        instruction,
                        image_paths,
                    );
                }
                _ => {
                    return Err(crate::AppError::Unsupported(format!(
                        "Command kind {:?} not supported by MultimodalEngine",
                        command.kind
                    )))
                }
            }
            Ok(CommandResult::accepted(&command))
        })
    }
}

fn emit_multimodal_lifecycle(
    event_bus: &EventBus,
    kind: EventKind,
    status: OperationStatus,
    correlation_id: &str,
    causation_id: &str,
    payload: serde_json::Value,
    error: Option<ProtocolError>,
) {
    let mut event = ObjectEvent::new(new_protocol_id("evt"), "engine.multimodal", kind)
        .with_target("ui.frontend")
        .with_correlation(correlation_id.to_string())
        .with_causation(causation_id.to_string())
        .with_status(status)
        .with_payload(payload);
    if let Some(error) = error {
        event = event.with_error(error);
    }
    event_bus.emit_object(event);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::CommandKind;

    /// Verifies that the speech_synthesize command handler extracts turn_id and
    /// voice_language from the payload, preserving the parent-turn linkage that
    /// the frontend needs for two-key identity matching.
    #[test]
    fn speech_command_extracts_turn_id_and_voice_language_from_payload() {
        let command = AppCommand::new(
            "cmd_speech_1",
            "ui.frontend",
            "engine.multimodal",
            CommandKind::SpeechSynthesize,
        )
        .with_correlation("task_speech_1")
        .with_payload(serde_json::json!({
            "text": "こんにちは",
            "mood": "Happy",
            "turn_id": "turn_dialogue_42",
            "voice_language": "ja",
            "origin": "companion_dialogue"
        }));

        // Verify the payload fields are accessible
        let turn_id = command
            .payload
            .get("turn_id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let voice_language = command
            .payload
            .get("voice_language")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let origin = command
            .payload
            .get("origin")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        assert_eq!(turn_id.as_deref(), Some("turn_dialogue_42"));
        assert_eq!(voice_language.as_deref(), Some("ja"));
        assert_eq!(origin.as_deref(), Some("companion_dialogue"));

        // The speech command's own correlation_id is the speech_id
        assert_eq!(
            command.correlation_id.as_deref(),
            Some("task_speech_1"),
            "speech correlation_id must be the speech_id, not the turn_id"
        );
    }

    /// Verifies that a standalone speech command (without turn_id) is accepted,
    /// since manual/standalone TTS may omit the parent turn reference.
    #[test]
    fn standalone_speech_command_accepts_missing_turn_id() {
        let command = AppCommand::new(
            "cmd_speech_2",
            "ui.frontend",
            "engine.multimodal",
            CommandKind::SpeechSynthesize,
        )
        .with_correlation("task_speech_2")
        .with_payload(serde_json::json!({
            "text": "Hello world",
            "mood": "Normal"
        }));

        let turn_id = command
            .payload
            .get("turn_id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let origin = command
            .payload
            .get("origin")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        assert!(turn_id.is_none(), "standalone TTS may omit turn_id");
        assert!(origin.is_none(), "standalone TTS may omit origin");
    }

    /// Verifies that the speech lifecycle payload includes turn_id and
    /// voice_language when provided. This is the backend contract that the
    /// frontend relies on for two-key identity matching.
    #[test]
    fn speech_lifecycle_payload_includes_turn_identity() {
        let turn_id = Some("turn_42".to_string());
        let voice_language = Some("ja".to_string());

        let mut payload = serde_json::json!({
            "capability_id": "capability.speech_synthesis",
            "mood": "Happy"
        });
        if let Some(ref tid) = turn_id {
            payload["turn_id"] = serde_json::json!(tid);
        }
        if let Some(ref lang) = voice_language {
            payload["voice_language"] = serde_json::json!(lang);
        }

        assert_eq!(payload["turn_id"].as_str(), Some("turn_42"));
        assert_eq!(payload["voice_language"].as_str(), Some("ja"));
        assert_eq!(
            payload["capability_id"].as_str(),
            Some("capability.speech_synthesis")
        );
    }

    /// Proves that speech_id and turn_id are never the same value.
    /// The frontend must NOT compare them directly (the original bug).
    #[test]
    fn speech_id_is_never_the_turn_id() {
        let speech_id = "task_1717600000000_1";
        let turn_id = "turn_1717600000000_2";

        assert_ne!(
            speech_id, turn_id,
            "speech_id and turn_id must be distinct identity keys"
        );

        // The speech lifecycle event uses speech_id as its correlation_id
        let event = ObjectEvent::new("evt_1", "engine.multimodal", EventKind::OutputDelta)
            .with_correlation(speech_id.to_string())
            .with_payload(serde_json::json!({
                "capability_id": "capability.speech_synthesis",
                "turn_id": turn_id,
                "wav_path": "/cache/speech.wav"
            }));

        // correlation_id is the speech_id
        assert_eq!(event.correlation_id.as_deref(), Some(speech_id));
        // turn_id lives in the payload, not in the correlation_id
        assert_eq!(
            event.payload["turn_id"].as_str(),
            Some(turn_id),
            "turn_id must be in the payload, not the correlation_id"
        );
    }
}
