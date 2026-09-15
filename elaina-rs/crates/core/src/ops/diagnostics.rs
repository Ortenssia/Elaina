use chrono::{DateTime, Utc};
use serde::Serialize;
use std::path::{Path, PathBuf};

use crate::domain::task::{ActionPlan, TaskRecord};
use crate::infra::loader::paths::get_project_root;
use crate::infra::scheduler::SchedulerJob;
use crate::{AppError, Result};

#[derive(Debug, Clone, Serialize)]
pub struct DiagnosticsBundle {
    pub version: &'static str,
    pub generated_at: DateTime<Utc>,
    pub readiness_gate: serde_json::Value,
    pub persistence: serde_json::Value,
    pub degraded_state: DegradedStateReport,
    pub scheduler_recovery: SchedulerRecoveryReport,
    pub backup_restore: BackupRestorePlan,
    pub task_count: usize,
    pub action_plan_count: usize,
    pub recent_security_audit: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DegradedStateReport {
    pub status: &'static str,
    pub failed_tasks: usize,
    pub running_tasks: usize,
    pub failed_action_plans: usize,
    pub running_action_plans: usize,
    pub scheduler_jobs: usize,
    pub supervisor_policy: SupervisorRecoveryPolicy,
}

#[derive(Debug, Clone, Serialize)]
pub struct SupervisorRecoveryPolicy {
    pub restart_limit: u32,
    pub degraded_state_visible: bool,
    pub recovery_command: &'static str,
    pub log_tail_command: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct SchedulerRecoveryReport {
    pub state_path: String,
    pub state_readable: bool,
    pub corruption_recovery: &'static str,
    pub recovered_job_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct BackupRestorePlan {
    pub checkpoint_dir: String,
    pub database_authority: &'static str,
    pub backup_format: &'static str,
    pub smoke_manifest: Vec<&'static str>,
    pub restore_order: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiagnosticsWriteResult {
    pub success: bool,
    pub path: String,
    pub bundle: DiagnosticsBundle,
}

pub fn build_diagnostics_bundle(
    readiness_gate: serde_json::Value,
    persistence: serde_json::Value,
    scheduler_state_path: &Path,
    scheduler_jobs: Vec<SchedulerJob>,
    tasks: Vec<TaskRecord>,
    action_plans: Vec<ActionPlan>,
    recent_security_audit: Vec<serde_json::Value>,
) -> DiagnosticsBundle {
    let failed_tasks = tasks
        .iter()
        .filter(|task| status_json(&task.status) == "failed")
        .count();
    let running_tasks = tasks
        .iter()
        .filter(|task| status_json(&task.status) == "running")
        .count();
    let failed_action_plans = action_plans
        .iter()
        .filter(|plan| status_json(&plan.status) == "failed")
        .count();
    let running_action_plans = action_plans
        .iter()
        .filter(|plan| status_json(&plan.status) == "running")
        .count();
    let degraded = failed_tasks > 0 || failed_action_plans > 0;

    DiagnosticsBundle {
        version: "diagnostics-bundle-v2",
        generated_at: Utc::now(),
        readiness_gate,
        persistence,
        degraded_state: DegradedStateReport {
            status: if degraded { "degraded" } else { "ready" },
            failed_tasks,
            running_tasks,
            failed_action_plans,
            running_action_plans,
            scheduler_jobs: scheduler_jobs.len(),
            supervisor_policy: SupervisorRecoveryPolicy {
                restart_limit: 3,
                degraded_state_visible: true,
                recovery_command: "speech_service_recover",
                log_tail_command: "speech_service_logs",
            },
        },
        scheduler_recovery: SchedulerRecoveryReport {
            state_path: scheduler_state_path.to_string_lossy().to_string(),
            state_readable: scheduler_state_path.exists(),
            corruption_recovery:
                "SchedulerStore::from_state_file preserves corrupt files and restores defaults",
            recovered_job_count: scheduler_jobs.len(),
        },
        backup_restore: BackupRestorePlan {
            checkpoint_dir: diagnostics_dir().to_string_lossy().to_string(),
            database_authority: "ELAINA_DATABASE_URL",
            backup_format: "pg_dump custom format",
            smoke_manifest: vec![
                "readiness_gate",
                "scheduler_state",
                "tasks",
                "action_plans",
                "security_audit_log",
                "memory_snapshot",
            ],
            restore_order: vec![
                "stop_supervised_services",
                "backup_postgresql_with_pg_dump",
                "restore_postgresql_with_pg_restore",
                "restore_scheduler_state",
                "run_readiness_gate",
            ],
        },
        task_count: tasks.len(),
        action_plan_count: action_plans.len(),
        recent_security_audit,
    }
}

pub fn write_diagnostics_bundle(bundle: DiagnosticsBundle) -> Result<DiagnosticsWriteResult> {
    let dir = diagnostics_dir();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!(
        "diagnostics_{}.json",
        bundle.generated_at.format("%Y%m%d_%H%M%S")
    ));
    let bytes = serde_json::to_vec_pretty(&bundle).map_err(AppError::from)?;
    std::fs::write(&path, bytes)?;
    Ok(DiagnosticsWriteResult {
        success: true,
        path: path.to_string_lossy().to_string(),
        bundle,
    })
}

fn status_json<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(ToString::to_string))
        .unwrap_or_else(|| "unknown".to_string())
}

fn diagnostics_dir() -> PathBuf {
    get_project_root()
        .join("Data")
        .join("Runtime")
        .join("diagnostics")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_bundle_reports_degraded_state_and_restore_plan() {
        let bundle = build_diagnostics_bundle(
            serde_json::json!({ "ready": true }),
            serde_json::json!({
                "database": "elaina",
                "user": "elaina_app",
                "server_version": "18.4",
                "migration_count": 1
            }),
            Path::new("Data/Runtime/scheduler_state.json"),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            vec![serde_json::json!({ "allowed": 0 })],
        );

        assert_eq!(bundle.version, "diagnostics-bundle-v2");
        assert_eq!(bundle.persistence["migration_count"], 1);
        assert_eq!(bundle.degraded_state.supervisor_policy.restart_limit, 3);
        assert!(bundle
            .backup_restore
            .smoke_manifest
            .contains(&"readiness_gate"));
        assert!(bundle
            .backup_restore
            .restore_order
            .contains(&"run_readiness_gate"));
    }
}
