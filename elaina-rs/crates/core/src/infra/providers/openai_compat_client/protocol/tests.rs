use super::*;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::infra::providers::openai_stream::ChatStreamEvent;
use futures::StreamExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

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
async fn all_protocols_send_real_http_with_their_auth_and_decode_replies() {
    for api in APIS {
        let (url, task) = server(vec![final_reply(api).to_string()]).await;
        assert_eq!(
            client(url, api)
                .chat("fixture", "system", "question")
                .await
                .unwrap(),
            "你好"
        );
        let requests = task.await.unwrap();
        let (headers, body) = &requests[0];
        let lower = headers.to_ascii_lowercase();
        assert!(lower.contains(match api {
            Api::Anthropic => "x-api-key: fixture-secret",
            Api::Gemini => "x-goog-api-key: fixture-secret",
            _ => "authorization: bearer fixture-secret",
        }));
        assert!(headers.starts_with(match api {
            Api::OpenaiChat => "POST /chat/completions ",
            Api::OpenaiResponses => "POST /responses ",
            Api::Anthropic => "POST /v1/messages ",
            Api::Gemini => "POST /v1beta/models/fixture:generateContent ",
            Api::Ollama => "POST /api/chat ",
            Api::AzureOpenai => "POST /openai/v1/chat/completions ",
        }));
        match api {
            Api::OpenaiResponses => {
                assert_eq!(body["instructions"], "system");
                assert_eq!(body["input"][0]["content"][0]["type"], "input_text");
                assert_eq!(body["max_output_tokens"], 4096);
                assert_eq!(body["store"], false);
            }
            Api::Anthropic => {
                assert_eq!(body["system"], "system");
                assert_eq!(body["messages"][0]["content"][0]["text"], "question");
                assert!(lower.contains("anthropic-version: 2023-06-01"));
            }
            Api::Gemini => {
                assert_eq!(body["systemInstruction"]["parts"][0]["text"], "system");
                assert_eq!(body["contents"][0]["parts"][0]["text"], "question");
            }
            Api::Ollama => {
                assert_eq!(body["options"]["num_predict"], 4096);
                assert_eq!(body["stream"], false);
            }
            _ => assert_eq!(body["messages"][1]["content"], "question"),
        }
    }
}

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
                .chat_agent("fixture", "system", &messages, Some(&tools), None)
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
            .chat_agent("fixture", "system", &messages, Some(&tools), None)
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
            .chat_agent_stream(
                "fixture",
                "system",
                &[json!({"role":"user","content":"question"})],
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
fn native_stream_errors_truncation_and_size_limits_are_not_silent_success() {
    for api in [
        Api::OpenaiResponses,
        Api::Anthropic,
        Api::Gemini,
        Api::Ollama,
    ] {
        let mut decoder = streaming::Decoder::new(api);
        assert!(decoder.finish().is_err());
        let error = if api == Api::Ollama {
            "{\"error\":\"secret\"}\n"
        } else {
            "data: {\"error\":\"secret\"}\n\n"
        };
        let message = decoder.push(error.as_bytes()).unwrap_err().to_string();
        assert!(!message.contains("secret"));
        let mut decoder = streaming::Decoder::new(api);
        assert!(decoder.push(&vec![b'x'; 1024 * 1024 + 1]).is_err());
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
async fn provider_type_survives_runtime_document_persistence() {
    use crate::infra::loader::config::load_runtime_config;
    // Runtime settings serialize the provider map directly; the document reader
    // must also understand the new field under the actual persisted layout.
    let raw = r#"
runtime:
  providers:
    Claude:
      api_type: anthropic
      base_url: https://api.anthropic.com/v1
      api_key: fixture
"#;
    let dir = std::env::temp_dir().join(crate::interface::new_protocol_id("provider-type-test"));
    std::fs::create_dir_all(&dir).unwrap();
    let mut document: serde_yaml::Value =
        serde_yaml::from_str(crate::infra::loader::config::DEFAULT_SETTING_YAML).unwrap();
    let patch: serde_yaml::Value = serde_yaml::from_str(raw).unwrap();
    document["runtime"]["providers"] = patch["runtime"]["providers"].clone();
    std::fs::write(
        dir.join("setting.yaml"),
        serde_yaml::to_string(&document).unwrap(),
    )
    .unwrap();
    let config = load_runtime_config(&dir).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(config.providers["Claude"].api_type, Api::Anthropic);
}

#[tokio::test]
async fn malformed_native_inventories_fail_without_panicking_or_erasing_existing_entries() {
    use crate::infra::providers::model_catalog::ModelCatalogStore;
    for api in [Api::Gemini, Api::Ollama] {
        let (url, task) = server(vec![json!({"models":[42]}).to_string()]).await;
        let store = ModelCatalogStore::in_memory();
        store
            .upsert_manual_with_api_type("fixture", "kept", &url, "fixture-secret", api)
            .unwrap();
        let entry = store
            .refresh_with_api_type("fixture", &url, "fixture-secret", api)
            .await
            .unwrap();
        assert!(entry.last_error.is_some());
        assert_eq!(entry.models[0].id, "kept");
        task.await.unwrap();
    }
}

#[tokio::test]
async fn custom_auth_headers_are_never_forwarded_to_a_redirect() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buf = [0; 8192];
        socket.read(&mut buf).await.unwrap();
        socket.write_all(b"HTTP/1.1 307 Temporary Redirect\r\nLocation: http://127.0.0.1:1/credential-trap\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await.unwrap();
    });
    let error = client(url, Api::Anthropic)
        .chat("fixture", "system", "user")
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("307"), "{error}");
    assert!(!error.contains("fixture-secret"));
    task.await.unwrap();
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
async fn model_parameters_reach_each_native_protocol_without_cross_model_leakage() {
    use crate::infra::loader::config::RuntimeConfig;
    for api in [
        Api::OpenaiChat,
        Api::OpenaiResponses,
        Api::Anthropic,
        Api::Gemini,
        Api::Ollama,
        Api::AzureOpenai,
    ] {
        let (url, task) = server(vec![final_reply(api).to_string(); 3]).await;
        let mut config = RuntimeConfig::default();
        config.providers.insert("fixture".into(), serde_json::from_value(json!({
            "api_type": api, "base_url": url, "api_key": "fixture", "max_tokens": 4096,
            "temperature": 0.7, "timeout_seconds": 5,
            "model_parameters": {"small": {"max_tokens": 512,"temperature":0.2}, "large": {"max_tokens": 8192,"temperature":0.9}}
        })).unwrap());
        let restored: RuntimeConfig =
            serde_json::from_value(serde_json::to_value(config).unwrap()).unwrap();
        let client = crate::infra::providers::client_factory::build_clients(&restored)
            .remove("fixture")
            .unwrap();
        client.chat("small", "system", "hello").await.unwrap();
        client.chat("large", "system", "hello").await.unwrap();
        client.chat("legacy", "system", "hello").await.unwrap();
        for ((_, body), (max, temperature)) in
            task.await
                .unwrap()
                .iter()
                .zip([(512, 0.2), (8192, 0.9), (4096, 0.7)])
        {
            let (tokens, temp) = match api {
                Api::OpenaiResponses => (&body["max_output_tokens"], &body["temperature"]),
                Api::Gemini => (
                    &body["generationConfig"]["maxOutputTokens"],
                    &body["generationConfig"]["temperature"],
                ),
                Api::Ollama => (
                    &body["options"]["num_predict"],
                    &body["options"]["temperature"],
                ),
                _ => (&body["max_tokens"], &body["temperature"]),
            };
            assert_eq!(tokens, max, "{api:?}");
            assert_eq!(temp, temperature, "{api:?}");
        }
    }
}

#[tokio::test]
async fn model_parameters_apply_to_vision_tools_and_streaming() {
    use crate::infra::loader::config::ModelRequestParameters;
    let sse = "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":null}]}\n\ndata: [DONE]\n\n";
    let (url, task) = server(
        vec![final_reply(Api::OpenaiChat).to_string(); 2]
            .into_iter()
            .chain([sse.into()])
            .collect(),
    )
    .await;
    let client =
        client(url, Api::OpenaiChat).with_model_parameters(std::collections::HashMap::from([(
            "small".into(),
            ModelRequestParameters {
                max_tokens: Some(512),
                temperature: Some(0.25),
                timeout_seconds: Some(5),
            },
        )]));
    client
        .chat_vision("small", "system", "describe", &[])
        .await
        .unwrap();
    client
        .chat_agent(
            "small",
            "system",
            &[json!({"role":"user","content":"hi"})],
            None,
            Some(8000),
        )
        .await
        .unwrap();
    let mut stream = client
        .chat_agent_event_stream_with_tools_and_thinking(
            "small",
            "system",
            &[json!({"role":"user","content":"hi"})],
            None,
            None,
            None,
        )
        .await
        .unwrap();
    while let Some(event) = stream.next().await {
        event.unwrap();
    }
    for (_, body) in task.await.unwrap() {
        assert_eq!(body["max_tokens"], 512);
        assert_eq!(body["temperature"], 0.25);
    }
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
    task.await.unwrap();
}
