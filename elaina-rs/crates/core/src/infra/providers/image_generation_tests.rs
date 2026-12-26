//! Actual Images API transport, including the separate unauthenticated download.
use super::*;
use crate::infra::loader::config::{ModelRequestParameters, ModelRoute};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, Notify};
use tokio::task::{JoinHandle, JoinSet};

#[derive(Clone)]
enum Reply {
    Json(Value),
    Download,
    Bytes(Vec<u8>),
    Failure,
    HugeHeader,
    Hold(Arc<Notify>),
}
struct Capture {
    headers: String,
    body: Value,
}
struct Server {
    provider: ProviderConfig,
    receiver: mpsc::UnboundedReceiver<Capture>,
    count: Arc<AtomicUsize>,
    task: JoinHandle<()>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl Server {
    async fn new(replies: Vec<Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let base = format!("http://{address}");
        let provider:ProviderConfig=serde_json::from_value(json!({"base_url":format!("{base}/v1"),"api_key":"route-only-secret","timeout_seconds":30})).unwrap();
        let (sender, receiver) = mpsc::unbounded_channel();
        let count = Arc::new(AtomicUsize::new(0));
        let server_count = count.clone();
        let task = tokio::spawn(async move {
            let mut children = JoinSet::new();
            let mut replies = replies.into_iter();
            loop {
                tokio::select! {
                    socket=listener.accept()=>{
                        let Ok((socket,_))=socket else {break};
                        let index=server_count.fetch_add(1,Ordering::SeqCst);
                        let reply=replies.next().unwrap_or(Reply::Failure);
                        let sender=sender.clone();
                        let base=base.clone();
                        children.spawn(async move {serve(socket,reply,base,sender,index).await;});
                    }
                    _=children.join_next(),if !children.is_empty()=>{}
                }
            }
        });
        Self {
            provider,
            receiver,
            count,
            task,
        }
    }
    async fn next(&mut self) -> Capture {
        tokio::time::timeout(Duration::from_secs(5), self.receiver.recv())
            .await
            .unwrap()
            .unwrap()
    }
    fn config(&self) -> RuntimeConfig {
        let mut config = RuntimeConfig::default();
        config
            .providers
            .insert("selected".into(), self.provider.clone());
        config.image_primary = ModelRoute {
            provider: "missing-legacy-primary".into(),
            model: "must-not-use".into(),
            ..Default::default()
        };
        config
    }
}
async fn serve(
    mut socket: TcpStream,
    reply: Reply,
    base: String,
    sender: mpsc::UnboundedSender<Capture>,
    _index: usize,
) {
    let mut bytes = Vec::new();
    let (headers, body) = loop {
        if bytes.len() > 1024 * 1024 {
            return;
        }
        let mut buffer = [0; 4096];
        let Ok(read) = socket.read(&mut buffer).await else {
            return;
        };
        if read == 0 {
            return;
        }
        bytes.extend_from_slice(&buffer[..read]);
        let Some(split) = bytes.windows(4).position(|part| part == b"\r\n\r\n") else {
            continue;
        };
        let headers = String::from_utf8(bytes[..split].to_vec()).unwrap();
        let length: usize = headers
            .lines()
            .find_map(|line| {
                line.to_ascii_lowercase()
                    .strip_prefix("content-length: ")
                    .map(str::to_owned)
            })
            .map(|value| value.trim().parse().unwrap())
            .unwrap_or(0);
        if bytes.len() < split + 4 + length {
            continue;
        }
        let body = if length == 0 {
            Value::Null
        } else {
            serde_json::from_slice(&bytes[split + 4..split + 4 + length]).unwrap()
        };
        break (headers, body);
    };
    let _ = sender.send(Capture { headers, body });
    let (status, body) = match reply {
        Reply::Json(value) => ("200 OK", serde_json::to_vec(&value).unwrap()),
        Reply::Download => (
            "200 OK",
            serde_json::to_vec(&json!({"data":[{"url":format!("{base}/image.png")}]})).unwrap(),
        ),
        Reply::Bytes(bytes) => ("200 OK", bytes),
        Reply::Failure => (
            "500 Internal Server Error",
            b"private remote error route-only-secret".to_vec(),
        ),
        Reply::HugeHeader => {
            let _ = socket
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 25165825\r\nConnection: close\r\n\r\n",
                )
                .await;
            return;
        }
        Reply::Hold(release) => {
            release.notified().await;
            ("200 OK", b"{}".to_vec())
        }
    };
    let headers = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    if socket.write_all(headers.as_bytes()).await.is_ok() {
        let _ = socket.write_all(&body).await;
    }
}
fn route() -> DrawingRoute {
    DrawingRoute {
        provider: "selected".into(),
        model: "explicit-image-model".into(),
    }
}
fn png() -> Vec<u8> {
    use std::io::Write;
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        out.extend(kind);
        out.extend(data);
        let mut crc = crc32fast::Hasher::new();
        crc.update(kind);
        crc.update(data);
        out.extend(crc.finalize().to_be_bytes());
    }
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(
        &mut bytes,
        b"IHDR",
        &[0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0],
    );
    let mut compressor =
        flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    compressor.write_all(&[0, 120, 60, 200, 255]).unwrap();
    chunk(&mut bytes, b"IDAT", &compressor.finish().unwrap());
    chunk(&mut bytes, b"IEND", &[]);
    bytes
}
fn image_reply(bytes: &[u8]) -> Reply {
    Reply::Json(
        json!({"data":[{"b64_json":base64::engine::general_purpose::STANDARD.encode(bytes)}]}),
    )
}

#[tokio::test]
async fn explicit_route_literal_options_and_legacy_wrapper_use_real_images() {
    let bytes = png();
    let mut server = Server::new(vec![image_reply(&bytes), image_reply(&bytes)]).await;
    let config = server.config();
    let prompt = "  paint a violet comet\n ";
    let options = DrawingOptions {
        size: Some("1024x1536".into()),
        quality: Some("high".into()),
        ..Default::default()
    };
    let output = generate_for_route(&config, &route(), &options, prompt)
        .await
        .unwrap();
    assert_eq!(output.bytes, bytes);
    assert_eq!(output.extension, "png");
    let request = server.next().await;
    assert!(request.headers.starts_with("POST /v1/images/generations "));
    assert!(request
        .headers
        .to_lowercase()
        .contains("authorization: bearer route-only-secret"));
    assert_eq!(
        request.body,
        json!({"model":"explicit-image-model","prompt":prompt,"n":1,"size":"1024x1536","quality":"high"})
    );
    let mut legacy = config.clone();
    legacy.image_primary = ModelRoute {
        provider: "selected".into(),
        model: "legacy-model".into(),
        ..Default::default()
    };
    legacy
        .providers
        .get_mut("selected")
        .unwrap()
        .timeout_seconds = 0;
    generate(&legacy, prompt).await.unwrap();
    assert_eq!(
        server.next().await.body,
        json!({"model":"legacy-model","prompt":prompt.trim(),"n":1})
    );
    assert_eq!(server.count.load(Ordering::SeqCst), 2);
    assert_eq!(
        legacy.providers["selected"].timeout_seconds, 0,
        "wrapper must not mutate caller config"
    );
}

#[tokio::test]
async fn url_download_is_separate_bounded_and_never_forwards_credentials() {
    let bytes = png();
    let mut server = Server::new(vec![Reply::Download, Reply::Bytes(bytes.clone())]).await;
    let image = generate_for_route(
        &server.config(),
        &route(),
        &DrawingOptions::default(),
        "download",
    )
    .await
    .unwrap();
    assert_eq!(image.bytes, bytes);
    assert!(server
        .next()
        .await
        .headers
        .to_lowercase()
        .contains("authorization:"));
    let downloaded = server.next().await;
    assert!(downloaded.headers.starts_with("GET /image.png "));
    assert!(!downloaded.headers.to_lowercase().contains("authorization:"));
    assert_eq!(server.count.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn rotated_provider_capture_and_auto_options_do_not_reuse_legacy_route() {
    let mut first = Server::new(vec![image_reply(&png())]).await;
    let mut second = Server::new(vec![image_reply(&png())]).await;
    second.provider.api_key = "rotated-only-secret".into();
    second.provider.api_type = ProviderApiType::OpenaiResponses;
    let mut config = first.config();
    let options = DrawingOptions {
        size: Some("auto".into()),
        quality: Some("auto".into()),
        ..Default::default()
    };
    generate_for_route(&config, &route(), &options, "first")
        .await
        .unwrap();
    first.next().await;
    config
        .providers
        .insert("selected".into(), second.provider.clone());
    generate_for_route(&config, &route(), &options, "second")
        .await
        .unwrap();
    let request = second.next().await;
    assert!(request
        .headers
        .to_lowercase()
        .contains("authorization: bearer rotated-only-secret"));
    assert_eq!(
        request.body,
        json!({"model":"explicit-image-model","prompt":"second","n":1})
    );
    assert_eq!(first.count.load(Ordering::SeqCst), 1);
    assert_eq!(second.count.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn validation_rejects_before_network_and_model_timeout_is_exact() {
    let release = Arc::new(Notify::new());
    let mut server = Server::new(vec![Reply::Hold(release.clone())]).await;
    let mut config = server.config();
    for options in [
        DrawingOptions {
            size: Some("4096x4096".into()),
            quality: None,
            ..Default::default()
        },
        DrawingOptions {
            size: None,
            quality: Some("ultra".into()),
            ..Default::default()
        },
    ] {
        assert!(generate_for_route(&config, &route(), &options, "x")
            .await
            .is_err());
    }
    for timeout in [0, 901] {
        config
            .providers
            .get_mut("selected")
            .unwrap()
            .model_parameters
            .insert(
                route().model,
                ModelRequestParameters {
                    timeout_seconds: Some(timeout),
                    ..Default::default()
                },
            );
        assert!(validate_request(&config, &route(), &DrawingOptions::default(), "x").is_err());
    }
    config
        .providers
        .get_mut("selected")
        .unwrap()
        .model_parameters
        .insert(
            route().model,
            ModelRequestParameters {
                timeout_seconds: Some(1),
                ..Default::default()
            },
        );
    config.providers.get_mut("selected").unwrap().api_type = ProviderApiType::Anthropic;
    assert!(
        generate_for_route(&config, &route(), &DrawingOptions::default(), "x")
            .await
            .is_err()
    );
    config.providers.get_mut("selected").unwrap().api_type = ProviderApiType::OpenaiChat;
    assert!(validate_request(
        &config,
        &DrawingRoute {
            provider: "selected ".into(),
            model: "x".into()
        },
        &DrawingOptions::default(),
        "x"
    )
    .is_err());
    assert!(validate_request(&config, &route(), &DrawingOptions::default(), " \n").is_err());
    assert_eq!(server.count.load(Ordering::SeqCst), 0);
    let started = std::time::Instant::now();
    let error = tokio::time::timeout(
        Duration::from_secs(4),
        generate_for_route(&config, &route(), &DrawingOptions::default(), "timeout"),
    )
    .await
    .expect("model override must bypass auxiliary client minimum")
    .err()
    .unwrap();
    assert!(started.elapsed() >= Duration::from_millis(850));
    assert!(started.elapsed() < Duration::from_secs(4));
    assert!(!error.to_string().contains("route-only-secret"));
    server.next().await;
    assert_eq!(server.count.load(Ordering::SeqCst), 1);
    release.notify_one();
}

#[tokio::test]
async fn provider_errors_and_malformed_outputs_never_retry_or_fallback() {
    let mut server = Server::new(vec![
        Reply::Failure,
        Reply::Json(json!({"data":[]})),
        Reply::Json(json!({"data":[{"b64_json":"!!!"}]})),
        image_reply(b"<svg>invalid raster</svg>"),
        Reply::HugeHeader,
        Reply::Json(json!({"data":[{"url":"http://127.0.0.1:1/foreign.png"}]})),
    ])
    .await;
    let config = server.config();
    for _ in 0..6 {
        let error = generate_for_route(&config, &route(), &DrawingOptions::default(), "explicit")
            .await
            .err()
            .unwrap()
            .to_string();
        assert!(!error.contains("private remote error"));
        assert!(!error.contains("route-only-secret"));
        server.next().await;
    }
    assert_eq!(server.count.load(Ordering::SeqCst), 6);
}

#[tokio::test]
async fn oversized_encoded_image_is_rejected_without_decoding_or_another_request() {
    let encoded = "A".repeat(MAX_IMAGE_BYTES.div_ceil(3) * 4 + 4);
    let mut server = Server::new(vec![Reply::Json(json!({"data":[{"b64_json":encoded}]}))]).await;
    assert!(generate_for_route(
        &server.config(),
        &route(),
        &DrawingOptions::default(),
        "too large"
    )
    .await
    .is_err());
    server.next().await;
    assert_eq!(server.count.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn gemini_and_vertex_native_image_generation_support_generate_content_references_and_imagen() {
    let bytes = png();
    let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
    let gemini_reply = Reply::Json(json!({
        "candidates": [{
            "content": {
                "parts": [
                    { "text": "Here is your illustration." },
                    { "inlineData": { "mimeType": "image/png", "data": encoded } }
                ]
            }
        }]
    }));
    let imagen_reply = Reply::Json(json!({
        "predictions": [{
            "bytesBase64Encoded": encoded,
            "mimeType": "image/png"
        }]
    }));

    let mut server = Server::new(vec![gemini_reply, imagen_reply]).await;
    let mut config = server.config();
    {
        let prov = config.providers.get_mut("selected").unwrap();
        prov.api_type = ProviderApiType::VertexAi;
        prov.api_key = "AQ.test-vertex-key".into();
        prov.base_url = prov.base_url.trim_end_matches("/v1").to_string();
    }

    // 1. Gemini native multimodal image model with reference image + aspect ratio
    let gemini_route = DrawingRoute {
        provider: "selected".into(),
        model: "gemini-2.5-flash-image".into(),
    };
    let refs = vec![ReferenceImageInput {
        slot_id: "card_avatar".into(),
        file_name: "card.png".into(),
        mime_type: "image/png",
        bytes: bytes.clone(),
    }];
    let out1 = generate_with_references(
        &config,
        &gemini_route,
        &DrawingOptions {
            size: Some("1536x1024".into()),
            quality: None,
            ..Default::default()
        },
        "anime sunlit library scene",
        &refs,
    )
    .await
    .unwrap();
    assert_eq!(out1.bytes, bytes);
    assert_eq!(out1.extension, "png");
    let req1 = server.next().await;
    assert!(req1
        .headers
        .starts_with("POST /v1/publishers/google/models/gemini-2.5-flash-image:generateContent "));
    assert!(req1
        .headers
        .to_lowercase()
        .contains("x-goog-api-key: aq.test-vertex-key"));
    assert_eq!(
        req1.body["generationConfig"]["responseModalities"],
        json!(["TEXT", "IMAGE"])
    );
    assert_eq!(
        req1.body["generationConfig"]["imageConfig"]["aspectRatio"],
        json!("3:2")
    );
    assert_eq!(req1.body["contents"][0]["parts"].as_array().unwrap().len(), 2);

    // 2. Imagen :predict endpoint on Vertex AI
    let imagen_route = DrawingRoute {
        provider: "selected".into(),
        model: "imagen-3.0-generate-002".into(),
    };
    let out2 = generate_for_route(
        &config,
        &imagen_route,
        &DrawingOptions {
            size: Some("1792x1024".into()),
            quality: None,
            ..Default::default()
        },
        "moonlit harbor",
    )
    .await
    .unwrap();
    assert_eq!(out2.bytes, bytes);
    assert_eq!(out2.extension, "png");
    let req2 = server.next().await;
    assert!(req2
        .headers
        .starts_with("POST /v1/publishers/google/models/imagen-3.0-generate-002:predict "));
    assert_eq!(req2.body["instances"][0]["prompt"], json!("moonlit harbor"));
    assert_eq!(req2.body["parameters"]["aspectRatio"], json!("16:9"));
}
