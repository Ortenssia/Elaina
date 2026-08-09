use std::collections::VecDeque;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};

use crate::interface::bus::EventBus;
use crate::interface::event_types::{AppEvent, DialogueEvent, MultimodalEvent};
use crate::interface::{
    new_protocol_id, AppCommand, AppObject, CommandHandler, CommandResult, CorrelationId,
    EventKind, ObjectEvent, ObjectMetadata, ObjectType, OperationStatus, ProtocolError,
};
use crate::service::dialogue::service::DialogueService;
use crate::service::dialogue::turn_policy::DialogueTurnContext;
use crate::service::speech::asr::AsrService;

pub enum DialogueCommand {
    ProcessText {
        causation_id: String,
        correlation_id: CorrelationId,
        user_input: String,
        vision_context: String,
        audio_context: String,
        session_id: String,
        origin: crate::interface::reply::TurnOrigin,
        /// Typed per-turn context (origin/purpose/tool-policy). Carried
        /// through to the dialogue service so governed tools can be
        /// narrowed per turn and the proactive-research budget enforced.
        /// Defaults to `direct()` for callers that omit turn metadata.
        turn_context: DialogueTurnContext,
    },
    ProcessAudio {
        causation_id: String,
        correlation_id: CorrelationId,
        pcm_bytes: Vec<u8>,
    },
    CustomAgent {
        provider: String,
        model: String,
        system_prompt: String,
        messages: Vec<serde_json::Value>,
        output_schema: Option<serde_json::Value>,
        conversation_id: Option<String>,
        participant_id: Option<String>,
        response_tx: oneshot::Sender<crate::Result<String>>,
    },
}

/// DialogueEngine runs as an independent actor, receiving commands via mpsc channel.
pub struct DialogueEngine {
    metadata: ObjectMetadata,
    command_tx: mpsc::Sender<DialogueCommand>,
    control_tx: mpsc::UnboundedSender<DialogueControl>,
}

struct DialogueControl {
    causation_id: String,
    target_turn_id: Option<String>,
}

const RECENT_TURN_TRACKER_CAPACITY: usize = 128;

/// Bounded targeted-cancellation tombstones for the actor work queue.
///
/// A timeout can arrive while another turn is active or just before its
/// target is dequeued. Keeping the target here prevents that cancellation
/// from being lost or applied to the wrong active turn. Recently completed
/// ids are also retained so a late timeout cannot affect a reused id.
#[derive(Default)]
struct TurnCancellationTracker {
    pending: VecDeque<String>,
    completed: VecDeque<String>,
}

impl TurnCancellationTracker {
    fn request(&mut self, target_turn_id: &str) {
        let target_turn_id = target_turn_id.trim();
        if target_turn_id.is_empty()
            || self.completed.iter().any(|id| id == target_turn_id)
            || self.pending.iter().any(|id| id == target_turn_id)
        {
            return;
        }
        if self.pending.len() == RECENT_TURN_TRACKER_CAPACITY {
            self.pending.pop_front();
        }
        self.pending.push_back(target_turn_id.to_string());
    }

    fn take_pending(&mut self, turn_id: &str) -> bool {
        let Some(position) = self.pending.iter().position(|id| id == turn_id) else {
            return false;
        };
        self.pending.remove(position);
        true
    }

    fn is_completed(&self, turn_id: &str) -> bool {
        self.completed.iter().any(|id| id == turn_id)
    }

    fn complete(&mut self, turn_id: &str) {
        if let Some(position) = self.pending.iter().position(|id| id == turn_id) {
            self.pending.remove(position);
        }
        if self.completed.iter().any(|id| id == turn_id) {
            return;
        }
        if self.completed.len() == RECENT_TURN_TRACKER_CAPACITY {
            self.completed.pop_front();
        }
        self.completed.push_back(turn_id.to_string());
    }
}

impl DialogueEngine {
    /// Spawn the actor and return a handle to send commands to it.
    pub fn spawn(
        service: Arc<DialogueService>,
        asr: Arc<AsrService>,
        event_bus: EventBus,
        queue_capacity: usize,
    ) -> Self {
        let (tx, mut rx) = mpsc::channel(queue_capacity.clamp(1, 16));
        let (control_tx, mut control_rx) = mpsc::unbounded_channel::<DialogueControl>();
        let custom_agent_slots = Arc::new(tokio::sync::Semaphore::new(2));

        tokio::spawn(async move {
            tracing::info!("DialogueEngine actor started");
            let mut cancellation_tracker = TurnCancellationTracker::default();
            loop {
                let cmd = tokio::select! {
                    biased;
                    Some(control) = control_rx.recv() => {
                        if let Some(target_turn_id) = control.target_turn_id.as_deref() {
                            cancellation_tracker.request(target_turn_id);
                            tracing::debug!(
                                interrupt_command_id = %control.causation_id,
                                target_turn_id,
                                "Queued targeted dialogue cancellation before turn activation"
                            );
                        } else {
                            tracing::debug!(
                                interrupt_command_id = %control.causation_id,
                                "Ignoring untargeted dialogue interrupt because no turn is active"
                            );
                        }
                        continue;
                    }
                    command = rx.recv() => command,
                };
                let Some(cmd) = cmd else {
                    break;
                };
                match cmd {
                    DialogueCommand::ProcessText {
                        causation_id,
                        correlation_id,
                        user_input,
                        vision_context,
                        audio_context,
                        session_id,
                        origin,
                        turn_context,
                    } => {
                        tracing::info!("DialogueEngine: processing text input from {:?}", origin);
                        let surface_mode = match turn_context.rp.as_ref().map(|rp| rp.mode) {
                            Some(crate::domain::rp::RpMode::Roleplay) => "roleplay",
                            _ => "companion",
                        };
                        if cancellation_tracker.is_completed(&correlation_id) {
                            emit_dialogue_lifecycle(
                                &event_bus,
                                EventKind::OutputFailed,
                                OperationStatus::Failed,
                                &correlation_id,
                                &causation_id,
                                with_dialogue_route(
                                    serde_json::json!({ "input_type": "text" }),
                                    &session_id,
                                    surface_mode,
                                ),
                                Some(ProtocolError::new(
                                    crate::interface::ProtocolErrorKind::Conflict,
                                    "dialogue.duplicate_turn",
                                    "Dialogue turn id has already reached a terminal state.",
                                )),
                            );
                            continue;
                        }
                        if cancellation_tracker.take_pending(&correlation_id) {
                            emit_dialogue_lifecycle(
                                &event_bus,
                                EventKind::OutputFailed,
                                OperationStatus::Cancelled,
                                &correlation_id,
                                &causation_id,
                                with_dialogue_route(
                                    serde_json::json!({
                                        "input_type": "text",
                                        "cancelled_before_start": true,
                                    }),
                                    &session_id,
                                    surface_mode,
                                ),
                                Some(ProtocolError::new(
                                    crate::interface::ProtocolErrorKind::Cancelled,
                                    "dialogue.cancelled",
                                    "Dialogue operation was cancelled before execution.",
                                )),
                            );
                            cancellation_tracker.complete(&correlation_id);
                            continue;
                        }
                        let op_bus = event_bus.with_dialogue_context(
                            "engine.dialogue",
                            Some("ui.frontend".into()),
                            Some(correlation_id.clone()),
                            Some(causation_id.clone()),
                            session_id.clone(),
                            surface_mode,
                        );
                        emit_dialogue_lifecycle(
                            &event_bus,
                            EventKind::OutputStarted,
                            OperationStatus::Started,
                            &correlation_id,
                            &causation_id,
                            with_dialogue_route(
                                serde_json::json!({ "input_type": "text" }),
                                &session_id,
                                surface_mode,
                            ),
                            None,
                        );
                        op_bus.emit(AppEvent::Dialogue(DialogueEvent::ZhToken {
                            text: "思考中...".into(),
                        }));
                        let reply = service.reply_stream(
                            &user_input,
                            &vision_context,
                            &audio_context,
                            &session_id,
                            origin.clone(),
                            op_bus.clone(),
                            turn_context.clone(),
                        );
                        tokio::pin!(reply);
                        let result = loop {
                            tokio::select! {
                                biased;
                                Some(control) = control_rx.recv() => {
                                    if control.target_turn_id.as_deref().is_none()
                                        || control.target_turn_id.as_deref() == Some(correlation_id.as_str())
                                    {
                                        service.cancel_current_stream();
                                        tracing::info!(
                                            turn_id = %correlation_id,
                                            interrupt_command_id = %control.causation_id,
                                            "Dialogue turn cancelled through priority control plane"
                                        );
                                        break None;
                                    } else if let Some(target_turn_id) = control.target_turn_id.as_deref() {
                                        cancellation_tracker.request(target_turn_id);
                                    }
                                }
                                result = &mut reply => break Some(result),
                            }
                        };
                        match result {
                            Some(Ok(())) => emit_dialogue_lifecycle(
                                &event_bus,
                                EventKind::OutputFinished,
                                OperationStatus::Finished,
                                &correlation_id,
                                &causation_id,
                                with_dialogue_route(
                                    serde_json::json!({ "input_type": "text" }),
                                    &session_id,
                                    surface_mode,
                                ),
                                None,
                            ),
                            None => {
                                op_bus.emit(AppEvent::Dialogue(DialogueEvent::Error {
                                    text: "cancelled".into(),
                                }));
                                emit_dialogue_lifecycle(
                                    &event_bus,
                                    EventKind::OutputFailed,
                                    OperationStatus::Cancelled,
                                    &correlation_id,
                                    &causation_id,
                                    with_dialogue_route(
                                        serde_json::json!({ "input_type": "text" }),
                                        &session_id,
                                        surface_mode,
                                    ),
                                    Some(ProtocolError::new(
                                        crate::interface::ProtocolErrorKind::Cancelled,
                                        "dialogue.cancelled",
                                        "Dialogue operation was interrupted.",
                                    )),
                                );
                            }
                            Some(Err(e)) => {
                                op_bus.emit(AppEvent::Dialogue(DialogueEvent::Error {
                                    text: e.to_string(),
                                }));
                                emit_dialogue_lifecycle(
                                    &event_bus,
                                    EventKind::OutputFailed,
                                    OperationStatus::Failed,
                                    &correlation_id,
                                    &causation_id,
                                    with_dialogue_route(
                                        serde_json::Value::Null,
                                        &session_id,
                                        surface_mode,
                                    ),
                                    Some(ProtocolError::from(&e)),
                                );
                            }
                        }
                        cancellation_tracker.complete(&correlation_id);
                    }
                    DialogueCommand::ProcessAudio {
                        causation_id,
                        correlation_id,
                        pcm_bytes,
                    } => {
                        tracing::info!("DialogueEngine: processing audio input");
                        let session_id = "default";
                        let surface_mode = "companion";
                        if cancellation_tracker.is_completed(&correlation_id) {
                            emit_dialogue_lifecycle(
                                &event_bus,
                                EventKind::OutputFailed,
                                OperationStatus::Failed,
                                &correlation_id,
                                &causation_id,
                                with_dialogue_route(
                                    serde_json::json!({ "input_type": "audio" }),
                                    session_id,
                                    surface_mode,
                                ),
                                Some(ProtocolError::new(
                                    crate::interface::ProtocolErrorKind::Conflict,
                                    "dialogue.duplicate_turn",
                                    "Dialogue turn id has already reached a terminal state.",
                                )),
                            );
                            continue;
                        }
                        if cancellation_tracker.take_pending(&correlation_id) {
                            emit_dialogue_lifecycle(
                                &event_bus,
                                EventKind::OutputFailed,
                                OperationStatus::Cancelled,
                                &correlation_id,
                                &causation_id,
                                with_dialogue_route(
                                    serde_json::json!({
                                        "input_type": "audio",
                                        "cancelled_before_start": true,
                                    }),
                                    session_id,
                                    surface_mode,
                                ),
                                Some(ProtocolError::new(
                                    crate::interface::ProtocolErrorKind::Cancelled,
                                    "dialogue.cancelled",
                                    "Audio dialogue operation was cancelled before execution.",
                                )),
                            );
                            cancellation_tracker.complete(&correlation_id);
                            continue;
                        }
                        let op_bus = event_bus.with_dialogue_context(
                            "engine.dialogue",
                            Some("ui.frontend".into()),
                            Some(correlation_id.clone()),
                            Some(causation_id.clone()),
                            session_id,
                            surface_mode,
                        );
                        emit_dialogue_lifecycle(
                            &event_bus,
                            EventKind::OutputStarted,
                            OperationStatus::Started,
                            &correlation_id,
                            &causation_id,
                            with_dialogue_route(
                                serde_json::json!({ "input_type": "audio" }),
                                session_id,
                                surface_mode,
                            ),
                            None,
                        );
                        let audio_turn = async {
                            match asr.transcribe_bytes(&pcm_bytes, 16000).await {
                                Ok(asr_text) if !asr_text.trim().is_empty() => {
                                    op_bus.emit(AppEvent::Multimodal(MultimodalEvent::AsrResult {
                                        text: asr_text.trim().to_string(),
                                    }));
                                    op_bus.emit(AppEvent::Dialogue(DialogueEvent::ZhToken {
                                        text: "思考中...".into(),
                                    }));
                                    match service
                                        .reply_stream(
                                            asr_text.trim(),
                                            "",
                                            asr_text.trim(),
                                            "default",
                                            crate::interface::reply::TurnOrigin::Direct,
                                            op_bus.clone(),
                                            DialogueTurnContext::direct(),
                                        )
                                        .await
                                    {
                                        Ok(()) => emit_dialogue_lifecycle(
                                            &event_bus,
                                            EventKind::OutputFinished,
                                            OperationStatus::Finished,
                                            &correlation_id,
                                            &causation_id,
                                            with_dialogue_route(
                                                serde_json::json!({ "input_type": "audio" }),
                                                session_id,
                                                surface_mode,
                                            ),
                                            None,
                                        ),
                                        Err(e) => {
                                            op_bus.emit(AppEvent::Dialogue(DialogueEvent::Error {
                                                text: e.to_string(),
                                            }));
                                            emit_dialogue_lifecycle(
                                                &event_bus,
                                                EventKind::OutputFailed,
                                                OperationStatus::Failed,
                                                &correlation_id,
                                                &causation_id,
                                                with_dialogue_route(
                                                    serde_json::Value::Null,
                                                    session_id,
                                                    surface_mode,
                                                ),
                                                Some(ProtocolError::from(&e)),
                                            );
                                        }
                                    }
                                }
                                Ok(_) => {
                                    let message = "没有识别到清晰语音。";
                                    op_bus.emit(AppEvent::Dialogue(DialogueEvent::Error {
                                        text: message.into(),
                                    }));
                                    emit_dialogue_lifecycle(
                                        &event_bus,
                                        EventKind::OutputFailed,
                                        OperationStatus::Failed,
                                        &correlation_id,
                                        &causation_id,
                                        with_dialogue_route(
                                            serde_json::Value::Null,
                                            session_id,
                                            surface_mode,
                                        ),
                                        Some(ProtocolError::new(
                                            crate::interface::ProtocolErrorKind::BadRequest,
                                            "audio.empty_transcript",
                                            message,
                                        )),
                                    );
                                }
                                Err(e) => {
                                    op_bus.emit(AppEvent::Dialogue(DialogueEvent::Error {
                                        text: e.to_string(),
                                    }));
                                    emit_dialogue_lifecycle(
                                        &event_bus,
                                        EventKind::OutputFailed,
                                        OperationStatus::Failed,
                                        &correlation_id,
                                        &causation_id,
                                        with_dialogue_route(
                                            serde_json::Value::Null,
                                            session_id,
                                            surface_mode,
                                        ),
                                        Some(ProtocolError::from(&e)),
                                    );
                                }
                            }
                        };
                        tokio::pin!(audio_turn);
                        loop {
                            tokio::select! {
                                biased;
                                Some(control) = control_rx.recv() => {
                                    if control.target_turn_id.as_deref().is_none()
                                        || control.target_turn_id.as_deref() == Some(correlation_id.as_str())
                                    {
                                        service.cancel_current_stream();
                                        tracing::info!(
                                            turn_id = %correlation_id,
                                            interrupt_command_id = %control.causation_id,
                                            "Audio dialogue turn cancelled through priority control plane"
                                        );
                                        op_bus.emit(AppEvent::Dialogue(DialogueEvent::Error {
                                            text: "cancelled".into(),
                                        }));
                                        emit_dialogue_lifecycle(
                                            &event_bus,
                                            EventKind::OutputFailed,
                                            OperationStatus::Cancelled,
                                            &correlation_id,
                                            &causation_id,
                                            with_dialogue_route(
                                                serde_json::json!({ "input_type": "audio" }),
                                                session_id,
                                                surface_mode,
                                            ),
                                            Some(ProtocolError::new(
                                                crate::interface::ProtocolErrorKind::Cancelled,
                                                "dialogue.cancelled",
                                                "Audio dialogue operation was interrupted.",
                                            )),
                                        );
                                        break;
                                    } else if let Some(target_turn_id) = control.target_turn_id.as_deref() {
                                        cancellation_tracker.request(target_turn_id);
                                    }
                                }
                                _ = &mut audio_turn => break,
                            }
                        }
                        cancellation_tracker.complete(&correlation_id);
                    }
                    DialogueCommand::CustomAgent {
                        provider,
                        model,
                        system_prompt,
                        messages,
                        output_schema,
                        conversation_id,
                        participant_id,
                        response_tx,
                    } => {
                        let Ok(permit) = custom_agent_slots.clone().try_acquire_owned() else {
                            let _ = response_tx.send(Err(crate::AppError::Conflict {
                                code: "dialogue.custom_agent_busy".into(),
                                message: "Custom-agent concurrency is full; retry shortly".into(),
                                details: serde_json::json!({ "retryable": true }),
                            }));
                            continue;
                        };
                        let service = service.clone();
                        tokio::spawn(async move {
                            let _permit = permit;
                            let result = service
                                .chat_custom(
                                    &provider,
                                    &model,
                                    &system_prompt,
                                    &messages,
                                    output_schema.as_ref(),
                                    conversation_id.as_deref(),
                                    participant_id.as_deref(),
                                )
                                .await;
                            let _ = response_tx.send(result);
                        });
                    }
                }
            }
        });

        Self {
            metadata: ObjectMetadata::new("engine.dialogue", ObjectType::Engine, "Dialogue Engine"),
            command_tx: tx,
            control_tx,
        }
    }

    pub fn send_text(&self, text: &str, session_id: &str) {
        let _ = self.send_text_tracked(
            new_protocol_id("cmd"),
            new_protocol_id("turn"),
            text,
            session_id,
        );
    }

    pub fn send_text_tracked(
        &self,
        causation_id: String,
        correlation_id: CorrelationId,
        text: &str,
        session_id: &str,
    ) -> crate::Result<()> {
        self.send_text_with_context_tracked(
            causation_id,
            correlation_id,
            text,
            session_id,
            "",
            "",
            crate::interface::reply::TurnOrigin::Direct,
            DialogueTurnContext::direct(),
        )
    }

    pub fn send_text_with_context_tracked(
        &self,
        causation_id: String,
        correlation_id: CorrelationId,
        text: &str,
        session_id: &str,
        vision_context: &str,
        audio_context: &str,
        origin: crate::interface::reply::TurnOrigin,
        turn_context: DialogueTurnContext,
    ) -> crate::Result<()> {
        self.enqueue(DialogueCommand::ProcessText {
            causation_id,
            correlation_id,
            user_input: text.to_string(),
            vision_context: vision_context.to_string(),
            audio_context: audio_context.to_string(),
            session_id: session_id.to_string(),
            origin,
            turn_context,
        })
    }

    pub fn send_audio(&self, pcm: Vec<u8>) {
        let _ = self.send_audio_tracked(new_protocol_id("cmd"), new_protocol_id("turn"), pcm);
    }

    pub fn send_audio_tracked(
        &self,
        causation_id: String,
        correlation_id: CorrelationId,
        pcm: Vec<u8>,
    ) -> crate::Result<()> {
        self.enqueue(DialogueCommand::ProcessAudio {
            causation_id,
            correlation_id,
            pcm_bytes: pcm,
        })
    }

    pub fn interrupt(&self) {
        self.interrupt_with_target(new_protocol_id("cmd"), None);
    }

    pub fn interrupt_tracked(&self, causation_id: String, correlation_id: CorrelationId) {
        self.interrupt_with_target(causation_id, Some(correlation_id));
    }

    fn interrupt_with_target(&self, causation_id: String, target_turn_id: Option<String>) {
        let _ = self.control_tx.send(DialogueControl {
            causation_id,
            target_turn_id,
        });
    }

    fn enqueue(&self, command: DialogueCommand) -> crate::Result<()> {
        self.command_tx
            .try_send(command)
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => crate::AppError::Conflict {
                    code: "dialogue.busy".into(),
                    message: "Dialogue work queue is full; retry after the active turn finishes"
                        .into(),
                    details: serde_json::json!({ "retryable": true }),
                },
                mpsc::error::TrySendError::Closed(_) => {
                    crate::AppError::Other("DialogueEngine actor is not running".into())
                }
            })
    }
}

impl AppObject for DialogueEngine {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_command_handler(&self) -> Option<&dyn CommandHandler> {
        Some(self)
    }
}

impl CommandHandler for DialogueEngine {
    fn handle_command<'a>(
        &'a self,
        command: AppCommand,
    ) -> futures::future::BoxFuture<'a, crate::Result<CommandResult>> {
        Box::pin(async move {
            let correlation_id = command
                .correlation_id
                .clone()
                .unwrap_or_else(|| format!("turn_{}", command.id));
            match command.kind {
                crate::interface::CommandKind::DialogueSendText => {
                    let text = command
                        .payload
                        .get("text")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| {
                            crate::AppError::Parse("Missing 'text' in payload".into())
                        })?;
                    let explicit_session_id = match command.payload.get("session_id") {
                        None => None,
                        Some(serde_json::Value::String(value)) => Some(value.as_str()),
                        Some(_) => {
                            return Err(crate::AppError::Parse(
                                "dialogue session_id must be a string".into(),
                            ));
                        }
                    };
                    let session_id = explicit_session_id.unwrap_or("default");
                    crate::interface::validate_route_id("dialogue session_id", session_id)?;
                    let vision_context = command
                        .payload
                        .get("vision_context")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let audio_context = command
                        .payload
                        .get("audio_context")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let origin_str = command
                        .payload
                        .get("origin")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let origin = match origin_str {
                        "proactive" => crate::interface::reply::TurnOrigin::Proactive,
                        "vision" => crate::interface::reply::TurnOrigin::Vision,
                        _ if !vision_context.is_empty() => {
                            crate::interface::reply::TurnOrigin::Vision
                        }
                        _ => crate::interface::reply::TurnOrigin::Direct,
                    };
                    // Resolve the typed per-turn context from the
                    // command payload's optional `turn_context`. Absent
                    // values resolve to a direct context.
                    let turn_context = DialogueTurnContext::from_command_payload(&command.payload)?;
                    validate_rp_session_route(explicit_session_id, &turn_context)?;
                    self.send_text_with_context_tracked(
                        command.id.clone(),
                        correlation_id,
                        text,
                        session_id,
                        vision_context,
                        audio_context,
                        origin,
                        turn_context,
                    )?;
                }
                crate::interface::CommandKind::DialogueSendAudio => {
                    let audio_val = command.payload.get("audio").ok_or_else(|| {
                        crate::AppError::Parse("Missing 'audio' in payload".into())
                    })?;
                    let audio: Vec<u8> = serde_json::from_value(audio_val.clone())?;
                    self.send_audio_tracked(command.id.clone(), correlation_id, audio)?;
                }
                crate::interface::CommandKind::DialogueInterrupt => {
                    let target_turn_id = command
                        .payload
                        .get("turn_id")
                        .and_then(|value| value.as_str())
                        .map(str::to_string);
                    self.interrupt_with_target(command.id.clone(), target_turn_id);
                }
                crate::interface::CommandKind::DialogueCustomAgent => {
                    let provider = command
                        .payload
                        .get("provider")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let model = command
                        .payload
                        .get("model")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let system_prompt = command
                        .payload
                        .get("system_prompt")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| {
                            crate::AppError::Parse("Missing 'system_prompt' in payload".into())
                        })?
                        .to_string();
                    let messages: Vec<serde_json::Value> = serde_json::from_value(
                        command.payload.get("messages").cloned().ok_or_else(|| {
                            crate::AppError::Parse("Missing 'messages' in payload".into())
                        })?,
                    )?;
                    let output_schema = command.payload.get("output_schema").cloned();
                    let conversation_id = command
                        .payload
                        .get("conversation_id")
                        .and_then(|value| value.as_str())
                        .map(str::to_string);
                    let participant_id = command
                        .payload
                        .get("participant_id")
                        .and_then(|value| value.as_str())
                        .map(str::to_string);
                    let (response_tx, response_rx) = oneshot::channel();
                    self.enqueue(DialogueCommand::CustomAgent {
                        provider,
                        model,
                        system_prompt,
                        messages,
                        output_schema,
                        conversation_id,
                        participant_id,
                        response_tx,
                    })?;
                    let reply = response_rx.await.map_err(|_| {
                        crate::AppError::Other(
                            "DialogueEngine custom agent response dropped".into(),
                        )
                    })??;
                    return Ok(CommandResult::finished(&command, serde_json::json!(reply)));
                }
                _ => {
                    return Err(crate::AppError::Unsupported(format!(
                        "Command kind {:?} not supported by DialogueEngine",
                        command.kind
                    )))
                }
            }
            Ok(CommandResult::accepted(&command))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targeted_cancellation_waits_for_its_queued_turn() {
        let mut tracker = TurnCancellationTracker::default();
        tracker.request("turn-x");

        assert!(!tracker.take_pending("turn-y"));
        assert!(tracker.take_pending("turn-x"));
        assert!(!tracker.take_pending("turn-x"));
    }

    #[test]
    fn late_cancellation_cannot_reactivate_a_completed_turn_id() {
        let mut tracker = TurnCancellationTracker::default();
        tracker.complete("turn-x");
        tracker.request("turn-x");

        assert!(tracker.is_completed("turn-x"));
        assert!(!tracker.take_pending("turn-x"));
    }

    #[test]
    fn cancellation_tombstones_are_bounded() {
        let mut tracker = TurnCancellationTracker::default();
        for index in 0..(RECENT_TURN_TRACKER_CAPACITY + 1) {
            tracker.request(&format!("turn-{index}"));
        }

        assert!(!tracker.take_pending("turn-0"));
        assert!(tracker.take_pending(&format!("turn-{RECENT_TURN_TRACKER_CAPACITY}")));
    }

    #[test]
    fn rp_session_route_requires_one_exact_authoritative_id() {
        let context = DialogueTurnContext {
            rp: Some(crate::domain::rp::RpTurnContext {
                session_id: "roleplay.default".into(),
                mode: crate::domain::rp::RpMode::Roleplay,
                ..crate::domain::rp::RpTurnContext::default()
            }),
            ..DialogueTurnContext::direct()
        };

        assert!(validate_rp_session_route(Some("roleplay.default"), &context).is_ok());
        for invalid in [None, Some("default"), Some(" roleplay.default "), Some("")] {
            assert!(validate_rp_session_route(invalid, &context).is_err());
        }
    }
}

fn with_dialogue_route(
    mut payload: serde_json::Value,
    session_id: &str,
    surface_mode: &str,
) -> serde_json::Value {
    if !payload.is_object() {
        payload = serde_json::json!({});
    }
    payload["session_id"] = serde_json::json!(session_id);
    payload["surface_mode"] = serde_json::json!(surface_mode);
    payload
}

fn validate_rp_session_route(
    explicit_session_id: Option<&str>,
    turn_context: &DialogueTurnContext,
) -> crate::Result<()> {
    let Some(rp) = turn_context.rp.as_ref() else {
        return Ok(());
    };
    let matches_rp_session = explicit_session_id
        .filter(|value| crate::interface::is_canonical_route_id(value))
        .is_some_and(|value| value == rp.session_id);
    if matches_rp_session {
        Ok(())
    } else {
        Err(crate::AppError::Parse(
            "RP dialogue requires top-level session_id to exactly match turn_context.rp.sessionId"
                .into(),
        ))
    }
}

fn emit_dialogue_lifecycle(
    event_bus: &EventBus,
    kind: EventKind,
    status: OperationStatus,
    correlation_id: &str,
    causation_id: &str,
    payload: serde_json::Value,
    error: Option<ProtocolError>,
) {
    let mut event = ObjectEvent::new(new_protocol_id("evt"), "engine.dialogue", kind)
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
