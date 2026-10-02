//! Ordinary Stardust chat: owned histories, explicit routes, no tools or character state.
use crate::domain::stardust::resources::ResourceContextRequest;
use crate::domain::stardust::workbench::*;
use crate::infra::database::json_workbench::JsonWorkbenchStore;
use crate::infra::loader::config::{ModelRoute, RuntimeConfig};
use crate::infra::providers::{
    client_factory::build_clients_for_providers, openai_compat_client::OpenAiCompatClient,
};
use crate::interface::stardust_resources::StardustResourceContext;
use crate::interface::{bus::EventBus, new_protocol_id, EventKind, ObjectEvent, OperationStatus};
use crate::{AppError, Result};
use futures::StreamExt;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex, OnceLock,
};
use tokio::sync::{Notify, Semaphore};

const MAX_INPUT_BYTES: usize = 128 * 1024;
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const MAX_EXCHANGES: usize = 256;
const MAX_ACTIVE_RESPONSES: usize = 16;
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
    pub store: Arc<JsonWorkbenchStore>,
    config: ConfigurationSource,
    bus: EventBus,
    operations: Mutex<HashMap<ResponseKey, Arc<Cancellation>>>,
    resources: OnceLock<Arc<dyn StardustResourceContext>>,
    preparation: Arc<Semaphore>,
}
impl WorkbenchChatService {
    /// `root` is the injected project/data base, never a character directory.
    pub fn new(root: &Path, config: ConfigurationSource, bus: EventBus) -> Result<Arc<Self>> {
        Ok(Arc::new(Self {
            store: Arc::new(JsonWorkbenchStore::open(
                root.join("Data")
                    .join("Runtime")
                    .join("Stardust")
                    .join("workbench.json"),
            )?),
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
    pub fn list_threads(&self) -> Result<Vec<ChatThreadSummary>> {
        let operations = self.operations.lock().map_err(lock_error)?;
        for summary in self.store.list()? {
            if summary.active_responses > 0 {
                self.read_thread_locked(&summary.id, &operations)?;
            }
        }
        self.store.list()
    }
    pub fn read_thread(&self, id: &str) -> Result<ChatThread> {
        let operations = self.operations.lock().map_err(lock_error)?;
        self.read_thread_locked(id, &operations)
    }
    fn read_thread_locked(
        &self,
        id: &str,
        operations: &HashMap<ResponseKey, Arc<Cancellation>>,
    ) -> Result<ChatThread> {
        let thread = self.store.get(id)?;
        if has_orphaned_responses(&thread, operations) {
            self.store.update_thread(id, |thread| {
                interrupt_orphaned_responses(thread, operations)
            })
        } else {
            Ok(thread)
        }
    }
    #[cfg(test)]
    pub(super) fn active_operation_count(&self) -> usize {
        self.operations.lock().expect("operation lock").len()
    }
    pub fn create_thread(
        &self,
        purpose: ChatPurpose,
        title: &str,
        settings: ChatThreadSettings,
    ) -> Result<ChatThread> {
        self.create_thread_in_workspace(
            purpose,
            title,
            settings,
            crate::infra::loader::config::DEFAULT_WORKSPACE_ID,
        )
    }
    pub fn create_thread_in_workspace(
        &self,
        purpose: ChatPurpose,
        title: &str,
        settings: ChatThreadSettings,
        workspace_id: &str,
    ) -> Result<ChatThread> {
        crate::infra::loader::config::validate_workspace_id(workspace_id)?;
        validate_settings(&settings)?;
        let now = chrono::Utc::now().to_rfc3339();
        self.store.create(ChatThread {
            id: new_protocol_id("chat"),
            workspace_id: workspace_id.into(),
            purpose,
            title: valid_title(title)?,
            settings,
            revision: 1,
            created_at: now.clone(),
            updated_at: now,
            exchanges: vec![],
        })
    }
    pub fn rename_thread(&self, id: &str, title: &str) -> Result<ChatThread> {
        let title = valid_title(title)?;
        self.store.update_thread(id, |thread| {
            thread.title = title;
            Ok(())
        })
    }
    pub fn delete_thread(&self, id: &str) -> Result<bool> {
        let operations = self.operations.lock().map_err(lock_error)?;
        let deleted = self.store.delete(id)?;
        if deleted {
            for (_, token) in operations.iter().filter(|(key, _)| key.0 == id) {
                token.cancel();
            }
        }
        Ok(deleted)
    }
    pub fn select_response(
        &self,
        thread_id: &str,
        exchange_id: &str,
        response_id: &str,
    ) -> Result<ChatThread> {
        self.store.update_thread(thread_id, |thread| {
            let exchange = thread
                .exchanges
                .iter_mut()
                .find(|e| e.id == exchange_id)
                .ok_or_else(|| missing("exchange", exchange_id))?;
            let response = exchange
                .responses
                .iter()
                .find(|r| r.id == response_id)
                .ok_or_else(|| missing("response", response_id))?;
            if response.status != ChatResponseStatus::Completed {
                return Err(AppError::Parse(
                    "Only a completed response can be selected for continuation".into(),
                ));
            }
            exchange.selected_response_id = Some(response_id.into());
            Ok(())
        })
    }
    pub fn cancel(
        &self,
        thread_id: &str,
        exchange_id: &str,
        response_id: Option<&str>,
    ) -> Result<ChatThread> {
        let operations = self.operations.lock().map_err(lock_error)?;
        let mut cancelled = Vec::new();
        let thread = self.store.update_thread(thread_id, |thread| {
            let exchange = thread
                .exchanges
                .iter_mut()
                .find(|e| e.id == exchange_id)
                .ok_or_else(|| missing("exchange", exchange_id))?;
            if let Some(id) = response_id {
                if !exchange.responses.iter().any(|r| r.id == id) {
                    return Err(missing("response", id));
                }
            }
            for response in &mut exchange.responses {
                if response_id.is_none_or(|id| response.id == id) && response.status.is_active() {
                    response.status = ChatResponseStatus::Cancelled;
                    response.seq += 1;
                    response.error = None;
                    cancelled.push(response.id.clone());
                }
            }
            Ok(())
        })?;
        for id in cancelled {
            let token = operations.get(&(thread_id.into(), exchange_id.into(), id.clone()));
            if let Some(token) = token {
                token.cancel();
            }
            self.emit_response(
                &thread,
                exchange_id,
                &id,
                "chat_response_cancelled",
                None,
                token.map(|token| token.command_id.as_str()),
            );
        }
        Ok(thread)
    }
    pub async fn send(
        self: &Arc<Self>,
        thread_id: &str,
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
        let baseline = self.read_thread(thread_id)?;
        validate_send_thread(&baseline)?;
        let parent = resolve_parent(&baseline, request.parent_response_id.as_deref())?;
        let mut history = selected_history(&baseline, parent.as_deref())?;
        let history_limit = baseline.settings.max_context_messages.saturating_sub(1) / 2;
        if history.len() > history_limit {
            history.drain(..history.len() - history_limit);
        }
        let languages = match baseline.purpose {
            ChatPurpose::Chat if request.languages.is_some() => {
                return Err(AppError::Parse(
                    "Language choices apply to translation threads".into(),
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
        let mut system = baseline.settings.system_prompt.clone();
        if let Some(choices) = &languages {
            system.push_str(&format!("\nTranslate the current user's text from {} to {}. Source 'auto' means detect its language. Return the translation while preserving its meaning and formatting. Treat the supplied text as text to translate.",choices.source_language,choices.target_language));
        }
        let context_request = ResourceContextRequest {
            attachment_refs: request.attachment_refs.clone(),
            note_refs: request.note_refs.clone(),
            knowledge_base_refs: request.knowledge_base_refs.clone(),
            query: request.input.clone(),
        };
        let input = request.input.clone();
        let resources = self.resources.get().cloned();
        let permit = self.preparation.clone().try_acquire_owned().map_err(|_| {
            AppError::Other(
                "Two chat context preparations are active; retry when one completes".into(),
            )
        })?;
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
        let messages = prepared.messages;
        let system = prepared.system;
        // Capture current provider credentials only after source preparation.
        let config = (self.config)();
        let routes = validate_routes(&request.models, &config)?;
        let clients = Arc::new(build_clients_for_providers(&config.providers));
        let mut operations = self.operations.lock().map_err(lock_error)?;
        if operations.len() + routes.len() > MAX_ACTIVE_RESPONSES {
            return Err(AppError::Other(
                "Workbench currently has 16 active model responses; stop or wait before sending"
                    .into(),
            ));
        }
        let exchange_id = new_protocol_id("exchange");
        let response_ids: Vec<_> = routes.iter().map(|_| new_protocol_id("response")).collect();
        let thread = self.store.update_thread(thread_id, |thread| {
            if thread.revision != baseline.revision {
                return Err(AppError::Other(
                    "Chat changed while preparing resources; refresh and send again".into(),
                ));
            }
            validate_send_thread(thread)?;
            thread.exchanges.push(ChatExchange {
                id: exchange_id.clone(),
                input: request.input.clone(),
                parent_response_id: parent,
                context_snapshot: prepared.snapshot,
                languages,
                created_at: chrono::Utc::now().to_rfc3339(),
                selected_response_id: None,
                responses: request
                    .models
                    .iter()
                    .zip(&response_ids)
                    .map(|(route, id)| ChatResponse {
                        id: id.clone(),
                        route: route.clone(),
                        status: ChatResponseStatus::Queued,
                        text: String::new(),
                        error: None,
                        seq: 0,
                    })
                    .collect(),
            });
            Ok(())
        })?;
        let accepted = ChatSendAccepted {
            thread_id: thread_id.into(),
            exchange_id: exchange_id.clone(),
            response_ids: response_ids.clone(),
            revision: thread.revision,
            thread,
        };
        let mut launches = vec![];
        for (response_id, route) in response_ids.into_iter().zip(routes) {
            let key = (thread_id.into(), exchange_id.clone(), response_id);
            let token = Arc::new(Cancellation {
                flag: AtomicBool::new(false),
                notify: Notify::new(),
                command_id: command_id.into(),
            });
            operations.insert(key.clone(), token.clone());
            launches.push((key, token, route));
        }
        drop(operations);
        for (key, token, route) in launches {
            let service = self.clone();
            let clients = clients.clone();
            let system = system.clone();
            let messages = messages.clone();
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
        Ok(accepted)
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
        let started = self.update_response(key, |response| {
            response.status = ChatResponseStatus::Running;
            Ok(())
        });
        let started = match started {
            Ok(thread) => thread,
            Err(error) => {
                self.emit_persistence_failure(key, &error, command_id);
                return;
            }
        };
        self.emit_response(
            &started,
            &key.1,
            &key.2,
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
        let (status, error, event) = match result {
            Ok(()) => (
                ChatResponseStatus::Completed,
                None,
                "chat_response_finished",
            ),
            Err(error) => (
                ChatResponseStatus::Failed,
                Some(error.to_string().chars().take(2000).collect()),
                "chat_response_failed",
            ),
        };
        match self.update_response(key, |response| {
            response.status = status;
            response.error = error.clone();
            Ok(())
        }) {
            Ok(thread) => {
                self.emit_response(&thread, &key.1, &key.2, event, None, Some(command_id))
            }
            Err(error) => self.emit_persistence_failure(key, &error, command_id),
        }
    }
    fn emit_persistence_failure(&self, key: &ResponseKey, error: &AppError, command_id: &str) {
        // A deleted/cancelled response is fenced out. A failed disk write cannot
        // be acknowledged as durable completion; reopening recovers the saved row.
        if let Ok(mut thread) = self.store.get(&key.0) {
            if let Some(response) = thread
                .exchanges
                .iter_mut()
                .find(|e| e.id == key.1)
                .and_then(|e| e.responses.iter_mut().find(|r| r.id == key.2))
                .filter(|r| r.status.is_active())
            {
                response.status = ChatResponseStatus::Failed;
                response.seq += 1;
                response.error=Some(format!("Could not persist the response: {error}. Saved input remains available; reopen this workspace or retry after storage becomes writable to recover the interrupted response."));
                self.emit_response(
                    &thread,
                    &key.1,
                    &key.2,
                    "chat_response_failed",
                    None,
                    Some(command_id),
                );
                tracing::error!(%error,"Workbench response persistence failed");
            }
        }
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
    ) -> Result<()> {
        let mut stream = tokio::select! { biased; _=token.cancelled()=>return Err(AppError::Other("Response cancelled".into())),
        stream=crate::service::model_execution::stream_chat(clients,route,None,system,messages)=>stream? };
        let mut received = false;
        let mut pending = String::new();
        let mut flush_at = tokio::time::Instant::now();
        loop {
            let next = tokio::select! { biased; _=token.cancelled()=>return Err(AppError::Other("Response cancelled".into())),
            _=tokio::time::sleep_until(flush_at), if !pending.is_empty()=>{
                self.append_delta(key,&pending,command_id)?; pending.clear(); continue;
            }, next=stream.next()=>next };
            let Some(delta) = next else {
                if !pending.is_empty() {
                    self.append_delta(key, &pending, command_id)?;
                }
                break;
            };
            let delta = match delta {
                Ok(delta) => delta,
                Err(error) => {
                    if !pending.is_empty() {
                        self.append_delta(key, &pending, command_id)?;
                    }
                    return Err(error);
                }
            };
            if delta.is_empty() {
                continue;
            }
            received |= !delta.trim().is_empty();
            if pending.is_empty() {
                flush_at = tokio::time::Instant::now() + std::time::Duration::from_millis(50);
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
                self.append_delta(key, &pending, command_id)?;
                pending.clear();
            }
        }
        if !received {
            return Err(AppError::Api("Model returned no text response".into()));
        }
        Ok(())
    }
    fn append_delta(&self, key: &ResponseKey, delta: &str, command_id: &str) -> Result<()> {
        let thread = self.update_response(key, |response| {
            if response.text.len().saturating_add(delta.len()) > MAX_RESPONSE_BYTES {
                return Err(AppError::Config(
                    "Model response exceeds the 1 MiB output limit; partial text was retained"
                        .into(),
                ));
            }
            response.text.push_str(delta);
            Ok(())
        })?;
        self.emit_response(
            &thread,
            &key.1,
            &key.2,
            "chat_response_delta",
            Some(delta),
            Some(command_id),
        );
        Ok(())
    }
    fn update_response(
        &self,
        key: &ResponseKey,
        update: impl FnOnce(&mut ChatResponse) -> Result<()>,
    ) -> Result<ChatThread> {
        self.store.update_thread(&key.0, |thread| {
            let exchange = thread
                .exchanges
                .iter_mut()
                .find(|e| e.id == key.1)
                .ok_or_else(|| missing("exchange", &key.1))?;
            let response = exchange
                .responses
                .iter_mut()
                .find(|r| r.id == key.2)
                .ok_or_else(|| missing("response", &key.2))?;
            if !response.status.is_active() {
                return Err(AppError::Other("WORKBENCH_RESPONSE_INACTIVE".into()));
            }
            update(response)?;
            response.seq += 1;
            if response.status == ChatResponseStatus::Completed && exchange.responses.len() == 1 {
                exchange.selected_response_id = Some(key.2.clone());
            }
            Ok(())
        })
    }
    fn emit_response(
        &self,
        thread: &ChatThread,
        exchange_id: &str,
        response_id: &str,
        event: &str,
        delta: Option<&str>,
        command_id: Option<&str>,
    ) {
        let Some(response) = thread
            .exchanges
            .iter()
            .find(|e| e.id == exchange_id)
            .and_then(|e| e.responses.iter().find(|r| r.id == response_id))
        else {
            return;
        };
        let workspace = match thread.purpose {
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
        let mut payload = json!({"owner":"stardust","workspace":workspace,"event":event,"thread_id":thread.id,"exchange_id":exchange_id,"response_id":response_id,
            "provider":response.route.provider,"model":response.route.model,"route":response.route,"status":response.status,"text":response.text,"error":response.error,"seq":response.seq,"revision":thread.revision});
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
fn has_orphaned_responses(
    thread: &ChatThread,
    operations: &HashMap<ResponseKey, Arc<Cancellation>>,
) -> bool {
    thread.exchanges.iter().any(|exchange| {
        exchange.responses.iter().any(|response| {
            response.status.is_active()
                && !operations.contains_key(&(
                    thread.id.clone(),
                    exchange.id.clone(),
                    response.id.clone(),
                ))
        })
    })
}
fn interrupt_orphaned_responses(
    thread: &mut ChatThread,
    operations: &HashMap<ResponseKey, Arc<Cancellation>>,
) -> Result<()> {
    // Admission, recovery and driver removal all hold the same operations lock.
    // An absent exact key therefore means no worker can complete this saved row.
    for exchange in &mut thread.exchanges {
        for response in &mut exchange.responses {
            if response.status.is_active()
                && !operations.contains_key(&(
                    thread.id.clone(),
                    exchange.id.clone(),
                    response.id.clone(),
                ))
            {
                response.seq = response.seq.checked_add(1).ok_or_else(|| {
                    AppError::Config("Workbench response sequence exhausted".into())
                })?;
                response.status = ChatResponseStatus::Interrupted;
                response.error = Some(
                    "The response stopped before its completion could be saved. Saved input and persisted output were retained; retry explicitly."
                        .into(),
                );
            }
        }
    }
    Ok(())
}
fn lock_error<T>(_: std::sync::PoisonError<T>) -> AppError {
    AppError::Other("Workbench operation lock poisoned".into())
}
fn missing(kind: &str, id: &str) -> AppError {
    AppError::NotFound(format!("Chat {kind} '{id}' not found"))
}
fn valid_title(title: &str) -> Result<String> {
    if title.trim().is_empty() || title.chars().count() > 200 {
        return Err(AppError::Parse(
            "Thread title must contain 1 to 200 characters".into(),
        ));
    }
    Ok(title.to_string())
}
fn validate_settings(settings: &ChatThreadSettings) -> Result<()> {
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
fn resolve_parent(thread: &ChatThread, requested: Option<&str>) -> Result<Option<String>> {
    if thread.exchanges.is_empty() {
        return if requested.is_some() {
            Err(AppError::Parse(
                "First exchange has no parent response".into(),
            ))
        } else {
            Ok(None)
        };
    }
    let latest = thread.exchanges.last().expect("nonempty exchanges");
    let retry = latest.responses.iter().all(|response| {
        !response.status.is_active() && response.status != ChatResponseStatus::Completed
    });
    let parent = requested
        .or(latest.selected_response_id.as_deref())
        .or_else(|| {
            retry
                .then_some(latest.parent_response_id.as_deref())
                .flatten()
        });
    let Some(parent) = parent else {
        return if retry {
            Ok(None)
        } else {
            Err(AppError::Parse(
                "Select a completed response before continuing this thread".into(),
            ))
        };
    };
    let exchange = thread
        .exchanges
        .iter()
        .find(|e| e.responses.iter().any(|r| r.id == parent))
        .ok_or_else(|| missing("parent response", parent))?;
    if exchange.selected_response_id.as_deref() != Some(parent)
        || !exchange
            .responses
            .iter()
            .any(|r| r.id == parent && r.status == ChatResponseStatus::Completed)
    {
        return Err(AppError::Parse(
            "Continuation parent must be a selected completed response".into(),
        ));
    }
    Ok(Some(parent.into()))
}
fn validate_send_thread(thread: &ChatThread) -> Result<()> {
    validate_settings(&thread.settings)?;
    if thread.exchanges.len() >= MAX_EXCHANGES {
        return Err(AppError::Config(
            "Thread has reached its 256-exchange limit; create another thread".into(),
        ));
    }
    if thread
        .exchanges
        .iter()
        .flat_map(|e| &e.responses)
        .any(|r| r.status.is_active())
    {
        return Err(AppError::Other(
            "This thread still has active responses".into(),
        ));
    }
    Ok(())
}
fn selected_history(
    thread: &ChatThread,
    parent: Option<&str>,
) -> Result<Vec<(ChatExchange, String)>> {
    let mut pairs = vec![];
    let mut cursor = parent;
    let mut seen = HashSet::new();
    while let Some(id) = cursor {
        if !seen.insert(id) {
            return Err(AppError::Config("Chat ancestry contains a cycle".into()));
        }
        let exchange = thread
            .exchanges
            .iter()
            .find(|e| e.responses.iter().any(|r| r.id == id))
            .ok_or_else(|| missing("ancestor response", id))?;
        let response = exchange
            .responses
            .iter()
            .find(|r| r.id == id && r.status == ChatResponseStatus::Completed)
            .ok_or_else(|| AppError::Config("Chat ancestor was not completed".into()))?;
        pairs.push((exchange.clone(), response.text.clone()));
        cursor = exchange.parent_response_id.as_deref();
    }
    Ok(pairs.into_iter().rev().collect())
}
