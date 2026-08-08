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
            loop {
                let cmd = tokio::select! {
                    biased;
                    Some(control) = control_rx.recv() => {
                        tracing::debug!(
                            interrupt_command_id = %control.causation_id,
                            target_turn_id = ?control.target_turn_id,
                            "Ignoring dialogue interrupt because no text turn is active"
                        );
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
                        let op_bus = event_bus.with_context(
                            "engine.dialogue",
                            Some("ui.frontend".into()),
                            Some(correlation_id.clone()),
                            Some(causation_id.clone()),
                        );
                        emit_dialogue_lifecycle(
                            &event_bus,
                            EventKind::OutputStarted,
                            OperationStatus::Started,
                            &correlation_id,
                            &causation_id,
                            serde_json::json!({ "input_type": "text" }),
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
                                serde_json::json!({ "input_type": "text" }),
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
                                    serde_json::json!({ "input_type": "text" }),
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
                                    serde_json::Value::Null,
                                    Some(ProtocolError::from(&e)),
                                );
                            }
                        }
                    }
                    DialogueCommand::ProcessAudio {
                        causation_id,
                        correlation_id,
                        pcm_bytes,
                    } => {
                        tracing::info!("DialogueEngine: processing audio input");
                        let op_bus = event_bus.with_context(
                            "engine.dialogue",
                            Some("ui.frontend".into()),
                            Some(correlation_id.clone()),
                            Some(causation_id.clone()),
                        );
                        emit_dialogue_lifecycle(
                            &event_bus,
                            EventKind::OutputStarted,
                            OperationStatus::Started,
                            &correlation_id,
                            &causation_id,
                            serde_json::json!({ "input_type": "audio" }),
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
                                            serde_json::json!({ "input_type": "audio" }),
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
                                                serde_json::Value::Null,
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
                                        serde_json::Value::Null,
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
                                        serde_json::Value::Null,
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
                                            serde_json::json!({ "input_type": "audio" }),
                                            Some(ProtocolError::new(
                                                crate::interface::ProtocolErrorKind::Cancelled,
                                                "dialogue.cancelled",
                                                "Audio dialogue operation was interrupted.",
                                            )),
                                        );
                                        break;
                                    }
                                }
                                _ = &mut audio_turn => break,
                            }
                        }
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
                    let session_id = command
                        .payload
                        .get("session_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("default");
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
                    let turn_context = DialogueTurnContext::from_command_payload(&command.payload);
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
