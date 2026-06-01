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
                                "capability_id": "capability.speech_synthesis",
                                "mood": mood
                            }),
                            None,
                        );
                        match tts.synthesize(&text, &mood, None).await {
                            Ok(path) => {
                                op_bus.emit(AppEvent::Multimodal(
                                    MultimodalEvent::TtsSynthesized { wav_path: path },
                                ));
                                emit_multimodal_lifecycle(
                                    &event_bus,
                                    EventKind::CapabilityFinished,
                                    OperationStatus::Finished,
                                    &correlation_id,
                                    &causation_id,
                                    serde_json::json!({
                                        "capability_id": "capability.speech_synthesis"
                                    }),
                                    None,
                                );
                            }
                            Err(e) => {
                                op_bus.emit(AppEvent::Multimodal(MultimodalEvent::TtsError {
                                    text: e.to_string(),
                                }));
                                emit_multimodal_lifecycle(
                                    &event_bus,
                                    EventKind::CapabilityFailed,
                                    OperationStatus::Failed,
                                    &correlation_id,
                                    &causation_id,
                                    serde_json::json!({
                                        "capability_id": "capability.speech_synthesis"
                                    }),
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
        self.synthesize_tracked(new_protocol_id("cmd"), new_protocol_id("task"), text, mood);
    }

    pub fn synthesize_tracked(
        &self,
        causation_id: String,
        correlation_id: CorrelationId,
        text: &str,
        mood: &str,
    ) {
        let _ = self.command_tx.send(MultimodalCommand::SynthesizeSpeech {
            causation_id,
            correlation_id,
            text: text.to_string(),
            mood: mood.to_string(),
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
                    self.synthesize_tracked(command.id.clone(), correlation_id, text, mood);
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
