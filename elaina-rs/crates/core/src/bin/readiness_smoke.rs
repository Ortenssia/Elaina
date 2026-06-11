use chrono::Utc;
use elaina_core::infra::loader::bootstrap::bootstrap;
use elaina_core::infra::loader::paths::{get_project_root, require_live_state_smoke_opt_in};
use elaina_core::interface::bus::EventBus;
use elaina_core::interface::command::{AppCommand, CommandKind};
use elaina_core::interface::{CommandHandler, BACKEND_PROTOCOL_VERSION};
use serde::Serialize;
use std::path::PathBuf;

#[derive(Debug, Serialize)]
struct ReadinessSmokeEvidence {
    evidence_version: &'static str,
    generated_at: chrono::DateTime<Utc>,
    protocol_version: &'static str,
    project_root: String,
    evidence_path: String,
    primary_evidence_dir: String,
    fallback_reason: Option<String>,
    command: AppCommand,
    result: elaina_core::interface::command::CommandResult,
}

impl ReadinessSmokeEvidence {
    fn ready(&self) -> bool {
        self.result
            .payload
            .get("ready")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
    }
}

#[tokio::main]
async fn main() -> elaina_core::Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_target(false)
        .init();

    require_live_state_smoke_opt_in("readiness_smoke")?;
    let (event_bus, _rx) = EventBus::new(128);
    let context = bootstrap(event_bus).await?;
    let command = AppCommand::new(
        "cmd_readiness_smoke",
        "system.release_smoke",
        "runtime.elaina",
        CommandKind::SettingsRead,
    )
    .with_payload(serde_json::json!({ "scope": "readiness_gate" }));
    let result = context.runtime.handle_command(command.clone()).await?;

    let project_root = get_project_root();
    let primary_evidence_dir = std::env::var("ELAINA_READINESS_EVIDENCE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            project_root
                .join("Data")
                .join("Runtime")
                .join("release_evidence")
        });
    let (evidence_dir, fallback_reason) = resolve_evidence_dir(&primary_evidence_dir)?;
    let evidence_path = evidence_dir.join(format!(
        "readiness_smoke_{}.json",
        Utc::now().format("%Y%m%d_%H%M%S")
    ));

    let evidence = ReadinessSmokeEvidence {
        evidence_version: "readiness-smoke-v1",
        generated_at: Utc::now(),
        protocol_version: BACKEND_PROTOCOL_VERSION,
        project_root: project_root.to_string_lossy().to_string(),
        evidence_path: evidence_path.to_string_lossy().to_string(),
        primary_evidence_dir: primary_evidence_dir.to_string_lossy().to_string(),
        fallback_reason,
        command,
        result,
    };

    std::fs::write(
        &evidence_path,
        serde_json::to_vec_pretty(&evidence).map_err(elaina_core::AppError::from)?,
    )?;

    println!(
        "readiness_smoke ready={} path={}",
        evidence.ready(),
        evidence_path.display()
    );

    if !evidence.ready() {
        return Err(elaina_core::AppError::Other(format!(
            "readiness gate is not ready; evidence written to {}",
            evidence_path.display()
        )));
    }

    Ok(())
}

fn resolve_evidence_dir(primary: &PathBuf) -> elaina_core::Result<(PathBuf, Option<String>)> {
    match std::fs::create_dir_all(primary) {
        Ok(()) => Ok((
            primary.canonicalize().unwrap_or_else(|_| primary.clone()),
            None,
        )),
        Err(error) => {
            let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            let fallback = manifest_dir
                .join("..")
                .join("..")
                .join("target")
                .join("readiness_evidence");
            std::fs::create_dir_all(&fallback)?;
            Ok((
                fallback.canonicalize().unwrap_or(fallback),
                Some(format!(
                    "Primary evidence dir '{}' was not writable: {}",
                    primary.display(),
                    error
                )),
            ))
        }
    }
}
