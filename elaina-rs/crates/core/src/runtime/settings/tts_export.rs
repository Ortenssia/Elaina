use super::super::helpers::payload_str;
use crate::interface::{new_protocol_id, AppCommand, EventKind, ObjectEvent, OperationStatus};
use crate::{AppError, Result};
use std::sync::Arc;

impl super::super::AppRuntime {
    pub(super) fn dispatch_tts_export(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Result<serde_json::Value> {
        // This is a local maintenance operation, not a model-selected tool.
        if command.source != "ui.frontend" {
            return Err(AppError::PermissionDenied(
                "请从本机模型设置发起权重转换".into(),
            ));
        }
        if action == "cancel_tts_export" {
            self.tts_exports.cancel(payload_str(command, "job_id")?)?;
            return Ok(serde_json::json!({"success":true}));
        }
        let bus = self.event_bus.clone();
        let causation = command.id.clone();
        let state = self.tts_exports.start(payload_str(command, "model")?, Arc::new(move |job| {
            let status = match job.status.as_str() {
                "finished" => OperationStatus::Finished,
                "failed" => OperationStatus::Failed,
                "cancelled" => OperationStatus::Cancelled,
                _ if job.phase == "queued" => OperationStatus::Started,
                _ => OperationStatus::Delta,
            };
            bus.emit_object(ObjectEvent::new(new_protocol_id("evt"), "runtime.elaina", EventKind::StateChanged)
                .with_target("ui.frontend").with_correlation(&job.id).with_causation(&causation).with_status(status)
                .with_payload(serde_json::json!({"schema_id":"elaina.tts.export", "schema_version":"1.0", "job":job})));
        }))?;
        // This short command creates a job; the job owns its own lifecycle events.
        serde_json::to_value(state).map_err(AppError::from)
    }
}
