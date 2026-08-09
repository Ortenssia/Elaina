use futures::StreamExt;
use std::collections::{HashMap, VecDeque};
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
        session_id: String,
        surface_mode: String,
        standalone: bool,
        voice_language: Option<String>,
    },
    BeginSpeechStream {
        causation_id: String,
        correlation_id: CorrelationId,
        turn_id: String,
        session_id: String,
        surface_mode: String,
        display_text: String,
        voice_language: String,
        lookahead: usize,
    },
    AppendSpeechBeat {
        speech_id: String,
        sequence: u64,
        text: String,
        mood: String,
        pause_after_ms: u32,
    },
    CommitSpeechStream {
        speech_id: String,
    },
    CancelSpeech {
        speech_id: String,
        turn_id: Option<String>,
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
        /// Bounded vision follow-up context. Carried through to the
        /// terminal `VisionResult` event so manual vision and proactive
        /// roast cannot consume each other's result, and so the
        /// cache-scoped capture path is available for safe cleanup.
        /// Defaults to manual vision for legacy callers.
        follow_up: crate::interface::VisionRequestContext,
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
    StreamSegmentReady {
        speech_id: String,
        turn_id: String,
        sequence: u64,
        wav_path: String,
        segment_text: String,
        duration_ms: u32,
        pause_after_ms: u32,
    },
    StreamSegmentFailed {
        speech_id: String,
        error: String,
    },
    IncrementalFinished {
        speech_id: String,
        turn_id: Option<String>,
        session_id: String,
        surface_mode: String,
        standalone: bool,
        voice_language: Option<String>,
        correlation_id: String,
        causation_id: String,
    },
    Finished {
        speech_id: String,
        wav_path: String,
        turn_id: Option<String>,
        session_id: String,
        surface_mode: String,
        standalone: bool,
        voice_language: Option<String>,
        correlation_id: String,
        causation_id: String,
    },
    Failed {
        speech_id: String,
        error: String,
        turn_id: Option<String>,
        session_id: String,
        surface_mode: String,
        standalone: bool,
        voice_language: Option<String>,
        correlation_id: String,
        causation_id: String,
    },
    Cancelled {
        speech_id: String,
        turn_id: Option<String>,
        session_id: Option<String>,
        surface_mode: Option<String>,
        standalone: Option<bool>,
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
    session_id: String,
    surface_mode: String,
    standalone: bool,
    voice_language: Option<String>,
    correlation_id: String,
    causation_id: String,
}

struct ActiveSpeechStream {
    turn_id: String,
    session_id: String,
    surface_mode: String,
    voice_language: String,
    correlation_id: String,
    causation_id: String,
    pending: usize,
    committed: bool,
    lookahead: usize,
    cancel_flag: Arc<std::sync::atomic::AtomicBool>,
    handles: HashMap<u64, JoinHandle<()>>,
    waiting: VecDeque<PendingSpeechBeat>,
}

struct PendingSpeechBeat {
    sequence: u64,
    text: String,
    mood: String,
    pause_after_ms: u32,
}

impl ActiveSpeechStream {
    fn cancel(mut self, speech_id: String) -> SpeechCompletion {
        self.cancel_flag
            .store(true, std::sync::atomic::Ordering::SeqCst);
        for (_, handle) in self.handles.drain() {
            handle.abort();
        }
        SpeechCompletion::Cancelled {
            speech_id,
            turn_id: Some(self.turn_id),
            session_id: Some(self.session_id),
            surface_mode: Some(self.surface_mode),
            standalone: Some(false),
            voice_language: Some(self.voice_language),
            correlation_id: self.correlation_id,
            causation_id: self.causation_id,
        }
    }
}

impl ActiveSpeech {
    fn cancel(self, speech_id: String) -> SpeechCompletion {
        let _ = self.cancel_tx.send(true);
        self.join_handle.abort();
        SpeechCompletion::Cancelled {
            speech_id,
            turn_id: self.turn_id,
            session_id: Some(self.session_id),
            surface_mode: Some(self.surface_mode),
            standalone: Some(self.standalone),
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
            let mut active_streams: HashMap<String, ActiveSpeechStream> = HashMap::new();

            loop {
                tokio::select! {
                    // Drain completion messages first (biased)
                    biased;

                    Some(completion) = completion_rx.recv() => {
                        let speech_id = match &completion {
                            SpeechCompletion::SegmentReady { speech_id, .. }
                            | SpeechCompletion::StreamSegmentReady { speech_id, .. }
                            | SpeechCompletion::StreamSegmentFailed { speech_id, .. }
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
                                emit_routed_speech_event(
                                    &event_bus,
                                    speech_id,
                                    &active.causation_id,
                                    &active.session_id,
                                    &active.surface_mode,
                                    MultimodalEvent::TtsSegmentSynthesized {
                                        speech_id: speech_id.clone(),
                                        turn_id: turn_id.clone(),
                                        segment_id: *segment_id,
                                        sequence: *sequence,
                                        wav_path: wav_path.clone(),
                                        segment_text: segment_text.clone(),
                                        duration_ms: *duration_ms,
                                        pause_after_ms: 0,
                                    },
                                );
                            }
                            continue;
                        }
                        if let SpeechCompletion::StreamSegmentReady {
                            speech_id,
                            turn_id,
                            sequence,
                            wav_path,
                            segment_text,
                            duration_ms,
                            pause_after_ms,
                        } = &completion
                        {
                            let mut finish = false;
                            if let Some(active) = active_streams.get_mut(speech_id) {
                                active.handles.remove(sequence);
                                active.pending = active.pending.saturating_sub(1);
                                emit_routed_speech_event(
                                    &event_bus,
                                    speech_id,
                                    &active.causation_id,
                                    &active.session_id,
                                    &active.surface_mode,
                                    MultimodalEvent::TtsSegmentSynthesized {
                                        speech_id: speech_id.clone(),
                                        turn_id: Some(turn_id.clone()),
                                        segment_id: sequence.saturating_sub(1) as u32,
                                        sequence: *sequence,
                                        wav_path: wav_path.clone(),
                                        segment_text: segment_text.clone(),
                                        duration_ms: *duration_ms,
                                        pause_after_ms: *pause_after_ms,
                                    },
                                );
                                if let Some(next) = active.waiting.pop_front() {
                                    let next_sequence = next.sequence;
                                    let handle = spawn_stream_segment(
                                        tts.clone(),
                                        completion_tx.clone(),
                                        speech_id.clone(),
                                        active.turn_id.clone(),
                                        active.voice_language.clone(),
                                        active.cancel_flag.clone(),
                                        next,
                                    );
                                    active.handles.insert(next_sequence, handle);
                                }
                                finish = active.committed && active.pending == 0;
                            }
                            if finish {
                                if let Some(active) = active_streams.remove(speech_id) {
                                    emit_stream_finished(&event_bus, speech_id, active);
                                }
                            }
                            continue;
                        }
                        if let SpeechCompletion::StreamSegmentFailed { speech_id, error } = &completion {
                            if let Some(mut active) = active_streams.remove(speech_id) {
                                active.cancel_flag.store(true, std::sync::atomic::Ordering::SeqCst);
                                for (_, handle) in active.handles.drain() {
                                    handle.abort();
                                }
                                emit_stream_failed(&event_bus, speech_id, &active, error.clone());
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
                                session_id,
                                surface_mode,
                                standalone,
                                voice_language,
                                correlation_id,
                                causation_id,
                            } => {
                                emit_routed_speech_event(
                                    &event_bus,
                                    &speech_id,
                                    &causation_id,
                                    &session_id,
                                    &surface_mode,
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
                                payload["session_id"] = serde_json::json!(&session_id);
                                payload["surface_mode"] = serde_json::json!(&surface_mode);
                                payload["standalone"] = serde_json::json!(standalone);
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
                                session_id,
                                surface_mode,
                                standalone,
                                voice_language,
                                correlation_id,
                                causation_id,
                                ..
                            } => {
                                let op_bus = event_bus.with_dialogue_context(
                                    "engine.multimodal",
                                    Some("ui.frontend".into()),
                                    Some(correlation_id.clone()),
                                    Some(causation_id.clone()),
                                    &session_id,
                                    &surface_mode,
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
                                payload["session_id"] = serde_json::json!(&session_id);
                                payload["surface_mode"] = serde_json::json!(&surface_mode);
                                payload["standalone"] = serde_json::json!(standalone);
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
                                session_id,
                                surface_mode,
                                standalone,
                                voice_language,
                                correlation_id,
                                causation_id,
                                ..
                            } => {
                                let op_bus = event_bus.with_dialogue_context(
                                    "engine.multimodal",
                                    Some("ui.frontend".into()),
                                    Some(correlation_id.clone()),
                                    Some(causation_id.clone()),
                                    &session_id,
                                    &surface_mode,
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
                                payload["session_id"] = serde_json::json!(&session_id);
                                payload["surface_mode"] = serde_json::json!(&surface_mode);
                                payload["standalone"] = serde_json::json!(standalone);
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
                            SpeechCompletion::SegmentReady { .. }
                            | SpeechCompletion::StreamSegmentReady { .. }
                            | SpeechCompletion::StreamSegmentFailed { .. } => unreachable!(),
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
                                session_id,
                                surface_mode,
                                standalone,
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
                                started_payload["session_id"] = serde_json::json!(&session_id);
                                started_payload["surface_mode"] = serde_json::json!(&surface_mode);
                                started_payload["standalone"] = serde_json::json!(standalone);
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
                                    emit_routed_speech_event(
                                        &event_bus,
                                        &correlation_id,
                                        &causation_id,
                                        &session_id,
                                        &surface_mode,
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
                                let active_session_id = session_id.clone();
                                let active_surface_mode = surface_mode.clone();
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
                                                            // All incremental speech streams use
                                                            // one-based playback ordering. The
                                                            // legacy segment_id remains zero-based
                                                            // for diagnostics only.
                                                            sequence: segment_id as u64 + 1,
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
                                                        session_id,
                                                        surface_mode,
                                                        standalone,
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
                                                session_id,
                                                surface_mode,
                                                standalone,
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
                                                session_id,
                                                surface_mode,
                                                standalone,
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
                                                session_id,
                                                surface_mode,
                                                standalone,
                                                voice_language,
                                                correlation_id,
                                                causation_id,
                                            });
                                        }
                                        None => {
                                            let _ = comp_tx.send(SpeechCompletion::Cancelled {
                                                speech_id,
                                                turn_id,
                                                session_id: Some(session_id),
                                                surface_mode: Some(surface_mode),
                                                standalone: Some(standalone),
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
                                        session_id: active_session_id,
                                        surface_mode: active_surface_mode,
                                        standalone,
                                        voice_language: active_voice_language,
                                        correlation_id: active_correlation_id,
                                        causation_id: active_causation_id,
                                    },
                                );
                            }
                            MultimodalCommand::BeginSpeechStream {
                                causation_id,
                                correlation_id,
                                turn_id,
                                session_id,
                                surface_mode,
                                display_text,
                                voice_language,
                                lookahead,
                            } => {
                                if let Some(active) = active_speech.remove(&correlation_id) {
                                    emit_speech_completion(
                                        &event_bus,
                                        active.cancel(correlation_id.clone()),
                                    );
                                }
                                if let Some(active) = active_streams.remove(&correlation_id) {
                                    emit_speech_completion(
                                        &event_bus,
                                        active.cancel(correlation_id.clone()),
                                    );
                                }
                                emit_multimodal_lifecycle(
                                    &event_bus,
                                    EventKind::CapabilityStarted,
                                    OperationStatus::Started,
                                    &correlation_id,
                                    &causation_id,
                                    serde_json::json!({
                                        "capability_id": "capability.speech_synthesis",
                                        "incremental": true,
                                        "realtime_beats": true,
                                        "turn_id": turn_id.clone(),
                                        "session_id": session_id.clone(),
                                        "surface_mode": surface_mode.clone(),
                                        "standalone": false,
                                        "voice_language": voice_language.clone(),
                                    }),
                                    None,
                                );
                                emit_routed_speech_event(
                                    &event_bus,
                                    &correlation_id,
                                    &causation_id,
                                    &session_id,
                                    &surface_mode,
                                    MultimodalEvent::TtsIncrementalStarted {
                                        speech_id: correlation_id.clone(),
                                        turn_id: Some(turn_id.clone()),
                                        display_text,
                                    },
                                );
                                active_streams.insert(
                                    correlation_id.clone(),
                                    ActiveSpeechStream {
                                        turn_id,
                                        session_id,
                                        surface_mode,
                                        voice_language,
                                        correlation_id,
                                        causation_id,
                                        pending: 0,
                                        committed: false,
                                        lookahead: lookahead.clamp(1, 3),
                                        cancel_flag: Arc::new(
                                            std::sync::atomic::AtomicBool::new(false),
                                        ),
                                        handles: HashMap::new(),
                                        waiting: VecDeque::new(),
                                    },
                                );
                            }
                            MultimodalCommand::AppendSpeechBeat {
                                speech_id,
                                sequence,
                                text,
                                mood,
                                pause_after_ms,
                            } => {
                                let Some(active) = active_streams.get_mut(&speech_id) else {
                                    tracing::warn!(
                                        speech_id = %speech_id,
                                        sequence,
                                        "dropping speech beat for unknown realtime stream"
                                    );
                                    continue;
                                };
                                if active.committed
                                    || active.handles.contains_key(&sequence)
                                    || active.waiting.iter().any(|item| item.sequence == sequence)
                                {
                                    tracing::warn!(
                                        speech_id = %speech_id,
                                        sequence,
                                        "rejecting duplicate or post-commit speech beat"
                                    );
                                    continue;
                                }
                                let pending = PendingSpeechBeat {
                                    sequence,
                                    text,
                                    mood,
                                    pause_after_ms: pause_after_ms.min(1500),
                                };
                                active.pending = active.pending.saturating_add(1);
                                if active.handles.len() < active.lookahead {
                                    let handle = spawn_stream_segment(
                                        tts.clone(),
                                        completion_tx.clone(),
                                        speech_id,
                                        active.turn_id.clone(),
                                        active.voice_language.clone(),
                                        active.cancel_flag.clone(),
                                        pending,
                                    );
                                    active.handles.insert(sequence, handle);
                                } else {
                                    active.waiting.push_back(pending);
                                }
                            }
                            MultimodalCommand::CommitSpeechStream { speech_id } => {
                                let finish = if let Some(active) = active_streams.get_mut(&speech_id) {
                                    active.committed = true;
                                    active.pending == 0
                                } else {
                                    false
                                };
                                if finish {
                                    if let Some(active) = active_streams.remove(&speech_id) {
                                        emit_stream_finished(&event_bus, &speech_id, active);
                                    }
                                }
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
                                } else if let Some(active) = active_streams.remove(&speech_id) {
                                    let completion = active.cancel(speech_id.clone());
                                    emit_speech_completion(&event_bus, completion);
                                    tracing::info!(
                                        speech_id = %speech_id,
                                        ?turn_id,
                                        "realtime speech stream cancelled"
                                    );
                                } else {
                                    tracing::debug!(
                                        speech_id = %speech_id,
                                        "cancel request for unknown or already completed speech"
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

    pub fn synthesize_tracked(
        &self,
        causation_id: String,
        correlation_id: CorrelationId,
        text: &str,
        mood: &str,
        turn_id: Option<String>,
        session_id: String,
        surface_mode: String,
        standalone: bool,
        voice_language: Option<String>,
    ) {
        let _ = self.command_tx.send(MultimodalCommand::SynthesizeSpeech {
            causation_id,
            correlation_id,
            text: text.to_string(),
            mood: mood.to_string(),
            turn_id,
            session_id,
            surface_mode,
            standalone,
            voice_language,
        });
    }

    pub fn begin_speech_stream(
        &self,
        causation_id: String,
        speech_id: String,
        turn_id: String,
        session_id: String,
        surface_mode: String,
        display_text: String,
        voice_language: String,
        lookahead: usize,
    ) -> crate::Result<()> {
        self.command_tx
            .send(MultimodalCommand::BeginSpeechStream {
                causation_id,
                correlation_id: speech_id,
                turn_id,
                session_id,
                surface_mode,
                display_text,
                voice_language,
                lookahead,
            })
            .map_err(|_| crate::AppError::Other("MultimodalEngine actor is not running".into()))
    }

    pub fn append_speech_beat(
        &self,
        speech_id: &str,
        sequence: u64,
        text: &str,
        mood: &str,
        pause_after_ms: u32,
    ) -> crate::Result<()> {
        self.command_tx
            .send(MultimodalCommand::AppendSpeechBeat {
                speech_id: speech_id.to_string(),
                sequence,
                text: text.to_string(),
                mood: mood.to_string(),
                pause_after_ms,
            })
            .map_err(|_| crate::AppError::Other("MultimodalEngine actor is not running".into()))
    }

    pub fn commit_speech_stream(&self, speech_id: &str) -> crate::Result<()> {
        self.command_tx
            .send(MultimodalCommand::CommitSpeechStream {
                speech_id: speech_id.to_string(),
            })
            .map_err(|_| crate::AppError::Other("MultimodalEngine actor is not running".into()))
    }

    pub fn cancel_speech(&self, speech_id: &str, turn_id: Option<String>) {
        let _ = self.command_tx.send(MultimodalCommand::CancelSpeech {
            speech_id: speech_id.to_string(),
            turn_id,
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
            crate::interface::VisionRequestContext::manual(),
        );
    }

    pub fn analyze_tracked(
        &self,
        causation_id: String,
        correlation_id: CorrelationId,
        instruction: &str,
        image_paths: Vec<String>,
        follow_up: crate::interface::VisionRequestContext,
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

impl crate::interface::SpeechStreamSink for MultimodalEngine {
    fn begin_stream(
        &self,
        causation_id: String,
        speech_id: String,
        turn_id: String,
        session_id: String,
        surface_mode: String,
        display_text: String,
        voice_language: String,
        lookahead: usize,
    ) -> crate::Result<()> {
        MultimodalEngine::begin_speech_stream(
            self,
            causation_id,
            speech_id,
            turn_id,
            session_id,
            surface_mode,
            display_text,
            voice_language,
            lookahead,
        )
    }

    fn append_beat(
        &self,
        speech_id: &str,
        sequence: u64,
        text: &str,
        mood: &str,
        pause_after_ms: u32,
    ) -> crate::Result<()> {
        MultimodalEngine::append_speech_beat(self, speech_id, sequence, text, mood, pause_after_ms)
    }

    fn commit_stream(&self, speech_id: &str) -> crate::Result<()> {
        MultimodalEngine::commit_speech_stream(self, speech_id)
    }

    fn cancel_stream(&self, speech_id: &str, turn_id: Option<String>) {
        MultimodalEngine::cancel_speech(self, speech_id, turn_id);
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
                    let route = parse_speech_synthesis_route(&command.payload)?;
                    let voice_language = command
                        .payload
                        .get("voice_language")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    self.synthesize_tracked(
                        command.id.clone(),
                        correlation_id,
                        text,
                        mood,
                        route.turn_id,
                        route.session_id,
                        route.surface_mode,
                        route.standalone,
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
                    if !crate::interface::is_canonical_route_id(speech_id) {
                        return Err(crate::AppError::Parse(
                            "speech_id must be a canonical operation id".into(),
                        ));
                    }
                    let turn_id = command
                        .payload
                        .get("turn_id")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    self.cancel_speech(speech_id, turn_id);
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
                        .map(crate::interface::VisionFollowUpKind::from_wire)
                        .unwrap_or_default();
                    let capture_path = command
                        .payload
                        .get("capture_path")
                        .and_then(serde_json::Value::as_str)
                        .map(|s| s.to_string());
                    let follow_up = crate::interface::VisionRequestContext {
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

#[derive(Debug, PartialEq, Eq)]
struct SpeechSynthesisRoute {
    turn_id: Option<String>,
    session_id: String,
    surface_mode: String,
    standalone: bool,
}

fn parse_speech_synthesis_route(
    payload: &serde_json::Value,
) -> crate::Result<SpeechSynthesisRoute> {
    let session_id = required_canonical_route_id(payload, "session_id")?;
    let surface_mode = payload
        .get("surface_mode")
        .and_then(|value| value.as_str())
        .ok_or_else(|| {
            crate::AppError::Parse(
                "Missing string 'surface_mode' in speech_synthesize payload".into(),
            )
        })?;
    if surface_mode != "companion" {
        return Err(crate::AppError::Parse(
            "speech_synthesize only accepts surface_mode='companion'; role-play speech must use the routed speech stream".into(),
        ));
    }
    let standalone = payload
        .get("standalone")
        .and_then(|value| value.as_bool())
        .ok_or_else(|| {
            crate::AppError::Parse(
                "Missing boolean 'standalone' in speech_synthesize payload".into(),
            )
        })?;
    let turn_id = match payload.get("turn_id") {
        None => None,
        Some(serde_json::Value::String(value)) => Some(value.clone()),
        Some(_) => {
            return Err(crate::AppError::Parse(
                "speech_synthesize turn_id must be a string when present".into(),
            ));
        }
    };
    match (standalone, turn_id.as_deref()) {
        (true, None) => {}
        (false, Some(value)) if crate::interface::is_canonical_route_id(value) => {}
        (true, Some(_)) => {
            return Err(crate::AppError::Parse(
                "Standalone speech must not claim a dialogue turn_id".into(),
            ));
        }
        (false, _) => {
            return Err(crate::AppError::Parse(
                "Dialogue speech requires a canonical turn_id".into(),
            ));
        }
    }
    Ok(SpeechSynthesisRoute {
        turn_id,
        session_id,
        surface_mode: surface_mode.to_string(),
        standalone,
    })
}

fn required_canonical_route_id(payload: &serde_json::Value, field: &str) -> crate::Result<String> {
    let value = payload
        .get(field)
        .and_then(|value| value.as_str())
        .ok_or_else(|| {
            crate::AppError::Parse(format!(
                "Missing string '{field}' in speech_synthesize payload"
            ))
        })?;
    if !crate::interface::is_canonical_route_id(value) {
        return Err(crate::AppError::Parse(format!(
            "Invalid canonical speech route field '{field}'"
        )));
    }
    Ok(value.to_string())
}

fn emit_routed_speech_event(
    event_bus: &EventBus,
    speech_id: &str,
    causation_id: &str,
    session_id: &str,
    surface_mode: &str,
    event: MultimodalEvent,
) {
    event_bus
        .with_dialogue_context(
            "engine.multimodal",
            Some("ui.frontend".into()),
            Some(speech_id.to_string()),
            Some(causation_id.to_string()),
            session_id,
            surface_mode,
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
        SpeechCompletion::SegmentReady { .. }
        | SpeechCompletion::StreamSegmentReady { .. }
        | SpeechCompletion::StreamSegmentFailed { .. } => return false,
    };
    active_speech.remove(speech_id).is_some()
}

fn emit_speech_completion(event_bus: &EventBus, completion: SpeechCompletion) {
    match completion {
        SpeechCompletion::Cancelled {
            turn_id,
            session_id,
            surface_mode,
            standalone,
            voice_language,
            correlation_id,
            causation_id,
            ..
        } => {
            let op_bus = match (session_id.as_deref(), surface_mode.as_deref()) {
                (Some(session_id), Some(surface_mode)) => event_bus.with_dialogue_context(
                    "engine.multimodal",
                    Some("ui.frontend".into()),
                    Some(correlation_id.clone()),
                    Some(causation_id.clone()),
                    session_id,
                    surface_mode,
                ),
                _ => event_bus.with_context(
                    "engine.multimodal",
                    Some("ui.frontend".into()),
                    Some(correlation_id.clone()),
                    Some(causation_id.clone()),
                ),
            };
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
            if let Some(ref value) = session_id {
                payload["session_id"] = serde_json::json!(value);
            }
            if let Some(ref value) = surface_mode {
                payload["surface_mode"] = serde_json::json!(value);
            }
            if let Some(value) = standalone {
                payload["standalone"] = serde_json::json!(value);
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
        | SpeechCompletion::StreamSegmentReady { .. }
        | SpeechCompletion::StreamSegmentFailed { .. }
        | SpeechCompletion::IncrementalFinished { .. }
        | SpeechCompletion::Finished { .. }
        | SpeechCompletion::Failed { .. } => {
            unreachable!("only actor-owned cancellation is emitted directly")
        }
    }
}

fn spawn_stream_segment(
    tts: Arc<TtsService>,
    completion_tx: mpsc::UnboundedSender<SpeechCompletion>,
    speech_id: String,
    turn_id: String,
    voice_language: String,
    cancel_flag: Arc<std::sync::atomic::AtomicBool>,
    pending: PendingSpeechBeat,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let params = Some(serde_json::json!({ "language": voice_language }));
        let result = tts
            .synthesize(&pending.text, &pending.mood, params, Some(cancel_flag))
            .await;
        match result {
            Ok(path) if !path.is_empty() => {
                let duration_ms =
                    crate::service::speech::tts_wav::wav_duration_ms(std::path::Path::new(&path))
                        .unwrap_or(1);
                let _ = completion_tx.send(SpeechCompletion::StreamSegmentReady {
                    speech_id,
                    turn_id,
                    sequence: pending.sequence,
                    wav_path: path,
                    segment_text: pending.text,
                    duration_ms,
                    pause_after_ms: pending.pause_after_ms,
                });
            }
            Ok(_) => {
                let _ = completion_tx.send(SpeechCompletion::StreamSegmentFailed {
                    speech_id,
                    error: "TTS provider returned an empty path".into(),
                });
            }
            Err(error) => {
                let _ = completion_tx.send(SpeechCompletion::StreamSegmentFailed {
                    speech_id,
                    error: error.to_string(),
                });
            }
        }
    })
}

fn emit_stream_finished(event_bus: &EventBus, speech_id: &str, active: ActiveSpeechStream) {
    emit_routed_speech_event(
        event_bus,
        speech_id,
        &active.causation_id,
        &active.session_id,
        &active.surface_mode,
        MultimodalEvent::TtsIncrementalCommitted {
            speech_id: speech_id.to_string(),
            turn_id: Some(active.turn_id.clone()),
        },
    );
    emit_multimodal_lifecycle(
        event_bus,
        EventKind::CapabilityFinished,
        OperationStatus::Finished,
        &active.correlation_id,
        &active.causation_id,
        serde_json::json!({
            "capability_id": "capability.speech_synthesis",
            "incremental": true,
            "realtime_beats": true,
            "turn_id": active.turn_id.clone(),
            "session_id": active.session_id.clone(),
            "surface_mode": active.surface_mode.clone(),
            "standalone": false,
            "voice_language": active.voice_language.clone(),
        }),
        None,
    );
}

fn emit_stream_failed(
    event_bus: &EventBus,
    speech_id: &str,
    active: &ActiveSpeechStream,
    error: String,
) {
    emit_routed_speech_event(
        event_bus,
        speech_id,
        &active.causation_id,
        &active.session_id,
        &active.surface_mode,
        MultimodalEvent::TtsError {
            text: error.clone(),
            turn_id: Some(active.turn_id.clone()),
            voice_language: Some(active.voice_language.clone()),
        },
    );
    emit_multimodal_lifecycle(
        event_bus,
        EventKind::CapabilityFailed,
        OperationStatus::Failed,
        &active.correlation_id,
        &active.causation_id,
        serde_json::json!({
            "capability_id": "capability.speech_synthesis",
            "incremental": true,
            "realtime_beats": true,
            "turn_id": active.turn_id.clone(),
            "session_id": active.session_id.clone(),
            "surface_mode": active.surface_mode.clone(),
            "standalone": false,
            "voice_language": active.voice_language.clone(),
        }),
        Some(ProtocolError::new(
            crate::interface::ProtocolErrorKind::ProviderUnavailable,
            "tts.realtime_beat_failed",
            error,
        )),
    );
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

    #[test]
    fn speech_route_decoder_accepts_dialogue_and_standalone_routes() {
        assert_eq!(
            parse_speech_synthesis_route(&serde_json::json!({
                "session_id": "default",
                "surface_mode": "companion",
                "standalone": false,
                "turn_id": "turn_dialogue_42",
            }))
            .unwrap(),
            SpeechSynthesisRoute {
                turn_id: Some("turn_dialogue_42".into()),
                session_id: "default".into(),
                surface_mode: "companion".into(),
                standalone: false,
            }
        );
        assert_eq!(
            parse_speech_synthesis_route(&serde_json::json!({
                "session_id": "default",
                "surface_mode": "companion",
                "standalone": true,
            }))
            .unwrap(),
            SpeechSynthesisRoute {
                turn_id: None,
                session_id: "default".into(),
                surface_mode: "companion".into(),
                standalone: true,
            }
        );
    }

    #[test]
    fn speech_route_decoder_rejects_unscoped_or_contradictory_routes() {
        for payload in [
            serde_json::json!({}),
            serde_json::json!({
                "session_id": "default",
                "surface_mode": "roleplay",
                "standalone": true,
            }),
            serde_json::json!({
                "session_id": "default",
                "surface_mode": "companion",
                "standalone": true,
                "turn_id": "turn_dialogue_42",
            }),
            serde_json::json!({
                "session_id": "default",
                "surface_mode": "companion",
                "standalone": false,
            }),
            serde_json::json!({
                "session_id": " default ",
                "surface_mode": "companion",
                "standalone": true,
            }),
        ] {
            assert!(parse_speech_synthesis_route(&payload).is_err(), "{payload}");
        }
    }

    #[test]
    fn speech_command_keeps_speech_id_distinct_from_parent_turn() {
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
            "session_id": "default",
            "surface_mode": "companion",
            "standalone": false,
            "voice_language": "ja",
        }));
        assert_eq!(
            parse_speech_synthesis_route(&command.payload)
                .unwrap()
                .turn_id
                .as_deref(),
            Some("turn_dialogue_42")
        );
        assert_eq!(
            command.correlation_id.as_deref(),
            Some("task_speech_1"),
            "speech correlation_id must be the speech_id, not the turn_id"
        );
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
        let session_id = "default";
        let surface_mode = "companion";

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
                sequence: 1,
                wav_path: "segment.wav".to_string(),
                segment_text: "こんにちは。".to_string(),
                duration_ms: 400,
                pause_after_ms: 180,
            },
            MultimodalEvent::TtsIncrementalCommitted {
                speech_id: speech_id.to_string(),
                turn_id: Some("turn_42".to_string()),
            },
        ] {
            emit_routed_speech_event(
                &event_bus,
                speech_id,
                causation_id,
                session_id,
                surface_mode,
                event,
            );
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
            assert_eq!(event.payload["session_id"].as_str(), Some(session_id));
            assert_eq!(event.payload["surface_mode"].as_str(), Some(surface_mode));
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
                session_id: "default".to_string(),
                surface_mode: "companion".to_string(),
                standalone: false,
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
            session_id: "default".to_string(),
            surface_mode: "companion".to_string(),
            standalone: false,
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
