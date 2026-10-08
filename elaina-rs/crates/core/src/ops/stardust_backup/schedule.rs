//! Scheduling acceptance inside the reliability runner's disposable root.
use super::require;
use crate::infra::loader::config::{BackupSchedule, StardustBackupSettings};
use crate::interface::command::{AppCommand, CommandKind};
use crate::runtime::AppRuntime;
use crate::service::stardust::backup::BackupService;
use crate::{AppError, Result};
use chrono::{Duration, Utc};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::{Arc, RwLock};

pub(super) async fn run(runtime: &AppRuntime, root: &Path) -> Result<Value> {
    let status = runtime
        .dispatch(
            AppCommand::new(
                crate::interface::new_protocol_id("backup-status-smoke"),
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsRead,
            )
            .with_payload(json!({"scope":"stardust_backup_status"})),
        )
        .await?;
    require(status.ok, "backup status command failed")?;
    let store = runtime.stardust.workbench_store()?;
    let directory = root.join("ScheduledBackups");
    std::fs::create_dir_all(&directory)?;
    tokio::task::spawn_blocking(move || {
        let settings = Arc::new(RwLock::new(StardustBackupSettings {
            directory: directory.to_string_lossy().into_owned(),
            keep: 1,
            ..Default::default()
        }));
        let provider: Arc<dyn Fn() -> StardustBackupSettings + Send + Sync> = {
            let settings = settings.clone();
            Arc::new(move || settings.read().unwrap().clone())
        };
        let backups = BackupService::new(store.clone(), provider.clone());
        let now = Utc::now();
        require(
            backups.check_due_at(now)?.is_none(),
            "disabled schedule created an archive",
        )?;
        settings.write().unwrap().schedule = BackupSchedule::Daily;
        let first = backups
            .check_due_at(now)?
            .ok_or_else(|| AppError::Other("Backup fixture: first schedule did not run".into()))?;
        require(
            backups.check_due_at(now + Duration::hours(23))?.is_none(),
            "daily schedule ran too early",
        )?;
        let unknown = directory.join("personal-note.txt");
        std::fs::write(&unknown, b"preserve user files")?;
        let partial = directory.join("elaina-workbench-unfinished.partial");
        std::fs::write(&partial, b"preserve unfinished files")?;
        let second = backups
            .check_due_at(now + Duration::days(1))?
            .ok_or_else(|| {
                AppError::Other("Backup fixture: next daily schedule did not run".into())
            })?;
        require(
            !Path::new(&first.path).exists() && Path::new(&second.path).exists(),
            "retention did not keep the new archive",
        )?;
        require(
            unknown.exists() && partial.exists(),
            "retention removed an unknown file",
        )?;
        let restarted = BackupService::new(store, provider);
        require(
            restarted
                .check_due_at(now + Duration::days(1) + Duration::hours(1))?
                .is_none(),
            "restart forgot the last backup",
        )?;
        settings.write().unwrap().directory =
            directory.join("missing").to_string_lossy().into_owned();
        require(
            restarted.check_due_at(now + Duration::days(2)).is_err(),
            "missing directory did not report failure",
        )?;
        require(
            restarted.status().error.is_some() && Path::new(&second.path).exists(),
            "failed backup lost the prior archive or its error",
        )?;
        Ok(
            json!({"status_command":true,"disabled_skipped":true,"due_interval":true,
            "retention_after_success":true,"unknown_files_preserved":true,
            "restart_discovers_archive":true,"failure_keeps_previous":true}),
        )
    })
    .await
    .map_err(|error| AppError::Other(format!("Backup schedule fixture stopped: {error}")))?
}
