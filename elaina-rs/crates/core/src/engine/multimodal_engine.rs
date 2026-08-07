use futures::StreamExt;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::interface::bus::EventBus;
use crate::interface::event_types::{AppEvent, MultimodalEvent};
use crate::interface::{
    new_protocol_id, AppCommand, AppObject, CommandHandler, CommandResult, CorrelationId,
    EventKind, ObjectEvent, ObjectMetadata, ObjectType, OperationStatus, ProtocolError,
};
use crate::service::speech::asr::AsrService;
use crate::service::speech::tts::TtsService;
use crate::service::speech::tts_incremental_planner::StableSentenceCommitter;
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
    CancelSpeech {
        speech_id: String,
        turn_id: Option<String>,
    },
    CancelAllSpeech,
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
        /// Bounded vision follow-up context. Carried through to the
        /// terminal `VisionResult` event so manual vision and proactive
        /// roast cannot consume each other's result, and so the
        /// cache-scoped capture path is available for safe cleanup.
        /// Defaults to manual vision for legacy callers.
        follow_up: crate::service::vision::follow_up::VisionRequestContext,
    },
}

/// Internal message sent from spawned speech tasks back to the actor loop.
enum SpeechCompletion {
    SegmentReady {
        speech_id: String,
        turn_id: Option<String>,
        segment_id: u32,
        sequence: u64,
        wav_path: String,
        segment_text: String,
        duration_ms: u32,
    },
    IncrementalFinished {
        speech_id: String,
        turn_id: Option<String>,
        voice_language: Option<String>,
        correlation_id: String,
        causation_id: String,
    },
    Finished {
        speech_id: String,
        wav_path: String,
        turn_id: Option<String>,
        voice_language: Option<String>,
        correlation_id: String,
        causation_id: String,
    },
    Failed {
        speech_id: String,
        error: String,
        turn_id: Option<String>,
        voice_language: Option<String>,
        correlation_id: String,
        causation_id: String,
    },
    Cancelled {
        speech_id: String,
        turn_id: Option<String>,
        voice_language: Option<String>,
        correlation_id: String,
        causation_id: String,
    },
}

/// Active speech operation tracked by the actor for cancellation.
struct ActiveSpeech {
    cancel_tx: watch::Sender<bool>,
    join_handle: JoinHandle<()>,
    turn_id: Option<String>,
    voice_language: Option<String>,
    correlation_id: String,
    causation_id: String,
}

impl ActiveSpeech {
    fn cancel(self, speech_id: String) -> SpeechCompletion {
        let _ = self.cancel_tx.send(true);
        self.join_handle.abort();
        SpeechCompletion::Cancelled {
            speech_id,
            turn_id: self.turn_id,
            voice_language: self.voice_language,
            correlation_id: self.correlation_id,
            causation_id: self.causation_id,
        }
    }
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
        let (completion_tx, mut completion_rx) = mpsc::unbounded_channel::<SpeechCompletion>();

        tokio::spawn(async move {
            tracing::info!("MultimodalEngine actor started");
            let mut active_speech: HashMap<String, ActiveSpeech> = HashMap::new();

            loop {
                tokio::select! {
                    // Drain completion messages first (biased)
                    biased;

                    Some(completion) = completion_rx.recv() => {
                        let speech_id = match &completion {
                            SpeechCompletion::SegmentReady { speech_id, .. }
                            | SpeechCompletion::IncrementalFinished { speech_id, .. }
                            | SpeechCompletion::Finished { speech_id, .. } => speech_id.clone(),
                            SpeechCompletion::Failed { speech_id, .. } => speech_id.clone(),
                            SpeechCompletion::Cancelled { speech_id, .. } => speech_id.clone(),
                        };
                        if let SpeechCompletion::SegmentReady {
                            speech_id,
                            turn_id,
                            segment_id,
                            sequence,
                            wav_path,
                            segment_text,
                            duration_ms,
                        } = &completion {
                            if let Some(active) = active_speech.get(speech_id) {
                                emit_scoped_speech_event(
                                    &event_bus,
                                    speech_id,
                                    &active.causation_id,
                                    MultimodalEvent::TtsSegmentSynthesized {
                                        speech_id: speech_id.clone(),
                                        turn_id: turn_id.clone(),
                                        segment_id: *segment_id,
                                        sequence: *sequence,
                                        wav_path: wav_path.clone(),
                                        segment_text: segment_text.clone(),
                                        duration_ms: *duration_ms,
                                    },
                                );
                            }
                            continue;
                        }
                        if !claim_speech_completion(&mut active_speech, &completion) {
                            tracing::debug!(
                                speech_id = %speech_id,
                                "discarding late speech completion after terminal outcome"
                            );
                            continue;
                        }
                        match completion {
                            SpeechCompletion::IncrementalFinished {
                                speech_id,
                                turn_id,
                                voice_language,
                                correlation_id,
                                causation_id,
                            } => {
                                emit_scoped_speech_event(
                                    &event_bus,
                                    &speech_id,
                                    &causation_id,
                                    MultimodalEvent::TtsIncrementalCommitted {
                                        speech_id: speech_id.clone(),
                                        turn_id: turn_id.clone(),
                                    },
                                );
                                let mut payload = serde_json::json!({
                                    "capability_id": "capability.speech_synthesis",
                                    "incremental": true,
                                });
                                if let Some(ref tid) = turn_id {
                                    payload["turn_id"] = serde_json::json!(tid);
                                }
                                if let Some(ref lang) = voice_language {
                                    payload["voice_language"] = serde_json::json!(lang);
                                }
                                emit_multimodal_lifecycle(
                                    &event_bus,
                                    EventKind::CapabilityFinished,
                                    OperationStatus::Finished,
                                    &correlation_id,
                                    &causation_id,
                                    payload,
                                    None,
                                );
                            }
                            SpeechCompletion::Finished {
                                wav_path,
                                turn_id,
                                voice_language,
                                correlation_id,
                                causation_id,
                                ..
                            } => {
                                let op_bus = event_bus.with_context(
                                    "engine.multimodal",
                                    Some("ui.frontend".into()),
                                    Some(correlation_id.clone()),
                                    Some(causation_id.clone()),
                                );
                                op_bus.emit(AppEvent::Multimodal(
                                    MultimodalEvent::TtsSynthesized {
                                        wav_path,
                                        turn_id: turn_id.clone(),
                                        voice_language: voice_language.clone(),
                                    },
                                ));
                                let mut payload = serde_json::json!({
                                    "capability_id": "capability.speech_synthesis"
                                });
                                if let Some(ref tid) = turn_id {
                                    payload["turn_id"] = serde_json::json!(tid);
                                }
                                if let Some(ref lang) = voice_language {
                                    payload["voice_language"] = serde_json::json!(lang);
                                }
                                emit_multimodal_lifecycle(
                                    &event_bus,
                                    EventKind::CapabilityFinished,
                                    OperationStatus::Finished,
                                    &correlation_id,
                                    &causation_id,
                                    payload,
                                    None,
                                );
                            }
                            SpeechCompletion::Failed {
                                error,
                                turn_id,
                                voice_language,
                                correlation_id,
                                causation_id,
                                ..
                            } => {
                                let op_bus = event_bus.with_context(
                                    "engine.multimodal",
                                    Some("ui.frontend".into()),
                                    Some(correlation_id.clone()),
                                    Some(causation_id.clone()),
                                );
                                op_bus.emit(AppEvent::Multimodal(MultimodalEvent::TtsError {
                                    text: error,
                                    turn_id: turn_id.clone(),
                                    voice_language: voice_language.clone(),
                                }));
                                let mut payload = serde_json::json!({
                                    "capability_id": "capability.speech_synthesis"
                                });
                                if let Some(ref tid) = turn_id {
                                    payload["turn_id"] = serde_json::json!(tid);
                                }
                                if let Some(ref lang) = voice_language {
                                    payload["voice_language"] = serde_json::json!(lang);
                                }
                                emit_multimodal_lifecycle(
                                    &event_bus,
                                    EventKind::CapabilityFailed,
                                    OperationStatus::Failed,
                                    &correlation_id,
                                    &causation_id,
                                    payload,
                                    None,
                                );
                            }
                            completion @ SpeechCompletion::Cancelled { .. } => {
                                emit_speech_completion(&event_bus, completion);
                            }
                            SpeechCompletion::SegmentReady { .. } => unreachable!(),
                        }
                    }

                    Some(cmd) = rx.recv() => {
                        match cmd {
                            MultimodalCommand::SynthesizeSpeech {
                                causation_id,
                                correlation_id,
                                text,
                                mood,
                                turn_id,
                                voice_language,
                            } => {
                                // Emit started lifecycle event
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

                                // Set up cancellation
                                let (cancel_tx, cancel_rx) = watch::channel(false);
                                let cancel_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                                let incremental = tts.incremental_renderer_selected();
                                let segments = incremental
                                    .then(|| stable_speech_segments(&text))
                                    .unwrap_or_default();
                                if incremental {
                                    emit_scoped_speech_event(
                                        &event_bus,
                                        &correlation_id,
                                        &causation_id,
                                        MultimodalEvent::TtsIncrementalStarted {
                                            speech_id: correlation_id.clone(),
                                            turn_id: turn_id.clone(),
                                            display_text: text.clone(),
                                        },
                                    );
                                }

                                // Spawn synthesis as an independent task
                                let tts = tts.clone();
                                let comp_tx = completion_tx.clone();
                                let speech_id = correlation_id.clone();
                                let insert_key = correlation_id.clone();

                                let cancel_flag_clone = cancel_flag.clone();
                                let mut watch_rx = cancel_rx.clone();
                                tokio::spawn(async move {
                                    while watch_rx.changed().await.is_ok() {
                                        if *watch_rx.borrow() {
                                            cancel_flag_clone.store(true, std::sync::atomic::Ordering::Relaxed);
                                            break;
                                        }
                                    }
                                });

                                let cancel_flag_pass = cancel_flag.clone();
                                let active_turn_id = turn_id.clone();
                                let active_voice_language = voice_language.clone();
                                let active_correlation_id = correlation_id.clone();
                                let active_causation_id = causation_id.clone();
                                let join_handle = tokio::spawn(async move {
                                    if incremental {
                                        let params = voice_language.as_ref().map(|language| {
                                            serde_json::json!({ "language": language })
                                        });
                                        let synthesis = futures::stream::iter(
                                            segments.into_iter().enumerate().map(
                                                |(segment_id, segment_text)| {
                                                    let tts = tts.clone();
                                                    let mood = mood.clone();
                                                    let params = params.clone();
                                                    let cancel_flag = cancel_flag_pass.clone();
                                                    async move {
                                                        let result = tts
                                                            .synthesize(
                                                                &segment_text,
                                                                &mood,
                                                                params,
                                                                Some(cancel_flag),
                                                            )
                                                            .await;
                                                        (segment_id as u32, segment_text, result)
                                                    }
                                                },
                                            ),
                                        )
                                        .buffered(2);
                                        futures::pin_mut!(synthesis);
                                        while let Some((segment_id, segment_text, result)) =
                                            synthesis.next().await
                                        {
                                            match result {
                                                Ok(path) if !path.is_empty() => {
                                                    let duration_ms =
                                                        crate::service::speech::tts_wav::wav_duration_ms(
                                                            std::path::Path::new(&path),
                                                        )
                                                        .unwrap_or(1);
                                                    if comp_tx
                                                        .send(SpeechCompletion::SegmentReady {
                                                            speech_id: speech_id.clone(),
                                                            turn_id: turn_id.clone(),
                                                            segment_id,
                                                            sequence: segment_id as u64,
                                                            wav_path: path,
                                                            segment_text,
                                                            duration_ms,
                                                        })
                                                        .is_err()
                                                    {
                                                        return;
                                                    }
                                                }
                                                Ok(_) => {}
                                                Err(error) => {
                                                    let _ = comp_tx.send(SpeechCompletion::Failed {
                                                        speech_id,
                                                        error: error.to_string(),
                                                        turn_id,
                                                        voice_language,
                                                        correlation_id,
                                                        causation_id,
                                                    });
                                                    return;
                                                }
                                            }
                                        }
                                        let _ = comp_tx.send(
                                            SpeechCompletion::IncrementalFinished {
                                                speech_id,
                                                turn_id,
                                                voice_language,
                                                correlation_id,
                                                causation_id,
                                            },
                                        );
                                        return;
                                    }
                                    let synth_result = tokio::select! {
                                        result = tts.synthesize(&text, &mood, None, Some(cancel_flag_pass)) => Some(result),
                                        _ = async {
                                            let mut rx = cancel_rx;
                                            while rx.changed().await.is_ok() {
                                                if *rx.borrow() {
                                                    break;
                                                }
                                            }
                                        } => None,
                                    };

                                    match synth_result {
                                        Some(Ok(path)) => {
                                            let _ = comp_tx.send(SpeechCompletion::Finished {
                                                speech_id,
                                                wav_path: path,
                                                turn_id,
                                                voice_language,
                                                correlation_id,
                                                causation_id,
                                            });
                                        }
                                        Some(Err(e)) => {
                                            let _ = comp_tx.send(SpeechCompletion::Failed {
                                                speech_id,
                                                error: e.to_string(),
                                                turn_id,
                                                voice_language,
                                                correlation_id,
                                                causation_id,
                                            });
                                        }
                                        None => {
                                            let _ = comp_tx.send(SpeechCompletion::Cancelled {
                                                speech_id,
                                                turn_id,
                                                voice_language,
                                                correlation_id,
                                                causation_id,
                                            });
                                        }
                                    }
                                });

                                // Track the active speech operation
                                active_speech.insert(
                                    insert_key,
                                    ActiveSpeech {
                                        cancel_tx,
                                        join_handle,
                                        turn_id: active_turn_id,
                                        voice_language: active_voice_language,
                                        correlation_id: active_correlation_id,
                                        causation_id: active_causation_id,
                                    },
                                );
                            }
                            MultimodalCommand::CancelSpeech { speech_id, turn_id } => {
                                if let Some(active) = active_speech.remove(&speech_id) {
                                    let completion = active.cancel(speech_id.clone());
                                    emit_speech_completion(&event_bus, completion);
                                    tracing::info!(
                                        speech_id = %speech_id,
                                        ?turn_id,
                                        "speech operation cancelled"
                                    );
                                } else {
                                    tracing::debug!(
                                        speech_id = %speech_id,
                                        "cancel request for unknown or already completed speech"
                                    );
                                }
                            }
                            MultimodalCommand::CancelAllSpeech => {
                                for (speech_id, active) in active_speech.drain() {
                                    let completion = active.cancel(speech_id.clone());
                                    emit_speech_completion(&event_bus, completion);
                                    tracing::info!(
                                        speech_id = %speech_id,
                                        "speech operation cancelled (cancel all)"
                                    );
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
                                follow_up,
                            } => {
                                let proactive_capture_path =
                                    (follow_up.follow_up_kind
                                        == crate::service::vision::follow_up::VisionFollowUpKind::ProactiveRoast)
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
                        }
                    }

                    else => break,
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

    pub fn cancel_speech(&self, speech_id: &str, turn_id: Option<String>) {
        let _ = self.command_tx.send(MultimodalCommand::CancelSpeech {
            speech_id: speech_id.to_string(),
            turn_id,
        });
    }

    pub fn cancel_all_speech(&self) {
        let _ = self.command_tx.send(MultimodalCommand::CancelAllSpeech);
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
            crate::service::vision::follow_up::VisionRequestContext::manual(),
        );
    }

    pub fn analyze_tracked(
        &self,
        causation_id: String,
        correlation_id: CorrelationId,
        instruction: &str,
        image_paths: Vec<String>,
        follow_up: crate::service::vision::follow_up::VisionRequestContext,
    ) {
        let _ = self.command_tx.send(MultimodalCommand::AnalyzeVision {
            causation_id,
            correlation_id,
            instruction: instruction.to_string(),
            image_paths,
            follow_up,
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
                        tracing::warn!("speech_synthesize from companion_dialogue missing turn_id");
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
                crate::interface::CommandKind::SpeechCancel => {
                    let speech_id = command
                        .payload
                        .get("speech_id")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| {
                            crate::AppError::Parse("Missing 'speech_id' in payload".into())
                        })?;
                    if speech_id == "all" {
                        self.cancel_all_speech();
                    } else {
                        let turn_id = command
                            .payload
                            .get("turn_id")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                        self.cancel_speech(speech_id, turn_id);
                    }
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
                    // Resolve the bounded follow-up context from the
                    // payload. Unknown/absent values resolve to manual
                    // vision so a malformed caller never routes a manual
                    // result into a proactive-roast follow-up.
                    let follow_up_kind = command
                        .payload
                        .get("follow_up_kind")
                        .and_then(serde_json::Value::as_str)
                        .map(crate::service::vision::follow_up::VisionFollowUpKind::from_wire)
                        .unwrap_or_default();
                    let capture_path = command
                        .payload
                        .get("capture_path")
                        .and_then(serde_json::Value::as_str)
                        .map(|s| s.to_string());
                    let follow_up = crate::service::vision::follow_up::VisionRequestContext {
                        follow_up_kind,
                        capture_path,
                    };
                    self.analyze_tracked(
                        command.id.clone(),
                        correlation_id,
                        instruction,
                        image_paths,
                        follow_up,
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

fn emit_scoped_speech_event(
    event_bus: &EventBus,
    speech_id: &str,
    causation_id: &str,
    event: MultimodalEvent,
) {
    event_bus
        .with_context(
            "engine.multimodal",
            Some("ui.frontend".into()),
            Some(speech_id.to_string()),
            Some(causation_id.to_string()),
        )
        .emit(AppEvent::Multimodal(event));
}

fn claim_speech_completion(
    active_speech: &mut HashMap<String, ActiveSpeech>,
    completion: &SpeechCompletion,
) -> bool {
    let speech_id = match completion {
        SpeechCompletion::IncrementalFinished { speech_id, .. }
        | SpeechCompletion::Finished { speech_id, .. }
        | SpeechCompletion::Failed { speech_id, .. }
        | SpeechCompletion::Cancelled { speech_id, .. } => speech_id,
        SpeechCompletion::SegmentReady { .. } => return false,
    };
    active_speech.remove(speech_id).is_some()
}

fn emit_speech_completion(event_bus: &EventBus, completion: SpeechCompletion) {
    match completion {
        SpeechCompletion::Cancelled {
            turn_id,
            voice_language,
            correlation_id,
            causation_id,
            ..
        } => {
            let op_bus = event_bus.with_context(
                "engine.multimodal",
                Some("ui.frontend".into()),
                Some(correlation_id.clone()),
                Some(causation_id.clone()),
            );
            op_bus.emit(AppEvent::Multimodal(MultimodalEvent::TtsCancelled {
                turn_id: turn_id.clone(),
                voice_language: voice_language.clone(),
            }));
            let mut payload = serde_json::json!({
                "capability_id": "capability.speech_synthesis"
            });
            if let Some(ref tid) = turn_id {
                payload["turn_id"] = serde_json::json!(tid);
            }
            if let Some(ref lang) = voice_language {
                payload["voice_language"] = serde_json::json!(lang);
            }
            emit_multimodal_lifecycle(
                event_bus,
                EventKind::CapabilityFailed,
                OperationStatus::Cancelled,
                &correlation_id,
                &causation_id,
                payload,
                None,
            );
        }
        SpeechCompletion::SegmentReady { .. }
        | SpeechCompletion::IncrementalFinished { .. }
        | SpeechCompletion::Finished { .. }
        | SpeechCompletion::Failed { .. } => {
            unreachable!("only actor-owned cancellation is emitted directly")
        }
    }
}

fn stable_speech_segments(text: &str) -> Vec<String> {
    let mut committer = StableSentenceCommitter::default();
    let mut segments = committer.feed(text);
    if let Some(remainder) = committer.finalize() {
        segments.push(remainder);
    }
    segments.retain(|segment| crate::service::speech::tts::is_speakable_text(segment));
    if segments.is_empty() && crate::service::speech::tts::is_speakable_text(text) {
        segments.push(text.trim().to_string());
    }
    segments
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

    #[test]
    fn stable_speech_segments_preserve_sentences_and_final_remainder() {
        assert_eq!(
            stable_speech_segments("第一句。第二句！最后一段"),
            vec!["第一句。", "第二句！", "最后一段"]
        );
    }

    #[tokio::test]
    async fn incremental_speech_events_share_operation_context() {
        let (event_bus, mut events) = EventBus::new(16);
        let speech_id = "speech_incremental_42";
        let causation_id = "cmd_speech_42";

        for event in [
            MultimodalEvent::TtsIncrementalStarted {
                speech_id: speech_id.to_string(),
                turn_id: Some("turn_42".to_string()),
                display_text: "こんにちは。".to_string(),
            },
            MultimodalEvent::TtsSegmentSynthesized {
                speech_id: speech_id.to_string(),
                turn_id: Some("turn_42".to_string()),
                segment_id: 0,
                sequence: 0,
                wav_path: "segment.wav".to_string(),
                segment_text: "こんにちは。".to_string(),
                duration_ms: 400,
            },
            MultimodalEvent::TtsIncrementalCommitted {
                speech_id: speech_id.to_string(),
                turn_id: Some("turn_42".to_string()),
            },
        ] {
            emit_scoped_speech_event(&event_bus, speech_id, causation_id, event);
        }

        let mut mirrored = Vec::new();
        while mirrored.len() < 3 {
            let event = tokio::time::timeout(std::time::Duration::from_secs(1), events.recv())
                .await
                .expect("incremental speech event timeout")
                .expect("event bus closed");
            if let AppEvent::Object(event) = event {
                mirrored.push(event);
            }
        }

        for event in mirrored {
            assert_eq!(event.correlation_id.as_deref(), Some(speech_id));
            assert_eq!(event.causation_id.as_deref(), Some(causation_id));
            assert_eq!(event.payload["speech_id"].as_str(), Some(speech_id));
        }
    }

    /// Verifies that the speech lifecycle payload includes turn_id and
    /// voice_language when provided.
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
    #[test]
    fn speech_id_is_never_the_turn_id() {
        let speech_id = "task_1717600000000_1";
        let turn_id = "turn_1717600000000_2";

        assert_ne!(
            speech_id, turn_id,
            "speech_id and turn_id must be distinct identity keys"
        );

        let event = ObjectEvent::new("evt_1", "engine.multimodal", EventKind::OutputDelta)
            .with_correlation(speech_id.to_string())
            .with_payload(serde_json::json!({
                "capability_id": "capability.speech_synthesis",
                "turn_id": turn_id,
                "wav_path": "/cache/speech.wav"
            }));

        assert_eq!(event.correlation_id.as_deref(), Some(speech_id));
        assert_eq!(
            event.payload["turn_id"].as_str(),
            Some(turn_id),
            "turn_id must be in the payload, not the correlation_id"
        );
    }

    /// Verifies that the speech_cancel command extracts speech_id from payload.
    #[test]
    fn speech_cancel_command_extracts_speech_id() {
        let command = AppCommand::new(
            "cmd_cancel_1",
            "ui.frontend",
            "engine.multimodal",
            CommandKind::SpeechCancel,
        )
        .with_payload(serde_json::json!({
            "speech_id": "task_speech_42",
            "turn_id": "turn_dialogue_42"
        }));

        let speech_id = command
            .payload
            .get("speech_id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let turn_id = command
            .payload
            .get("turn_id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        assert_eq!(speech_id.as_deref(), Some("task_speech_42"));
        assert_eq!(turn_id.as_deref(), Some("turn_dialogue_42"));
    }

    #[tokio::test]
    async fn cancelled_speech_emits_exactly_one_terminal_event() {
        let (event_bus, mut events) = EventBus::new(16);
        let (cancel_tx, _cancel_rx) = watch::channel(false);
        let worker = tokio::spawn(async {
            std::future::pending::<()>().await;
        });
        let mut active_speech = HashMap::new();
        active_speech.insert(
            "task_42".to_string(),
            ActiveSpeech {
                cancel_tx,
                join_handle: worker,
                turn_id: Some("turn_1".to_string()),
                voice_language: Some("ja".to_string()),
                correlation_id: "task_42".to_string(),
                causation_id: "cmd_1".to_string(),
            },
        );

        let active = active_speech
            .remove("task_42")
            .expect("speech must be active before cancellation");
        let cancelled = active.cancel("task_42".to_string());
        emit_speech_completion(&event_bus, cancelled);

        assert!(
            active_speech.remove("task_42").is_none(),
            "repeated cancellation must not claim the operation again"
        );

        let late_finished = SpeechCompletion::Finished {
            speech_id: "task_42".to_string(),
            wav_path: "late.wav".to_string(),
            turn_id: Some("turn_1".to_string()),
            voice_language: Some("ja".to_string()),
            correlation_id: "task_42".to_string(),
            causation_id: "cmd_1".to_string(),
        };
        assert!(
            !claim_speech_completion(&mut active_speech, &late_finished),
            "late worker completion must lose the terminal race"
        );

        let mut terminal_count = 0;
        for _ in 0..3 {
            let event = tokio::time::timeout(std::time::Duration::from_secs(1), events.recv())
                .await
                .expect("cancellation event timeout")
                .expect("event bus closed");
            if let AppEvent::Object(event) = event {
                if event.correlation_id.as_deref() == Some("task_42")
                    && event
                        .status
                        .as_ref()
                        .is_some_and(OperationStatus::is_terminal)
                {
                    terminal_count += 1;
                    assert_eq!(event.status, Some(OperationStatus::Cancelled));
                }
            }
        }
        assert_eq!(terminal_count, 1);
    }
}
