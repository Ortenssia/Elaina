//! Real retained Node processes speaking ACP v1. These fixtures verify our
//! protocol boundary, not compatibility of an installed third-party package.
use super::{configuration, driver::NativeConnection, installer::Toolchain};
use crate::interface::{new_protocol_id, stardust_code::*};
use crate::AppError;
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::mpsc;

const ACP: &str = r#"
import fs from 'node:fs';
const scenario=process.argv[2],log=process.argv[3],envLog=process.argv[4];
fs.writeFileSync(envLog,JSON.stringify({selected:process.env.SELECTED_KEY??null,hidden:process.env.STARDUST_HARNESS_API_KEY??null,ambient:process.env.OPENAI_API_KEY??null}));
let current='opaque-model',pending=null,permission=null,text='';
const option=()=>[{id:'native-model-config',name:'Model',category:'model',type:'select',currentValue:current,options:[{value:'opaque-model',name:'Fixture keyless model'}]}];
const send=v=>process.stdout.write(JSON.stringify(v)+'\n');
const reply=(id,result)=>send({jsonrpc:'2.0',id,result});
const update=u=>send({jsonrpc:'2.0',method:'session/update',params:{sessionId:'actual-native-session',update:u}});
function handle(q){
 fs.appendFileSync(log,JSON.stringify(q)+'\n');
 if(q.method==='initialize')return reply(q.id,{protocolVersion:1,agentCapabilities:{sessionCapabilities:{resume:{},close:{}}}});
 if(q.method==='session/new'||q.method==='session/resume')return reply(q.id,{sessionId:'actual-native-session',configOptions:option()});
 if(q.method==='session/set_config_option'){current=q.params.value;return reply(q.id,{configOptions:option()});}
 if(q.method==='session/close')return reply(q.id,{});
 if(q.method==='session/cancel'){
  if(pending){update({sessionUpdate:'agent_message_chunk',content:{type:'text',text:'late cancelled text'}});reply(pending,{stopReason:'cancelled'});pending=null;}
  return;
 }
 if(q.method==='session/prompt'){
  pending=q.id;
  const input=q.params.prompt[0].text;
  if(scenario==='idle-exit'){update({sessionUpdate:'agent_message_chunk',content:{type:'text',text:'completed'}});reply(q.id,{stopReason:'end_turn'});pending=null;setTimeout(()=>process.exit(23),100);return;}
  if(input==='split-secret'){
   const key=process.env.SELECTED_KEY;update({sessionUpdate:'agent_message_chunk',content:{type:'text',text:'x'.repeat(4096)+key.slice(0,13)}});
   update({sessionUpdate:'agent_message_chunk',content:{type:'text',text:key.slice(13)+' after'}});reply(q.id,{stopReason:'end_turn'});pending=null;return;
  }
  if(input==='held-cancel'){update({sessionUpdate:'agent_message_chunk',content:{type:'text',text:'partial'.repeat(800)}});return;}
  if(input==='permission'){
   update({sessionUpdate:'tool_call',toolCallId:'actual-call',title:'Edit fixture',status:'pending',rawInput:{file:'owned.txt'}});
   update({sessionUpdate:'tool_call_update',toolCallId:'actual-call',status:'in_progress'});
   permission='permission-41';send({jsonrpc:'2.0',id:permission,method:'session/request_permission',params:{sessionId:'actual-native-session',toolCall:{toolCallId:'actual-call'},options:[{optionId:'native-allow-id',name:'Allow once',kind:'allow_once'},{optionId:'native-deny-id',name:'Reject once',kind:'reject_once'}]}});return;
  }
  update({sessionUpdate:'agent_message_chunk',content:{type:'text',text:'literal\u2028separator'}});
  reply(q.id,{stopReason:'end_turn'});pending=null;return;
 }
 if(q.id===permission){
  update({sessionUpdate:'tool_call_update',toolCallId:'actual-call',status:'completed',content:[{type:'content',content:{type:'text',text:'native receipt'}}]});
  update({sessionUpdate:'agent_message_chunk',content:{type:'text',text:'permission finished'}});
  reply(pending,{stopReason:'end_turn'});permission=null;pending=null;
 }
}
process.stdin.setEncoding('utf8');
process.stdin.on('data',chunk=>{text+=chunk;let i;while((i=text.indexOf('\n'))>=0){const line=text.slice(0,i);text=text.slice(i+1);if(line.trim())handle(JSON.parse(line));}});
process.stdin.on('end',()=>process.exit(0));
"#;
struct Fixture {
    root: PathBuf,
    launch: CodeHarnessLaunch,
    log: PathBuf,
    env: PathBuf,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
impl Fixture {
    fn new(scenario: &str, explicit_key: bool) -> Self {
        let root = std::env::temp_dir().join(new_protocol_id("native-acp-test"));
        std::fs::create_dir_all(&root).unwrap();
        let script = root.join("actual-acp.mjs");
        std::fs::write(&script, ACP).unwrap();
        let log = root.join("requests.jsonl");
        let env = root.join("environment.json");
        let node = Toolchain::discover(None, None)
            .expect("Native ACP integration fixtures require the project Node/npm toolchain")
            .node;
        let route = configuration::probe_capture().route;
        let now = chrono::Utc::now().to_rfc3339();
        let plugin = CodePlugin {
            id: "native-fixture".into(),
            kind: CodeHarnessKind::CustomAcp,
            name: "Actual keyless ACP fixture".into(),
            enabled: true,
            installation_status: CodeInstallationStatus::Ready,
            revision: 1,
            config: CodePluginConfig {
                default_route: Some(route.clone()),
                turn_timeout_seconds: 10,
                ..Default::default()
            },
            installation: None,
            custom_launch: Some(CodeCustomLaunch {
                executable: node.to_string_lossy().into(),
                args: vec![
                    script.to_string_lossy().into(),
                    scenario.into(),
                    log.to_string_lossy().into(),
                    env.to_string_lossy().into(),
                ],
                credential_environment_key: explicit_key.then(|| "SELECTED_KEY".into()),
                endpoint_environment_key: None,
                model_option_value: Some("opaque-model".into()),
            }),
            probe: None,
            error: None,
            created_at: now.clone(),
            updated_at: now,
        };
        let launch = CodeHarnessLaunch {
            session_id: new_protocol_id("native_session"),
            plugin,
            workspace: CodePreparedWorkspace {
                source_root: root.to_string_lossy().into(),
                worktree_path: root.to_string_lossy().into(),
                branch: "fixture".into(),
                base_ref: "HEAD".into(),
            },
            route,
            reasoning: None,
            native_session_id: None,
        };
        Self {
            root,
            launch,
            log,
            env,
        }
    }
    async fn open(&self, observer: CodeHarnessObserver) -> Arc<NativeConnection> {
        tokio::time::timeout(
            Duration::from_secs(10),
            NativeConnection::open(
                &self.root,
                self.launch.clone(),
                &configuration::probe_capture(),
                None,
                observer,
            ),
        )
        .await
        .unwrap()
        .unwrap()
    }
    fn requests(&self) -> Vec<Value> {
        std::fs::read_to_string(&self.log)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }
}
fn observer() -> (
    CodeHarnessObserver,
    mpsc::UnboundedReceiver<CodeHarnessEvent>,
) {
    let (tx, rx) = mpsc::unbounded_channel();
    (
        Arc::new(move |e| {
            let tx = tx.clone();
            Box::pin(async move {
                tx.send(e)
                    .map_err(|_| AppError::Other("test observer closed".into()))?;
                Ok(())
            })
        }),
        rx,
    )
}
async fn next(rx: &mut mpsc::UnboundedReceiver<CodeHarnessEvent>) -> CodeHarnessEvent {
    tokio::time::timeout(Duration::from_secs(10), rx.recv())
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn actual_custom_acp_uses_native_option_and_permission_ids_and_commits_before_terminal() {
    let f = Fixture::new("normal", true);
    let (obs, mut events) = observer();
    let connection = f.open(obs).await;
    let c = connection.clone();
    let task = tokio::spawn(async move { c.prompt("turn-1", "permission").await });
    let mut journal = vec![];
    let ticket = loop {
        let e = next(&mut events).await;
        journal.push(e.clone());
        if let CodeHarnessEventKind::Permission {
            request_id,
            options,
            ..
        } = e.event
        {
            break (request_id, options);
        }
    };
    assert_eq!(
        ticket.0,
        CodeNativeRequestId::String("permission-41".into())
    );
    assert_eq!(ticket.1[0].id, "native-allow-id");
    assert!(journal
        .iter()
        .any(|e| matches!(e.event, CodeHarnessEventKind::ToolProposal { .. })));
    assert!(journal
        .iter()
        .any(|e| matches!(e.event, CodeHarnessEventKind::ToolAttempt { .. })));
    assert!(connection
        .answer_permission(&ticket.0, "allow-once")
        .await
        .is_err());
    connection
        .answer_permission(&ticket.0, "native-allow-id")
        .await
        .unwrap();
    assert!(connection
        .answer_permission(&ticket.0, "native-allow-id")
        .await
        .is_err());
    let result = tokio::time::timeout(Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(result.status, CodeTurnStatus::Completed);
    while let Ok(e) = events.try_recv() {
        journal.push(e);
    }
    assert!(journal.iter().any(|e| matches!(
        e.event,
        CodeHarnessEventKind::ToolReceipt {
            status: CodeToolStatus::Succeeded,
            ..
        }
    )));
    assert!(journal.iter().any(
        |e| matches!(&e.event,CodeHarnessEventKind::Text{delta} if delta=="permission finished")
    ));
    assert!(journal
        .iter()
        .all(|e| e.turn_id.as_deref() == Some("turn-1")));
    let requests = f.requests();
    assert!(requests
        .iter()
        .any(|q| q["method"] == "session/set_config_option"
            && q["params"]["configId"] == "native-model-config"
            && q["params"]["value"] == "opaque-model"));
    assert_eq!(
        requests
            .iter()
            .filter(|q| q["id"] == "permission-41" && q.get("method").is_none())
            .count(),
        1
    );
    connection.close().await.unwrap();
}

#[tokio::test]
async fn actual_cancel_before_prompt_is_fenced_and_active_cancel_preserves_retained_session() {
    let f = Fixture::new("normal", false);
    let (obs, mut events) = observer();
    let connection = f.open(obs).await;
    connection.cancel_turn("pre-cancelled").await.unwrap();
    let skipped = connection
        .prompt("pre-cancelled", "must never be sent")
        .await
        .unwrap();
    assert_eq!(skipped.status, CodeTurnStatus::Cancelled);
    assert!(!f.requests().iter().any(|q| q["method"] == "session/prompt"));
    let c = connection.clone();
    let held = tokio::spawn(async move { c.prompt("held", "held-cancel").await });
    let first = next(&mut events).await;
    assert!(matches!(first.event, CodeHarnessEventKind::Text { .. }));
    connection.cancel_turn("held").await.unwrap();
    let cancelled = tokio::time::timeout(Duration::from_secs(10), held)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(cancelled.status, CodeTurnStatus::Cancelled);
    while let Ok(e) = events.try_recv() {
        assert!(!matches!(e.event, CodeHarnessEventKind::ProcessExit { .. }));
        assert!(
            !matches!(e.event,CodeHarnessEventKind::Text{ref delta} if delta.contains("late cancelled"))
        );
    }
    let result = connection.prompt("fresh", "after cancel").await.unwrap();
    assert_eq!(result.status, CodeTurnStatus::Completed);
    let text = next(&mut events).await;
    assert!(
        matches!(&text.event,CodeHarnessEventKind::Text{delta} if delta=="literal\u{2028}separator")
    );
    assert_eq!(text.turn_id.as_deref(), Some("fresh"));
    let env: Value = serde_json::from_slice(&std::fs::read(&f.env).unwrap()).unwrap();
    assert_eq!(env, json!({"selected":null,"hidden":null,"ambient":null}));
    connection.close().await.unwrap();
}

#[tokio::test]
async fn actual_observer_failure_stops_process_before_permission_reply_and_does_not_retry() {
    let f = Fixture::new("normal", false);
    let seen = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    let obs: CodeHarnessObserver = Arc::new(move |e| {
        let log = log.clone();
        Box::pin(async move {
            let attempt = matches!(e.event, CodeHarnessEventKind::ToolAttempt { .. });
            log.lock().unwrap().push(e);
            if attempt {
                Err(AppError::Other(
                    "durable journal rejected the native attempt".into(),
                ))
            } else {
                Ok(())
            }
        })
    });
    let connection = f.open(obs).await;
    assert!(tokio::time::timeout(
        Duration::from_secs(10),
        connection.prompt("failed", "permission")
    )
    .await
    .unwrap()
    .is_err());
    assert!(connection.prompt("no-replay", "permission").await.is_err());
    let requests = f.requests();
    assert_eq!(
        requests
            .iter()
            .filter(|q| q["method"] == "session/prompt")
            .count(),
        1
    );
    assert!(!requests
        .iter()
        .any(|q| q["id"] == "permission-41" && q.get("method").is_none()));
    assert!(seen
        .lock()
        .unwrap()
        .iter()
        .any(|e| matches!(e.event, CodeHarnessEventKind::ProcessExit { .. })));
    connection.close().await.unwrap();
}

#[tokio::test]
async fn actual_idle_exit_reports_retained_process_exit_code_without_pid_reattachment() {
    let f = Fixture::new("idle-exit", false);
    let (obs, mut events) = observer();
    let connection = f.open(obs).await;
    let identity = connection.identity();
    assert!(!identity.process_generation.is_empty());
    assert_eq!(
        connection.prompt("finished", "first").await.unwrap().status,
        CodeTurnStatus::Completed
    );
    let exited = loop {
        let e = next(&mut events).await;
        if matches!(e.event, CodeHarnessEventKind::ProcessExit { .. }) {
            break e;
        }
    };
    assert!(matches!(
        exited.event,
        CodeHarnessEventKind::ProcessExit {
            exit_code: Some(23),
            ..
        }
    ));
    assert!(connection.prompt("new", "do not replay").await.is_err());
    assert_eq!(
        f.requests()
            .iter()
            .filter(|q| q["method"] == "session/prompt")
            .count(),
        1
    );
    connection.close().await.unwrap();
}

#[tokio::test]
async fn actual_custom_launch_rejects_credential_argv_before_process_spawn() {
    let mut f = Fixture::new("normal", false);
    f.launch
        .plugin
        .custom_launch
        .as_mut()
        .unwrap()
        .args
        .push("--token=stardust-keyless-probe".into());
    let (obs, _) = observer();
    assert!(NativeConnection::open(
        &f.root,
        f.launch.clone(),
        &configuration::probe_capture(),
        None,
        obs
    )
    .await
    .is_err());
    assert!(!f.log.exists());
    assert!(!f.env.exists());
}

#[tokio::test]
async fn actual_text_batches_never_reconstruct_split_active_credentials() {
    let f = Fixture::new("normal", true);
    let (obs, mut events) = observer();
    let connection = f.open(obs).await;
    let result = connection
        .prompt("secret-turn", "split-secret")
        .await
        .unwrap();
    assert_eq!(result.status, CodeTurnStatus::Completed);
    let mut text = String::new();
    while let Ok(event) = events.try_recv() {
        if let CodeHarnessEventKind::Text { delta } = event.event {
            assert!(!delta.contains("stardust-keyless-probe"));
            text.push_str(&delta);
        }
    }
    assert_eq!(text, format!("{}[credential] after", "x".repeat(4096)));
    assert!(!text.contains("stardust-keyless-probe"));
    connection.close().await.unwrap();
}

#[tokio::test]
async fn selected_managed_runtime_is_available_to_actual_native_child() {
    use super::{
        installer::{bounded_command, essential_env},
        paths::external_path,
    };
    let toolchain = Toolchain::discover(None, None).expect("Native Node/npm toolchain is required");
    let root = std::env::temp_dir().join(new_protocol_id("selected-runtime-path"));
    std::fs::create_dir_all(&root).unwrap();
    let mut command = tokio::process::Command::new(external_path(&toolchain.node));
    command.arg("-e").arg("const c=require('node:child_process').spawnSync('node',['-e','console.log(process.execPath)'],{encoding:'utf8'});if(c.status!==0)throw Error(c.error?.message||c.stderr);console.log(JSON.stringify({selected:process.execPath,child:c.stdout.trim()}));")
        .env_clear().envs(essential_env(&root))
        .env("PATH", configuration::selected_runtime_path(&toolchain.node, "").unwrap());
    let result = bounded_command(&mut command, Duration::from_secs(15))
        .await
        .unwrap();
    let value: Value = serde_json::from_str(&result).unwrap();
    assert_eq!(
        PathBuf::from(value["selected"].as_str().unwrap())
            .canonicalize()
            .unwrap(),
        toolchain.node
    );
    assert_eq!(
        PathBuf::from(value["child"].as_str().unwrap())
            .canonicalize()
            .unwrap(),
        toolchain.node
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[tokio::test]
async fn actual_native_git_bash_is_discovered_and_bound_to_selected_node() {
    let toolchain = Toolchain::discover(None, None).expect("Native Node/npm toolchain is required");
    let root = std::env::temp_dir().join(new_protocol_id("native-git-bash"));
    std::fs::create_dir_all(&root).unwrap();
    let bash = configuration::discover_native_git_bash(&root, &toolchain.node)
        .await
        .unwrap();
    assert!(bash.is_file() && bash.is_absolute());
    assert_eq!(bash, bash.canonicalize().unwrap());
    assert_eq!(
        bash.file_name()
            .unwrap()
            .to_string_lossy()
            .to_ascii_lowercase(),
        "bash.exe"
    );
    assert!(std::fs::read(
        root.join("Data/Runtime/Stardust/code/git-control/shell-probe/empty.gitconfig")
    )
    .unwrap()
    .is_empty());
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[tokio::test]
async fn actual_npm_discovery_uses_compatible_canonical_script_entry() {
    let toolchain = Toolchain::discover(None, None).expect("Native Node/npm toolchain is required");
    assert!(
        matches!(toolchain.npm_cli.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::VerbatimDisk(_)|std::path::Prefix::VerbatimUNC(_,_)))
    );
    let normal = super::paths::external_path(&toolchain.npm_cli);
    assert_eq!(normal.canonicalize().unwrap(), toolchain.npm_cli);
    let root = std::env::temp_dir().join(new_protocol_id("npm-native-path"));
    std::fs::create_dir_all(&root).unwrap();
    let port = super::StardustCodeHarness::new(
        &root,
        Arc::new(crate::infra::loader::config::RuntimeConfig::default),
    )
    .unwrap();
    let discovery = port
        .discover_runtime(&CodeRuntimeSelection {
            node_executable: Some(toolchain.node.to_string_lossy().into()),
            npm_executable: Some(toolchain.npm_cli.to_string_lossy().into()),
        })
        .await
        .unwrap();
    assert!(
        discovery.ready,
        "actual namespace→normal npm entry failed: {:?}",
        discovery.diagnostic
    );
    assert!(discovery
        .npm_version
        .is_some_and(|version| version.split('.').count() == 3));
    std::fs::remove_dir_all(root).unwrap();
}
