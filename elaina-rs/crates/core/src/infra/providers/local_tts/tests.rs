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
fn style_bert_prosody_preserves_reported_dialogue_beats() {
    // Actual dialogue that previously expanded from four beats to eleven calls.
    for text in [
        "一番好きなもの、ですか……パンよりはずっと答えにくい質問ですね。",
        "強いて言うなら、地図でまだ歩いていない区間ですかね。新しい国境線を見て、その先に私の知らない人や決まりごとがあると分かる——あの感覚は、どんな食べ物よりも癖になります。",
        "もちろん、旅費が足りて、ベッドが柔らかくて、道中に面倒事が起きないことが前提ですけど。理想と現実は一緒に計算しないと。",
        "……で、これを聞いてどうするんです？ 道案内でもしてくれるんですか、それとも一緒に来ますか。",
    ] {
        let segments = plan_style_bert_prosody(text, 90, None);
        assert_eq!(segments.len(), 1, "{text}");
        let expected = text.trim_start_matches('…').replace("……", "、").replace("——", "、");
        assert_eq!(segments[0].text, expected);
        assert_eq!(segments[0].pause_after_ms, 0);
    }
}

#[test]
fn style_bert_prosody_bounds_long_input_at_complete_sentences_or_late_clauses() {
    let text = "今日は晴れです。明日は雨です。傘を忘れないでくださいね。";
    let segments = plan_style_bert_prosody(text, 20, None);
    assert_eq!(segments[0].text, "今日は晴れです。明日は雨です。");
    assert_eq!(segments[0].pause_after_ms, 220);
    assert_eq!(segments[1].text, "傘を忘れないでくださいね。");

    let text = "静かな森を歩いて、川を渡って、丘を越えて、遠くにある小さな村まで旅を続けます。";
    let segments = plan_style_bert_prosody(text, 30, None);
    assert_eq!(segments[0].text, "静かな森を歩いて、川を渡って、丘を越えて、");
    assert_eq!(segments[0].pause_after_ms, 90);
    assert_eq!(segments.iter().map(|s| s.text.as_str()).collect::<String>(), text);
    assert!(segments.iter().all(|s| s.text.chars().count() <= 30));
    assert_eq!(segments.last().unwrap().pause_after_ms, 0);

    let unpunctuated = "あ".repeat(201);
    let segments = plan_style_bert_prosody(&unpunctuated, 90, None);
    assert_eq!(segments.len(), 3);
    assert!(segments.iter().all(|s| s.text.chars().count() <= 90));
    assert_eq!(segments.iter().map(|s| s.text.as_str()).collect::<String>(), unpunctuated);
    assert!(plan_style_bert_prosody("……！？", 90, None).is_empty());
}

#[test]
fn style_bert_prosody_keeps_punctuation_and_quoted_questions_together() {
    let text = "彼女は「一緒に来ますか？……」と言いました。その後も長い旅の話は続きます。";
    let segments = plan_style_bert_prosody(text, 24, None);
    assert_eq!(segments[0].text, "彼女は「一緒に来ますか？」と言いました。");
    assert_eq!(segments.iter().map(|s| s.text.as_str()).collect::<String>(), text.replace("……", ""));
    assert!(segments.iter().all(|s| s.text.chars().count() <= 24));
    // A decimal point is not a sentence boundary when the budget forces a cut.
    let text = "値段は3.14で、今日はゆっくり散歩をします。";
    let segments = plan_style_bert_prosody(text, 17, None);
    assert_eq!(segments[0].text, "値段は3.14で、");
}

#[test]
fn style_bert_prosody_normalizes_decorations_without_changing_words() {
    for (text, expected) in [
        ("……で、どうしますか？", "で、どうしますか？"),
        ("... で、どうしますか？", "で、どうしますか？"),
        ("「……はい、行きます」", "「はい、行きます」"),
        ("あの……その——一緒に来ますか？", "あの、その、一緒に来ますか？"),
        ("はい……。本当？……そうです。", "はい。本当？そうです。"),
        ("そうですね……", "そうですね。"),
        ("コーヒー、ケーキは3.14です。A-Bです。", "コーヒー、ケーキは3.14です。A-Bです。"),
    ] {
        let segments = plan_style_bert_prosody(text, 90, None);
        assert_eq!(segments.len(), 1);
        assert_eq!(segments[0].text, expected);
        assert_eq!(plan_style_bert_prosody(expected, 90, None), segments);
    }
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
