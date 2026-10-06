//! Chat answers that call tools, against a scripted provider and a host that
//! checks each call at its effect boundary like the runtime's.
use super::tests::{request, settings, WorkbenchFixture};
use super::WorkbenchChatService;
use crate::domain::stardust::workbench::*;
use crate::infra::loader::config::{ProviderApiType, ProviderConfig};
use crate::service::stardust::provider_fixture::*;
use crate::service::stardust::tools::{
    function_names, ChatToolDecision, ChatToolHost, ChatToolInvocation, ChatToolSpec,
};
use crate::{AppError, Result};
use futures::future::BoxFuture;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::{atomic::Ordering, Arc, Mutex, Weak};

fn scripted(url: &str) -> ProviderConfig {
    ProviderConfig {
        base_url: url.into(),
        api_key: "tool-key".into(),
        api_type: ProviderApiType::OpenaiChat,
        timeout_seconds: 5,
        max_tokens: 100,
        temperature: 0.0,
        model_parameters: Default::default(),
    }
}

fn ids(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| format!("capability.{name}")).collect()
}

fn with_tools(names: &[&str]) -> ChatSettings {
    ChatSettings {
        tools: ids(names),
        ..settings(&["tool-model"])
    }
}

/// Sets the tools the default assistant allows.
fn allow(fixture: &WorkbenchFixture, names: &[&str]) {
    let mut catalog = fixture.store.assistant_catalog().unwrap().unwrap();
    let revision = catalog.revision;
    catalog.assistants[0].settings.tools = ids(names);
    fixture.store.save_assistant_catalog(catalog, revision).unwrap();
}

#[derive(Default)]
struct HostLog {
    /// Executed calls and whether each ran on a single-use approval.
    calls: Vec<(ChatToolInvocation, bool)>,
    grants: HashSet<String>,
}

/// A host like the runtime's: plugin tools need approval until granted, ids
/// naming "missing" are not installed, the webpage tool fails and every other
/// tool returns a fixed result. Each call is re-checked before it runs.
struct FakeHost {
    service: Weak<WorkbenchChatService>,
    log: Arc<Mutex<HostLog>>,
}
impl ChatToolHost for FakeHost {
    fn describe(&self, ids: &[String]) -> Result<Vec<ChatToolSpec>> {
        ids.iter()
            .zip(function_names(ids))
            .map(|(id, function)| {
                if id.contains("missing") {
                    return Err(AppError::NotFound(format!(
                        "Tool '{id}' is not available; remove it from the assistant"
                    )));
                }
                Ok(ChatToolSpec {
                    id: id.clone(),
                    schema: json!({"type":"function","function":{"name":function,
                        "description":"fixture tool","parameters":{"type":"object","properties":{}}}}),
                    function,
                    read_only: id.contains("stardust_"),
                })
            })
            .collect()
    }
    fn needs_approval(&self, invocation: &ChatToolInvocation) -> Result<bool> {
        Ok(invocation.tool.contains("plugin")
            && !self.log.lock().unwrap().grants.contains(&invocation.tool))
    }
    fn grant(&self, invocation: &ChatToolInvocation) -> Result<()> {
        self.log.lock().unwrap().grants.insert(invocation.tool.clone());
        Ok(())
    }
    fn execute(
        &self,
        invocation: ChatToolInvocation,
        approved_once: bool,
    ) -> BoxFuture<'static, Result<String>> {
        let (service, log) = (self.service.clone(), self.log.clone());
        Box::pin(async move {
            service
                .upgrade()
                .unwrap()
                .validate_tool_execution(&invocation)?;
            log.lock().unwrap().calls.push((invocation.clone(), approved_once));
            if invocation.tool == "capability.stardust_read_webpage" {
                return Err(AppError::NotFound("page gone".into()));
            }
            Ok(json!({"status":"succeeded","result":{"text":"TOOL_RESULT_NOON"}}).to_string())
        })
    }
}

fn attach_host(fixture: &WorkbenchFixture) -> Arc<Mutex<HostLog>> {
    let log = Arc::new(Mutex::new(HostLog::default()));
    fixture
        .service
        .attach_tool_host(Arc::new(FakeHost {
            service: Arc::downgrade(&fixture.service),
            log: log.clone(),
        }))
        .unwrap();
    log
}

/// Adds a usage report before the end of a scripted reply.
fn with_usage(body: Vec<u8>, prompt: u64, completion: u64) -> Vec<u8> {
    let usage = format!(
        "data: {}\n\n",
        json!({"choices":[],"usage":{"prompt_tokens":prompt,"completion_tokens":completion}})
    );
    String::from_utf8(body)
        .unwrap()
        .replace("data: [DONE]\n\n", &format!("{usage}data: [DONE]\n\n"))
        .into_bytes()
}

/// Text, then tool calls, in one reply.
fn text_then_calls(text: &str, calls: Vec<Value>) -> Vec<u8> {
    let mut body = format!(
        "data: {}\n\n",
        json!({"choices":[{"index":0,"delta":{"content":text}}]})
    )
    .into_bytes();
    body.extend(sse_calls(calls));
    body
}

fn receipt_text(request: &Captured, call_id: &str) -> String {
    request.body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|message| message["role"] == "tool" && message["tool_call_id"] == call_id)
        .and_then(|message| message["content"].as_str())
        .expect("the request lacks the call's receipt")
        .to_string()
}

fn offered(request: &Captured) -> Vec<String> {
    request.body["tools"]
        .as_array()
        .map(|tools| {
            tools
                .iter()
                .map(|tool| tool["function"]["name"].as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn answer_calls_an_admitted_tool_then_answers_from_its_receipt() {
    let mut server = HttpFixture::new().await;
    let mut fixture = WorkbenchFixture::new(&scripted(&server.url));
    allow(&fixture, &["stardust_time"]);
    let seen = attach_host(&fixture);
    let topic = fixture
        .service
        .create_topic(ChatPurpose::Chat, "tools", with_tools(&["stardust_time"]))
        .unwrap();
    let accepted = fixture
        .service
        .send(&topic.id, &request("What time is it?", &["tool-model"]), "cmd-tools")
        .await
        .unwrap();

    let first = server.next().await;
    assert_eq!(offered(&first), ["stardust_time"]);
    assert!(
        first.headers.to_ascii_lowercase().contains("authorization: bearer tool-key"),
        "the tool loop did not use the topic's provider key"
    );
    first
        .reply(
            200,
            with_usage(
                text_then_calls("Let me check.", vec![call("call-1", "stardust_time", json!({}))]),
                10,
                2,
            ),
        )
        .await;
    let second = server.next().await;
    assert!(receipt_text(&second, "call-1").contains("TOOL_RESULT_NOON"));
    assert!(
        second.body["messages"].as_array().unwrap().iter().any(|message| {
            message["role"] == "assistant"
                && message["content"] == "Let me check."
                && message["tool_calls"][0]["id"] == "call-1"
        }),
        "the text before the call left the history"
    );
    let running = fixture.service.read_topic(&topic.id).unwrap();
    let call = &running.exchanges[0].responses[0].tool_calls[0];
    assert_eq!(
        (call.status, call.name.as_str(), call.call_id.as_str()),
        (ChatToolStatus::Completed, "capability.stardust_time", "call-1")
    );
    second
        .reply(200, with_usage(sse_text("It is noon."), 20, 5))
        .await;

    let done = fixture.settled(&topic.id).await;
    let answer = &done.exchanges[0].responses[0];
    assert_eq!(answer.status, ChatResponseStatus::Completed);
    assert_eq!(answer.text, "Let me check.\n\nIt is noon.");
    assert_eq!(
        answer.usage,
        Some(ChatTokenUsage {
            input_tokens: 30,
            output_tokens: 7,
            total_tokens: 37
        }),
        "usage did not add up across requests"
    );
    assert!(answer.tool_calls[0].result.contains("TOOL_RESULT_NOON"));
    {
        let seen = &seen.lock().unwrap().calls;
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].0.response_id, accepted.response_ids[0]);
        assert_eq!(seen[0].0.assistant_id, "default");
        assert_eq!(seen[0].0.admitted_tools, ids(&["stardust_time"]));
        assert!(!seen[0].1, "a call without approval ran as approved");
    }
    fixture.idle().await;
    let tool_events: Vec<&Value> = fixture
        .observed
        .iter()
        .filter(|event| event["payload"]["event"] == "chat_tool_call")
        .collect();
    assert_eq!(tool_events.len(), 2, "a call announces its start and its result");
    assert_eq!(tool_events[0]["payload"]["tool_call"]["status"], "running");
    assert_eq!(tool_events[1]["payload"]["tool_call"]["status"], "completed");
    assert!(tool_events[1]["payload"]["revision"].as_u64().unwrap() > 1);
    assert_eq!(tool_events[1]["payload"]["workspace"], "chat");
}

#[tokio::test]
async fn failed_and_revoked_calls_go_back_to_the_model_and_unoffered_tools_fail_the_answer() {
    let mut server = HttpFixture::new().await;
    let mut fixture = WorkbenchFixture::new(&scripted(&server.url));
    allow(&fixture, &["stardust_time", "stardust_read_webpage"]);
    let seen = attach_host(&fixture);
    let topic = fixture
        .service
        .create_topic(
            ChatPurpose::Chat,
            "failures",
            with_tools(&["stardust_time", "stardust_read_webpage"]),
        )
        .unwrap();
    fixture
        .service
        .send(&topic.id, &request("Read the page", &["tool-model"]), "cmd-fail")
        .await
        .unwrap();
    server
        .next()
        .await
        .calls(vec![call(
            "call-1",
            "stardust_read_webpage",
            json!({"url":"https://example.invalid"}),
        )])
        .await;
    let second = server.next().await;
    assert!(receipt_text(&second, "call-1").contains("page gone"));
    // The assistant stops allowing the time tool before the model asks for it.
    allow(&fixture, &["stardust_read_webpage"]);
    second
        .calls(vec![call("call-2", "stardust_time", json!({}))])
        .await;
    let third = server.next().await;
    assert!(receipt_text(&third, "call-2").contains("no longer allows"));
    third.text("Neither worked.").await;

    let done = fixture.settled(&topic.id).await;
    let answer = &done.exchanges[0].responses[0];
    assert_eq!(answer.status, ChatResponseStatus::Completed);
    assert_eq!(answer.text, "Neither worked.");
    let statuses: Vec<_> = answer.tool_calls.iter().map(|call| call.status).collect();
    assert_eq!(statuses, [ChatToolStatus::Failed, ChatToolStatus::Failed]);
    assert!(answer.tool_calls[0].error.as_deref().unwrap().contains("page gone"));
    assert!(answer.tool_calls[1].error.as_deref().unwrap().contains("no longer allows"));
    assert_eq!(seen.lock().unwrap().calls.len(), 1, "a revoked call reached the host");

    fixture.idle().await;
    fixture
        .service
        .send(&topic.id, &request("Now the time", &["tool-model"]), "cmd-unoffered")
        .await
        .unwrap();
    let next = server.next().await;
    assert_eq!(offered(&next), ["stardust_read_webpage"], "a revoked tool was offered");
    next.calls(vec![call("call-3", "stardust_time", json!({}))])
        .await;
    let failed = fixture.settled(&topic.id).await;
    let answer = &failed.exchanges[1].responses[0];
    assert_eq!(answer.status, ChatResponseStatus::Failed);
    assert!(answer.error.as_deref().unwrap().contains("unadmitted"));
    assert!(answer.tool_calls.is_empty());
    assert_eq!(seen.lock().unwrap().calls.len(), 1);
}

#[tokio::test]
async fn translations_never_offer_tools_and_tool_less_providers_fail_clearly() {
    let mut server = HttpFixture::new().await;
    let mut fixture = WorkbenchFixture::new(&scripted(&server.url));
    allow(&fixture, &["stardust_time"]);
    attach_host(&fixture);
    let translation = fixture
        .service
        .create_topic(ChatPurpose::Translation, "translate", with_tools(&["stardust_time"]))
        .unwrap();
    fixture
        .service
        .send(&translation.id, &request("hello", &["tool-model"]), "cmd-translate")
        .await
        .unwrap();
    let plain = server.next().await;
    assert!(plain.body.get("tools").is_none(), "a translation offered tools");
    plain.text("你好").await;
    fixture.settled(&translation.id).await;
    fixture.idle().await;

    fixture
        .config
        .write()
        .unwrap()
        .providers
        .get_mut("selected")
        .unwrap()
        .api_type = ProviderApiType::Anthropic;
    let chat = fixture
        .service
        .create_topic(ChatPurpose::Chat, "anthropic", with_tools(&["stardust_time"]))
        .unwrap();
    fixture
        .service
        .send(&chat.id, &request("time?", &["tool-model"]), "cmd-anthropic")
        .await
        .unwrap();
    let failed = fixture.settled(&chat.id).await;
    let answer = &failed.exchanges[0].responses[0];
    assert_eq!(answer.status, ChatResponseStatus::Failed);
    assert!(answer.error.as_deref().unwrap().contains("cannot call tools"));
    assert_eq!(server.count.load(Ordering::SeqCst), 1);
}

/// Waits until the call of the last exchange's answer waits for approval.
async fn waiting_call(fixture: &mut WorkbenchFixture, topic: &str) -> (String, String) {
    let topic = fixture
        .wait_topic(topic, |topic| {
            topic.exchanges.last().is_some_and(|exchange| {
                exchange.responses[0]
                    .tool_calls
                    .last()
                    .is_some_and(|call| call.status == ChatToolStatus::PendingApproval)
            })
        })
        .await;
    let answer = &topic.exchanges.last().unwrap().responses[0];
    (answer.id.clone(), answer.tool_calls.last().unwrap().id.clone())
}

#[tokio::test]
async fn plugin_calls_wait_for_the_user_once_always_or_denied() {
    let mut server = HttpFixture::new().await;
    let mut fixture = WorkbenchFixture::new(&scripted(&server.url));
    allow(&fixture, &["plugin.echo.run"]);
    let log = attach_host(&fixture);
    let topic = fixture
        .service
        .create_topic(ChatPurpose::Chat, "approvals", with_tools(&["plugin.echo.run"]))
        .unwrap();
    let ask = |input: &'static str| request(input, &["tool-model"]);

    // Allowed once: the call runs on a single-use approval.
    fixture.service.send(&topic.id, &ask("first"), "cmd-once").await.unwrap();
    let first = server.next().await;
    assert_eq!(offered(&first), ["plugin_echo_run"], "function names must be valid");
    first.calls(vec![call("call-1", "plugin_echo_run", json!({}))]).await;
    let (answer, tool) = waiting_call(&mut fixture, &topic.id).await;
    assert!(matches!(
        fixture.service.decide_tool_call(&topic.id, "another-answer", &tool, ChatToolDecision::Once),
        Err(AppError::Conflict { .. })
    ));
    let decided = fixture
        .service
        .decide_tool_call(&topic.id, &answer, &tool, ChatToolDecision::Once)
        .unwrap();
    assert_eq!((decided.tool.as_str(), decided.assistant_id.as_str()), ("capability.plugin.echo.run", "default"));
    let next = server.next().await;
    assert!(receipt_text(&next, "call-1").contains("TOOL_RESULT_NOON"));
    next.text("Done once.").await;
    fixture.settled(&topic.id).await;
    fixture.idle().await;
    assert!(log.lock().unwrap().calls[0].1, "the call did not run on its approval");
    assert!(log.lock().unwrap().grants.is_empty());

    // Always: the grant is stored and the next call needs no decision.
    fixture.service.send(&topic.id, &ask("second"), "cmd-always").await.unwrap();
    server.next().await.calls(vec![call("call-2", "plugin_echo_run", json!({}))]).await;
    let (answer, tool) = waiting_call(&mut fixture, &topic.id).await;
    fixture
        .service
        .decide_tool_call(&topic.id, &answer, &tool, ChatToolDecision::Always)
        .unwrap();
    server.next().await.text("Done always.").await;
    fixture.settled(&topic.id).await;
    fixture.idle().await;
    fixture.service.send(&topic.id, &ask("third"), "cmd-granted").await.unwrap();
    server.next().await.calls(vec![call("call-3", "plugin_echo_run", json!({}))]).await;
    server.next().await.text("Done granted.").await;
    let granted = fixture.settled(&topic.id).await;
    fixture.idle().await;
    let approvals: Vec<bool> = log.lock().unwrap().calls.iter().map(|(_, once)| *once).collect();
    assert_eq!(approvals, [true, false, false]);
    assert_eq!(
        granted.exchanges[2].responses[0].tool_calls[0].seq,
        1,
        "a granted call waited for approval"
    );

    // Denied: the row says so and the model reads the refusal.
    log.lock().unwrap().grants.clear();
    fixture.service.send(&topic.id, &ask("fourth"), "cmd-deny").await.unwrap();
    server.next().await.calls(vec![call("call-4", "plugin_echo_run", json!({}))]).await;
    let (answer, tool) = waiting_call(&mut fixture, &topic.id).await;
    fixture
        .service
        .decide_tool_call(&topic.id, &answer, &tool, ChatToolDecision::Deny)
        .unwrap();
    let last = server.next().await;
    assert!(receipt_text(&last, "call-4").contains("denied"));
    last.text("I was not allowed.").await;
    let denied = fixture.settled(&topic.id).await;
    let answer = &denied.exchanges[3].responses[0];
    assert_eq!(answer.status, ChatResponseStatus::Completed);
    assert_eq!(answer.tool_calls[0].status, ChatToolStatus::Denied);
    assert_eq!(log.lock().unwrap().calls.len(), 3, "a denied call ran");
    fixture.idle().await;
    let statuses: Vec<String> = fixture
        .observed
        .iter()
        .filter(|event| event["payload"]["event"] == "chat_tool_call")
        .map(|event| event["payload"]["tool_call"]["status"].as_str().unwrap().to_string())
        .collect();
    assert!(statuses.iter().filter(|status| *status == "pending_approval").count() == 3);
    assert!(statuses.contains(&"denied".to_string()));
}

#[tokio::test]
async fn stopping_a_waiting_answer_ends_the_wait_and_missing_tools_refuse_to_start() {
    let mut server = HttpFixture::new().await;
    let mut fixture = WorkbenchFixture::new(&scripted(&server.url));
    allow(&fixture, &["plugin.echo.run", "plugin.missing.tool"]);
    let log = attach_host(&fixture);
    let topic = fixture
        .service
        .create_topic(ChatPurpose::Chat, "stop", with_tools(&["plugin.echo.run"]))
        .unwrap();
    let accepted = fixture
        .service
        .send(&topic.id, &request("wait", &["tool-model"]), "cmd-stop")
        .await
        .unwrap();
    server.next().await.calls(vec![call("call-1", "plugin_echo_run", json!({}))]).await;
    let (answer, tool) = waiting_call(&mut fixture, &topic.id).await;
    fixture
        .service
        .cancel(&topic.id, &accepted.exchange_id, Some(&answer))
        .unwrap();
    let stopped = fixture.settled(&topic.id).await;
    fixture.idle().await;
    let answer_row = &stopped.exchanges[0].responses[0];
    assert_eq!(answer_row.status, ChatResponseStatus::Cancelled);
    assert_eq!(answer_row.tool_calls[0].status, ChatToolStatus::Cancelled);
    assert!(matches!(
        fixture.service.decide_tool_call(&topic.id, &answer, &tool, ChatToolDecision::Once),
        Err(AppError::Conflict { .. })
    ));
    assert!(log.lock().unwrap().calls.is_empty());

    let missing = fixture
        .service
        .create_topic(ChatPurpose::Chat, "missing", with_tools(&["plugin.missing.tool"]))
        .unwrap();
    let refused = fixture
        .service
        .send(&missing.id, &request("hi", &["tool-model"]), "cmd-missing")
        .await;
    assert!(matches!(refused, Err(AppError::NotFound(message)) if message.contains("not available")));
    assert_eq!(server.count.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_turn_narrows_the_tools_and_its_regeneration_repeats_the_choice() {
    let mut server = HttpFixture::new().await;
    let mut fixture = WorkbenchFixture::new(&scripted(&server.url));
    allow(&fixture, &["stardust_time", "stardust_read_webpage"]);
    attach_host(&fixture);
    let topic = fixture
        .service
        .create_topic(
            ChatPurpose::Chat,
            "choice",
            with_tools(&["stardust_time", "stardust_read_webpage"]),
        )
        .unwrap();
    let mut narrowed = request("time only", &["tool-model"]);
    narrowed.tools = Some(ids(&["stardust_time"]));
    let accepted = fixture
        .service
        .send(&topic.id, &narrowed, "cmd-narrow")
        .await
        .unwrap();
    let first = server.next().await;
    assert_eq!(offered(&first), ["stardust_time"], "the turn offered unchosen tools");
    first.text("No tool needed.").await;
    let done = fixture.settled(&topic.id).await;
    assert_eq!(done.exchanges[0].tools, Some(ids(&["stardust_time"])));
    fixture.idle().await;

    let route = ChatModelRoute {
        provider: "selected".into(),
        model: "tool-model".into(),
        thinking_mode: None,
    };
    fixture
        .service
        .regenerate(&topic.id, &accepted.exchange_id, &route, "cmd-again")
        .await
        .unwrap();
    let again = server.next().await;
    assert_eq!(offered(&again), ["stardust_time"], "a regeneration forgot the turn's choice");
    again.text("Still no tool.").await;
    fixture.settled(&topic.id).await;
    fixture.idle().await;

    let mut plain = request("no tools", &["tool-model"]);
    plain.tools = Some(vec![]);
    fixture.service.send(&topic.id, &plain, "cmd-plain").await.unwrap();
    let bare = server.next().await;
    assert!(bare.body.get("tools").is_none(), "an empty choice offered tools");
    bare.text("Plain.").await;
    let stored = fixture.settled(&topic.id).await;
    assert_eq!(stored.exchanges.last().unwrap().tools, Some(vec![]));
    fixture.idle().await;

    for choice in [
        ids(&["stardust_web_search"]),
        ids(&["stardust_time", "stardust_time"]),
    ] {
        let mut refused = request("refused", &["tool-model"]);
        refused.tools = Some(choice);
        assert!(matches!(
            fixture.service.send(&topic.id, &refused, "cmd-refused").await,
            Err(AppError::Parse(_))
        ));
    }
    let translation = fixture
        .service
        .create_topic(ChatPurpose::Translation, "t", with_tools(&["stardust_time"]))
        .unwrap();
    let mut translated = request("hello", &["tool-model"]);
    translated.tools = Some(ids(&["stardust_time"]));
    assert!(matches!(
        fixture.service.send(&translation.id, &translated, "cmd-t").await,
        Err(AppError::Parse(message)) if message.contains("chat topics")
    ));
    assert_eq!(server.count.load(Ordering::SeqCst), 3);
}
