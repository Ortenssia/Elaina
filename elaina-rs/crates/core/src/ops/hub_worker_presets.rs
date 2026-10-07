//! The worker preset check (`--hub-worker-preset-check [id ...]`, debug
//! only): installs each preset's pin into the runtime root's
//! `Plugins/HubWorkers`, detects it, and completes a protocol handshake
//! without any model call. Pins change only with a recorded passing run.
//! It downloads packages, so it runs only when the user asks for it.
use crate::infra::hub_worker::{
    detect::{detect, WorkerProgram},
    installer::{install_package, Toolchain},
    launch::{prepare, LaunchLogin, LaunchRequest},
    presets::{worker_preset, worker_presets},
    HubWorkers,
};
use crate::infra::loader::config::{ProviderApiType, ProviderConfig};
use crate::interface::hub_worker::{WorkerObserver, WorkerPort, WorkerProtocolKind};
use crate::{AppError, Result};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path, sync::Arc, time::Instant};

/// An unreachable loopback provider: Pi starts and reports its state, and
/// any model call would fail at once.
fn unreachable_provider() -> ProviderConfig {
    ProviderConfig {
        model_parameters: Default::default(),
        api_type: ProviderApiType::OpenaiChat,
        base_url: "http://127.0.0.1:1/v1".into(),
        api_key: "stardust-keyless-probe".into(),
        timeout_seconds: 20,
        max_tokens: 1024,
        temperature: 0.0,
    }
}

async fn check_one(root: &Path, id: &str) -> Result<Value> {
    let preset =
        worker_preset(id).ok_or_else(|| AppError::NotFound(format!("No worker preset {id}")))?;
    let manifest = &preset.worker;
    let pin = manifest
        .install
        .as_ref()
        .ok_or_else(|| AppError::Config(format!("Preset {id} has no pin")))?;
    let started = Instant::now();
    let toolchain = Toolchain::discover(None, None)?;
    let managed = root.join("Plugins").join("HubWorkers").join(id);
    let installed = install_package(&managed, pin, toolchain).await?;
    let search = std::env::var_os("PATH").unwrap_or_default();
    let detection = detect(manifest, &managed, &search).await;
    let program = match detection.program {
        Some(program @ WorkerProgram::Managed(_)) => program,
        _ => {
            return Err(AppError::Other(format!(
                "Preset {id} did not resolve to its managed installation: {:?}",
                detection.detail
            )))
        }
    };
    let scratch = root
        .join("Data/Runtime/Stardust/hub/preset-check")
        .join(crate::interface::new_protocol_id(id));
    std::fs::create_dir_all(&scratch)?;
    let settings = BTreeMap::new();
    let handshake = match manifest.protocol {
        WorkerProtocolKind::Acp => {
            let launch = prepare(LaunchRequest {
                manifest,
                program: &program,
                login: LaunchLogin::Own,
                settings: &settings,
                workspace: &scratch,
                directory: &scratch,
                resume: None,
                turn_timeout_seconds: 60,
                native_shell: None,
            })?;
            let agent = crate::infra::hub_worker::acp_initialize(&launch.command).await?;
            json!({
                "protocol": "acp",
                "protocolVersion": 1,
                "resume": agent.resume,
                "load": agent.load,
                "close": agent.close,
                "authMethods": agent.auth_methods,
            })
        }
        WorkerProtocolKind::PiRpc => {
            #[cfg(windows)]
            let shell = Some(
                crate::infra::hub_worker::platform::discover_native_git_bash(
                    &scratch.join("shell-probe"),
                    &installed.toolchain.node,
                )
                .await?,
            );
            #[cfg(not(windows))]
            let shell: Option<std::path::PathBuf> = None;
            let provider = unreachable_provider();
            let launch = prepare(LaunchRequest {
                manifest,
                program: &program,
                login: LaunchLogin::Provider {
                    provider: &provider,
                    model: "probe-model",
                },
                settings: &settings,
                workspace: &scratch,
                directory: &scratch,
                resume: None,
                turn_timeout_seconds: 60,
                native_shell: shell.as_deref(),
            })?;
            let observer: WorkerObserver = Arc::new(|_| Box::pin(async { Ok(()) }));
            let session = HubWorkers.open(launch, observer).await?;
            let identity = session.identity();
            session.close().await?;
            json!({
                "protocol": "pi_rpc",
                "stateReported": true,
                "sessionFile": !identity.native_session_id.is_empty(),
            })
        }
    };
    let _ = std::fs::remove_dir_all(&scratch);
    Ok(json!({
        "ok": true,
        "id": id,
        "package": pin.package,
        "version": installed.version,
        "installedIn": installed.directory,
        "health": detection.health,
        "handshake": handshake,
        "seconds": started.elapsed().as_secs(),
    }))
}

/// Checks the named presets, or all of them; one failure does not stop the
/// others.
pub async fn check(root: &Path, ids: &[String]) -> Value {
    let ids: Vec<String> = if ids.is_empty() {
        worker_presets()
            .iter()
            .map(|preset| preset.id.clone())
            .collect()
    } else {
        ids.to_vec()
    };
    let mut results = vec![];
    for id in &ids {
        results.push(match check_one(root, id).await {
            Ok(result) => result,
            Err(error) => json!({"ok": false, "id": id, "error": error.to_string()}),
        });
    }
    json!({
        "ok": results.iter().all(|result| result["ok"] == true),
        "root": root,
        "presets": results,
    })
}

/// The command-line entry: prints the report and returns the exit code.
pub fn run(ids: Vec<String>) -> i32 {
    let Ok(runtime) = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    else {
        return 1;
    };
    let root = crate::infra::loader::paths::get_project_root();
    let report = runtime.block_on(check(&root, &ids));
    println!("{report:#}");
    if report["ok"] == true {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn unknown_presets_fail_without_touching_anything() {
        let root = std::env::temp_dir().join(crate::interface::new_protocol_id("preset-check"));
        let report = check(&root, &["deepseek-harness".into()]).await;
        assert_eq!(report["ok"], false);
        assert!(report["presets"][0]["error"]
            .as_str()
            .unwrap()
            .contains("deepseek-harness"));
        assert!(!root.exists());
    }
}
