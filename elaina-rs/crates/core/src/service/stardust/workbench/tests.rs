//! Real local HTTP/SSE boundaries for workbench ownership and lifecycle tests.
use super::WorkbenchChatService;
use crate::domain::stardust::workbench::*;
use crate::infra::database::postgres_workbench::PostgresWorkbenchRepository;
use crate::domain::stardust::workspaces::AssistantCatalog;
use crate::infra::loader::config::{ProviderConfig, RuntimeConfig};
use crate::interface::bus::EventBus;
use crate::interface::event_types::AppEvent;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, mpsc, Notify};
use tokio::task::{JoinHandle, JoinSet};

#[derive(Clone)]
pub(super) enum Reply {
    Complete(String),
    /// A complete answer whose last chunk carries a usage report.
    CompleteWithUsage(String, Value),
    Held {
        prefix: String,
        suffix: String,
        release: Arc<Notify>,
    },
    Truncated(String),
    HttpFailure,
}

pub(super) struct CapturedRequest {
    pub(super) headers: String,
    pub(super) body: Value,
}

pub(super) struct HttpFixture {
    pub(super) provider: ProviderConfig,
    requests: mpsc::UnboundedReceiver<CapturedRequest>,
    pub(super) count: Arc<AtomicUsize>,
    task: JoinHandle<()>,
}

impl Drop for HttpFixture {
    fn drop(&mut self) {
        // Dropping the server's JoinSet aborts held socket children too.
        self.task.abort();
    }
}

impl HttpFixture {
    pub(super) async fn new(key: &str, replies: &[(&str, Reply)]) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let provider = ProviderConfig {
            base_url: format!("http://{}/v1", listener.local_addr().unwrap()),
            api_key: key.into(),
            timeout_seconds: 10,
            max_tokens: 1024,
            temperature: 0.0,
            api_type: Default::default(),
            model_parameters: Default::default(),
        };
        let replies: HashMap<String, Reply> = replies
            .iter()
            .map(|(model, reply)| ((*model).to_owned(), reply.clone()))
            .collect();
        let replies = Arc::new(replies);
        let count = Arc::new(AtomicUsize::new(0));
        let server_count = count.clone();
        let (requests_tx, requests) = mpsc::unbounded_channel();
        let task = tokio::spawn(async move {
            let mut children = JoinSet::new();
            loop {
                tokio::select! {
                    socket = listener.accept() => {
                        let Ok((socket, _)) = socket else { break };
                        let replies = replies.clone();
                        let requests_tx = requests_tx.clone();
                        let server_count = server_count.clone();
                        children.spawn(async move {
                            let _ = tokio::time::timeout(Duration::from_secs(15), async move {
                                serve(socket, replies, requests_tx, server_count).await;
                            }).await;
                        });
                    }
                    _ = children.join_next(), if !children.is_empty() => {}
                }
            }
        });
        Self {
            provider,
            requests,
            count,
            task,
        }
    }

    pub(super) async fn next_request(&mut self) -> CapturedRequest {
        tokio::time::timeout(Duration::from_secs(5), self.requests.recv())
            .await
            .expect("workbench request was not sent")
            .expect("fixture server ended")
    }
}

async fn capture(socket: &mut TcpStream) -> CapturedRequest {
    let mut bytes = Vec::new();
    loop {
        assert!(bytes.len() <= 1024 * 1024, "fixture request exceeded bound");
        let mut buffer = [0; 4096];
        let read = socket.read(&mut buffer).await.unwrap();
        assert_ne!(read, 0, "request ended before its body");
        bytes.extend_from_slice(&buffer[..read]);
        let Some(split) = bytes.windows(4).position(|bytes| bytes == b"\r\n\r\n") else {
            continue;
        };
        let headers = String::from_utf8(bytes[..split].to_vec()).unwrap();
        let length: usize = headers
            .lines()
            .find_map(|line| {
                line.to_ascii_lowercase()
                    .strip_prefix("content-length: ")
                    .map(str::to_owned)
            })
            .expect("fixture requires a sized JSON request")
            .trim()
            .parse()
            .unwrap();
        if bytes.len() < split + 4 + length {
            continue;
        }
        return CapturedRequest {
            headers,
            body: serde_json::from_slice(&bytes[split + 4..split + 4 + length]).unwrap(),
        };
    }
}

fn delta(text: &str) -> String {
    format!(
        "data: {}\n\n",
        json!({"choices":[{"delta":{"content":text}}]})
    )
}

async fn serve(
    mut socket: TcpStream,
    replies: Arc<HashMap<String, Reply>>,
    capture_tx: mpsc::UnboundedSender<CapturedRequest>,
    count: Arc<AtomicUsize>,
) {
    let request = capture(&mut socket).await;
    count.fetch_add(1, Ordering::SeqCst);
    let reply = request.body["model"]
        .as_str()
        .and_then(|model| replies.get(model))
        .cloned()
        .unwrap_or(Reply::HttpFailure);
    let _ = capture_tx.send(request);
    let (prefix, suffix, release, truncated, status) = match reply {
        Reply::Complete(text) => (delta(&text), "data: [DONE]\n\n".into(), None, false, 200),
        Reply::CompleteWithUsage(text, usage) => (
            delta(&text),
            format!("data: {}\n\ndata: [DONE]\n\n", json!({"choices":[],"usage":usage})),
            None,
            false,
            200,
        ),
        Reply::Held {
            prefix,
            suffix,
            release,
        } => (
            delta(&prefix),
            format!("{}data: [DONE]\n\n", delta(&suffix)),
            Some(release),
            false,
            200,
        ),
        Reply::Truncated(text) => (delta(&text), String::new(), None, true, 200),
        Reply::HttpFailure => (
            r#"{"error":{"message":"fixture provider rejected request"}}"#.into(),
            String::new(),
            None,
            false,
            400,
        ),
    };
    let length = prefix.len() + suffix.len() + if truncated { 8192 } else { 0 };
    let headers = format!("HTTP/1.1 {status} Fixture\r\nContent-Type: text/event-stream\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n");
    if socket.write_all(headers.as_bytes()).await.is_err()
        || socket.write_all(prefix.as_bytes()).await.is_err()
    {
        return;
    }
    let _ = socket.flush().await;
    if let Some(release) = release {
        release.notified().await;
    }
    let _ = socket.write_all(suffix.as_bytes()).await;
    let _ = socket.shutdown().await;
}

pub(super) struct StoreRoot(pub(super) std::path::PathBuf);

impl StoreRoot {
    fn new() -> Self {
        Self(std::env::temp_dir().join(crate::interface::new_protocol_id("workbench-loopback")))
    }
}

impl Drop for StoreRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn isolated_config(provider: &ProviderConfig) -> RuntimeConfig {
    let mut config = RuntimeConfig::default();
    config.providers.clear();
    config.providers.insert("selected".into(), provider.clone());
    config.reason_primary.provider = "LUMOS_ROUTE_MUST_NOT_BE_USED".into();
    config.reason_primary.model = "LUMOS_MODEL_MUST_NOT_BE_USED".into();
    config.traveler.persona = "LUMOS_MEMORY_PERSONA_MUST_NOT_LEAK".into();
    config.stardust.persona = "CHAPTER_PERSONA_MUST_NOT_LEAK".into();
    config.stardust.prompt_presets.enabled = true;
    config.stardust.prompt_presets.selected_preset_id = "chapter-only".into();
    config.stardust.prompt_presets.presets.push(
        crate::infra::loader::config::StardustPromptPreset {
            id: "chapter-only".into(),
            name: "chapter-only".into(),
            main_prompt: "CHAPTER_MAIN_MUST_NOT_LEAK".into(),
            post_history_instructions: "CHAPTER_POST_MUST_NOT_LEAK".into(),
        },
    );
    config
}

pub(super) fn assert_owned_plain_request(request: &CapturedRequest, model: &str, key: &str) {
    assert_eq!(request.body["model"], model);
    assert_eq!(request.body["stream"], true);
    assert!(request
        .headers
        .to_ascii_lowercase()
        .contains(&format!("authorization: bearer {key}")));
    assert!(
        request.body.get("tools").is_none(),
        "ordinary chat exposed tools"
    );
    assert!(request.body.get("tool_choice").is_none());
    let serialized = request.body.to_string();
    for forbidden in [
        "CHAPTER_PERSONA_MUST_NOT_LEAK",
        "CHAPTER_MAIN_MUST_NOT_LEAK",
        "CHAPTER_POST_MUST_NOT_LEAK",
        "LUMOS_MEMORY_PERSONA_MUST_NOT_LEAK",
        "conversation-beat",
        "finalBeat",
        "narrationZh",
        "LUMOS_MODEL_MUST_NOT_BE_USED",
    ] {
        assert!(
            !serialized.contains(forbidden),
            "request leaked {forbidden}"
        );
    }
}

fn route(model: &str) -> ChatModelRoute {
    ChatModelRoute {
        provider: "selected".into(),
        model: model.into(),
        thinking_mode: None,
    }
}

pub(super) fn settings(models: &[&str]) -> ChatSettings {
    ChatSettings {
        models: models.iter().map(|model| route(model)).collect(),
        system_prompt: "WORKBENCH_ONLY_INSTRUCTION".into(),
        ..Default::default()
    }
}

pub(super) fn request(input: &str, models: &[&str]) -> ChatSendRequest {
    ChatSendRequest {
        input: input.into(),
        parent_response_id: None,
        edit_exchange_id: None,
        models: models.iter().map(|model| route(model)).collect(),
        attachment_refs: vec![],
        note_refs: vec![],
        knowledge_base_refs: vec![],
        languages: None,
        tools: None,
    }
}

pub(super) struct WorkbenchFixture {
    pub(super) root: StoreRoot,
    pub(super) config: Arc<RwLock<RuntimeConfig>>,
    pub(super) store: Arc<PostgresWorkbenchRepository>,
    pub(super) service: Arc<WorkbenchChatService>,
    events: broadcast::Receiver<AppEvent>,
    pub(super) observed: Vec<Value>,
}

impl WorkbenchFixture {
    pub(super) fn new(provider: &ProviderConfig) -> Self {
        let root = StoreRoot::new();
        let config = Arc::new(RwLock::new(isolated_config(provider)));
        let reader = config.clone();
        let (bus, events) = EventBus::new(1024);
        let store = Arc::new(PostgresWorkbenchRepository::new_for_tests().unwrap());
        store
            .import_assistant_catalog(&AssistantCatalog::default())
            .unwrap();
        let service = WorkbenchChatService::new(
            store.clone(),
            Arc::new(move || reader.read().unwrap().clone()),
            bus,
        )
        .unwrap();
        Self {
            root,
            config,
            store,
            service,
            events,
            observed: vec![],
        }
    }

    fn record(&mut self, event: AppEvent) {
        match event {
            AppEvent::Object(event) => self.observed.push(serde_json::to_value(event).unwrap()),
            _ => panic!("workbench emitted a legacy event instead of its owned ObjectEvent"),
        }
    }

    fn drain(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            self.record(event);
        }
    }

    pub(super) async fn wait_topic(
        &mut self,
        id: &str,
        predicate: impl Fn(&ChatTopic) -> bool,
    ) -> ChatTopic {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                self.drain();
                let topic = self.service.read_topic(id).unwrap();
                if predicate(&topic) {
                    return topic;
                }
                let event = self
                    .events
                    .recv()
                    .await
                    .expect("workbench event bus closed or lagged");
                self.record(event);
            }
        })
        .await
        .expect("workbench did not reach the required persisted state")
    }

    pub(super) async fn settled(&mut self, id: &str) -> ChatTopic {
        self.wait_topic(id, |topic| {
            topic
                .exchanges
                .iter()
                .flat_map(|exchange| &exchange.responses)
                .all(|response| !response.status.is_active())
        })
        .await
    }

    pub(super) async fn idle(&mut self) {
        tokio::time::timeout(Duration::from_secs(5), async {
            while self.service.active_operation_count() != 0 {
                self.drain();
                tokio::task::yield_now().await;
            }
            self.drain();
        })
        .await
        .expect("workbench did not release its finished response drivers");
    }

    /// Every stored topic, for "a rejected operation changed nothing" checks.
    pub(super) fn snapshot(&self) -> Value {
        Value::Array(
            self.store
                .list_topics()
                .unwrap()
                .iter()
                .map(|summary| {
                    serde_json::to_value(self.store.get_topic(&summary.id).unwrap()).unwrap()
                })
                .collect(),
        )
    }

    /// A new service over the same storage, as after an application restart.
    pub(super) fn restart(&self) -> Arc<WorkbenchChatService> {
        let reader = self.config.clone();
        WorkbenchChatService::new(
            self.store.clone(),
            Arc::new(move || reader.read().unwrap().clone()),
            EventBus::new(16).0,
        )
        .unwrap()
    }

    /// Simulates unwritable storage: message updates fail, reads still work.
    pub(super) fn block_message_writes(&self) {
        self.store
            .execute_for_tests(
                "CREATE FUNCTION workbench_test_block() RETURNS trigger LANGUAGE plpgsql
                 AS $$ BEGIN RAISE EXCEPTION 'simulated storage failure'; END $$;
                 CREATE TRIGGER workbench_test_block BEFORE UPDATE ON workbench_messages
                 FOR EACH ROW EXECUTE FUNCTION workbench_test_block();",
            )
            .unwrap();
    }

    pub(super) fn allow_message_writes(&self) {
        self.store
            .execute_for_tests(
                "DROP TRIGGER workbench_test_block ON workbench_messages;
                 DROP FUNCTION workbench_test_block();",
            )
            .unwrap();
    }

    fn assert_events_owned(&mut self, purpose: &str) {
        self.drain();
        assert!(!self.observed.is_empty());
        for event in &self.observed {
            assert_eq!(event["payload"]["owner"], "stardust");
            assert_eq!(event["payload"]["workspace"], purpose);
            assert!(event["payload"]["topic_id"].is_string());
        }
    }
}

pub(super) fn response<'a>(topic: &'a ChatTopic, id: &str) -> &'a ChatResponse {
    topic
        .exchanges
        .iter()
        .flat_map(|exchange| &exchange.responses)
        .find(|response| response.id == id)
        .expect("accepted response missing")
}

#[tokio::test]
async fn plain_stream_is_owned_and_provider_rotation_applies_to_next_request() {
    let release = Arc::new(Notify::new());
    let mut old = HttpFixture::new(
        "old-key",
        &[(
            "old-model",
            Reply::Held {
                prefix: "old partial".into(),
                suffix: " complete".into(),
                release: release.clone(),
            },
        )],
    )
    .await;
    let mut new = HttpFixture::new(
        "new-key",
        &[("new-model", Reply::Complete("new plain answer".into()))],
    )
    .await;
    let mut fixture = WorkbenchFixture::new(&old.provider);
    let first = fixture
        .service
        .create_topic(ChatPurpose::Chat, "first", settings(&["old-model"]))
        .unwrap();
    let accepted = fixture
        .service
        .send(
            &first.id,
            &request("original question", &["old-model"]),
            "old-command",
        )
        .await
        .unwrap();
    let sent = old.next_request().await;
    assert_owned_plain_request(&sent, "old-model", "old-key");
    assert_eq!(
        sent.body["messages"][0]["content"],
        "WORKBENCH_ONLY_INSTRUCTION"
    );
    assert_eq!(
        sent.body["messages"].as_array().unwrap().last().unwrap()["content"],
        "original question"
    );
    fixture
        .wait_topic(&first.id, |topic| {
            response(topic, &accepted.response_ids[0]).text == "old partial"
        })
        .await;
    fixture
        .config
        .write()
        .unwrap()
        .providers
        .insert("selected".into(), new.provider.clone());
    let second = fixture
        .service
        .create_topic(ChatPurpose::Chat, "second", settings(&["new-model"]))
        .unwrap();
    fixture
        .service
        .send(
            &second.id,
            &request("next question", &["new-model"]),
            "new-command",
        )
        .await
        .unwrap();
    assert_owned_plain_request(&new.next_request().await, "new-model", "new-key");
    let second = fixture.settled(&second.id).await;
    assert_eq!(second.exchanges[0].responses[0].text, "new plain answer");
    release.notify_one();
    let first = fixture.settled(&first.id).await;
    assert_eq!(
        response(&first, &accepted.response_ids[0]).text,
        "old partial complete"
    );
    assert_eq!(
        response(&first, &accepted.response_ids[0]).status,
        ChatResponseStatus::Completed
    );
    assert_eq!(old.count.load(Ordering::SeqCst), 1);
    assert_eq!(new.count.load(Ordering::SeqCst), 1);
    fixture.assert_events_owned("chat");
    let reopened = fixture.store.clone();
    assert_eq!(
        serde_json::to_value(reopened.get_topic(&first.id).unwrap()).unwrap(),
        serde_json::to_value(first).unwrap()
    );
    assert_eq!(
        serde_json::to_value(reopened.get_topic(&second.id).unwrap()).unwrap(),
        serde_json::to_value(second).unwrap()
    );
}

#[tokio::test]
async fn translation_uses_explicit_languages_and_retains_plain_result() {
    let mut server = HttpFixture::new(
        "translation-key",
        &[("translator", Reply::Complete("Bonjour le monde.".into()))],
    )
    .await;
    let mut fixture = WorkbenchFixture::new(&server.provider);
    let topic = fixture
        .service
        .create_topic(
            ChatPurpose::Translation,
            "translation",
            settings(&["translator"]),
        )
        .unwrap();
    let mut input = request("Hello world.", &["translator"]);
    input.languages = Some(TranslationLanguages {
        source_language: "en".into(),
        target_language: "fr".into(),
    });
    fixture
        .service
        .send(&topic.id, &input, "translation-command")
        .await
        .unwrap();
    let sent = server.next_request().await;
    assert_owned_plain_request(&sent, "translator", "translation-key");
    let messages = sent.body["messages"].as_array().unwrap();
    let system = messages
        .iter()
        .filter(|message| message["role"] == "system")
        .map(|message| message["content"].as_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        system.contains("from en to fr"),
        "translation language choices did not reach the model: {system}"
    );
    assert_eq!(messages.last().unwrap()["content"], "Hello world.");
    let done = fixture.settled(&topic.id).await;
    assert_eq!(done.purpose, ChatPurpose::Translation);
    assert_eq!(
        done.exchanges[0]
            .languages
            .as_ref()
            .unwrap()
            .source_language,
        "en"
    );
    assert_eq!(
        done.exchanges[0]
            .languages
            .as_ref()
            .unwrap()
            .target_language,
        "fr"
    );
    assert_eq!(done.exchanges[0].responses[0].text, "Bonjour le monde.");
    assert_eq!(
        done.exchanges[0].responses[0].status,
        ChatResponseStatus::Completed
    );
    fixture.assert_events_owned("translation");
}

#[tokio::test]
async fn invalid_routes_or_unresolved_resources_are_rejected_before_acceptance() {
    let server = HttpFixture::new("unused-key", &[]).await;
    let fixture = WorkbenchFixture::new(&server.provider);
    let topic = fixture
        .service
        .create_topic(
            ChatPurpose::Chat,
            "unchanged",
            settings(&["explicit-model"]),
        )
        .unwrap();
    let before = fixture.snapshot();
    let mut cases = vec![
        request("missing models", &[]),
        request("too many models", &["a", "b", "c", "d", "e"]),
    ];
    let mut unknown = request("unknown provider", &["model"]);
    unknown.models[0].provider = "unknown-provider".into();
    cases.push(unknown);
    cases.push(request("empty model", &[""]));
    let mut attachment = request("attachment", &["explicit-model"]);
    attachment.attachment_refs.push(ResourceRef {
        id: "attachment-one".into(),
        revision: 1,
    });
    cases.push(attachment);
    let mut note = request("note", &["explicit-model"]);
    note.note_refs.push(ResourceRef {
        id: "note-one".into(),
        revision: 1,
    });
    cases.push(note);
    let mut knowledge = request("knowledge", &["explicit-model"]);
    knowledge.knowledge_base_refs.push(CollectionRef {
        id: "collection-one".into(),
        expected_revision: Some(1),
    });
    cases.push(knowledge);
    for input in cases {
        assert!(
            fixture
                .service
                .send(&topic.id, &input, "rejected-command")
                .await
                .is_err(),
            "invalid input was accepted: {}",
            input.input
        );
        assert_eq!(
            fixture.snapshot(),
            before,
            "rejected request mutated durable state"
        );
        assert_eq!(
            fixture.service.read_topic(&topic.id).unwrap().revision,
            topic.revision
        );
    }
    assert_eq!(server.count.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn reopening_interrupts_only_unfinished_answers_without_replaying_network() {
    let server = HttpFixture::new("unused-key", &[]).await;
    let fixture = WorkbenchFixture::new(&server.provider);
    let topic = fixture
        .service
        .create_topic(ChatPurpose::Chat, "recovered", settings(&["model"]))
        .unwrap();
    fixture
        .store
        .append_exchange(
            &topic.id,
            topic.revision,
            &ChatExchange {
                id: "interrupted-exchange".into(),
                input: "saved input".into(),
                parent_response_id: None,
                context_snapshot: Default::default(),
                languages: None,
                tools: None,
                selected_response_id: Some("finished".into()),
                created_at: topic.created_at.clone(),
                responses: [
                    ("queued", ChatResponseStatus::Queued, ""),
                    ("running", ChatResponseStatus::Running, "saved partial"),
                    ("finished", ChatResponseStatus::Completed, "complete"),
                    (
                        "cancelled",
                        ChatResponseStatus::Cancelled,
                        "cancelled partial",
                    ),
                ]
                .into_iter()
                .map(|(id, status, text)| ChatResponse {
                    id: id.into(),
                    route: route("model"),
                    status,
                    text: text.into(),
                    error: None,
                    seq: 3,
                    selected_exchange_id: None,
                    usage: None,
                    tool_calls: vec![],
                })
                .collect(),
            },
        )
        .unwrap();
    // Read the raw stored topic before simulating restart. A live service
    // read intentionally repairs missing drivers and would recover it early.
    let saved = fixture.store.get_topic(&topic.id).unwrap();
    assert_eq!(
        response(&saved, "queued").status,
        ChatResponseStatus::Queued
    );
    assert_eq!(
        response(&saved, "running").status,
        ChatResponseStatus::Running
    );
    fixture.restart();
    let recovered = fixture.store.get_topic(&topic.id).unwrap();
    assert_eq!(recovered.revision, saved.revision + 1);
    for id in ["queued", "running"] {
        assert_eq!(
            response(&recovered, id).status,
            ChatResponseStatus::Interrupted
        );
        assert!(response(&recovered, id).error.is_some());
        assert_eq!(response(&recovered, id).seq, 4);
    }
    assert_eq!(response(&recovered, "running").text, "saved partial");
    assert_eq!(
        response(&recovered, "finished").status,
        ChatResponseStatus::Completed
    );
    assert_eq!(
        response(&recovered, "cancelled").status,
        ChatResponseStatus::Cancelled
    );
    assert_eq!(
        recovered.exchanges[0].selected_response_id.as_deref(),
        Some("finished")
    );
    let once = fixture.snapshot();
    fixture.restart();
    assert_eq!(
        fixture.store.get_topic(&topic.id).unwrap().revision,
        recovered.revision
    );
    assert_eq!(fixture.snapshot(), once);
    assert_eq!(server.count.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn cancelling_one_comparison_answer_preserves_other_model_and_other_topic() {
    let gates = [
        Arc::new(Notify::new()),
        Arc::new(Notify::new()),
        Arc::new(Notify::new()),
    ];
    let mut server = HttpFixture::new(
        "comparison-key",
        &[
            (
                "alpha",
                Reply::Held {
                    prefix: "alpha partial".into(),
                    suffix: " late".into(),
                    release: gates[0].clone(),
                },
            ),
            (
                "beta",
                Reply::Held {
                    prefix: "beta partial".into(),
                    suffix: " complete".into(),
                    release: gates[1].clone(),
                },
            ),
            (
                "independent",
                Reply::Held {
                    prefix: "other partial".into(),
                    suffix: " complete".into(),
                    release: gates[2].clone(),
                },
            ),
        ],
    )
    .await;
    let mut fixture = WorkbenchFixture::new(&server.provider);
    let compared = fixture
        .service
        .create_topic(
            ChatPurpose::Chat,
            "comparison",
            settings(&["alpha", "beta"]),
        )
        .unwrap();
    let accepted = fixture
        .service
        .send(
            &compared.id,
            &request("compare this", &["alpha", "beta"]),
            "comparison-command",
        )
        .await
        .unwrap();
    let first = server.next_request().await;
    let second = server.next_request().await;
    let mut models = [
        first.body["model"].as_str().unwrap(),
        second.body["model"].as_str().unwrap(),
    ];
    models.sort_unstable();
    assert_eq!(models, ["alpha", "beta"]);
    assert_owned_plain_request(
        &first,
        first.body["model"].as_str().unwrap(),
        "comparison-key",
    );
    assert_owned_plain_request(
        &second,
        second.body["model"].as_str().unwrap(),
        "comparison-key",
    );
    fixture
        .wait_topic(&compared.id, |topic| {
            response(topic, &accepted.response_ids[0]).text == "alpha partial"
                && response(topic, &accepted.response_ids[1]).text == "beta partial"
        })
        .await;
    let independent = fixture
        .service
        .create_topic(ChatPurpose::Chat, "independent", settings(&["independent"]))
        .unwrap();
    let other = fixture
        .service
        .send(
            &independent.id,
            &request("separate question", &["independent"]),
            "other-command",
        )
        .await
        .unwrap();
    assert_owned_plain_request(
        &server.next_request().await,
        "independent",
        "comparison-key",
    );
    fixture
        .wait_topic(&independent.id, |topic| {
            response(topic, &other.response_ids[0]).text == "other partial"
        })
        .await;
    let cancelled = fixture
        .service
        .cancel(
            &compared.id,
            &accepted.exchange_id,
            Some(&accepted.response_ids[0]),
        )
        .unwrap();
    assert_eq!(
        response(&cancelled, &accepted.response_ids[0]).status,
        ChatResponseStatus::Cancelled
    );
    assert_eq!(
        response(&cancelled, &accepted.response_ids[0]).text,
        "alpha partial"
    );
    assert!(response(&cancelled, &accepted.response_ids[1])
        .status
        .is_active());
    assert!(response(
        &fixture.service.read_topic(&independent.id).unwrap(),
        &other.response_ids[0]
    )
    .status
    .is_active());
    let after_cancel = fixture.snapshot();
    assert!(fixture
        .service
        .cancel(
            &independent.id,
            &other.exchange_id,
            Some(&accepted.response_ids[1])
        )
        .is_err());
    assert_eq!(
        fixture.snapshot(),
        after_cancel,
        "wrong-topic cancellation mutated another operation"
    );
    for gate in &gates {
        gate.notify_one();
    }
    let compared = fixture.settled(&compared.id).await;
    let independent = fixture.settled(&independent.id).await;
    fixture.idle().await;
    assert_eq!(
        response(&compared, &accepted.response_ids[0]).status,
        ChatResponseStatus::Cancelled
    );
    assert_eq!(
        response(&compared, &accepted.response_ids[0]).text,
        "alpha partial"
    );
    assert_eq!(
        response(&compared, &accepted.response_ids[1]).status,
        ChatResponseStatus::Completed
    );
    assert_eq!(
        response(&compared, &accepted.response_ids[1]).text,
        "beta partial complete"
    );
    assert_eq!(
        response(&independent, &other.response_ids[0]).status,
        ChatResponseStatus::Completed
    );
    assert_eq!(
        response(&independent, &other.response_ids[0]).text,
        "other partial complete"
    );
    fixture.assert_events_owned("chat");
    for event in &fixture.observed {
        let payload = &event["payload"];
        let response_id = payload["response_id"].as_str().unwrap();
        let (topic_id, exchange_id, model) = if response_id == accepted.response_ids[0] {
            (&compared.id, &accepted.exchange_id, "alpha")
        } else if response_id == accepted.response_ids[1] {
            (&compared.id, &accepted.exchange_id, "beta")
        } else {
            assert_eq!(response_id, other.response_ids[0]);
            (&independent.id, &other.exchange_id, "independent")
        };
        assert_eq!(payload["topic_id"], topic_id.as_str());
        assert_eq!(payload["exchange_id"], exchange_id.as_str());
        assert_eq!(payload["provider"], "selected");
        assert_eq!(payload["model"], model);
        assert!(payload["seq"].as_u64().unwrap() > 0);
        assert!(payload["revision"].as_u64().unwrap() > 1);
    }
    assert_eq!(server.count.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn failed_partial_answer_is_durable_without_hidden_backup_or_selection() {
    let mut selected = HttpFixture::new(
        "partial-key",
        &[
            ("broken", Reply::Truncated("retained partial".into())),
            ("healthy", Reply::Complete("retry succeeded".into())),
        ],
    )
    .await;
    let backup = HttpFixture::new(
        "backup-key",
        &[("backup-model", Reply::Complete("must not be called".into()))],
    )
    .await;
    let mut fixture = WorkbenchFixture::new(&selected.provider);
    {
        let mut config = fixture.config.write().unwrap();
        config
            .providers
            .insert("forbidden-backup".into(), backup.provider.clone());
        config.reason_backup.provider = "forbidden-backup".into();
        config.reason_backup.model = "backup-model".into();
    }
    let topic = fixture
        .service
        .create_topic(ChatPurpose::Chat, "partial failure", settings(&["broken"]))
        .unwrap();
    let accepted = fixture
        .service
        .send(
            &topic.id,
            &request("question survives", &["broken"]),
            "partial-command",
        )
        .await
        .unwrap();
    assert_owned_plain_request(&selected.next_request().await, "broken", "partial-key");
    let failed = fixture.settled(&topic.id).await;
    let partial = response(&failed, &accepted.response_ids[0]);
    assert_eq!(partial.status, ChatResponseStatus::Failed);
    assert_eq!(partial.text, "retained partial");
    assert!(partial
        .error
        .as_ref()
        .is_some_and(|error| !error.is_empty()));
    assert_eq!(failed.exchanges[0].input, "question survives");
    assert!(failed.exchanges[0].selected_response_id.is_none());
    // A failed partial can be shown but never continued.
    let before = fixture.snapshot();
    let mut continuation = request("continue the partial", &["broken"]);
    continuation.parent_response_id = Some(accepted.response_ids[0].clone());
    assert!(fixture
        .service
        .send(&topic.id, &continuation, "rejected-command")
        .await
        .is_err());
    assert_eq!(fixture.snapshot(), before);
    assert_eq!(selected.count.load(Ordering::SeqCst), 1);
    assert_eq!(backup.count.load(Ordering::SeqCst), 0);
    let reopened = fixture.store.get_topic(&topic.id).unwrap();
    assert_eq!(
        serde_json::to_value(reopened).unwrap(),
        serde_json::to_value(failed).unwrap()
    );
    fixture.idle().await;
    fixture
        .service
        .send(
            &topic.id,
            &request("retry fresh question", &["healthy"]),
            "retry-command",
        )
        .await
        .unwrap();
    let retried = selected.next_request().await;
    assert_eq!(
        retried.body["messages"],
        json!([
            {"role":"system","content":"WORKBENCH_ONLY_INSTRUCTION"},
            {"role":"user","content":"retry fresh question"},
        ])
    );
    let recovered = fixture.settled(&topic.id).await;
    assert_eq!(recovered.exchanges.len(), 2);
    assert_eq!(
        recovered.exchanges[0].responses[0].status,
        ChatResponseStatus::Failed
    );
    assert_eq!(recovered.exchanges[0].responses[0].text, "retained partial");
    assert_eq!(
        recovered.exchanges[1].responses[0].status,
        ChatResponseStatus::Completed
    );
    assert!(recovered.exchanges[1].parent_response_id.is_none());
    assert_eq!(selected.count.load(Ordering::SeqCst), 2);
    assert_eq!(backup.count.load(Ordering::SeqCst), 0);
    fixture.assert_events_owned("chat");
}

#[tokio::test]
async fn continued_comparison_uses_one_selected_answer_and_frozen_ancestry() {
    let release = Arc::new(Notify::new());
    let mut server = HttpFixture::new(
        "ancestry-key",
        &[
            ("alpha", Reply::Complete("SELECTED_ALPHA_ANSWER".into())),
            ("beta", Reply::Complete("COMPETING_BETA_ANSWER".into())),
            (
                "continuation",
                Reply::Held {
                    prefix: "CONTINUATION_ANSWER".into(),
                    suffix: String::new(),
                    release: release.clone(),
                },
            ),
            ("last", Reply::Complete("LAST_ANSWER".into())),
        ],
    )
    .await;
    let mut fixture = WorkbenchFixture::new(&server.provider);
    let topic = fixture
        .service
        .create_topic(ChatPurpose::Chat, "branch", settings(&["alpha", "beta"]))
        .unwrap();
    let comparison = fixture
        .service
        .send(
            &topic.id,
            &request("FIRST_QUESTION", &["alpha", "beta"]),
            "compare-command",
        )
        .await
        .unwrap();
    server.next_request().await;
    server.next_request().await;
    fixture.settled(&topic.id).await;
    let before = fixture.snapshot();
    assert!(fixture
        .service
        .send(
            &topic.id,
            &request("ambiguous continuation", &["continuation"]),
            "rejected-command"
        )
        .await
        .is_err());
    assert_eq!(fixture.snapshot(), before);
    fixture
        .service
        .select_response(
            &topic.id,
            &comparison.exchange_id,
            &comparison.response_ids[0],
        )
        .unwrap();
    let continued = fixture
        .service
        .send(
            &topic.id,
            &request("SECOND_QUESTION", &["continuation"]),
            "continue-command",
        )
        .await
        .unwrap();
    let sent = server.next_request().await;
    let expected = json!([
        {"role":"system","content":"WORKBENCH_ONLY_INSTRUCTION"},
        {"role":"user","content":"FIRST_QUESTION"},
        {"role":"assistant","content":"SELECTED_ALPHA_ANSWER"},
        {"role":"user","content":"SECOND_QUESTION"},
    ]);
    assert_eq!(sent.body["messages"], expected);
    fixture
        .wait_topic(&topic.id, |topic| {
            response(topic, &continued.response_ids[0]).text == "CONTINUATION_ANSWER"
        })
        .await;
    // Choosing the other comparison answer after admission keeps the parent
    // the accepted child captured, and moves the active path to that answer.
    fixture
        .service
        .select_response(
            &topic.id,
            &comparison.exchange_id,
            &comparison.response_ids[1],
        )
        .unwrap();
    release.notify_one();
    fixture.settled(&topic.id).await;
    fixture
        .service
        .send(
            &topic.id,
            &request("THIRD_QUESTION", &["last"]),
            "last-command",
        )
        .await
        .unwrap();
    let sent = server.next_request().await;
    assert_eq!(
        sent.body["messages"],
        json!([
            {"role":"system","content":"WORKBENCH_ONLY_INSTRUCTION"},
            {"role":"user","content":"FIRST_QUESTION"},
            {"role":"assistant","content":"COMPETING_BETA_ANSWER"},
            {"role":"user","content":"THIRD_QUESTION"},
        ])
    );
    assert!(!sent.body.to_string().contains("SELECTED_ALPHA_ANSWER"));
    let done = fixture.settled(&topic.id).await;
    assert_eq!(
        done.exchanges[1].parent_response_id.as_deref(),
        Some(comparison.response_ids[0].as_str())
    );
    assert_eq!(
        done.exchanges[2].parent_response_id.as_deref(),
        Some(comparison.response_ids[1].as_str())
    );
    let path: Vec<_> = done.active_path().iter().map(|exchange| exchange.id.clone()).collect();
    assert_eq!(path, [comparison.exchange_id.clone(), done.exchanges[2].id.clone()]);
    assert_eq!(server.count.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn context_limit_keeps_complete_selected_pairs_and_current_input() {
    let mut server = HttpFixture::new(
        "bounded-key",
        &[("model", Reply::Complete("answer".into()))],
    )
    .await;
    let mut fixture = WorkbenchFixture::new(&server.provider);
    let mut bounded = settings(&["model"]);
    bounded.max_context_messages = 4;
    let topic = fixture
        .service
        .create_topic(ChatPurpose::Chat, "bounded", bounded)
        .unwrap();
    for input in ["first", "second", "third"] {
        fixture
            .service
            .send(&topic.id, &request(input, &["model"]), "bounded-command")
            .await
            .unwrap();
        let sent = server.next_request().await;
        if input == "third" {
            assert_eq!(
                sent.body["messages"],
                json!([
                    {"role":"system","content":"WORKBENCH_ONLY_INSTRUCTION"},
                    {"role":"user","content":"second"},
                    {"role":"assistant","content":"answer"},
                    {"role":"user","content":"third"},
                ])
            );
        }
        fixture.settled(&topic.id).await;
    }
    assert_eq!(
        fixture
            .service
            .read_topic(&topic.id)
            .unwrap()
            .exchanges
            .len(),
        3,
        "context trimming erased durable history"
    );
}

#[tokio::test]
async fn deleting_a_streaming_topic_fences_late_output_and_preserves_other_owners() {
    let release = Arc::new(Notify::new());
    let mut server = HttpFixture::new(
        "delete-key",
        &[(
            "held",
            Reply::Held {
                prefix: "saved before delete".into(),
                suffix: "must never revive".into(),
                release: release.clone(),
            },
        )],
    )
    .await;
    let mut fixture = WorkbenchFixture::new(&server.provider);
    let chapter = fixture
        .root
        .0
        .join("Data/Runtime/Stardust/conversations.json");
    let lumos = fixture.root.0.join("Data/Runtime/Lumos/state.json");
    std::fs::create_dir_all(chapter.parent().unwrap()).unwrap();
    std::fs::create_dir_all(lumos.parent().unwrap()).unwrap();
    std::fs::write(&chapter, b"chapter-owner-sentinel").unwrap();
    std::fs::write(&lumos, b"lumos-owner-sentinel").unwrap();
    let before_config = serde_json::to_value(&*fixture.config.read().unwrap()).unwrap();
    let kept = fixture
        .service
        .create_topic(ChatPurpose::Chat, "kept topic", settings(&["held"]))
        .unwrap();
    let doomed = fixture
        .service
        .create_topic(ChatPurpose::Chat, "delete me", settings(&["held"]))
        .unwrap();
    let accepted = fixture
        .service
        .send(
            &doomed.id,
            &request("delete while streaming", &["held"]),
            "delete-command",
        )
        .await
        .unwrap();
    server.next_request().await;
    fixture
        .wait_topic(&doomed.id, |topic| {
            response(topic, &accepted.response_ids[0]).text == "saved before delete"
        })
        .await;
    assert!(fixture.service.delete_topic(&doomed.id).unwrap());
    release.notify_one();
    fixture.idle().await;
    assert!(fixture.service.read_topic(&doomed.id).is_err());
    assert!(!fixture.service.delete_topic(&doomed.id).unwrap());
    assert!(fixture.store.get_topic(&doomed.id).is_err());
    assert_eq!(fixture.store.list_topics().unwrap().len(), 1);
    assert_eq!(
        fixture.store.get_topic(&kept.id).unwrap().exchanges.len(),
        0
    );
    assert_eq!(std::fs::read(chapter).unwrap(), b"chapter-owner-sentinel");
    assert_eq!(std::fs::read(lumos).unwrap(), b"lumos-owner-sentinel");
    assert_eq!(
        serde_json::to_value(&*fixture.config.read().unwrap()).unwrap(),
        before_config
    );
    assert_eq!(server.count.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn failed_storage_write_recovers_orphaned_partial_only_after_writable_restore() {
    let release = Arc::new(Notify::new());
    let mut server = HttpFixture::new(
        "disk-failure-key",
        &[
            (
                "held",
                Reply::Held {
                    prefix: "durable partial".into(),
                    suffix: "unpersisted suffix".into(),
                    release: release.clone(),
                },
            ),
            ("retry", Reply::Complete("recovered answer".into())),
        ],
    )
    .await;
    let mut fixture = WorkbenchFixture::new(&server.provider);
    let topic = fixture
        .service
        .create_topic(ChatPurpose::Chat, "disk failure", settings(&["held"]))
        .unwrap();
    let accepted = fixture
        .service
        .send(
            &topic.id,
            &request("saved question", &["held"]),
            "disk-failure-command",
        )
        .await
        .unwrap();
    server.next_request().await;
    let partial = fixture
        .wait_topic(&topic.id, |topic| {
            response(topic, &accepted.response_ids[0]).text == "durable partial"
        })
        .await;
    let saved = fixture.snapshot();
    fixture.block_message_writes();
    release.notify_one();
    fixture.idle().await;
    assert_eq!(fixture.snapshot(), saved);
    assert!(
        fixture.service.read_topic(&topic.id).is_err(),
        "failed persistence was acknowledged as recovered history"
    );
    assert_eq!(fixture.snapshot(), saved);
    fixture.allow_message_writes();
    let recovered = fixture.service.read_topic(&topic.id).unwrap();
    let interrupted = response(&recovered, &accepted.response_ids[0]);
    assert_eq!(interrupted.status, ChatResponseStatus::Interrupted);
    assert_eq!(interrupted.text, "durable partial");
    assert!(interrupted
        .error
        .as_ref()
        .is_some_and(|error| !error.is_empty()));
    assert!(interrupted.seq > response(&partial, &accepted.response_ids[0]).seq);
    assert!(recovered.revision > partial.revision);
    assert_eq!(
        fixture.service.list_topics().unwrap()[0].active_responses,
        0
    );
    let recovered_bytes = fixture.snapshot();
    fixture.service.read_topic(&topic.id).unwrap();
    assert_eq!(
        fixture.snapshot(),
        recovered_bytes,
        "recovery repeated after the orphan was persisted"
    );
    assert_eq!(
        server.count.load(Ordering::SeqCst),
        1,
        "recovery replayed the provider request"
    );
    fixture
        .service
        .send(
            &topic.id,
            &request("explicit retry", &["retry"]),
            "disk-retry-command",
        )
        .await
        .unwrap();
    let retry = server.next_request().await;
    assert_eq!(
        retry.body["messages"],
        json!([
            {"role":"system","content":"WORKBENCH_ONLY_INSTRUCTION"},
            {"role":"user","content":"explicit retry"},
        ])
    );
    let done = fixture.settled(&topic.id).await;
    fixture.idle().await;
    assert_eq!(
        done.exchanges[0].responses[0].status,
        ChatResponseStatus::Interrupted
    );
    assert_eq!(done.exchanges[0].responses[0].text, "durable partial");
    assert_eq!(
        done.exchanges[1].responses[0].status,
        ChatResponseStatus::Completed
    );
    assert_eq!(done.exchanges[1].responses[0].text, "recovered answer");
    assert_eq!(server.count.load(Ordering::SeqCst), 2);
    let reopened = fixture.store.get_topic(&topic.id).unwrap();
    assert_eq!(
        serde_json::to_value(reopened).unwrap(),
        serde_json::to_value(done).unwrap()
    );
}

#[tokio::test]
async fn topic_state_actions_validate_input_and_keep_the_revision() {
    let server = HttpFixture::new("unused-key", &[]).await;
    let fixture = WorkbenchFixture::new(&server.provider);
    let topic = fixture
        .service
        .create_topic(ChatPurpose::Chat, "kept", settings(&["explicit-model"]))
        .unwrap();
    let listed = fixture.service.set_topic_pinned(&topic.id, true).unwrap();
    assert_eq!(listed[0].pinned_position, Some(0));
    assert!(fixture
        .service
        .reorder_pinned_topics("../escape", ChatPurpose::Chat, &[topic.id.clone()])
        .is_err());
    fixture.service.open_topic(&topic.id).unwrap();
    let oversized = "字".repeat(MAX_DRAFT_CHARS + 1);
    assert!(fixture.service.save_draft(&topic.id, &oversized).is_err());
    let largest = "字".repeat(MAX_DRAFT_CHARS);
    fixture.service.save_draft(&topic.id, &largest).unwrap();
    let stored = fixture.service.read_topic(&topic.id).unwrap();
    assert_eq!(stored.revision, topic.revision);
    assert!(stored.opened_at.is_some());
    assert_eq!(stored.draft, largest);
}

fn path_ids(topic: &ChatTopic) -> Vec<String> {
    topic.active_path().iter().map(|exchange| exchange.id.clone()).collect()
}

fn conversation(turns: &[(&str, &str)]) -> Value {
    let mut messages = vec![json!({"role":"system","content":"WORKBENCH_ONLY_INSTRUCTION"})];
    messages.extend(turns.iter().map(|(role, content)| json!({"role":role,"content":content})));
    Value::Array(messages)
}

#[tokio::test]
async fn regeneration_replays_the_ancestry_and_later_turns_continue_from_it() {
    let mut server = HttpFixture::new(
        "tree-key",
        &[
            ("alpha", Reply::Complete("ANSWER_ONE".into())),
            ("beta", Reply::Complete("ANSWER_TWO".into())),
            ("gamma", Reply::Complete("REGENERATED".into())),
        ],
    )
    .await;
    let mut fixture = WorkbenchFixture::new(&server.provider);
    let topic = fixture
        .service
        .create_topic(ChatPurpose::Chat, "tree", settings(&["alpha"]))
        .unwrap();
    fixture.service.send(&topic.id, &request("Q1", &["alpha"]), "one").await.unwrap();
    server.next_request().await;
    fixture.settled(&topic.id).await;
    let second = fixture.service.send(&topic.id, &request("Q2", &["beta"]), "two").await.unwrap();
    server.next_request().await;
    fixture.settled(&topic.id).await;

    let regenerated = fixture
        .service
        .regenerate(&topic.id, &second.exchange_id, &route("gamma"), "again")
        .await
        .unwrap();
    assert_eq!(regenerated.exchange_id, second.exchange_id);
    assert_eq!(
        server.next_request().await.body["messages"],
        conversation(&[("user", "Q1"), ("assistant", "ANSWER_ONE"), ("user", "Q2")])
    );
    let done = fixture.settled(&topic.id).await;
    let exchange = done.exchanges.iter().find(|e| e.id == second.exchange_id).unwrap();
    assert_eq!(exchange.responses.len(), 2);
    assert_eq!(exchange.responses[1].text, "REGENERATED");
    assert_eq!(exchange.selected_response_id.as_ref(), Some(&regenerated.response_ids[0]));

    fixture.service.send(&topic.id, &request("Q3", &["alpha"]), "three").await.unwrap();
    assert_eq!(
        server.next_request().await.body["messages"],
        conversation(&[
            ("user", "Q1"),
            ("assistant", "ANSWER_ONE"),
            ("user", "Q2"),
            ("assistant", "REGENERATED"),
            ("user", "Q3"),
        ])
    );
    fixture.settled(&topic.id).await;
    let before = fixture.snapshot();
    let mut unknown = route("gamma");
    unknown.provider = "unknown-provider".into();
    for (exchange, route) in [("missing", route("gamma")), (second.exchange_id.as_str(), unknown)] {
        assert!(fixture.service.regenerate(&topic.id, exchange, &route, "rejected").await.is_err());
    }
    assert_eq!(fixture.snapshot(), before);
    assert_eq!(server.count.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn edits_branch_at_the_root_and_below_and_switching_moves_the_continuation() {
    let mut server = HttpFixture::new("tree-key", &[("alpha", Reply::Complete("ANSWER".into()))]).await;
    let mut fixture = WorkbenchFixture::new(&server.provider);
    let topic = fixture
        .service
        .create_topic(ChatPurpose::Chat, "edits", settings(&["alpha"]))
        .unwrap();
    let first = fixture.service.send(&topic.id, &request("Q1", &["alpha"]), "one").await.unwrap();
    server.next_request().await;
    fixture.settled(&topic.id).await;
    let second = fixture.service.send(&topic.id, &request("Q2", &["alpha"]), "two").await.unwrap();
    server.next_request().await;
    fixture.settled(&topic.id).await;

    let mut edit = request("Q2 edited", &["alpha"]);
    edit.edit_exchange_id = Some(second.exchange_id.clone());
    let edited = fixture.service.send(&topic.id, &edit, "edit").await.unwrap();
    assert_eq!(
        server.next_request().await.body["messages"],
        conversation(&[("user", "Q1"), ("assistant", "ANSWER"), ("user", "Q2 edited")])
    );
    let done = fixture.settled(&topic.id).await;
    assert_eq!(path_ids(&done), [first.exchange_id.clone(), edited.exchange_id.clone()]);

    let mut root = request("Q1 edited", &["alpha"]);
    root.edit_exchange_id = Some(first.exchange_id.clone());
    let rooted = fixture.service.send(&topic.id, &root, "root").await.unwrap();
    assert_eq!(server.next_request().await.body["messages"], conversation(&[("user", "Q1 edited")]));
    let done = fixture.settled(&topic.id).await;
    assert_eq!(path_ids(&done), [rooted.exchange_id.clone()]);

    let switched = fixture.service.select_branch(&topic.id, &second.exchange_id).unwrap();
    assert_eq!(path_ids(&switched), [first.exchange_id.clone(), second.exchange_id.clone()]);
    fixture.service.send(&topic.id, &request("Q3", &["alpha"]), "three").await.unwrap();
    assert_eq!(
        server.next_request().await.body["messages"],
        conversation(&[
            ("user", "Q1"),
            ("assistant", "ANSWER"),
            ("user", "Q2"),
            ("assistant", "ANSWER"),
            ("user", "Q3"),
        ])
    );
    fixture.settled(&topic.id).await;

    let before = fixture.snapshot();
    let mut both = request("ambiguous", &["alpha"]);
    both.edit_exchange_id = Some(second.exchange_id.clone());
    both.parent_response_id = Some(first.response_ids[0].clone());
    let mut missing = request("nowhere", &["alpha"]);
    missing.edit_exchange_id = Some("missing".into());
    for input in [both, missing] {
        assert!(fixture.service.send(&topic.id, &input, "rejected").await.is_err());
    }
    assert_eq!(fixture.snapshot(), before);
    assert_eq!(server.count.load(Ordering::SeqCst), 5);
}

#[tokio::test]
async fn search_validates_the_query_and_finds_every_term() {
    let mut server = HttpFixture::new("search-key", &[("alpha", Reply::Complete("Answer about Rust lifetimes".into()))]).await;
    let mut fixture = WorkbenchFixture::new(&server.provider);
    let topic = fixture.service.create_topic(ChatPurpose::Chat, "search", settings(&["alpha"])).unwrap();
    let sent = fixture.service.send(&topic.id, &request("  explain lifetimes  ", &["alpha"]), "one").await.unwrap();
    server.next_request().await;
    fixture.settled(&topic.id).await;
    let hits = fixture.service.search("  RUST   lifetimes ").unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].response_id.as_ref(), Some(&sent.response_ids[0]));
    assert_eq!(hits[0].snippet, "Answer about Rust lifetimes");
    assert_eq!(fixture.service.search("lifetimes").unwrap().len(), 2);
    for invalid in ["", "   ", &"x".repeat(201), "a b c d e f g h i"] {
        assert!(fixture.service.search(invalid).is_err(), "accepted {invalid:?}");
    }
}

#[tokio::test]
async fn reported_usage_is_stored_with_the_finished_answer() {
    let mut server = HttpFixture::new(
        "usage-key",
        &[
            (
                "counted",
                Reply::CompleteWithUsage(
                    "Counted answer".into(),
                    json!({"prompt_tokens": 11, "completion_tokens": 4, "total_tokens": 15}),
                ),
            ),
            ("silent", Reply::Complete("Silent answer".into())),
        ],
    )
    .await;
    let mut fixture = WorkbenchFixture::new(&server.provider);
    let topic = fixture.service.create_topic(ChatPurpose::Chat, "usage", settings(&["counted", "silent"])).unwrap();
    let sent = fixture
        .service
        .send(&topic.id, &request("count me", &["counted", "silent"]), "usage")
        .await
        .unwrap();
    server.next_request().await;
    server.next_request().await;
    let done = fixture.settled(&topic.id).await;
    assert_eq!(
        response(&done, &sent.response_ids[0]).usage,
        Some(ChatTokenUsage { input_tokens: 11, output_tokens: 4, total_tokens: 15 })
    );
    assert_eq!(response(&done, &sent.response_ids[1]).usage, None);
}
