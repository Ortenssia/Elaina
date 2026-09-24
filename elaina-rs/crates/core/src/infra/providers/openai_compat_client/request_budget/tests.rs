use super::*;

fn body(model: &str, messages: Vec<Value>) -> Value {
    json!({"model":model,"messages":messages,"max_tokens":32})
}

#[test]
fn model_bpe_and_unknown_fallback_are_explicit() {
    let messages = vec![json!({"role":"user","content":"Hello world，你好，世界"})];
    let mut known = body("gpt-4o", messages.clone());
    let a = enforce(&mut known, Some(8192), 100).unwrap();
    let mut unknown = body("local-fixture", messages);
    let b = enforce(&mut unknown, Some(8192), 100).unwrap();
    assert_eq!(a.counting, "model_bpe_with_envelope_reserve");
    assert_eq!(b.counting, "conservative_utf8_bytes");
    assert!(a.input < b.input);
    assert_eq!(a.output, 100);
}

#[test]
fn unspecified_request_limit_does_not_turn_estimates_into_admission_errors() {
    let mut request = body(
        "deepseek-flash",
        vec![json!({"role":"user","content":"中文".repeat(8000)})],
    );
    let before = request.clone();
    let report = enforce(&mut request, None, 3000).unwrap();
    assert!(report.input > 8192);
    assert_eq!(report.removed, 0);
    assert_eq!(request, before);
    // Unknown image dimensions/encoding must not introduce a new rejection when
    // no operator-specified full-request limit exists.
    let mut media = body(
        "compatible-vision",
        vec![
            json!({"role":"user","content":[{"type":"image_url","image_url":{"url":"https://example.invalid/image.png"}}]}),
        ],
    );
    enforce(&mut media, None, 0).unwrap();
}

#[tokio::test]
async fn ordinary_talk_with_canonical_prompt_and_eighteen_tools_reaches_http() {
    use crate::infra::loader::config::{ProviderConfig, RuntimeConfig};
    use crate::infra::providers::client_factory::build_clients;
    use futures::StreamExt;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut config = RuntimeConfig::default();
    assert_eq!(config.memory.context_window_tokens, 8192);
    assert_eq!(config.memory.request_context_window_tokens, None);
    config.reason_primary.model = "deepseek-flash".into();
    config.reason_primary.provider = "fixture".into();
    let persona = crate::infra::loader::persona::load_persona_system_prompt("").unwrap();
    let prompt = crate::service::dialogue::prompt_builder::build_dialogue_prompt(
        &config,
        &persona,
        &Default::default(),
        "我喜欢你",
        "",
        "",
    );
    let tools: Vec<Value> = (0..18).map(|i| json!({"type":"function","function":{
        "name":format!("talk_capability_{i}"), "description":"对话中可调用的受权限约束的系统工具",
        "parameters":{"type":"object","properties":{"query":{"type":"string"}},"required":["query"]}
    }})).collect();
    for streaming in [false, true] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            let request = loop {
                let mut chunk = [0; 4096];
                let n = socket.read(&mut chunk).await.unwrap();
                assert!(n > 0);
                bytes.extend_from_slice(&chunk[..n]);
                let Some(end) = bytes.windows(4).position(|v| v == b"\r\n\r\n") else {
                    continue;
                };
                let headers = String::from_utf8_lossy(&bytes[..end]).to_ascii_lowercase();
                let length: usize = headers
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length:"))
                    .unwrap()
                    .trim()
                    .parse()
                    .unwrap();
                if bytes.len() < end + 4 + length {
                    continue;
                }
                break serde_json::from_slice::<Value>(&bytes[end + 4..end + 4 + length]).unwrap();
            };
            let (mime, payload) = if streaming {
                ("text/event-stream", "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n")
            } else {
                (
                    "application/json",
                    r#"{"choices":[{"message":{"content":"ok"}}]}"#,
                )
            };
            socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}", payload.len()).as_bytes()).await.unwrap();
            request
        });
        config.providers.clear();
        config.providers.insert(
            "fixture".into(),
            ProviderConfig {
                base_url: endpoint,
                api_key: "fixture".into(),
                timeout_seconds: 5,
                max_tokens: 3000,
                temperature: 0.0,
            },
        );
        let clients = build_clients(&config);
        let client = clients.get("fixture").unwrap();
        let messages = vec![json!({"role":"user","content":prompt.user_payload})];
        if streaming {
            let mut events = client
                .chat_agent_event_stream_with_tools_and_thinking(
                    "deepseek-flash",
                    &prompt.system_prompt,
                    &messages,
                    Some(&tools),
                    None,
                    Some("disabled"),
                )
                .await
                .unwrap();
            let mut saw_content = false;
            while let Some(event) = events.next().await {
                if let crate::infra::providers::openai_stream::ChatStreamEvent::ContentDelta {
                    text,
                    ..
                } = event.unwrap()
                {
                    saw_content |= text == "ok";
                }
            }
            assert!(saw_content);
        } else {
            client
                .chat_agent(
                    "deepseek-flash",
                    &prompt.system_prompt,
                    &messages,
                    Some(&tools),
                    None,
                )
                .await
                .unwrap();
        }
        let mut captured = tokio::time::timeout(std::time::Duration::from_secs(2), server)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(captured["messages"][0]["content"], prompt.system_prompt);
        assert_eq!(captured["messages"][1]["content"], prompt.user_payload);
        assert_eq!(captured["tools"], json!(tools));
        // Prove this production-shaped fixture catches the original regression.
        assert!(enforce(&mut captured, Some(8192), 1200).is_err());
    }
}

#[test]
fn truncation_preserves_instructions_latest_turn_and_tool_pairs() {
    let old = "旧历史".repeat(700);
    let mut request = body(
        "local-fixture",
        vec![
            json!({"role":"system","content":"mandatory instructions"}),
            json!({"role":"user","content":old}),
            json!({"role":"assistant","tool_calls":[{"id":"old","type":"function","function":{"name":"search","arguments":"{}"}}]}),
            json!({"role":"tool","tool_call_id":"old","content":"old result"}),
            json!({"role":"assistant","content":"old answer"}),
            json!({"role":"user","content":"current question"}),
            json!({"role":"assistant","tool_calls":[{"id":"new","type":"function","function":{"name":"search","arguments":"{}"}}]}),
            json!({"role":"tool","tool_call_id":"new","content":"current result"}),
        ],
    );
    let report = enforce(&mut request, Some(1600), 100).unwrap();
    assert_eq!(report.removed, 4);
    assert!(report.input + report.output <= 1600);
    let messages = request["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 4);
    assert_eq!(messages[0]["role"], "system");
    assert_eq!(messages[1]["content"], "current question");
    assert_eq!(messages[3]["tool_call_id"], "new");
    validate_tool_links(messages).unwrap();
}

#[test]
fn mandatory_content_and_tools_cannot_be_silently_removed() {
    let mut request = body("local-fixture", vec![json!({"role":"user","content":"hi"})]);
    request["tools"] =
        json!([{"type":"function","function":{"name":"required","description":"a".repeat(4000)}}]);
    let original = request.clone();
    let error = enforce(&mut request, Some(1000), 100).unwrap_err();
    assert!(matches!(error, AppError::Conflict { code, .. } if code == "context_budget_exceeded"));
    assert_eq!(request, original);
    let mut request = body("local-fixture", vec![json!({"role":"user","content":"hi"})]);
    assert!(enforce(&mut request, Some(8192), 8192).is_err());
}

#[test]
fn malformed_tool_history_and_unbudgeted_media_fail_before_sending() {
    let mut missing = body(
        "local-fixture",
        vec![json!({"role":"tool","tool_call_id":"missing","content":"result"})],
    );
    assert!(enforce(&mut missing, Some(8192), 0).is_err());
    let mut pending = body(
        "local-fixture",
        vec![json!({"role":"assistant","tool_calls":[{"id":"pending"}]})],
    );
    assert!(enforce(&mut pending, Some(8192), 0).is_err());
    let mut remote = body(
        "local-fixture",
        vec![
            json!({"role":"user","content":[{"type":"image_url","image_url":{"url":"https://example.invalid/image.png"}}]}),
        ],
    );
    assert!(enforce(&mut remote, Some(8192), 0).is_err());
    let mut inline = body(
        "local-fixture",
        vec![
            json!({"role":"user","content":[{"type":"image_url","image_url":{"url":"data:image/png;base64,AAAA"}}]}),
        ],
    );
    assert!(enforce(&mut inline, Some(4096), 0).is_err());
}

#[tokio::test]
async fn oversize_preflight_makes_no_http_connection_for_chat_agent_or_stream() {
    use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = OpenAiCompatClient::new(
        format!("http://{}", listener.local_addr().unwrap()),
        "fixture".into(),
        2,
        32,
        0.0,
    )
    .with_context_budget(100, 0);
    assert!(client.chat("fixture", "system", "hello").await.is_err());
    let messages = vec![json!({"role":"user","content":"hello"})];
    assert!(client
        .chat_agent("fixture", "system", &messages, None, None)
        .await
        .is_err());
    assert!(client
        .chat_agent_stream("fixture", "system", &messages)
        .await
        .is_err());
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn captured_http_request_obeys_budget_after_history_trimming() {
    use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut bytes = Vec::new();
        let request = loop {
            let mut buf = [0u8; 4096];
            let n = socket.read(&mut buf).await.unwrap();
            assert!(n > 0);
            bytes.extend_from_slice(&buf[..n]);
            let Some(end) = bytes.windows(4).position(|p| p == b"\r\n\r\n") else {
                continue;
            };
            let headers = String::from_utf8_lossy(&bytes[..end]).to_lowercase();
            let size: usize = headers
                .lines()
                .find_map(|line| line.strip_prefix("content-length:"))
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            if bytes.len() < end + 4 + size {
                continue;
            }
            break serde_json::from_slice::<Value>(&bytes[end + 4..end + 4 + size]).unwrap();
        };
        let response = r#"{"choices":[{"message":{"content":"ok"}}]}"#;
        socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", response.len(), response).as_bytes()).await.unwrap();
        request
    });
    let client = OpenAiCompatClient::new(endpoint, "fixture".into(), 2, 32, 0.0)
        .with_context_budget(1200, 100);
    let messages = vec![
        json!({"role":"user","content":"old ".repeat(1000)}),
        json!({"role":"assistant","content":"old response"}),
        json!({"role":"user","content":"current"}),
    ];
    let result = client
        .chat_agent("fixture", "mandatory", &messages, None, None)
        .await
        .unwrap();
    assert_eq!(result["choices"][0]["message"]["content"], "ok");
    let mut captured = server.await.unwrap();
    assert_eq!(captured["messages"].as_array().unwrap().len(), 2);
    assert_eq!(captured["messages"][1]["content"], "current");
    let report = enforce(&mut captured, Some(1200), 100).unwrap();
    assert_eq!(report.removed, 0);
}
