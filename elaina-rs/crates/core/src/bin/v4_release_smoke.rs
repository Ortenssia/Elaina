use chrono::Utc;
use elaina_core::infra::loader::bootstrap::bootstrap;
use elaina_core::infra::loader::paths::require_live_state_smoke_opt_in;
use elaina_core::interface::bus::EventBus;
use elaina_core::interface::command::{AppCommand, CommandKind};
use elaina_core::interface::CommandHandler;

#[tokio::main]
async fn main() -> elaina_core::Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_target(false)
        .init();

    require_live_state_smoke_opt_in("v4_release_smoke")?;
    let (event_bus, _rx) = EventBus::new(128);
    let context = bootstrap(event_bus).await?;
    let command = AppCommand::new(
        "cmd_v4_release_smoke",
        "system.release_smoke",
        "runtime.elaina",
        CommandKind::SettingsWrite,
    )
    .with_payload(serde_json::json!({
        "action": "write_v4_release_evidence",
        "generated_at": Utc::now()
    }));
    let result = context.runtime.handle_command(command).await?;
    let ready = result
        .payload
        .get("snapshot")
        .and_then(|snapshot| snapshot.get("ready"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let path = result
        .payload
        .get("path")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("<missing>");

    println!("v4_release_smoke ready={} path={}", ready, path);

    if !ready {
        return Err(elaina_core::AppError::Other(format!(
            "v4 release gate is not ready; evidence written to {path}"
        )));
    }

    Ok(())
}
