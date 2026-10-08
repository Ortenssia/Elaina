//! One operation gate shared by manual and scheduled backups. The gate lives
//! inside the blocking worker, so cancelling its async caller cannot release it.
use super::{create_backup_at, retention, BackupReport, PostgresWorkbenchRepository};
use crate::infra::loader::config::{BackupSchedule, StardustBackupSettings};
use crate::{AppError, Result};
use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use tokio::sync::Notify;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupStatus {
    pub running: bool,
    pub last_success: Option<BackupReport>,
    pub last_attempt: Option<String>,
    pub error: Option<String>,
    pub retention_warning: Option<String>,
    pub next_due: Option<String>,
}

pub struct BackupService {
    store: Arc<PostgresWorkbenchRepository>,
    config: Arc<dyn Fn() -> StardustBackupSettings + Send + Sync>,
    operation: Mutex<()>,
    state: Mutex<BackupStatus>,
    /// Discovery for the configured directory is separate from the most recent
    /// actual success, which can be a manual backup to a different directory.
    scheduled: Mutex<(String, Option<BackupReport>)>,
    wake: Arc<Notify>,
    started: AtomicBool,
}

struct ActiveRun<'a>(&'a BackupService);

impl Drop for ActiveRun<'_> {
    fn drop(&mut self) {
        let mut state = self.0.state();
        state.running = false;
        if std::thread::panicking() {
            state.error = Some("备份任务意外中断，请重试".into());
        }
    }
}

impl BackupService {
    pub fn new(
        store: Arc<PostgresWorkbenchRepository>,
        config: Arc<dyn Fn() -> StardustBackupSettings + Send + Sync>,
    ) -> Arc<Self> {
        Arc::new(Self {
            store,
            config,
            operation: Mutex::new(()),
            state: Mutex::new(BackupStatus::default()),
            scheduled: Mutex::new((String::new(), None)),
            wake: Arc::new(Notify::new()),
            started: AtomicBool::new(false),
        })
    }

    fn state(&self) -> MutexGuard<'_, BackupStatus> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn try_operation(&self) -> Result<Option<MutexGuard<'_, ()>>> {
        match self.operation.try_lock() {
            Ok(guard) => Ok(Some(guard)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Poisoned(_)) => Err(AppError::Other(
                "备份任务曾意外中断，请重启应用后重试".into(),
            )),
        }
    }

    pub fn status(&self) -> BackupStatus {
        let settings = (self.config)();
        let next = self.scheduled_due(&settings, Utc::now());
        let mut status = self.state().clone();
        status.next_due = next.map(|time| time.to_rfc3339());
        status
    }

    fn scheduled_due(
        &self,
        settings: &StardustBackupSettings,
        now: DateTime<Utc>,
    ) -> Option<DateTime<Utc>> {
        let interval = period(&settings.schedule)?;
        let scheduled = self
            .scheduled
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (scheduled.0 == settings.directory && !settings.directory.is_empty())
            .then(|| next_due(scheduled.1.as_ref(), interval, now))
    }

    /// Synchronous: every caller must invoke this inside a blocking worker.
    /// Manual backups update the result but never trigger automatic deletion.
    pub fn create_now(&self, directory: &str) -> Result<BackupReport> {
        let _operation = self.try_operation()?.ok_or_else(|| AppError::Conflict {
            code: "WORKBENCH_BACKUP_BUSY".into(),
            message: "已有备份正在进行，请等待完成后重试".into(),
            details: serde_json::Value::Null,
        })?;
        let now = Utc::now();
        self.state().running = true;
        let _active = ActiveRun(self);
        self.state().last_attempt = Some(now.to_rfc3339());
        let result = create_backup_at(&self.store, directory, now);
        match &result {
            Ok(report) => self.record_success(report),
            Err(error) => self.state().error = Some(error.to_string()),
        }
        result
    }

    /// One deterministic schedule pass. Busy passes are skipped; the active
    /// manual operation retains ownership and the next hourly pass retries.
    pub fn check_due_at(&self, now: DateTime<Utc>) -> Result<Option<BackupReport>> {
        let Some(_operation) = self.try_operation()? else {
            return Ok(None);
        };
        self.state().running = true;
        let _active = ActiveRun(self);
        let result = self.check_due_inner(now);
        if let Err(error) = &result {
            let mut state = self.state();
            state.last_attempt = Some(now.to_rfc3339());
            state.error = Some(error.to_string());
        }
        result
    }

    fn check_due_inner(&self, now: DateTime<Utc>) -> Result<Option<BackupReport>> {
        let settings = (self.config)();
        settings.validate()?;
        if settings.directory.is_empty() {
            *self
                .scheduled
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = (String::new(), None);
            self.state().next_due = None;
            return Ok(None);
        }
        let migrations = self.store.backup_migration_ids()?;
        let last = retention::latest(&settings.directory, now, &migrations)?;
        let interval = period(&settings.schedule);
        let due = interval.map(|interval| next_due(last.as_ref(), interval, now));
        *self
            .scheduled
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
            (settings.directory.clone(), last.clone());
        {
            let mut state = self.state();
            if let Some(last) = last {
                let newer = state.last_success.as_ref().is_none_or(|previous| {
                    DateTime::parse_from_rfc3339(&previous.created_at).ok()
                        <= DateTime::parse_from_rfc3339(&last.created_at).ok()
                });
                if newer {
                    state.last_success = Some(last);
                }
            }
            state.next_due = due.map(|time| time.to_rfc3339());
        }
        if due.is_none_or(|due| now < due) {
            return Ok(None);
        }
        self.state().last_attempt = Some(now.to_rfc3339());
        let report = create_backup_at(&self.store, &settings.directory, now)?;
        self.record_success(&report);
        // Retention errors do not turn a successful, published backup into a
        // failure. The new archive is always protected, including clock skew.
        let warning = match retention::prune(
            &settings.directory,
            settings.keep,
            now,
            &report.path,
            &migrations,
        ) {
            Ok(warning) => warning,
            Err(error) => Some(format!("备份成功，但旧备份未清理：{error}")),
        };
        self.state().retention_warning = warning;
        Ok(Some(report))
    }

    fn record_success(&self, report: &BackupReport) {
        let settings = (self.config)();
        if std::path::Path::new(&report.path).parent()
            == Some(std::path::Path::new(&settings.directory))
        {
            *self
                .scheduled
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                (settings.directory.clone(), Some(report.clone()));
        }
        let due = self.scheduled_due(&settings, Utc::now());
        let mut state = self.state();
        state.last_success = Some(report.clone());
        state.error = None;
        state.retention_warning = None;
        state.next_due = due.map(|time| time.to_rfc3339());
    }

    /// Explicit bootstrap hook; new() does not start background work. A weak
    /// reference lets disposable services and their schemas disappear normally.
    pub fn start(self: &Arc<Self>) {
        if self.started.swap(true, Ordering::AcqRel) {
            return;
        }
        let service = Arc::downgrade(self);
        let wake = self.wake.clone();
        tokio::spawn(async move {
            loop {
                let Some(worker) = service.upgrade() else {
                    break;
                };
                match tokio::task::spawn_blocking(move || worker.check_due_at(Utc::now())).await {
                    Ok(Ok(_)) => {}
                    Ok(Err(error)) => tracing::warn!("Scheduled Workbench backup failed: {error}"),
                    Err(error) => tracing::warn!("Workbench backup worker stopped: {error}"),
                }
                tokio::select! {
                    _ = tokio::time::sleep(std::time::Duration::from_secs(3600)) => {},
                    _ = wake.notified() => {},
                }
            }
        });
    }

    pub fn wake(&self) {
        self.wake.notify_one();
    }
}

impl Drop for BackupService {
    fn drop(&mut self) {
        self.wake.notify_one();
    }
}

fn period(schedule: &BackupSchedule) -> Option<Duration> {
    match schedule {
        BackupSchedule::Off => None,
        BackupSchedule::Daily => Some(Duration::days(1)),
        BackupSchedule::Weekly => Some(Duration::weeks(1)),
    }
}

fn next_due(last: Option<&BackupReport>, interval: Duration, now: DateTime<Utc>) -> DateTime<Utc> {
    last.and_then(|report| DateTime::parse_from_rfc3339(&report.created_at).ok())
        .and_then(|time| time.with_timezone(&Utc).checked_add_signed(interval))
        .unwrap_or(now)
}
