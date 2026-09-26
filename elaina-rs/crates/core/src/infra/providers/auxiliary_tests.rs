//! Real loopback HTTP checks for the auxiliary adapters (no paid API calls).
use super::{deepseek_search, image_generation};
use crate::infra::loader::config::{ModelRoute, ProviderConfig, RuntimeConfig};
use base64::Engine;
use serde_json::{json, Value};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
const PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a0R8AAAAASUVORK5CYII=";

async fn server(
    replies: Vec<(u16, Vec<u8>)>,
) -> (String, tokio::task::JoinHandle<Vec<(String, Vec<u8>)>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let mut requests = Vec::new();
        for (status, body) in replies {
            let (mut socket, _) =
                tokio::time::timeout(std::time::Duration::from_secs(10), listener.accept())
                    .await
                    .unwrap()
                    .unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 4096];
            let (headers, payload) = loop {
                let n = socket.read(&mut buffer).await.unwrap();
                assert!(n > 0);
                request.extend_from_slice(&buffer[..n]);
                if let Some(split) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&request[..split]).to_ascii_lowercase();
                    let size = headers
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length:"))
                        .map(|v| v.trim().parse::<usize>().unwrap())
                        .unwrap_or(0);
                    if request.len() >= split + 4 + size {
                        break (headers, request[split + 4..].to_vec());
                    }
                }
            };
            requests.push((headers, payload));
            socket
                .write_all(
                    format!(
                        "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
            socket.write_all(&body).await.unwrap();
        }
        requests
    });
    (base, task)
}
fn config(base: &str, key: &str, model: &str) -> RuntimeConfig {
    let mut config = RuntimeConfig::default();
    config.image_primary = ModelRoute {
        provider: "images".into(),
        model: model.into(),
        ..Default::default()
    };
    config.providers.insert(
        "images".into(),
        serde_json::from_value(json!({"base_url":base,"api_key":key})).unwrap(),
    );
    config
}
#[tokio::test]
async fn deepseek_request_uses_native_search_and_structured_sources() {
    let response = json!({"content":[{"type":"web_search_tool_result","content":[{"type":"web_search_result","url":"https://example.org","title":"Example"}]}]});
    let (base, task) = server(vec![(200, serde_json::to_vec(&response).unwrap())]).await;
    let provider: ProviderConfig = serde_json::from_value(json!({"api_key":"search-key"})).unwrap();
    let result = deepseek_search::request(
        &format!("{base}/anthropic/v1/messages"),
        &provider,
        "deepseek-flash",
        "public question",
    )
    .await
    .unwrap();
    assert_eq!(result["sources"][0]["title"], "Example");
    let requests = task.await.unwrap();
    assert!(requests[0].0.starts_with("post /anthropic/v1/messages"));
    assert!(requests[0].0.contains("x-api-key: search-key"));
    assert!(requests[0].0.contains("anthropic-version: 2023-06-01"));
    let body: Value = serde_json::from_slice(&requests[0].1).unwrap();
    assert_eq!(body["model"], "deepseek-flash");
    assert_eq!(body["tools"][0]["type"], "web_search_20250305");
}
#[test]
fn deepseek_provider_tracks_current_routes_and_rejects_impostor_hosts() {
    let mut config = config("https://api.deepseek.com", "first-key", "drawing");
    config.reason_primary = ModelRoute {
        provider: "images".into(),
        model: "deepseek-flash".into(),
        ..Default::default()
    };
    assert_eq!(
        deepseek_search::configured_provider(&config)
            .unwrap()
            .0
            .api_key,
        "first-key"
    );
    config.providers.get_mut("images").unwrap().api_key = "new-key".into();
    assert_eq!(
        deepseek_search::configured_provider(&config)
            .unwrap()
            .0
            .api_key,
        "new-key"
    );
    config.providers.get_mut("images").unwrap().base_url =
        "https://api.deepseek.com.example.org".into();
    assert!(deepseek_search::configured_provider(&config).is_err());
}
#[tokio::test]
async fn image_generation_handles_base64_and_live_route_rotation() {
    for (key, model) in [("old-key", "drawing-one"), ("new-key", "drawing-two")] {
        let response = json!({"data":[{"b64_json":PNG}]});
        let (base, task) = server(vec![(200, serde_json::to_vec(&response).unwrap())]).await;
        let generated = image_generation::generate(
            &config(&format!("{base}/compatible/v1"), key, model),
            "paint a flower",
        )
        .await
        .unwrap();
        assert_eq!(generated.extension, "png");
        assert_eq!(
            generated.bytes,
            base64::engine::general_purpose::STANDARD
                .decode(PNG)
                .unwrap()
        );
        let requests = task.await.unwrap();
        assert!(requests[0]
            .0
            .starts_with("post /compatible/v1/images/generations"));
        assert!(requests[0]
            .0
            .contains(&format!("authorization: bearer {key}")));
        let body: Value = serde_json::from_slice(&requests[0].1).unwrap();
        assert_eq!(body["model"], model);
        assert_eq!(body["n"], 1);
        assert!(body.get("response_format").is_none());
    }
}
#[tokio::test]
async fn image_url_download_does_not_forward_credentials() {
    // Build the response after binding to include the actual same-origin URL.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server_base = base.clone();
    let task = tokio::spawn(async move {
        for i in 0..2 {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0; 8192];
            let n = stream.read(&mut buffer).await.unwrap();
            let request = String::from_utf8_lossy(&buffer[..n]).to_ascii_lowercase();
            let body = if i == 0 {
                assert!(request.contains("authorization: bearer private-key"));
                serde_json::to_vec(&json!({"data":[{"url":format!("{server_base}/art.png")}]}))
                    .unwrap()
            } else {
                assert!(request.starts_with("get /art.png"));
                assert!(!request.contains("authorization:"));
                assert!(!request.contains("x-api-key:"));
                base64::engine::general_purpose::STANDARD
                    .decode(PNG)
                    .unwrap()
            };
            stream
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
            stream.write_all(&body).await.unwrap();
        }
    });
    let generated = image_generation::generate(&config(&base, "private-key", "drawing"), "flower")
        .await
        .unwrap();
    assert_eq!(generated.extension, "png");
    task.await.unwrap();
}
#[tokio::test]
async fn image_failure_is_not_retried_or_reported_as_success() {
    for (status, body) in [
        (429, json!({"error":"private-provider-details"})),
        (200, json!({"data":[]})),
        (200, json!({"data":[{"b64_json":"PGh0bWw+"}]})),
        (
            200,
            json!({"data":[{"url":"http://169.254.169.254/metadata"}]}),
        ),
    ] {
        let (base, task) = server(vec![(status, serde_json::to_vec(&body).unwrap())]).await;
        let result = image_generation::generate(&config(&base, "key", "drawing"), "flower").await;
        assert!(result.is_err());
        assert!(!result
            .err()
            .unwrap()
            .to_string()
            .contains("private-provider-details"));
        assert_eq!(task.await.unwrap().len(), 1);
    }
}

#[tokio::test]
async fn bounded_reader_rejects_oversize_http_bodies() {
    let (base, task) = server(vec![(200, vec![7; 64])]).await;
    let response = super::auxiliary_http::client(10)
        .unwrap()
        .get(base)
        .send()
        .await
        .unwrap();
    assert!(super::auxiliary_http::bounded_body(response, 32)
        .await
        .is_err());
    task.await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut buffer = [0; 1024];
        stream.read(&mut buffer).await.unwrap();
        stream.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n4\r\n1234\r\n4\r\n5678\r\n0\r\n\r\n").await.unwrap();
    });
    let response = super::auxiliary_http::client(10)
        .unwrap()
        .get(base)
        .send()
        .await
        .unwrap();
    assert!(super::auxiliary_http::bounded_body(response, 6)
        .await
        .is_err());
    task.await.unwrap();
}
