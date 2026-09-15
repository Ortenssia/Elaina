use chrono::{Duration, Utc};
use serde::Serialize;
use std::path::Path;
use std::sync::Arc;

use crate::domain::life::intent::{evaluate_life_intents, LifeIntentKind};
use crate::domain::life::narrative::LumosTaskKind;
use crate::domain::life::time_awareness::TimeContext;
use crate::domain::life::LifeState;
use crate::infra::database::postgres::PostgresDatabase;
use crate::infra::database::postgres_activity::PostgresActivityRepository;
use crate::infra::database::postgres_memory::PostgresMemoryRepository;
use crate::infra::loader::config::RuntimeConfig;
use crate::infra::vfs::VfsMount;
use crate::interface::bus::EventBus;
use crate::interface::command::{AppCommand, CommandKind};
use crate::interface::CommandHandler;
use crate::runtime::AppRuntime;
use crate::{AppError, Result};

pub const LUMOS_ACCEPTANCE_EVIDENCE_ID: &str = "lumos-v5.8-protocol-acceptance";

#[derive(Debug, Clone, Serialize)]
pub struct LumosAcceptanceEvidence {
    pub evidence_id: &'static str,
    pub generated_at: chrono::DateTime<Utc>,
    pub ready: bool,
    pub isolated_root: String,
    pub checks: Vec<LumosAcceptanceCheck>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LumosAcceptanceCheck {
    pub id: &'static str,
    pub ok: bool,
    pub details: serde_json::Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct LumosAcceptanceWriteResult {
    pub success: bool,
    pub path: String,
    pub evidence: LumosAcceptanceEvidence,
}

pub async fn build_lumos_acceptance_evidence(root: &Path) -> Result<LumosAcceptanceEvidence> {
    let database = Arc::new(PostgresDatabase::isolated_from_env()?);
    let repo = Arc::new(PostgresMemoryRepository::new(database));
    let runtime = new_runtime(root, repo.clone());
    let now = Utc::now();
    {
        let mut engine = runtime
            .lumos
            .write()
            .map_err(|_| AppError::Other("Lumos state lock poisoned".into()))?;
        engine.config.diary_generation_hour = 24;
        let mut state = LifeState::default();
        state.last_tick_at = now - Duration::minutes(130);
        state.last_interaction_at = Some(now - Duration::days(2));
        state.time_context = TimeContext::from_utc_local(now, Some(2 * 24 * 60));
        state.energy.level = 0.75;
        state.environment.permission_granted = false;
        state.environment.screen_context = Some("Editor".into());
        state.narrative.add_growth_marker(
            "Acceptance marker survives protocol restart",
            now - Duration::minutes(1),
        );
        state.lumos_task_queue.ensure_task_at(
            LumosTaskKind::DiaryGeneration,
            1,
            &now.format("%Y-%m-%d").to_string(),
            now - Duration::minutes(2),
        );
        if let Some(task_id) = state.lumos_task_queue.claim_pending_at(
            &LumosTaskKind::DiaryGeneration,
            &now.format("%Y-%m-%d").to_string(),
            now - Duration::minutes(2),
        ) {
            state.lumos_task_queue.mark_failed_at(
                &task_id,
                "acceptance provider unavailable".into(),
                now - Duration::minutes(1),
            );
        }
        let intent = evaluate_life_intents(&state, now)
            .into_iter()
            .find(|intent| intent.kind == LifeIntentKind::CheckOnUser)
            .ok_or_else(|| AppError::Other("failed to seed check-on intent".into()))?;
        state.intents.active = vec![intent];
        engine.state = state;
        engine.persist_state().map_err(AppError::Other)?;
    }

    let permission_enabled = write(
        &runtime,
        serde_json::json!({
            "action": "set_environment_permission",
            "granted": true
        }),
    )
    .await?;
    let editor_policy_visible = permission_enabled["permission_granted"] == true
        && permission_enabled["policy"]["classification"] == "Editor"
        && permission_enabled["policy"]["suppress_low_priority_interruptions"] == cfg!(windows);
    let permission_disabled = write(
        &runtime,
        serde_json::json!({
            "action": "set_environment_permission",
            "granted": false
        }),
    )
    .await?;
    let permission_reenabled = write(
        &runtime,
        serde_json::json!({
            "action": "set_environment_permission",
            "granted": true
        }),
    )
    .await?;
    let permission_roundtrip = permission_disabled["permission_granted"] == false
        && permission_reenabled["permission_granted"] == true;

    let first_tick = write(
        &runtime,
        serde_json::json!({
            "action": "force_life_tick"
        }),
    )
    .await?;
    let second_tick = write(
        &runtime,
        serde_json::json!({
            "action": "force_life_tick"
        }),
    )
    .await?;
    let tasks = read(&runtime, "tasks").await?;
    let life_tasks = tasks
        .as_array()
        .into_iter()
        .flatten()
        .filter(|task| task["source"] == "runtime.life_intent")
        .collect::<Vec<_>>();
    let force_tick_truthful = first_tick["tick_changed"] == true
        && second_tick["tick_changed"] == false
        && life_tasks.len() == 1;
    let task_id = life_tasks
        .first()
        .and_then(|task| task["id"].as_str())
        .ok_or_else(|| AppError::Other("LifeIntent task was not queued".into()))?
        .to_string();
    write(
        &runtime,
        serde_json::json!({
            "action": "update_task",
            "id": task_id,
            "status": "completed"
        }),
    )
    .await?;
    let intents = read(&runtime, "life_intents").await?;
    let intent_terminal = intents["history"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|entry| entry["intent"]["status"] == "executed");
    let diary_queue = read(&runtime, "lumos_task_queue").await?;
    let diary_retry_visible = diary_queue["failed"].as_u64() == Some(1)
        && diary_queue["items"][0]["retry_count"].as_u64() == Some(1)
        && diary_queue["items"][0]["last_error"] == "acceptance provider unavailable";

    drop(runtime);
    let restored = new_runtime(root, repo.clone());
    let restored_environment = read(&restored, "environment_awareness").await?;
    let restored_narrative = read(&restored, "life_narrative").await?;
    let restored_intents = read(&restored, "life_intents").await?;
    let restart_persistence = restored_environment["permission_granted"] == true
        && restored_narrative["growth_markers"]
            .as_array()
            .map(|items| items.len())
            == Some(1)
        && restored_intents["history"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|entry| entry["intent"]["status"] == "executed");

    let reset_denied = write(
        &restored,
        serde_json::json!({
            "action": "reset_life_state"
        }),
    )
    .await
    .is_err();
    let tick_before_reset = restored
        .lumos
        .read()
        .map(|engine| engine.state.tick_count)
        .unwrap_or(0);
    let reset_accepted = write(
        &restored,
        serde_json::json!({
            "action": "reset_life_state",
            "confirmation": "RESET_LIFE_STATE"
        }),
    )
    .await?["success"]
        == true;
    drop(restored);
    let reset_restored = new_runtime(root, repo);
    let reset_persisted = reset_restored
        .lumos
        .read()
        .map(|engine| {
            engine.state.tick_count == 0
                && engine.state.narrative.growth_markers.is_empty()
                && engine.state.intents.history.is_empty()
        })
        .unwrap_or(false);

    let checks = vec![
        check(
            "environment_permission_policy",
            editor_policy_visible && permission_roundtrip,
            serde_json::json!({
                "editor_policy_visible": editor_policy_visible,
                "permission_roundtrip": permission_roundtrip,
            }),
        ),
        check(
            "force_tick_truthful_and_idempotent",
            force_tick_truthful,
            serde_json::json!({
                "first_tick_changed": first_tick["tick_changed"],
                "second_tick_changed": second_tick["tick_changed"],
                "life_intent_tasks": life_tasks.len(),
            }),
        ),
        check(
            "diary_failure_retry_visible",
            diary_retry_visible,
            diary_queue,
        ),
        check("life_intent_terminal_history", intent_terminal, intents),
        check(
            "restart_persistence",
            restart_persistence,
            serde_json::json!({
                "environment_permission": restored_environment["permission_granted"],
                "growth_markers": restored_narrative["growth_markers"],
            }),
        ),
        check(
            "reset_requires_confirmation",
            reset_denied && tick_before_reset > 0,
            serde_json::json!({
                "denied_without_token": reset_denied,
                "state_preserved_before_confirm": tick_before_reset > 0,
            }),
        ),
        check(
            "reset_persists_after_restart",
            reset_accepted && reset_persisted,
            serde_json::json!({
                "accepted_with_token": reset_accepted,
                "persisted_after_restart": reset_persisted,
            }),
        ),
    ];
    let ready = checks.iter().all(|check| check.ok);
    Ok(LumosAcceptanceEvidence {
        evidence_id: LUMOS_ACCEPTANCE_EVIDENCE_ID,
        generated_at: Utc::now(),
        ready,
        isolated_root: root.to_string_lossy().to_string(),
        checks,
    })
}

pub async fn write_lumos_acceptance_evidence() -> Result<LumosAcceptanceWriteResult> {
    let project_root = crate::infra::loader::paths::get_project_root();
    let root = project_root.join("target").join(format!(
        "lumos_acceptance_{}_{}",
        std::process::id(),
        Utc::now().timestamp_millis()
    ));
    let evidence = build_lumos_acceptance_evidence(&root).await?;
    let evidence_dir = project_root
        .join("Data")
        .join("Runtime")
        .join("release_evidence");
    std::fs::create_dir_all(&evidence_dir)?;
    let path = evidence_dir.join(format!(
        "lumos_v5_acceptance_{}.json",
        evidence.generated_at.format("%Y%m%d_%H%M%S")
    ));
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(&evidence).map_err(AppError::from)?,
    )?;
    Ok(LumosAcceptanceWriteResult {
        success: evidence.ready,
        path: path.to_string_lossy().to_string(),
        evidence,
    })
}

fn new_runtime(root: &Path, repo: Arc<PostgresMemoryRepository>) -> Arc<AppRuntime> {
    let (event_bus, _rx) = EventBus::new(128);
    let activity_store = Arc::new(PostgresActivityRepository::new(repo.database().clone()));
    Arc::new(AppRuntime::new_with_root(
        RuntimeConfig::default(),
        repo,
        event_bus,
        Arc::new(VfsMount::new()),
        root,
        activity_store,
    ))
}

async fn read(runtime: &Arc<AppRuntime>, scope: &str) -> Result<serde_json::Value> {
    let result = runtime
        .handle_command(
            AppCommand::new(
                format!("cmd_acceptance_read_{scope}"),
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsRead,
            )
            .with_payload(serde_json::json!({ "scope": scope, "limit": 50 })),
        )
        .await?;
    Ok(result.payload)
}

async fn write(runtime: &Arc<AppRuntime>, payload: serde_json::Value) -> Result<serde_json::Value> {
    let result = runtime
        .handle_command(
            AppCommand::new(
                crate::interface::new_protocol_id("cmd_acceptance_write"),
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(payload),
        )
        .await?;
    Ok(result.payload)
}

fn check(id: &'static str, ok: bool, details: serde_json::Value) -> LumosAcceptanceCheck {
    LumosAcceptanceCheck { id, ok, details }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn lumos_acceptance_protocol_flow_is_ready() {
        let root = std::env::temp_dir().join(format!(
            "elaina_lumos_acceptance_{}",
            crate::interface::new_protocol_id("root")
        ));
        let evidence = build_lumos_acceptance_evidence(&root).await.unwrap();
        assert!(evidence.ready);
        assert!(evidence.checks.iter().all(|check| check.ok));
    }
}
