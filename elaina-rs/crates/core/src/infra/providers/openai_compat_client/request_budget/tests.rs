use super::*;

fn body(model: &str, messages: Vec<Value>) -> Value {
    json!({"model":model,"messages":messages,"max_tokens":32})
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
        .with_request_context_budget(Some(1200), 100);
    let messages = vec![
        json!({"role":"user","content":"old ".repeat(1000)}),
        json!({"role":"assistant","content":"old response"}),
        json!({"role":"user","content":"current"}),
        json!({"role":"user","content":"post-history instructions"}),
    ];
    let result = client
        .chat_agent_with_tool_choice_and_thinking(
            "fixture",
            "mandatory",
            &messages,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(result["choices"][0]["message"]["content"], "ok");
    let mut captured = server.await.unwrap();
    assert_eq!(captured["messages"].as_array().unwrap().len(), 3);
    assert_eq!(captured["messages"][1]["content"], "current");
    assert_eq!(
        captured["messages"][2]["content"],
        "post-history instructions"
    );
    let report = enforce(&mut captured, Some(1200), 100).unwrap();
    assert_eq!(report.removed, 0);
}

#[test]
fn final_consecutive_user_input_is_never_trimmed_to_fit_post_history_instructions() {
    let mut request = body(
        "local-fixture",
        vec![
            json!({"role":"system","content":"mandatory"}),
            json!({"role":"user","content":"current input ".repeat(1000)}),
            json!({"role":"user","content":"post-history instructions"}),
        ],
    );
    let original = request.clone();
    assert!(enforce(&mut request, Some(1200), 100).is_err());
    assert_eq!(request, original);
}

#[test]
fn unknown_model_uses_o200k_bpe_instead_of_utf8_byte_length() {
    let chinese = "月光洒落在古老的钟楼屋檐上，旅人轻声翻开手记。".repeat(80);
    assert!(
        chinese.len() > 5_000,
        "UTF-8 byte length must exceed 5000 to prove BPE is used"
    );
    let mut req = body(
        "claude-sonnet-4-20250514",
        vec![
            json!({"role": "system", "content": "系统提示"}),
            json!({"role": "user", "content": chinese}),
        ],
    );
    let report = enforce(&mut req, Some(4096), 128).expect("o200k BPE count should fit in 4096");
    assert_eq!(report.counting, "o200k_bpe_with_envelope_reserve");
    assert!(
        report.input < 2500,
        "expected BPE token count well below UTF-8 byte count, got {}",
        report.input
    );
    assert_eq!(report.removed, 0);
}

#[test]
fn pre_history_protected_anchors_and_pre_budgeted_mode_never_prune_jailbreak_pairs() {
    // 1. Explicit `_pre_history` / `_protected` anchor pairs survive pruning while old history is trimmed.
    let mut req = body(
        "deepseek-chat",
        vec![
            json!({"role": "system", "content": "Main system"}),
            json!({"role": "user", "content": "JB_ANCHOR_PROMPT", "_pre_history": true}),
            json!({"role": "assistant", "content": "JB_ANCHOR_CONFIRM", "_pre_history": true}),
            json!({"role": "user", "content": "old history ".repeat(600)}),
            json!({"role": "assistant", "content": "old reply"}),
            json!({"role": "user", "content": "current turn"}),
        ],
    );
    let report = enforce(&mut req, Some(1200), 100).expect("should trim old history, not anchors");
    assert_eq!(report.removed, 2);
    let msgs = req["messages"].as_array().unwrap();
    assert_eq!(msgs.len(), 4);
    assert_eq!(msgs[1]["content"], "JB_ANCHOR_PROMPT");
    assert_eq!(msgs[2]["content"], "JB_ANCHOR_CONFIRM");
    assert_eq!(msgs[3]["content"], "current turn");
    // Internal marker keys must be stripped before wire serialization.
    assert!(msgs[1].get("_pre_history").is_none());
    assert!(msgs[2].get("_pre_history").is_none());

    // 2. `pre_budgeted: true` skips silent pruning altogether while still stripping markers.
    let mut pre = body(
        "claude-sonnet-4",
        vec![
            json!({"role": "system", "content": "Main system"}),
            json!({"role": "user", "content": "JB_PROMPT", "_protected": true}),
            json!({"role": "assistant", "content": "JB_OK"}),
            json!({"role": "user", "content": "story ".repeat(900)}),
            json!({"role": "assistant", "content": "reply"}),
            json!({"role": "user", "content": "current"}),
        ],
    );
    let pre_report = enforce_with_options(
        &mut pre,
        Some(500),
        100,
        BudgetOptions { pre_budgeted: true },
    )
    .expect("pre-budgeted Theater requests must not be silently pruned or rejected by companion cap");
    assert_eq!(pre_report.removed, 0);
    assert_eq!(pre["messages"].as_array().unwrap().len(), 6);
    assert!(pre["messages"][1].get("_protected").is_none());
}

#[tokio::test]
async fn theater_raw_messages_client_protects_anchors_and_forwards_relay_sampling() {
    use crate::domain::stage::SamplingParams;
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
        socket
            .write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    response.len(),
                    response
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        request
    });

    let client = OpenAiCompatClient::new(endpoint, "fixture".into(), 2, 128, 0.7)
        .with_request_context_budget(Some(500), 100)
        .with_pre_budgeted_messages(true);
    let sampling = SamplingParams {
        temperature: Some(1.4),
        repetition_penalty: Some(1.08),
        min_p: Some(0.06),
        ..Default::default()
    };
    let messages = vec![
        json!({"role": "system", "content": "Preset system"}),
        json!({"role": "user", "content": "JB_START"}),
        json!({"role": "assistant", "content": "JB_ACK"}),
        json!({"role": "user", "content": "long story ".repeat(400)}),
        json!({"role": "assistant", "content": "long reply"}),
        json!({"role": "user", "content": "latest"}),
    ];
    let reply = client
        .chat_raw_messages_once("claude-sonnet-4", &messages, Some(&sampling), None)
        .await
        .unwrap();
    assert_eq!(reply.content, "ok");

    let captured = server.await.unwrap();
    assert_eq!(captured["messages"].as_array().unwrap().len(), 6);
    assert_eq!(captured["messages"][1]["content"], "JB_START");
    assert_eq!(captured["temperature"], json!(1.0));
    assert_eq!(captured["repetition_penalty"], json!(1.08));
    assert_eq!(captured["min_p"], json!(0.06));
}
