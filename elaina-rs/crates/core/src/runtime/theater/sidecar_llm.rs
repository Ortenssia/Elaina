//! Shared streaming-with-timeout + non-streaming fallback LLM invocation helper
//! for lightweight Theater background sidecars (`persona_analyzer`, `universal_state`).
//!
//! Ensures every sidecar consistently applies `sidecar_thinking_mode_for` across both
//! streaming and unsupported-stream fallback paths.

use super::*;

pub(super) const SIDECAR_CANCELLED_ERR_MARKER: &str = "已中止动态人设分析。";

pub(super) fn is_sidecar_cancelled_error(err: &AppError) -> bool {
    matches!(err, AppError::Other(msg) if msg == SIDECAR_CANCELLED_ERR_MARKER)
}

pub(super) fn sidecar_cancelled_error() -> AppError {
    AppError::Other(SIDECAR_CANCELLED_ERR_MARKER.to_string())
}

pub(super) fn is_unsupported_stream_error(err: &AppError) -> bool {
    if matches!(err, AppError::Unsupported(_)) {
        return true;
    }
    let lower = err.to_string().to_ascii_lowercase();
    lower.contains("stream")
        && (lower.contains("unsupported")
            || lower.contains("not support")
            || lower.contains("invalid_request")
            || lower.contains("disabled"))
}

pub(super) async fn call_sidecar_llm_streaming_with_timeout(
    client: &crate::infra::providers::openai_compat_client::OpenAiCompatClient,
    model_name: &str,
    messages: &[Value],
    sampling: &crate::domain::stage::SamplingParams,
    timeout_secs: u64,
    timeout_label: &str,
) -> Result<String> {
    call_sidecar_llm_streaming_with_timeout_cancellable(
        client,
        model_name,
        messages,
        sampling,
        timeout_secs,
        timeout_label,
        None,
    )
    .await
}

pub(super) async fn call_sidecar_llm_streaming_with_timeout_cancellable(
    client: &crate::infra::providers::openai_compat_client::OpenAiCompatClient,
    model_name: &str,
    messages: &[Value],
    sampling: &crate::domain::stage::SamplingParams,
    timeout_secs: u64,
    timeout_label: &str,
    mut cancel_rx: Option<&mut tokio::sync::watch::Receiver<bool>>,
) -> Result<String> {
    if cancel_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
        return Err(sidecar_cancelled_error());
    }

    let thinking = sidecar_thinking_mode_for(client.api_type(), model_name);
    let fut = async {
        match client
            .chat_raw_messages_stream(model_name, messages, Some(sampling), thinking)
            .await
        {
            Ok(mut stream) => {
                let mut acc = String::new();
                while let Some(item) = stream.next().await {
                    match item {
                        Ok(delta) => acc.push_str(&delta),
                        Err(err) => return Err(err),
                    }
                }
                Ok(acc)
            }
            Err(err) if is_unsupported_stream_error(&err) => client
                .chat_raw_messages_once(model_name, messages, Some(sampling), thinking)
                .await
                .map(|r| r.content),
            Err(err) => Err(err),
        }
    };

    let timed_fut = tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), fut);
    let wait_cancel = async {
        match cancel_rx.as_mut() {
            Some(rx) => loop {
                if *rx.borrow() {
                    return;
                }
                if rx.changed().await.is_err() {
                    std::future::pending::<()>().await;
                }
            },
            None => std::future::pending::<()>().await,
        }
    };

    tokio::select! {
        biased;
        _ = wait_cancel => Err(sidecar_cancelled_error()),
        res = timed_fut => {
            res.map_err(|_| AppError::Other(format!("{timeout_label}请求超时（{timeout_secs}s）。")))?
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stage::SamplingParams;
    use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn read_http_body(stream: &mut tokio::net::TcpStream) -> String {
        let mut buf = Vec::new();
        let mut tmp = [0u8; 4096];
        let mut header_end = None;
        let mut content_len = 0usize;
        loop {
            let n = stream.read(&mut tmp).await.unwrap_or(0);
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
            if header_end.is_none() {
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    header_end = Some(pos + 4);
                    let headers = String::from_utf8_lossy(&buf[..pos]);
                    for line in headers.lines() {
                        if let Some((k, v)) = line.split_once(':') {
                            if k.eq_ignore_ascii_case("content-length") {
                                content_len = v.trim().parse().unwrap_or(0);
                            }
                        }
                    }
                }
            }
            if let Some(hend) = header_end {
                if buf.len() >= hend + content_len {
                    return String::from_utf8_lossy(&buf[hend..hend + content_len]).to_string();
                }
            }
        }
        String::new()
    }

    #[tokio::test]
    async fn sidecar_llm_applies_thinking_suppression_on_stream_and_unsupported_stream_fallback() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let captured = Arc::new(Mutex::new(Vec::<Value>::new()));
        let captured_srv = Arc::clone(&captured);

        let server = tokio::spawn(async move {
            // Request 1: streaming call returns HTTP 400 unsupported stream error.
            let (mut s1, _) = listener.accept().await.unwrap();
            let b1 = read_http_body(&mut s1).await;
            if let Ok(v) = serde_json::from_str::<Value>(&b1) {
                captured_srv.lock().unwrap().push(v);
            }
            let err_body = r#"{"error":{"message":"stream is unsupported for this route"}}"#;
            let resp1 = format!(
                "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                err_body.len(),
                err_body
            );
            let _ = s1.write_all(resp1.as_bytes()).await;

            // Request 2: non-streaming fallback returns 200 OK JSON.
            let (mut s2, _) = listener.accept().await.unwrap();
            let b2 = read_http_body(&mut s2).await;
            if let Ok(v) = serde_json::from_str::<Value>(&b2) {
                captured_srv.lock().unwrap().push(v);
            }
            let ok_body = r#"{"choices":[{"message":{"content":"{\"ok\":true}"}}]}"#;
            let resp2 = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                ok_body.len(),
                ok_body
            );
            let _ = s2.write_all(resp2.as_bytes()).await;
        });

        let client = OpenAiCompatClient::new(
            format!("http://{addr}/v1"),
            "test-key".to_string(),
            10,
            256,
            0.2,
        );
        let msgs = vec![json!({ "role": "user", "content": "ping" })];
        let out = call_sidecar_llm_streaming_with_timeout(
            &client,
            "deepseek-chat",
            &msgs,
            &SamplingParams::default(),
            10,
            "通用世界状态推演",
        )
        .await
        .unwrap();
        assert_eq!(out, r#"{"ok":true}"#);
        server.await.unwrap();

        let reqs = captured.lock().unwrap();
        assert_eq!(reqs.len(), 2, "expected stream attempt + non-stream fallback");
        // Both streaming and fallback requests MUST carry thinking suppression for standard models.
        for (idx, req) in reqs.iter().enumerate() {
            assert_eq!(
                req.pointer("/thinking/type").and_then(Value::as_str),
                Some("disabled"),
                "request #{idx} missing thinking=disabled: {req}"
            );
        }
        assert_eq!(reqs[0].get("stream").and_then(Value::as_bool), Some(true));
        assert_ne!(reqs[1].get("stream").and_then(Value::as_bool), Some(true));
    }

    #[test]
    fn sidecar_llm_thinking_mode_stays_none_for_reasoning_and_gemini_models() {
        assert_eq!(
            sidecar_thinking_mode_for(ProviderApiType::OpenaiChat, "deepseek-chat"),
            Some("disabled")
        );
        assert_eq!(
            sidecar_thinking_mode_for(ProviderApiType::OpenaiChat, "gemini-2.5-pro"),
            None
        );
        assert_eq!(
            sidecar_thinking_mode_for(ProviderApiType::OpenaiChat, "deepseek-reasoner"),
            None
        );
        assert_eq!(
            sidecar_thinking_mode_for(ProviderApiType::Gemini, "gemini-2.5-flash"),
            None
        );
    }

    #[tokio::test]
    async fn sidecar_llm_abort_watch_cancels_hanging_stream_promptly() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        // Hanging server: accepts TCP connection and never responds (simulates stalled relay).
        let _server = tokio::spawn(async move {
            if let Ok((_stream, _)) = listener.accept().await {
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            }
        });

        let client = OpenAiCompatClient::new(
            format!("http://{addr}/v1"),
            "test-key".to_string(),
            75,
            256,
            0.2,
        );
        let msgs = vec![json!({ "role": "user", "content": "hang" })];
        let (tx, mut rx) = tokio::sync::watch::channel(false);

        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            let _ = tx.send(true);
        });

        let started = std::time::Instant::now();
        let err = call_sidecar_llm_streaming_with_timeout_cancellable(
            &client,
            "deepseek-chat",
            &msgs,
            &SamplingParams::default(),
            75,
            "意识推演",
            Some(&mut rx),
        )
        .await
        .unwrap_err();
        let elapsed = started.elapsed();

        assert!(
            is_sidecar_cancelled_error(&err),
            "expected sidecar cancelled error, got: {err}"
        );
        assert!(
            elapsed < std::time::Duration::from_secs(2),
            "expected prompt cancellation (< 2s), took {elapsed:?}"
        );
    }
}
