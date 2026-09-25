use super::connection::TtsConnection;
use super::{assets::*, gpt_sovits::*, identity::*, style_bert::*, text::*};
use crate::interface::StyleBertVoiceTuning;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[test]
fn outfit_semantic_moods_reach_provider_specific_styles_and_audio() {
    assert_eq!(style_from_mood("Gentle"), "Gentle");
    assert_eq!(style_from_mood("Proud"), "Proud");
    assert_eq!(
        resolve_ref_audio("Gentle")
            .parent()
            .and_then(std::path::Path::file_name)
            .and_then(|name| name.to_str()),
        Some("Gentle")
    );
    assert_eq!(
        resolve_ref_audio("Proud")
            .parent()
            .and_then(std::path::Path::file_name)
            .and_then(|name| name.to_str()),
        Some("Sumg")
    );
}

// ── GPT-SoVITS weight activation regression tests (Step 9) ──

#[tokio::test]
async fn ambiguous_gpt_sovits_default_is_rejected_before_dispatch() {
    let error = ensure_gpt_sovits_weights(
        "gpt-sovits-v2proplus",
        "default",
        &connection("http://127.0.0.1:1"),
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("explicit"));
}

#[tokio::test]
async fn concurrent_weight_pairs_are_serialized_per_endpoint() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let requests = Arc::new(tokio::sync::Mutex::new(Vec::<String>::new()));
    let server_requests = requests.clone();
    let server = tokio::spawn(async move {
        let mut handlers = Vec::new();
        for _ in 0..4 {
            let (mut socket, _) = listener.accept().await.unwrap();
            let requests = server_requests.clone();
            handlers.push(tokio::spawn(async move {
                let mut buffer = vec![0_u8; 4096];
                let read = socket.read(&mut buffer).await.unwrap();
                let request = String::from_utf8_lossy(&buffer[..read]);
                let request_line = request.lines().next().unwrap_or_default().to_string();
                requests.lock().await.push(request_line.clone());
                if request_line.contains("/set_gpt_weights") {
                    tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                }
                socket
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await
                    .unwrap();
            }));
        }
        for handler in handlers {
            handler.await.unwrap();
        }
    });

    let provider = format!("test-serialized-{}", address.port());
    let connection = connection(&format!("http://{address}"));
    let first = ensure_gpt_sovits_weights(&provider, "a_gpt.ckpt|a_sovits.pth", &connection);
    let second = ensure_gpt_sovits_weights(
        "another-provider-alias",
        "b_gpt.ckpt|b_sovits.pth",
        &connection,
    );
    let (first_result, second_result) = tokio::join!(first, second);
    first_result.unwrap();
    second_result.unwrap();
    server.await.unwrap();

    let requests = requests.lock().await;
    assert_eq!(requests.len(), 4);
    let pair = |request: &str| {
        if request.contains("a_gpt") || request.contains("a_sovits") {
            'a'
        } else if request.contains("b_gpt") || request.contains("b_sovits") {
            'b'
        } else {
            '?'
        }
    };
    assert_eq!(pair(&requests[0]), pair(&requests[1]));
    assert_eq!(pair(&requests[2]), pair(&requests[3]));
    assert_ne!(pair(&requests[0]), pair(&requests[2]));
    assert!(requests[0].contains("/set_gpt_weights"));
    assert!(requests[1].contains("/set_sovits_weights"));
    assert!(requests[2].contains("/set_gpt_weights"));
    assert!(requests[3].contains("/set_sovits_weights"));
}

#[test]
fn style_bert_unknown_model_preserves_requested_style_for_compatibility() {
    let models = serde_json::json!({
        "0": {
            "model_path": "model_assets/Elaina/Elaina_default.safetensors",
            "style2id": { "Neutral": 0 }
        }
    });

    assert_eq!(
        resolve_style_bert_style_from_models(&models, "Elaina/missing", "Happy"),
        None
    );
}

#[test]
fn style_bert_maps_product_voice_details_to_request_values() {
    let values = style_bert_request_values(
        "1.25",
        Some(StyleBertVoiceTuning {
            rhythm_variation: 0.35,
            voice_variation: 0.55,
            pause_variation: 0.75,
        }),
    );
    assert_eq!(values.0, "0.8000");
    assert_eq!(values.1, "0.35");
    assert_eq!(values.2, "0.55");
    assert_eq!(values.3, "0.75");
}

#[test]
fn style_bert_request_values_use_safe_defaults_and_clamps() {
    assert_eq!(
        style_bert_request_values("invalid", None),
        (
            "1.0000".to_string(),
            "0.20".to_string(),
            "0.60".to_string(),
            "0.80".to_string(),
        )
    );
    assert_eq!(
        style_bert_request_values(
            "0.5",
            Some(StyleBertVoiceTuning {
                rhythm_variation: 2.0,
                voice_variation: 0.0,
                pause_variation: 3.0,
            }),
        ),
        (
            "1.3333".to_string(),
            "1.00".to_string(),
            "0.10".to_string(),
            "2.00".to_string(),
        )
    );
}

// ── detect_chunk_language tests ──

#[test]
fn chunk_language_punctuation_only_falls_back() {
    assert_eq!(detect_chunk_language("。！？", "ja"), "ja");
    assert_eq!(detect_chunk_language("。！？", "zh"), "zh");
}

// ── Sentence-based chunking tests (Step 5) ──

#[test]
fn split_text_for_tts_single_oversized_sentence_is_split() {
    let text = "这是一个非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常长的句子。";
    let chunks = split_text_for_tts(text, 30);
    assert!(chunks.len() >= 2, "oversized sentence should be split");
    for chunk in &chunks {
        assert!(chunk.chars().count() <= 30);
    }
}

#[test]
fn style_bert_prosody_assigns_stronger_pauses_to_semantic_boundaries() {
    let segments = plan_style_bert_prosody(
        "旅の話をもう少し聞かせてくださいね、次はどこへ行きますか？……少し考えます。",
        90,
        None,
    );

    assert_eq!(segments.len(), 3);
    assert_eq!(segments[0].text, "旅の話をもう少し聞かせてくださいね、");
    assert_eq!(segments[0].pause_after_ms, 90);
    assert_eq!(segments[1].text, "次はどこへ行きますか？……");
    assert_eq!(segments[1].pause_after_ms, 320);
    assert_eq!(segments[2].text, "少し考えます。");
    assert_eq!(segments[2].pause_after_ms, 0);
}

#[test]
fn style_bert_prosody_enforces_text_and_request_bounds() {
    let long_text = "はい。".repeat(60);
    let segments = plan_style_bert_prosody(&long_text, 90, None);

    assert!(segments.len() <= STYLE_BERT_MAX_PROSODY_SEGMENTS);
    assert_eq!(
        segments
            .iter()
            .map(|segment| segment.text.as_str())
            .collect::<String>(),
        long_text
    );
    assert!(segments
        .iter()
        .all(|segment| segment.text.chars().count() <= 90));
    assert_eq!(segments.last().unwrap().pause_after_ms, 0);
}

// ── Kana range consistency test (Step 13) ──

#[test]
fn is_kana_ranges_are_consistent() {
    // validate_japanese::has_japanese_kana and tts_preflight::is_kana
    // must agree on all four kana blocks.
    let test_chars = [
        // Hiragana
        ('あ', true), // U+3042
        ('ん', true), // U+3093
        // Katakana
        ('ア', true), // U+30A2
        ('ン', true), // U+30F3
        // Katakana Phonetic Extensions
        ('ㇰ', true), // U+31F0
        ('ㇿ', true), // U+31FF
        // Halfwidth Katakana
        ('ｦ', true), // U+FF66
        ('ﾝ', true), // U+FF9D (halfwidth N)
        // Non-kana
        ('你', false),
        ('A', false),
    ];
    for (ch, expected) in test_chars {
        let result = has_japanese_kana(&ch.to_string());
        assert_eq!(
            result, expected,
            "has_japanese_kana('{ch}' U+{:04X}) should be {expected}",
            ch as u32
        );
    }
}

fn connection(url: &str) -> TtsConnection {
    TtsConnection::new(url, Duration::from_secs(2)).unwrap()
}

async fn mock_tts(
    responses: Vec<(u16, String)>,
) -> (TtsConnection, tokio::task::JoinHandle<Vec<String>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let connection = connection(&format!("http://{}", listener.local_addr().unwrap()));
    let server = tokio::spawn(async move {
        let mut requests = Vec::new();
        for (status, body) in responses {
            let (mut socket, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let mut request = Vec::new();
            loop {
                let mut buffer = [0; 4096];
                let read = socket.read(&mut buffer).await.unwrap();
                assert!(read > 0);
                request.extend_from_slice(&buffer[..read]);
                if request.windows(4).any(|part| part == b"\r\n\r\n") {
                    break;
                }
            }
            requests.push(String::from_utf8(request).unwrap());
            let response = format!("HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            socket.write_all(response.as_bytes()).await.unwrap();
        }
        requests
    });
    (connection, server)
}

#[tokio::test]
async fn style_capabilities_are_isolated_by_endpoint() {
    let (first, first_server) =
        mock_tts(vec![(200, r#"{"0":{"style2id":{"Neutral":0}}}"#.into())]).await;
    let (second, second_server) =
        mock_tts(vec![(200, r#"{"0":{"style2id":{"Happy":0}}}"#.into())]).await;
    assert_eq!(
        resolve_style_bert_style(&first, "default", "Happy").await,
        "Neutral"
    );
    assert_eq!(
        resolve_style_bert_style(&second, "default", "Happy").await,
        "Happy"
    );
    for server in [first_server, second_server] {
        assert!(server.await.unwrap()[0].starts_with("GET /models/info "));
    }
    assert_eq!(
        resolve_style_bert_style(&first, "default", "Happy").await,
        "Neutral"
    );
}

#[tokio::test]
async fn partial_weight_transition_invalidates_previous_pair() {
    let (connection, server) = mock_tts(vec![
        (200, String::new()),
        (200, String::new()),
        (200, String::new()),
        (500, "failed".into()),
        (200, String::new()),
        (200, String::new()),
    ])
    .await;
    ensure_gpt_sovits_weights("gpt-sovits-v2proplus", "a.ckpt|a.pth", &connection)
        .await
        .unwrap();
    assert!(
        ensure_gpt_sovits_weights("gpt-sovits-v2proplus", "b.ckpt|b.pth", &connection)
            .await
            .is_err()
    );
    ensure_gpt_sovits_weights("gpt-sovits-v2proplus", "a.ckpt|a.pth", &connection)
        .await
        .unwrap();
    let requests = server.await.unwrap();
    assert_eq!(requests.len(), 6);
    assert!(requests[4].contains("a.ckpt"));
    assert!(requests[5].contains("a.pth"));
}
