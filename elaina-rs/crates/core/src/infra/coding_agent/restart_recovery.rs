//! Restart recovery for orphaned coding-agent sessions (Closure Loop 1).
//!
//! After Elaina restarts, this module scans `.elaina/coding_sessions/*/session.json`
//! for sessions that were `running` at shutdown and determines their current state:
//!
//! - PID alive?  → session is still running (observable, reattachable if control
//!                  channel supports it)
//! - PID dead?   → session finished while Elaina was down; infer terminal cause
//!                  from logs and set `finished`, `failed`, or `cancelled`
//! - No PID?     → session was starting but never spawned; mark `failed` with
//!                  `lost_process` cause
//!
//! The recovery scan is called once at bootstrap and emits an ObjectEvent for
//! each session that transitioned.

use std::fs;
use std::path::Path;

use chrono::Utc;
use serde_json::Value;

use crate::interface::coding_adapter::CodingSessionSnapshot;

/// Result of attempting to recover a single session.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SessionRecoveryResult {
    pub session_id: String,
    pub adapter: String,
    /// Status before recovery attempt.
    pub previous_status: String,
    /// Status after recovery attempt.
    pub recovered_status: String,
    /// True if the session PID was found alive.
    pub pid_alive: bool,
    /// True if the session has a reattachable control channel.
    pub reattachable: bool,
    /// Terminal cause applied (if any).
    pub terminal_cause: Option<Value>,
    /// Human-readable recovery action.
    pub recovery_action: String,
    /// Whether any state was changed.
    pub state_changed: bool,
}

/// Scan all sessions and recover orphaned running sessions.
///
/// Returns a list of recovery results for sessions that were examined.
/// Sessions that were already in a terminal state are skipped.
pub fn recover_orphaned_sessions(sessions_root: &Path) -> Vec<SessionRecoveryResult> {
    let mut results = Vec::new();

    if !sessions_root.exists() {
        return results;
    }

    let entries = match fs::read_dir(sessions_root) {
        Ok(e) => e,
        Err(_) => return results,
    };

    for entry in entries.flatten() {
        let session_dir = entry.path();
        if !session_dir.is_dir() {
            continue;
        }

        let session_file = session_dir.join("session.json");
        if !session_file.exists() {
            continue;
        }

        let result = match recover_session(&session_file) {
            Ok(r) => r,
            Err(e) => {
                let name = session_dir
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "unknown".into());
                SessionRecoveryResult {
                    session_id: name.clone(),
                    adapter: "unknown".into(),
                    previous_status: "unknown".into(),
                    recovered_status: "failed".into(),
                    pid_alive: false,
                    reattachable: false,
                    terminal_cause: Some(serde_json::json!({
                        "kind": "recovery_read_error",
                        "recoverable": false,
                        "reason": e.to_string(),
                    })),
                    recovery_action: format!("Failed to read {name}/session.json: {e}"),
                    state_changed: true,
                }
            }
        };

        if result.state_changed {
            results.push(result);
        }
    }

    results
}

/// Attempt to recover a single session from its session.json.
fn recover_session(
    session_file: &Path,
) -> Result<SessionRecoveryResult, Box<dyn std::error::Error>> {
    let raw = fs::read_to_string(session_file)?;
    let mut session: Value = serde_json::from_str(&raw)?;
    let snapshot: CodingSessionSnapshot = serde_json::from_str(&raw)?;

    let session_id = snapshot.session_id.clone();
    let adapter = snapshot.adapter.clone();
    let previous_status = snapshot.status.clone();

    // Only recover sessions that were running when Elaina shut down.
    if previous_status != "running" && previous_status != "starting" && previous_status != "planned"
    {
        let prev = previous_status.clone();
        return Ok(SessionRecoveryResult {
            session_id,
            adapter,
            previous_status: prev.clone(),
            recovered_status: prev,
            pid_alive: false,
            reattachable: false,
            terminal_cause: None,
            recovery_action: format!("Session was already {previous_status}; no recovery needed"),
            state_changed: false,
        });
    }

    // No PID → never spawned or PID was lost.
    let pid = snapshot.pid;
    let pid_alive = pid
        .map(|p| super::process::check_pid_alive(p).unwrap_or(false))
        .unwrap_or(false);

    let reattachable = snapshot
        .last_control_result
        .as_ref()
        .and_then(|c| c.get("reattachable"))
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let (recovered_status, terminal_cause, recovery_action) = if pid_alive {
        // Process is still running — session is observable.
        if reattachable {
            (
                "running".to_string(),
                None,
                "PID alive and control channel is reattachable — session continues normally"
                    .to_string(),
            )
        } else {
            (
                "running".to_string(),
                None,
                "PID alive but control channel is not reattachable — session is observable-only"
                    .to_string(),
            )
        }
    } else if pid.is_some() {
        // PID was recorded but process is dead.
        let log_path = session_file
            .parent()
            .unwrap_or(Path::new("."))
            .join("logs")
            .join("session.log");
        let last_stderr = super::process::tail_bytes(&log_path, 2048);
        (
            "failed".to_string(),
            Some(serde_json::json!({
                "kind": "lost_process",
                "pid": pid,
                "recoverable": true,
                "recovery_hint": "The coding-agent process exited while Elaina was not running. Inspect the log tail before deciding to retry, continue, or discard.",
                "last_stderr_tail": last_stderr,
                "restart_observed": true,
            })),
            format!("PID {pid:?} is dead — session marked failed with lost_process cause"),
        )
    } else {
        // Never had a PID — session was planned or starting but never spawned.
        (
            "failed".to_string(),
            Some(serde_json::json!({
                "kind": "lost_process",
                "pid": null,
                "recoverable": false,
                "recovery_hint": "The session was created but the coding tool was never spawned. Discard and create a new session.",
                "restart_observed": true,
            })),
            "No PID recorded — session never reached running state".to_string(),
        )
    };

    // Write back the updated session state.
    let now = Utc::now().to_rfc3339();
    if let Some(obj) = session.as_object_mut() {
        obj.insert("status".into(), Value::String(recovered_status.clone()));
        obj.insert("last_heartbeat".into(), Value::String(now.clone()));
        obj.insert("updated_at".into(), Value::String(now.clone()));
        if let Some(ref tc) = terminal_cause {
            obj.insert("terminal_cause".into(), tc.clone());
        }
        // Add recovery metadata
        let prev_status = previous_status.clone();
        obj.insert(
            "recovery".into(),
            serde_json::json!({
                "recovered_at": now,
                "previous_status": prev_status,
                "pid_alive": pid_alive,
                "reattachable": reattachable,
                "action": recovery_action,
            }),
        );
    }
    fs::write(session_file, serde_json::to_string_pretty(&session)?)?;

    Ok(SessionRecoveryResult {
        session_id,
        adapter,
        previous_status,
        recovered_status,
        pid_alive,
        reattachable,
        terminal_cause,
        recovery_action,
        state_changed: true,
    })
}

/// Build a recovery summary suitable for settings_read.
pub fn recovery_status_summary(sessions_root: &Path) -> Value {
    let results = recover_orphaned_sessions(sessions_root);
    let recovered: Vec<Value> = results
        .iter()
        .map(|r| {
            serde_json::json!({
                "session_id": r.session_id,
                "adapter": r.adapter,
                "previous_status": r.previous_status,
                "recovered_status": r.recovered_status,
                "pid_alive": r.pid_alive,
                "reattachable": r.reattachable,
                "recovery_action": r.recovery_action,
            })
        })
        .collect();

    serde_json::json!({
        "version": "coding-agent-recovery-v1",
        "checked_at": Utc::now().to_rfc3339(),
        "total_checked": results.len(),
        "sessions_recovered": recovered,
        "actions_needed": results.iter().any(|r| r.recovered_status == "failed"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_skips_terminal_sessions() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_recovery_term_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // Create a finished session — should be skipped.
        let finished_dir = tmp.join("cs_finished");
        fs::create_dir_all(finished_dir.join("logs")).unwrap();
        fs::write(
            finished_dir.join("session.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "schema_version": 1,
                "session_id": "cs_finished",
                "adapter": "codex",
                "status": "finished",
                "workspace_root": "F:/Elaina",
                "updated_at": "2026-06-02T10:00:00Z"
            }))
            .unwrap(),
        )
        .unwrap();

        let results = recover_orphaned_sessions(&tmp);
        assert!(results.is_empty(), "Terminal sessions should be skipped");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn recovery_detects_dead_pid() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_recovery_dead_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // Create a session that was running with a PID that doesn't exist.
        let running_dir = tmp.join("cs_dead_pid");
        fs::create_dir_all(running_dir.join("logs")).unwrap();
        fs::write(
            running_dir.join("session.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "schema_version": 1,
                "session_id": "cs_dead_pid",
                "adapter": "codex",
                "status": "running",
                "workspace_root": "F:/Elaina",
                "pid": 99999,
                "last_control_result": {
                    "kind": "delivered",
                    "delivery": "local_cli_followup",
                    "reattachable": false
                },
                "updated_at": "2026-06-02T10:00:00Z"
            }))
            .unwrap(),
        )
        .unwrap();

        let results = recover_orphaned_sessions(&tmp);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].session_id, "cs_dead_pid");
        assert_eq!(results[0].previous_status, "running");
        assert_eq!(results[0].recovered_status, "failed");
        assert!(!results[0].pid_alive);
        assert!(!results[0].reattachable);
        assert!(results[0].terminal_cause.is_some());
        assert_eq!(
            results[0].terminal_cause.as_ref().unwrap()["kind"],
            "lost_process"
        );

        // Verify session.json was updated.
        let updated: Value =
            serde_json::from_str(&fs::read_to_string(running_dir.join("session.json")).unwrap())
                .unwrap();
        assert_eq!(updated["status"], "failed");
        assert_eq!(updated["terminal_cause"]["kind"], "lost_process");
        assert!(updated.get("recovery").is_some());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn recovery_detects_no_pid_session() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_recovery_nopid_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let planned_dir = tmp.join("cs_no_pid");
        fs::create_dir_all(planned_dir.join("logs")).unwrap();
        fs::write(
            planned_dir.join("session.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "schema_version": 1,
                "session_id": "cs_no_pid",
                "adapter": "claude_code",
                "status": "planned",
                "workspace_root": "F:/Elaina",
                "updated_at": "2026-06-02T10:00:00Z"
            }))
            .unwrap(),
        )
        .unwrap();

        let results = recover_orphaned_sessions(&tmp);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].recovered_status, "failed");
        assert!(!results[0].recoverable());

        let _ = fs::remove_dir_all(&tmp);
    }

    impl SessionRecoveryResult {
        fn recoverable(&self) -> bool {
            self.terminal_cause
                .as_ref()
                .and_then(|tc| tc.get("recoverable"))
                .and_then(Value::as_bool)
                .unwrap_or(false)
        }
    }
}
