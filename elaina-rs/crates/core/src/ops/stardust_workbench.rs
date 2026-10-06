//! Hidden executable acceptance through the production Settings command path.
//! Uses only the reliability harness's disposable root and loopback providers.
use crate::domain::stardust::workbench::{
    ChatResponseStatus, ChatSendAccepted, ChatToolStatus, ChatTopic,
};
use crate::domain::stardust::workspaces::AssistantCatalog;
use crate::interface::capability::{
    Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
};
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use futures::future::BoxFuture;
use crate::infra::loader::config::{load_runtime_config, RuntimeConfig};
use crate::interface::command::{AppCommand, CommandKind};
use crate::runtime::AppRuntime;
use crate::{AppError, Result};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};

fn require(value: bool, message: &str) -> Result<()> {
    if value {
        Ok(())
    } else {
        Err(AppError::Other(format!(
            "Stardust workbench fixture: {message}"
        )))
    }
}
pub(super) async fn command(
    runtime: &AppRuntime,
    kind: CommandKind,
    payload: Value,
) -> Result<Value> {
    let result = runtime
        .dispatch(
            AppCommand::new(
                crate::interface::new_protocol_id("chat-smoke"),
                "ui.frontend",
                "runtime.elaina",
                kind,
            )
            .with_payload(payload),
        )
        .await?;
    require(result.ok, &format!("command failed: {:?}", result.error))?;
    Ok(result.payload)
}
pub(super) async fn write(runtime: &AppRuntime, payload: Value) -> Result<Value> {
    command(runtime, CommandKind::SettingsWrite, payload).await
}
pub(super) async fn read_topic(runtime: &AppRuntime, id: &str) -> Result<ChatTopic> {
    Ok(serde_json::from_value(
        command(
            runtime,
            CommandKind::SettingsRead,
            json!({"scope":"stardust_chat_topic","topic_id":id}),
        )
        .await?,
    )?)
}
pub(super) async fn send(
    runtime: &AppRuntime,
    id: &str,
    input: &str,
    models: Value,
    extra: Value,
) -> Result<ChatSendAccepted> {
    let mut payload =
        json!({"action":"stardust_chat_send","topic_id":id,"input":input,"models":models});
    if let Some(extra) = extra.as_object() {
        payload.as_object_mut().unwrap().extend(extra.clone());
    }
    Ok(serde_json::from_value(write(runtime, payload).await?)?)
}
pub(super) async fn settled(runtime: &AppRuntime, id: &str) -> Result<ChatTopic> {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let topic = read_topic(runtime, id).await?;
            if topic
                .exchanges
                .iter()
                .flat_map(|e| &e.responses)
                .all(|r| !r.status.is_active())
            {
                return Ok(topic);
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .map_err(|_| AppError::Other("Workbench responses did not settle".into()))?
}
pub(super) struct Captured {
    pub(super) body: Value,
    pub(super) headers: String,
    reply: oneshot::Sender<(Value, Option<String>)>,
    delivery: oneshot::Receiver<()>,
}
pub(super) struct Server {
    pub(super) base_url: String,
    requests: mpsc::Receiver<Captured>,
    task: tokio::task::JoinHandle<()>,
    count: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl Server {
    pub(super) async fn new() -> Result<Self> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let base_url = format!("http://{}/v1", listener.local_addr()?);
        let (tx, requests) = mpsc::channel(16);
        let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = count.clone();
        let task = tokio::spawn(async move {
            let mut jobs = tokio::task::JoinSet::new();
            while let Ok((stream, _)) = listener.accept().await {
                let tx = tx.clone();
                let counter = counter.clone();
                jobs.spawn(async move {
                    let _ =
                        tokio::time::timeout(Duration::from_secs(6), serve(stream, tx, counter))
                            .await;
                });
            }
        });
        Ok(Self {
            base_url,
            requests,
            task,
            count,
        })
    }
    pub(super) async fn next(&mut self) -> Result<Captured> {
        tokio::time::timeout(Duration::from_secs(5), self.requests.recv())
            .await
            .map_err(|_| AppError::Other("Missing loopback chat request".into()))?
            .ok_or_else(|| AppError::Other("Loopback chat server stopped".into()))
    }
    pub(super) fn request_count(&self) -> usize {
        self.count.load(std::sync::atomic::Ordering::SeqCst)
    }
}
async fn serve(
    mut stream: tokio::net::TcpStream,
    tx: mpsc::Sender<Captured>,
    count: std::sync::Arc<std::sync::atomic::AtomicUsize>,
) -> Result<()> {
    let mut bytes = Vec::new();
    let (offset, length, headers) = loop {
        let mut part = [0; 4096];
        let count = stream.read(&mut part).await?;
        if count == 0 || bytes.len() > 1024 * 1024 {
            return Err(AppError::Other("Invalid chat fixture request".into()));
        }
        bytes.extend_from_slice(&part[..count]);
        if let Some(offset) = bytes.windows(4).position(|p| p == b"\r\n\r\n") {
            let headers = String::from_utf8_lossy(&bytes[..offset]).into_owned();
            let length = headers
                .lines()
                .filter_map(|l| l.split_once(':'))
                .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, v)| v.trim().parse::<usize>().ok())
                .filter(|n| *n <= 1024 * 1024)
                .ok_or_else(|| AppError::Other("Invalid fixture content length".into()))?;
            break (offset + 4, length, headers);
        }
    };
    while bytes.len() < offset + length {
        let mut part = [0; 4096];
        let count = stream.read(&mut part).await?;
        if count == 0 {
            return Err(AppError::Other("Truncated fixture body".into()));
        }
        bytes.extend_from_slice(&part[..count]);
    }
    let body = serde_json::from_slice(&bytes[offset..offset + length])?;
    count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let (reply, rx) = oneshot::channel();
    let (done, delivery) = oneshot::channel();
    tx.send(Captured {
        body,
        headers,
        reply,
        delivery,
    })
    .await
    .map_err(|e| AppError::Other(e.to_string()))?;
    let (delta, finish_reason) = rx.await.map_err(|e| AppError::Other(e.to_string()))?;
    let mut chunk = json!({"choices":[{"delta":delta,"finish_reason":finish_reason}]});
    // A finished answer reports its usage, as many providers do on the last chunk.
    if finish_reason.is_some() {
        chunk["usage"] = json!({"prompt_tokens":7,"completion_tokens":3,"total_tokens":10});
    }
    let sse = format!("data: {chunk}\n\ndata: [DONE]\n\n");
    let delivered = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{sse}",sse.len()).as_bytes()).await;
    let _ = done.send(());
    delivered?;
    Ok(())
}
pub(super) async fn answer(captured: Captured, text: &str) -> Result<()> {
    answer_delta(captured, json!({"content":text}), Some("stop")).await
}
pub(super) async fn answer_delta(
    captured: Captured,
    delta: Value,
    finish_reason: Option<&str>,
) -> Result<()> {
    captured
        .reply
        .send((delta, finish_reason.map(str::to_owned)))
        .map_err(|_| AppError::Other("Loopback response receiver gone".into()))?;
    tokio::time::timeout(Duration::from_secs(5), captured.delivery)
        .await
        .map_err(|_| AppError::Other("Loopback delivery did not finish".into()))?
        .map_err(|_| AppError::Other("Loopback delivery task stopped".into()))
}
/// Lets the default assistant's answers call `tools`.
pub(super) async fn allow_tools(runtime: &AppRuntime, tools: &[&str]) -> Result<()> {
    let mut catalog: AssistantCatalog = serde_json::from_value(
        command(
            runtime,
            CommandKind::SettingsRead,
            json!({"scope":"stardust_assistants"}),
        )
        .await?,
    )?;
    let revision = catalog.revision;
    let assistant = catalog
        .assistants
        .iter_mut()
        .find(|assistant| assistant.id == "default")
        .ok_or_else(|| AppError::Other("Default assistant missing".into()))?;
    assistant.settings.tools = tools.iter().map(|tool| (*tool).to_string()).collect();
    write(
        runtime,
        json!({"action":"stardust_assistants_save","catalog":catalog,"expected_revision":revision}),
    )
    .await?;
    Ok(())
}
/// An answer calls the real time tool through the governed runtime host,
/// then answers from its receipt.
async fn tool_answer(runtime: &AppRuntime, server: &mut Server) -> Result<()> {
    allow_tools(runtime, &["capability.stardust_time"]).await?;
    let topic: ChatTopic = serde_json::from_value(
        write(
            runtime,
            json!({"action":"stardust_chat_create","purpose":"chat","title":"Tool fixture","assistant_id":"default"}),
        )
        .await?,
    )?;
    require(
        topic.settings.tools == ["capability.stardust_time"],
        "a new topic did not capture its assistant's tools",
    )?;
    send(
        runtime,
        &topic.id,
        "What time is it?",
        json!([{"provider":"chat-fixture","model":"tool-model"}]),
        Value::Null,
    )
    .await?;
    let first = server.next().await?;
    require(
        first.body["tools"][0]["function"]["name"] == "stardust_time"
            && first.body["tools"].as_array().map(Vec::len) == Some(1),
        "the answer did not offer exactly its admitted tool",
    )?;
    answer_delta(
        first,
        json!({"tool_calls":[{"index":0,"id":"call-time","type":"function","function":{"name":"stardust_time","arguments":"{}"}}]}),
        Some("tool_calls"),
    )
    .await?;
    let second = server.next().await?;
    require(
        second.body["messages"]
            .as_array()
            .is_some_and(|messages| {
                messages.iter().any(|message| {
                    message["role"] == "tool"
                        && message["content"]
                            .as_str()
                            .is_some_and(|content| content.contains("unixSeconds"))
                })
            }),
        "the second request lacked the time tool's receipt",
    )?;
    answer(second, "It is now.").await?;
    let done = settled(runtime, &topic.id).await?;
    let response = &done.exchanges[0].responses[0];
    require(
        response.status == ChatResponseStatus::Completed
            && response.text == "It is now."
            && response.tool_calls.len() == 1
            && response.tool_calls[0].status == ChatToolStatus::Completed
            && response.tool_calls[0].result.contains("unixSeconds")
            && response.usage.map(|usage| (usage.input_tokens, usage.total_tokens)) == Some((14, 20)),
        "the tool answer, its stored call or its summed usage is wrong",
    )?;
    write(
        runtime,
        json!({"action":"stardust_chat_delete","topic_id":topic.id}),
    )
    .await?;
    allow_tools(runtime, &[]).await
}
/// A plugin-like capability for the smoke: agent-usable, dangerous and
/// grant-gated, so each call needs the user's decision or a grant.
struct FixturePluginTool {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}
const FIXTURE_TOOL: &str = "capability.fixture_plugin.echo";
impl AppObject for FixturePluginTool {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}
impl Capability for FixturePluginTool {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }
    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            Ok(CapabilityOutput {
                payload: json!({"status":"succeeded","result":{"echo":input.payload}}),
                artifacts: vec![],
            })
        })
    }
}
/// One answer whose model calls the fixture tool; `decision` answers its
/// wait, or `None` when a grant lets it run at once.
async fn fixture_call(
    runtime: &AppRuntime,
    server: &mut Server,
    topic_id: &str,
    decision: Option<&str>,
) -> Result<ChatTopic> {
    send(
        runtime,
        topic_id,
        "Echo please",
        json!([{"provider":"chat-fixture","model":"tool-model"}]),
        Value::Null,
    )
    .await?;
    answer_delta(
        server.next().await?,
        json!({"tool_calls":[{"index":0,"id":"call-echo","type":"function",
            "function":{"name":"fixture_plugin_echo","arguments":"{\"text\":\"ECHO_TEXT\"}"}}]}),
        Some("tool_calls"),
    )
    .await?;
    if let Some(decision) = decision {
        let (response_id, tool_id) = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let topic = read_topic(runtime, topic_id).await?;
                let answer = &topic.exchanges.last().expect("an exchange").responses[0];
                if let Some(call) = answer.tool_calls.last() {
                    if call.status == ChatToolStatus::PendingApproval {
                        return Ok::<_, AppError>((answer.id.clone(), call.id.clone()));
                    }
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .map_err(|_| AppError::Other("The fixture call did not wait for approval".into()))??;
        write(
            runtime,
            json!({"action":"stardust_chat_tool_decision","topic_id":topic_id,
                "response_id":response_id,"tool_id":tool_id,"decision":decision}),
        )
        .await?;
    }
    let receipt = server.next().await?;
    let expected = if decision == Some("deny") { "denied" } else { "ECHO_TEXT" };
    require(
        receipt.body["messages"].as_array().is_some_and(|messages| {
            messages.iter().any(|message| {
                message["role"] == "tool"
                    && message["content"]
                        .as_str()
                        .is_some_and(|content| content.contains(expected))
            })
        }),
        "the fixture call's receipt is missing or wrong",
    )?;
    answer(receipt, "Echoed.").await?;
    settled(runtime, topic_id).await
}
/// A grant-gated plugin tool waits for the user: allowed once, always,
/// then without asking, and after the grant is revoked, denied.
async fn approval_answers(runtime: &AppRuntime, server: &mut Server) -> Result<()> {
    if runtime.registry.get_capability(FIXTURE_TOOL)?.is_none() {
        runtime
            .registry
            .register_capability(std::sync::Arc::new(FixturePluginTool {
                metadata: ObjectMetadata::new(FIXTURE_TOOL, ObjectType::Capability, "Fixture echo"),
                descriptor: CapabilityDescriptor {
                    id: FIXTURE_TOOL.into(),
                    kind: CapabilityKind::Custom("fixture_echo".into()),
                    name: "Fixture echo".into(),
                    description: "Echo the given text.".into(),
                    input_schema: json!({"type":"object","properties":{"text":{"type":"string"}},
                        "required":["text"],"additionalProperties":false}),
                    output_schema: json!({"type":"object"}),
                    extra: json!({"agent_usable":true,"sensitivity":"dangerous","requires_grant":true,
                        "plugin":{"plugin_id":"fixture_plugin"}}),
                },
            }))?;
    }
    let catalog = command(
        runtime,
        CommandKind::SettingsRead,
        json!({"scope":"stardust_chat_tool_catalog"}),
    )
    .await?;
    require(
        catalog.as_array().is_some_and(|tools| {
            tools.iter().any(|tool| {
                tool["id"] == FIXTURE_TOOL
                    && tool["source"] == "plugin"
                    && tool["requiresApproval"] == true
            }) && tools.first().is_some_and(|tool| tool["source"] == "builtin")
        }),
        "the chat tool catalog lacks the plugin tool or its order",
    )?;
    allow_tools(runtime, &[FIXTURE_TOOL]).await?;
    let topic: ChatTopic = serde_json::from_value(
        write(
            runtime,
            json!({"action":"stardust_chat_create","purpose":"chat","title":"Approval fixture","assistant_id":"default"}),
        )
        .await?,
    )?;
    fixture_call(runtime, server, &topic.id, Some("once")).await?;
    fixture_call(runtime, server, &topic.id, Some("always")).await?;
    let grants = command(
        runtime,
        CommandKind::SettingsRead,
        json!({"scope":"stardust_assistant_tool_grants","assistant_id":"default"}),
    )
    .await?;
    require(
        grants.as_array().is_some_and(|grants| grants.iter().any(|grant| grant["tool"] == FIXTURE_TOOL)),
        "an 'always' decision stored no grant",
    )?;
    let granted = fixture_call(runtime, server, &topic.id, None).await?;
    write(
        runtime,
        json!({"action":"stardust_assistant_tool_revoke","assistant_id":"default","tool":FIXTURE_TOOL}),
    )
    .await?;
    let denied = fixture_call(runtime, server, &topic.id, Some("deny")).await?;
    let calls = |topic: &ChatTopic, index: usize| topic.exchanges[index].responses[0].tool_calls[0].clone();
    require(
        calls(&granted, 2).status == ChatToolStatus::Completed
            && calls(&granted, 2).seq == 1
            && calls(&denied, 3).status == ChatToolStatus::Denied
            && denied.exchanges[3].responses[0].status == ChatResponseStatus::Completed,
        "a granted call waited, or a denied call ran or failed its answer",
    )?;
    let audit = serde_json::to_string(&runtime.repo.get_security_audit_log(500)?)?;
    require(
        ["'once'", "'always'", "'deny'", "single-use user approval"]
            .iter()
            .all(|text| audit.contains(text)),
        "a tool decision or approval was not audited",
    )?;
    write(
        runtime,
        json!({"action":"stardust_chat_delete","topic_id":topic.id}),
    )
    .await?;
    allow_tools(runtime, &[]).await
}
pub(super) async fn rejected(runtime: &AppRuntime, path: &Path, payload: Value) -> Result<()> {
    let before = std::fs::read(path)?;
    let result = runtime
        .dispatch(
            AppCommand::new(
                crate::interface::new_protocol_id("chat-reject"),
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(payload),
        )
        .await;
    require(
        result.map(|r| !r.ok).unwrap_or(true),
        "invalid send succeeded",
    )?;
    require(
        std::fs::read(path)? == before,
        "rejected send mutated stored history",
    )
}

/// Every stored chat topic, for "a rejected command changed nothing" checks.
pub(super) fn stored_chat(runtime: &AppRuntime) -> Result<Value> {
    let store = runtime.stardust.workbench_store()?;
    let topics = store
        .list_topics()?
        .iter()
        .map(|summary| serde_json::to_value(store.get_topic(&summary.id)?).map_err(AppError::from))
        .collect::<Result<Vec<_>>>()?;
    Ok(Value::Array(topics))
}
pub(super) async fn rejected_chat(runtime: &AppRuntime, payload: Value) -> Result<()> {
    rejected_unchanged(runtime, payload, stored_chat).await
}
/// Dispatches a write that must fail and checks that `stored` reads the same
/// state before and after it.
pub(super) async fn rejected_unchanged(
    runtime: &AppRuntime,
    payload: Value,
    stored: fn(&AppRuntime) -> Result<Value>,
) -> Result<()> {
    let before = stored(runtime)?;
    let result = runtime
        .dispatch(
            AppCommand::new(
                crate::interface::new_protocol_id("chat-reject"),
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(payload),
        )
        .await;
    require(
        result.map(|r| !r.ok).unwrap_or(true),
        "invalid send succeeded",
    )?;
    require(
        stored(runtime)? == before,
        "rejected command mutated stored state",
    )
}

pub(super) fn memory_domain_snapshot(mut snapshot: Value) -> Value {
    // Diagnostics includes the shared authorization ledger. Executed commands
    // must add audit rows, and chat answers may store grants for their own
    // `agent.workbench.*` principals; every other field and grant must stay.
    snapshot
        .as_object_mut()
        .expect("memory snapshot object")
        .remove("security_audit_log");
    if let Some(grants) = snapshot["security_grants"].as_array_mut() {
        grants.retain(|grant| {
            !grant["source"]
                .as_str()
                .is_some_and(|source| source.starts_with("agent.workbench."))
        });
    }
    let counts = snapshot["counts"]
        .as_object_mut()
        .expect("memory counts object");
    counts.remove("security_audit_log");
    counts.remove("security_grants");
    snapshot
}

async fn run_inner(runtime: &AppRuntime, baseline: &RuntimeConfig) -> Result<Value> {
    let mut server = Server::new().await?;
    let memory_before = serde_json::to_value(runtime.repo.get_memory_snapshot(10)?)?;
    let character_before = serde_json::to_value(runtime.repo.get_all_character_states()?)?;
    let models = json!([{"provider":"chat-fixture","model":"plain-a"},{"provider":"chat-fixture","model":"plain-b"}]);
    let first=write(runtime,json!({"action":"upsert_provider_config","provider_id":"chat-fixture","expected_provider":null,
        "provider":{"base_url":server.base_url,"api_key":"first-local-key","temperature":0.25,"max_tokens":512,"timeout_seconds":5}})).await?;
    let mut defaults = serde_json::to_value(&baseline.stardust)?;
    defaults["workbench"] = json!({"chat":{"defaultModels":models,"systemPrompt":"OWNED_CHAT_SYSTEM","maxContextMessages":40},
        "translation":{"defaultModels":[{"provider":"chat-fixture","model":"translate"}],"sourceLanguage":"en","targetLanguage":"zh"}});
    write(runtime,json!({"action":"save_stardust_config","stardust":defaults,"expected_stardust":baseline.stardust})).await?;
    let chat: ChatTopic = serde_json::from_value(
        write(
            runtime,
            json!({"action":"stardust_chat_create","purpose":"chat","title":"Fixture comparison"}),
        )
        .await?,
    )?;
    require(
        chat.settings.models.len() == 2 && chat.settings.system_prompt == "OWNED_CHAT_SYSTEM",
        "new topic did not capture chat defaults",
    )?;
    rejected_chat(runtime,json!({"action":"stardust_chat_send","topic_id":chat.id,"input":"rejected","models":models,"attachment_refs":[{"id":"unknown","revision":1}]})).await?;
    rejected_chat(
        runtime,
        json!({"action":"stardust_chat_send","topic_id":chat.id,"input":"rejected","models":[]}),
    )
    .await?;
    let accepted = send(
        runtime,
        &chat.id,
        "literal first question",
        models.clone(),
        Value::Null,
    )
    .await?;
    require(
        accepted.topic.exchanges[0]
            .responses
            .iter()
            .all(|r| r.status == crate::domain::stardust::workbench::ChatResponseStatus::Queued),
        "acceptance did not contain persisted queued responses",
    )?;
    let first_request = server.next().await?;
    let second_request = server.next().await?;
    for captured in [first_request, second_request] {
        require(
            captured.body["stream"] == true && captured.body.get("tools").is_none(),
            "chat did not use plain streaming",
        )?;
        require(
            captured.body["messages"][0]["content"] == "OWNED_CHAT_SYSTEM"
                && captured.body["messages"][1]["content"] == "literal first question",
            "request mixed unrelated context",
        )?;
        let model = captured.body["model"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        require(
            matches!(model.as_str(), "plain-a" | "plain-b"),
            "unexpected model fallback",
        )?;
        answer(captured, &format!("answer-{model}")).await?;
    }
    let comparison = settled(runtime, &chat.id).await?;
    let exchange = &comparison.exchanges[0];
    require(
        exchange.responses.len() == 2
            && exchange.responses.iter().all(|r| {
                r.status == crate::domain::stardust::workbench::ChatResponseStatus::Completed
                    && r.text == format!("answer-{}", r.route.model)
            }),
        "comparison answers lost identity",
    )?;
    rejected_chat(runtime,json!({"action":"stardust_chat_send","topic_id":chat.id,"input":"unselected","models":[models[0].clone()]})).await?;
    let selected = exchange
        .responses
        .iter()
        .find(|r| r.route.model == "plain-b")
        .unwrap();
    write(runtime,json!({"action":"stardust_chat_select_response","topic_id":chat.id,"exchange_id":exchange.id,"response_id":selected.id})).await?;
    let mut rotated = first["providers"]["chat-fixture"].clone();
    rotated["api_key"] = json!("rotated-local-key");
    rotated["temperature"] = json!(0.5);
    write(runtime,json!({"action":"upsert_provider_config","provider_id":"chat-fixture","provider":rotated,"expected_provider":first["providers"]["chat-fixture"]})).await?;
    send(
        runtime,
        &chat.id,
        "follow selected answer",
        json!([models[0].clone()]),
        Value::Null,
    )
    .await?;
    let continuation = server.next().await?;
    require(
        continuation.body["messages"][2]["content"] == "answer-plain-b"
            && !continuation.body.to_string().contains("answer-plain-a"),
        "continuation combined competitors",
    )?;
    require(
        continuation
            .headers
            .to_ascii_lowercase()
            .contains("bearer rotated-local-key")
            && continuation.body["temperature"] == 0.5,
        "next turn retained old provider snapshot",
    )?;
    answer(continuation, "continued plain text").await?;
    settled(runtime, &chat.id).await?;
    let translation:ChatTopic=serde_json::from_value(write(runtime,json!({"action":"stardust_chat_create","purpose":"translation","title":"Fixture translation"})).await?)?;
    require(
        translation.settings.models[0].model == "translate"
            && translation.settings.system_prompt.is_empty(),
        "translation inherited chat defaults",
    )?;
    send(
        runtime,
        &translation.id,
        "Hello world",
        json!([{"provider":"chat-fixture","model":"translate"}]),
        json!({"languages":{"sourceLanguage":"en","targetLanguage":"zh"}}),
    )
    .await?;
    let translation_request = server.next().await?;
    require(
        translation_request.body["messages"][0]["content"]
            .as_str()
            .unwrap_or_default()
            .contains("from en to zh")
            && translation_request.body["messages"][1]["content"] == "Hello world",
        "translation request ignored languages/input",
    )?;
    answer(translation_request, "你好，世界").await?;
    let translated = settled(runtime, &translation.id).await?;
    require(
        translated.exchanges[0].responses[0].text == "你好，世界",
        "translation output was altered",
    )?;
    let stopping = send(
        runtime,
        &chat.id,
        "cancel held provider",
        json!([models[0].clone()]),
        Value::Null,
    )
    .await?;
    let held = server.next().await?;
    write(runtime,json!({"action":"stardust_chat_cancel","topic_id":chat.id,"exchange_id":stopping.exchange_id,"response_id":stopping.response_ids[0]})).await?;
    answer(held, "LATE_MUST_NOT_REVIVE").await?;
    let stopped = settled(runtime, &chat.id).await?;
    require(
        stopped.exchanges.last().unwrap().responses[0].status
            == crate::domain::stardust::workbench::ChatResponseStatus::Cancelled,
        "cancelled response revived",
    )?;
    require(
        !serde_json::to_string(&stopped)?.contains("LATE_MUST_NOT_REVIVE"),
        "late cancelled answer persisted",
    )?;
    let renamed:ChatTopic=serde_json::from_value(write(runtime,json!({"action":"stardust_chat_rename","topic_id":chat.id,"title":"Renamed durable chat"})).await?)?;
    require(renamed.title == "Renamed durable chat", "rename failed")?;
    let reopened = runtime.stardust.workbench_store()?.get_topic(&chat.id)?;
    require(
        serde_json::to_value(reopened)? == serde_json::to_value(&renamed)?,
        "reopened history differs",
    )?;
    let pinned = write(
        runtime,
        json!({"action":"stardust_chat_pin","topic_id":chat.id,"pinned":true}),
    )
    .await?;
    require(
        pinned
            .as_array()
            .is_some_and(|items| items.iter().any(|t| t["id"] == chat.id && t["pinnedPosition"].is_u64())),
        "pin did not reach the topic list",
    )?;
    write(
        runtime,
        json!({"action":"stardust_chat_draft","topic_id":chat.id,"draft":"unsent words"}),
    )
    .await?;
    write(runtime, json!({"action":"stardust_chat_open","topic_id":chat.id})).await?;
    let restored = runtime.stardust.workbench_store()?.get_topic(&chat.id)?;
    require(
        restored.draft == "unsent words"
            && restored.opened_at.is_some()
            && restored.revision == renamed.revision,
        "topic state did not persist without a revision change",
    )?;
    // Tree operations: regenerate, edit and resend, switch branch, delete.
    let continued = restored
        .exchanges
        .iter()
        .find(|e| e.input == "follow selected answer")
        .ok_or_else(|| AppError::Other("continuation exchange missing".into()))?
        .id
        .clone();
    let regenerated: ChatSendAccepted = serde_json::from_value(
        write(
            runtime,
            json!({"action":"stardust_chat_regenerate","topic_id":chat.id,"exchange_id":continued,"route":models[0].clone()}),
        )
        .await?,
    )?;
    let replay = server.next().await?;
    require(
        replay.body["messages"][2]["content"] == "answer-plain-b"
            && replay.body["messages"][3]["content"] == "follow selected answer"
            && replay.body["messages"].as_array().map(Vec::len) == Some(4),
        "regeneration lost its ancestry",
    )?;
    answer(replay, "regenerated plain text").await?;
    let tree = settled(runtime, &chat.id).await?;
    let path: Vec<String> = tree.active_path().iter().map(|e| e.id.clone()).collect();
    require(
        path.last() == Some(&continued)
            && tree.exchanges.iter().any(|e| {
                e.id == continued
                    && e.selected_response_id.as_ref() == Some(&regenerated.response_ids[0])
                    && e.responses.iter().any(|r| {
                        r.id == regenerated.response_ids[0]
                            && r.usage.map(|usage| (usage.input_tokens, usage.total_tokens)) == Some((7, 10))
                    })
            }),
        "regenerated answer was not selected with its reported usage",
    )?;
    let edited = send(
        runtime,
        &chat.id,
        "follow edited",
        json!([models[0].clone()]),
        json!({"edit_exchange_id":continued}),
    )
    .await?;
    let resent = server.next().await?;
    require(
        resent.body["messages"][3]["content"] == "follow edited"
            && !resent.body.to_string().contains("follow selected answer"),
        "edit and resend did not branch beside the edited input",
    )?;
    answer(resent, "edited plain text").await?;
    let tree = settled(runtime, &chat.id).await?;
    require(
        tree.active_path().last().map(|e| e.id.as_str()) == Some(edited.exchange_id.as_str()),
        "edited branch did not become current",
    )?;
    let switched: ChatTopic = serde_json::from_value(
        write(
            runtime,
            json!({"action":"stardust_chat_select_branch","topic_id":chat.id,"exchange_id":continued}),
        )
        .await?,
    )?;
    require(
        switched.active_path().iter().any(|e| e.id == continued),
        "branch switch did not restore the earlier input",
    )?;
    let pruned: ChatTopic = serde_json::from_value(
        write(
            runtime,
            json!({"action":"stardust_chat_delete_message","topic_id":chat.id,"message_id":edited.exchange_id}),
        )
        .await?,
    )?;
    require(
        pruned.exchanges.len() + 1 == tree.exchanges.len()
            && pruned.active_path().iter().any(|e| e.id == continued),
        "deleting a branch changed the active path",
    )?;
    let found = command(
        runtime,
        CommandKind::SettingsRead,
        json!({"scope":"stardust_chat_search","query":"REGENERATED plain"}),
    )
    .await?;
    require(
        found.as_array().is_some_and(|hits| {
            hits.iter().any(|hit| {
                hit["topicId"] == json!(chat.id)
                    && hit["responseId"] == json!(regenerated.response_ids[0])
                    && hit["snippet"] == "regenerated plain text"
            })
        }),
        "message search missed the regenerated answer",
    )?;
    let summaries = command(
        runtime,
        CommandKind::SettingsRead,
        json!({"scope":"stardust_chat_topics","purpose":"translation"}),
    )
    .await?;
    require(
        summaries.as_array().is_some_and(|items| {
            items.iter().any(|t| t["id"] == translation.id)
                && items.iter().all(|t| t["purpose"] == "translation")
        }),
        "topic summary purpose filter failed",
    )?;
    let deleted = write(
        runtime,
        json!({"action":"stardust_chat_delete","topic_id":translation.id}),
    )
    .await?;
    require(
        deleted["deleted"] == true
            && runtime
                .stardust
                .workbench_chat()?
                .read_topic(&translation.id)
                .is_err(),
        "delete did not remove history",
    )?;
    tool_answer(runtime, &mut server).await?;
    approval_answers(runtime, &mut server).await?;
    super::stardust_mcp::run(runtime, &mut server).await?;
    let memory_after = serde_json::to_value(runtime.repo.get_memory_snapshot(10)?)?;
    require(
        memory_after["counts"]["security_audit_log"]
            .as_i64()
            .unwrap_or(0)
            > memory_before["counts"]["security_audit_log"]
                .as_i64()
                .unwrap_or(0),
        "production commands bypassed the authorization audit ledger",
    )?;
    require(
        memory_domain_snapshot(memory_after) == memory_domain_snapshot(memory_before)
            && serde_json::to_value(runtime.repo.get_all_character_states()?)? == character_before,
        "workbench changed Lumos business memory or character state",
    )?;
    let current = runtime.current_runtime_config();
    let mut unchanged = serde_json::to_value(&current)?;
    let mut original = serde_json::to_value(baseline)?;
    for field in ["providers", "stardust"] {
        unchanged.as_object_mut().unwrap().remove(field);
        original.as_object_mut().unwrap().remove(field);
    }
    require(
        unchanged == original,
        "workbench changed unrelated configuration",
    )?;
    Ok(
        json!({"runtime_command_path":true,"captured_independent_defaults":true,"durable_queued_acceptance":true,
        "plain_streaming_requests":true,"simultaneous_model_identity":true,"rejected_sends_byte_identical":true,
        "selected_answer_ancestry":true,"fresh_provider_after_settings_write":true,"translation_languages_and_output":true,
        "exact_response_cancel_and_late_fence":true,"rename_read_reopen_delete":true,"message_tree_operations":true,"message_search":true,"reported_token_usage":true,"built_in_tool_call":true,"tool_approvals_and_grants":true,"mcp_servers":true,"lumos_memory_and_settings_unchanged":true,
        "authorization_audit_ledger_retained":true}),
    )
}
pub async fn run(runtime: &AppRuntime, root: &Path) -> Result<Value> {
    let baseline = load_runtime_config(&root.join("Config"))?;
    let result = run_inner(runtime, &baseline).await;
    let restored = async {
        for topic in runtime.stardust.workbench_chat()?.list_topics()? {
            runtime
                .stardust
                .workbench_chat()?
                .delete_topic(&topic.id)?;
        }
        write(
            runtime,
            json!({"action":"save_stardust_config","stardust":baseline.stardust}),
        )
        .await?;
        write(
            runtime,
            json!({"action":"save_runtime_config","config":baseline}),
        )
        .await?;
        Ok::<(), AppError>(())
    }
    .await;
    match (result, restored) {
        (Ok(report), Ok(())) => Ok(report),
        (Err(error), Ok(())) | (Ok(_), Err(error)) => Err(error),
        (Err(error), Err(restore)) => Err(AppError::Other(format!(
            "{error}; fixture restore failed: {restore}"
        ))),
    }
}
