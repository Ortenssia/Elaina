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
            Api::ComfyUi => unreachable!("ComfyUI is image-only"),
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
            api_keys: Vec::new(),
            api_key_strategy: Default::default(),
        auto_prune_exhausted_keys: false,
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
        json!({"thinkingLevel": "high", "includeThoughts": true})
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
    assert_eq!(m.cached_tokens, Some(8_800));
    assert_eq!(m.completion_tokens, 720);
    assert!((m.cache_hit_ratio.unwrap() - 0.8).abs() < 0.001);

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
    assert_eq!(cm.cached_tokens, Some(9_000));
    assert_eq!(cm.completion_tokens, 450);
    assert!((cm.cache_hit_ratio.unwrap() - 0.9).abs() < 0.001);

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
    assert_eq!(
        claude_body["system"],
        json!([{"type": "text", "text": "LEADING_SYS", "cache_control": {"type": "ephemeral"}}])
    );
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
    // Anthropic Claude 4.x rejects simultaneous `temperature` + `top_p`; keep `temperature` when present.
    assert_eq!(claude_body["temperature"], json!(0.9));
    assert!(claude_body.get("top_p").is_none());
    assert_eq!(claude_body["top_k"], json!(64));
    assert_eq!(claude_body["stop_sequences"], json!(["</end>"]));

    // When `temperature` is omitted, Anthropic forwards `top_p` cleanly without conflict.
    let mut top_p_only = payload.clone();
    top_p_only.as_object_mut().unwrap().remove("temperature");
    let (_, claude_top_p_body) =
        request(Api::Anthropic, "https://example.invalid", &top_p_only).unwrap();
    assert!(claude_top_p_body.get("temperature").is_none());
    assert_eq!(claude_top_p_body["top_p"], json!(0.95));

    let mut thinking_payload = payload.clone();
    thinking_payload["thinking"] = json!({"type": "enabled"});
    let (_, claude_think_body) =
        request(Api::Anthropic, "https://example.invalid", &thinking_payload).unwrap();
    assert!(claude_think_body.get("temperature").is_none());
    assert!(claude_think_body.get("top_p").is_none());
}

#[test]
fn native_stream_decoders_emit_tool_call_deltas_when_enabled() {
    // 1. Vertex AI / Gemini functionCall succeeds when allow_tool_calls=true and rejects when false
    let vertex_sse = concat!(
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"先想一想\",\"thought\":true}]}}]}\n\n",
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"functionCall\":{\"name\":\"soliumbra_reply\",\"args\":{\"think_nya\":\"悄悄思考\",\"game\":\"雨声落在窗沿。\"}}}]},\"finishReason\":\"STOP\"}]}\n\n"
    );
    let mut strict_dec = streaming::Decoder::new(Api::VertexAi);
    assert!(strict_dec.push(vertex_sse.as_bytes()).is_err());

    let mut tool_dec = streaming::Decoder::new_with_tools(Api::VertexAi, true);
    let events = tool_dec.push(vertex_sse.as_bytes()).unwrap();
    assert!(events
        .iter()
        .any(|e| matches!(e, ChatStreamEvent::ReasoningDelta { text, .. } if text == "先想一想")));
    assert!(events.iter().any(|e| matches!(
        e,
        ChatStreamEvent::ToolCallDelta {
            tool_index: 0,
            name: Some(n),
            arguments: Some(a),
            ..
        } if n == "soliumbra_reply" && a.contains("雨声落在窗沿")
    )));
    assert!(tool_dec.is_done());

    // 2. Anthropic tool_use + input_json_delta emits incremental ToolCallDelta events
    let claude_sse = concat!(
        "data: {\"type\":\"content_block_start\",\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_1\",\"name\":\"soliumbra_reply\",\"input\":{}}}\n\n",
        "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"game\\\":\\\"\"}}\n\n",
        "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"晚风轻拂\\\"}\"}}\n\n",
        "data: {\"type\":\"content_block_stop\"}\n\n",
        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\"}}\n\n",
        "data: {\"type\":\"message_stop\"}\n\n"
    );
    let mut claude_dec = streaming::Decoder::new_with_tools(Api::Anthropic, true);
    let c_events = claude_dec.push(claude_sse.as_bytes()).unwrap();
    let merged_args: String = c_events
        .iter()
        .filter_map(|e| match e {
            ChatStreamEvent::ToolCallDelta {
                arguments: Some(a), ..
            } => Some(a.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(merged_args, "{\"game\":\"晚风轻拂\"}");
    assert!(claude_dec.is_done());
}

#[test]
fn deepseek_spreset_tools_populates_reasoning_content_while_gemini_relay_keeps_google_fields() {
    let spreset_payload = json!({
        "model": "deepseek-flash",
        "stream": true,
        "tools": [{
            "type": "function",
            "function": { "name": "soliumbra_reply", "parameters": { "type": "object" } }
        }],
        "tool_choice": "required",
        "toolConfig": { "functionCallingConfig": { "mode": "ANY" } },
        "messages": [
            { "role": "system", "content": "Narrator" },
            { "role": "user", "content": "继续" },
            {
                "role": "assistant",
                "thoughtSignature": "skip_thought_signature_validator",
                "tool_calls": [{
                    "id": "call_sync_final",
                    "type": "function",
                    "function": { "name": "context", "arguments": "{}" },
                    "signature": "skip_thought_signature_validator",
                    "extra_content": { "google": { "thoughtSignature": "skip_thought_signature_validator" } }
                }]
            },
            { "role": "tool", "tool_call_id": "call_sync_final", "name": "context", "content": "ok" }
        ]
    });

    // 1. DeepSeek gets `reasoning_content` + `content: ""` and strips Gemini-only fields
    let (_, ds_body) = request(
        Api::OpenaiChat,
        "https://api.deepseek.com/v1",
        &spreset_payload,
    )
    .unwrap();
    assert!(ds_body.get("toolConfig").is_none());
    let ds_ast = &ds_body["messages"][2];
    assert_eq!(ds_ast["reasoning_content"], json!("…"));
    assert_eq!(ds_ast["content"], json!(""));
    assert!(ds_ast.get("thoughtSignature").is_none());
    assert!(ds_ast["tool_calls"][0].get("signature").is_none());
    assert!(ds_ast["tool_calls"][0].get("extra_content").is_none());

    // 2. Gemini via OpenAI-compat relay preserves `toolConfig`, `thoughtSignature`, and `extra_content`
    let mut gem_payload = spreset_payload.clone();
    gem_payload["model"] = json!("gemini-4-hydrogen");
    let (_, gem_body) = request(
        Api::OpenaiChat,
        "https://relay.example.invalid/v1",
        &gem_payload,
    )
    .unwrap();
    assert!(gem_body.get("toolConfig").is_some());
    let gem_ast = &gem_body["messages"][2];
    assert_eq!(gem_ast["thoughtSignature"], json!("skip_thought_signature_validator"));
    assert!(gem_ast.get("reasoning_content").is_none());
    assert!(gem_ast["tool_calls"][0].get("extra_content").is_some());
}

fn count_anthropic_ephemeral_breakpoints(body: &Value) -> usize {
    let sys_count = body["system"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|b| b["cache_control"]["type"] == "ephemeral")
        .count();
    let tool_count = body["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["cache_control"]["type"] == "ephemeral")
        .count();
    let msg_count = body["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|m| m["content"].as_array().into_iter().flatten())
        .filter(|b| b["cache_control"]["type"] == "ephemeral")
        .count();
    sys_count + tool_count + msg_count
}

#[test]
fn anthropic_kv_cache_breakpoints_cover_system_last_tool_and_history_boundary_within_limit() {
    let payload = json!({
        "model": "claude-sonnet-4-20250514",
        "max_tokens": 4096,
        "temperature": 0.8,
        "stream": true,
        "tools": [
            {"type": "function", "function": {"name": "tool_a", "description": "A", "parameters": {"type": "object"}}},
            {"type": "function", "function": {"name": "tool_b", "description": "B", "parameters": {"type": "object"}}}
        ],
        "messages": [
            {"role": "system", "content": "Static system prompt."},
            {"role": "user", "content": "Turn 1 user"},
            {"role": "assistant", "content": "Turn 1 assistant"},
            {"role": "user", "content": "Turn 2 user"},
            {"role": "assistant", "content": "Turn 2 assistant"},
            {"role": "user", "content": "Turn 3 user"}
        ]
    });

    let (_, out) = request(Api::Anthropic, "https://api.anthropic.com", &payload).unwrap();
    assert_eq!(
        out["system"],
        json!([{"type": "text", "text": "Static system prompt.", "cache_control": {"type": "ephemeral"}}])
    );
    assert!(out["tools"][0].get("cache_control").is_none());
    assert_eq!(
        out["tools"][1]["cache_control"],
        json!({"type": "ephemeral"})
    );
    let turns = out["messages"].as_array().unwrap();
    assert_eq!(turns.len(), 5);
    // Quantized anchor = index 1 ("Turn 1 assistant"), trailing warm step = index 3 ("Turn 2 assistant").
    assert_eq!(
        turns[1]["content"][0]["cache_control"],
        json!({"type": "ephemeral"})
    );
    assert_eq!(
        turns[3]["content"][0]["cache_control"],
        json!({"type": "ephemeral"})
    );
    assert!(turns[0]["content"][0].get("cache_control").is_none());
    assert!(turns[2]["content"][0].get("cache_control").is_none());
    assert!(turns[4]["content"][0].get("cache_control").is_none());
    let total = count_anthropic_ephemeral_breakpoints(&out);
    assert_eq!(total, 4);
    assert!(total <= 4);

    // Empty system must be omitted and <3 turns must not inject message breakpoint.
    let short_payload = json!({
        "model": "claude-sonnet-4-20250514",
        "max_tokens": 1024,
        "messages": [
            {"role": "user", "content": "Hello"},
            {"role": "assistant", "content": "Hi"}
        ]
    });
    let (_, short_out) =
        request(Api::Anthropic, "https://api.anthropic.com", &short_payload).unwrap();
    assert!(short_out.get("system").is_none());
    assert_eq!(count_anthropic_ephemeral_breakpoints(&short_out), 0);

    // Thinking block must never receive cache_control; pre-existing breakpoints respect <= 4 cap.
    let native_heavy = json!({
        "model": "claude-sonnet-4-20250514",
        "max_tokens": 4096,
        "messages": [
            {"role": "system", "content": "Sys"},
            {"role": "user", "content": "u1"},
            {"role": "assistant", "content": "a1", "_native": {"anthropic": [
                {"type": "text", "text": "cached-1", "cache_control": {"type": "ephemeral"}},
                {"type": "text", "text": "cached-2", "cache_control": {"type": "ephemeral"}},
                {"type": "thinking", "thinking": "secret", "signature": "sig"}
            ]}},
            {"role": "user", "content": "u2"},
            {"role": "assistant", "content": "a2", "_native": {"anthropic": [
                {"type": "text", "text": "cached-3", "cache_control": {"type": "ephemeral"}},
                {"type": "text", "text": "cached-4", "cache_control": {"type": "ephemeral"}}
            ]}},
            {"role": "user", "content": "u3"}
        ]
    });
    let (_, capped) =
        request(Api::Anthropic, "https://api.anthropic.com", &native_heavy).unwrap();
    assert!(
        count_anthropic_ephemeral_breakpoints(&capped) <= 4,
        "total Anthropic ephemeral breakpoints must never exceed 4"
    );
}

#[test]
fn openai_chat_cross_model_guardrails_and_relay_sampling_params() {
    // 1. Claude on OpenAI-compat relay: temperature clamped <= 1.0, relay keeps repetition_penalty & min_p.
    let claude_relay_payload = json!({
        "model": "Claude-Sonnet-4-5",
        "temperature": 1.35,
        "max_tokens": 16384,
        "repetition_penalty": 1.12,
        "min_p": 0.05,
        "messages": [{"role": "user", "content": "hi"}]
    });
    let (_, claude_relay) = request(
        Api::OpenaiChat,
        "https://relay.example.invalid/v1",
        &claude_relay_payload,
    )
    .unwrap();
    assert_eq!(claude_relay["temperature"], json!(1.0));
    assert_eq!(claude_relay["max_tokens"], json!(16384));
    assert_eq!(claude_relay["repetition_penalty"], json!(1.12));
    assert_eq!(claude_relay["min_p"], json!(0.05));

    // Strict native OpenAI / Anthropic / Azure endpoints omit repetition_penalty & min_p.
    for (api, url) in [
        (Api::OpenaiChat, "https://api.openai.com/v1"),
        (Api::OpenaiChat, "https://api.anthropic.com/v1"),
        (Api::AzureOpenai, "https://demo.openai.azure.com"),
        (Api::Anthropic, "https://api.anthropic.com"),
    ] {
        let (_, strict) = request(api, url, &claude_relay_payload).unwrap();
        assert!(
            strict.get("repetition_penalty").is_none(),
            "{api:?} {url} must omit repetition_penalty"
        );
        assert!(
            strict.get("min_p").is_none(),
            "{api:?} {url} must omit min_p"
        );
    }

    // 2. DeepSeek standard chat: temperature clamped <= 1.5, excessive max_tokens clamped <= 8192.
    let ds_chat_payload = json!({
        "model": "deepseek-chat",
        "temperature": 1.9,
        "max_tokens": 65536,
        "repetition_penalty": 0.0,
        "min_p": 0.0,
        "messages": [{"role": "user", "content": "hi"}]
    });
    let (_, ds_chat) = request(
        Api::OpenaiChat,
        "https://relay.example.invalid/v1",
        &ds_chat_payload,
    )
    .unwrap();
    assert_eq!(ds_chat["temperature"], json!(1.5));
    assert_eq!(ds_chat["max_tokens"], json!(8192));
    assert!(ds_chat.get("repetition_penalty").is_none());
    assert!(ds_chat.get("min_p").is_none());

    // 3. DeepSeek reasoner / R1: preserves 16384, clamps 65536 to 32768, clamps temp <= 1.5.
    let ds_r1_ok = json!({
        "model": "deepseek-r1-250528",
        "temperature": 1.2,
        "max_tokens": 16384,
        "messages": [{"role": "user", "content": "hi"}]
    });
    let (_, r1_ok_out) =
        request(Api::OpenaiChat, "https://relay.example.invalid/v1", &ds_r1_ok).unwrap();
    assert_eq!(r1_ok_out["temperature"], json!(1.2));
    assert_eq!(r1_ok_out["max_tokens"], json!(16384));

    let ds_reasoner_big = json!({
        "model": "deepseek-reasoner",
        "temperature": 1.85,
        "max_tokens": 65535,
        "messages": [{"role": "user", "content": "hi"}]
    });
    let (_, reasoner_out) = request(
        Api::OpenaiChat,
        "https://relay.example.invalid/v1",
        &ds_reasoner_big,
    )
    .unwrap();
    assert_eq!(reasoner_out["temperature"], json!(1.5));
    assert_eq!(reasoner_out["max_tokens"], json!(32768));
}

#[test]
fn anthropic_and_gemini_vertex_anchor_leading_assistant_and_system_only_chatsquash() {
    // 1. Turn-1 leading assistant (`first_mes`) under Native role merge must prepend a `user` anchor.
    let turn1_payload = json!({
        "model": "claude-sonnet-4-20250514",
        "max_tokens": 2048,
        "temperature": 0.8,
        "messages": [
            {"role": "system", "content": "Card System Prompt"},
            {"role": "assistant", "content": "Opening greeting first_mes"},
            {"role": "user", "content": "Player Turn 1"}
        ]
    });

    let (_, claude_t1) =
        request(Api::Anthropic, "https://api.anthropic.com", &turn1_payload).unwrap();
    let claude_turns = claude_t1["messages"].as_array().unwrap();
    assert_eq!(claude_turns.len(), 3);
    assert_eq!(claude_turns[0]["role"], json!("user"));
    assert_eq!(claude_turns[0]["content"][0]["text"], json!("[Start]"));
    assert_eq!(claude_turns[1]["role"], json!("assistant"));
    assert_eq!(
        claude_turns[1]["content"][0]["text"],
        json!("Opening greeting first_mes")
    );
    assert_eq!(claude_turns[2]["role"], json!("user"));

    for api in [Api::Gemini, Api::VertexAi] {
        let mut payload = turn1_payload.clone();
        payload["model"] = json!("gemini-2.5-pro");
        let (_, body) = request(api, "https://example.invalid", &payload).unwrap();
        let contents = body["contents"].as_array().unwrap();
        assert_eq!(contents.len(), 3, "{api:?}");
        assert_eq!(contents[0]["role"], json!("user"), "{api:?}");
        assert_eq!(contents[0]["parts"][0]["text"], json!("[Start]"), "{api:?}");
        assert_eq!(contents[1]["role"], json!("model"), "{api:?}");
        assert_eq!(contents[2]["role"], json!("user"), "{api:?}");
    }

    // 2. System-only ChatSquash must emit a non-empty `user` turn instead of empty `messages`/`contents`.
    let squash_payload = json!({
        "model": "claude-sonnet-4-20250514",
        "max_tokens": 2048,
        "messages": [
            {"role": "system", "content": "SQUASHED_FULL_PROMPT"}
        ]
    });

    let (_, claude_sq) =
        request(Api::Anthropic, "https://api.anthropic.com", &squash_payload).unwrap();
    assert!(claude_sq.get("system").is_none());
    let claude_sq_turns = claude_sq["messages"].as_array().unwrap();
    assert_eq!(claude_sq_turns.len(), 1);
    assert_eq!(claude_sq_turns[0]["role"], json!("user"));
    assert_eq!(
        claude_sq_turns[0]["content"][0]["text"],
        json!("SQUASHED_FULL_PROMPT")
    );

    for api in [Api::Gemini, Api::VertexAi] {
        let mut payload = squash_payload.clone();
        payload["model"] = json!("gemini-2.5-pro");
        let (_, body) = request(api, "https://example.invalid", &payload).unwrap();
        assert!(body.get("systemInstruction").is_none(), "{api:?}");
        let contents = body["contents"].as_array().unwrap();
        assert_eq!(contents.len(), 1, "{api:?}");
        assert_eq!(contents[0]["role"], json!("user"), "{api:?}");
        assert_eq!(
            contents[0]["parts"][0]["text"],
            json!("SQUASHED_FULL_PROMPT"),
            "{api:?}"
        );
    }
}

fn anthropic_message_breakpoint_indices(body: &Value) -> Vec<usize> {
    body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .filter(|(_, m)| {
            m["content"]
                .as_array()
                .is_some_and(|blocks| blocks.iter().any(|b| b["cache_control"]["type"] == "ephemeral"))
        })
        .map(|(i, _)| i)
        .collect()
}

#[test]
fn anthropic_quantized_and_trailing_history_breakpoints_stay_aligned_across_consecutive_turns() {
    let build_turns_payload = |turn_count: usize| -> Value {
        let mut msgs = vec![json!({"role": "system", "content": "Static system prompt"})];
        for i in 0..turn_count {
            let role = if i % 2 == 0 { "user" } else { "assistant" };
            msgs.push(json!({"role": role, "content": format!("msg-{i}")}));
        }
        json!({
            "model": "claude-sonnet-4-20250514",
            "max_tokens": 4096,
            "tools": [
                {"type": "function", "function": {"name": "tool_a", "description": "A", "parameters": {"type": "object"}}}
            ],
            "messages": msgs
        })
    };

    let (_, out5) = request(Api::Anthropic, "https://api.anthropic.com", &build_turns_payload(5)).unwrap();
    let (_, out7) = request(Api::Anthropic, "https://api.anthropic.com", &build_turns_payload(7)).unwrap();
    let (_, out9) = request(Api::Anthropic, "https://api.anthropic.com", &build_turns_payload(9)).unwrap();
    let (_, out11) = request(Api::Anthropic, "https://api.anthropic.com", &build_turns_payload(11)).unwrap();

    let bp5 = anthropic_message_breakpoint_indices(&out5);
    let bp7 = anthropic_message_breakpoint_indices(&out7);
    let bp9 = anthropic_message_breakpoint_indices(&out9);
    let bp11 = anthropic_message_breakpoint_indices(&out11);

    // Consecutive turns share quantized anchor (5 & 7 share 1; 7 warms 5; 9 & 11 share 5; 11 warms 9).
    assert_eq!(bp5, vec![1, 3]);
    assert_eq!(bp7, vec![1, 5]);
    assert_eq!(bp9, vec![5, 7]);
    assert_eq!(bp11, vec![5, 9]);

    // Every step overlaps with a breakpoint warmed on the immediately preceding turn (zero boundary misses).
    assert!(bp5.contains(&bp7[0]));
    assert!(bp7.contains(&bp9[0]));
    assert!(bp9.contains(&bp11[0]));

    // Total ephemeral breakpoints (system + last tool + 2 history) never exceed 4.
    for out in [&out5, &out7, &out9, &out11] {
        assert!(count_anthropic_ephemeral_breakpoints(out) <= 4);
    }
}

#[test]
fn openai_chat_claude_relay_injects_cache_control_safely_and_skips_spreset_multimodal_and_non_claude() {
    let long_system = "S".repeat(1200);
    let base_messages = vec![
        json!({"role": "system", "content": long_system}),
        json!({"role": "user", "content": "u0"}),
        json!({"role": "assistant", "content": "a1"}),
        json!({"role": "user", "content": "u2"}),
        json!({"role": "assistant", "content": "a3"}),
        json!({"role": "user", "content": "u4"}),
    ];

    // 1. Claude on OpenAI-compat relay upgrades long system (>=1024 chars) + quantized history anchor.
    let claude_payload = json!({
        "model": "anthropic/claude-sonnet-4",
        "max_tokens": 4096,
        "messages": base_messages,
    });
    let (_, claude_out) = request(
        Api::OpenaiChat,
        "https://openrouter.ai/api/v1",
        &claude_payload,
    )
    .unwrap();
    let c_msgs = claude_out["messages"].as_array().unwrap();
    assert_eq!(
        c_msgs[0]["content"][0]["cache_control"],
        json!({"type": "ephemeral"})
    );
    // Conv indices are [1, 2, 3, 4, 5] -> quantized anchor is conv[1] = msgs[2] ("a1").
    assert_eq!(
        c_msgs[2]["content"],
        json!([{"type": "text", "text": "a1", "cache_control": {"type": "ephemeral"}}])
    );
    // Other turns stay bare strings (at most 2 upgraded messages).
    assert_eq!(c_msgs[1]["content"], json!("u0"));
    assert_eq!(c_msgs[4]["content"], json!("a3"));
    assert_eq!(c_msgs[5]["content"], json!("u4"));

    // 2. Short system (<1024 chars) is NOT upgraded.
    let short_sys_payload = json!({
        "model": "claude-3-7-sonnet",
        "max_tokens": 4096,
        "messages": [
            {"role": "system", "content": "short"},
            {"role": "user", "content": "u0"},
            {"role": "assistant", "content": "a1"},
            {"role": "user", "content": "u2"}
        ]
    });
    let (_, short_out) = request(
        Api::OpenaiChat,
        "https://relay.example.invalid/v1",
        &short_sys_payload,
    )
    .unwrap();
    assert_eq!(short_out["messages"][0]["content"], json!("short"));
    assert_eq!(
        short_out["messages"][2]["content"][0]["cache_control"],
        json!({"type": "ephemeral"})
    );

    // 3. Existing SPreset cache_control leaves messages 100% untouched (no double-injection).
    let mut spreset_payload = claude_payload.clone();
    spreset_payload["messages"][4]["content"] = json!([
        {"type": "text", "text": "a3", "cache_control": {"type": "ephemeral"}}
    ]);
    let (_, spreset_out) = request(
        Api::OpenaiChat,
        "https://openrouter.ai/api/v1",
        &spreset_payload,
    )
    .unwrap();
    assert!(spreset_out["messages"][0]["content"].is_string());
    assert_eq!(spreset_out["messages"][2]["content"], json!("a1"));
    assert_eq!(
        spreset_out["messages"][4]["content"][0]["cache_control"],
        json!({"type": "ephemeral"})
    );

    // 4. Multimodal array content on quantized anchor is never mutated.
    let mut multimodal_payload = claude_payload.clone();
    multimodal_payload["messages"][2]["content"] = json!([
        {"type": "text", "text": "see image"},
        {"type": "image_url", "image_url": {"url": "data:image/png;base64,YQ=="}}
    ]);
    let (_, mm_out) = request(
        Api::OpenaiChat,
        "https://openrouter.ai/api/v1",
        &multimodal_payload,
    )
    .unwrap();
    assert_eq!(
        mm_out["messages"][2]["content"],
        multimodal_payload["messages"][2]["content"]
    );

    // 5. Non-Claude models (gpt-4o, deepseek-chat) receive zero cache_control injection.
    for non_claude in ["gpt-4o", "deepseek-chat"] {
        let mut p = claude_payload.clone();
        p["model"] = json!(non_claude);
        let (_, out) = request(Api::OpenaiChat, "https://relay.example.invalid/v1", &p).unwrap();
        assert!(
            out["messages"][0]["content"].is_string(),
            "{non_claude} must not upgrade system message"
        );
        assert_eq!(
            out["messages"][2]["content"],
            json!("a1"),
            "{non_claude} must not upgrade history message"
        );
    }
}
