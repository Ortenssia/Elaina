use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

async fn server(
    responses: Vec<String>,
) -> (OpenAiCompatClient, tokio::task::JoinHandle<Vec<Value>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let mut bodies = Vec::new();
        for body in responses {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let n = socket.read(&mut buffer).await.unwrap();
                assert!(n > 0);
                bytes.extend_from_slice(&buffer[..n]);
                if let Some(end) = bytes.windows(4).position(|v| v == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&bytes[..end]);
                    let len = headers
                        .lines()
                        .find_map(|line| {
                            line.split_once(':')
                                .filter(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                                .and_then(|(_, v)| v.trim().parse::<usize>().ok())
                        })
                        .unwrap();
                    if bytes.len() >= end + 4 + len {
                        bodies
                            .push(serde_json::from_slice(&bytes[end + 4..end + 4 + len]).unwrap());
                        break;
                    }
                }
            }
            let header=format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len());
            socket.write_all(header.as_bytes()).await.unwrap();
            socket.write_all(body.as_bytes()).await.unwrap();
        }
        bodies
    });
    (
        OpenAiCompatClient::new(url, "test-key".into(), 5, 256, 0.1),
        task,
    )
}
fn route() -> ModelRoute {
    ModelRoute {
        provider: "chosen".into(),
        model: "explicit-model".into(),
        thinking_mode: Some("disabled".into()),
        streaming_tools: false,
    }
}
fn tools() -> Vec<Value> {
    vec![
        json!({"type":"function","function":{"name":"capability.stardust_time","description":"time","parameters":{"type":"object","properties":{}}}}),
    ]
}
fn tool_body(calls: Vec<Value>) -> String {
    format!(
        "data: {}\n\ndata: [DONE]\n\n",
        json!({"choices":[{"index":0,"delta":{"tool_calls":calls},"finish_reason":"tool_calls"}]})
    )
}
fn call(index: usize, id: &str, args: &str) -> Value {
    json!({"index":index,"id":id,"type":"function","function":{"name":"capability.stardust_time","arguments":args}})
}
fn final_body(text: &str) -> String {
    format!(
        "data: {}\n\ndata: [DONE]\n\n",
        json!({"choices":[{"index":0,"delta":{"content":text},"finish_reason":"stop"}]})
    )
}
fn messages() -> Vec<Value> {
    vec![json!({"role":"user","content":"  literal question\n"})]
}
fn event_name(event: &ExplicitAgentEvent) -> &'static str {
    match event {
        ExplicitAgentEvent::Content { .. } => "content",
        ExplicitAgentEvent::Proposal { .. } => "proposal",
        ExplicitAgentEvent::Attempt { .. } => "attempt",
        ExplicitAgentEvent::Receipt { .. } => "receipt",
        ExplicitAgentEvent::Usage { .. } => "usage",
    }
}

fn assert_unique_wire_receipts(history: &[Value], original_ids: &[&str]) -> Vec<String> {
    let calls = history
        .iter()
        .filter_map(|entry| entry["tool_calls"].as_array())
        .flatten()
        .map(|call| call["id"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(calls.len(), original_ids.len());
    assert_eq!(
        calls.iter().collect::<HashSet<_>>().len(),
        calls.len(),
        "Transport call IDs must be globally unique"
    );
    let receipts = history
        .iter()
        .filter(|entry| entry["role"] == "tool")
        .collect::<Vec<_>>();
    assert_eq!(receipts.len(), calls.len());
    for ((receipt, wire_id), original_id) in receipts.iter().zip(&calls).zip(original_ids) {
        assert_eq!(receipt["tool_call_id"].as_str(), Some(wire_id.as_str()));
        let content: Value = serde_json::from_str(receipt["content"].as_str().unwrap()).unwrap();
        assert_eq!(
            content["call_id"].as_str(),
            Some(*original_id),
            "Executor provenance must retain the original call ID"
        );
    }
    calls
}

#[test]
fn transport_aliases_avoid_all_original_ids_and_preserve_canonical_history() {
    let receipt = |id| {
        ToolReceipt::new(id, "capability.stardust_time", 1, &Ok("ok".into())).to_tool_message()
    };
    let canonical = vec![
        json!({"role":"user","content":"  literal question\n"}),
        json!({"role":"assistant","content":"","tool_calls":[call(0,"a","{}")]}),
        receipt("a"),
        json!({"role":"assistant","content":"","tool_calls":[call(0,"a","{}"),call(1,"future","{}")]}),
        receipt("a"),
        receipt("future"),
        json!({"role":"assistant","content":"","tool_calls":[call(0,"a","{}")]}),
        receipt("a"),
    ];
    let saved = canonical.clone();
    let mut candidates = ["a", "future", "wire_one", "wire_one", "wire_two"].into_iter();
    let transport =
        transport_native_history_with_alias(&canonical, || candidates.next().unwrap().into())
            .unwrap();
    assert_eq!(
        assert_unique_wire_receipts(&transport, &["a", "a", "future", "a"]),
        ["a", "wire_one", "future", "wire_two"]
    );
    assert_eq!(canonical, saved);
    assert_eq!(transport[0], canonical[0]);

    for invalid in [
        vec![receipt("a")],
        vec![json!({"role":"assistant","tool_calls":[call(0,"a","{}")]})],
        vec![
            json!({"role":"user","tool_calls":[call(0,"a","{}")]}),
            receipt("a"),
        ],
        vec![json!({"role":"assistant","tool_calls":[call(0,"a","{}"),call(1,"a","{}")]})],
    ] {
        assert!(transport_native_history(&invalid).is_err());
    }
    assert!(transport_native_history_with_alias(&canonical, || "a".into()).is_err());
    assert!(transport_native_history_with_alias(&canonical, || "bad\nid".into()).is_err());
}

#[tokio::test]
async fn explicit_route_uses_actual_two_requests_and_durable_order() {
    let (client, http) = server(vec![
        tool_body(vec![call(0, "one", "{}")]),
        final_body("final answer"),
    ])
    .await;
    let order = Arc::new(Mutex::new(Vec::<String>::new()));
    let observed = order.clone();
    let journal = move |event: ExplicitAgentEvent| {
        observed.lock().unwrap().push(event_name(&event).into());
        Ok(())
    };
    let dispatched = order.clone();
    let dispatch = move |id: &str, name: &str, args: &str| {
        assert_eq!((id, name, args), ("one", "capability.stardust_time", "{}"));
        dispatched.lock().unwrap().push("effect".into());
        Box::pin(async { Ok(r#"{"ok":true,"utc":"2026-10-02T00:00:00Z"}"#.into()) })
            as BoxFuture<'static, Result<String>>
    };
    let mut runtime = AgentRuntime::new(4, None, None, &[]);
    let mut transcript = messages();
    let result = runtime
        .run_explicit_streaming(
            &client,
            &route(),
            "  owned assistant prompt\n",
            &mut transcript,
            Some(&tools()),
            &dispatch,
            &journal,
            &ExplicitAgentCancellation::new(),
            &ExplicitAgentLimits::default(),
        )
        .await
        .unwrap();
    assert!(result.completed);
    assert_eq!(result.model_requests, 2);
    assert_eq!(result.executed_tool_calls, 1);
    assert_eq!(
        *order.lock().unwrap(),
        ["proposal", "attempt", "effect", "receipt", "content"]
    );
    let bodies = http.await.unwrap();
    assert_eq!(bodies.len(), 2);
    assert_eq!(bodies[0]["model"], "explicit-model");
    assert_eq!(
        bodies[0]["messages"][0]["content"],
        "  owned assistant prompt\n"
    );
    assert_eq!(bodies[0]["messages"][1]["content"], "  literal question\n");
    assert_eq!(transcript.last().unwrap()["content"], "final answer");
    assert!(bodies[1]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v["role"] == "tool"));
}

#[tokio::test]
async fn each_failed_journal_boundary_stops_without_effect_replay_or_next_model() {
    for failure in ["proposal", "attempt", "receipt"] {
        let (client, http) = server(vec![tool_body(vec![call(0, "one", "{}")])]).await;
        let effects = Arc::new(AtomicUsize::new(0));
        let counted = effects.clone();
        let dispatch = move |_: &str, _: &str, _: &str| {
            counted.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { Ok("ok".into()) }) as BoxFuture<'static, Result<String>>
        };
        let seen = Arc::new(Mutex::new(Vec::new()));
        let saved = seen.clone();
        let journal = move |event: ExplicitAgentEvent| {
            let phase = event_name(&event);
            saved.lock().unwrap().push(phase);
            if phase == failure {
                Err(AppError::Database("induced write failure".into()))
            } else {
                Ok(())
            }
        };
        let mut runtime = AgentRuntime::new(4, None, None, &[]);
        let error = runtime
            .run_explicit_streaming(
                &client,
                &route(),
                "owned",
                &mut messages(),
                Some(&tools()),
                &dispatch,
                &journal,
                &ExplicitAgentCancellation::new(),
                &ExplicitAgentLimits::default(),
            )
            .await
            .unwrap_err();
        assert!(error.to_string().contains("induced write failure"));
        assert_eq!(runtime.model_requests(), 1);
        assert_eq!(
            effects.load(Ordering::SeqCst),
            usize::from(failure == "receipt")
        );
        assert_eq!(http.await.unwrap().len(), 1);
        assert_eq!(seen.lock().unwrap().last().copied(), Some(failure));
    }
}

#[tokio::test]
async fn every_executor_non_success_seals_remaining_batch_without_final_model() {
    for status in [
        "failed",
        "needs_input",
        "pending_approval",
        "unknown_outcome",
        "not_executed",
    ] {
        let (client, http) = server(vec![tool_body(vec![
            call(0, "one", "{}"),
            call(1, "two", "{}"),
        ])])
        .await;
        let effects = Arc::new(AtomicUsize::new(0));
        let counted = effects.clone();
        let output = json!({"status":status}).to_string();
        let dispatch = move |_: &str, _: &str, _: &str| {
            counted.fetch_add(1, Ordering::SeqCst);
            let output = output.clone();
            Box::pin(async move { Ok(output) }) as BoxFuture<'static, Result<String>>
        };
        let receipts = Arc::new(Mutex::new(Vec::new()));
        let saved = receipts.clone();
        let journal = move |event| {
            if let ExplicitAgentEvent::Receipt { receipt } = event {
                saved.lock().unwrap().push(receipt);
            }
            Ok(())
        };
        let mut runtime = AgentRuntime::new(4, None, None, &[]);
        let outcome = runtime
            .run_explicit_streaming(
                &client,
                &route(),
                "owned",
                &mut messages(),
                Some(&tools()),
                &dispatch,
                &journal,
                &ExplicitAgentCancellation::new(),
                &ExplicitAgentLimits::default(),
            )
            .await
            .unwrap();
        assert!(!outcome.completed);
        assert_eq!(outcome.stop_reason.as_deref(), Some(status));
        assert_eq!(effects.load(Ordering::SeqCst), 1);
        let records = receipts.lock().unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[1].status, ToolStatus::NotExecuted);
        assert_eq!(http.await.unwrap().len(), 1);
    }
}

#[tokio::test]
async fn delivered_identical_id_is_cached_while_conflicting_reuse_rejects_before_effect() {
    for second_args in ["{}", r#"{"different":true}"#] {
        let mut responses = vec![
            tool_body(vec![call(0, "same", "{}")]),
            tool_body(vec![call(0, "same", second_args)]),
        ];
        if second_args == "{}" {
            responses.push(final_body("cached answer"));
        }
        let (client, http) = server(responses).await;
        let effects = Arc::new(AtomicUsize::new(0));
        let counted = effects.clone();
        let dispatch = move |_: &str, _: &str, _: &str| {
            counted.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { Ok("ok".into()) }) as BoxFuture<'static, Result<String>>
        };
        let proposals = Arc::new(AtomicUsize::new(0));
        let saved = proposals.clone();
        let receipts = Arc::new(AtomicUsize::new(0));
        let received = receipts.clone();
        let journal = move |event| {
            if matches!(event, ExplicitAgentEvent::Proposal { .. }) {
                saved.fetch_add(1, Ordering::SeqCst);
            }
            if matches!(event, ExplicitAgentEvent::Receipt { .. }) {
                received.fetch_add(1, Ordering::SeqCst);
            }
            Ok(())
        };
        let mut runtime = AgentRuntime::new(4, None, None, &[]);
        let mut transcript = messages();
        let outcome = runtime
            .run_explicit_streaming(
                &client,
                &route(),
                "owned",
                &mut transcript,
                Some(&tools()),
                &dispatch,
                &journal,
                &ExplicitAgentCancellation::new(),
                &ExplicitAgentLimits::default(),
            )
            .await;
        assert_eq!(effects.load(Ordering::SeqCst), 1);
        assert_eq!(proposals.load(Ordering::SeqCst), 1);
        assert_eq!(receipts.load(Ordering::SeqCst), 1);
        if second_args == "{}" {
            assert!(outcome.unwrap().completed);
            let bodies = http.await.unwrap();
            assert_eq!(bodies.len(), 3);
            let ids = assert_unique_wire_receipts(
                bodies[2]["messages"].as_array().unwrap(),
                &["same", "same"],
            );
            assert_eq!(ids[0], "same");
            assert_ne!(ids[1], "same");
            let canonical = transcript
                .iter()
                .filter_map(|entry| entry["tool_calls"].as_array())
                .flatten()
                .map(|call| call["id"].as_str().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(canonical, ["same", "same"]);
        } else {
            assert!(outcome.unwrap_err().to_string().contains("Conflicting"));
            assert_eq!(http.await.unwrap().len(), 2);
        }
    }
}

#[tokio::test]
async fn malformed_ambiguous_or_unadmitted_batches_never_reach_proposal() {
    let mut unknown = call(0, "one", "{}");
    unknown["function"]["name"] = json!("capability.agent_memory");
    for batch in [
        vec![call(0, "one", "{}"), call(1, "one", "{}")],
        vec![call(0, "one", "[]")],
        vec![unknown],
    ] {
        let (client, http) = server(vec![tool_body(batch)]).await;
        let count = Arc::new(AtomicUsize::new(0));
        let saved = count.clone();
        let journal = move |_: ExplicitAgentEvent| {
            saved.fetch_add(1, Ordering::SeqCst);
            Ok(())
        };
        let dispatch = |_: &str, _: &str, _: &str| -> BoxFuture<'static, Result<String>> {
            panic!("invalid batch dispatched")
        };
        assert!(AgentRuntime::new(4, None, None, &[])
            .run_explicit_streaming(
                &client,
                &route(),
                "owned",
                &mut messages(),
                Some(&tools()),
                &dispatch,
                &journal,
                &ExplicitAgentCancellation::new(),
                &ExplicitAgentLimits::default()
            )
            .await
            .is_err());
        assert_eq!(count.load(Ordering::SeqCst), 0);
        http.await.unwrap();
    }
}

#[tokio::test]
async fn budget_allows_exactly_one_final_request_without_tools() {
    let (client, http) = server(vec![
        tool_body(vec![call(0, "one", "{}"), call(1, "two", "{}")]),
        final_body("bounded answer"),
    ])
    .await;
    let effects = Arc::new(AtomicUsize::new(0));
    let counted = effects.clone();
    let dispatch = move |_: &str, _: &str, _: &str| {
        counted.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok("ok".into()) }) as BoxFuture<'static, Result<String>>
    };
    let receipts = Arc::new(Mutex::new(Vec::new()));
    let saved = receipts.clone();
    let journal = move |event| {
        if let ExplicitAgentEvent::Receipt { receipt } = event {
            saved.lock().unwrap().push(receipt);
        }
        Ok(())
    };
    let outcome = AgentRuntime::new(1, None, None, &[])
        .run_explicit_streaming(
            &client,
            &route(),
            "owned",
            &mut messages(),
            Some(&tools()),
            &dispatch,
            &journal,
            &ExplicitAgentCancellation::new(),
            &ExplicitAgentLimits::default(),
        )
        .await
        .unwrap();
    assert!(outcome.completed);
    assert_eq!(outcome.stop_reason.as_deref(), Some("budget_exhausted"));
    assert_eq!(effects.load(Ordering::SeqCst), 1);
    assert_eq!(receipts.lock().unwrap()[1].status, ToolStatus::NotExecuted);
    let bodies = http.await.unwrap();
    assert_eq!(bodies.len(), 2);
    assert!(bodies[1].get("tools").is_none());
}

#[tokio::test]
async fn repeated_cached_id_after_last_budget_slot_keeps_native_result_pairing() {
    let (client, http) = server(vec![
        tool_body(vec![call(0, "a", "{}")]),
        tool_body(vec![call(0, "b", "{}"), call(1, "a", "{}")]),
        final_body("bounded cached answer"),
    ])
    .await;
    let effects = Arc::new(Mutex::new(Vec::<String>::new()));
    let executed = effects.clone();
    let dispatch = move |id: &str, _: &str, _: &str| {
        executed.lock().unwrap().push(id.into());
        Box::pin(async { Ok("actual result".into()) }) as BoxFuture<'static, Result<String>>
    };
    let proposals = Arc::new(Mutex::new(Vec::<String>::new()));
    let proposed = proposals.clone();
    let receipts = Arc::new(Mutex::new(Vec::<String>::new()));
    let received = receipts.clone();
    let journal = move |event| {
        match event {
            ExplicitAgentEvent::Proposal { calls } => proposed
                .lock()
                .unwrap()
                .extend(calls.into_iter().map(|c| c.call_id)),
            ExplicitAgentEvent::Receipt { receipt } => {
                received.lock().unwrap().push(receipt.call_id)
            }
            _ => {}
        }
        Ok(())
    };
    let mut canonical = messages();
    let outcome = AgentRuntime::new(2, None, None, &[])
        .run_explicit_streaming(
            &client,
            &route(),
            "owned",
            &mut canonical,
            Some(&tools()),
            &dispatch,
            &journal,
            &ExplicitAgentCancellation::new(),
            &ExplicitAgentLimits::default(),
        )
        .await
        .unwrap();
    assert!(outcome.completed);
    assert_eq!(outcome.stop_reason.as_deref(), Some("budget_exhausted"));
    assert_eq!(outcome.model_requests, 3);
    assert_eq!(outcome.executed_tool_calls, 2);
    assert_eq!(*effects.lock().unwrap(), ["a", "b"]);
    assert_eq!(*proposals.lock().unwrap(), ["a", "b"]);
    assert_eq!(*receipts.lock().unwrap(), ["a", "b"]);
    let bodies = http.await.unwrap();
    assert_eq!(bodies.len(), 3);
    assert!(bodies[2].get("tools").is_none());
    let transcript = bodies[2]["messages"].as_array().unwrap();
    let wire_ids = assert_unique_wire_receipts(transcript, &["a", "b", "a"]);
    assert_eq!(&wire_ids[..2], ["a", "b"]);
    assert_ne!(wire_ids[2], "a");
    let original_ids = canonical
        .iter()
        .filter_map(|entry| entry["tool_calls"].as_array())
        .flatten()
        .map(|call| call["id"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(original_ids, ["a", "b", "a"]);
    for (index, entry) in transcript
        .iter()
        .enumerate()
        .filter(|(_, v)| v["tool_calls"].is_array())
    {
        let results = transcript[index + 1..]
            .iter()
            .take_while(|v| v["role"] == "tool")
            .map(|v| v["tool_call_id"].as_str().unwrap())
            .collect::<Vec<_>>();
        let calls = entry["tool_calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["id"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            results, calls,
            "Every proposed native call needs its paired result in the actual final HTTP request"
        );
    }
}

#[tokio::test]
async fn bounded_stream_fragments_fail_before_allocating_complete_proposal() {
    for event in [
        ChatStreamEvent::ContentDelta {
            choice_index: 0,
            text: "x".repeat(65 * 1024),
        },
        ChatStreamEvent::ReasoningDelta {
            choice_index: 0,
            text: "x".repeat(129 * 1024),
        },
        ChatStreamEvent::ToolCallDelta {
            choice_index: 0,
            tool_index: 0,
            id: Some("x".repeat(129)),
            name: None,
            arguments: None,
        },
        ChatStreamEvent::ToolCallDelta {
            choice_index: 0,
            tool_index: 16,
            id: Some("id".into()),
            name: None,
            arguments: None,
        },
        ChatStreamEvent::ToolCallDelta {
            choice_index: 0,
            tool_index: 0,
            id: None,
            name: None,
            arguments: Some("x".repeat(17 * 1024)),
        },
    ] {
        let mut stream = bounded_events(
            Box::pin(futures::stream::iter(vec![Ok(event)])),
            ExplicitAgentLimits::default(),
            Arc::new(Mutex::new(StreamUsage::default())),
        );
        assert!(stream.next().await.unwrap().is_err());
    }
    let limits = ExplicitAgentLimits::default();
    assert!(check_transcript(
        "owned",
        &[json!({"role":"user","content":"x".repeat(limits.max_transcript_bytes)})],
        None,
        limits.max_transcript_bytes
    )
    .is_err());
}

#[tokio::test]
async fn oversized_executor_receipt_preserves_unknown_effect_and_stops() {
    let (client, http) = server(vec![tool_body(vec![call(0, "one", "{}")])]).await;
    let dispatch = |_: &str, _: &str, _: &str| {
        Box::pin(async { Ok("x".repeat(65 * 1024)) }) as BoxFuture<'static, Result<String>>
    };
    let receipts = Arc::new(Mutex::new(Vec::new()));
    let saved = receipts.clone();
    let journal = move |event| {
        if let ExplicitAgentEvent::Receipt { receipt } = event {
            saved.lock().unwrap().push(receipt);
        }
        Ok(())
    };
    let outcome = AgentRuntime::new(4, None, None, &[])
        .run_explicit_streaming(
            &client,
            &route(),
            "owned",
            &mut messages(),
            Some(&tools()),
            &dispatch,
            &journal,
            &ExplicitAgentCancellation::new(),
            &ExplicitAgentLimits::default(),
        )
        .await
        .unwrap();
    assert_eq!(outcome.stop_reason.as_deref(), Some("unknown_outcome"));
    assert_eq!(
        receipts.lock().unwrap()[0].status,
        ToolStatus::UnknownOutcome
    );
    http.await.unwrap();
}

#[test]
fn aggregate_receipt_budget_includes_short_unknown_and_skipped_records() {
    let mut budget = ReceiptBudget {
        used: 0,
        per: 100,
        total: 110,
    };
    let mut first = ToolReceipt::new("first", "tool", 1, &Ok("a".repeat(100)));
    budget.retain(&mut first, true);
    assert_eq!(first.status, ToolStatus::Succeeded);
    let mut second = ToolReceipt::new("second", "tool", 2, &Ok("b".repeat(100)));
    budget.retain(&mut second, true);
    assert_eq!(second.status, ToolStatus::UnknownOutcome);
    assert_eq!(second.content.len(), 10);
    let mut skipped = ToolReceipt::skipped("last", "tool", 3, "not executed");
    budget.retain(&mut skipped, false);
    assert_eq!(skipped.status, ToolStatus::NotExecuted);
    assert!(skipped.content.is_empty());
    assert_eq!(budget.used, 110);
}

#[tokio::test]
async fn failed_content_checkpoint_is_never_retried_on_terminal_flush() {
    let (client, http) = server(vec![final_body(&"a".repeat(9000))]).await;
    let callbacks = Arc::new(AtomicUsize::new(0));
    let saved = callbacks.clone();
    let journal = move |event| {
        assert!(matches!(event, ExplicitAgentEvent::Content { .. }));
        saved.fetch_add(1, Ordering::SeqCst);
        Err(AppError::Database("content checkpoint failed".into()))
    };
    let dispatch =
        |_: &str, _: &str, _: &str| -> BoxFuture<'static, Result<String>> { panic!("no tools") };
    let error = AgentRuntime::new(4, None, None, &[])
        .run_explicit_streaming(
            &client,
            &route(),
            "owned",
            &mut messages(),
            None,
            &dispatch,
            &journal,
            &ExplicitAgentCancellation::new(),
            &ExplicitAgentLimits::default(),
        )
        .await
        .unwrap_err();
    assert!(error.to_string().contains("content checkpoint failed"));
    assert_eq!(callbacks.load(Ordering::SeqCst), 1);
    http.await.unwrap();
}

#[tokio::test]
async fn cancellation_drops_stalled_tool_future_and_retains_unknown_receipt() {
    let (client, http) = server(vec![tool_body(vec![call(0, "one", "{}")])]).await;
    let entered = Arc::new(tokio::sync::Notify::new());
    let tool_entered = entered.clone();
    let dispatch = move |_: &str, _: &str, _: &str| {
        let entered = tool_entered.clone();
        Box::pin(async move {
            entered.notify_one();
            futures::future::pending::<Result<String>>().await
        }) as BoxFuture<'static, Result<String>>
    };
    let receipts = Arc::new(Mutex::new(Vec::new()));
    let saved = receipts.clone();
    let journal = move |event| {
        if let ExplicitAgentEvent::Receipt { receipt } = event {
            saved.lock().unwrap().push(receipt);
        }
        Ok(())
    };
    let cancellation = ExplicitAgentCancellation::new();
    let token = cancellation.clone();
    let execution = tokio::spawn(async move {
        AgentRuntime::new(4, None, None, &[])
            .run_explicit_streaming(
                &client,
                &route(),
                "owned",
                &mut messages(),
                Some(&tools()),
                &dispatch,
                &journal,
                &token,
                &ExplicitAgentLimits::default(),
            )
            .await
    });
    tokio::time::timeout(std::time::Duration::from_secs(2), entered.notified())
        .await
        .unwrap();
    cancellation.cancel();
    let result = tokio::time::timeout(std::time::Duration::from_secs(2), execution)
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(result,Err(AppError::Conflict{ref code,..}) if code=="AGENT_CANCELLED"));
    assert_eq!(
        receipts.lock().unwrap()[0].status,
        ToolStatus::UnknownOutcome
    );
    http.await.unwrap();
}

#[tokio::test]
async fn content_flushes_on_heartbeat_and_cancels_a_stalled_stream() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut bytes = [0; 4096];
        socket.read(&mut bytes).await.unwrap();
        socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"tiny partial\"}}]}\n\n").await.unwrap();
        futures::future::pending::<()>().await;
    });
    let client = OpenAiCompatClient::new(url, "key".into(), 5, 256, 0.1);
    let flushed = Arc::new(tokio::sync::Notify::new());
    let notified = flushed.clone();
    let content = Arc::new(Mutex::new(String::new()));
    let saved = content.clone();
    let journal = move |event| {
        if let ExplicitAgentEvent::Content { delta } = event {
            saved.lock().unwrap().push_str(&delta);
            notified.notify_one();
        }
        Ok(())
    };
    let dispatch =
        |_: &str, _: &str, _: &str| -> BoxFuture<'static, Result<String>> { panic!("no tools") };
    let cancellation = ExplicitAgentCancellation::new();
    let token = cancellation.clone();
    let execution = tokio::spawn(async move {
        AgentRuntime::new(4, None, None, &[])
            .run_explicit_streaming(
                &client,
                &route(),
                "owned",
                &mut messages(),
                None,
                &dispatch,
                &journal,
                &token,
                &ExplicitAgentLimits::default(),
            )
            .await
    });
    tokio::time::timeout(std::time::Duration::from_secs(2), flushed.notified())
        .await
        .unwrap();
    assert_eq!(*content.lock().unwrap(), "tiny partial");
    cancellation.cancel();
    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(2), execution)
            .await
            .unwrap()
            .unwrap()
            .is_err()
    );
    server.abort();
}

#[tokio::test]
async fn failure_feedback_returns_failures_to_the_model_and_reports_usage() {
    let with_usage = |body: String, tokens: u64| {
        body.replace(
            "data: [DONE]",
            &format!(
                "data: {}\n\ndata: [DONE]",
                json!({"choices":[],"usage":{"prompt_tokens":tokens}})
            ),
        )
    };
    let (client, http) = server(vec![
        with_usage(tool_body(vec![call(0, "first", "{}")]), 1),
        tool_body(vec![call(0, "second", "{}")]),
        with_usage(final_body("done"), 3),
    ])
    .await;
    let attempts = Arc::new(AtomicUsize::new(0));
    let counter = attempts.clone();
    let dispatch = move |_: &str, _: &str, _: &str| -> BoxFuture<'static, Result<String>> {
        let attempt = counter.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move {
            if attempt == 0 {
                Err(AppError::Api("connection reset".into()))
            } else {
                Err(AppError::Parse("bad arguments".into()))
            }
        })
    };
    let events = Arc::new(Mutex::new(Vec::new()));
    let saved = events.clone();
    let journal = move |event: ExplicitAgentEvent| {
        saved.lock().unwrap().push(event);
        Ok(())
    };
    // A read-only tool's I/O failure has no effect to be unsure about.
    let outcome = AgentRuntime::new(4, None, None, &[])
        .with_failure_feedback(&["capability.stardust_time".into()])
        .run_explicit_streaming(
            &client,
            &route(),
            "owned",
            &mut messages(),
            Some(&tools()),
            &dispatch,
            &journal,
            &ExplicitAgentCancellation::new(),
            &ExplicitAgentLimits::default(),
        )
        .await
        .unwrap();
    assert!(outcome.completed);
    assert_eq!(outcome.stop_reason, None);
    let events = events.lock().unwrap();
    let statuses: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            ExplicitAgentEvent::Receipt { receipt } => Some(receipt.status),
            _ => None,
        })
        .collect();
    assert_eq!(statuses, [ToolStatus::Failed, ToolStatus::NeedsInput]);
    let usage: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            ExplicitAgentEvent::Usage { reports } => reports[0]["prompt_tokens"].as_u64(),
            _ => None,
        })
        .collect();
    assert_eq!(usage, [1, 3], "usage is reported once per request that carried it");
    let bodies = http.await.unwrap();
    assert_eq!(bodies.len(), 3);
    assert!(bodies[1]["messages"].to_string().contains("connection reset"));

    // Without the read-only mark the same failure stays uncertain and stops.
    let (client, http) = server(vec![tool_body(vec![call(0, "one", "{}")])]).await;
    let dispatch = |_: &str, _: &str, _: &str| -> BoxFuture<'static, Result<String>> {
        Box::pin(async { Err(AppError::Api("connection reset".into())) })
    };
    let outcome = AgentRuntime::new(4, None, None, &[])
        .with_failure_feedback(&[])
        .run_explicit_streaming(
            &client,
            &route(),
            "owned",
            &mut messages(),
            Some(&tools()),
            &dispatch,
            &|_| Ok(()),
            &ExplicitAgentCancellation::new(),
            &ExplicitAgentLimits::default(),
        )
        .await
        .unwrap();
    assert_eq!(outcome.stop_reason.as_deref(), Some("unknown_outcome"));
    http.await.unwrap();
}
