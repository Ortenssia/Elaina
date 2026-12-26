use futures::StreamExt;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use tokio::sync::{mpsc, watch};
use tokio::task::{JoinHandle, JoinSet};

mod perception;
mod scheduling;
use scheduling::{QueuedCommand, COMMAND_CAPACITY, PERCEPTION_CONCURRENCY};
#[cfg(test)]
mod scheduling_tests;

use crate::domain::stage::StageSurface;
use crate::interface::bus::EventBus;
use crate::interface::event_types::{AppEvent, MultimodalEvent};
use crate::interface::{
    new_protocol_id, AppCommand, AppObject, CommandHandler, CommandResult, CorrelationId,
    EventKind, ObjectEvent, ObjectMetadata, ObjectType, OperationStatus, ProtocolError,
};
use crate::service::performance::AudioSurfaceLease;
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
        assist_text: Option<String>,
        prosody_anchor: Option<String>,
        style_weight: Option<f32>,
    },
    CommitSpeechStream {
        speech_id: String,
    },
    CancelSpeech {
        speech_id: String,
        turn_id: Option<String>,
        session_id: Option<String>,
        surface_mode: Option<String>,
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
    lease_token: Option<u64>,
}

struct ActiveSpeechStream {
    turn_id: String,
    session_id: String,
    surface_mode: String,
    voice_language: String,
    correlation_id: String,
    causation_id: String,
    lease_token: Option<u64>,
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
    assist_text: Option<String>,
    prosody_anchor: Option<String>,
    style_weight: Option<f32>,
}

impl ActiveSpeechStream {
    fn cancel(mut self, speech_id: String, audio_lease: &AudioSurfaceLease) -> SpeechCompletion {
        self.cancel_flag
            .store(true, std::sync::atomic::Ordering::SeqCst);
        for (_, handle) in self.handles.drain() {
            handle.abort();
        }
        if let Some(token) = self.lease_token.take() {
            audio_lease.release(StageSurface::Companion, token);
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
    fn cancel(self, speech_id: String, audio_lease: &AudioSurfaceLease) -> SpeechCompletion {
        let _ = self.cancel_tx.send(true);
        self.join_handle.abort();
        if let Some(token) = self.lease_token {
            audio_lease.release(StageSurface::Companion, token);
        }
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

fn is_companion_suppressed_by_theater(
    audio_lease: &AudioSurfaceLease,
    surface_mode: &str,
) -> bool {
    surface_mode == "companion" && audio_lease.active_surface() == Some(StageSurface::Theater)
}

/// MultimodalEngine handles TTS, ASR, and Vision as an independent actor.
pub struct MultimodalEngine {
    metadata: ObjectMetadata,
    command_tx: mpsc::UnboundedSender<QueuedCommand>,
    command_slots: Arc<tokio::sync::Semaphore>,
    event_bus: EventBus,
}

impl MultimodalEngine {
    pub fn spawn(
        tts: Arc<TtsService>,
        asr: Arc<AsrService>,
        vision: Arc<VisionService>,
        event_bus: EventBus,
    ) -> Self {
        Self::spawn_with_audio_lease(tts, asr, vision, event_bus, AudioSurfaceLease::new())
    }

    pub fn spawn_with_audio_lease(
        tts: Arc<TtsService>,
        asr: Arc<AsrService>,
        vision: Arc<VisionService>,
        event_bus: EventBus,
        audio_lease: AudioSurfaceLease,
    ) -> Self {
        let (tx, mut rx) = mpsc::unbounded_channel::<QueuedCommand>();
        let command_slots = Arc::new(tokio::sync::Semaphore::new(COMMAND_CAPACITY));
        let handle_bus = event_bus.clone();
        let (completion_tx, mut completion_rx) = mpsc::unbounded_channel::<SpeechCompletion>();

        tokio::spawn(async move {
            tracing::info!("MultimodalEngine actor started");
            let mut active_speech: HashMap<String, ActiveSpeech> = HashMap::new();
            let mut active_streams: HashMap<String, ActiveSpeechStream> = HashMap::new();
            let mut suppressed_streams: HashSet<String> = HashSet::new();
            let mut perception_jobs = JoinSet::new();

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
                            let suppressed = active_speech.get(speech_id).is_some_and(|active| {
                                is_companion_suppressed_by_theater(
                                    &audio_lease,
                                    &active.surface_mode,
                                )
                            });
                            if suppressed {
                                if let Some(active) = active_speech.remove(speech_id) {
                                    tracing::info!(
                                        speech_id = %speech_id,
                                        "suppressing in-flight Companion incremental speech segment because Theater holds AudioSurfaceLease"
                                    );
                                    emit_speech_completion(
                                        &event_bus,
                                        active.cancel(speech_id.clone(), &audio_lease),
                                    );
                                }
                                continue;
                            }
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
                            let suppressed = active_streams.get(speech_id).is_some_and(|active| {
                                is_companion_suppressed_by_theater(
                                    &audio_lease,
                                    &active.surface_mode,
                                )
                            });
                            if suppressed {
                                if let Some(active) = active_streams.remove(speech_id) {
                                    suppressed_streams.insert(speech_id.clone());
                                    tracing::info!(
                                        speech_id = %speech_id,
                                        "suppressing in-flight Companion speech stream because Theater holds AudioSurfaceLease"
                                    );
                                    emit_speech_completion(
                                        &event_bus,
                                        active.cancel(speech_id.clone(), &audio_lease),
                                    );
                                }
                                continue;
                            }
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
                                    if let Some(token) = active.lease_token {
                                        audio_lease.release(StageSurface::Companion, token);
                                    }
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
                                if let Some(token) = active.lease_token.take() {
                                    audio_lease.release(StageSurface::Companion, token);
                                }
                                emit_stream_failed(&event_bus, speech_id, &active, error.clone());
                            }
                            continue;
                        }
                        let Some(claimed_active) =
                            claim_speech_completion(&mut active_speech, &completion)
                        else {
                            tracing::debug!(
                                speech_id = %speech_id,
                                "discarding late speech completion after terminal outcome"
                            );
                            continue;
                        };
                        if let Some(token) = claimed_active.lease_token {
                            audio_lease.release(StageSurface::Companion, token);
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
                                if is_companion_suppressed_by_theater(&audio_lease, &surface_mode)
                                {
                                    emit_speech_completion(
                                        &event_bus,
                                        SpeechCompletion::Cancelled {
                                            speech_id,
                                            turn_id,
                                            session_id: Some(session_id),
                                            surface_mode: Some(surface_mode),
                                            standalone: Some(standalone),
                                            voice_language,
                                            correlation_id,
                                            causation_id,
                                        },
                                    );
                                    continue;
                                }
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
                                speech_id,
                                wav_path,
                                turn_id,
                                session_id,
                                surface_mode,
                                standalone,
                                voice_language,
                                correlation_id,
                                causation_id,
                            } => {
                                if is_companion_suppressed_by_theater(&audio_lease, &surface_mode)
                                {
                                    tracing::info!(
                                        speech_id = %speech_id,
                                        "suppressing completed Companion TTS because Theater acquired AudioSurfaceLease"
                                    );
                                    emit_speech_completion(
                                        &event_bus,
                                        SpeechCompletion::Cancelled {
                                            speech_id,
                                            turn_id,
                                            session_id: Some(session_id),
                                            surface_mode: Some(surface_mode),
                                            standalone: Some(standalone),
                                            voice_language,
                                            correlation_id,
                                            causation_id,
                                        },
                                    );
                                    continue;
                                }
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

                    Some(result) = perception_jobs.join_next(), if !perception_jobs.is_empty() => {
                        if let Err(error) = result {
                            tracing::error!(%error, "Multimodal perception worker failed");
                        }
                    }
                    queued = rx.recv() => {
                        let Some(queued) = queued else { break; };
                        let QueuedCommand { command: cmd, _permit } = queued;
                        drop(_permit);
                        if matches!(cmd, MultimodalCommand::TranscribeAudio { .. } | MultimodalCommand::AnalyzeVision { .. }) {
                            if perception_jobs.len() >= PERCEPTION_CONCURRENCY {
                                scheduling::reject(&event_bus, &cmd, "Multimodal perception workers busy");
                            } else {
                                perception_jobs.spawn(perception::execute(cmd, asr.clone(), vision.clone(), event_bus.clone()));
                            }
                            continue;
                        }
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
                                if is_companion_suppressed_by_theater(&audio_lease, &surface_mode)
                                {
                                    tracing::info!(
                                        speech_id = %correlation_id,
                                        "suppressing Companion SynthesizeSpeech because Theater holds AudioSurfaceLease"
                                    );
                                    emit_speech_completion(
                                        &event_bus,
                                        SpeechCompletion::Cancelled {
                                            speech_id: correlation_id.clone(),
                                            turn_id,
                                            session_id: Some(session_id),
                                            surface_mode: Some(surface_mode),
                                            standalone: Some(standalone),
                                            voice_language,
                                            correlation_id,
                                            causation_id,
                                        },
                                    );
                                    continue;
                                }
                                let lease_token = if surface_mode == "companion" {
                                    Some(audio_lease.acquire(StageSurface::Companion))
                                } else {
                                    None
                                };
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
                                    let params = voice_language.as_ref().map(|language| {
                                        serde_json::json!({ "language": language })
                                    });
                                    if incremental {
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
                                        let mut emitted_sequence: u64 = 0;
                                        while let Some((segment_id, segment_text, result)) =
                                            synthesis.next().await
                                        {
                                            match result {
                                                Ok(path) if !path.is_empty() => {
                                                    emitted_sequence += 1;
                                                    let duration_ms =
                                                        TtsService::audio_duration_ms(
                                                            std::path::Path::new(&path),
                                                        )
                                                        .unwrap_or(1);
                                                    if comp_tx
                                                        .send(SpeechCompletion::SegmentReady {
                                                            speech_id: speech_id.clone(),
                                                            turn_id: turn_id.clone(),
                                                            segment_id,
                                                            // All incremental speech streams use
                                                            // contiguous one-based playback ordering
                                                            // over emitted audio segments. The legacy
                                                            // segment_id remains zero-based for
                                                            // diagnostics only.
                                                            sequence: emitted_sequence,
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
                                        result = tts.synthesize(&text, &mood, params, Some(cancel_flag_pass)) => Some(result),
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
                                        lease_token,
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
                                suppressed_streams.remove(&correlation_id);
                                if let Some(active) = active_speech.remove(&correlation_id) {
                                    emit_speech_completion(
                                        &event_bus,
                                        active.cancel(correlation_id.clone(), &audio_lease),
                                    );
                                }
                                if let Some(active) = active_streams.remove(&correlation_id) {
                                    emit_speech_completion(
                                        &event_bus,
                                        active.cancel(correlation_id.clone(), &audio_lease),
                                    );
                                }
                                if is_companion_suppressed_by_theater(&audio_lease, &surface_mode)
                                {
                                    tracing::info!(
                                        speech_id = %correlation_id,
                                        "suppressing Companion BeginSpeechStream because Theater holds AudioSurfaceLease"
                                    );
                                    suppressed_streams.insert(correlation_id.clone());
                                    emit_speech_completion(
                                        &event_bus,
                                        SpeechCompletion::Cancelled {
                                            speech_id: correlation_id.clone(),
                                            turn_id: Some(turn_id),
                                            session_id: Some(session_id),
                                            surface_mode: Some(surface_mode),
                                            standalone: Some(false),
                                            voice_language: Some(voice_language),
                                            correlation_id,
                                            causation_id,
                                        },
                                    );
                                    continue;
                                }
                                let lease_token = if surface_mode == "companion" {
                                    Some(audio_lease.acquire(StageSurface::Companion))
                                } else {
                                    None
                                };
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
                                        lease_token,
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
                                assist_text,
                                prosody_anchor,
                                style_weight,
                            } => {
                                if suppressed_streams.contains(&speech_id) {
                                    continue;
                                }
                                let suppressed = active_streams.get(&speech_id).is_some_and(|a| {
                                    is_companion_suppressed_by_theater(&audio_lease, &a.surface_mode)
                                });
                                if suppressed {
                                    if let Some(active) = active_streams.remove(&speech_id) {
                                        suppressed_streams.insert(speech_id.clone());
                                        tracing::info!(
                                            speech_id = %speech_id,
                                            "cancelling Companion speech stream on AppendSpeechBeat because Theater holds AudioSurfaceLease"
                                        );
                                        emit_speech_completion(
                                            &event_bus,
                                            active.cancel(speech_id, &audio_lease),
                                        );
                                    }
                                    continue;
                                }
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
                                    assist_text,
                                    prosody_anchor,
                                    style_weight,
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
                                if suppressed_streams.remove(&speech_id) {
                                    continue;
                                }
                                let finish = if let Some(active) = active_streams.get_mut(&speech_id) {
                                    active.committed = true;
                                    active.pending == 0
                                } else {
                                    false
                                };
                                if finish {
                                    if let Some(active) = active_streams.remove(&speech_id) {
                                        if let Some(token) = active.lease_token {
                                            audio_lease.release(StageSurface::Companion, token);
                                        }
                                        emit_stream_finished(&event_bus, &speech_id, active);
                                    }
                                }
                            }
                            MultimodalCommand::CancelSpeech { speech_id, turn_id, session_id, surface_mode } => {
                                suppressed_streams.remove(&speech_id);
                                let matches = |active_turn: Option<&str>, active_session: &str, active_surface: &str| {
                                    turn_id.as_deref().is_none_or(|turn| Some(turn) == active_turn)
                                        && session_id.as_deref().is_none_or(|session| session == active_session)
                                        && surface_mode.as_deref().is_none_or(|surface| surface == active_surface)
                                };
                                if active_speech.get(&speech_id).is_some_and(|active| !matches(active.turn_id.as_deref(), &active.session_id, &active.surface_mode))
                                    || active_streams.get(&speech_id).is_some_and(|active| !matches(Some(&active.turn_id), &active.session_id, &active.surface_mode)) {
                                    tracing::warn!(speech_id, "Ignored speech cancellation with mismatched operation ownership");
                                    continue;
                                }
                                if let Some(active) = active_speech.remove(&speech_id) {
                                    let completion = active.cancel(speech_id.clone(), &audio_lease);
                                    emit_speech_completion(&event_bus, completion);
                                    tracing::info!(
                                        speech_id = %speech_id,
                                        ?turn_id,
                                        "speech operation cancelled"
                                    );
                                } else if let Some(active) = active_streams.remove(&speech_id) {
                                    let completion = active.cancel(speech_id.clone(), &audio_lease);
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
                            MultimodalCommand::TranscribeAudio { .. }
                            | MultimodalCommand::AnalyzeVision { .. } => unreachable!(),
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
            command_slots,
            event_bus: handle_bus,
        }
    }

    fn enqueue(&self, command: MultimodalCommand) -> crate::Result<()> {
        // Lifecycle controls stay ordered with accepted work and remain usable
        // when work admission is full. They cannot start expensive operations.
        let permit = if matches!(
            command,
            MultimodalCommand::CancelSpeech { .. } | MultimodalCommand::CommitSpeechStream { .. }
        ) {
            None
        } else {
            match self.command_slots.clone().try_acquire_owned() {
                Ok(permit) => Some(permit),
                Err(_) => {
                    scheduling::reject(&self.event_bus, &command, "Multimodal command queue full");
                    return Err(crate::AppError::Other(
                        "Multimodal command queue full".into(),
                    ));
                }
            }
        };
        self.command_tx
            .send(QueuedCommand {
                command,
                _permit: permit,
            })
            .map_err(|error| {
                scheduling::reject(
                    &self.event_bus,
                    &error.0.command,
                    "MultimodalEngine actor is not running",
                );
                crate::AppError::Other("MultimodalEngine actor is not running".into())
            })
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
        let _ = self.enqueue(MultimodalCommand::SynthesizeSpeech {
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
        self.enqueue(MultimodalCommand::BeginSpeechStream {
            causation_id,
            correlation_id: speech_id,
            turn_id,
            session_id,
            surface_mode,
            display_text,
            voice_language,
            lookahead,
        })
    }

    pub fn append_speech_beat(
        &self,
        speech_id: &str,
        sequence: u64,
        text: &str,
        mood: &str,
        pause_after_ms: u32,
    ) -> crate::Result<()> {
        self.append_speech_beat_with_prosody(
            speech_id,
            sequence,
            text,
            mood,
            pause_after_ms,
            None,
            None,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn append_speech_beat_with_prosody(
        &self,
        speech_id: &str,
        sequence: u64,
        text: &str,
        mood: &str,
        pause_after_ms: u32,
        assist_text: Option<&str>,
        prosody_anchor: Option<&str>,
        style_weight: Option<f32>,
    ) -> crate::Result<()> {
        self.enqueue(MultimodalCommand::AppendSpeechBeat {
            speech_id: speech_id.to_string(),
            sequence,
            text: text.to_string(),
            mood: mood.to_string(),
            pause_after_ms,
            assist_text: assist_text.map(str::to_string),
            prosody_anchor: prosody_anchor.map(str::to_string),
            style_weight,
        })
    }

    pub fn commit_speech_stream(&self, speech_id: &str) -> crate::Result<()> {
        self.enqueue(MultimodalCommand::CommitSpeechStream {
            speech_id: speech_id.to_string(),
        })
    }

    pub fn cancel_speech(&self, speech_id: &str, turn_id: Option<String>) {
        let _ = self.enqueue(MultimodalCommand::CancelSpeech {
            speech_id: speech_id.to_string(),
            turn_id,
            session_id: None,
            surface_mode: None,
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
        let _ = self.enqueue(MultimodalCommand::TranscribeAudio {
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
        let _ = self.enqueue(MultimodalCommand::AnalyzeVision {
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

    fn append_beat_with_prosody(
        &self,
        speech_id: &str,
        sequence: u64,
        text: &str,
        mood: &str,
        pause_after_ms: u32,
        assist_text: Option<&str>,
        prosody_anchor: Option<&str>,
        style_weight: Option<f32>,
    ) -> crate::Result<()> {
        MultimodalEngine::append_speech_beat_with_prosody(
            self,
            speech_id,
            sequence,
            text,
            mood,
            pause_after_ms,
            assist_text,
            prosody_anchor,
            style_weight,
        )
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
                    let session_id = command
                        .payload
                        .get("session_id")
                        .and_then(|v| v.as_str())
                        .map(str::to_owned);
                    let surface_mode = command
                        .payload
                        .get("surface_mode")
                        .and_then(|v| v.as_str())
                        .map(str::to_owned);
                    self.enqueue(MultimodalCommand::CancelSpeech {
                        speech_id: speech_id.into(),
                        turn_id,
                        session_id,
                        surface_mode,
                    })?;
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
    let mut payload = payload;
    if let Some(surface) = payload
        .get("surface_mode")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
    {
        payload["owner"] = serde_json::json!(if surface == "stardust" {
            "stardust"
        } else {
            "lumos"
        });
        if surface == "stardust" {
            payload["subsystem"] = serde_json::json!("conversation");
        }
    }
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
            "speech_synthesize only accepts surface_mode='companion'; Stardust speech must use the routed speech stream".into(),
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
) -> Option<ActiveSpeech> {
    let speech_id = match completion {
        SpeechCompletion::IncrementalFinished { speech_id, .. }
        | SpeechCompletion::Finished { speech_id, .. }
        | SpeechCompletion::Failed { speech_id, .. }
        | SpeechCompletion::Cancelled { speech_id, .. } => speech_id,
        SpeechCompletion::SegmentReady { .. }
        | SpeechCompletion::StreamSegmentReady { .. }
        | SpeechCompletion::StreamSegmentFailed { .. } => return None,
    };
    active_speech.remove(speech_id)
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
        let mut param_obj = serde_json::Map::new();
        param_obj.insert("language".into(), serde_json::Value::String(voice_language));
        if let Some(assist) = pending.assist_text.as_deref() {
            param_obj.insert(
                "assist_text".into(),
                serde_json::Value::String(assist.to_string()),
            );
        }
        if let Some(anchor) = pending.prosody_anchor.as_deref() {
            param_obj.insert(
                "prosody_anchor".into(),
                serde_json::Value::String(anchor.to_string()),
            );
        }
        if let Some(weight) = pending.style_weight {
            param_obj.insert("style_weight".into(), serde_json::json!(weight));
        }
        let params = Some(serde_json::Value::Object(param_obj));
        let result = tts
            .synthesize(&pending.text, &pending.mood, params, Some(cancel_flag))
            .await;
        match result {
            Ok(path) if !path.is_empty() => {
                let duration_ms =
                    TtsService::audio_duration_ms(std::path::Path::new(&path)).unwrap_or(1);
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
                "surface_mode": "stardust",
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

    #[tokio::test]
    async fn cancelled_speech_emits_exactly_one_terminal_event() {
        let (event_bus, mut events) = EventBus::new(16);
        let (cancel_tx, _cancel_rx) = watch::channel(false);
        let worker = tokio::spawn(async {
            std::future::pending::<()>().await;
        });
        let mut active_speech = HashMap::new();
        let lease = AudioSurfaceLease::new();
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
                lease_token: None,
            },
        );

        let active = active_speech
            .remove("task_42")
            .expect("speech must be active before cancellation");
        let cancelled = active.cancel("task_42".to_string(), &lease);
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
            claim_speech_completion(&mut active_speech, &late_finished).is_none(),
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

    #[tokio::test]
    async fn audio_surface_lease_helper_and_cancel_respect_theater_ownership() {
        let lease = AudioSurfaceLease::new();
        assert!(!is_companion_suppressed_by_theater(&lease, "companion"));

        // Companion acquires lease and releases it on cancel without disturbing unrelated owners.
        let comp_token = lease.acquire(StageSurface::Companion);
        assert_eq!(lease.active_surface(), Some(StageSurface::Companion));
        assert!(!is_companion_suppressed_by_theater(&lease, "companion"));

        let (cancel_tx, _cancel_rx) = watch::channel(false);
        let worker = tokio::spawn(async {
            std::future::pending::<()>().await;
        });
        let active = ActiveSpeech {
            cancel_tx,
            join_handle: worker,
            turn_id: None,
            session_id: "default".to_string(),
            surface_mode: "companion".to_string(),
            standalone: true,
            voice_language: Some("zh".to_string()),
            correlation_id: "speech_comp".to_string(),
            causation_id: "cmd_comp".to_string(),
            lease_token: Some(comp_token),
        };
        let _ = active.cancel("speech_comp".to_string(), &lease);
        assert_eq!(lease.active_surface(), None);

        // Once Theater acquires the lease, Companion is suppressed (while non-companion is not),
        // and cancelling a stale Companion speech must NOT release Theater's lease.
        let stale_comp_token = lease.acquire(StageSurface::Companion);
        let theater_token = lease.acquire(StageSurface::Theater);
        assert!(is_companion_suppressed_by_theater(&lease, "companion"));
        assert!(!is_companion_suppressed_by_theater(&lease, "stardust"));

        let (cancel_tx2, _cancel_rx2) = watch::channel(false);
        let worker2 = tokio::spawn(async {
            std::future::pending::<()>().await;
        });
        let stale_active = ActiveSpeech {
            cancel_tx: cancel_tx2,
            join_handle: worker2,
            turn_id: None,
            session_id: "default".to_string(),
            surface_mode: "companion".to_string(),
            standalone: true,
            voice_language: Some("zh".to_string()),
            correlation_id: "speech_stale".to_string(),
            causation_id: "cmd_stale".to_string(),
            lease_token: Some(stale_comp_token),
        };
        let _ = stale_active.cancel("speech_stale".to_string(), &lease);
        assert!(lease.is_active(StageSurface::Theater, theater_token));
        assert_eq!(lease.active_surface(), Some(StageSurface::Theater));

        assert!(lease.release(StageSurface::Theater, theater_token));
        assert!(!is_companion_suppressed_by_theater(&lease, "companion"));
    }
}
