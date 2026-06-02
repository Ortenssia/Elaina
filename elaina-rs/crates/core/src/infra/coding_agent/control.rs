use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;

use crate::interface::coding_adapter::{CodingAgentMessage, CodingSessionSnapshot};
use crate::Result;

use super::process;
use super::tool_discovery;

pub fn append_message_observability(
    session_dir: &Path,
    adapter: &str,
    message: &CodingAgentMessage,
) {
    let _ = fs::create_dir_all(session_dir.join("logs"));
    let now = Utc::now().to_rfc3339();

    let log_path = session_dir.join("logs").join("session.log");
    if let Ok(mut file) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
    {
        use std::io::Write;
        let _ = writeln!(file, "[{now}] [message:{adapter}] {}", message.text);
    }

    let msg_path = session_dir.join("messages.jsonl");
    if let Ok(mut mfile) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&msg_path)
    {
        use std::io::Write;
        let entry = serde_json::json!({
            "timestamp": now,
            "adapter": adapter,
            "text": message.text.clone(),
            "has_approval": message.approval.is_some(),
        });
        let _ = writeln!(mfile, "{}", entry);
    }
}

pub fn mark_control_unavailable(
    snap: &mut CodingSessionSnapshot,
    adapter: &str,
    reason: &str,
    recovery_hint: &str,
    message: &CodingAgentMessage,
) {
    let now = Utc::now().to_rfc3339();
    snap.current_step = Some(format!(
        "message recorded; {adapter} follow-up control unavailable: {}",
        message.text
    ));
    snap.last_control_result = Some(serde_json::json!({
        "kind": "unsupported_control",
        "action": "send_message",
        "supported": false,
        "delivery": "recorded_only",
        "adapter": adapter,
        "session_id": snap.session_id.clone(),
        "timestamp": now,
        "reason": reason,
        "recovery_hint": recovery_hint,
        "has_approval": message.approval.is_some(),
    }));
    snap.updated_at = Utc::now().to_rfc3339();
}

pub async fn deliver_local_cli_followup(
    snap: &mut CodingSessionSnapshot,
    adapter: &str,
    binary_path: &Path,
    adapter_args: Vec<String>,
    session_dir: &Path,
    message: &CodingAgentMessage,
) -> Result<()> {
    let cwd = control_cwd(snap);
    let log_path = session_dir.join("logs").join("session.log");
    let (program, mut args) = tool_discovery::command_invocation(binary_path);
    args.extend(adapter_args);

    match process::spawn_logged_command(&program, &args, &cwd, log_path, &[]).await {
        Ok(command) => {
            let now = Utc::now().to_rfc3339();
            let session_id = snap.session_id.clone();
            let command_line = command.command_line.clone();
            let control_pid = command.pid;
            snap.current_step = Some(format!(
                "follow-up message delivered to {adapter} via local CLI"
            ));
            snap.last_control_result = Some(serde_json::json!({
                "kind": "delivered",
                "action": "send_message",
                "supported": true,
                "delivery": "local_cli_followup",
                "adapter": adapter,
                "session_id": session_id,
                "timestamp": now,
                "control_status": "spawned",
                "control_pid": control_pid,
                "command_line": command_line,
                "cwd": cwd.to_string_lossy().to_string(),
                "reattachable": false,
                "has_approval": message.approval.is_some(),
                "recovery_hint": "Follow-up output is appended to session.log; if Elaina restarts, inspect the log before sending another follow-up.",
            }));
            snap.updated_at = Utc::now().to_rfc3339();
            write_session_snapshot(session_dir, snap)?;

            let session_path = session_dir.join("session.json");
            let adapter = adapter.to_string();
            tokio::spawn(async move {
                let result = command.wait().await;
                record_followup_completion(
                    &session_path,
                    &adapter,
                    &session_id,
                    control_pid,
                    result,
                );
            });
        }
        Err(error) => {
            let now = Utc::now().to_rfc3339();
            snap.current_step = Some(format!(
                "follow-up message delivery to {adapter} failed: {}",
                message.text
            ));
            snap.last_control_result = Some(serde_json::json!({
                "kind": "delivery_failed",
                "action": "send_message",
                "supported": true,
                "delivery": "local_cli_followup",
                "adapter": adapter,
                "session_id": snap.session_id.clone(),
                "timestamp": now,
                "control_status": "spawn_failed",
                "command_line": process::format_command_line(&program, &args),
                "cwd": cwd.to_string_lossy().to_string(),
                "error": error.to_string(),
                "has_approval": message.approval.is_some(),
                "recovery_hint": "Verify the local CLI installation and send the message again.",
            }));
            snap.updated_at = Utc::now().to_rfc3339();
            write_session_snapshot(session_dir, snap)?;
        }
    }

    Ok(())
}

pub fn write_session_snapshot(session_dir: &Path, snap: &CodingSessionSnapshot) -> Result<()> {
    fs::create_dir_all(session_dir.join("logs"))?;
    let json = serde_json::to_string_pretty(snap)?;
    fs::write(session_dir.join("session.json"), json)?;
    Ok(())
}

fn control_cwd(snap: &CodingSessionSnapshot) -> PathBuf {
    snap.worktree_path
        .as_deref()
        .filter(|path| !path.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(&snap.workspace_root))
}

fn record_followup_completion(
    session_path: &Path,
    adapter: &str,
    session_id: &str,
    control_pid: Option<u32>,
    result: Result<(Option<i32>, Option<String>)>,
) {
    let raw = match fs::read_to_string(session_path) {
        Ok(raw) => raw,
        Err(_) => return,
    };
    let mut snap = match serde_json::from_str::<CodingSessionSnapshot>(&raw) {
        Ok(snap) => snap,
        Err(_) => return,
    };

    if !last_control_matches_pid(&snap, control_pid) {
        return;
    }

    let now = Utc::now().to_rfc3339();
    let (kind, control_status, exit_code, stderr_tail, error) = match result {
        Ok((exit_code, stderr_tail)) if exit_code == Some(0) => {
            ("delivered", "completed", exit_code, stderr_tail, None)
        }
        Ok((exit_code, stderr_tail)) => ("delivery_failed", "failed", exit_code, stderr_tail, None),
        Err(error) => (
            "delivery_failed",
            "wait_failed",
            None,
            None,
            Some(error.to_string()),
        ),
    };

    let mut control = snap
        .last_control_result
        .take()
        .unwrap_or_else(|| serde_json::json!({}));
    control["session_id"] = serde_json::json!(session_id);
    control["kind"] = serde_json::json!(kind);
    control["control_status"] = serde_json::json!(control_status);
    control["completed_at"] = serde_json::json!(now);
    control["exit_code"] = serde_json::json!(exit_code);
    control["last_stderr_tail"] = serde_json::json!(stderr_tail);
    if let Some(error) = error {
        control["error"] = serde_json::json!(error);
    }

    snap.current_step = Some(format!(
        "{adapter} follow-up message {}",
        if kind == "delivered" {
            "completed"
        } else {
            "failed"
        }
    ));
    snap.last_control_result = Some(control);
    snap.updated_at = Utc::now().to_rfc3339();

    let _ = fs::write(
        session_path,
        serde_json::to_string_pretty(&snap).unwrap_or_default(),
    );
}

fn last_control_matches_pid(snap: &CodingSessionSnapshot, pid: Option<u32>) -> bool {
    let Some(control) = snap.last_control_result.as_ref() else {
        return false;
    };

    match (control.get("control_pid"), pid) {
        (Some(value), Some(pid)) => value.as_u64() == Some(pid as u64),
        (Some(value), None) => value.is_null(),
        (None, None) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_snapshot(session_id: &str) -> CodingSessionSnapshot {
        CodingSessionSnapshot {
            schema_version: 1,
            session_id: session_id.into(),
            adapter: "codex".into(),
            status: "running".into(),
            workspace_root: "F:/Elaina".into(),
            worktree_path: Some("F:/Elaina/.elaina/worktree".into()),
            worktree_branch: None,
            task_id: None,
            plan_id: None,
            user_request_id: None,
            current_step: None,
            pending_approval: None,
            terminal_cause: None,
            pid: None,
            exit_code: None,
            last_stderr_tail: None,
            last_control_result: Some(serde_json::json!({
                "kind": "delivered",
                "control_pid": 42,
            })),
            started_at: None,
            updated_at: "2026-06-02T00:00:00Z".into(),
            last_heartbeat: None,
        }
    }

    #[test]
    fn completion_guard_ignores_stale_pid() {
        let snap = test_snapshot("cs_pid_guard");
        assert!(!last_control_matches_pid(&snap, Some(7)));
        assert!(last_control_matches_pid(&snap, Some(42)));
    }

    #[test]
    fn control_unavailable_records_unsupported_result() {
        let mut snap = test_snapshot("cs_no_control");
        mark_control_unavailable(
            &mut snap,
            "codex",
            "missing cli",
            "install codex",
            &CodingAgentMessage {
                text: "continue".into(),
                approval: None,
            },
        );

        let control = snap.last_control_result.unwrap();
        assert_eq!(control["kind"], "unsupported_control");
        assert_eq!(control["delivery"], "recorded_only");
        assert_eq!(control["adapter"], "codex");
    }
}
