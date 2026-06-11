use crate::interface::command::AppCommand;
use crate::service::memory::profile_builder::build_memory_profile;
use crate::{AppError, Result};

impl super::super::AppRuntime {
    pub(super) fn dispatch_memory_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match scope {
            "memory_info" => {
                let counts = self.repo.get_memory_counts().ok()?;
                Some(Ok(serde_json::json!({ "success": true, "counts": counts })))
            }
            "memory_profile" => Some(
                serde_json::to_value(build_memory_profile(self.repo.as_ref()).ok()?)
                    .map_err(AppError::from),
            ),
            "dialogue_history" => {
                let limit = command
                    .payload
                    .get("limit")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(100) as usize;
                let snapshot = self.repo.get_memory_snapshot(limit).ok()?;
                Some(Ok(snapshot
                    .get("dialogue_history")
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!([]))))
            }
            "security_audit_log" => {
                let limit = command
                    .payload
                    .get("limit")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(80) as usize;
                Some(
                    serde_json::to_value(self.repo.get_security_audit_log(limit).ok()?)
                        .map_err(AppError::from),
                )
            }
            "security_grants" => Some(
                serde_json::to_value(self.repo.get_security_grants().ok()?).map_err(AppError::from),
            ),
            _ => None,
        }
    }

    pub(super) async fn dispatch_memory_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match action {
            "record_memory_audit" => {
                let summary = super::super::helpers::payload_str(command, "summary").ok()?;
                let event_type = command
                    .payload
                    .get("event_type")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("memory_audit");
                self.repo.add_episodic_milestone(event_type, summary).ok()?;
                self.emit_memory_audit_event(command, event_type, summary);
                Some(Ok(
                    serde_json::json!({ "success": true, "event_type": event_type, "summary": summary }),
                ))
            }
            _ => None,
        }
    }
}
