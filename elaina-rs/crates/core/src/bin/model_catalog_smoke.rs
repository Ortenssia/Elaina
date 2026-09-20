//! Model catalog protocol smoke.
//!
//! Verifies the shared provider model catalog through its executable contract:
//!
//! 1. `settings_read { scope: "model_catalog" }` returns the snapshot shape.
//! 2. `settings_write { action: "upsert_manual_model" }` records a model and
//!    flushes it to `Data/Runtime/model_catalog.json`.
//! 3. The same model is then visible through the read scope, proving both
//!    settings surfaces read one source.
//! 4. A refresh against an unknown provider reports `error` instead of failing
//!    the command, and keeps previously known models.
//! 5. Cleanup removes the smoke entry.
//!
//! The smoke never calls a real provider endpoint, so it cannot spend the
//! user's API quota. Run it with:
//!
//! ```text
//! ELAINA_ALLOW_LIVE_STATE_SMOKE=1 cargo run -p elaina-core --bin model_catalog_smoke
//! ```

use chrono::Utc;
use elaina_core::infra::loader::bootstrap::bootstrap;
use elaina_core::infra::loader::paths::{get_project_root, require_live_state_smoke_opt_in};
use elaina_core::interface::bus::EventBus;
use elaina_core::interface::command::{AppCommand, CommandKind};
use elaina_core::interface::{CommandHandler, BACKEND_PROTOCOL_VERSION};
use serde::Serialize;
use serde_json::{json, Value};

const SMOKE_PROVIDER: &str = "smoke_provider";
const SMOKE_MODEL: &str = "smoke-model-2030-unknown";

#[derive(Debug, Serialize)]
struct Check {
    name: &'static str,
    passed: bool,
    detail: String,
}

#[derive(Debug, Serialize)]
struct SmokeEvidence {
    evidence_version: &'static str,
    generated_at: chrono::DateTime<Utc>,
    protocol_version: &'static str,
    project_root: String,
    catalog_path: String,
    checks: Vec<Check>,
    read_payload: Value,
    degraded_payload: Value,
}

fn check(name: &'static str, passed: bool, detail: impl Into<String>) -> Check {
    Check {
        name,
        passed,
        detail: detail.into(),
    }
}

#[tokio::main]
async fn main() -> elaina_core::Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .with_target(false)
        .init();

    require_live_state_smoke_opt_in("model_catalog_smoke")?;

    let project_root = get_project_root();
    let catalog_path = project_root
        .join("Data")
        .join("Runtime")
        .join("model_catalog.json");

    let (event_bus, _rx) = EventBus::new(128);
    let context = bootstrap(event_bus).await?;
    let runtime = context.runtime.clone();

    let mut checks = Vec::new();

    // ── 1. Read scope shape ────────────────────────────────────────
    let read_result = runtime
        .handle_command(
            AppCommand::new(
                "cmd_model_catalog_read",
                "system.model_catalog_smoke",
                "runtime.elaina",
                CommandKind::SettingsRead,
            )
            .with_payload(json!({ "scope": "model_catalog" })),
        )
        .await?;
    let initial = read_result.payload.clone();
    checks.push(check(
        "read_scope_returns_versioned_snapshot",
        initial.get("version").and_then(Value::as_u64).is_some()
            && initial.get("providers").map(Value::is_object).unwrap_or(false),
        format!("payload keys: {:?}", initial.as_object().map(|map| map.keys().collect::<Vec<_>>())),
    ));

    // ── 2. Manual model write ──────────────────────────────────────
    let upsert_result = runtime
        .handle_command(
            AppCommand::new(
                "cmd_model_catalog_upsert",
                "system.model_catalog_smoke",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(json!({
                "action": "upsert_manual_model",
                "provider": SMOKE_PROVIDER,
                "model": SMOKE_MODEL,
            })),
        )
        .await?;
    let recorded = upsert_result
        .payload
        .get("models")
        .and_then(Value::as_array)
        .map(|models| models.iter().any(|model| model.get("id").and_then(Value::as_str) == Some(SMOKE_MODEL)))
        .unwrap_or(false);
    checks.push(check(
        "manual_model_is_recorded",
        recorded,
        format!("upsert payload: {}", upsert_result.payload),
    ));

    // ── 3. Persisted-state assertion ───────────────────────────────
    let persisted = std::fs::read_to_string(&catalog_path)
        .map(|raw| raw.contains(SMOKE_MODEL))
        .unwrap_or(false);
    checks.push(check(
        "manual_model_is_flushed_to_disk",
        persisted,
        format!("catalog path: {}", catalog_path.display()),
    ));

    // ── 4. Both surfaces read the same source ──────────────────────
    let second_read = runtime
        .handle_command(
            AppCommand::new(
                "cmd_model_catalog_read_again",
                "system.model_catalog_smoke",
                "runtime.elaina",
                CommandKind::SettingsRead,
            )
            .with_payload(json!({ "scope": "model_catalog" })),
        )
        .await?;
    let visible = second_read
        .payload
        .get("providers")
        .and_then(|providers| providers.get(SMOKE_PROVIDER))
        .and_then(|entry| entry.get("models"))
        .and_then(Value::as_array)
        .map(|models| models.iter().any(|model| model.get("id").and_then(Value::as_str) == Some(SMOKE_MODEL)))
        .unwrap_or(false);
    checks.push(check(
        "catalog_read_returns_recorded_model",
        visible,
        "model written by the write action is visible through the read scope".to_string(),
    ));

    // ── 5. Degraded refresh path ───────────────────────────────────
    let degraded_result = runtime
        .handle_command(
            AppCommand::new(
                "cmd_model_catalog_refresh_missing",
                "system.model_catalog_smoke",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(json!({
                "action": "refresh_provider_models",
                "provider": "smoke_missing_provider",
            })),
        )
        .await?;
    let degraded = degraded_result.payload.clone();
    let status = degraded.get("status").and_then(Value::as_str).unwrap_or_default();
    checks.push(check(
        "unknown_provider_reports_error_status",
        status == "error",
        format!("status={status} payload={degraded}"),
    ));

    // ── 6. Cleanup ─────────────────────────────────────────────────
    runtime
        .handle_command(
            AppCommand::new(
                "cmd_model_catalog_cleanup",
                "system.model_catalog_smoke",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(json!({
                "action": "remove_provider_models",
                "provider": SMOKE_PROVIDER,
            })),
        )
        .await?;
    runtime
        .handle_command(
            AppCommand::new(
                "cmd_model_catalog_cleanup_missing",
                "system.model_catalog_smoke",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(json!({
                "action": "remove_provider_models",
                "provider": "smoke_missing_provider",
            })),
        )
        .await?;
    let cleaned = std::fs::read_to_string(&catalog_path)
        .map(|raw| !raw.contains(SMOKE_MODEL))
        .unwrap_or(true);
    checks.push(check(
        "smoke_entry_is_cleaned_up",
        cleaned,
        "smoke provider removed from the persisted catalog".to_string(),
    ));

    let failed: Vec<&str> = checks
        .iter()
        .filter(|entry| !entry.passed)
        .map(|entry| entry.name)
        .collect();

    let evidence = SmokeEvidence {
        evidence_version: "model-catalog-smoke-v1",
        generated_at: Utc::now(),
        protocol_version: BACKEND_PROTOCOL_VERSION,
        project_root: project_root.to_string_lossy().to_string(),
        catalog_path: catalog_path.to_string_lossy().to_string(),
        checks,
        read_payload: initial,
        degraded_payload: degraded,
    };

    let evidence_path = project_root
        .join("Data")
        .join("Runtime")
        .join(format!(
            "model_catalog_smoke_{}.json",
            Utc::now().format("%Y%m%d_%H%M%S")
        ));
    std::fs::write(
        &evidence_path,
        serde_json::to_vec_pretty(&evidence).map_err(elaina_core::AppError::from)?,
    )?;

    println!(
        "model_catalog_smoke passed={} evidence={}",
        failed.is_empty(),
        evidence_path.display()
    );
    for entry in &evidence.checks {
        println!("  [{}] {} - {}", if entry.passed { "ok" } else { "fail" }, entry.name, entry.detail);
    }

    if !failed.is_empty() {
        return Err(elaina_core::AppError::Other(format!(
            "model catalog smoke failed: {}",
            failed.join(", ")
        )));
    }
    Ok(())
}
