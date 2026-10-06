//! Chat answers that call built-in tools, against a scripted provider and a
//! host that checks each call at its effect boundary like the runtime's.
use super::tests::{request, settings, WorkbenchFixture};
use crate::domain::stardust::workbench::*;
use crate::infra::loader::config::{ProviderApiType, ProviderConfig};
use crate::service::stardust::provider_fixture::*;
use crate::service::stardust::tools::ChatToolInvocation;
use crate::AppError;
use serde_json::{json, Value};
use std::sync::{atomic::Ordering, Arc, Mutex};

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

/// A host that re-checks each call, records it and answers: the webpage tool
/// fails, every other tool returns a fixed result.
fn attach_host(fixture: &WorkbenchFixture) -> Arc<Mutex<Vec<ChatToolInvocation>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    let service = Arc::downgrade(&fixture.service);
    fixture
        .service
        .attach_tool_host(Arc::new(move |invocation: ChatToolInvocation| {
            let service = service.clone();
            let record = record.clone();
            Box::pin(async move {
                service
                    .upgrade()
                    .unwrap()
                    .validate_tool_execution(&invocation)?;
                record.lock().unwrap().push(invocation.clone());
                if invocation.tool == "capability.stardust_read_webpage" {
                    return Err(AppError::NotFound("page gone".into()));
                }
                Ok(json!({"status":"succeeded","result":{"text":"TOOL_RESULT_NOON"}}).to_string())
            })
        }))
        .unwrap();
    seen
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
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].response_id, accepted.response_ids[0]);
        assert_eq!(seen[0].assistant_id, "default");
        assert_eq!(seen[0].admitted_tools, ids(&["stardust_time"]));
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
    assert_eq!(seen.lock().unwrap().len(), 1, "a revoked call reached the host");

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
    assert_eq!(seen.lock().unwrap().len(), 1);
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
