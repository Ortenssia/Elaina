use super::*;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::infra::providers::openai_stream::ChatStreamEvent;
use futures::StreamExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[test]
fn post_history_user_instruction_stays_after_current_input_in_all_protocols() {
    let body = json!({
        "model":"fixture", "max_tokens":128, "stream":false,
        "messages":[
            {"role":"system","content":"fixed platform contract"},
            {"role":"user","content":"CURRENT_INPUT"},
            {"role":"user","content":"POST_INSTRUCTIONS\nFIXED_REMINDER"},
        ],
    });
    for api in [
        Api::OpenaiChat,
        Api::AzureOpenai,
        Api::OpenaiResponses,
        Api::Anthropic,
        Api::Gemini,
        Api::VertexAi,
        Api::Ollama,
    ] {
        let (_, adapted) = request(api, "http://example.invalid", &body).unwrap();
        let material = match api {
            Api::OpenaiChat | Api::AzureOpenai | Api::Ollama => adapted["messages"].to_string(),
            Api::OpenaiResponses => adapted["input"].to_string(),
            Api::Anthropic => adapted["messages"].to_string(),
            Api::Gemini | Api::VertexAi => adapted["contents"].to_string(),
        };
        let input = material.find("CURRENT_INPUT").unwrap();
        let post = material.find("POST_INSTRUCTIONS").unwrap();
        let reminder = material.find("FIXED_REMINDER").unwrap();
        assert!(input < post && post < reminder, "{api:?}: {material}");
        let instructions = match api {
            Api::OpenaiResponses => adapted["instructions"].to_string(),
            Api::Anthropic => adapted["system"].to_string(),
            Api::Gemini | Api::VertexAi => adapted["systemInstruction"].to_string(),
            _ => adapted["messages"][0]["content"].to_string(),
        };
        assert!(instructions.contains("fixed platform contract"));
        assert!(!instructions.contains("POST_INSTRUCTIONS"));
    }
}

async fn server(replies: Vec<String>) -> (String, tokio::task::JoinHandle<Vec<(String, Value)>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let mut requests = vec![];
        for reply in replies {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut raw = vec![];
            let mut buffer = [0u8; 4096];
            loop {
                let n = socket.read(&mut buffer).await.unwrap();
                assert!(n > 0);
                raw.extend_from_slice(&buffer[..n]);
                if let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    let headers = String::from_utf8(raw[..end].to_vec()).unwrap();
                    let length = headers
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length: ")
                                .map(str::to_owned)
                        })
                        .unwrap_or("0".into())
                        .parse::<usize>()
                        .unwrap();
                    if raw.len() >= end + 4 + length {
                        let data = if length == 0 {
                            Value::Null
                        } else {
                            serde_json::from_slice(&raw[end + 4..end + 4 + length]).unwrap()
                        };
                        requests.push((headers, data));
                        break;
                    }
                }
            }
            socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",reply.len()).as_bytes()).await.unwrap();
            // Real transport fragments, including inside Chinese UTF-8 and JSON tokens.
            for chunk in reply.as_bytes().chunks(7) {
                socket.write_all(chunk).await.unwrap();
                tokio::task::yield_now().await;
            }
        }
        requests
    });
    (url, task)
}
fn client(url: String, api: Api) -> OpenAiCompatClient {
    use crate::infra::loader::config::{ProviderConfig, RuntimeConfig};
    let mut config = RuntimeConfig::default();
    config.providers.insert(
        "fixture".into(),
        ProviderConfig {
            model_parameters: Default::default(),
            enabled_models: Vec::new(),
            api_type: api,
            base_url: url,
            api_key: "fixture-secret".into(),
            timeout_seconds: 5,
            max_tokens: 4096,
            temperature: 0.7,
        },
    );
    crate::infra::providers::client_factory::build_clients(&config)
        .remove("fixture")
        .unwrap()
}
fn final_reply(api: Api) -> Value {
    match api {
        Api::OpenaiResponses => {
            json!({"status":"completed","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"你好"}]}]})
        }
        Api::Anthropic => {
            json!({"content":[{"type":"text","text":"你好"}],"stop_reason":"end_turn"})
        }
        Api::Gemini => {
            json!({"candidates":[{"content":{"parts":[{"text":"你好"}]},"finishReason":"STOP"}]})
        }
        Api::Ollama => json!({"message":{"role":"assistant","content":"你好"},"done":true}),
        _ => json!({"choices":[{"message":{"role":"assistant","content":"你好"}}]}),
    }
}
const APIS: [Api; 6] = [
    Api::OpenaiChat,
    Api::OpenaiResponses,
    Api::Anthropic,
    Api::Gemini,
    Api::Ollama,
    Api::AzureOpenai,
];

#[tokio::test]
async fn native_tool_roundtrips_preserve_signatures_ids_and_json_arguments() {
    for api in [
        Api::OpenaiResponses,
        Api::Anthropic,
        Api::Gemini,
        Api::Ollama,
    ] {
        let first = match api {
            Api::OpenaiResponses => {
                json!({"output":[{"type":"reasoning","id":"r1","encrypted_content":"opaque"},{"type":"function_call","call_id":"call1","name":"lookup","arguments":"{\"city\":\"台北\"}"}]})
            }
            Api::Anthropic => {
                json!({"content":[{"type":"thinking","thinking":"check","signature":"opaque"},{"type":"tool_use","id":"call1","name":"lookup","input":{"city":"台北"}}]})
            }
            Api::Gemini => {
                json!({"candidates":[{"content":{"parts":[{"functionCall":{"name":"lookup","args":{"city":"台北"}},"thoughtSignature":"opaque"}]}}]})
            }
            _ => {
                json!({"message":{"role":"assistant","content":"","tool_calls":[{"function":{"name":"lookup","arguments":{"city":"台北"}}}]}})
            }
        };
        // Two tool iterations prove generated IDs stay unique across a real history.
        let (url, task) = server(vec![
            first.to_string(),
            first.to_string(),
            final_reply(api).to_string(),
        ])
        .await;
        let client = client(url, api);
        let mut messages = vec![json!({"role":"user","content":"weather"})];
        let tools = vec![
            json!({"type":"function","function":{"name":"lookup","description":"Weather","parameters":{"type":"object","properties":{"city":{"type":"string"}},"required":["city"]}}}),
        ];
        for turn in 0..2 {
            // APIs that supply IDs own uniqueness themselves; native generated IDs are exercised twice.
            if turn == 1 && matches!(api, Api::Anthropic | Api::OpenaiResponses) {
                messages.drain(1..);
            }
            let response = client
                .chat_agent_with_tool_choice_and_thinking(
                    "fixture",
                    "system",
                    &messages,
                    Some(&tools),
                    None,
                    None,
                    None,
                )
                .await
                .unwrap();
            let message = response["choices"][0]["message"].clone();
            let call = &message["tool_calls"][0];
            let id = call["id"].clone();
            assert_eq!(call["function"]["name"], "lookup");
            assert_eq!(
                serde_json::from_str::<Value>(text(&call["function"]["arguments"])).unwrap()
                    ["city"],
                "台北"
            );
            messages.push(message);
            messages.push(json!({"role":"tool","tool_call_id":id,"content":"晴"}));
        }
        client
            .chat_agent_with_tool_choice_and_thinking(
                "fixture",
                "system",
                &messages,
                Some(&tools),
                None,
                None,
                None,
            )
            .await
            .unwrap();
        let requests = task.await.unwrap();
        let body = &requests[2].1;
        match api {
            Api::OpenaiResponses => {
                assert_eq!(body["input"][1]["encrypted_content"], "opaque");
                assert_eq!(body["input"][3]["type"], "function_call_output");
            }
            Api::Anthropic => {
                assert_eq!(body["messages"][1]["content"][0]["signature"], "opaque");
                assert_eq!(body["messages"][2]["content"][0]["tool_use_id"], "call1");
            }
            Api::Gemini => {
                assert_eq!(
                    body["contents"][1]["parts"][0]["thoughtSignature"],
                    "opaque"
                );
                assert_eq!(
                    body["contents"][2]["parts"][0]["functionResponse"]["name"],
                    "lookup"
                );
                assert!(body["contents"][2]["parts"][0]["functionResponse"]["id"].is_null());
            }
            _ => {
                assert_eq!(
                    body["messages"][2]["tool_calls"][0]["function"]["arguments"]["city"],
                    "台北"
                );
                assert_eq!(body["messages"][3]["tool_name"], "lookup");
            }
        }
    }
}

fn stream_fixture(api: Api) -> String {
    match api {
    Api::OpenaiResponses=>"data: {\"type\":\"response.output_text.delta\",\"delta\":\"你好\"}\r\n\r\ndata: {\"type\":\"response.completed\"}\n\n".into(),
    Api::Anthropic=>"event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"你好\"}}\n\nevent: message_stop\ndata: {\"type\":\"message_stop\"}\n\n".into(),
    Api::Gemini=>"data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"你好\"}]},\"finishReason\":\"STOP\"}]}\n\n".into(),
    Api::Ollama=>"{\"message\":{\"content\":\"你好\"},\"done\":false}\n{\"done\":true,\"done_reason\":\"stop\"}\n".into(),
    _=>"data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"你好\"}}]}\n\ndata: [DONE]\n\n".into(),
}
}
#[tokio::test]
async fn all_protocols_stream_over_http_and_decode_single_byte_fragments() {
    for api in APIS {
        let fixture = stream_fixture(api);
        let mut decoder = streaming::Decoder::new(api);
        let mut events = vec![];
        for b in fixture.as_bytes() {
            events.extend(decoder.push(&[*b]).unwrap());
        }
        events.extend(decoder.finish().unwrap());
        let content: String = events
            .iter()
            .filter_map(|e| {
                if let ChatStreamEvent::ContentDelta { text, .. } = e {
                    Some(text.as_str())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(content, "你好");
        let (url, task) = server(vec![fixture]).await;
        let mut stream = client(url, api)
            .chat_agent_stream_with_thinking(
                "fixture",
                "system",
                &[json!({"role":"user","content":"question"})],
                None,
            )
            .await
            .unwrap();
        let mut content = String::new();
        while let Some(part) = stream.next().await {
            content.push_str(&part.unwrap());
        }
        assert_eq!(content, "你好");
        let requests = task.await.unwrap();
        if api == Api::Gemini {
            assert!(requests[0]
                .0
                .starts_with("POST /v1beta/models/fixture:streamGenerateContent?alt=sse "));
        }
    }
}
#[test]
fn image_mapping_native_errors_and_endpoint_validation() {
    let body = json!({"model":"fixture","messages":[{"role":"user","content":[{"type":"text","text":"look"},{"type":"image_url","image_url":{"url":"data:image/png;base64,YQ=="}}]}],"max_tokens":100,"temperature":0.2});
    for api in APIS {
        let (_, request) = request(api, "https://example.invalid", &body).unwrap();
        assert!(request.to_string().contains("YQ=="));
    }
    assert!(gemini_endpoint(
        "https://example.invalid",
        "../../steal?key=",
        "generateContent"
    )
    .is_err());
    assert!(response(
        Api::Gemini,
        json!({"promptFeedback":{"blockReason":"SAFETY"}})
    )
    .is_err());
    assert!(response(
        Api::OpenaiResponses,
        json!({"status":"incomplete","output":[]})
    )
    .is_err());
    assert!(embeddings_request(
        Api::Anthropic,
        "https://example.invalid",
        "fixture",
        &["hello"]
    )
    .is_err());
}
#[tokio::test]
async fn native_embeddings_are_normalized_and_checked_for_every_input() {
    for api in [Api::Gemini, Api::Ollama] {
        let reply = if api == Api::Gemini {
            json!({"embeddings":[{"values":[0.1,0.2]},{"values":[0.3,0.4]}]})
        } else {
            json!({"embeddings":[[0.1,0.2],[0.3,0.4]]})
        };
        let (url, task) = server(vec![reply.to_string()]).await;
        let result = client(url, api)
            .embeddings_batch("fixture", &["a", "b"])
            .await
            .unwrap();
        assert_eq!(result, vec![vec![0.1, 0.2], vec![0.3, 0.4]]);
        let req = task.await.unwrap();
        if api == Api::Gemini {
            assert!(req[0]
                .0
                .starts_with("POST /v1beta/models/fixture:batchEmbedContents "));
            assert_eq!(req[0].1["requests"].as_array().unwrap().len(), 2);
        } else {
            assert!(req[0].0.starts_with("POST /api/embed "));
            assert_eq!(req[0].1["truncate"], false);
        }
    }
}

#[tokio::test]
async fn native_catalogs_use_authenticated_paginated_endpoints_and_protocol_identity() {
    use crate::infra::providers::model_catalog::{
        catalog_source_id, catalog_source_id_with_api_type, fetch_provider_models_with_api_type,
        ModelCatalogStore,
    };
    for api in [Api::Anthropic, Api::Gemini, Api::Ollama] {
        let replies = match api {
            Api::Anthropic => vec![
                json!({"data":[{"id":"claude-fixture"}],"has_more":true,"last_id":"claude-fixture"}),
                json!({"data":[{"id":"claude-next"}],"has_more":false}),
            ],
            Api::Gemini => vec![
                json!({"models":[{"name":"models/gemini-fixture","supportedGenerationMethods":["generateContent"]}],"nextPageToken":"next"}),
                json!({"models":[{"name":"models/embed-fixture","supportedGenerationMethods":["embedContent"]}]}),
            ],
            _ => vec![json!({"models":[{"name":"llama-fixture"}]})],
        };
        let (url, task) = server(replies.into_iter().map(|r| r.to_string()).collect()).await;
        let store = ModelCatalogStore::in_memory();
        let entry = store
            .refresh_with_api_type("fixture", &url, "fixture-secret", api)
            .await
            .unwrap();
        assert!(entry.last_error.is_none(), "{:?}", entry.last_error);
        assert_eq!(entry.models.len(), if api == Api::Ollama { 1 } else { 2 });
        assert_eq!(
            entry.source_id,
            catalog_source_id_with_api_type(&url, "fixture-secret", api)
        );
        assert_ne!(entry.source_id, catalog_source_id(&url, "fixture-secret"));
        let requests = task.await.unwrap();
        match api {
            Api::Anthropic => {
                assert!(requests[0].0.starts_with("GET /v1/models?limit=100 "));
                assert!(requests[1].0.contains("after_id=claude-fixture"));
                assert!(requests[0]
                    .0
                    .to_lowercase()
                    .contains("x-api-key: fixture-secret"));
            }
            Api::Gemini => {
                assert!(requests[0]
                    .0
                    .starts_with("GET /v1beta/models?pageSize=100 "));
                assert!(requests[1].0.contains("pageToken=next"));
                assert!(requests[0]
                    .0
                    .to_lowercase()
                    .contains("x-goog-api-key: fixture-secret"));
                assert!(entry.models.iter().any(|m| m.id == "embed-fixture"
                    && m.capabilities.contains(&"capability.embedding".into())));
            }
            _ => assert!(requests[0].0.starts_with("GET /api/tags ")),
        }
        // A new protocol cannot inherit the old inventory even at the same URL/key.
        let changed = store
            .upsert_manual_with_api_type(
                "fixture",
                "manual-model",
                &url,
                "fixture-secret",
                Api::OpenaiResponses,
            )
            .unwrap();
        assert_eq!(changed.models.len(), 1);
        assert_eq!(changed.models[0].id, "manual-model");
    }
    let error = fetch_provider_models_with_api_type("http://127.0.0.1:1", "", Api::AzureOpenai)
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("部署名称"));
}

#[tokio::test]
async fn legacy_embedding_requests_stay_scalar() {
    let (url, task) = server(vec![
        json!({"data":[{"index":0,"embedding":[0.1,0.2]}]}).to_string()
    ])
    .await;
    assert_eq!(
        client(url, Api::OpenaiChat)
            .embeddings("fixture", "hello")
            .await
            .unwrap(),
        vec![0.1, 0.2]
    );
    assert_eq!(task.await.unwrap()[0].1["input"], "hello");
}

#[tokio::test]
async fn model_timeout_overrides_the_provider_without_affecting_other_models() {
    use crate::infra::loader::config::ModelRequestParameters;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let mut replies = vec![];
        for _ in 0..2 {
            let (mut socket, _) = listener.accept().await.unwrap();
            replies.push(tokio::spawn(async move {
                let mut request = [0u8; 4096];
                socket.read(&mut request).await.unwrap();
                tokio::time::sleep(std::time::Duration::from_millis(1400)).await;
                let body = final_reply(Api::OpenaiChat).to_string();
                let _ = socket
                    .write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        )
                        .as_bytes(),
                    )
                    .await;
            }));
        }
        for reply in replies {
            reply.await.unwrap();
        }
    });
    let client = OpenAiCompatClient::new(url, "fixture".into(), 1, 1024, 0.7)
        .with_model_parameters(std::collections::HashMap::from([(
            "patient".into(),
            ModelRequestParameters {
                timeout_seconds: Some(4),
                ..Default::default()
            },
        )]));
    let (patient, impatient) = tokio::join!(
        client.chat("patient", "system", "hi"),
        client.chat("legacy", "system", "hi")
    );
    assert!(patient.is_ok());
    assert!(impatient.is_err());
    let err_msg = impatient.unwrap_err().to_string();
    assert!(
        err_msg.contains("[timeout]"),
        "expected detailed timeout tag in error, got: {err_msg}"
    );
    task.await.unwrap();
}

#[test]
fn gemini_4_thinking_config_uses_thinking_level_and_rejects_disabled() {
    let base_body = json!({
        "model": "gemini-4-argon",
        "max_tokens": 1024,
        "temperature": 0.7,
        "stream": true,
        "messages": [
            {"role": "system", "content": "sys"},
            {"role": "user", "content": "hi"}
        ]
    });

    // No thinking_mode -> omit thinkingConfig so Gemini uses native default.
    let (url, adapted_default) =
        request(Api::Gemini, "https://generativelanguage.googleapis.com/v1beta", &base_body)
            .unwrap();
    assert!(url.ends_with("/models/gemini-4-argon:streamGenerateContent?alt=sse"));
    assert!(adapted_default["generationConfig"]["thinkingConfig"].is_null());

    // Enabled -> thinkingLevel: high (never legacy thinkingBudget).
    let mut enabled_body = base_body.clone();
    enabled_body["thinking"] = json!({"type": "enabled"});
    let (_, adapted_enabled) =
        request(Api::Gemini, "https://generativelanguage.googleapis.com/v1beta", &enabled_body)
            .unwrap();
    assert_eq!(
        adapted_enabled["generationConfig"]["thinkingConfig"],
        json!({"thinkingLevel": "high"})
    );

    // Disabled -> clean Unsupported error instead of sending thinkingBudget: 0.
    let mut disabled_body = base_body;
    disabled_body["thinking"] = json!({"type": "disabled"});
    let err = request(
        Api::Gemini,
        "https://generativelanguage.googleapis.com/v1beta",
        &disabled_body,
    )
    .unwrap_err();
    assert!(matches!(err, crate::AppError::Unsupported(_)));
}

#[tokio::test]
async fn streaming_uses_idle_timeout_so_healthy_long_streams_succeed_past_single_timeout_window() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut req_buf = [0u8; 4096];
        let _ = socket.read(&mut req_buf).await.unwrap();
        let headers = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
        socket.write_all(headers.as_bytes()).await.unwrap();
        // Drip 3 chunks 450ms apart (~1.35s total > 1s timeout_seconds), verifying healthy streaming does not abort.
        for piece in ["你", "好", "呀"] {
            tokio::time::sleep(std::time::Duration::from_millis(450)).await;
            let frame = format!(
                "data: {}\n\n",
                json!({"choices":[{"delta":{"content":piece}}]})
            );
            socket.write_all(frame.as_bytes()).await.unwrap();
        }
        socket.write_all(b"data: [DONE]\n\n").await.unwrap();
    });

    let client = OpenAiCompatClient::new(url, "fixture".into(), 1, 1024, 0.7);
    let messages = vec![json!({"role":"user","content":"hi"})];
    let mut stream = client
        .chat_raw_messages_event_stream("fixture", &messages, None, None)
        .await
        .unwrap();
    let mut collected = String::new();
    while let Some(ev) = stream.next().await {
        if let ChatStreamEvent::ContentDelta { text, .. } = ev.unwrap() {
            collected.push_str(&text);
        }
    }
    assert_eq!(collected, "你好呀");
    task.await.unwrap();
}

#[test]
fn native_stream_decoders_emit_usage_and_cache_hit_metadata() {
    use crate::domain::stage::build_theater_turn_metrics;

    // 1. Gemini SSE usageMetadata with cachedContentTokenCount + thoughtsTokenCount
    let mut gemini_dec = streaming::Decoder::new(Api::Gemini);
    let gemini_sse = concat!(
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"先思考\",\"thought\":true}]}}]}\n\n",
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"正文回答\"}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":11000,\"cachedContentTokenCount\":8800,\"candidatesTokenCount\":500,\"thoughtsTokenCount\":220}}\n\n"
    );
    let mut gemini_usage = None;
    for ev in gemini_dec.push(gemini_sse.as_bytes()).unwrap() {
        if let ChatStreamEvent::Usage(u) = ev {
            gemini_usage = Some(u);
        }
    }
    let m = build_theater_turn_metrics(
        gemini_usage.as_ref(),
        22000,
        1000,
        "Gemini",
        "gemini-4-argon",
        500,
        4000,
        3500,
        None,
    );
    assert!(!m.usage_estimated);
    assert_eq!(m.prompt_tokens, 11_000);
    assert_eq!(m.cached_tokens, 8_800);
    assert_eq!(m.completion_tokens, 720);
    assert!((m.cache_hit_ratio - 0.8).abs() < 0.001);

    // 2. Anthropic SSE split message_start + message_delta usage
    let mut claude_dec = streaming::Decoder::new(Api::Anthropic);
    let claude_sse = concat!(
        "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":1000,\"cache_read_input_tokens\":9000,\"cache_creation_input_tokens\":0}}}\n\n",
        "data: {\"type\":\"content_block_delta\",\"delta\":{\"text\":\"你好\"}}\n\n",
        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":450}}\n\n",
        "data: {\"type\":\"message_stop\"}\n\n"
    );
    let mut claude_usage = None;
    for ev in claude_dec.push(claude_sse.as_bytes()).unwrap() {
        if let ChatStreamEvent::Usage(u) = ev {
            claude_usage = Some(u);
        }
    }
    let cm = build_theater_turn_metrics(
        claude_usage.as_ref(),
        20000,
        800,
        "Anthropic",
        "claude-sonnet-4",
        400,
        3000,
        2600,
        None,
    );
    assert!(!cm.usage_estimated);
    assert_eq!(cm.prompt_tokens, 10_000);
    assert_eq!(cm.cached_tokens, 9_000);
    assert_eq!(cm.completion_tokens, 450);
    assert!((cm.cache_hit_ratio - 0.9).abs() < 0.001);

    // 3. Gemini safetySettings attached & explicit blockReason/finishReason surfaced
    let (_, req_body) = request(
        Api::Gemini,
        "https://generativelanguage.googleapis.com/v1beta",
        &json!({
            "model": "gemini-4-argon",
            "max_tokens": 4096,
            "temperature": 0.9,
            "stream": true,
            "messages": [{"role":"user","content":"hi"}]
        }),
    )
    .unwrap();
    let safety = req_body["safetySettings"].as_array().unwrap();
    assert_eq!(safety.len(), 4);
    assert!(safety.iter().all(|s| s["threshold"] == "BLOCK_NONE"));

    let mut blocked_dec = streaming::Decoder::new(Api::Gemini);
    let blocked_err = blocked_dec
        .push(b"data: {\"promptFeedback\":{\"blockReason\":\"PROHIBITED_CONTENT\"}}\n\n")
        .unwrap_err()
        .to_string();
    assert!(blocked_err.contains("PROHIBITED_CONTENT"), "{blocked_err}");

    let mut safety_stop_dec = streaming::Decoder::new(Api::Gemini);
    let safety_err = safety_stop_dec
        .push(b"data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"...\"}]},\"finishReason\":\"SAFETY\"}]}\n\n")
        .unwrap_err()
        .to_string();
    assert!(safety_err.contains("SAFETY"), "{safety_err}");
}

#[tokio::test]
async fn vertex_ai_protocol_urls_safety_off_auth_modes_streaming_and_embeddings() {
    // 1. Base URL normalization across Express Mode and GCP project/location forms.
    assert_eq!(
        base(Api::VertexAi, "https://aiplatform.googleapis.com"),
        "https://aiplatform.googleapis.com/v1/publishers/google"
    );
    assert_eq!(
        base(Api::VertexAi, "https://aiplatform.googleapis.com/v1"),
        "https://aiplatform.googleapis.com/v1/publishers/google"
    );
    assert_eq!(
        base(
            Api::VertexAi,
            "https://us-central1-aiplatform.googleapis.com/v1/projects/demo/locations/us-central1"
        ),
        "https://us-central1-aiplatform.googleapis.com/v1/projects/demo/locations/us-central1/publishers/google"
    );
    assert_eq!(
        base(
            Api::VertexAi,
            "https://aiplatform.googleapis.com/v1/projects/demo/locations/global/publishers/google/models"
        ),
        "https://aiplatform.googleapis.com/v1/projects/demo/locations/global/publishers/google"
    );

    // 2. Request body: OFF safetySettings (5 categories), omitted empty systemInstruction, sampling forwarded.
    let (endpoint, body_no_sys) = request(
        Api::VertexAi,
        "https://aiplatform.googleapis.com",
        &json!({
            "model": "publishers/google/models/gemini-2.5-pro",
            "max_tokens": 4096,
            "temperature": 0.9,
            "top_p": 0.95,
            "top_k": 40,
            "stop": ["###"],
            "stream": true,
            "messages": [{"role": "user", "content": "你好"}]
        }),
    )
    .unwrap();
    assert_eq!(
        endpoint,
        "https://aiplatform.googleapis.com/v1/publishers/google/models/gemini-2.5-pro:streamGenerateContent?alt=sse"
    );
    assert!(body_no_sys.get("systemInstruction").is_none());
    assert_eq!(body_no_sys["generationConfig"]["topP"], 0.95);
    assert_eq!(body_no_sys["generationConfig"]["topK"], 40);
    assert_eq!(body_no_sys["generationConfig"]["stopSequences"], json!(["###"]));
    let safety = body_no_sys["safetySettings"].as_array().unwrap();
    assert_eq!(safety.len(), 5);
    assert!(safety.iter().all(|s| s["threshold"] == "OFF"));

    // 3. Streaming decoder handles VertexAi identically (thoughts + prose + usageMetadata).
    let mut dec = streaming::Decoder::new(Api::VertexAi);
    let events = dec
        .push(
            b"data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"plan\",\"thought\":true},{\"text\":\"hello\"}]}}]}\n\n\
              data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"!\"}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":5000,\"cachedContentTokenCount\":4000,\"candidatesTokenCount\":100,\"thoughtsTokenCount\":200}}\n\n",
        )
        .unwrap();
    assert!(events.iter().any(|e| matches!(e, ChatStreamEvent::ReasoningDelta { text, .. } if text == "plan")));
    assert!(events.iter().any(|e| matches!(e, ChatStreamEvent::ContentDelta { text, .. } if text == "hello")));
    assert!(events.iter().any(|e| matches!(e, ChatStreamEvent::Usage(u) if u["cachedContentTokenCount"] == 4000)));

    // 4. Express API key (`x-goog-api-key`) and OAuth2 Bearer (`ya29.`) routing through OpenAiCompatClient.
    let ok_reply = json!({"candidates":[{"content":{"parts":[{"text":"vertex-ok"}]},"finishReason":"STOP"}]}).to_string();
    let embed_reply = json!({"predictions":[{"embeddings":{"values":[0.25, 0.75]}}]}).to_string();
    let (url, task) = server(vec![ok_reply.clone(), ok_reply, embed_reply]).await;

    let express_client = OpenAiCompatClient::new(url.clone(), "AQ.express-secret".into(), 5, 128, 0.7)
        .with_api_type(Api::VertexAi);
    assert_eq!(
        express_client.chat("gemini-2.5-flash", "sys", "hi").await.unwrap(),
        "vertex-ok"
    );

    let bearer_client = OpenAiCompatClient::new(url.clone(), "ya29.oauth-secret".into(), 5, 128, 0.7)
        .with_api_type(Api::VertexAi);
    assert_eq!(
        bearer_client.chat("gemini-2.5-flash", "sys", "hi").await.unwrap(),
        "vertex-ok"
    );
    let vecs = bearer_client.embeddings_batch("text-embedding-005", &["hello"]).await.unwrap();
    assert_eq!(vecs, vec![vec![0.25_f32, 0.75_f32]]);

    let captured = task.await.unwrap();
    assert_eq!(captured.len(), 3);
    assert!(
        captured[0].0.to_ascii_lowercase().contains("x-goog-api-key: aq.express-secret"),
        "{}",
        captured[0].0
    );
    assert!(
        captured[0].0.contains("/v1/publishers/google/models/gemini-2.5-flash:generateContent"),
        "{}",
        captured[0].0
    );
    assert!(
        captured[1].0.to_ascii_lowercase().contains("authorization: bearer ya29.oauth-secret"),
        "{}",
        captured[1].0
    );
    assert!(
        captured[2].0.contains("/v1/publishers/google/models/text-embedding-005:predict"),
        "{}",
        captured[2].0
    );

    // 5. Credential validation & redaction.
    let http = reqwest::Client::new();
    let bad_sa = vertex_auth::resolve_vertex_auth(&http, "{\"not_sa\": true}")
        .await
        .unwrap_err()
        .to_string();
    assert!(bad_sa.contains("Service Account JSON"), "{bad_sa}");
    let redacted = vertex_auth::redact_secrets(
        "upstream echoed AQ.secret and ya29.minted",
        "AQ.secret",
        Some("ya29.minted"),
    );
    assert!(!redacted.contains("AQ.secret"));
    assert!(!redacted.contains("ya29.minted"));

    // 6. One-shot non-streaming `chat_raw_messages_once` preserves reasoning & Gemini/Vertex usageMetadata.
    let once_reply = json!({
        "candidates": [{
            "content": {"parts": [{"text": "deep thought", "thought": true}, {"text": "完整一页正文"}]},
            "finishReason": "STOP"
        }],
        "usageMetadata": {
            "promptTokenCount": 12000,
            "cachedContentTokenCount": 9600,
            "candidatesTokenCount": 320,
            "thoughtsTokenCount": 180
        }
    })
    .to_string();
    let (once_url, once_task) = server(vec![once_reply]).await;
    let once_client = OpenAiCompatClient::new(once_url, "AQ.once-key".into(), 5, 4096, 0.8)
        .with_api_type(Api::VertexAi);
    let reply = once_client
        .chat_raw_messages_once(
            "gemini-2.5-pro",
            &[
                json!({"role": "system", "content": "sys"}),
                json!({"role": "user", "content": "继续"}),
            ],
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(reply.content, "完整一页正文");
    assert_eq!(reply.reasoning.as_deref(), Some("deep thought"));
    let u = reply.usage.expect("non-streaming usageMetadata");
    assert_eq!(u["cachedContentTokenCount"], 9600);
    let reqs = once_task.await.unwrap();
    assert!(reqs[0].0.contains(":generateContent"));
    assert!(!reqs[0].0.contains(":streamGenerateContent"));
}

#[test]
fn non_leading_system_messages_stay_in_place_for_gemini_vertex_and_anthropic() {
    let payload = json!({
        "model": "gemini-2.5-pro",
        "max_tokens": 1024,
        "temperature": 0.7,
        "stream": false,
        "messages": [
            {"role": "system", "content": "LEADING_SYS"},
            {"role": "user", "content": "TURN_1_USER"},
            {"role": "assistant", "content": "TURN_1_ASSISTANT"},
            {"role": "system", "content": "POST_HISTORY_GUARD"},
            {"role": "user", "content": "TURN_2_USER"}
        ]
    });

    for api in [Api::Gemini, Api::VertexAi] {
        let (_, body) = request(api, "https://example.invalid", &payload).unwrap();
        assert_eq!(
            body["systemInstruction"]["parts"][0]["text"],
            json!("LEADING_SYS")
        );
        let turns = body["contents"].as_array().unwrap();
        let last_turn = turns.last().unwrap();
        assert_eq!(last_turn["role"], "user");
        let last_joined = last_turn["parts"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            last_joined.contains("POST_HISTORY_GUARD") && last_joined.contains("TURN_2_USER"),
            "non-leading system block must stay in-place at the end of contents for {api:?}"
        );
    }

    let (_, claude_body) =
        request(Api::Anthropic, "https://example.invalid", &payload).unwrap();
    assert_eq!(claude_body["system"], json!("LEADING_SYS"));
    let claude_turns = claude_body["messages"].as_array().unwrap();
    let claude_last = claude_turns.last().unwrap();
    assert_eq!(claude_last["role"], "user");
    let claude_last_text = claude_last["content"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(claude_last_text.contains("POST_HISTORY_GUARD"));
}

#[test]
fn openai_strips_gemini_top_k_and_anthropic_forwards_sampling_params() {
    let payload = json!({
        "model": "deepseek-chat",
        "temperature": 0.9,
        "top_p": 0.95,
        "top_k": 64,
        "stop": ["</end>"],
        "max_tokens": 4096,
        "stream": true,
        "messages": [{"role": "user", "content": "hi"}]
    });

    let (_, openai_body) = request(Api::OpenaiChat, "https://example.invalid/v1", &payload).unwrap();
    assert!(openai_body.get("top_k").is_none(), "OpenAI Chat must strip Gemini-only top_k");
    assert_eq!(openai_body["top_p"], json!(0.95));

    let (_, claude_body) = request(Api::Anthropic, "https://example.invalid", &payload).unwrap();
    assert_eq!(claude_body["top_p"], json!(0.95));
    assert_eq!(claude_body["top_k"], json!(64));
    assert_eq!(claude_body["stop_sequences"], json!(["</end>"]));

    let mut thinking_payload = payload.clone();
    thinking_payload["thinking"] = json!({"type": "enabled"});
    let (_, claude_think_body) =
        request(Api::Anthropic, "https://example.invalid", &thinking_payload).unwrap();
    assert!(claude_think_body.get("temperature").is_none());
    assert!(claude_think_body.get("top_p").is_none());
}
