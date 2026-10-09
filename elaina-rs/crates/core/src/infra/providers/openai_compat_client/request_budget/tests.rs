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
