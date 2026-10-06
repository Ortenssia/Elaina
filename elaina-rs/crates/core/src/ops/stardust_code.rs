//! Runtime acceptance with a real owned ACP transport fixture and the actual
//! pinned managed runtimes. All directories/settings are disposable.
use super::stardust_workbench::{command, memory_domain_snapshot, rejected, write};
use crate::infra::loader::config::{load_runtime_config, RuntimeConfig};
use crate::interface::{
    command::{AppCommand, CommandKind},
    new_protocol_id,
    stardust_code::*,
};
use crate::runtime::AppRuntime;
use crate::{AppError, Result};
use serde_json::{json, Value};
use std::{path::Path, time::Duration};

const ACP_FIXTURE: &str = r#"
import readline from 'node:readline';
import {writeFileSync,appendFileSync,existsSync} from 'node:fs';
import {join,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
const base=dirname(fileURLToPath(import.meta.url)), sid='owned-native-session';
let workspace='',pending=null, serial=0;
const options=[{id:'model',name:'Model',category:'model',type:'select',currentValue:'owned-model-option',options:[{value:'owned-model-option',name:'Owned model'}]}];
const send=v=>process.stdout.write(JSON.stringify(v)+'\n');
const result=(id,v)=>send({jsonrpc:'2.0',id,result:v});
const update=v=>send({jsonrpc:'2.0',method:'session/update',params:{sessionId:sid,update:v}});
const text=v=>update({sessionUpdate:'agent_message_chunk',content:{type:'text',text:v}});
const settle=(id,reason='end_turn')=>result(id,{stopReason:reason});
const input=readline.createInterface({input:process.stdin});
input.on('line',line=>{
 let m;try{m=JSON.parse(line)}catch{return}
 if(m.method==='initialize'){result(m.id,{protocolVersion:1,agentCapabilities:{sessionCapabilities:{resume:{},close:{}}},agentInfo:{name:'Owned ACP acceptance fixture',version:'1.0.0'}});return}
 if(m.method==='session/new'||m.method==='session/resume'){workspace=m.params.cwd||workspace;result(m.id,{sessionId:sid,configOptions:options});return}
 if(m.method==='session/set_config_option'){result(m.id,{configOptions:options});return}
 if(m.method==='session/close'){result(m.id,{});return}
 if(m.method==='session/cancel'){
   if(pending){settle(pending.promptId,'cancelled');pending=null}
   if(m.id!==undefined)result(m.id,{});return;
 }
 if(m.method==='session/prompt'){
   const prompt=m.params.prompt.map(c=>c.text||'').join('');
   appendFileSync(join(base,'received-prompts.jsonl'),JSON.stringify({prompt,session:sid})+'\n');
   if(!prompt.includes('PERMISSION')){text('ACP literal answer: '+prompt);settle(m.id);if(prompt.includes('EXIT_AFTER_TURN'))setTimeout(()=>process.exit(31),1000);return}
   const call='owned-call-'+(++serial), file=prompt.includes('REJECT')?'rejected.txt':prompt.includes('CANCEL')?'cancelled.txt':'accepted.txt';
   update({sessionUpdate:'tool_call',toolCallId:call,title:'write',kind:'other',status:'in_progress',rawInput:{path:file,content:'owned coding change'}});
   pending={promptId:m.id,requestId:'owned-permission-'+serial,call,file};
   send({jsonrpc:'2.0',id:pending.requestId,method:'session/request_permission',params:{sessionId:sid,toolCall:{toolCallId:call},options:[{optionId:'allow-once',name:'Allow once',kind:'allow_once'},{optionId:'reject-once',name:'Reject',kind:'reject_once'}]}});return;
 }
 if(pending&&m.id===pending.requestId&&m.result){
   const p=pending;pending=null;
   const allow=m.result.outcome?.outcome==='selected'&&m.result.outcome.optionId==='allow-once';
   if(allow)writeFileSync(join(workspace,p.file),'owned coding change');
   update({sessionUpdate:'tool_call_update',toolCallId:p.call,status:allow?'completed':'failed',content:[{type:'content',content:{type:'text',text:allow?'actual file written':'permission rejected'}}]});
   text(allow?'approved and written':'rejected without write');settle(p.promptId);
 }
});
input.on('close',()=>process.exit(0));
"#;

fn require(ok: bool, message: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(AppError::Other(format!("Stardust Code fixture: {message}")))
    }
}
async fn read_session(runtime: &AppRuntime, id: &str) -> Result<CodeSession> {
    Ok(serde_json::from_value(
        command(
            runtime,
            CommandKind::SettingsRead,
            json!({"scope":"stardust_code_session","session_id":id}),
        )
        .await?,
    )?)
}
async fn wait_session(runtime: &AppRuntime, id: &str, permission: bool) -> Result<CodeSession> {
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let session = read_session(runtime, id).await?;
            let pending = session
                .turns
                .iter()
                .flat_map(|t| &t.permissions)
                .any(|p| p.status == CodePermissionStatus::Pending);
            if (permission && pending)
                || (!permission
                    && !matches!(
                        session.status,
                        CodeSessionStatus::Starting
                            | CodeSessionStatus::Running
                            | CodeSessionStatus::WaitingPermission
                            | CodeSessionStatus::Stopping
                    ))
            {
                return Ok(session);
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .map_err(|_| AppError::Other("Code runtime fixture did not settle".into()))?
}
async fn plugins(runtime: &AppRuntime) -> Result<Vec<CodePlugin>> {
    Ok(serde_json::from_value(
        command(
            runtime,
            CommandKind::SettingsRead,
            json!({"scope":"stardust_code_plugins"}),
        )
        .await?,
    )?)
}
async fn wait_plugin(runtime: &AppRuntime, id: &str) -> Result<CodePlugin> {
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let plugin = plugins(runtime)
                .await?
                .into_iter()
                .find(|p| p.id == id)
                .ok_or_else(|| AppError::NotFound("Code fixture plugin disappeared".into()))?;
            if plugin.installation_status != CodeInstallationStatus::Installing {
                return Ok(plugin);
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .map_err(|_| AppError::Other("Code plugin fixture did not settle".into()))?
}
async fn wait_workspace(runtime: &AppRuntime, id: &str) -> Result<CodeWorkspace> {
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let rows: Vec<CodeWorkspace> = serde_json::from_value(
                command(
                    runtime,
                    CommandKind::SettingsRead,
                    json!({"scope":"stardust_code_workspaces"}),
                )
                .await?,
            )?;
            let workspace = rows
                .into_iter()
                .find(|w| w.id == id)
                .ok_or_else(|| AppError::NotFound("Code workspace fixture disappeared".into()))?;
            if workspace.status != CodeWorkspaceStatus::Preparing {
                return Ok(workspace);
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .map_err(|_| AppError::Other("Code workspace fixture did not settle".into()))?
}
fn git(root: &Path, args: &[&str]) -> Result<()> {
    let mut command = std::process::Command::new("git");
    command
        .arg("-c")
        .arg(format!(
            "core.hooksPath={}",
            root.join(".git/no-fixture-hooks").display()
        ))
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let result = command.output()?;
    if !result.status.success() {
        return Err(AppError::Other(format!(
            "Code fixture Git {} failed",
            args[0]
        )));
    }
    Ok(())
}
fn bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
async fn send(runtime: &AppRuntime, session: &CodeSession, prompt: &str) -> Result<CodeSession> {
    Ok(serde_json::from_value(write(runtime,json!({"action":"stardust_code_send","request":{"sessionId":session.id,"expectedRevision":session.revision,"route":session.route,"reasoning":null,"prompt":prompt}})).await?)?)
}
async fn answer(
    runtime: &AppRuntime,
    ticket: &CodePermissionTicket,
    option: &str,
) -> Result<CodeSession> {
    Ok(serde_json::from_value(write(runtime,json!({"action":"stardust_code_permission_answer","request":{"sessionId":ticket.session_id,"permissionId":ticket.id,"expectedRevision":ticket.revision,"optionId":option}})).await?)?)
}

async fn run_inner(
    runtime: &AppRuntime,
    root: &Path,
    baseline: &RuntimeConfig,
    installed: &mut Option<Value>,
    session_ids: &mut Vec<String>,
) -> Result<Value> {
    let before = serde_json::to_value(runtime.repo.get_memory_snapshot(10)?)?;
    let characters = serde_json::to_value(runtime.repo.get_all_character_states()?)?;
    let globals = command(runtime, CommandKind::SettingsRead, json!({"scope":"tasks"})).await?;
    let plans = command(
        runtime,
        CommandKind::SettingsRead,
        json!({"scope":"action_plans"}),
    )
    .await?;
    let world = world_snapshot(root)?;
    let other_paths = [
        "Config/agent_profiles.json",
        "Data/Runtime/Stardust/workbench.json",
        "Data/Runtime/Stardust/drawing/jobs.json",
    ];
    let other_before = other_paths
        .iter()
        .map(|p| bytes(&root.join(p)))
        .collect::<Result<Vec<_>>>()?;
    let catalog = command(
        runtime,
        CommandKind::SettingsRead,
        json!({"scope":"stardust_code_catalog"}),
    )
    .await?;
    require(
        catalog.as_array().is_some_and(|r| r.len() == 2),
        "managed catalog is not the two pinned releases",
    )?;
    let discovery: CodeRuntimeDiscovery = serde_json::from_value(
        write(
            runtime,
            json!({"action":"stardust_code_runtime_discover","runtime":{}}),
        )
        .await?,
    )?;
    require(
        discovery.ready,
        &format!(
            "native runtime discovery failed: {}",
            discovery.diagnostic.as_deref().unwrap_or("no diagnostic")
        ),
    )?;
    let node = discovery
        .node_executable
        .ok_or_else(|| AppError::Other("No Node executable".into()))?;
    let owned = root.join("Data/Runtime/Stardust/code/acceptance");
    std::fs::create_dir_all(&owned)?;
    let script = owned.join("owned-acp.mjs");
    std::fs::write(&script, ACP_FIXTURE)?;
    let source = owned.join("source");
    std::fs::create_dir_all(&source)?;
    std::fs::write(source.join("base.txt"), "base workspace\n")?;
    git(&source, &["init"])?;
    git(&source, &["add", "base.txt"])?;
    git(
        &source,
        &[
            "-c",
            "user.name=Stardust Acceptance",
            "-c",
            "user.email=stardust-acceptance@example.invalid",
            "commit",
            "-m",
            "fixture base",
        ],
    )?;
    let provider = json!({"base_url":"http://127.0.0.1:43101/v1","api_key":"code-fixture-secret","api_type":"openai_chat","temperature":0.2,"max_tokens":512,"timeout_seconds":10});
    write(runtime,json!({"action":"upsert_provider_config","provider_id":"fixture","provider":provider,"expected_provider":baseline.providers["fixture"]})).await?;
    *installed = Some(provider);
    let route = CodeModelRoute {
        provider: "fixture".into(),
        model: "owned-code-model".into(),
    };
    let config = CodePluginConfig {
        default_route: Some(route.clone()),
        ..Default::default()
    };
    let registered: CodePlugin = serde_json::from_value(write(runtime,json!({"action":"stardust_code_custom_register","request":{"id":"acceptance-custom","name":"Owned ACP fixture","expectedRevision":null,"launch":{"executable":node,"args":[script],"credentialEnvironmentKey":"STARDUST_HARNESS_API_KEY","endpointEnvironmentKey":"STARDUST_HARNESS_ENDPOINT","modelOptionValue":"owned-model-option"},"config":config}})).await?)?;
    require(
        registered.installation_status == CodeInstallationStatus::Installing && !registered.enabled,
        "custom registration fabricated ready success",
    )?;
    let mut plugin = wait_plugin(runtime, &registered.id).await?;
    require(
        plugin.installation_status == CodeInstallationStatus::Ready
            && plugin.probe.as_ref().is_some_and(|p| p.ready),
        "real ACP keyless handshake failed",
    )?;
    plugin = serde_json::from_value(write(runtime,json!({"action":"stardust_code_plugin_save","request":{"pluginId":plugin.id,"expectedRevision":plugin.revision,"enabled":true,"config":config}})).await?)?;
    let state = root.join("Data/Runtime/Stardust/code/state.json");
    rejected(runtime,&state,json!({"action":"stardust_code_plugin_save","request":{"pluginId":plugin.id,"expectedRevision":1,"enabled":true,"config":config}})).await?;
    let queued: CodeWorkspace = serde_json::from_value(write(runtime,json!({"action":"stardust_code_workspace_prepare","request":{"name":"Owned source worktree","sourceRoot":source,"baseRef":"HEAD"}})).await?)?;
    require(
        queued.status == CodeWorkspaceStatus::Preparing,
        "workspace preparation acknowledgement fabricated ready",
    )?;
    let workspace = wait_workspace(runtime, &queued.id).await?;
    require(
        workspace.status == CodeWorkspaceStatus::Ready,
        "isolated worktree preparation failed",
    )?;
    let prepared = workspace
        .prepared
        .as_ref()
        .ok_or_else(|| AppError::Other("Missing prepared worktree".into()))?;
    let path = Path::new(&prepared.worktree_path);
    require(
        path.canonicalize()? != source.canonicalize()?
            && std::fs::read(path.join("base.txt"))? == b"base workspace\n",
        "prepared workspace fell back to source",
    )?;
    let failed: CodeWorkspace = serde_json::from_value(write(runtime,json!({"action":"stardust_code_workspace_prepare","request":{"name":"Invalid Git source","sourceRoot":owned,"baseRef":"HEAD"}})).await?)?;
    require(
        wait_workspace(runtime, &failed.id).await?.status == CodeWorkspaceStatus::Failed
            && std::fs::read(source.join("base.txt"))? == b"base workspace\n",
        "failed Git operation modified source/fell back",
    )?;
    let first: CodeSession = serde_json::from_value(write(runtime,json!({"action":"stardust_code_start","request":{"pluginId":plugin.id,"expectedPluginRevision":plugin.revision,"workspaceId":workspace.id,"expectedWorkspaceRevision":workspace.revision,"route":route,"reasoning":null,"prompt":"  literal coding prompt\n"}})).await?)?;
    session_ids.push(first.id.clone());
    require(
        first.status == CodeSessionStatus::Starting
            && first.turns.len() == 1
            && first.turns[0].status == CodeTurnStatus::Queued,
        "start did not return durable queued acceptance",
    )?;
    let mut session = wait_session(runtime, &first.id, false).await?;
    require(
        session.status == CodeSessionStatus::Ready
            && session.turns[0].status == CodeTurnStatus::Completed
            && session.turns[0]
                .output
                .contains("  literal coding prompt\n"),
        "literal route/prompt or exact ACP settlement failed",
    )?;
    let native_id = session.native_session_id.clone();
    rejected(runtime,&state,json!({"action":"stardust_code_send","request":{"sessionId":session.id,"expectedRevision":1,"route":route,"reasoning":null,"prompt":"stale"}})).await?;
    let ack = send(runtime, &session, "PERMISSION ALLOW").await?;
    require(
        ack.turns
            .last()
            .is_some_and(|t| t.status == CodeTurnStatus::Queued),
        "new turn falsely complete before native result",
    )?;
    session = wait_session(runtime, &session.id, true).await?;
    let ticket = session
        .turns
        .last()
        .unwrap()
        .permissions
        .last()
        .unwrap()
        .clone();
    require(
        !path.join("accepted.txt").exists()
            && ticket.process_generation == session.process_generation.clone().unwrap_or_default(),
        "permission was not bound before effect",
    )?;
    answer(runtime, &ticket, "allow-once").await?;
    session = wait_session(runtime, &session.id, false).await?;
    rejected(runtime,&state,json!({"action":"stardust_code_permission_answer","request":{"sessionId":session.id,"permissionId":ticket.id,"expectedRevision":ticket.revision,"optionId":"allow-once"}})).await?;
    require(
        std::fs::read(path.join("accepted.txt"))? == b"owned coding change"
            && session
                .turns
                .last()
                .unwrap()
                .tool_records
                .iter()
                .any(|t| t.status == CodeToolStatus::Succeeded),
        "approved actual mutation/receipt missing",
    )?;
    send(runtime, &session, "PERMISSION REJECT").await?;
    session = wait_session(runtime, &session.id, true).await?;
    let reject_ticket = session
        .turns
        .last()
        .unwrap()
        .permissions
        .last()
        .unwrap()
        .clone();
    answer(runtime, &reject_ticket, "reject-once").await?;
    session = wait_session(runtime, &session.id, false).await?;
    require(
        !path.join("rejected.txt").exists()
            && session
                .turns
                .last()
                .unwrap()
                .tool_records
                .iter()
                .any(|t| t.status == CodeToolStatus::Failed),
        "reject did not prevent actual write",
    )?;
    send(runtime, &session, "PERMISSION CANCEL").await?;
    session = wait_session(runtime, &session.id, true).await?;
    let cancel_ticket = session
        .turns
        .last()
        .unwrap()
        .permissions
        .last()
        .unwrap()
        .clone();
    let turn_id = session
        .current_turn_id
        .clone()
        .ok_or_else(|| AppError::Other("Missing cancellable turn".into()))?;
    session = serde_json::from_value(write(runtime,json!({"action":"stardust_code_cancel","session_id":session.id,"turn_id":turn_id,"expected_revision":session.revision})).await?)?;
    rejected(runtime,&state,json!({"action":"stardust_code_permission_answer","request":{"sessionId":session.id,"permissionId":cancel_ticket.id,"expectedRevision":cancel_ticket.revision,"optionId":"allow-once"}})).await?;
    session = wait_session(runtime, &session.id, false).await?;
    require(
        !path.join("cancelled.txt").exists()
            && session.turns.last().unwrap().status == CodeTurnStatus::Cancelled,
        "cancel/late answer affected cancelled turn",
    )?;
    session = serde_json::from_value(write(runtime,json!({"action":"stardust_code_close","session_id":session.id,"expected_revision":session.revision})).await?)?;
    require(
        session.status == CodeSessionStatus::Stopped,
        "native session did not stop",
    )?;
    let before_resume = std::fs::read(owned.join("received-prompts.jsonl"))?;
    session = serde_json::from_value(write(runtime,json!({"action":"stardust_code_resume","session_id":session.id,"expected_revision":session.revision})).await?)?;
    session = wait_session(runtime, &session.id, false).await?;
    require(
        session.status == CodeSessionStatus::Ready
            && session.native_session_id == native_id
            && std::fs::read(owned.join("received-prompts.jsonl"))? == before_resume,
        "resume replayed prompt or lost native identity",
    )?;
    send(runtime, &session, "explicit follow-up after resume").await?;
    session = wait_session(runtime, &session.id, false).await?;
    require(
        session.turns.len() == 5
            && session.turns.last().unwrap().status == CodeTurnStatus::Completed,
        "multi-turn/native resume failed",
    )?;
    let history = command(
        runtime,
        CommandKind::SettingsRead,
        json!({"scope":"stardust_code_history","session_id":session.id,"after_seq":0,"limit":64}),
    )
    .await?;
    require(
        history["entries"].as_array().is_some_and(|r| !r.is_empty()),
        "paged durable history missing",
    )?;
    send(runtime, &session, "EXIT_AFTER_TURN").await?;
    session = wait_session(runtime, &session.id, false).await?;
    let crashed_id = session.id.clone();
    session = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let current = read_session(runtime, &crashed_id).await?;
            if current.status == CodeSessionStatus::Failed {
                return Ok::<_, AppError>(current);
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .map_err(|_| AppError::Other("Idle native process exit remained falsely ready".into()))??;
    require(
        session.error.is_some(),
        "unexpected native exit has no truthful error",
    )?;
    session = serde_json::from_value(write(runtime,json!({"action":"stardust_code_close","session_id":session.id,"expected_revision":session.revision})).await?)?;
    require(
        session.status == CodeSessionStatus::Stopped,
        "final close failed",
    )?;
    let saved = read_session(runtime, &session.id).await?;
    let removed = write(runtime,json!({"action":"stardust_code_plugin_remove","plugin_id":plugin.id,"expected_revision":plugin.revision})).await?;
    require(
        removed["removed"] == true
            && read_session(runtime, &session.id).await? == saved
            && path.join("accepted.txt").exists()
            && script.exists(),
        "plugin removal destroyed history/worktree/external executable",
    )?;
    let naked = runtime
        .dispatch(
            AppCommand::new(
                new_protocol_id("naked-code"),
                "ui.frontend",
                "capability.stardust_code_execute",
                CommandKind::SettingsWrite,
            )
            .with_payload(json!({"operation":"start","pluginId":"acceptance-custom"})),
        )
        .await;
    require(
        naked.is_err() || naked.is_ok_and(|r| !r.ok),
        "manual coding scope was executable",
    )?;
    require(
        !std::fs::read_to_string(&state)?.contains("code-fixture-secret"),
        "credentials entered code journal",
    )?;
    let after = serde_json::to_value(runtime.repo.get_memory_snapshot(10)?)?;
    require(
        memory_domain_snapshot(before.clone()) == memory_domain_snapshot(after.clone())
            && characters == serde_json::to_value(runtime.repo.get_all_character_states()?)?
            && globals
                == command(runtime, CommandKind::SettingsRead, json!({"scope":"tasks"})).await?
            && plans
                == command(
                    runtime,
                    CommandKind::SettingsRead,
                    json!({"scope":"action_plans"}),
                )
                .await?
            && world == world_snapshot(root)?
            && other_before
                == other_paths
                    .iter()
                    .map(|p| bytes(&root.join(p)))
                    .collect::<Result<Vec<_>>>()?,
        "coding changed Lumos/global/other platform state",
    )?;
    require(
        after["counts"]["security_audit_log"]
            .as_i64()
            .unwrap_or_default()
            > before["counts"]["security_audit_log"]
                .as_i64()
                .unwrap_or_default(),
        "canonical coding audit not retained",
    )?;
    let managed =
        crate::infra::stardust_code::acceptance::run_managed_harness_acceptance(root).await?;
    Ok(
        json!({"runtime_command_path":true,"real_runtime_discovery":true,"pinned_catalog":true,"custom_real_handshake":true,"plugin_revision_cas":true,"actual_isolated_git_worktree":true,"failed_git_no_source_fallback":true,"durable_queued_acceptance":true,"literal_prompt_explicit_route":true,"multi_turn_exact_settlement":true,"permission_bound_before_effect":true,"allow_actual_file_receipt":true,"reject_prevents_mutation":true,"consumed_permission_not_replayed":true,"cancel_late_permission_fenced":true,"native_stop_resume_without_prompt_replay":true,"paged_durable_history":true,"idle_process_crash_truthful_status":true,"plugin_removal_preserves_history_changes":true,"manual_scope_denied":true,"credentials_absent_journal":true,"lumos_global_and_other_workspaces_unchanged":true,"authorization_audit_retained":true,"managed_harnesses":managed}),
    )
}

pub async fn run(runtime: &AppRuntime, root: &Path) -> Result<Value> {
    let baseline = runtime.current_runtime_config();
    let mut installed = None;
    let mut session_ids = Vec::new();
    let result = run_inner(runtime, root, &baseline, &mut installed, &mut session_ids).await;
    for id in session_ids {
        if let Ok(session) = read_session(runtime, &id).await {
            if session.status.active() {
                let _ = write(runtime,json!({"action":"stardust_code_close","session_id":id,"expected_revision":session.revision})).await;
            }
        }
    }
    if let Some(provider) = installed {
        write(runtime,json!({"action":"upsert_provider_config","provider_id":"fixture","provider":baseline.providers["fixture"],"expected_provider":provider})).await?;
    }
    // Configuration on disk and in memory must both match the pre-test snapshot.
    require(
        serde_json::to_value(load_runtime_config(&root.join("Config"))?)?
            == serde_json::to_value(baseline)?,
        "fixture settings restore failed",
    )?;
    result
}

/// Every file of the disposable World directory, to prove it is untouched.
fn world_snapshot(root: &Path) -> Result<std::collections::BTreeMap<std::path::PathBuf, Vec<u8>>> {
    fn visit(
        base: &Path,
        path: &Path,
        rows: &mut std::collections::BTreeMap<std::path::PathBuf, Vec<u8>>,
    ) -> Result<()> {
        match std::fs::symlink_metadata(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.into()),
            Ok(m) if m.is_dir() && !m.file_type().is_symlink() => {
                for entry in std::fs::read_dir(path)? {
                    visit(base, &entry?.path(), rows)?;
                }
            }
            Ok(m)
                if m.is_file()
                    && !m.file_type().is_symlink()
                    && m.len() <= 4 * 1024 * 1024
                    && rows.len() < 2048 =>
            {
                rows.insert(
                    path.strip_prefix(base)
                        .map_err(|e| AppError::Other(e.to_string()))?
                        .to_owned(),
                    std::fs::read(path)?,
                );
            }
            Ok(_) => {
                return Err(AppError::Other(
                    "Unsupported disposable World snapshot entry".into(),
                ))
            }
        }
        Ok(())
    }
    let base = root.join("Characters/Elaina/World");
    let mut rows = std::collections::BTreeMap::new();
    visit(&base, &base, &mut rows)?;
    Ok(rows)
}
