use crate::interface::command::AppCommand;
use crate::interface::OperationStatus;
use crate::{AppError, Result};

use super::super::helpers::*;

impl super::super::AppRuntime {
    pub(super) fn dispatch_scheduler_read(
        &self,
        scope: &str,
        _command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match scope {
            "scheduler_jobs" => {
                Some(serde_json::to_value(self.scheduler.list()).map_err(AppError::from))
            }
            "scheduler_state" => Some(Ok(serde_json::json!({
                "version": "scheduler-state-v1",
                "state_path": self.scheduler_state_path.clone(),
                "jobs": self.scheduler.list(),
            }))),
            _ => None,
        }
    }

    pub(super) async fn dispatch_scheduler_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match action {
            "enable_scheduler_job" => {
                let id = match payload_str(command, "id") {
                    Ok(value) => value,
                    Err(error) => return Some(Err(error)),
                };
                let Some(job) = self.scheduler.set_enabled(id, true) else {
                    return Some(Err(AppError::NotFound(format!(
                        "Scheduler job '{id}' not found"
                    ))));
                };
                if let Err(error) = self.persist_scheduler_state() {
                    return Some(Err(error));
                }
                self.emit_scheduler_event(command, &job, OperationStatus::Finished);
                Some(serde_json::to_value(job).map_err(AppError::from))
            }
            "disable_scheduler_job" => {
                let id = match payload_str(command, "id") {
                    Ok(value) => value,
                    Err(error) => return Some(Err(error)),
                };
                let Some(job) = self.scheduler.set_enabled(id, false) else {
                    return Some(Err(AppError::NotFound(format!(
                        "Scheduler job '{id}' not found"
                    ))));
                };
                if let Err(error) = self.persist_scheduler_state() {
                    return Some(Err(error));
                }
                self.emit_scheduler_event(command, &job, OperationStatus::Cancelled);
                Some(serde_json::to_value(job).map_err(AppError::from))
            }
            "run_scheduler_job" => {
                let id = match payload_str(command, "id") {
                    Ok(value) => value,
                    Err(error) => return Some(Err(error)),
                };
                let execute = command
                    .payload
                    .get("execute")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                Some(self.enqueue_scheduler_job(command, id, execute).await)
            }
            "tick_scheduler" => Some(self.tick_scheduler(command).await),
            _ => None,
        }
    }
}
