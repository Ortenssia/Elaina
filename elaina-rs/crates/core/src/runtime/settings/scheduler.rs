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
                let id = payload_str(command, "id").ok()?;
                let job = self.scheduler.set_enabled(id, true)?;
                self.persist_scheduler_state().ok()?;
                self.emit_scheduler_event(command, &job, OperationStatus::Finished);
                Some(serde_json::to_value(job).map_err(AppError::from))
            }
            "disable_scheduler_job" => {
                let id = payload_str(command, "id").ok()?;
                let job = self.scheduler.set_enabled(id, false)?;
                self.persist_scheduler_state().ok()?;
                self.emit_scheduler_event(command, &job, OperationStatus::Cancelled);
                Some(serde_json::to_value(job).map_err(AppError::from))
            }
            "run_scheduler_job" => {
                let id = payload_str(command, "id").ok()?;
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
