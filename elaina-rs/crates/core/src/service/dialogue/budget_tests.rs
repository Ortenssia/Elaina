use serde_json::{json, Value};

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
                model_parameters: Default::default(),
                api_type: Default::default(),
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
        let captured = tokio::time::timeout(std::time::Duration::from_secs(2), server)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(captured["messages"][0]["content"], prompt.system_prompt);
        assert_eq!(captured["messages"][1]["content"], prompt.user_payload);
        assert_eq!(captured["tools"], json!(tools));
        // Prove this production-shaped fixture catches the original regression.
        assert!(client
            .clone()
            .with_context_budget(8192, 1200)
            .chat_agent(
                "deepseek-flash",
                &prompt.system_prompt,
                &messages,
                Some(&tools),
                None
            )
            .await
            .is_err());
    }
}
