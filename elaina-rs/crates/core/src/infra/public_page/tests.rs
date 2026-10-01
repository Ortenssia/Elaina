use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[test]
fn rejects_private_special_and_ambiguous_addresses_before_transport() {
    for ip in [
        "127.0.0.1",
        "10.0.0.1",
        "172.16.0.1",
        "192.168.1.1",
        "169.254.169.254",
        "100.64.0.1",
        "0.0.0.0",
        "198.18.0.1",
        "192.0.0.8",
        "224.0.0.1",
        "255.255.255.255",
        "::1",
        "fc00::1",
        "fe80::1",
        "::ffff:127.0.0.1",
        "2001:db8::1",
        "2002:0a00:1::",
        "64:ff9b::a00:1",
    ] {
        assert!(!is_public_ip(ip.parse().unwrap()), "{ip}");
    }
    for ip in [
        "8.8.8.8",
        "1.1.1.1",
        "2606:4700:4700::1111",
        "2001:4860:4860::8888",
    ] {
        assert!(is_public_ip(ip.parse().unwrap()), "{ip}");
    }
    for url in [
        "file:///tmp/a",
        "http://localhost/",
        "http://127.1/",
        "http://2130706433/",
        "http://[::ffff:127.0.0.1]/",
        "https://user:secret@example.org/",
        "https://example.org:8080/",
        "https://example.org/#fragment",
    ] {
        assert!(page_url(url).is_err(), "{url}");
    }
    assert!(page_url("https://example.org/path?q=word").is_ok());
}

#[test]
fn page_text_excludes_executable_blocks_decodes_entities_and_reports_truncation() {
    let page=extract_page("https://example.org/","text/html","<html><title>A &amp; B</title><script>secret()</script><style>body{}</style><template>hidden</template><p>Visible &#x4e2d;&#25991; &lt;reference&gt;</p></html>").unwrap();
    assert_eq!(page.title, "A & B");
    assert!(page.text.contains("Visible 中文 <reference>"));
    assert!(!page.text.contains("secret"));
    assert!(!page.text.contains("hidden"));
    let page = extract_page(
        "https://example.org/",
        "text/plain",
        &"字".repeat(MAX_TEXT_BYTES),
    )
    .unwrap();
    assert!(page.truncated);
    assert!(page.text.len() <= MAX_TEXT_BYTES);
    assert!(page.text.is_char_boundary(page.text.len()));
}

async fn pinned_server(
    status: &str,
    mime: &str,
    body: &str,
    declared: Option<usize>,
) -> (Result<PublicPage>, String) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let response=format!("HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nLocation: http://127.0.0.1/private\r\nConnection: close\r\n\r\n{body}",declared.unwrap_or(body.len()));
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut bytes = [0; 4096];
        let n = socket.read(&mut bytes).await.unwrap();
        let request = String::from_utf8_lossy(&bytes[..n]).to_string();
        let _ = socket.write_all(response.as_bytes()).await;
        request
    });
    // Internal transport seam: production always validates public DNS first.
    let url = Url::parse(&format!("http://example.org:{}/article", address.port())).unwrap();
    let page = fetch_pinned(url, &[address]).await;
    (page, task.await.unwrap())
}

#[tokio::test]
async fn actual_pinned_transport_has_no_auth_and_rejects_redirect_binary_oversize() {
    let (page, request) = pinned_server(
        "200 OK",
        "text/html; charset=UTF-8",
        "<title>Source</title><p>Actual evidence</p>",
        None,
    )
    .await;
    let page = page.unwrap();
    assert_eq!(page.title, "Source");
    assert!(page.text.contains("Actual evidence"));
    assert!(!request.to_lowercase().contains("authorization:"));
    assert!(!request.to_lowercase().contains("cookie:"));
    assert!(request.contains("example.org"));
    assert!(pinned_server("302 Found", "text/html", "redirect", None)
        .await
        .0
        .is_err());
    assert!(
        pinned_server("200 OK", "application/octet-stream", "binary", None)
            .await
            .0
            .is_err()
    );
    assert!(
        pinned_server("200 OK", "text/plain", "x", Some(MAX_BODY_BYTES + 1))
            .await
            .0
            .is_err()
    );
}
