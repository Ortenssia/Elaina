//! Debug-only real pinned-package proof against an owned local model endpoint.
//! This bypass is confined to acceptance: production still verifies Git ownership.
use super::{
    configuration,
    installer::{self, Toolchain},
    worktree, StardustCodeHarness,
};
use crate::infra::loader::config::RuntimeConfig;
use crate::interface::stardust_code::*;
use anyhow::{anyhow, bail, Context, Result};
use futures::FutureExt;
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{mpsc, Notify},
    task::{JoinHandle, JoinSet},
};

const FIXTURE_API_KEY: &str = "fixture-active-key";
const FIRST_FIXTURE_REPLY: &str = "fixture-reply-FIRST\ncredential-marker:fixture-active-key";

struct LocalModel {
    url: String,
    captures: Arc<Mutex<Vec<Value>>>,
    task: JoinHandle<()>,
    held: Arc<Notify>,
}
impl Drop for LocalModel {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl LocalModel {
    async fn new(node: &Path) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}/v1", listener.local_addr()?);
        let captures = Arc::new(Mutex::new(vec![]));
        let retained = captures.clone();
        let held = Arc::new(Notify::new());
        let held_server = held.clone();
        let selected_node = crate::infra::hub_worker::paths::external_path(node);
        let task = tokio::spawn(async move {
            let mut children = JoinSet::new();
            loop {
                tokio::select! {accept=listener.accept()=>{let Ok((stream,_))=accept else{break};let captures=retained.clone();let held=held_server.clone();let node=selected_node.clone();children.spawn(async move{let _=serve_model(stream,captures,held,&node).await;});},_=children.join_next(),if !children.is_empty()=>{}}
            }
        });
        Ok(Self {
            url,
            captures,
            task,
            held,
        })
    }
}
async fn serve_model(
    mut stream: TcpStream,
    captures: Arc<Mutex<Vec<Value>>>,
    held: Arc<Notify>,
    selected_node: &Path,
) -> Result<()> {
    let mut bytes = vec![];
    let split = loop {
        let mut b = [0; 8192];
        let n = stream.read(&mut b).await?;
        if n == 0 {
            bail!("Model request truncated")
        };
        bytes.extend_from_slice(&b[..n]);
        if bytes.len() > 3 * 1024 * 1024 {
            bail!("Model request exceeded bound")
        };
        if let Some(i) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
    };
    let header = std::str::from_utf8(&bytes[..split])?;
    let length: usize = header
        .lines()
        .find_map(|l| {
            l.split_once(':')
                .filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                .map(|(_, v)| v.trim().parse())
        })
        .ok_or_else(|| anyhow!("Model request omitted content length"))??;
    let authorization = header.lines().find_map(|line| {
        line.split_once(':')
            .filter(|(key, _)| key.eq_ignore_ascii_case("authorization"))
            .map(|(_, value)| value.trim())
    });
    if authorization != Some(format!("Bearer {FIXTURE_API_KEY}").as_str()) {
        stream
            .write_all(
                b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .await?;
        stream.shutdown().await?;
        bail!("Actual fixture model request did not authenticate with the selected key");
    }
    if length > 3 * 1024 * 1024 {
        bail!("Model body exceeded bound")
    };
    while bytes.len() < split + length {
        let mut b = [0; 8192];
        let n = stream.read(&mut b).await?;
        if n == 0 {
            bail!("Model body truncated")
        };
        bytes.extend_from_slice(&b[..n]);
    }
    let body: Value = serde_json::from_slice(&bytes[split..split + length])?;
    if body["model"] != "fixture-model" {
        bail!("Harness substituted another model")
    };
    let messages = body["messages"]
        .as_array()
        .ok_or_else(|| anyhow!("Missing model messages"))?;
    let user = fixture_prompt(messages)
        .ok_or_else(|| anyhow!("Model request omitted an admitted fixture marker"))?;
    let after_tool = messages.last().is_some_and(|m| m["role"] == "tool");
    let is_dsh = body["tools"].as_array().is_some_and(|t| {
        t.iter()
            .any(|t| t["function"]["name"] == "pwsh" || t["function"]["name"] == "get_goal")
    });
    let index = {
        let mut guard = captures.lock().unwrap();
        if guard.len() >= 64 {
            bail!("Model request count exceeded bound")
        };
        guard.push(body.clone());
        guard.len()
    };
    stream
        .write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
        )
        .await?;
    async fn chunk(stream: &mut TcpStream, delta: Value, finish: Value) -> Result<()> {
        let value = json!({"id":"owned-local-fixture","object":"chat.completion.chunk","created":1,"model":"fixture-model","choices":[{"index":0,"delta":delta,"finish_reason":finish}]});
        stream
            .write_all(format!("data: {value}\n\n").as_bytes())
            .await?;
        Ok(())
    }
    chunk(&mut stream, json!({"role":"assistant"}), Value::Null).await?;
    if user.contains("HOLD_CANCEL") {
        chunk(&mut stream, json!({"content":"held-prefix"}), Value::Null).await?;
        stream.flush().await?;
        held.notify_one();
        // The real native abort must drop its HTTP request; no timer manufactures
        // cancellation or a native terminal response.
        let mut b = [0; 1];
        let _ = stream.read(&mut b).await?;
        return Ok(());
    }
    if !after_tool
        && (user.contains("PERMIT_ALLOW")
            || user.contains("PERMIT_REJECT")
            || user.contains("READ_SEED")
            || user.contains("CHECK_ENV"))
    {
        let (name, args) = if user.contains("READ_SEED") {
            (
                "read",
                if is_dsh {
                    json!({"file_path":"seed.txt"})
                } else {
                    json!({"path":"seed.txt"})
                },
            )
        } else if is_dsh {
            let file = if user.contains("REJECT") {
                "denied.txt"
            } else {
                "allowed.txt"
            };
            let command = if cfg!(windows) {
                format!("Set-Content -LiteralPath '{file}' -Value 'actual native file publication' -NoNewline; Write-Output 'actual-native-permission'; Write-Output ('fixture-env:' + (@{{home=$env:HOME;profile=$env:USERPROFILE;ambientOpenAI=[bool]$env:OPENAI_API_KEY;ambientAnthropic=[bool]$env:ANTHROPIC_API_KEY;key=$env:STARDUST_HARNESS_API_KEY;cwd=(Get-Location).Path}} | ConvertTo-Json -Compress))")
            } else {
                format!("printf 'actual native file publication' > '{file}'; printf 'actual-native-permission\n'; node -e \"console.log('fixture-env:'+JSON.stringify({{home:process.env.HOME,profile:process.env.USERPROFILE,ambientOpenAI:!!process.env.OPENAI_API_KEY,ambientAnthropic:!!process.env.ANTHROPIC_API_KEY,key:process.env.STARDUST_HARNESS_API_KEY,cwd:process.cwd()}}))\"")
            };
            (
                if cfg!(windows) { "pwsh" } else { "bash" },
                json!({"command":command,"description":"Publish one approved owned acceptance file","sandbox_permissions":"danger-full-access","justification":"Verify an explicit one-shot write permission in the owned acceptance workspace."}),
            )
        } else if user.contains("CHECK_ENV") {
            (
                "bash",
                json!({"command":native_environment_command(selected_node)}),
            )
        } else {
            (
                "write",
                json!({"path":if user.contains("REJECT"){"denied.txt"}else{"allowed.txt"},"content":"actual native file publication"}),
            )
        };
        if !body["tools"]
            .as_array()
            .is_some_and(|t| t.iter().any(|t| t["function"]["name"] == name))
        {
            bail!("Real harness did not advertise required fixture tool {name}")
        };
        chunk(&mut stream,json!({"tool_calls":[{"index":0,"id":format!("native-fixture-{index}"),"type":"function","function":{"name":name,"arguments":args.to_string()}}]}),Value::Null).await?;
        chunk(&mut stream, json!({}), json!("tool_calls")).await?;
    } else {
        let reply = if user.contains("HELLO_ONE") {
            FIRST_FIXTURE_REPLY
        } else if user.contains("HELLO_TWO") {
            "fixture-reply-SECOND"
        } else if user.contains("RESUME_AFTER_CLOSE") {
            "fixture-reply-RESUMED"
        } else {
            "fixture-tool-settled"
        };
        chunk(&mut stream, json!({"content":reply}), Value::Null).await?;
        chunk(&mut stream, json!({}), json!("stop")).await?;
    }
    stream.write_all(b"data: [DONE]\n\n").await?;
    stream.shutdown().await?;
    Ok(())
}
fn text(value: &Value) -> String {
    if let Some(s) = value.as_str() {
        s.into()
    } else if let Some(a) = value.as_array() {
        a.iter()
            .filter_map(|v| v["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        String::new()
    }
}
// Native harnesses can append user-role runtime context after the admitted
// instruction. Recognize only the exact commands owned by this local fixture.
fn fixture_prompt(messages: &[Value]) -> Option<&'static str> {
    const MARKERS: [&str; 8] = [
        "HELLO_ONE",
        "HELLO_TWO",
        "READ_SEED",
        "PERMIT_ALLOW",
        "PERMIT_REJECT",
        "CHECK_ENV",
        "HOLD_CANCEL",
        "RESUME_AFTER_CLOSE",
    ];
    messages
        .iter()
        .rev()
        .filter(|m| m["role"] == "user")
        .find_map(|message| {
            let content = text(&message["content"]);
            MARKERS.iter().copied().find(|marker| content == *marker)
        })
}
fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}
fn native_environment_command(node: &Path) -> String {
    let node = node.to_string_lossy();
    #[cfg(windows)]
    let node = node.replace('\\', "/");
    let script = "console.log('fixture-env:'+JSON.stringify({home:process.env.HOME,profile:process.env.USERPROFILE,ambientOpenAI:!!process.env.OPENAI_API_KEY,ambientAnthropic:!!process.env.ANTHROPIC_API_KEY,key:process.env.STARDUST_HARNESS_API_KEY,cwd:process.cwd()}))";
    format!("{} -e {}", shell_quote(&node), shell_quote(script))
}
fn native_environment_receipt(
    kind: CodeHarnessKind,
    environment_turn: &str,
    events: &[CodeHarnessEvent],
) -> Result<Value> {
    let expected_tool = if kind == CodeHarnessKind::PiRpc || !cfg!(windows) {
        "bash"
    } else {
        "pwsh"
    };
    let proposals = events
        .iter()
        .filter_map(|event| {
            if event.turn_id.as_deref() != Some(environment_turn) {
                return None;
            }
            if let CodeHarnessEventKind::ToolProposal {
                call_id,
                tool,
                arguments,
            } = &event.event
            {
                let args: Value = serde_json::from_str(arguments).ok()?;
                if tool == expected_tool
                    && ((kind == CodeHarnessKind::DeepseekAcp && args.is_null())
                        || args["command"]
                            .as_str()
                            .is_some_and(|command| command.contains("fixture-env:")))
                {
                    return Some((call_id, tool));
                }
            }
            None
        })
        .collect::<Vec<_>>();
    if proposals.len() != 1 {
        bail!(
            "{} actual native environment turn {environment_turn} has {} matching tool proposals",
            kind.name(),
            proposals.len()
        );
    }
    let (call_id, tool) = proposals[0];
    let (status, output) = events
        .iter()
        .find_map(|event| {
            if let CodeHarnessEventKind::ToolReceipt {
                call_id: receipt_id,
                status,
                output,
            } = &event.event
            {
                if receipt_id == call_id && event.turn_id.as_deref() == Some(environment_turn) {
                    return Some((*status, output));
                }
            }
            None
        })
        .ok_or_else(|| {
            anyhow!(
                "{} actual native environment receipt missing for {tool}/{call_id}",
                kind.name()
            )
        })?;
    if status != CodeToolStatus::Succeeded {
        bail!(
            "{} actual native environment {tool}/{call_id} status={status:?}: {}",
            kind.name(),
            output.chars().take(512).collect::<String>()
        );
    }
    output
        .split("fixture-env:")
        .nth(1)
        .and_then(|s| s.lines().next())
        .and_then(|s| serde_json::from_str(s).ok())
        .ok_or_else(|| {
            anyhow!(
                "{} actual native environment {tool}/{call_id} succeeded without valid JSON marker",
                kind.name()
            )
        })
}
fn fixture_environment_key_valid(kind: CodeHarnessKind, key: &Value) -> bool {
    match kind {
        CodeHarnessKind::PiRpc => key == "[credential]",
        CodeHarnessKind::DeepseekAcp => key.is_null(),
        CodeHarnessKind::CustomAcp => false,
    }
}
fn plugin(kind: CodeHarnessKind) -> CodePlugin {
    CodePlugin {
        id: kind.plugin_id().into(),
        kind,
        name: kind.name().into(),
        enabled: true,
        installation_status: CodeInstallationStatus::Ready,
        revision: 1,
        config: CodePluginConfig {
            turn_timeout_seconds: 60,
            ..Default::default()
        },
        installation: None,
        custom_launch: None,
        probe: None,
        error: None,
        created_at: "fixture".into(),
        updated_at: "fixture".into(),
    }
}
async fn launch(
    port: &StardustCodeHarness,
    assets: &Path,
    root: &Path,
    kind: CodeHarnessKind,
) -> Result<CodeHarnessLaunch> {
    let source = root.join(crate::interface::new_protocol_id("managed_source"));
    std::fs::create_dir_all(&source)?;
    std::fs::write(source.join("seed.txt"), "immutable actual native read seed")?;
    for args in [
        vec!["init"],
        vec!["config", "user.name", "Stardust Fixture"],
        vec!["config", "user.email", "fixture@localhost"],
        vec!["add", "seed.txt"],
        vec!["commit", "-m", "Owned managed harness fixture"],
    ] {
        installer::bounded_command(
            worktree::git_command(assets, &source)?.args(args),
            Duration::from_secs(30),
        )
        .await?;
    }
    let prepared = port
        .prepare_workspace(
            &crate::interface::new_protocol_id("managed_workspace"),
            &CodeWorkspacePrepareRequest {
                name: format!("{} managed acceptance", kind.name()),
                source_root: source.canonicalize()?.to_string_lossy().into(),
                base_ref: None,
            },
        )
        .await?;
    Ok(CodeHarnessLaunch {
        session_id: crate::interface::new_protocol_id("managed_proof"),
        plugin: plugin(kind),
        workspace: prepared,
        route: CodeModelRoute {
            provider: "fixture-provider".into(),
            model: "fixture-model".into(),
        },
        reasoning: None,
        native_session_id: None,
    })
}
async fn turn(
    connection: &Arc<dyn CodeHarnessConnection>,
    prompt: &str,
    allow: bool,
    permissions: &mut mpsc::UnboundedReceiver<(CodeNativeRequestId, Vec<CodePermissionOption>)>,
) -> Result<CodeHarnessTurnResult> {
    Ok(turn_with_identity(connection, prompt, allow, permissions)
        .await?
        .1)
}
async fn turn_with_identity(
    connection: &Arc<dyn CodeHarnessConnection>,
    prompt: &str,
    allow: bool,
    permissions: &mut mpsc::UnboundedReceiver<(CodeNativeRequestId, Vec<CodePermissionOption>)>,
) -> Result<(String, CodeHarnessTurnResult)> {
    let id = crate::interface::new_protocol_id("proof_turn");
    let execution = connection.prompt(&id, prompt);
    tokio::pin!(execution);
    let result = tokio::time::timeout(Duration::from_secs(65),async{loop{tokio::select!{result=&mut execution=>return result.map_err(|e|anyhow!(e.to_string())),request=permissions.recv()=>{let(request,options)=request.ok_or_else(||anyhow!("Permission proof channel closed"))?;let selected=options.iter().find(|o|o.kind==if allow{"allow_once"}else{"reject_once"}).ok_or_else(||anyhow!("Actual permission did not advertise a one-shot option"))?;connection.answer_permission(&request,&selected.id).await?;if connection.answer_permission(&request,&selected.id).await.is_ok(){bail!("Permission could be answered twice")};}}}}).await.map_err(|_|anyhow!("Actual managed turn did not settle"))??;
    Ok((id.clone(), result))
}
async fn verify(root: &Path) -> Result<Value> {
    let assets=PathBuf::from(std::env::var_os("ELAINA_CODE_HARNESS_FIXTURE_ROOT").ok_or_else(||anyhow!("ELAINA_CODE_HARNESS_FIXTURE_ROOT must identify actual pinned package installations"))?).canonicalize()?;
    let toolchain = Toolchain::discover(None, None)?;
    let node = installer::validate(&toolchain).await?;
    let model = LocalModel::new(&toolchain.node).await?;
    let mut captured = configuration::probe_capture();
    captured.route = CodeModelRoute {
        provider: "fixture-provider".into(),
        model: "fixture-model".into(),
    };
    captured.provider.base_url = model.url.clone();
    captured.provider.api_key = FIXTURE_API_KEY.into();
    captured.timeout = 60;
    let mut config = RuntimeConfig::default();
    config
        .providers
        .insert(captured.route.provider.clone(), captured.provider.clone());
    let port = StardustCodeHarness::new(&assets, Arc::new(move || config.clone()))?;
    let mut reports = serde_json::Map::new();
    let mut all_events = vec![];
    let pins_existed = [CodeHarnessKind::PiRpc, CodeHarnessKind::DeepseekAcp]
        .iter()
        .all(|kind| {
            assets
                .join("Plugins/StardustCoding")
                .join(kind.plugin_id())
                .join(kind.version())
                .exists()
        });
    let mut environments_verified = 0;
    for kind in [CodeHarnessKind::PiRpc, CodeHarnessKind::DeepseekAcp] {
        // Calling the production installer reuses a preinstalled exact version
        // after manifest/lock SRI validation; it does not repeat npm network work.
        let installation = port
            .install(&CodeInstallRequest {
                kind,
                expected_revision: None,
                runtime: CodeRuntimeSelection {
                    node_executable: Some(toolchain.node.to_string_lossy().into()),
                    npm_executable: Some(toolchain.npm_cli.to_string_lossy().into()),
                },
            })
            .await?;
        let mut launch = launch(&port, &assets, root, kind).await?;
        launch.plugin.installation = Some(installation);
        let probe = port.probe(&launch.plugin).await?;
        if !probe.ready || probe.package_version.as_deref() != Some(kind.version()) {
            bail!("Actual production pinned package probe failed")
        };
        let admitted = port.capture_connection(&launch.route)?;
        let capture_start = model.captures.lock().unwrap().len();
        let events = Arc::new(Mutex::new(vec![]));
        let retained = events.clone();
        let (permission_tx, mut permissions) = mpsc::unbounded_channel();
        let observer: CodeHarnessObserver = Arc::new(move |event| {
            let retained = retained.clone();
            let permissions = permission_tx.clone();
            async move {
                if let CodeHarnessEventKind::Permission {
                    request_id,
                    options,
                    ..
                } = &event.event
                {
                    let _ = permissions.send((request_id.clone(), options.clone()));
                }
                retained.lock().unwrap().push(event);
                Ok(())
            }
            .boxed()
        });
        let connection = port
            .open_session(launch.clone(), admitted.clone(), observer.clone())
            .await
            .with_context(|| format!("{} actual production open", kind.name()))?;
        if connection.identity().native_session_id.is_empty() {
            bail!("Actual managed handshake omitted session identity")
        };
        for marker in ["HELLO_ONE", "HELLO_TWO", "READ_SEED"] {
            let (turn_id, result) =
                turn_with_identity(&connection, marker, true, &mut permissions).await?;
            if result.status != CodeTurnStatus::Completed {
                bail!(
                    "{} actual {marker} did not complete: {:?}",
                    kind.name(),
                    result.error
                )
            }
            if marker == "HELLO_ONE" {
                let preview = events
                    .lock()
                    .unwrap()
                    .iter()
                    .filter_map(|event| {
                        if event.turn_id.as_deref() != Some(turn_id.as_str()) {
                            return None;
                        }
                        if let CodeHarnessEventKind::Text { delta } = &event.event {
                            Some(delta.clone())
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("");
                if !preview.contains("credential-marker:[credential]")
                    || preview.contains(FIXTURE_API_KEY)
                {
                    bail!(
                        "{} actual first-response credential marker was not redacted",
                        kind.name()
                    );
                }
            }
        }
        let second = model
            .captures
            .lock()
            .unwrap()
            .iter()
            .skip(capture_start)
            .find(|b| {
                b["messages"]
                    .as_array()
                    .is_some_and(|messages| fixture_prompt(messages) == Some("HELLO_TWO"))
            })
            .cloned()
            .ok_or_else(|| anyhow!("Second actual model request not captured"))?;
        let history = second["messages"].to_string();
        if !history.contains("HELLO_ONE") || !history.contains("fixture-reply-FIRST") {
            bail!("Managed native process lost first turn history")
        };
        let mut environment_turn = None;
        for (marker, allow) in [("PERMIT_ALLOW", true), ("PERMIT_REJECT", false)] {
            let checkpoint = events.lock().unwrap().len();
            let (turn_id, result) =
                turn_with_identity(&connection, marker, allow, &mut permissions).await?;
            if allow && kind == CodeHarnessKind::DeepseekAcp {
                environment_turn = Some(turn_id);
            }
            if result.status != CodeTurnStatus::Completed {
                bail!("Actual {marker} turn did not settle")
            }
            let journal = events.lock().unwrap();
            let receipts = journal
                .iter()
                .skip(checkpoint)
                .filter_map(|e| {
                    if let CodeHarnessEventKind::ToolReceipt { status, output, .. } = &e.event {
                        Some((*status, output))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            if allow {
                if !receipts.iter().any(|(status, output)| {
                    *status == CodeToolStatus::Succeeded
                        && (kind == CodeHarnessKind::PiRpc
                            || output.contains("actual-native-permission"))
                }) {
                    bail!("{marker} actual approved effect did not succeed")
                }
            } else if !receipts.iter().any(|(status, output)| {
                matches!(status, CodeToolStatus::Failed | CodeToolStatus::NotExecuted)
                    && !output.contains("actual-native-permission")
            }) {
                bail!("{marker} native rejection receipt missing")
            }
        }
        let workspace = Path::new(&launch.workspace.worktree_path);
        if std::fs::read_to_string(workspace.join("allowed.txt"))?
            != "actual native file publication"
            || workspace.join("denied.txt").exists()
        {
            bail!("Native allow/reject did not control actual owned file publication")
        };
        if kind == CodeHarnessKind::PiRpc {
            let (turn_id, result) =
                turn_with_identity(&connection, "CHECK_ENV", true, &mut permissions).await?;
            environment_turn = Some(turn_id);
            if result.status != CodeTurnStatus::Completed {
                bail!("Actual native environment probe failed")
            }
        }
        {
            let environment_turn = environment_turn.as_deref().ok_or_else(|| {
                anyhow!("{} actual environment turn was not admitted", kind.name())
            })?;
            let env = native_environment_receipt(kind, environment_turn, &events.lock().unwrap())?;
            let expected = assets
                .join("Data/Runtime/Stardust/code/native")
                .join(&launch.session_id)
                .join("home")
                .canonicalize()?;
            if Path::new(env["home"].as_str().unwrap_or("")).canonicalize()? != expected.clone()
                || Path::new(env["profile"].as_str().unwrap_or("")).canonicalize()? != expected
                || env["ambientOpenAI"] != false
                || env["ambientAnthropic"] != false
                || !fixture_environment_key_valid(kind, &env["key"])
            {
                bail!("Native environment was not isolated or active credential was not redacted")
            };
            if Path::new(env["cwd"].as_str().unwrap_or("")).canonicalize()?
                != workspace.canonicalize()?
            {
                bail!("Native effect did not execute in its isolated worktree")
            };
            environments_verified += 1;
        }
        let prefix = format!("{}", kind.plugin_id());
        {
            let receipts = events.lock().unwrap();
            if !receipts.iter().any(|e|matches!(&e.event,CodeHarnessEventKind::ToolReceipt{status:CodeToolStatus::Succeeded,output,..} if output.contains("immutable actual native read seed"))){bail!("{prefix} real native read receipt missing")};
            let permission_count = receipts
                .iter()
                .filter(|e| matches!(e.event, CodeHarnessEventKind::Permission { .. }))
                .count();
            if permission_count < 2 {
                bail!("{prefix} actual allow/reject permission requests were not observed")
            };
        }
        let id = crate::interface::new_protocol_id("proof_cancel");
        let pending = connection.prompt(&id, "HOLD_CANCEL");
        tokio::pin!(pending);
        let cancellation = async {
            // Both adapters cancel after actual HTTP admission and partial
            // output flush. Credential-safe batching may retain a text suffix;
            // official ACP may publish only committed assistant messages.
            model.held.notified().await;
            connection.cancel_turn(&id).await?;
            Ok::<_, anyhow::Error>(())
        };
        let (cancelled, result) = tokio::time::timeout(Duration::from_secs(65), async {
            tokio::join!(cancellation, &mut pending)
        })
        .await
        .map_err(|_| anyhow!("Actual managed cancellation did not settle"))?;
        cancelled?;
        if result?.status != CodeTurnStatus::Cancelled {
            bail!("Actual native abort was reported as completed")
        };
        launch.native_session_id = Some(connection.identity().native_session_id);
        connection.close().await?;
        let resumed = port
            .open_session(launch.clone(), admitted, observer)
            .await?;
        if resumed.identity().native_session_id != launch.native_session_id.clone().unwrap() {
            bail!("Native resume changed session identity")
        };
        let result = turn(&resumed, "RESUME_AFTER_CLOSE", true, &mut permissions).await?;
        if result.status != CodeTurnStatus::Completed {
            bail!("Actual managed resume did not settle")
        };
        resumed.close().await?;
        let native = assets
            .join("Data/Runtime/Stardust/code/native")
            .join(&launch.session_id);
        for file in if kind == CodeHarnessKind::PiRpc {
            vec![
                native.join("home/models.json"),
                native.join("home/settings.json"),
            ]
        } else {
            vec![native.join("stardust.patch.json")]
        } {
            if std::fs::read_to_string(file)?.contains(&captured.provider.api_key) {
                bail!("Native keyless configuration persisted the active credential")
            }
        }
        all_events.extend(events.lock().unwrap().clone());
        reports.insert(
            if kind == CodeHarnessKind::PiRpc {
                "pi_pinned_real_rpc"
            } else {
                "deepseek_pinned_real_acp"
            }
            .into(),
            json!(true),
        );
        reports.insert(
            if kind == CodeHarnessKind::PiRpc {
                "pi_multi_turn_settlement"
            } else {
                "deepseek_multi_turn_settlement"
            }
            .into(),
            json!(true),
        );
        reports.insert(
            if kind == CodeHarnessKind::PiRpc {
                "pi_cancel_resume"
            } else {
                "deepseek_cancel_resume"
            }
            .into(),
            json!(true),
        );
    }
    if serde_json::to_string(
        &all_events
            .iter()
            .map(|event| &event.event)
            .collect::<Vec<_>>(),
    )?
    .contains(&captured.provider.api_key)
    {
        bail!("Known active credential escaped the native observer boundary")
    };
    reports.insert("pi_permission_allow_reject".into(), json!(true));
    reports.insert("deepseek_actual_file_write".into(), json!(true));
    reports.insert(
        "deepseek_native_permission_allow_reject".into(),
        json!(true),
    );
    reports.insert(
        "native_environment_isolated".into(),
        json!(environments_verified == 2),
    );
    reports.insert("native_configs_credential_free".into(), json!(true));
    reports.insert("node_version".into(), json!(node));
    reports.insert(
        "model_requests".into(),
        json!(model.captures.lock().unwrap().len()),
    );
    reports.insert(
        "production_installer_existing_pinned_reused".into(),
        json!(pins_existed),
    );
    reports.insert("npm_install_executed_in_smoke".into(), json!(!pins_existed));
    reports.insert("production_owned_worktree_verified".into(), json!(true));
    reports.insert("managed_proof_root".into(), json!(assets));
    reports.insert("passed".into(), json!(true));
    Ok(Value::Object(reports))
}
/// Validates exact managed package metadata and performs real native RPC/ACP
/// multi-turn, effect approval, cancellation and resume against loopback only.
pub async fn run_managed_harness_acceptance(root: &Path) -> crate::Result<Value> {
    verify(root)
        .await
        .map_err(|e| crate::AppError::Other(format!("Managed native acceptance failed: {e:#}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn real_pi_held_http_admission_wakes_before_model_terminal() {
        use futures::StreamExt;
        let model = LocalModel::new(&std::env::current_exe().unwrap())
            .await
            .unwrap();
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let response = client.post(format!("{}/chat/completions", model.url))
            .bearer_auth(FIXTURE_API_KEY)
            .json(&json!({"model":"fixture-model","messages":[{"role":"user","content":"HOLD_CANCEL"}],"tools":[{"function":{"name":"bash"}}]}))
            .send().await.unwrap().error_for_status().unwrap();
        tokio::time::timeout(Duration::from_secs(2), model.held.notified())
            .await
            .unwrap();
        let mut stream = response.bytes_stream();
        let bytes = tokio::time::timeout(Duration::from_secs(2), async {
            let mut bytes = Vec::new();
            while !String::from_utf8_lossy(&bytes).contains("held-prefix") {
                bytes.extend_from_slice(&stream.next().await.unwrap().unwrap());
                assert!(bytes.len() < 16 * 1024);
            }
            bytes
        })
        .await
        .unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("[DONE]"));
        assert_eq!(
            model.captures.lock().unwrap()[0]["messages"][0]["content"],
            "HOLD_CANCEL"
        );
        drop(stream);
    }
    #[tokio::test]
    async fn real_http_history_retains_first_reply_after_trailing_native_user_context() {
        let model = LocalModel::new(&std::env::current_exe().unwrap())
            .await
            .unwrap();
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let mut messages = vec![
            json!({"role":"system","content":"owned native test context"}),
            json!({"role":"user","content":[{"type":"text","text":"HELLO_ONE"}]}),
            json!({"role":"user","content":"native runtime context"}),
            json!({"role":"user","content":[{"type":"text","text":"native skill catalog"}]}),
        ];
        async fn response_text(
            client: &reqwest::Client,
            model: &LocalModel,
            messages: &[Value],
        ) -> String {
            let response = client.post(format!("{}/chat/completions",model.url))
                .bearer_auth(FIXTURE_API_KEY)
                .json(&json!({"model":"fixture-model","messages":messages,"tools":[{"function":{"name":"pwsh"}}]}))
                .send().await.unwrap().error_for_status().unwrap().text().await.unwrap();
            assert!(response.contains("[DONE]"));
            response
                .lines()
                .filter_map(|line| line.strip_prefix("data: "))
                .filter_map(|line| serde_json::from_str::<Value>(line).ok())
                .filter_map(|frame| {
                    frame["choices"][0]["delta"]["content"]
                        .as_str()
                        .map(str::to_owned)
                })
                .collect::<Vec<_>>()
                .join("")
        }
        let first = response_text(&client, &model, &messages).await;
        assert_eq!(first, FIRST_FIXTURE_REPLY);
        messages.extend([
            json!({"role":"assistant","content":first}),
            json!({"role":"user","content":"HELLO_TWO"}),
            json!({"role":"user","content":"native context mentioning HELLO_ONE"}),
            json!({"role":"assistant","content":"READ_SEED"}),
        ]);
        assert_eq!(fixture_prompt(&messages), Some("HELLO_TWO"));
        let second = response_text(&client, &model, &messages).await;
        assert_eq!(second, "fixture-reply-SECOND");
        let captures = model.captures.lock().unwrap();
        assert_eq!(captures.len(), 2);
        let second_messages = captures[1]["messages"].as_array().unwrap();
        assert_eq!(second_messages, &messages);
        assert!(second_messages
            .iter()
            .any(|m| m["role"] == "user" && text(&m["content"]) == "HELLO_ONE"));
        assert!(second_messages
            .iter()
            .any(|m| m["role"] == "assistant" && text(&m["content"]) == FIRST_FIXTURE_REPLY));
        assert_eq!(
            fixture_prompt(&[json!({"role":"user","content":"context mentioning HELLO_ONE"})]),
            None
        );
    }
    #[tokio::test]
    async fn actual_http_requires_selected_key_and_emits_credential_proof() {
        let model = LocalModel::new(&std::env::current_exe().unwrap())
            .await
            .unwrap();
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let request =
            json!({"model":"fixture-model","messages":[{"role":"user","content":"HELLO_ONE"}]});
        for key in [None, Some("wrong-fixture-key")] {
            let mut builder = client
                .post(format!("{}/chat/completions", model.url))
                .json(&request);
            if let Some(key) = key {
                builder = builder.bearer_auth(key);
            }
            assert_eq!(
                builder.send().await.unwrap().status(),
                reqwest::StatusCode::UNAUTHORIZED
            );
        }
        assert!(model.captures.lock().unwrap().is_empty());
        let response = client
            .post(format!("{}/chat/completions", model.url))
            .bearer_auth(FIXTURE_API_KEY)
            .json(&request)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(response.contains("fixture-reply-FIRST"));
        assert!(response.contains("credential-marker:fixture-active-key"));
        assert!(response.contains("[DONE]"));
        assert_eq!(model.captures.lock().unwrap().len(), 1);
        assert!(fixture_environment_key_valid(
            CodeHarnessKind::DeepseekAcp,
            &Value::Null
        ));
        assert!(!fixture_environment_key_valid(
            CodeHarnessKind::DeepseekAcp,
            &json!("[credential]")
        ));
        assert!(!fixture_environment_key_valid(
            CodeHarnessKind::DeepseekAcp,
            &json!(FIXTURE_API_KEY)
        ));
        assert!(fixture_environment_key_valid(
            CodeHarnessKind::PiRpc,
            &json!("[credential]")
        ));
        assert!(!fixture_environment_key_valid(
            CodeHarnessKind::PiRpc,
            &Value::Null
        ));
    }
    #[test]
    fn environment_proof_requires_its_successful_actual_tool_receipt() {
        let proposal = CodeHarnessEvent {
            turn_id: Some("environment-turn".into()),
            event: CodeHarnessEventKind::ToolProposal {
                call_id: "environment-call".into(),
                tool: "bash".into(),
                arguments:
                    json!({"command":native_environment_command(Path::new("/owned/a'b/node"))})
                        .to_string(),
            },
        };
        assert_eq!(shell_quote("a'b $(ignored)"), "'a'\\''b $(ignored)'");
        let output = "fixture-env:{\"key\":\"[credential]\"}\n";
        let mut receipt = CodeHarnessEvent {
            turn_id: proposal.turn_id.clone(),
            event: CodeHarnessEventKind::ToolReceipt {
                call_id: "other-call".into(),
                status: CodeToolStatus::Succeeded,
                output: output.into(),
            },
        };
        assert!(native_environment_receipt(
            CodeHarnessKind::PiRpc,
            "environment-turn",
            &[proposal.clone(), receipt.clone()]
        )
        .is_err());
        if let CodeHarnessEventKind::ToolReceipt {
            call_id, status, ..
        } = &mut receipt.event
        {
            *call_id = "environment-call".into();
            *status = CodeToolStatus::Failed;
        }
        let error = native_environment_receipt(
            CodeHarnessKind::PiRpc,
            "environment-turn",
            &[proposal.clone(), receipt.clone()],
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains(CodeHarnessKind::PiRpc.name()) && error.contains("Failed"));
        if let CodeHarnessEventKind::ToolReceipt { status, .. } = &mut receipt.event {
            *status = CodeToolStatus::Succeeded;
        }
        assert_eq!(
            native_environment_receipt(
                CodeHarnessKind::PiRpc,
                "environment-turn",
                &[proposal.clone(), receipt.clone()]
            )
            .unwrap()["key"],
            "[credential]"
        );
        let mut unavailable = proposal;
        if let CodeHarnessEventKind::ToolProposal {
            tool, arguments, ..
        } = &mut unavailable.event
        {
            *tool = if cfg!(windows) { "pwsh" } else { "bash" }.into();
            *arguments = "null".into();
        }
        assert_eq!(
            native_environment_receipt(
                CodeHarnessKind::DeepseekAcp,
                "environment-turn",
                &[unavailable.clone(), receipt.clone()]
            )
            .unwrap()["key"],
            "[credential]"
        );
        receipt.turn_id = Some("unrelated-turn".into());
        assert!(native_environment_receipt(
            CodeHarnessKind::DeepseekAcp,
            "environment-turn",
            &[unavailable, receipt]
        )
        .is_err());
    }
}
