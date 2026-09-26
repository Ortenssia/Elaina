//! Executor-owned receipts. Tool content stays untrusted reference data.
use crate::{AppError, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ToolStatus {
    Succeeded,
    Failed,
    NeedsInput,
    PendingApproval,
    UnknownOutcome,
    NotExecuted,
}

impl ToolStatus {
    pub(crate) fn from_content(name: &str, text: &str) -> Self {
        if let Ok(data) = serde_json::from_str::<Value>(text) {
            // Uncertainty must never become a retryable failure, even when the
            // provider also supplies a generic false/error field.
            if data["status"] == "unknown_outcome" { return Self::UnknownOutcome; }
            // Negative outcome indicators win over contradictory success fields.
            if data["ok"] == false
                || data["success"] == false
                || data.get("error").is_some_and(|e| !e.is_null())
            {
                return Self::Failed;
            }
            match data["status"]
                .as_str()
                .or_else(|| data["action_status"].as_str())
            {
                Some("pending_approval") => return Self::PendingApproval,
                Some("needs_input") => return Self::NeedsInput,
                Some("unknown_outcome") => return Self::UnknownOutcome,
                Some("not_executed") => return Self::NotExecuted,
                Some("failed" | "action_failed" | "rejected") => return Self::Failed,
                _ => {}
            }
        }
        if crate::service::dialogue::chat_runner::tool_result_succeeded(name, text) {
            Self::Succeeded
        } else {
            Self::Failed
        }
    }
    fn from_error(error: &AppError) -> Self {
        match error {
            AppError::Parse(_) => Self::NeedsInput,
            AppError::PermissionDenied(_)
            | AppError::NotFound(_)
            | AppError::Unsupported(_)
            | AppError::Config(_) => Self::Failed,
            AppError::Conflict { code, .. } if code == "DIALOGUE_CANCELLED" => Self::NotExecuted,
            // Dispatch may already have produced an effect before an I/O failure.
            _ => Self::UnknownOutcome,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ToolReceipt {
    pub call_id: String,
    pub tool: String,
    pub sequence: usize,
    pub status: ToolStatus,
    pub content: String,
}
impl ToolReceipt {
    pub fn new(call_id: &str, tool: &str, sequence: usize, result: &Result<String>) -> Self {
        let (status, content) = match result {
            Ok(text) => (ToolStatus::from_content(tool, text), text.clone()),
            Err(error) => (ToolStatus::from_error(error), error.to_string()),
        };
        Self {
            call_id: call_id.into(),
            tool: tool.into(),
            sequence,
            status,
            content,
        }
    }
    pub fn skipped(call_id: &str, tool: &str, sequence: usize, reason: &str) -> Self {
        Self {
            call_id: call_id.into(),
            tool: tool.into(),
            sequence,
            status: ToolStatus::NotExecuted,
            content: reason.into(),
        }
    }
    pub fn to_tool_message(&self) -> Value {
        let ok = self.status == ToolStatus::Succeeded;
        json!({"role":"tool","tool_call_id":self.call_id,"content":json!({
            "schema_id":"elaina.tool-result.v1","trust":"untrusted_tool_data","tool":self.tool,
            "call_id":self.call_id,"sequence":self.sequence,"status":self.status,"ok":ok,
            "error":if ok || self.status == ToolStatus::PendingApproval { Value::Null } else { json!({"message":self.content}) },
            "content":self.content}).to_string()})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn structured_and_legacy_errors_cannot_be_reported_as_success() {
        for text in [r#"{"status":"succeeded","success":false}"#,r#"{"error":"operation failed"}"#,"Error adjusting volume: device unavailable"] {
            assert_eq!(ToolStatus::from_content("set_system_volume",text),ToolStatus::Failed);
        }
        assert_eq!(ToolStatus::from_content("set_system_volume",r#"{"status":"unknown_outcome","ok":false}"#),ToolStatus::UnknownOutcome);
        assert_eq!(ToolStatus::from_content("coding_agent_prepare_session",r#"{"status":"pending_approval"}"#),ToolStatus::PendingApproval);
    }
}
