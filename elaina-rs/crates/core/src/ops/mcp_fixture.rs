//! A fixture MCP server for the hidden acceptance smoke and tests: newline
//! JSON-RPC over any reader and writer (standard input and output for the
//! debug executable's `--mcp-fixture-server`), and the same messages over
//! loopback HTTP.
use serde_json::{json, Value};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

/// The reply to one JSON-RPC message, or `None` for a notification.
pub async fn reply(message: &Value) -> Option<Value> {
    let id = message.get("id")?.clone();
    let params = &message["params"];
    let result = match message["method"].as_str().unwrap_or_default() {
        "initialize" => Ok(json!({
            "protocolVersion": negotiated(params["protocolVersion"].as_str()),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "elaina-mcp-fixture", "version": "1.0.0"}
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tools()})),
        "tools/call" => call(params).await,
        _ => Err((-32601, "Method not found")),
    };
    Some(match result {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err((code, text)) => {
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": text}})
        }
    })
}

fn negotiated(requested: Option<&str>) -> &'static str {
    match requested {
        Some("2025-11-25") => "2025-11-25",
        Some("2025-03-26") => "2025-03-26",
        Some("2024-11-05") => "2024-11-05",
        _ => "2025-06-18",
    }
}

fn tools() -> Value {
    let empty = json!({"type": "object", "properties": {}});
    json!([
        {"name": "echo", "description": "Echo the given text.",
         "inputSchema": {"type": "object", "properties": {"text": {"type": "string", "maxLength": 1000}},
                         "required": ["text"], "additionalProperties": false}},
        {"name": "fail", "description": "Always report a tool error.", "inputSchema": empty},
        {"name": "environment", "description": "List the names of the visible environment variables.",
         "inputSchema": empty},
        {"name": "wait", "description": "Wait for some milliseconds.",
         "inputSchema": {"type": "object", "properties": {"ms": {"type": "integer", "minimum": 0, "maximum": 60000}},
                         "required": ["ms"]}},
        {"name": "linked", "description": "A tool whose schema uses a reference.",
         "inputSchema": {"type": "object", "properties": {"x": {"$ref": "#/$defs/x"}},
                         "$defs": {"x": {"type": "string"}}}},
        {"name": "read file!", "description": "A name model function names cannot carry.",
         "inputSchema": empty}
    ])
}

async fn call(params: &Value) -> Result<Value, (i64, &'static str)> {
    let text = |body: String| json!({"content": [{"type": "text", "text": body}], "isError": false});
    match params["name"].as_str() {
        Some("echo") => Ok(text(format!(
            "echo: {}",
            params["arguments"]["text"].as_str().unwrap_or_default()
        ))),
        Some("fail") => Ok(json!({"content": [{"type": "text", "text": "fixture failure"}], "isError": true})),
        Some("environment") => {
            let mut names: Vec<String> = std::env::vars_os()
                .map(|(name, _)| name.to_string_lossy().into_owned())
                .collect();
            names.sort();
            Ok(json!({"content": [{"type": "text", "text": names.join(",")}],
                      "structuredContent": {"names": names}, "isError": false}))
        }
        Some("wait") => {
            let ms = params["arguments"]["ms"].as_u64().unwrap_or(0).min(60_000);
            tokio::time::sleep(Duration::from_millis(ms)).await;
            Ok(text(format!("waited {ms} ms")))
        }
        Some("read file!") => Ok(text("read".into())),
        _ => Err((-32602, "Unknown tool")),
    }
}

/// Serves MCP over newline-delimited JSON until the reader ends.
pub async fn serve<R, W>(reader: R, mut writer: W) -> std::io::Result<()>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut lines = BufReader::new(reader).lines();
    while let Some(line) = lines.next_line().await? {
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(reply) = reply(&message).await {
            writer.write_all(format!("{reply}\n").as_bytes()).await?;
            writer.flush().await?;
        }
    }
    Ok(())
}

/// The debug executable's `--mcp-fixture-server`: serves standard input and output.
pub fn serve_stdio() -> i32 {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return 1;
    };
    match runtime.block_on(serve(tokio::io::stdin(), tokio::io::stdout())) {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

/// Serves the fixture over loopback streamable HTTP: each POST carries one
/// JSON-RPC message and gets a JSON reply (202 for a notification); other
/// methods are refused. Requests must carry `Bearer <token>`.
pub async fn serve_http(listener: TcpListener, token: String) {
    while let Ok((stream, _)) = listener.accept().await {
        let token = token.clone();
        tokio::spawn(async move {
            let _ = tokio::time::timeout(Duration::from_secs(30), answer_http(stream, &token)).await;
        });
    }
}

async fn answer_http(mut stream: TcpStream, token: &str) -> std::io::Result<()> {
    let mut bytes = Vec::new();
    let (head_end, length, head) = loop {
        let mut part = [0; 4096];
        let read = stream.read(&mut part).await?;
        if read == 0 || bytes.len() > 1024 * 1024 {
            return Ok(());
        }
        bytes.extend_from_slice(&part[..read]);
        if let Some(end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&bytes[..end]).into_owned();
            let length = head
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, value)| value.trim().parse::<usize>().ok())
                .unwrap_or(0);
            break (end + 4, length, head);
        }
    };
    while bytes.len() < head_end + length {
        let mut part = [0; 4096];
        let read = stream.read(&mut part).await?;
        if read == 0 {
            return Ok(());
        }
        bytes.extend_from_slice(&part[..read]);
    }
    let authorized = head.lines().filter_map(|line| line.split_once(':')).any(|(name, value)| {
        name.eq_ignore_ascii_case("authorization") && value.trim() == format!("Bearer {token}")
    });
    let (status, body) = if !head.starts_with("POST ") {
        ("405 Method Not Allowed", String::new())
    } else if !authorized {
        ("401 Unauthorized", String::new())
    } else {
        match serde_json::from_slice::<Value>(&bytes[head_end..head_end + length]) {
            Ok(message) => match reply(&message).await {
                Some(reply) => ("200 OK", reply.to_string()),
                None => ("202 Accepted", String::new()),
            },
            Err(_) => ("400 Bad Request", String::new()),
        }
    };
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await?;
    stream.shutdown().await
}
