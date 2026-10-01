//! Reusable owner-configured dialogue execution. Every operation owns its cancellation token.
use crate::interface::bus::EventBus;
use crate::interface::event_types::{AppEvent, DialogueEvent, MultimodalEvent};
use crate::interface::{
    new_protocol_id, AppCommand, AppObject, BusinessOwner, CommandHandler, CommandResult,
    CorrelationId, EventKind, ObjectEvent, ObjectMetadata, ObjectType, OperationStatus,
    ProtocolError, StardustSubsystem,
};
use crate::service::dialogue::service::LumosDialogueService;
use crate::service::dialogue::turn_policy::DialogueTurnContext;
use crate::service::speech::asr::AsrService;
use crate::service::stardust::conversation::ConversationService;
use crate::{AppError, Result};
use futures::future::BoxFuture;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use tokio::sync::{oneshot, Notify, Semaphore};

pub struct DialogueInput {
    pub user_input: String,
    pub vision_context: String,
    pub audio_context: String,
    pub session_id: String,
    pub origin: crate::interface::reply::TurnOrigin,
    pub turn_context: DialogueTurnContext,
}
pub trait DialogueExecutor: Send + Sync {
    fn execute<'a>(
        &'a self,
        input: DialogueInput,
        bus: EventBus,
        cancel: Arc<AtomicBool>,
    ) -> BoxFuture<'a, Result<()>>;
    fn custom<'a>(
        &'a self,
        provider: String,
        model: String,
        prompt: String,
        messages: Vec<serde_json::Value>,
        schema: Option<serde_json::Value>,
        conversation: Option<String>,
        participant: Option<String>,
        cancel: Arc<AtomicBool>,
    ) -> BoxFuture<'a, Result<String>>;
}
impl DialogueExecutor for LumosDialogueService {
    fn execute<'a>(
        &'a self,
        input: DialogueInput,
        bus: EventBus,
        cancel: Arc<AtomicBool>,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            self.reply_stream_owned(
                &input.user_input,
                &input.vision_context,
                &input.audio_context,
                &input.session_id,
                input.origin,
                bus,
                input.turn_context,
                cancel,
            )
            .await
        })
    }
    fn custom<'a>(
        &'a self,
        provider: String,
        model: String,
        prompt: String,
        messages: Vec<serde_json::Value>,
        schema: Option<serde_json::Value>,
        conversation: Option<String>,
        participant: Option<String>,
        _cancel: Arc<AtomicBool>,
    ) -> BoxFuture<'a, Result<String>> {
        Box::pin(async move {
            self.chat_custom(
                &provider,
                &model,
                &prompt,
                &messages,
                schema.as_ref(),
                conversation.as_deref(),
                participant.as_deref(),
            )
            .await
        })
    }
}
impl DialogueExecutor for ConversationService {
    fn execute<'a>(
        &'a self,
        input: DialogueInput,
        bus: EventBus,
        cancel: Arc<AtomicBool>,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            self.reply_stream_owned(
                &input.user_input,
                &input.vision_context,
                &input.audio_context,
                &input.session_id,
                input.origin,
                bus,
                input.turn_context,
                cancel,
            )
            .await
        })
    }
    fn custom<'a>(
        &'a self,
        provider: String,
        model: String,
        prompt: String,
        messages: Vec<serde_json::Value>,
        schema: Option<serde_json::Value>,
        conversation: Option<String>,
        participant: Option<String>,
        cancel: Arc<AtomicBool>,
    ) -> BoxFuture<'a, Result<String>> {
        Box::pin(async move {
            self.chat_custom_owned(
                &provider,
                &model,
                &prompt,
                &messages,
                schema.as_ref(),
                conversation.as_deref(),
                participant.as_deref(),
                cancel,
            )
            .await
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct OperationIdentity {
    owner: &'static str,
    subsystem: &'static str,
    session: String,
    turn: String,
}
struct Cancellation {
    flag: Arc<AtomicBool>,
    notify: Notify,
}
impl Cancellation {
    fn new() -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(false)),
            notify: Notify::new(),
        }
    }
    fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
        self.notify.notify_one();
    }
    async fn cancelled(&self) {
        loop {
            let notified = self.notify.notified();
            if self.flag.load(Ordering::SeqCst) {
                return;
            }
            notified.await;
        }
    }
}
struct RequestCancellation(Option<Arc<Cancellation>>);
impl RequestCancellation {
    fn disarm(&mut self) {
        self.0 = None;
    }
}
impl Drop for RequestCancellation {
    fn drop(&mut self) {
        if let Some(token) = &self.0 {
            token.cancel();
        }
    }
}
const RECENT_TURN_TRACKER_CAPACITY: usize = 128;
#[derive(Default)]
struct Operations {
    live: HashMap<OperationIdentity, (Arc<Cancellation>, bool)>,
    pending: VecDeque<OperationIdentity>,
    completed: VecDeque<OperationIdentity>,
}
impl Operations {
    fn register(&mut self, id: OperationIdentity) -> Result<Arc<Cancellation>> {
        if self.live.contains_key(&id) || self.completed.contains(&id) {
            return Err(AppError::Conflict {
                code: "dialogue.duplicate_turn".into(),
                message: "Owned turn id already exists".into(),
                details: serde_json::json!({}),
            });
        }
        let token = Arc::new(Cancellation::new());
        if let Some(index) = self.pending.iter().position(|key| key == &id) {
            self.pending.remove(index);
            token.cancel();
        }
        self.live.insert(id, (token.clone(), false));
        Ok(token)
    }
    fn complete(&mut self, id: &OperationIdentity) {
        self.live.remove(id);
        if self.completed.len() == RECENT_TURN_TRACKER_CAPACITY {
            self.completed.pop_front();
        }
        if !self.completed.contains(id) {
            self.completed.push_back(id.clone());
        }
    }
    fn cancel(
        &mut self,
        owner: &'static str,
        subsystem: &'static str,
        session: Option<&str>,
        turn: Option<&str>,
    ) {
        let matches: Vec<_> = self
            .live
            .iter()
            .filter(|(key, (_, active))| {
                key.owner == owner
                    && key.subsystem == subsystem
                    && session.is_none_or(|session| key.session == session)
                    && turn.is_none_or(|turn| key.turn == turn)
                    && (turn.is_some() || *active)
            })
            .map(|(key, (token, _))| (key.clone(), token.clone()))
            .collect();
        // Without a session, a textual id is accepted only when it identifies one operation.
        if session.is_none() && matches.len() > 1 {
            return;
        }
        for (_, token) in &matches {
            token.cancel();
        }
        if matches.is_empty() {
            if let (Some(session), Some(turn)) = (session, turn) {
                let id = OperationIdentity {
                    owner,
                    subsystem,
                    session: session.into(),
                    turn: turn.into(),
                };
                if !self.completed.contains(&id) && !self.pending.contains(&id) {
                    if self.pending.len() == RECENT_TURN_TRACKER_CAPACITY {
                        self.pending.pop_front();
                    }
                    self.pending.push_back(id);
                }
            }
        }
    }
}
struct CompletionSignal {
    done: AtomicBool,
    notify: Notify,
}
impl CompletionSignal {
    fn new() -> Self {
        Self {
            done: AtomicBool::new(false),
            notify: Notify::new(),
        }
    }
    fn finish(&self) {
        self.done.store(true, Ordering::SeqCst);
        self.notify.notify_one();
    }
    async fn finished(&self) {
        loop {
            let notified = self.notify.notified();
            if self.done.load(Ordering::SeqCst) {
                return;
            }
            notified.await;
        }
    }
}
struct SessionLane {
    gate: Arc<tokio::sync::Mutex<()>>,
    tail: Mutex<Weak<CompletionSignal>>,
}
struct Completion {
    registry: Arc<Mutex<Operations>>,
    id: OperationIdentity,
    signal: Arc<CompletionSignal>,
}
impl Drop for Completion {
    fn drop(&mut self) {
        if let Ok(mut state) = self.registry.lock() {
            state.complete(&self.id);
        }
        self.signal.finish();
    }
}

pub enum DialogueCommand {
    ProcessText {
        causation_id: String,
        correlation_id: CorrelationId,
        user_input: String,
        vision_context: String,
        audio_context: String,
        session_id: String,
        origin: crate::interface::reply::TurnOrigin,
        turn_context: DialogueTurnContext,
    },
    ProcessAudio {
        causation_id: String,
        correlation_id: CorrelationId,
        pcm_bytes: Vec<u8>,
        session_id: String,
        audio_context: String,
        turn_context: DialogueTurnContext,
    },
    CustomAgent {
        causation_id: String,
        correlation_id: CorrelationId,
        provider: String,
        model: String,
        system_prompt: String,
        messages: Vec<serde_json::Value>,
        output_schema: Option<serde_json::Value>,
        conversation_id: Option<String>,
        participant_id: Option<String>,
        session_id: String,
        subsystem: &'static str,
        response_tx: oneshot::Sender<Result<String>>,
    },
}
pub struct DialogueEngine {
    metadata: ObjectMetadata,
    owner: BusinessOwner,
    executor: Arc<dyn DialogueExecutor>,
    asr: Arc<AsrService>,
    bus: EventBus,
    registry: Arc<Mutex<Operations>>,
    queue_slots: Arc<Semaphore>,
    execution_slots: Arc<Semaphore>,
    sessions: Arc<Mutex<HashMap<String, Weak<SessionLane>>>>,
}
impl DialogueEngine {
    pub fn spawn_lumos(
        service: Arc<LumosDialogueService>,
        asr: Arc<AsrService>,
        bus: EventBus,
        capacity: usize,
    ) -> Self {
        Self::new(
            BusinessOwner::Lumos,
            "engine.dialogue",
            service,
            asr,
            bus,
            capacity,
            1,
        )
    }
    pub fn spawn_stardust(
        service: Arc<ConversationService>,
        asr: Arc<AsrService>,
        bus: EventBus,
        capacity: usize,
    ) -> Self {
        Self::new(
            BusinessOwner::Stardust,
            "engine.stardust.conversation",
            service,
            asr,
            bus,
            capacity,
            4,
        )
    }
    /// Inject a deterministic executor into the actual debug scheduler for exact-artifact acceptance.
    #[cfg(debug_assertions)]
    pub fn spawn_diagnostic(
        owner: BusinessOwner,
        executor: Arc<dyn DialogueExecutor>,
        asr: Arc<AsrService>,
        bus: EventBus,
        capacity: usize,
    ) -> Self {
        let (id, concurrency) = match owner {
            BusinessOwner::Lumos => ("engine.dialogue", 1),
            BusinessOwner::Stardust => ("engine.stardust.conversation", 4),
        };
        Self::new(owner, id, executor, asr, bus, capacity, concurrency)
    }
    #[cfg(debug_assertions)]
    pub fn interrupt_owned_diagnostic(&self, session: &str, turn: &str) {
        self.interrupt_with_target(
            new_protocol_id("cmd"),
            Some(session.into()),
            Some(turn.into()),
        );
    }
    pub(crate) fn new(
        owner: BusinessOwner,
        id: &str,
        executor: Arc<dyn DialogueExecutor>,
        asr: Arc<AsrService>,
        bus: EventBus,
        capacity: usize,
        concurrency: usize,
    ) -> Self {
        Self {
            metadata: ObjectMetadata::new(id, ObjectType::Engine, "Owned Dialogue Engine"),
            owner,
            executor,
            asr,
            bus,
            registry: Arc::new(Mutex::new(Operations::default())),
            queue_slots: Arc::new(Semaphore::new(capacity.clamp(1, 16) + concurrency)),
            execution_slots: Arc::new(Semaphore::new(concurrency)),
            sessions: Arc::new(Mutex::new(HashMap::new())),
        }
    }
    fn names(&self) -> (&'static str, &'static str, &'static str) {
        match self.owner {
            BusinessOwner::Lumos => ("lumos", "dialogue", "companion"),
            BusinessOwner::Stardust => ("stardust", "conversation", "stardust"),
        }
    }
    pub fn send_text(&self, text: &str, session: &str) {
        let _ = self.send_text_tracked(
            new_protocol_id("cmd"),
            new_protocol_id("turn"),
            text,
            session,
        );
    }
    pub fn send_text_tracked(
        &self,
        causation_id: String,
        correlation_id: String,
        text: &str,
        session: &str,
    ) -> Result<()> {
        self.send_text_with_context_tracked(
            causation_id,
            correlation_id,
            text,
            session,
            "",
            "",
            crate::interface::reply::TurnOrigin::Direct,
            DialogueTurnContext::direct(),
        )
    }
    pub fn send_text_with_context_tracked(
        &self,
        causation_id: String,
        correlation_id: String,
        text: &str,
        session: &str,
        vision: &str,
        audio: &str,
        origin: crate::interface::reply::TurnOrigin,
        context: DialogueTurnContext,
    ) -> Result<()> {
        crate::interface::validate_route_id("dialogue session_id", session)?;
        match self.owner {
            BusinessOwner::Lumos if context.conversation.is_some() => {
                return Err(AppError::Parse(
                    "Platform context cannot execute in Lumos".into(),
                ))
            }
            BusinessOwner::Stardust
                if context
                    .conversation
                    .as_ref()
                    .is_none_or(|c| c.session_id != session) =>
            {
                return Err(AppError::Parse(
                    "Stardust conversation requires matching context session".into(),
                ))
            }
            _ => {}
        }
        self.enqueue(DialogueCommand::ProcessText {
            causation_id,
            correlation_id,
            user_input: text.into(),
            vision_context: vision.into(),
            audio_context: audio.into(),
            session_id: session.into(),
            origin,
            turn_context: context,
        })
        .map(|_| ())
    }
    pub fn send_audio(&self, pcm: Vec<u8>) {
        let _ = self.send_audio_tracked(new_protocol_id("cmd"), new_protocol_id("turn"), pcm);
    }
    pub fn send_audio_tracked(
        &self,
        causation_id: String,
        correlation_id: String,
        pcm_bytes: Vec<u8>,
    ) -> Result<()> {
        self.send_audio_routed(
            causation_id,
            correlation_id,
            pcm_bytes,
            "default".into(),
            String::new(),
            DialogueTurnContext::direct(),
        )
    }
    fn send_audio_routed(
        &self,
        causation_id: String,
        correlation_id: String,
        pcm_bytes: Vec<u8>,
        session_id: String,
        audio_context: String,
        turn_context: DialogueTurnContext,
    ) -> Result<()> {
        if self.owner != BusinessOwner::Lumos || turn_context.conversation.is_some() {
            return Err(AppError::Unsupported("Audio input belongs to Lumos".into()));
        }
        crate::interface::validate_route_id("audio session_id", &session_id)?;
        self.enqueue(DialogueCommand::ProcessAudio {
            causation_id,
            correlation_id,
            pcm_bytes,
            session_id,
            audio_context,
            turn_context,
        })
        .map(|_| ())
    }
    pub fn interrupt(&self) {
        self.interrupt_with_target(new_protocol_id("cmd"), None, None);
    }
    pub fn interrupt_tracked(&self, causation: String, turn: String) {
        self.interrupt_with_target(causation, None, Some(turn));
    }
    pub(crate) fn interrupt_with_target(
        &self,
        _causation: String,
        session: Option<String>,
        turn: Option<String>,
    ) {
        let (_, subsystem, _) = self.names();
        self.interrupt_in_subsystem(subsystem, session, turn);
    }
    fn interrupt_in_subsystem(
        &self,
        subsystem: &'static str,
        session: Option<String>,
        turn: Option<String>,
    ) {
        let (owner, _, _) = self.names();
        if let Ok(mut registry) = self.registry.lock() {
            registry.cancel(owner, subsystem, session.as_deref(), turn.as_deref());
        }
    }
    fn enqueue(&self, command: DialogueCommand) -> Result<Arc<Cancellation>> {
        let (causation, turn, session) = match &command {
            DialogueCommand::ProcessText {
                causation_id,
                correlation_id,
                session_id,
                ..
            } => (
                causation_id.clone(),
                correlation_id.clone(),
                session_id.clone(),
            ),
            DialogueCommand::ProcessAudio {
                causation_id,
                correlation_id,
                session_id,
                ..
            } => (
                causation_id.clone(),
                correlation_id.clone(),
                session_id.clone(),
            ),
            DialogueCommand::CustomAgent {
                causation_id,
                correlation_id,
                session_id,
                ..
            } => (
                causation_id.clone(),
                correlation_id.clone(),
                session_id.clone(),
            ),
        };
        let queue =
            self.queue_slots
                .clone()
                .try_acquire_owned()
                .map_err(|_| AppError::Conflict {
                    code: "dialogue.busy".into(),
                    message: "Owned dialogue queue is full".into(),
                    details: serde_json::json!({"retryable":true}),
                })?;
        let (owner, default_subsystem, surface) = self.names();
        let subsystem = match &command {
            DialogueCommand::CustomAgent { subsystem, .. } => *subsystem,
            _ => default_subsystem,
        };
        let lane_key = format!("{subsystem}\0{session}");
        let id = OperationIdentity {
            owner,
            subsystem,
            session: session.clone(),
            turn: turn.clone(),
        };
        let token = self
            .registry
            .lock()
            .map_err(|_| AppError::Other("Dialogue operation registry poisoned".into()))?
            .register(id.clone())?;
        let lane = {
            let mut sessions = self
                .sessions
                .lock()
                .map_err(|_| AppError::Other("Dialogue session registry poisoned".into()))?;
            sessions.retain(|_, gate| gate.strong_count() > 0);
            match sessions.get(&lane_key).and_then(Weak::upgrade) {
                Some(gate) => gate,
                None => {
                    let gate = Arc::new(SessionLane {
                        gate: Arc::new(tokio::sync::Mutex::new(())),
                        tail: Mutex::new(Weak::new()),
                    });
                    sessions.insert(lane_key, Arc::downgrade(&gate));
                    gate
                }
            }
        };
        // Reservation happens at enqueue time, before the runtime can reorder task polling.
        let signal = Arc::new(CompletionSignal::new());
        let predecessor = {
            let mut tail = lane
                .tail
                .lock()
                .map_err(|_| AppError::Other("Dialogue queue lane poisoned".into()))?;
            let predecessor = tail.upgrade();
            *tail = Arc::downgrade(&signal);
            predecessor
        };
        let executor = self.executor.clone();
        let asr = self.asr.clone();
        let registry = self.registry.clone();
        let execution = self.execution_slots.clone();
        let source = self.metadata.id.clone();
        let bus = self.bus.clone();
        let request_token = token.clone();
        tokio::spawn(async move {
            let _queue = queue;
            let _completion = Completion {
                registry: registry.clone(),
                id: id.clone(),
                signal,
            };
            let op_bus = bus.with_dialogue_context(
                &source,
                Some("ui.frontend".into()),
                Some(turn.clone()),
                Some(causation.clone()),
                session.clone(),
                surface,
            );
            let prepared = async {
                if let Some(predecessor) = predecessor {
                    predecessor.finished().await;
                }
                let session_permit = lane.gate.clone().lock_owned().await;
                let execution_permit = execution
                    .acquire_owned()
                    .await
                    .map_err(|_| AppError::Other("Dialogue executor closed".into()))?;
                Ok::<_, AppError>((session_permit, execution_permit))
            };
            let permits =
                tokio::select! {biased;_ = token.cancelled()=>None, result=prepared=>result.ok()};
            let Some(_permits) = permits else {
                emit_lifecycle(
                    &bus,
                    &source,
                    EventKind::OutputFailed,
                    OperationStatus::Cancelled,
                    &turn,
                    &causation,
                    &session,
                    owner,
                    subsystem,
                    surface,
                    Some(ProtocolError::new(
                        crate::interface::ProtocolErrorKind::Cancelled,
                        "dialogue.cancelled",
                        "Owned operation cancelled before execution",
                    )),
                );
                return;
            };
            if let Ok(mut state) = registry.lock() {
                if let Some((_, active)) = state.live.get_mut(&id) {
                    *active = true;
                }
            }
            emit_lifecycle(
                &bus,
                &source,
                EventKind::OutputStarted,
                OperationStatus::Started,
                &turn,
                &causation,
                &session,
                owner,
                subsystem,
                surface,
                None,
            );
            let run = async {
                match command {
                    DialogueCommand::ProcessText {
                        user_input,
                        vision_context,
                        audio_context,
                        session_id,
                        origin,
                        turn_context,
                        ..
                    } => {
                        op_bus.emit(AppEvent::Dialogue(DialogueEvent::ZhToken {
                            text: "思考中...".into(),
                        }));
                        executor
                            .execute(
                                DialogueInput {
                                    user_input,
                                    vision_context,
                                    audio_context,
                                    session_id,
                                    origin,
                                    turn_context,
                                },
                                op_bus.clone(),
                                token.flag.clone(),
                            )
                            .await
                    }
                    DialogueCommand::ProcessAudio {
                        pcm_bytes,
                        session_id,
                        audio_context,
                        turn_context,
                        ..
                    } => {
                        let text = asr.transcribe_bytes(&pcm_bytes, 16000).await?;
                        if text.trim().is_empty() {
                            return Err(AppError::Parse("没有识别到清晰语音。".into()));
                        }
                        op_bus.emit(AppEvent::Multimodal(MultimodalEvent::AsrResult {
                            text: text.trim().into(),
                        }));
                        executor
                            .execute(
                                DialogueInput {
                                    user_input: text.trim().into(),
                                    vision_context: String::new(),
                                    audio_context: if audio_context.is_empty() {
                                        text.trim().into()
                                    } else {
                                        format!("{}\n{}", text.trim(), audio_context)
                                    },
                                    session_id,
                                    origin: crate::interface::reply::TurnOrigin::Direct,
                                    turn_context,
                                },
                                op_bus.clone(),
                                token.flag.clone(),
                            )
                            .await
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
                        ..
                    } => {
                        let result = executor
                            .custom(
                                provider,
                                model,
                                system_prompt,
                                messages,
                                output_schema,
                                conversation_id,
                                participant_id,
                                token.flag.clone(),
                            )
                            .await;
                        let status = result
                            .as_ref()
                            .map(|_| ())
                            .map_err(|e| AppError::Other(e.to_string()));
                        let _ = response_tx.send(result);
                        status
                    }
                }
            };
            let result = tokio::select! {biased;_ = token.cancelled()=>Err(AppError::Other("cancelled".into())),result=run=>result};
            match result {
                Ok(()) => emit_lifecycle(
                    &bus,
                    &source,
                    EventKind::OutputFinished,
                    OperationStatus::Finished,
                    &turn,
                    &causation,
                    &session,
                    owner,
                    subsystem,
                    surface,
                    None,
                ),
                Err(error) => {
                    let cancelled = token.flag.load(Ordering::SeqCst);
                    if subsystem != "activity" {
                        op_bus.emit(AppEvent::Dialogue(DialogueEvent::Error {
                            text: if cancelled {
                                "cancelled".into()
                            } else {
                                error.to_string()
                            },
                        }));
                    }
                    emit_lifecycle(
                        &bus,
                        &source,
                        EventKind::OutputFailed,
                        if cancelled {
                            OperationStatus::Cancelled
                        } else {
                            OperationStatus::Failed
                        },
                        &turn,
                        &causation,
                        &session,
                        owner,
                        subsystem,
                        surface,
                        Some(if cancelled {
                            ProtocolError::new(
                                crate::interface::ProtocolErrorKind::Cancelled,
                                "dialogue.cancelled",
                                "Owned operation interrupted",
                            )
                        } else {
                            ProtocolError::from(&error)
                        }),
                    );
                }
            }
        });
        Ok(request_token)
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
    fn handle_command<'a>(&'a self, command: AppCommand) -> BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            let resolved = crate::interface::resolve_dialogue_owner(&command)?
                .ok_or_else(|| AppError::Unsupported("Not a dialogue command".into()))?;
            if command.target != self.metadata.id || resolved.owner != self.owner {
                return Err(AppError::Parse("Dialogue target owner mismatch".into()));
            }
            let turn = command
                .correlation_id
                .clone()
                .unwrap_or_else(|| format!("turn_{}", command.id));
            match command.kind {
                crate::interface::CommandKind::DialogueSendText => {
                    let text = command
                        .payload
                        .get("text")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| AppError::Parse("Missing text".into()))?;
                    let session = resolved.session_id.as_deref().unwrap_or("default");
                    let context = DialogueTurnContext::from_command_payload(&command.payload)?;
                    let vision = command
                        .payload
                        .get("vision_context")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let audio = command
                        .payload
                        .get("audio_context")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let origin = match command
                        .payload
                        .get("origin")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                    {
                        "proactive" => crate::interface::reply::TurnOrigin::Proactive,
                        "vision" => crate::interface::reply::TurnOrigin::Vision,
                        _ if !vision.is_empty() => crate::interface::reply::TurnOrigin::Vision,
                        _ => crate::interface::reply::TurnOrigin::Direct,
                    };
                    self.send_text_with_context_tracked(
                        command.id.clone(),
                        turn,
                        text,
                        session,
                        vision,
                        audio,
                        origin,
                        context,
                    )?;
                }
                crate::interface::CommandKind::DialogueSendAudio => {
                    let pcm = serde_json::from_value(
                        command
                            .payload
                            .get("audio")
                            .cloned()
                            .ok_or_else(|| AppError::Parse("Missing audio".into()))?,
                    )?;
                    let context = DialogueTurnContext::from_command_payload(&command.payload)?;
                    let audio_context = command
                        .payload
                        .get("audio_context")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    self.send_audio_routed(
                        command.id.clone(),
                        turn,
                        pcm,
                        resolved.session_id.unwrap_or_else(|| "default".into()),
                        audio_context,
                        context,
                    )?;
                }
                crate::interface::CommandKind::DialogueInterrupt => self.interrupt_in_subsystem(
                    if resolved.subsystem == Some(StardustSubsystem::Activity) {
                        "activity"
                    } else {
                        self.names().1
                    },
                    resolved.session_id,
                    command
                        .payload
                        .get("turn_id")
                        .and_then(|v| v.as_str())
                        .map(str::to_owned),
                ),
                crate::interface::CommandKind::DialogueCustomAgent => {
                    let conversation = command
                        .payload
                        .get("conversation_id")
                        .and_then(|v| v.as_str())
                        .map(str::to_owned);
                    let participant = command
                        .payload
                        .get("participant_id")
                        .and_then(|v| v.as_str())
                        .map(str::to_owned);
                    match (conversation.as_deref(), participant.as_deref()) {
                        (None, None) => {}
                        (Some(c), Some(p)) => {
                            crate::interface::validate_route_id("room conversation_id", c)?;
                            crate::interface::validate_route_id("room participant_id", p)?;
                            if resolved
                                .session_id
                                .as_deref()
                                .is_some_and(|session| session != c)
                            {
                                return Err(AppError::Parse(
                                    "Room and transport session routes must agree".into(),
                                ));
                            }
                        }
                        _ => {
                            return Err(AppError::Parse(
                                "Room conversation_id and participant_id must be supplied together"
                                    .into(),
                            ))
                        }
                    }
                    if self.owner == BusinessOwner::Lumos
                        && (conversation.is_some() || participant.is_some())
                    {
                        return Err(AppError::Unsupported(
                            "Room execution belongs to Stardust".into(),
                        ));
                    }
                    let (tx, rx) = oneshot::channel();
                    let token = self.enqueue(DialogueCommand::CustomAgent {
                        causation_id: command.id.clone(),
                        correlation_id: turn,
                        provider: command
                            .payload
                            .get("provider")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .into(),
                        model: command
                            .payload
                            .get("model")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .into(),
                        system_prompt: command
                            .payload
                            .get("system_prompt")
                            .and_then(|v| v.as_str())
                            .ok_or_else(|| AppError::Parse("Missing system_prompt".into()))?
                            .into(),
                        messages: serde_json::from_value(
                            command
                                .payload
                                .get("messages")
                                .cloned()
                                .ok_or_else(|| AppError::Parse("Missing messages".into()))?,
                        )?,
                        output_schema: command.payload.get("output_schema").cloned(),
                        session_id: resolved.session_id.unwrap_or_else(|| {
                            conversation.clone().unwrap_or_else(|| "custom".into())
                        }),
                        subsystem: if resolved.subsystem == Some(StardustSubsystem::Activity) {
                            "activity"
                        } else {
                            self.names().1
                        },
                        conversation_id: conversation,
                        participant_id: participant,
                        response_tx: tx,
                    })?;
                    let mut request = RequestCancellation(Some(token));
                    let response = rx.await;
                    request.disarm();
                    let reply = response
                        .map_err(|_| AppError::Other("Custom operation cancelled".into()))??;
                    return Ok(CommandResult::finished(&command, serde_json::json!(reply)));
                }
                _ => {
                    return Err(AppError::Unsupported(
                        "Command is unsupported by owned dialogue engine".into(),
                    ))
                }
            }
            Ok(CommandResult::accepted(&command))
        })
    }
}
fn emit_lifecycle(
    bus: &EventBus,
    source: &str,
    kind: EventKind,
    status: OperationStatus,
    turn: &str,
    causation: &str,
    session: &str,
    owner: &str,
    subsystem: &str,
    surface: &str,
    error: Option<ProtocolError>,
) {
    let mut event=ObjectEvent::new(new_protocol_id("evt"),source,kind).with_target("ui.frontend").with_correlation(turn).with_causation(causation).with_status(status)
        .with_payload(serde_json::json!({"session_id":session,"owner":owner,"subsystem":subsystem,"surface_mode":surface}));
    if let Some(error) = error {
        event = event.with_error(error);
    }
    bus.emit_object(event);
}
#[cfg(test)]
mod tests {
    use super::*;
    fn id(owner: &'static str, session: &str, turn: &str) -> OperationIdentity {
        OperationIdentity {
            owner,
            subsystem: if owner == "lumos" {
                "dialogue"
            } else {
                "conversation"
            },
            session: session.into(),
            turn: turn.into(),
        }
    }
    #[test]
    fn cancelled_operation_cannot_be_reset_by_another_owner_or_session() {
        let mut state = Operations::default();
        let lumos = state.register(id("lumos", "same", "turn")).unwrap();
        let a = state.register(id("stardust", "same", "turn")).unwrap();
        let b = state.register(id("stardust", "other", "turn")).unwrap();
        state.cancel("stardust", "conversation", Some("same"), Some("turn"));
        assert!(a.flag.load(Ordering::SeqCst));
        assert!(!lumos.flag.load(Ordering::SeqCst));
        assert!(!b.flag.load(Ordering::SeqCst));
        let next = state.register(id("stardust", "same", "next")).unwrap();
        assert!(!next.flag.load(Ordering::SeqCst));
        assert!(a.flag.load(Ordering::SeqCst));
    }
    #[test]
    fn wrong_session_and_stale_cancel_leave_current_operation_alive() {
        let mut state = Operations::default();
        let token = state.register(id("stardust", "right", "turn")).unwrap();
        state.cancel("stardust", "conversation", Some("wrong"), Some("turn"));
        assert!(!token.flag.load(Ordering::SeqCst));
        state.complete(&id("stardust", "right", "turn"));
        state.cancel("stardust", "conversation", Some("right"), Some("turn"));
        assert!(state.register(id("stardust", "right", "turn")).is_err());
    }
    #[test]
    fn queued_cancellation_is_bound_to_full_owned_identity() {
        let mut state = Operations::default();
        state.cancel("stardust", "conversation", Some("a"), Some("turn"));
        assert!(!state
            .register(id("stardust", "b", "turn"))
            .unwrap()
            .flag
            .load(Ordering::SeqCst));
        assert!(state
            .register(id("stardust", "a", "turn"))
            .unwrap()
            .flag
            .load(Ordering::SeqCst));
    }
    #[tokio::test]
    async fn cancellation_before_wait_is_observed_without_lost_wakeup() {
        let token = Cancellation::new();
        token.cancel();
        tokio::time::timeout(std::time::Duration::from_millis(100), token.cancelled())
            .await
            .unwrap();
    }
}
