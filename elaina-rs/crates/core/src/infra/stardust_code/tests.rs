//! The Code workspace's launch configuration and its connection on the
//! worker adapters, over a real retained Node ACP process. The adapters' own
//! protocol tests live in `infra::hub_worker`.
use super::{configuration, driver::CodeConnection, installer::Toolchain};
use crate::infra::hub_worker::test_support::NodeAgent;
use crate::interface::{new_protocol_id, stardust_code::*};
use crate::AppError;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::mpsc;

fn launch(agent: &NodeAgent, scenario: &str) -> CodeHarnessLaunch {
    let route = configuration::probe_capture().route;
    let now = chrono::Utc::now().to_rfc3339();
    CodeHarnessLaunch {
        session_id: new_protocol_id("native_session"),
        plugin: CodePlugin {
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
                executable: agent.node.to_string_lossy().into(),
                args: vec![
                    agent.script.to_string_lossy().into(),
                    scenario.into(),
                    agent.log.to_string_lossy().into(),
                    agent.env.to_string_lossy().into(),
                ],
                credential_environment_key: None,
                endpoint_environment_key: None,
                model_option_value: Some("opaque-model".into()),
            }),
            probe: None,
            error: None,
            created_at: now.clone(),
            updated_at: now,
        },
        workspace: CodePreparedWorkspace {
            source_root: agent.root.to_string_lossy().into(),
            worktree_path: agent.root.to_string_lossy().into(),
            branch: "fixture".into(),
            base_ref: "HEAD".into(),
        },
        route,
        reasoning: None,
        native_session_id: None,
    }
}

async fn open(
    agent: &NodeAgent,
    scenario: &str,
    observer: CodeHarnessObserver,
) -> Arc<CodeConnection> {
    tokio::time::timeout(
        Duration::from_secs(10),
        CodeConnection::open(
            &agent.root,
            launch(agent, scenario),
            &configuration::probe_capture(),
            None,
            observer,
        ),
    )
    .await
    .unwrap()
    .unwrap()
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

#[tokio::test]
async fn the_workspace_sees_proposal_attempt_permission_and_receipt_in_order() {
    let agent = NodeAgent::new();
    let (obs, mut events) = observer();
    let connection = open(&agent, "one-shot", obs).await;
    let running = connection.clone();
    let task = tokio::spawn(async move { running.prompt("turn-1", "permission").await });
    let mut journal = vec![];
    let request = loop {
        let e = tokio::time::timeout(Duration::from_secs(10), events.recv())
            .await
            .unwrap()
            .unwrap();
        journal.push(e.clone());
        if let CodeHarnessEventKind::Permission { request_id, .. } = e.event {
            break request_id;
        }
    };
    assert!(matches!(
        journal
            .iter()
            .map(|e| &e.event)
            .collect::<Vec<_>>()
            .as_slice(),
        [
            CodeHarnessEventKind::ToolProposal { .. },
            CodeHarnessEventKind::ToolAttempt { .. },
            CodeHarnessEventKind::Permission { .. },
        ]
    ));
    assert_eq!(
        connection.identity().permission_mode,
        "native_required_operations"
    );
    connection
        .answer_permission(&request, "native-allow-id")
        .await
        .unwrap();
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
    connection.close().await.unwrap();
}

#[tokio::test]
async fn a_refused_attempt_stops_the_process_before_the_permission_reply() {
    let agent = NodeAgent::new();
    let seen = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    let obs: CodeHarnessObserver = Arc::new(move |e| {
        let log = log.clone();
        Box::pin(async move {
            let attempt = matches!(e.event, CodeHarnessEventKind::ToolAttempt { .. });
            log.lock().unwrap().push(e);
            if attempt {
                Err(AppError::Other("authorization refused the attempt".into()))
            } else {
                Ok(())
            }
        })
    });
    let connection = open(&agent, "one-shot", obs).await;
    assert!(tokio::time::timeout(
        Duration::from_secs(10),
        connection.prompt("failed", "permission")
    )
    .await
    .unwrap()
    .is_err());
    assert!(!agent
        .requests()
        .iter()
        .any(|q| q["id"] == "permission-41" && q.get("method").is_none()));
    let seen = seen.lock().unwrap();
    assert!(!seen
        .iter()
        .any(|e| matches!(e.event, CodeHarnessEventKind::Permission { .. })));
    assert!(seen
        .iter()
        .any(|e| matches!(e.event, CodeHarnessEventKind::ProcessExit { .. })));
}

#[tokio::test]
async fn permissions_beyond_one_shot_stop_the_workspace_session() {
    let agent = NodeAgent::new();
    let (obs, _events) = observer();
    let connection = open(&agent, "normal", obs).await;
    assert!(tokio::time::timeout(
        Duration::from_secs(10),
        connection.prompt("always", "permission")
    )
    .await
    .unwrap()
    .is_err());
}

#[tokio::test]
async fn actual_custom_launch_rejects_credential_argv_before_process_spawn() {
    let agent = NodeAgent::new();
    let mut launch = launch(&agent, "normal");
    launch
        .plugin
        .custom_launch
        .as_mut()
        .unwrap()
        .args
        .push("--token=stardust-keyless-probe".into());
    let (obs, _) = observer();
    assert!(CodeConnection::open(
        &agent.root,
        launch,
        &configuration::probe_capture(),
        None,
        obs
    )
    .await
    .is_err());
    assert!(!agent.log.exists());
    assert!(!agent.env.exists());
}

#[tokio::test]
async fn selected_managed_runtime_is_available_to_actual_native_child() {
    use super::installer::{bounded_command, essential_env};
    use crate::infra::hub_worker::paths::external_path;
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
    let value: serde_json::Value = serde_json::from_str(&result).unwrap();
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
    let normal = crate::infra::hub_worker::paths::external_path(&toolchain.npm_cli);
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
