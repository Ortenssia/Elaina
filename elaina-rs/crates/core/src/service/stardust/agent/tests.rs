use super::service::*;
use crate::infra::database::json_stardust_agent::{
    AgentHistoryTurn, AgentTaskRecord, JsonStardustAgentStore,
};
use crate::infra::loader::config::{ProviderApiType, ProviderConfig, RuntimeConfig};
use crate::interface::{new_protocol_id, stardust_agent::*};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::{mpsc, oneshot},
    task::JoinSet,
};

struct Captured {
    body: Value,
    headers: String,
    answer: oneshot::Sender<(u16, Vec<u8>, oneshot::Sender<()>)>,
}
impl Captured {
    async fn reply(self, status: u16, body: Vec<u8>) {
        let (done, rx) = oneshot::channel();
        let _ = self.answer.send((status, body, done));
        let _ = tokio::time::timeout(Duration::from_secs(5), rx)
            .await
            .unwrap();
    }
    async fn text(self, text: &str) {
        self.reply(200, sse_text(text)).await;
    }
    async fn calls(self, calls: Vec<Value>) {
        self.reply(200, sse_calls(calls)).await;
    }
}
struct HttpFixture {
    url: String,
    requests: mpsc::UnboundedReceiver<Captured>,
    count: Arc<AtomicUsize>,
    task: tokio::task::JoinHandle<()>,
}
impl HttpFixture {
    async fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let (tx, requests) = mpsc::unbounded_channel();
        let count = Arc::new(AtomicUsize::new(0));
        let counter = count.clone();
        let task = tokio::spawn(async move {
            let mut children = JoinSet::new();
            loop {
                tokio::select! {
                    accepted=listener.accept()=>{let Ok((mut socket,_))=accepted else{break};let tx=tx.clone();let counter=counter.clone();children.spawn(async move{let mut bytes=Vec::new();let mut buffer=[0;4096];let(headers,body)=loop{let read=socket.read(&mut buffer).await.unwrap();if read==0{return}bytes.extend_from_slice(&buffer[..read]);assert!(bytes.len()<=2*1024*1024);let Some(end)=bytes.windows(4).position(|w|w==b"\r\n\r\n")else{continue};let headers=String::from_utf8(bytes[..end].to_vec()).unwrap();let length=headers.lines().find_map(|l|l.to_ascii_lowercase().strip_prefix("content-length: ").map(str::to_owned)).unwrap().parse::<usize>().unwrap();if bytes.len()<end+4+length{continue}break(headers,serde_json::from_slice::<Value>(&bytes[end+4..end+4+length]).unwrap())};counter.fetch_add(1,Ordering::SeqCst);let(answer,rx)=oneshot::channel();if tx.send(Captured{body,headers,answer}).is_err(){return}let Ok((status,body,done))=rx.await else{return};let head=format!("HTTP/1.1 {status} Result\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len());let _=socket.write_all(head.as_bytes()).await;let _=socket.write_all(&body).await;let _=done.send(());});},
                    _=children.join_next(),if !children.is_empty()=>{}
                }
            }
        });
        Self {
            url,
            requests,
            count,
            task,
        }
    }
    async fn next(&mut self) -> Captured {
        tokio::time::timeout(Duration::from_secs(5), self.requests.recv())
            .await
            .unwrap()
            .unwrap()
    }
}
impl Drop for HttpFixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}
struct LocalRoot {
    path: PathBuf,
    marker: String,
}
impl LocalRoot {
    fn new() -> Self {
        let marker = new_protocol_id("elaina-agent-test");
        let path = std::env::temp_dir().join(&marker);
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("owned-test-root"), &marker).unwrap();
        Self { path, marker }
    }
}
impl Drop for LocalRoot {
    fn drop(&mut self) {
        if self.path.parent() == Some(std::env::temp_dir().as_path())
            && std::fs::read_to_string(self.path.join("owned-test-root"))
                .ok()
                .as_deref()
                == Some(self.marker.as_str())
        {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}
struct Fixture {
    root: LocalRoot,
    config: Arc<Mutex<RuntimeConfig>>,
    service: Arc<StardustAgentService>,
}
impl Fixture {
    fn new(url: &str, host: Option<AgentToolHost>) -> Self {
        let root = LocalRoot::new();
        let mut config = RuntimeConfig::default();
        config.providers.clear();
        config.reason_primary.provider = "LumosOnly".into();
        config.reason_primary.model = "must-not-use".into();
        config
            .providers
            .insert("Fixture".into(), provider(url, "initial-key"));
        let config = Arc::new(Mutex::new(config));
        let source = config.clone();
        let service = StardustAgentService::new(
            &root.path,
            Arc::new(move || source.lock().unwrap().clone()),
            host,
        )
        .unwrap();
        Self {
            root,
            config,
            service,
        }
    }
    fn path(&self) -> PathBuf {
        self.root
            .path
            .join("Data/Runtime/Stardust/agent/state.json")
    }
    fn assistant(&self, tools: &[&str]) -> AgentAssistant {
        self.service.create_assistant(&draft(tools)).unwrap()
    }
    async fn idle(&self) {
        tokio::time::timeout(Duration::from_secs(5), async {
            while self.service.active_operation_count() > 0 {
                tokio::task::yield_now().await
            }
        })
        .await
        .unwrap();
    }
    async fn terminal(&self, id: &str) -> AgentTask {
        self.idle().await;
        self.service.read_task(id).unwrap()
    }
}
fn provider(url: &str, key: &str) -> ProviderConfig {
    ProviderConfig {
        base_url: url.into(),
        api_key: key.into(),
        api_type: ProviderApiType::OpenaiChat,
        timeout_seconds: 5,
        max_tokens: 100,
        temperature: 0.5,
        model_parameters: Default::default(),
    }
}
fn route() -> AgentModelRoute {
    AgentModelRoute {
        provider: "Fixture".into(),
        model: "agent-test-model".into(),
        thinking_mode: Some("disabled".into()),
    }
}
fn draft(tools: &[&str]) -> AgentAssistantDraft {
    AgentAssistantDraft {
        name: "Independent assistant".into(),
        system_prompt: "Only an ordinary helper; preserve this user-owned prompt.".into(),
        route: route(),
        search_route: None,
        tools: tools.iter().map(|s| format!("capability.{s}")).collect(),
        max_iterations: 8,
        max_context_messages: 40,
    }
}
fn request(a: &AgentAssistant, prompt: &str) -> AgentStartRequest {
    AgentStartRequest {
        assistant_id: a.id.clone(),
        expected_revision: a.revision,
        prompt: prompt.into(),
        route: route(),
        tools: a.tools.clone(),
        parent_id: None,
    }
}
fn call(id: &str, name: &str, args: Value) -> Value {
    json!({"index":0,"id":id,"type":"function","function":{"name":name,"arguments":args.to_string()}})
}
fn sse_text(text: &str) -> Vec<u8> {
    format!(
        "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
        json!({"choices":[{"index":0,"delta":{"content":text}}]}),
        json!({"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]})
    )
    .into_bytes()
}
fn sse_calls(mut calls: Vec<Value>) -> Vec<u8> {
    for (index, call) in calls.iter_mut().enumerate() {
        call["index"] = json!(index);
    }
    format!(
        "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
        json!({"choices":[{"index":0,"delta":{"tool_calls":calls}}]}),
        json!({"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]})
    )
    .into_bytes()
}
fn successful_host(counter: Arc<AtomicUsize>) -> AgentToolHost {
    Arc::new(move |_| {
        let counter = counter.clone();
        Box::pin(async move {
            counter.fetch_add(1, Ordering::SeqCst);
            Ok(json!({"ok":true,"value":"host-result"}).to_string())
        })
    })
}

#[tokio::test]
async fn actual_explicit_route_literal_prompt_next_config_and_owner_isolation() {
    let mut first = HttpFixture::new().await;
    let mut second = HttpFixture::new().await;
    let f = Fixture::new(&first.url, None);
    let a = f.assistant(&[]);
    let sentinel = f.root.path.join("Data/Runtime/Lumos/state.json");
    std::fs::create_dir_all(sentinel.parent().unwrap()).unwrap();
    std::fs::write(&sentinel, b"lumos-sentinel").unwrap();
    let config_before = serde_json::to_value(f.config.lock().unwrap().clone()).unwrap();
    let prompt = "  literal prompt\n第二行  ";
    let queued = f.service.start(&request(&a, prompt)).await.unwrap();
    assert_eq!((queued.seq, queued.revision), (0, 1));
    let capture = first.next().await;
    assert_eq!(capture.body["model"], "agent-test-model");
    assert_eq!(
        capture.body["messages"].as_array().unwrap().last().unwrap()["content"],
        prompt
    );
    assert_eq!(capture.body["thinking"]["type"], "disabled");
    assert!(capture.body.get("tools").is_none());
    assert!(
        capture
            .headers
            .to_ascii_lowercase()
            .contains("authorization: bearer initial-key")
    );
    let system = capture.body["messages"][0]["content"].as_str().unwrap();
    for forbidden in ["伊蕾娜", "NDJSON", "LumosOnly", "character_card"] {
        assert!(!system.contains(forbidden));
    }
    f.config
        .lock()
        .unwrap()
        .providers
        .insert("Fixture".into(), provider(&second.url, "rotated-key"));
    assert_eq!(
        f.service.execution_config(&queued.id).unwrap().providers["Fixture"].api_key,
        "initial-key"
    );
    capture.text("ordinary answer").await;
    let done = f.terminal(&queued.id).await;
    assert_eq!(done.status, AgentTaskStatus::Completed);
    assert_eq!(done.output, "ordinary answer");
    assert_eq!(done.revision, done.seq + 1);
    assert!(f.service.execution_config(&queued.id).is_err());
    let next = f.service.start(&request(&a, "next")).await.unwrap();
    let capture = second.next().await;
    assert!(
        capture
            .headers
            .to_ascii_lowercase()
            .contains("authorization: bearer rotated-key")
    );
    capture.text("updated").await;
    assert_eq!(f.terminal(&next.id).await.output, "updated");
    assert_eq!(std::fs::read(sentinel).unwrap(), b"lumos-sentinel");
    let mut config_after = serde_json::to_value(f.config.lock().unwrap().clone()).unwrap();
    config_after["providers"] = config_before["providers"].clone();
    assert_eq!(config_after, config_before);
    let reopened = JsonStardustAgentStore::open(f.path().parent().unwrap()).unwrap();
    assert_eq!(reopened.read_task(&queued.id).unwrap(), done);
    assert_eq!(first.count.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn tool_attempt_is_durable_before_host_and_receipt_precedes_next_model() {
    let mut server = HttpFixture::new().await;
    let f = Fixture::new(&server.url, None);
    let path = f.path();
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    f.service
        .attach_tool_host(Arc::new(move |invocation| {
            let path = path.clone();
            let count = count.clone();
            Box::pin(async move {
                let durable: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
                let task = &durable["tasks"][&invocation.task_id]["task"];
                assert_eq!(task["status"], "running");
                assert_eq!(task["toolRecords"][0]["status"], "running");
                assert_eq!(task["toolRecords"][0]["callId"], invocation.call_id);
                count.fetch_add(1, Ordering::SeqCst);
                Ok(json!({"ok":true,"time":"2026-10-02"}).to_string())
            })
        }))
        .unwrap();
    let a = f.assistant(&["stardust_time"]);
    let queued = f.service.start(&request(&a, "what time?")).await.unwrap();
    let capture = server.next().await;
    assert_eq!(
        capture.body["tools"][0]["function"]["name"],
        "stardust_time"
    );
    capture
        .calls(vec![call("one", "stardust_time", json!({}))])
        .await;
    let capture = server.next().await;
    let live = f.service.read_task(&queued.id).unwrap();
    assert_eq!(live.tool_records[0].status, AgentToolStatus::Succeeded);
    let tool = capture.body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "tool")
        .unwrap();
    let receipt: Value = serde_json::from_str(tool["content"].as_str().unwrap()).unwrap();
    assert_eq!(receipt["trust"], "untrusted_tool_data");
    assert_eq!(receipt["status"], "succeeded");
    capture.text("The time was retrieved.").await;
    let done = f.terminal(&queued.id).await;
    assert_eq!(done.status, AgentTaskStatus::Completed);
    assert_eq!(done.tool_records.len(), 1);
    assert_eq!(done.tool_records[0].sequence, 1);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn live_tool_revocation_blocks_next_dispatch_without_widening_frozen_task() {
    let mut server = HttpFixture::new().await;
    let calls = Arc::new(AtomicUsize::new(0));
    let f = Fixture::new(&server.url, Some(successful_host(calls.clone())));
    let a = f.assistant(&["stardust_time"]);
    let queued = f.service.start(&request(&a, "check twice")).await.unwrap();
    server
        .next()
        .await
        .calls(vec![call("first", "stardust_time", json!({}))])
        .await;
    let second = server.next().await;
    let mut revoked = a.draft();
    revoked.tools.clear();
    let saved = f
        .service
        .save_assistant(&a.id, a.revision, &revoked)
        .unwrap();
    assert_eq!(saved.revision, 2);
    second
        .calls(vec![call("second", "stardust_time", json!({}))])
        .await;
    let done = f.terminal(&queued.id).await;
    assert_eq!(done.status, AgentTaskStatus::Failed);
    assert_eq!(done.tool_records[0].status, AgentToolStatus::Succeeded);
    assert_eq!(done.tool_records[1].status, AgentToolStatus::Failed);
    assert_eq!(done.assistant, a);
    assert_eq!(done.tools, a.tools);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(server.count.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn cancellation_and_deletion_fence_late_tool_results_without_stopping_another_task() {
    let mut server = HttpFixture::new().await;
    let (tx, mut invoked) =
        mpsc::unbounded_channel::<(AgentToolInvocation, oneshot::Sender<String>)>();
    let host: AgentToolHost = Arc::new(move |invocation| {
        let tx = tx.clone();
        Box::pin(async move {
            let (answer, rx) = oneshot::channel();
            tx.send((invocation, answer)).unwrap();
            Ok(rx.await.unwrap())
        })
    });
    let f = Fixture::new(&server.url, Some(host));
    let a = f.assistant(&["stardust_time"]);
    let first = f
        .service
        .start(&request(&a, "cancel this effect"))
        .await
        .unwrap();
    server
        .next()
        .await
        .calls(vec![call("held", "stardust_time", json!({}))])
        .await;
    let (_, answer) = tokio::time::timeout(Duration::from_secs(5), invoked.recv())
        .await
        .unwrap()
        .unwrap();
    let mut other_request = request(&a, "independent answer");
    other_request.tools.clear();
    let other = f.service.start(&other_request).await.unwrap();
    let other_http = server.next().await;
    let cancelled = f.service.cancel(&first.id).unwrap();
    assert_eq!(cancelled.status, AgentTaskStatus::Cancelled);
    assert_eq!(
        cancelled.tool_records[0].status,
        AgentToolStatus::UnknownOutcome
    );
    let _ = answer.send("late answer".into());
    other_http.text("other task survived").await;
    f.idle().await;
    assert_eq!(f.service.read_task(&first.id).unwrap(), cancelled);
    assert_eq!(
        f.service.read_task(&other.id).unwrap().status,
        AgentTaskStatus::Completed
    );
    let deleted = f
        .service
        .start(&request(&a, "delete held task"))
        .await
        .unwrap();
    let late = server.next().await;
    assert!(f.service.delete_task(&deleted.id).unwrap());
    late.text("must never revive").await;
    f.idle().await;
    assert!(f.service.read_task(&deleted.id).is_err());
    assert!(
        !f.service
            .list_tasks()
            .unwrap()
            .iter()
            .any(|t| t.id == deleted.id)
    );
}

#[tokio::test]
async fn exhausted_tool_budget_renders_one_no_tools_final_with_truthful_status() {
    let mut server = HttpFixture::new().await;
    let calls = Arc::new(AtomicUsize::new(0));
    let f = Fixture::new(&server.url, Some(successful_host(calls.clone())));
    let mut draft = draft(&["stardust_time", "stardust_list_sources"]);
    draft.max_iterations = 1;
    let a = f.service.create_assistant(&draft).unwrap();
    let queued = f.service.start(&request(&a, "bounded work")).await.unwrap();
    server
        .next()
        .await
        .calls(vec![
            call("allowed", "stardust_time", json!({})),
            call("excess", "stardust_list_sources", json!({})),
        ])
        .await;
    let final_request = server.next().await;
    assert!(final_request.body.get("tools").is_none());
    let mid = f.service.read_task(&queued.id).unwrap();
    assert_eq!(mid.tool_records.len(), 2);
    assert_eq!(mid.tool_records[1].status, AgentToolStatus::NotExecuted);
    final_request
        .text("Only one permitted tool was executed.")
        .await;
    let done = f.terminal(&queued.id).await;
    assert_eq!(done.status, AgentTaskStatus::BudgetExhausted);
    assert!(done.error.as_deref().unwrap().contains("budget_exhausted"));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(server.count.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn completed_parent_snapshot_survives_parent_deletion_and_foreign_parent_is_rejected() {
    let mut server = HttpFixture::new().await;
    let f = Fixture::new(&server.url, None);
    let a = f.assistant(&[]);
    let parent = f.service.start(&request(&a, "first prompt")).await.unwrap();
    server.next().await.text("first answer").await;
    f.idle().await;
    let mut child_request = request(&a, "follow-up");
    child_request.parent_id = Some(parent.id.clone());
    let child = f.service.start(&child_request).await.unwrap();
    assert!(f.service.delete_task(&parent.id).unwrap());
    let capture = server.next().await;
    let messages = capture.body["messages"].as_array().unwrap();
    assert_eq!(messages[1]["content"], "first prompt");
    assert_eq!(messages[2]["content"], "first answer");
    capture.text("continued").await;
    let done = f.terminal(&child.id).await;
    assert_eq!(done.parent_id, Some(parent.id));
    let other = f.assistant(&[]);
    let mut bad = request(&other, "foreign");
    bad.parent_id = Some(child.id.clone());
    let bytes = std::fs::read(f.path()).unwrap();
    assert!(f.service.start(&bad).await.is_err());
    assert_eq!(std::fs::read(f.path()).unwrap(), bytes);
    let reopened = JsonStardustAgentStore::open(f.path().parent().unwrap()).unwrap();
    assert_eq!(
        reopened.read_record(&child.id).unwrap().history,
        vec![AgentHistoryTurn {
            prompt: "first prompt".into(),
            output: "first answer".into()
        }]
    );
}

#[tokio::test]
async fn restart_interrupts_attempts_and_proposals_without_network_replay() {
    let server = HttpFixture::new().await;
    let f = Fixture::new(&server.url, None);
    let a = f.assistant(&["stardust_time"]);
    let now = chrono::Utc::now().to_rfc3339();
    let mut task = AgentTask {
        id: new_protocol_id("agent-task"),
        assistant_id: a.id.clone(),
        assistant_revision: a.revision,
        assistant: a,
        route: route(),
        tools: vec!["capability.stardust_time".into()],
        parent_id: None,
        prompt: "unfinished".into(),
        status: AgentTaskStatus::Running,
        seq: 0,
        revision: 1,
        output: "durable partial".into(),
        error: None,
        tool_records: vec![],
        created_at: now.clone(),
        updated_at: now,
    };
    for (index, status) in [AgentToolStatus::Running, AgentToolStatus::Proposed]
        .into_iter()
        .enumerate()
    {
        task.tool_records.push(AgentToolRecord {
            call_id: format!("call{index}"),
            tool: "capability.stardust_time".into(),
            arguments: "{}".into(),
            sequence: index as u64 + 1,
            status,
            output: String::new(),
        });
    }
    f.service
        .store
        .create_task(AgentTaskRecord {
            task: task.clone(),
            history: vec![],
        })
        .unwrap();
    let reopened = JsonStardustAgentStore::open(f.path().parent().unwrap()).unwrap();
    let recovered = reopened.read_task(&task.id).unwrap();
    assert_eq!(recovered.status, AgentTaskStatus::Interrupted);
    assert_eq!(recovered.output, "durable partial");
    assert_eq!(
        recovered.tool_records[0].status,
        AgentToolStatus::UnknownOutcome
    );
    assert_eq!(
        recovered.tool_records[1].status,
        AgentToolStatus::NotExecuted
    );
    assert_eq!(recovered.seq, 1);
    assert_eq!(server.count.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn disk_publication_failure_prevents_effect_and_recovers_orphan_after_restore() {
    let mut server = HttpFixture::new().await;
    let calls = Arc::new(AtomicUsize::new(0));
    let f = Fixture::new(&server.url, Some(successful_host(calls.clone())));
    let a = f.assistant(&["stardust_time"]);
    let queued = f.service.start(&request(&a, "disk failure")).await.unwrap();
    let capture = server.next().await;
    let path = f.path();
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    capture
        .calls(vec![call("must-not-execute", "stardust_time", json!({}))])
        .await;
    f.idle().await;
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(f.service.read_task(&queued.id).is_err());
    std::fs::remove_dir(&path).unwrap();
    std::fs::write(&path, bytes).unwrap();
    let recovered = f.service.read_task(&queued.id).unwrap();
    assert_eq!(recovered.status, AgentTaskStatus::Interrupted);
    assert!(recovered.tool_records.is_empty());
    let retry = f
        .service
        .start(&request(&a, "explicit retry"))
        .await
        .unwrap();
    server.next().await.text("retry success").await;
    assert_eq!(
        f.terminal(&retry.id).await.status,
        AgentTaskStatus::Completed
    );
    let reopened = JsonStardustAgentStore::open(path.parent().unwrap()).unwrap();
    assert_eq!(reopened.read_task(&queued.id).unwrap(), recovered);
}

#[test]
fn assistant_cas_atomic_failure_corruption_and_exact_temp_recovery() {
    let f = Fixture::new("http://127.0.0.1:9/v1", None);
    let a = f.assistant(&[]);
    let mut next = a.draft();
    next.name = "Changed".into();
    let saved = f.service.save_assistant(&a.id, a.revision, &next).unwrap();
    let bytes = std::fs::read(f.path()).unwrap();
    assert!(f.service.save_assistant(&a.id, a.revision, &next).is_err());
    assert!(f.service.delete_assistant(&a.id, a.revision).is_err());
    assert_eq!(std::fs::read(f.path()).unwrap(), bytes);
    std::fs::remove_file(f.path()).unwrap();
    std::fs::create_dir(f.path()).unwrap();
    assert!(
        f.service
            .save_assistant(&a.id, saved.revision, &a.draft())
            .is_err()
    );
    assert_eq!(f.service.read_assistant(&a.id).unwrap(), saved);
    std::fs::remove_dir(f.path()).unwrap();
    std::fs::write(f.path(), &bytes).unwrap();
    let root = f.path().parent().unwrap().to_path_buf();
    let owned = root.join("state.agent-save_123_1.tmp");
    let unrelated = root.join("state.unrelated.tmp");
    let malformed = root.join("state.agent-save_123_01.tmp");
    std::fs::write(&owned, b"incomplete").unwrap();
    std::fs::write(&unrelated, b"keep").unwrap();
    std::fs::write(&malformed, b"keep").unwrap();
    let store = JsonStardustAgentStore::open(&root).unwrap();
    assert!(!owned.exists());
    assert!(unrelated.exists() && malformed.exists());
    assert_eq!(store.read_assistant(&a.id).unwrap(), saved);
    assert_eq!(std::fs::read(f.path()).unwrap(), bytes);
    std::fs::write(f.path(), b"{corrupt").unwrap();
    assert!(JsonStardustAgentStore::open(&root).is_err());
    assert_eq!(std::fs::read(f.path()).unwrap(), b"{corrupt");
}

#[tokio::test]
async fn invalid_and_unsupported_admissions_are_write_and_network_free() {
    let server = HttpFixture::new().await;
    let f = Fixture::new(&server.url, None);
    let a = f.assistant(&[]);
    let bytes = std::fs::read(f.path()).unwrap();
    let mut requests = vec![];
    let mut bad = request(&a, "valid");
    bad.expected_revision = 9;
    requests.push(bad);
    let mut bad = request(&a, "valid");
    bad.route.provider = "missing".into();
    requests.push(bad);
    let mut bad = request(&a, "valid");
    bad.tools = vec!["capability.stardust_time".into()];
    requests.push(bad);
    requests.push(request(&a, " \n "));
    requests.push(request(&a, &"x".repeat(12001)));
    for bad in requests {
        assert!(f.service.start(&bad).await.is_err());
        assert_eq!(std::fs::read(f.path()).unwrap(), bytes);
    }
    let mut draft = draft(&["stardust_web_search"]);
    assert!(f.service.create_assistant(&draft).is_err());
    draft.search_route = Some(route());
    assert!(f.service.create_assistant(&draft).is_err());
    draft.tools = vec!["capability.web_search".into()];
    assert!(f.service.create_assistant(&draft).is_err());
    assert_eq!(std::fs::read(f.path()).unwrap(), bytes);
    assert_eq!(server.count.load(Ordering::SeqCst), 0);
    assert!(serde_json::from_value::<AgentStartRequest>(json!({"assistantId":a.id,"expectedRevision":1,"prompt":"x","route":route(),"tools":[],"internalPrincipal":"agent.fake"})).is_err());
}

#[tokio::test]
async fn non_success_executor_receipt_stops_without_final_model_or_automatic_replay() {
    let mut server = HttpFixture::new().await;
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let host: AgentToolHost = Arc::new(move |_| {
        let count = count.clone();
        Box::pin(async move {
            count.fetch_add(1, Ordering::SeqCst);
            Ok(json!({"status":"pending_approval","reason":"explicit grant required"}).to_string())
        })
    });
    let f = Fixture::new(&server.url, Some(host));
    let a = f.assistant(&["stardust_time"]);
    let task = f
        .service
        .start(&request(&a, "needs approval"))
        .await
        .unwrap();
    server
        .next()
        .await
        .calls(vec![call("pending", "stardust_time", json!({}))])
        .await;
    let done = f.terminal(&task.id).await;
    assert_eq!(done.status, AgentTaskStatus::PendingApproval);
    assert_eq!(
        done.tool_records[0].status,
        AgentToolStatus::PendingApproval
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(server.count.load(Ordering::SeqCst), 1);
    assert_eq!(f.service.cancel(&task.id).unwrap(), done);
}

#[tokio::test]
async fn invalid_effective_search_timeout_is_rejected_before_durable_admission() {
    let server = HttpFixture::new().await;
    let calls = Arc::new(AtomicUsize::new(0));
    let f = Fixture::new(&server.url, Some(successful_host(calls.clone())));
    let mut connection = provider("https://api.deepseek.com", "test-only-key-never-sent");
    connection.timeout_seconds = 0;
    f.config
        .lock()
        .unwrap()
        .providers
        .insert("Search".into(), connection);
    let mut search = draft(&["stardust_web_search"]);
    search.search_route = Some(AgentModelRoute {
        provider: "Search".into(),
        model: "deepseek-test".into(),
        thinking_mode: None,
    });
    let a = f.service.create_assistant(&search).unwrap();
    let bytes = std::fs::read(f.path()).unwrap();
    assert!(f.service.start(&request(&a, "search")).await.is_err());
    assert_eq!(std::fs::read(f.path()).unwrap(), bytes);
    assert_eq!(server.count.load(Ordering::SeqCst), 0);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn full_receipt_budget_still_allows_cancel_to_seal_inflight_and_proposed_calls() {
    let mut server = HttpFixture::new().await;
    let count = Arc::new(AtomicUsize::new(0));
    let counter = count.clone();
    let (tx, mut held) = mpsc::unbounded_channel();
    let overhead = json!({"ok":true,"text":""}).to_string().len();
    let receipt = json!({"ok":true,"text":"x".repeat(MAX_AGENT_RECEIPT-overhead)}).to_string();
    assert_eq!(receipt.len(), MAX_AGENT_RECEIPT);
    let host: AgentToolHost = Arc::new(move |_| {
        let counter = counter.clone();
        let tx = tx.clone();
        let receipt = receipt.clone();
        Box::pin(async move {
            if counter.fetch_add(1, Ordering::SeqCst) < 4 {
                return Ok(receipt);
            }
            let (answer, rx) = oneshot::channel();
            tx.send(answer).unwrap();
            Ok(rx.await.unwrap())
        })
    });
    let f = Fixture::new(&server.url, Some(host));
    let a = f.assistant(&["stardust_time"]);
    let task = f
        .service
        .start(&request(&a, "fill receipt budget then stop"))
        .await
        .unwrap();
    for index in 0..4 {
        server
            .next()
            .await
            .calls(vec![call(
                &format!("full{index}"),
                "stardust_time",
                json!({}),
            )])
            .await;
    }
    server
        .next()
        .await
        .calls(vec![
            call("inflight", "stardust_time", json!({})),
            call("unexecuted", "stardust_time", json!({})),
        ])
        .await;
    let answer = tokio::time::timeout(Duration::from_secs(5), held.recv())
        .await
        .unwrap()
        .unwrap();
    let cancelled = f.service.cancel(&task.id).unwrap();
    assert_eq!(cancelled.status, AgentTaskStatus::Cancelled);
    assert_eq!(
        cancelled
            .tool_records
            .iter()
            .map(|r| r.output.len())
            .sum::<usize>(),
        256 * 1024
    );
    assert_eq!(
        cancelled.tool_records[4].status,
        AgentToolStatus::UnknownOutcome
    );
    assert!(cancelled.tool_records[4].output.is_empty());
    assert_eq!(
        cancelled.tool_records[5].status,
        AgentToolStatus::NotExecuted
    );
    assert!(cancelled.tool_records[5].output.is_empty());
    let _ = answer.send("late".into());
    f.idle().await;
    assert_eq!(f.service.read_task(&task.id).unwrap(), cancelled);
    let reopened = JsonStardustAgentStore::open(f.path().parent().unwrap()).unwrap();
    assert_eq!(reopened.read_task(&task.id).unwrap(), cancelled);
    assert_eq!(count.load(Ordering::SeqCst), 5);
}

#[test]
fn full_receipt_budget_restart_seals_unknown_and_skipped_without_changing_receipts() {
    let f = Fixture::new("http://127.0.0.1:9/v1", None);
    let a = f.assistant(&["stardust_time"]);
    let now = chrono::Utc::now().to_rfc3339();
    let mut task = AgentTask {
        id: new_protocol_id("agent-task"),
        assistant_id: a.id.clone(),
        assistant_revision: a.revision,
        assistant: a,
        route: route(),
        tools: vec!["capability.stardust_time".into()],
        parent_id: None,
        prompt: "restart at full receipt budget".into(),
        status: AgentTaskStatus::Running,
        seq: 0,
        revision: 1,
        output: "saved partial".into(),
        error: None,
        tool_records: vec![],
        created_at: now.clone(),
        updated_at: now,
    };
    for index in 0..6 {
        task.tool_records.push(AgentToolRecord {
            call_id: format!("call{index}"),
            tool: "capability.stardust_time".into(),
            arguments: "{}".into(),
            sequence: index + 1,
            status: match index {
                0..=3 => AgentToolStatus::Succeeded,
                4 => AgentToolStatus::Running,
                _ => AgentToolStatus::Proposed,
            },
            output: if index < 4 {
                "x".repeat(MAX_AGENT_RECEIPT)
            } else {
                String::new()
            },
        });
    }
    f.service
        .store
        .create_task(AgentTaskRecord {
            task: task.clone(),
            history: vec![],
        })
        .unwrap();
    let reopened = JsonStardustAgentStore::open(f.path().parent().unwrap()).unwrap();
    let interrupted = reopened.read_task(&task.id).unwrap();
    assert_eq!(interrupted.status, AgentTaskStatus::Interrupted);
    assert_eq!(&interrupted.tool_records[..4], &task.tool_records[..4]);
    assert_eq!(
        interrupted.tool_records[4].status,
        AgentToolStatus::UnknownOutcome
    );
    assert_eq!(
        interrupted.tool_records[5].status,
        AgentToolStatus::NotExecuted
    );
    assert_eq!(
        interrupted
            .tool_records
            .iter()
            .map(|r| r.output.len())
            .sum::<usize>(),
        256 * 1024
    );
    let mut bad = task;
    bad.id = new_protocol_id("agent-task");
    bad.tool_records[0].call_id = " spaced ".into();
    let bytes = std::fs::read(f.path()).unwrap();
    assert!(
        reopened
            .create_task(AgentTaskRecord {
                task: bad,
                history: vec![]
            })
            .is_err()
    );
    assert_eq!(std::fs::read(f.path()).unwrap(), bytes);
}
