use std::path::{Path, PathBuf};
use std::sync::Arc;

use elaina_core::infra::database::postgres::PostgresDatabase;
use elaina_core::infra::database::postgres_activity::PostgresActivityRepository;
use elaina_core::infra::database::postgres_memory::PostgresMemoryRepository;
use elaina_core::infra::loader::config::RuntimeConfig;
use elaina_core::infra::vfs::VfsMount;
use elaina_core::interface::bus::EventBus;
use elaina_core::interface::command::{AppCommand, CommandKind, CommandResult};
use elaina_core::plugin::runtime::scan_plugins;
use elaina_core::runtime::AppRuntime;
use elaina_core::Result;

#[tokio::main]
async fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/plugin_runtime_smoke")
        .canonicalize()
        .unwrap_or_else(|_| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin_runtime_smoke")
        });
    let plugin_dir = root.join("echo");
    std::fs::create_dir_all(&plugin_dir)?;
    std::fs::create_dir_all(root.join("Config"))?;
    std::fs::create_dir_all(root.join("Characters"))?;
    std::env::set_current_dir(&root)?;
    let sidecar = plugin_dir.join(sidecar_name());
    write_sidecar(
        &sidecar,
        r#"{"ok":true,"payload":{"sidecar":true,"message":"plugin-runtime-smoke"},"artifacts":[]}"#,
    )?;
    write_manifest(&plugin_dir)?;

    let (event_bus, _rx) = EventBus::new(16);
    let database = Arc::new(PostgresDatabase::isolated_from_env()?);
    let repo = Arc::new(PostgresMemoryRepository::new(database.clone()));
    let activity_store = Arc::new(PostgresActivityRepository::new(database));
    let runtime = AppRuntime::new_with_root(
        RuntimeConfig::default(),
        repo,
        event_bus,
        Arc::new(VfsMount::new()),
        &root,
        activity_store,
    );

    let discovered = scan_plugins(&root)?;
    for plugin in &discovered {
        plugin.register_descriptors(&runtime.registry)?;
    }
    runtime.repo.upsert_security_grant(
        "plugin.echo",
        "capability.plugin.echo.camera_capture",
        Some(&CommandKind::CameraCapture),
        "Allow plugin runtime smoke camera capability",
        &serde_json::json!({ "payload_equals": { "user_confirmed": true } }),
        None,
        "ui.frontend",
    )?;

    let result = runtime
        .dispatch(
            AppCommand::new(
                "cmd_plugin_runtime_smoke",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::PluginInvoke,
            )
            .with_payload(serde_json::json!({
                "target": "capability.plugin.echo.camera_capture",
                "payload": {"user_confirmed": true}
            }))
            .with_correlation("plugin_runtime_smoke"),
        )
        .await?;
    let nested: CommandResult = serde_json::from_value(result.payload.clone())?;
    let audit = runtime.repo.get_security_audit_log(10)?;
    let ready = result.ok
        && nested.ok
        && nested.payload["message"] == "plugin-runtime-smoke"
        && audit.iter().any(|entry| {
            entry["source"] == "plugin.echo"
                && entry["target"] == "capability.plugin.echo.camera_capture"
                && entry["allowed"] == 1
        });

    let evidence = serde_json::json!({
        "ready": ready,
        "version": "object-architecture-v3.8-preview",
        "runtime_path": "sidecar",
        "plugin_count": discovered.len(),
        "plugins": discovered.iter().map(|plugin| {
            serde_json::json!({
                "id": plugin.manifest.id,
                "source_id": plugin.manifest.source_id,
                "impl_path": plugin.impl_path,
            })
        }).collect::<Vec<_>>(),
        "nested_result": nested,
        "audit_entries": audit,
    });
    let evidence_path = root.join("plugin_runtime_smoke.json");
    std::fs::write(&evidence_path, serde_json::to_string_pretty(&evidence)?)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "ready": ready,
            "evidence_path": evidence_path,
        }))?
    );

    if ready {
        Ok(())
    } else {
        Err(elaina_core::AppError::Other(
            "Plugin runtime smoke did not reach ready=true".into(),
        ))
    }
}

fn sidecar_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "sidecar.cmd"
    } else {
        "sidecar.sh"
    }
}

fn write_sidecar(path: &Path, payload: &str) -> Result<()> {
    if cfg!(target_os = "windows") {
        std::fs::write(path, format!("@echo off\r\necho {payload}\r\n"))?;
    } else {
        std::fs::write(
            path,
            format!("#!/bin/sh\ncat >/dev/null\nprintf '%s\\n' '{payload}'\n"),
        )?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut permissions = std::fs::metadata(path)?.permissions();
            permissions.set_mode(0o755);
            std::fs::set_permissions(path, permissions)?;
        }
    }
    Ok(())
}

fn write_manifest(plugin_dir: &Path) -> Result<()> {
    std::fs::write(
        plugin_dir.join("manifest.yaml"),
        format!(
            r#"id: echo
name: Echo Runtime Plugin
version: 0.1.0
source_id: plugin.echo
runtime_impl: {}
permissions:
  - capability: capability.plugin.echo.camera_capture
    reason: Plugin runtime smoke exercises the grant and audit path.
capabilities:
  - id: capability.plugin.echo.camera_capture
    kind: camera_capture
    name: Echo Camera Capability
    input_schema:
      type: object
    output_schema:
      type: object
"#,
            sidecar_name()
        ),
    )?;
    Ok(())
}
