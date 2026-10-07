//! A deterministic ACP v1 agent for tests and the hidden acceptance smoke,
//! served on standard input and output by the debug executable's
//! `--acp-fixture-agent`. The first word of a prompt picks the scenario:
//!
//! - `edit <name>`: a tool call that writes `<name>` in the session
//!   directory once its permission request is allowed; a rejection skips it.
//! - `hold`: streams text, then waits for `session/cancel`.
//! - `exit`: the process exits with code 3 during the turn.
//! - anything else: the prompt is echoed.
use serde_json::{json, Value};
use std::path::PathBuf;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

/// The exit code of the `exit` scenario.
pub const EXIT_CODE: i32 = 3;
/// What an allowed `edit` writes.
pub const WRITTEN: &str = "written by the fixture agent\n";
const MODELS: [&str; 2] = ["fixture-fast", "fixture-deep"];

struct Edit {
    permission: String,
    call: String,
    name: String,
}

struct Agent {
    session: Option<String>,
    cwd: Option<PathBuf>,
    model: String,
    sessions: u32,
    permissions: u32,
    /// The open `session/prompt` request.
    prompt: Option<Value>,
    edit: Option<Edit>,
}

fn options(current: &str) -> Value {
    json!([{
        "id": "model", "name": "Model", "category": "model", "type": "select",
        "currentValue": current,
        "options": MODELS.iter().map(|m| json!({"value": m, "name": m})).collect::<Vec<_>>()
    }])
}

fn reply(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn failure(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// A plain file name: no separators, no parent or current directory.
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name != "."
        && name != ".."
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

impl Agent {
    fn update(&self, update: Value) -> Value {
        json!({
            "jsonrpc": "2.0", "method": "session/update",
            "params": {"sessionId": self.session, "update": update}
        })
    }
    fn text(&self, text: &str) -> Value {
        self.update(json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}))
    }
    fn end_turn(&mut self, reason: &str) -> Option<Value> {
        self.prompt
            .take()
            .map(|id| reply(&id, json!({"stopReason": reason})))
    }

    /// The messages to send for one incoming message, or an exit code.
    fn handle(&mut self, message: &Value) -> Result<Vec<Value>, i32> {
        let id = &message["id"];
        let params = &message["params"];
        let Some(method) = message["method"].as_str() else {
            return Ok(self.answered(message));
        };
        Ok(match method {
            "initialize" => vec![reply(
                id,
                json!({
                    "protocolVersion": 1,
                    "agentCapabilities": {"loadSession": false, "sessionCapabilities": {"resume": {}, "close": {}}},
                    "authMethods": []
                }),
            )],
            "session/new" | "session/resume" => {
                let Some(cwd) = params["cwd"].as_str() else {
                    return Ok(vec![failure(id, -32602, "cwd is required")]);
                };
                self.cwd = Some(PathBuf::from(cwd));
                let session = match params["sessionId"].as_str() {
                    Some(resumed) => resumed.to_owned(),
                    None => {
                        self.sessions += 1;
                        format!("fixture-session-{}", self.sessions)
                    }
                };
                self.session = Some(session.clone());
                vec![reply(
                    id,
                    json!({"sessionId": session, "configOptions": options(&self.model)}),
                )]
            }
            "session/set_config_option" => {
                let value = params["value"].as_str().unwrap_or_default();
                if params["configId"] != "model" || !MODELS.contains(&value) {
                    return Ok(vec![failure(id, -32602, "unknown option or value")]);
                }
                self.model = value.to_owned();
                vec![reply(id, json!({"configOptions": options(&self.model)}))]
            }
            "session/close" => vec![reply(id, json!({}))],
            "session/cancel" => {
                self.edit = None;
                self.end_turn("cancelled").into_iter().collect()
            }
            "session/prompt" => self.prompt(id, params)?,
            _ if !id.is_null() => vec![failure(id, -32601, "Method not found")],
            _ => vec![],
        })
    }

    fn prompt(&mut self, id: &Value, params: &Value) -> Result<Vec<Value>, i32> {
        if params["sessionId"].as_str() != self.session.as_deref() || self.prompt.is_some() {
            return Ok(vec![failure(id, -32602, "unknown session or busy")]);
        }
        let text = params["prompt"][0]["text"].as_str().unwrap_or_default();
        let mut words = text.split_whitespace();
        self.prompt = Some(id.clone());
        Ok(match words.next() {
            Some("exit") => return Err(EXIT_CODE),
            Some("hold") => vec![self.text("holding until cancelled")],
            Some("edit") => {
                let name = words.next().unwrap_or_default();
                if !plain_name(name) {
                    let mut out = vec![self.text("refusing an unsafe file name")];
                    out.extend(self.end_turn("refusal"));
                    return Ok(out);
                }
                self.permissions += 1;
                let edit = Edit {
                    permission: format!("permission-{}", self.permissions),
                    call: format!("call-{}", self.permissions),
                    name: name.to_owned(),
                };
                let out = vec![
                    self.text(&format!("I will write {name}.")),
                    self.update(json!({
                        "sessionUpdate": "tool_call", "toolCallId": edit.call, "title": format!("Write {name}"),
                        "kind": "edit", "status": "pending", "rawInput": {"path": name}
                    })),
                    json!({
                        "jsonrpc": "2.0", "id": edit.permission, "method": "session/request_permission",
                        "params": {
                            "sessionId": self.session,
                            "toolCall": {"toolCallId": edit.call},
                            "options": [
                                {"optionId": "allow", "name": "Allow", "kind": "allow_once"},
                                {"optionId": "allow-always", "name": "Always allow", "kind": "allow_always"},
                                {"optionId": "reject", "name": "Reject", "kind": "reject_once"}
                            ]
                        }
                    }),
                ];
                self.edit = Some(edit);
                out
            }
            _ => {
                let mut out = vec![self.text(&format!("fixture reply: {text}"))];
                out.extend(self.end_turn("end_turn"));
                out
            }
        })
    }

    /// A response from the client: the answer to an open permission request.
    fn answered(&mut self, message: &Value) -> Vec<Value> {
        let Some(edit) = self
            .edit
            .take_if(|edit| message["id"] == edit.permission.as_str())
        else {
            return vec![];
        };
        let outcome = &message["result"]["outcome"];
        let allowed = outcome["outcome"] == "selected"
            && matches!(outcome["optionId"].as_str(), Some("allow" | "allow-always"));
        let written = allowed
            && self
                .cwd
                .as_ref()
                .is_some_and(|cwd| std::fs::write(cwd.join(&edit.name), WRITTEN).is_ok());
        let (status, note, closing) = match (allowed, written) {
            (true, true) => ("completed", format!("wrote {}", edit.name), "Done."),
            (true, false) => (
                "failed",
                format!("could not write {}", edit.name),
                "The write failed.",
            ),
            (false, _) => ("failed", "rejected".to_owned(), "Skipped."),
        };
        let mut out = vec![
            self.update(json!({
                "sessionUpdate": "tool_call_update", "toolCallId": edit.call, "status": status,
                "content": [{"type": "content", "content": {"type": "text", "text": note}}]
            })),
            self.text(closing),
        ];
        let reason = if outcome["outcome"] == "cancelled" {
            "cancelled"
        } else {
            "end_turn"
        };
        out.extend(self.end_turn(reason));
        out
    }
}

/// Serves one agent until the reader ends. Returns the exit code the
/// process should end with when a scenario asks for one.
pub async fn serve(
    reader: impl AsyncRead + Unpin,
    mut writer: impl AsyncWrite + Unpin,
) -> std::io::Result<Option<i32>> {
    let mut agent = Agent {
        session: None,
        cwd: None,
        model: MODELS[0].to_owned(),
        sessions: 0,
        permissions: 0,
        prompt: None,
        edit: None,
    };
    let mut lines = BufReader::new(reader).lines();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        match agent.handle(&message) {
            Ok(out) => {
                for value in out {
                    let mut bytes = serde_json::to_vec(&value)?;
                    bytes.push(b'\n');
                    writer.write_all(&bytes).await?;
                }
                writer.flush().await?;
            }
            Err(code) => return Ok(Some(code)),
        }
    }
    Ok(None)
}

/// Serves on standard input and output; returns the process exit code.
pub fn serve_stdio() -> i32 {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return 1;
    };
    match runtime.block_on(serve(tokio::io::stdin(), tokio::io::stdout())) {
        Ok(code) => code.unwrap_or(0),
        Err(_) => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{duplex, AsyncBufReadExt, AsyncWriteExt, BufReader};

    struct Client {
        input: tokio::io::DuplexStream,
        output: tokio::io::Lines<BufReader<tokio::io::DuplexStream>>,
        server: tokio::task::JoinHandle<std::io::Result<Option<i32>>>,
    }
    impl Client {
        fn new() -> Self {
            let (input, server_in) = duplex(64 * 1024);
            let (server_out, output) = duplex(64 * 1024);
            Self {
                input,
                output: BufReader::new(output).lines(),
                server: tokio::spawn(serve(server_in, server_out)),
            }
        }
        async fn send(&mut self, value: Value) {
            let mut bytes = serde_json::to_vec(&value).unwrap();
            bytes.push(b'\n');
            self.input.write_all(&bytes).await.unwrap();
        }
        async fn next(&mut self) -> Value {
            let line = self.output.next_line().await.unwrap().unwrap();
            serde_json::from_str(&line).unwrap()
        }
        async fn request(&mut self, id: u32, method: &str, params: Value) -> Value {
            self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
                .await;
            self.next().await
        }
    }

    #[tokio::test]
    async fn the_fixture_agent_edits_after_permission_and_honours_cancel() {
        let dir = std::env::temp_dir().join(crate::interface::new_protocol_id("acp-fixture"));
        std::fs::create_dir_all(&dir).unwrap();
        let mut client = Client::new();
        let init = client
            .request(1, "initialize", json!({"protocolVersion": 1}))
            .await;
        assert_eq!(init["result"]["protocolVersion"], 1);
        let session = client
            .request(2, "session/new", json!({"cwd": dir, "mcpServers": []}))
            .await;
        let id = session["result"]["sessionId"].as_str().unwrap().to_owned();
        assert_eq!(
            session["result"]["configOptions"][0]["currentValue"],
            "fixture-fast"
        );
        let set = client
            .request(
                3,
                "session/set_config_option",
                json!({"sessionId": id, "configId": "model", "value": "fixture-deep"}),
            )
            .await;
        assert_eq!(
            set["result"]["configOptions"][0]["currentValue"],
            "fixture-deep"
        );

        let prompt = |n: u32, text: &str| {
            json!({"jsonrpc": "2.0", "id": n, "method": "session/prompt",
                "params": {"sessionId": id, "prompt": [{"type": "text", "text": text}]}})
        };
        client.send(prompt(4, "hello")).await;
        assert_eq!(
            client.next().await["params"]["update"]["content"]["text"],
            "fixture reply: hello"
        );
        assert_eq!(client.next().await["result"]["stopReason"], "end_turn");

        client.send(prompt(5, "edit notes.txt")).await;
        client.next().await;
        assert_eq!(
            client.next().await["params"]["update"]["rawInput"]["path"],
            "notes.txt"
        );
        let ask = client.next().await;
        assert_eq!(ask["method"], "session/request_permission");
        client
            .send(json!({"jsonrpc": "2.0", "id": ask["id"], "result": {"outcome": {"outcome": "selected", "optionId": "allow"}}}))
            .await;
        assert_eq!(
            client.next().await["params"]["update"]["status"],
            "completed"
        );
        client.next().await;
        assert_eq!(client.next().await["result"]["stopReason"], "end_turn");
        assert_eq!(
            std::fs::read_to_string(dir.join("notes.txt")).unwrap(),
            WRITTEN
        );

        client.send(prompt(6, "edit other.txt")).await;
        for _ in 0..3 {
            client.next().await;
        }
        client
            .send(json!({"jsonrpc": "2.0", "id": "permission-2", "result": {"outcome": {"outcome": "selected", "optionId": "reject"}}}))
            .await;
        assert_eq!(client.next().await["params"]["update"]["status"], "failed");
        client.next().await;
        assert_eq!(client.next().await["result"]["stopReason"], "end_turn");
        assert!(!dir.join("other.txt").exists());

        client.send(prompt(7, "edit ../escape.txt")).await;
        client.next().await;
        assert_eq!(client.next().await["result"]["stopReason"], "refusal");

        client.send(prompt(8, "hold")).await;
        client.next().await;
        client
            .send(
                json!({"jsonrpc": "2.0", "method": "session/cancel", "params": {"sessionId": id}}),
            )
            .await;
        assert_eq!(client.next().await["result"]["stopReason"], "cancelled");

        client.send(prompt(9, "exit")).await;
        assert_eq!(client.server.await.unwrap().unwrap(), Some(EXIT_CODE));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
