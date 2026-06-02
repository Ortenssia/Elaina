//! Settings read dispatch for coding-agent sessions (Phase 1: read-only).
//!
//!   settings_read { scope: "coding_agent_sessions" }
//!   settings_read { scope: "coding_agent_session", id }
//!
//! Write operations are not available yet — they will go through
//! `capability.coding_agent_*` → `AppRuntime::dispatch`, not through
//! `settings_write`.

use crate::interface::command::AppCommand;
use crate::Result;

use super::super::helpers::*;

impl super::super::AppRuntime {
    /// Dispatch coding-agent settings reads.
    ///
    /// Returns `None` if the scope does not match; the caller chains to the
    /// next dispatcher.
    pub(super) fn dispatch_coding_agent_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match scope {
            "coding_agent_sessions" => {
                let include_archived = command
                    .payload
                    .get("include_archived")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                let limit = command
                    .payload
                    .get("limit")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(50) as usize;

                let mut list =
                    crate::service::coding_agent::store::list_sessions(include_archived);
                if list.sessions.len() > limit {
                    list.sessions.truncate(limit);
                }
                Some(Ok(serde_json::to_value(&list).unwrap_or_default()))
            }
            "coding_agent_session" => {
                let id = match payload_str(command, "id") {
                    Ok(id) => id,
                    Err(e) => return Some(Err(e)),
                };
                let detail =
                    crate::service::coding_agent::store::get_session(id);
                Some(Ok(serde_json::to_value(&detail).unwrap_or_default()))
            }
            "coding_agent_recovery_status" => {
                let sessions_dir =
                    crate::service::coding_agent::store::sessions_dir();
                let summary =
                    crate::infra::coding_agent::restart_recovery::recovery_status_summary(
                        &sessions_dir,
                    );
                Some(Ok(summary))
            }
            _ => None,
        }
    }
}
