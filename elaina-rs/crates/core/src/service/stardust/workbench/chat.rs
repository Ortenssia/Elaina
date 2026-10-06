//! Ordinary Stardust chat: owned histories, explicit routes, no tools or character state.
use crate::domain::stardust::resources::ResourceContextRequest;
use crate::domain::stardust::workbench::*;
use crate::infra::database::postgres_workbench::chat::{ResponseChange, ResponseTransition};
use crate::infra::database::postgres_workbench::PostgresWorkbenchRepository;
use crate::infra::loader::config::{ModelRoute, RuntimeConfig};
use crate::infra::providers::{
    client_factory::build_clients_for_providers, openai_compat_client::OpenAiCompatClient,
};
use crate::service::model_execution::ChatStreamPiece;
use crate::interface::stardust_resources::StardustResourceContext;
use crate::interface::{bus::EventBus, new_protocol_id, EventKind, ObjectEvent, OperationStatus};
use crate::{AppError, Result};
use futures::StreamExt;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex, OnceLock,
};
use tokio::sync::{Notify, Semaphore};

const MAX_INPUT_BYTES: usize = 128 * 1024;
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const MAX_ACTIVE_RESPONSES: usize = 16;
/// Streamed text is persisted and published at most this often, or per KiB.
const STREAM_FLUSH: std::time::Duration = std::time::Duration::from_millis(100);
const ORPHANED_MESSAGE: &str = "The response stopped before its completion could be saved. Saved input and persisted output were retained; retry explicitly.";
type ResponseKey = (String, String, String);
type ConfigurationSource = Arc<dyn Fn() -> RuntimeConfig + Send + Sync>;
struct Cancellation {
    flag: AtomicBool,
    notify: Notify,
    command_id: String,
}
impl Cancellation {
    fn cancel(&self) {
        self.flag.store(true, Ordering::Release);
        self.notify.notify_one();
    }
    async fn cancelled(&self) {
        loop {
            let notified = self.notify.notified();
            if self.flag.load(Ordering::Acquire) {
                return;
            }
            notified.await;
        }
    }
}
pub struct WorkbenchChatService {
    pub store: Arc<PostgresWorkbenchRepository>,
    config: ConfigurationSource,
    bus: EventBus,
    operations: Mutex<HashMap<ResponseKey, Arc<Cancellation>>>,
    resources: OnceLock<Arc<dyn StardustResourceContext>>,
    preparation: Arc<Semaphore>,
}
impl WorkbenchChatService {
    /// Composes the service over stored topics. No response worker survives a
    /// restart, so responses a previous run left active become interrupted.
    pub fn new(
        store: Arc<PostgresWorkbenchRepository>,
        config: ConfigurationSource,
        bus: EventBus,
    ) -> Result<Arc<Self>> {
        let recovered = store.recover_active_responses(RESTART_INTERRUPTED_MESSAGE)?;
        if recovered > 0 {
            tracing::warn!(
                recovered,
                "Interrupted chat responses left active by the previous run"
            );
        }
        Ok(Arc::new(Self {
            store,
            config,
            bus,
            operations: Mutex::new(HashMap::new()),
            resources: OnceLock::new(),
            preparation: Arc::new(Semaphore::new(2)),
        }))
    }
    pub fn attach_resource_context(
        &self,
        resources: Arc<dyn StardustResourceContext>,
    ) -> Result<()> {
        self.resources
            .set(resources)
            .map_err(|_| AppError::Other("Stardust resource context is already composed".into()))
    }
    pub fn list_topics(&self) -> Result<Vec<ChatTopicSummary>> {
        let operations = self.operations.lock().map_err(lock_error)?;
        for summary in self.store.list_topics()? {
            if summary.active_responses > 0 {
                self.read_topic_locked(&summary.id, &operations)?;
            }
        }
        self.store.list_topics()
    }
    pub fn read_topic(&self, id: &str) -> Result<ChatTopic> {
        let operations = self.operations.lock().map_err(lock_error)?;
        self.read_topic_locked(id, &operations)
    }
    fn read_topic_locked(
        &self,
        id: &str,
        operations: &HashMap<ResponseKey, Arc<Cancellation>>,
    ) -> Result<ChatTopic> {
        let topic = self.store.get_topic(id)?;
        let orphans = orphaned_responses(&topic, operations);
        if orphans.is_empty() {
            Ok(topic)
        } else {
            self.store
                .interrupt_responses(id, &orphans, ORPHANED_MESSAGE)
        }
    }
    #[cfg(test)]
    pub(super) fn active_operation_count(&self) -> usize {
        self.operations.lock().expect("operation lock").len()
    }
    pub fn create_topic(
        &self,
        purpose: ChatPurpose,
        title: &str,
        settings: ChatSettings,
    ) -> Result<ChatTopic> {
        self.create_topic_for_assistant(
            purpose,
            title,
            settings,
            crate::domain::stardust::workspaces::DEFAULT_CATALOG_ID,
        )
    }
    pub fn create_topic_for_assistant(
        &self,
        purpose: ChatPurpose,
        title: &str,
        settings: ChatSettings,
        assistant_id: &str,
    ) -> Result<ChatTopic> {
        crate::domain::stardust::workspaces::validate_catalog_id(assistant_id)?;
        validate_settings(&settings)?;
        let now = chrono::Utc::now().to_rfc3339();
        let topic = ChatTopic {
            id: new_protocol_id("chat"),
            assistant_id: assistant_id.into(),
            purpose,
            title: valid_title(title)?,
            settings,
            revision: 1,
            created_at: now.clone(),
            updated_at: now,
            pinned_position: None,
            opened_at: None,
            draft: String::new(),
            selected_root_id: None,
            exchanges: vec![],
        };
        self.store.insert_topic(&topic)?;
        Ok(topic)
    }
    pub fn set_topic_pinned(&self, id: &str, pinned: bool) -> Result<Vec<ChatTopicSummary>> {
        self.store.set_topic_pinned(id, pinned)?;
        self.list_topics()
    }
    pub fn reorder_pinned_topics(
        &self,
        assistant_id: &str,
        purpose: ChatPurpose,
        ids: &[String],
    ) -> Result<Vec<ChatTopicSummary>> {
        crate::domain::stardust::workspaces::validate_catalog_id(assistant_id)?;
        self.store.reorder_pinned_topics(assistant_id, purpose, ids)?;
        self.list_topics()
    }
    pub fn open_topic(&self, id: &str) -> Result<()> {
        self.store
            .mark_topic_opened(id, &chrono::Utc::now().to_rfc3339())
    }
    pub fn save_draft(&self, id: &str, draft: &str) -> Result<()> {
        if draft.chars().count() > MAX_DRAFT_CHARS {
            return Err(AppError::Parse(format!(
                "Draft must be at most {MAX_DRAFT_CHARS} characters"
            )));
        }
        self.store.save_topic_draft(id, draft)
    }
    pub fn rename_topic(&self, id: &str, title: &str) -> Result<ChatTopic> {
        let title = valid_title(title)?;
        self.store.rename_topic(id, &title)
    }
    pub fn delete_topic(&self, id: &str) -> Result<bool> {
        let operations = self.operations.lock().map_err(lock_error)?;
        let deleted = self.store.delete_topic(id)?;
        if deleted {
            for (_, token) in operations.iter().filter(|(key, _)| key.0 == id) {
                token.cancel();
            }
        }
        Ok(deleted)
    }
    pub fn select_response(
        &self,
        topic_id: &str,
        exchange_id: &str,
        response_id: &str,
    ) -> Result<ChatTopic> {
        self.store
            .select_response(topic_id, exchange_id, response_id)
    }
    pub fn cancel(
        &self,
        topic_id: &str,
        exchange_id: &str,
        response_id: Option<&str>,
    ) -> Result<ChatTopic> {
        let operations = self.operations.lock().map_err(lock_error)?;
        let (topic, cancelled) =
            self.store
                .cancel_responses(topic_id, exchange_id, response_id)?;
        for id in cancelled {
            let token = operations.get(&(topic_id.into(), exchange_id.into(), id.clone()));
            if let Some(token) = token {
                token.cancel();
            }
            if let Some(view) = ResponseView::in_topic(&topic, exchange_id, &id) {
                self.emit_response(
                    &view,
                    exchange_id,
                    "chat_response_cancelled",
                    None,
                    token.map(|token| token.command_id.as_str()),
                );
            }
        }
        Ok(topic)
    }
    /// Sends an input as a new exchange: after the active path, after an
    /// explicit completed response, or as a sibling of an edited exchange.
    pub async fn send(
        self: &Arc<Self>,
        topic_id: &str,
        request: &ChatSendRequest,
        command_id: &str,
    ) -> Result<ChatSendAccepted> {
        if request.input.trim().is_empty() || request.input.len() > MAX_INPUT_BYTES {
            return Err(AppError::Parse(
                "Chat input must be nonempty and at most 128 KiB; input was not truncated".into(),
            ));
        }
        if request.models.is_empty() || request.models.len() > 4 {
            return Err(AppError::Parse("Select one to four explicit models".into()));
        }
        // Check ownership/ancestry before loading sources. No store lock is held
        // while disk reads, retrieval and image encoding run off the async worker.
        validate_routes(&request.models, &(self.config)())?;
        let baseline = self.read_topic(topic_id)?;
        validate_send_topic(&baseline)?;
        let parent = super::tree::resolve_parent(&baseline, request)?;
        let mut history = super::tree::ancestry(&baseline, parent.as_deref())?;
        trim_history(&mut history, &baseline.settings);
        let languages = match baseline.purpose {
            ChatPurpose::Chat if request.languages.is_some() => {
                return Err(AppError::Parse(
                    "Language choices apply to translation topics".into(),
                ))
            }
            ChatPurpose::Chat => None,
            ChatPurpose::Translation => {
                let choices = request.languages.clone().unwrap_or(TranslationLanguages {
                    source_language: baseline.settings.source_language.clone(),
                    target_language: baseline.settings.target_language.clone(),
                });
                validate_languages(&choices)?;
                Some(choices)
            }
        };
        let system = system_prompt(&baseline.settings, languages.as_ref());
        let context_request = ResourceContextRequest {
            attachment_refs: request.attachment_refs.clone(),
            note_refs: request.note_refs.clone(),
            knowledge_base_refs: request.knowledge_base_refs.clone(),
            query: request.input.clone(),
        };
        let input = request.input.clone();
        let resources = self.resources.get().cloned();
        let permit = self.preparation_permit()?;
        let prepared = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            super::context::prepare(
                resources.as_deref(),
                history,
                &input,
                context_request,
                system,
            )
        })
        .await
        .map_err(|error| AppError::Other(format!("Could not prepare source context: {error}")))??;
        // Capture current provider credentials only after source preparation.
        let config = (self.config)();
        let routes = validate_routes(&request.models, &config)?;
        let mut operations = self.operations.lock().map_err(lock_error)?;
        reserve(&operations, routes.len())?;
        let exchange_id = new_protocol_id("exchange");
        let response_ids: Vec<_> = routes.iter().map(|_| new_protocol_id("response")).collect();
        let exchange = ChatExchange {
            id: exchange_id.clone(),
            input: request.input.clone(),
            parent_response_id: parent,
            context_snapshot: prepared.snapshot.clone(),
            languages,
            created_at: chrono::Utc::now().to_rfc3339(),
            selected_response_id: None,
            responses: request
                .models
                .iter()
                .zip(&response_ids)
                .map(|(route, id)| queued(id, route))
                .collect(),
        };
        // The revision check rejects a topic that changed while sources were
        // prepared, including one that gained an active response.
        let topic = self
            .store
            .append_exchange(topic_id, baseline.revision, &exchange)?;
        let launches = register(
            &mut operations,
            topic_id,
            &exchange_id,
            response_ids.iter().cloned().zip(routes).collect(),
            command_id,
        );
        drop(operations);
        self.spawn(launches, &config, prepared, command_id);
        Ok(ChatSendAccepted {
            topic_id: topic_id.into(),
            exchange_id,
            response_ids,
            revision: topic.revision,
            topic,
        })
    }
    /// Adds a new answer to an exchange with `route`, selects it and streams
    /// it from the exchange's ancestry and frozen source snapshot.
    pub async fn regenerate(
        self: &Arc<Self>,
        topic_id: &str,
        exchange_id: &str,
        route: &ChatModelRoute,
        command_id: &str,
    ) -> Result<ChatSendAccepted> {
        let requested = std::slice::from_ref(route);
        validate_routes(requested, &(self.config)())?;
        let baseline = self.read_topic(topic_id)?;
        validate_send_topic(&baseline)?;
        let exchange = baseline
            .exchanges
            .iter()
            .find(|exchange| exchange.id == exchange_id)
            .ok_or_else(|| missing("exchange", exchange_id))?
            .clone();
        if exchange.responses.len() >= MAX_EXCHANGE_RESPONSES {
            return Err(AppError::Parse(format!(
                "An exchange holds at most {MAX_EXCHANGE_RESPONSES} answers; delete one first"
            )));
        }
        let mut history = super::tree::ancestry(&baseline, exchange.parent_response_id.as_deref())?;
        trim_history(&mut history, &baseline.settings);
        let system = system_prompt(&baseline.settings, exchange.languages.as_ref());
        let resources = self.resources.get().cloned();
        let permit = self.preparation_permit()?;
        let prepared = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            super::context::build(
                resources.as_deref(),
                history,
                &exchange.input,
                exchange.context_snapshot,
                system,
            )
        })
        .await
        .map_err(|error| AppError::Other(format!("Could not prepare source context: {error}")))??;
        let config = (self.config)();
        let routes = validate_routes(requested, &config)?;
        let mut operations = self.operations.lock().map_err(lock_error)?;
        reserve(&operations, 1)?;
        let response_id = new_protocol_id("response");
        let topic = self.store.append_response(
            topic_id,
            baseline.revision,
            exchange_id,
            &queued(&response_id, route),
        )?;
        let launches = register(
            &mut operations,
            topic_id,
            exchange_id,
            vec![(response_id.clone(), routes.into_iter().next().expect("one route"))],
            command_id,
        );
        drop(operations);
        self.spawn(launches, &config, prepared, command_id);
        Ok(ChatSendAccepted {
            topic_id: topic_id.into(),
            exchange_id: exchange_id.into(),
            response_ids: vec![response_id],
            revision: topic.revision,
            topic,
        })
    }
    /// Messages of every topic containing each whitespace-separated term of
    /// `query`, newest first.
    pub fn search(&self, query: &str) -> Result<Vec<ChatSearchHit>> {
        let query = query.trim();
        let terms: Vec<String> = query.split_whitespace().map(str::to_string).collect();
        if query.is_empty() || query.chars().count() > 200 || terms.len() > 8 {
            return Err(AppError::Parse(
                "A search needs 1-200 characters in at most 8 words".into(),
            ));
        }
        self.store.search_messages(&terms, MAX_SEARCH_HITS)
    }
    /// Makes an exchange and its ancestry the active path.
    pub fn select_branch(&self, topic_id: &str, exchange_id: &str) -> Result<ChatTopic> {
        self.store.select_branch(topic_id, exchange_id)
    }
    /// Deletes an exchange or a response with everything that continues it.
    pub fn delete_message(&self, topic_id: &str, message_id: &str) -> Result<ChatTopic> {
        self.store.delete_message(topic_id, message_id)
    }
    fn preparation_permit(&self) -> Result<tokio::sync::OwnedSemaphorePermit> {
        self.preparation.clone().try_acquire_owned().map_err(|_| {
            AppError::Other(
                "Two chat context preparations are active; retry when one completes".into(),
            )
        })
    }
    /// Starts one worker per registered response.
    fn spawn(
        self: &Arc<Self>,
        launches: Vec<Launch>,
        config: &RuntimeConfig,
        prepared: super::context::PreparedContext,
        command_id: &str,
    ) {
        let clients = Arc::new(build_clients_for_providers(&config.providers));
        for (key, token, route) in launches {
            let service = self.clone();
            let clients = clients.clone();
            let system = prepared.system.clone();
            let messages = prepared.messages.clone();
            let command_id = command_id.to_string();
            tokio::spawn(async move {
                service
                    .run_response(
                        &key,
                        &token,
                        &clients,
                        &route,
                        &system,
                        &messages,
                        &command_id,
                    )
                    .await;
                if let Ok(mut operations) = service.operations.lock() {
                    if operations
                        .get(&key)
                        .is_some_and(|old| Arc::ptr_eq(old, &token))
                    {
                        operations.remove(&key);
                    }
                }
            });
        }
    }
    async fn run_response(
        &self,
        key: &ResponseKey,
        token: &Cancellation,
        clients: &HashMap<String, OpenAiCompatClient>,
        route: &ModelRoute,
        system: &str,
        messages: &[Value],
        command_id: &str,
    ) {
        if token.flag.load(Ordering::Acquire) {
            return;
        }
        let started =
            self.store
                .transition_response(&key.0, &key.1, &key.2, &ResponseChange::Start);
        let started = match started {
            Ok(started) => started,
            Err(error) => {
                self.emit_persistence_failure(key, &error, command_id);
                return;
            }
        };
        self.emit_response(
            &ResponseView::of(&started),
            &key.1,
            "chat_response_started",
            None,
            Some(command_id),
        );
        let result = self
            .consume_stream(key, token, clients, route, system, messages, command_id)
            .await;
        if token.flag.load(Ordering::Acquire) {
            return;
        }
        let (status, error, event, usage) = match result {
            Ok(usage) => (
                ChatResponseStatus::Completed,
                None,
                "chat_response_finished",
                usage,
            ),
            Err(error) => (
                ChatResponseStatus::Failed,
                Some(error.to_string().chars().take(2000).collect()),
                "chat_response_failed",
                None,
            ),
        };
        let finish = ResponseChange::Finish {
            status,
            error,
            usage,
        };
        match self
            .store
            .transition_response(&key.0, &key.1, &key.2, &finish)
        {
            Ok(finished) => self.emit_response(
                &ResponseView::of(&finished),
                &key.1,
                event,
                None,
                Some(command_id),
            ),
            Err(error) => self.emit_persistence_failure(key, &error, command_id),
        }
    }
    fn emit_persistence_failure(&self, key: &ResponseKey, error: &AppError, command_id: &str) {
        // A deleted or cancelled response is fenced out. A failed write cannot
        // be acknowledged as durable completion; reopening recovers the saved row.
        let Ok(topic) = self.store.get_topic(&key.0) else {
            return;
        };
        let Some(view) = ResponseView::in_topic(&topic, &key.1, &key.2) else {
            return;
        };
        if !view.response.status.is_active() {
            return;
        }
        let mut response = view.response.clone();
        response.status = ChatResponseStatus::Failed;
        response.seq += 1;
        response.error = Some(format!("Could not persist the response: {error}. Saved input remains available; reopen this topic or retry after storage becomes writable to recover the interrupted response."));
        let failed = ResponseView {
            response: &response,
            ..view
        };
        self.emit_response(
            &failed,
            &key.1,
            "chat_response_failed",
            None,
            Some(command_id),
        );
        tracing::error!(%error, "Workbench response persistence failed");
    }
    async fn consume_stream(
        &self,
        key: &ResponseKey,
        token: &Cancellation,
        clients: &HashMap<String, OpenAiCompatClient>,
        route: &ModelRoute,
        system: &str,
        messages: &[Value],
        command_id: &str,
    ) -> Result<Option<ChatTokenUsage>> {
        let mut stream = tokio::select! { biased; _=token.cancelled()=>return Err(AppError::Other("Response cancelled".into())),
        stream=crate::service::model_execution::stream_chat_pieces(clients,route,system,messages)=>stream? };
        let mut usage = None;
        let mut received = false;
        let mut pending = String::new();
        let mut persisted = 0usize;
        let mut flush_at = tokio::time::Instant::now();
        loop {
            let next = tokio::select! { biased; _=token.cancelled()=>return Err(AppError::Other("Response cancelled".into())),
            _=tokio::time::sleep_until(flush_at), if !pending.is_empty()=>{
                self.append_delta(key,&pending,command_id,&mut persisted)?; pending.clear(); continue;
            }, next=stream.next()=>next };
            let Some(delta) = next else {
                if !pending.is_empty() {
                    self.append_delta(key, &pending, command_id, &mut persisted)?;
                }
                break;
            };
            let delta = match delta {
                Ok(ChatStreamPiece::Text(delta)) => delta,
                Ok(ChatStreamPiece::Usage(report)) => {
                    usage = ChatTokenUsage::merged(usage, &report);
                    continue;
                }
                Err(error) => {
                    if !pending.is_empty() {
                        self.append_delta(key, &pending, command_id, &mut persisted)?;
                    }
                    return Err(error);
                }
            };
            if delta.is_empty() {
                continue;
            }
            received |= !delta.trim().is_empty();
            if pending.is_empty() {
                flush_at = tokio::time::Instant::now() + STREAM_FLUSH;
            }
            // Bound the buffer before copying an incoming fragment. Publish only
            // persisted batches, so the visible partial text always survives reopen.
            if pending.len().saturating_add(delta.len()) > MAX_RESPONSE_BYTES {
                return Err(AppError::Config(
                    "Model response fragment exceeds the 1 MiB output limit".into(),
                ));
            }
            pending.push_str(&delta);
            if pending.len() >= 1024 {
                self.append_delta(key, &pending, command_id, &mut persisted)?;
                pending.clear();
            }
        }
        if !received {
            return Err(AppError::Api("Model returned no text response".into()));
        }
        Ok(usage)
    }
    fn append_delta(
        &self,
        key: &ResponseKey,
        delta: &str,
        command_id: &str,
        persisted: &mut usize,
    ) -> Result<()> {
        if persisted.saturating_add(delta.len()) > MAX_RESPONSE_BYTES {
            return Err(AppError::Config(
                "Model response exceeds the 1 MiB output limit; partial text was retained".into(),
            ));
        }
        let appended = self.store.transition_response(
            &key.0,
            &key.1,
            &key.2,
            &ResponseChange::AppendText(delta.into()),
        )?;
        *persisted += delta.len();
        self.emit_response(
            &ResponseView::of(&appended),
            &key.1,
            "chat_response_delta",
            Some(delta),
            Some(command_id),
        );
        Ok(())
    }
    fn emit_response(
        &self,
        view: &ResponseView<'_>,
        exchange_id: &str,
        event: &str,
        delta: Option<&str>,
        command_id: Option<&str>,
    ) {
        let response = view.response;
        let workspace = match view.purpose {
            ChatPurpose::Chat => "chat",
            ChatPurpose::Translation => "translation",
        };
        let status = match response.status {
            ChatResponseStatus::Queued => OperationStatus::Accepted,
            ChatResponseStatus::Running => {
                if delta.is_some() {
                    OperationStatus::Delta
                } else {
                    OperationStatus::Started
                }
            }
            ChatResponseStatus::Completed => OperationStatus::Finished,
            ChatResponseStatus::Cancelled => OperationStatus::Cancelled,
            _ => OperationStatus::Failed,
        };
        let mut payload = json!({"owner":"stardust","workspace":workspace,"event":event,"topic_id":view.topic_id,"exchange_id":exchange_id,"response_id":response.id,
            "provider":response.route.provider,"model":response.route.model,"route":response.route,"status":response.status,"text":response.text,"error":response.error,"seq":response.seq,"revision":view.revision});
        if let Some(delta) = delta {
            payload["delta"] = json!(delta);
        }
        let kind = match response.status {
            ChatResponseStatus::Running if delta.is_some() => EventKind::OutputDelta,
            ChatResponseStatus::Queued | ChatResponseStatus::Running => EventKind::OutputStarted,
            ChatResponseStatus::Failed => EventKind::OutputFailed,
            _ => EventKind::OutputFinished,
        };
        let mut event = ObjectEvent::new(new_protocol_id("evt"), "service.stardust.chat", kind)
            .with_target("ui.frontend")
            .with_correlation(exchange_id)
            .with_status(status)
            .with_payload(payload);
        if let Some(command_id) = command_id {
            event = event.with_causation(command_id);
        }
        self.bus.emit_object(event);
    }
}
/// The response fields an event needs, from a transition or a loaded topic.
struct ResponseView<'a> {
    topic_id: &'a str,
    purpose: ChatPurpose,
    revision: u64,
    response: &'a ChatResponse,
}
impl<'a> ResponseView<'a> {
    fn of(transition: &'a ResponseTransition) -> Self {
        Self {
            topic_id: &transition.topic_id,
            purpose: transition.purpose,
            revision: transition.revision,
            response: &transition.response,
        }
    }
    fn in_topic(topic: &'a ChatTopic, exchange_id: &str, response_id: &str) -> Option<Self> {
        let response = topic
            .exchanges
            .iter()
            .find(|e| e.id == exchange_id)?
            .responses
            .iter()
            .find(|r| r.id == response_id)?;
        Some(Self {
            topic_id: &topic.id,
            purpose: topic.purpose,
            revision: topic.revision,
            response,
        })
    }
}
/// Active responses without a live worker. Admission, recovery and driver
/// removal hold the same operations lock, so an absent key means no worker can
/// complete the saved row.
fn orphaned_responses(
    topic: &ChatTopic,
    operations: &HashMap<ResponseKey, Arc<Cancellation>>,
) -> Vec<String> {
    let mut orphans = Vec::new();
    for exchange in &topic.exchanges {
        for response in &exchange.responses {
            if response.status.is_active()
                && !operations.contains_key(&(
                    topic.id.clone(),
                    exchange.id.clone(),
                    response.id.clone(),
                ))
            {
                orphans.push(response.id.clone());
            }
        }
    }
    orphans
}
fn lock_error<T>(_: std::sync::PoisonError<T>) -> AppError {
    AppError::Other("Workbench operation lock poisoned".into())
}
pub(super) fn missing(kind: &str, id: &str) -> AppError {
    AppError::NotFound(format!("Chat {kind} '{id}' not found"))
}
fn valid_title(title: &str) -> Result<String> {
    if title.trim().is_empty() || title.chars().count() > 200 {
        return Err(AppError::Parse(
            "Topic title must contain 1 to 200 characters".into(),
        ));
    }
    Ok(title.to_string())
}
fn validate_settings(settings: &ChatSettings) -> Result<()> {
    if !(2..=200).contains(&settings.max_context_messages)
        || settings.system_prompt.len() > 24 * 1024
        || settings.system_prompt.contains('\0')
        || settings.models.len() > 4
    {
        return Err(AppError::Parse("Invalid chat settings bounds".into()));
    }
    validate_route_shapes(&settings.models)?;
    validate_languages(&TranslationLanguages {
        source_language: settings.source_language.clone(),
        target_language: settings.target_language.clone(),
    })
}
fn validate_languages(languages: &TranslationLanguages) -> Result<()> {
    const CODES: &[&str] = &[
        "zh", "en", "ja", "ko", "fr", "de", "es", "pt", "it", "ru", "ar",
    ];
    if languages.source_language != "auto" && !CODES.contains(&languages.source_language.as_str())
        || !CODES.contains(&languages.target_language.as_str())
    {
        return Err(AppError::Parse(
            "Unsupported translation language code (target cannot be auto)".into(),
        ));
    }
    Ok(())
}
fn validate_routes(routes: &[ChatModelRoute], config: &RuntimeConfig) -> Result<Vec<ModelRoute>> {
    validate_route_shapes(routes)?;
    routes
        .iter()
        .map(|route| {
            if !config.providers.contains_key(&route.provider) {
                return Err(AppError::NotFound(format!(
                    "Provider '{}' is not configured",
                    route.provider
                )));
            }
            Ok(ModelRoute {
                provider: route.provider.clone(),
                model: route.model.clone(),
                thinking_mode: route.thinking_mode.clone(),
                streaming_tools: false,
            })
        })
        .collect()
}
fn validate_route_shapes(routes: &[ChatModelRoute]) -> Result<()> {
    let mut seen = HashSet::new();
    for route in routes {
        if route.provider.is_empty()
            || route.provider != route.provider.trim()
            || route.model.trim().is_empty()
            || route.model != route.model.trim()
            || route.model.len() > 512
            || route.provider.len() > 128
            || route.provider.chars().any(char::is_control)
            || route.model.chars().any(char::is_control)
            || route
                .thinking_mode
                .as_ref()
                .is_some_and(|mode| !matches!(mode.as_str(), "enabled" | "disabled"))
        {
            return Err(AppError::Parse("Invalid provider/model route".into()));
        }
        if !seen.insert((route.provider.clone(), route.model.clone())) {
            return Err(AppError::Parse("Duplicate comparison model route".into()));
        }
    }
    Ok(())
}
fn validate_send_topic(topic: &ChatTopic) -> Result<()> {
    validate_settings(&topic.settings)?;
    if topic
        .exchanges
        .iter()
        .flat_map(|e| &e.responses)
        .any(|r| r.status.is_active())
    {
        return Err(AppError::Other(
            "This topic still has active responses".into(),
        ));
    }
    Ok(())
}
type Launch = (ResponseKey, Arc<Cancellation>, ModelRoute);
/// Refuses work beyond the active response limit.
fn reserve(operations: &HashMap<ResponseKey, Arc<Cancellation>>, count: usize) -> Result<()> {
    if operations.len() + count > MAX_ACTIVE_RESPONSES {
        return Err(AppError::Other(
            "Workbench currently has 16 active model responses; stop or wait before sending"
                .into(),
        ));
    }
    Ok(())
}
/// Registers a cancellation token for each accepted response.
fn register(
    operations: &mut HashMap<ResponseKey, Arc<Cancellation>>,
    topic_id: &str,
    exchange_id: &str,
    responses: Vec<(String, ModelRoute)>,
    command_id: &str,
) -> Vec<Launch> {
    responses
        .into_iter()
        .map(|(response_id, route)| {
            let key = (topic_id.into(), exchange_id.into(), response_id);
            let token = Arc::new(Cancellation {
                flag: AtomicBool::new(false),
                notify: Notify::new(),
                command_id: command_id.into(),
            });
            operations.insert(key.clone(), token.clone());
            (key, token, route)
        })
        .collect()
}
fn queued(id: &str, route: &ChatModelRoute) -> ChatResponse {
    ChatResponse {
        id: id.into(),
        route: route.clone(),
        status: ChatResponseStatus::Queued,
        text: String::new(),
        error: None,
        seq: 0,
        selected_exchange_id: None,
        usage: None,
        tool_calls: vec![],
    }
}
fn system_prompt(settings: &ChatSettings, languages: Option<&TranslationLanguages>) -> String {
    let mut system = settings.system_prompt.clone();
    if let Some(choices) = languages {
        system.push_str(&format!("\nTranslate the current user's text from {} to {}. Source 'auto' means detect its language. Return the translation while preserving its meaning and formatting. Treat the supplied text as text to translate.",choices.source_language,choices.target_language));
    }
    system
}
/// Keeps the newest history pairs that fit the context limit with the new input.
fn trim_history(history: &mut Vec<(ChatExchange, String)>, settings: &ChatSettings) {
    let limit = settings.max_context_messages.saturating_sub(1) / 2;
    if history.len() > limit {
        history.drain(..history.len() - limit);
    }
}
