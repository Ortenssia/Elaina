//! File-backed coding-agent session store.
//!
//! Reads `.elaina/coding_sessions/*/session.json` and surfaces parse results
//! as a `CodingAgentSessionList` or individual `CodingAgentSessionDetail`.
//!
//! Missing directory → empty list with `enabled: false`.
//! Malformed files → recorded in `diagnostics`.
//!
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

use crate::infra::loader::paths::get_project_root;
use crate::Result;

use super::session::{CodingAgentSession, CodingAgentSessionDetail, CodingAgentSessionList};

/// Root sessions directory relative to the project root.
pub fn sessions_dir() -> PathBuf {
    get_project_root().join(".elaina").join("coding_sessions")
}

/// Create a planned coding-agent session that waits for visible user approval
/// before any local coding tool is spawned.
///
/// `card` is an optional rich plan card for UI rendering. When present,
/// it is included in `pending_approval.context.card` so the OS Console
/// can render a `PlanCardPreview` instead of raw JSON.
pub fn create_planned_start_session(
    session_id: &str,
    adapter: &str,
    goal: &str,
    workspace_root: &str,
    user_request_id: Option<&str>,
    user_message: &str,
    card: Option<serde_json::Value>,
) -> Result<Value> {
    create_planned_start_session_from(
        &sessions_dir(),
        session_id,
        adapter,
        goal,
        workspace_root,
        user_request_id,
        user_message,
        card,
    )
}

/// Testable variant of `create_planned_start_session`.
pub fn create_planned_start_session_from(
    dir: &std::path::Path,
    session_id: &str,
    adapter: &str,
    goal: &str,
    workspace_root: &str,
    user_request_id: Option<&str>,
    user_message: &str,
    card: Option<serde_json::Value>,
) -> Result<Value> {
    let now = chrono::Utc::now().to_rfc3339();
    let mut context = serde_json::json!({
        "source": "dialogue",
        "user_message": user_message
    });
    // Merge card data into context for PlanCardPreview rendering.
    if let Some(ref c) = card {
        if let Some(obj) = context.as_object_mut() {
            if let Some(card_obj) = c.as_object() {
                for (k, v) in card_obj {
                    obj.insert(k.clone(), v.clone());
                }
            }
        }
    }

    let approval = serde_json::json!({
        "schema_id": "elaina.coding_agent.approval_request",
        "schema_version": "0.1",
        "approval_id": format!("{session_id}:start_session:001"),
        "session_id": session_id,
        "action_kind": "start_session",
        "kind": "start_session",
        "risk": "sensitive",
        "summary": format!("Start {adapter} coding-agent session: {goal}"),
        "requires_user_confirmation": true,
        "adapter": adapter,
        "goal": goal,
        "workspace_root": workspace_root,
        "approval_policy": "ask_before_mutation",
        "network_required": false,
        "context": context
    });
    let session = serde_json::json!({
        "schema_version": 1,
        "session_id": session_id,
        "adapter": adapter,
        "status": "planned",
        "workspace_root": workspace_root,
        "worktree_path": null,
        "worktree_branch": null,
        "task_id": null,
        "plan_id": session_id,
        "user_request_id": user_request_id,
        "current_step": format!("Waiting for visible approval to start {adapter}: {goal}"),
        "pending_approval": approval,
        "terminal_cause": null,
        "last_control_result": null,
        "started_at": null,
        "updated_at": now,
        "last_heartbeat": now
    });

    let session_dir = dir.join(session_id);
    fs::create_dir_all(session_dir.join("logs"))?;
    fs::write(
        session_dir.join("session.json"),
        serde_json::to_string_pretty(&session)?,
    )?;
    Ok(session["pending_approval"].clone())
}

/// Read all sessions from `.elaina/coding_sessions/*/session.json`.
pub fn list_sessions(include_archived: bool) -> CodingAgentSessionList {
    list_sessions_from(&sessions_dir(), include_archived)
}

/// Same as `list_sessions` but reads from an arbitrary directory root (testable).
pub fn list_sessions_from(dir: &std::path::Path, include_archived: bool) -> CodingAgentSessionList {
    let mut sessions: Vec<CodingAgentSession> = Vec::new();
    let mut diagnostics: Vec<String> = Vec::new();

    if !dir.exists() {
        return CodingAgentSessionList {
            version: "coding-agent-sessions-v1".into(),
            enabled: false,
            sessions,
            total: 0,
            diagnostics,
        };
    }

    let entries = match fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) => {
            diagnostics.push(format!("Failed to read sessions directory: {e}"));
            return CodingAgentSessionList {
                version: "coding-agent-sessions-v1".into(),
                enabled: false,
                sessions,
                total: 0,
                diagnostics,
            };
        }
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
        match fs::read_to_string(&session_file) {
            Ok(raw) => match serde_json::from_str::<CodingAgentSession>(&raw) {
                Ok(session) => {
                    if include_archived
                        || session.status != super::session::CodingAgentSessionStatus::Archived
                    {
                        sessions.push(session);
                    }
                }
                Err(e) => {
                    let name = session_dir
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "unknown".into());
                    diagnostics.push(format!("Malformed session file {name}/session.json: {e}"));
                }
            },
            Err(e) => {
                let name = session_dir
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "unknown".into());
                diagnostics.push(format!("Cannot read {name}/session.json: {e}"));
            }
        }
    }

    let total = sessions.len();
    sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));

    CodingAgentSessionList {
        version: "coding-agent-sessions-v1".into(),
        enabled: true,
        sessions,
        total,
        diagnostics,
    }
}

/// Read a single session by ID.
pub fn get_session(id: &str) -> CodingAgentSessionDetail {
    get_session_from(&sessions_dir(), id)
}

/// Same as `get_session` but reads from an arbitrary directory root (testable).
pub fn get_session_from(dir: &std::path::Path, id: &str) -> CodingAgentSessionDetail {
    if !dir.exists() {
        return CodingAgentSessionDetail {
            version: "coding-agent-session-v1".into(),
            session: None,
            log_tail: None,
            diff_summary: None,
            diagnostics: vec!["Session directory not configured".into()],
        };
    }

    let session_dir = dir.join(id);
    let session_file = session_dir.join("session.json");

    if !session_file.exists() {
        return CodingAgentSessionDetail {
            version: "coding-agent-session-v1".into(),
            session: None,
            log_tail: None,
            diff_summary: None,
            diagnostics: vec![format!("Session '{id}' not found")],
        };
    }

    let session: CodingAgentSession = match fs::read_to_string(&session_file).and_then(|raw| {
        serde_json::from_str(&raw)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))
    }) {
        Ok(s) => s,
        Err(e) => {
            return CodingAgentSessionDetail {
                version: "coding-agent-session-v1".into(),
                session: None,
                log_tail: None,
                diff_summary: None,
                diagnostics: vec![format!("Failed to read session '{id}': {e}")],
            };
        }
    };

    let mut diagnostics: Vec<String> = Vec::new();

    // Read log tail if available (bounded to last 12 KB).
    let log_tail = read_log_tail(&session_dir, 12 * 1024, &mut diagnostics);

    CodingAgentSessionDetail {
        version: "coding-agent-session-v1".into(),
        session: Some(session),
        log_tail,
        diff_summary: None, // Not available until Phase 4
        diagnostics,
    }
}

/// Persist a pending approval request for a session without dropping adapter
/// fields that are not represented by the settings-read DTO.
pub fn set_pending_approval(session_id: &str, approval: Value) -> Result<()> {
    set_pending_approval_from(&sessions_dir(), session_id, approval)
}

/// Testable variant of `set_pending_approval`.
pub fn set_pending_approval_from(
    dir: &std::path::Path,
    session_id: &str,
    approval: Value,
) -> Result<()> {
    update_session_json_from(dir, session_id, |session| {
        session["status"] = Value::String("waiting_approval".into());
        session["current_step"] = Value::String(
            approval
                .get("summary")
                .and_then(Value::as_str)
                .unwrap_or("Waiting for coding-agent approval")
                .into(),
        );
        session["pending_approval"] = approval;
        Ok(())
    })
}

/// Record an approval decision and clear the pending approval from the session.
pub fn record_approval_decision(
    session_id: &str,
    granted: bool,
    action_kind: &str,
    action_status: &str,
) -> Result<()> {
    record_approval_decision_from(
        &sessions_dir(),
        session_id,
        granted,
        action_kind,
        action_status,
    )
}

/// Testable variant of `record_approval_decision`.
pub fn record_approval_decision_from(
    dir: &std::path::Path,
    session_id: &str,
    granted: bool,
    action_kind: &str,
    action_status: &str,
) -> Result<()> {
    update_session_json_from(dir, session_id, |session| {
        if let Some(object) = session.as_object_mut() {
            object.remove("pending_approval");
        }

        if !granted && action_kind == "start_session" {
            session["status"] = Value::String("cancelled".into());
            session["current_step"] = Value::String("start_session rejected".into());
            session["terminal_cause"] = serde_json::json!({
                "kind": "approval_rejected",
                "action_kind": action_kind,
                "recoverable": false
            });
        } else if granted && action_status == "action_failed" {
            session["status"] = Value::String("failed".into());
            session["current_step"] =
                Value::String(format!("approval action failed: {action_kind}"));
            session["terminal_cause"] = serde_json::json!({
                "kind": "approval_action_failed",
                "action_kind": action_kind,
                "recoverable": true
            });
        } else if granted && matches!(action_kind, "dependency_install" | "dangerous_command") {
            session["status"] = Value::String("running".into());
            session["current_step"] = Value::String(format!("approval recorded: {action_kind}"));
        } else if granted {
            session["status"] = Value::String("finished".into());
            session["current_step"] =
                Value::String(format!("approved action completed: {action_kind}"));
        } else {
            session["status"] = Value::String("running".into());
            session["current_step"] = Value::String(format!("approval rejected: {action_kind}"));
        }

        Ok(())
    })
}

fn update_session_json_from<F>(dir: &std::path::Path, session_id: &str, mutate: F) -> Result<()>
where
    F: FnOnce(&mut Value) -> Result<()>,
{
    let session_file = dir.join(session_id).join("session.json");
    let raw = fs::read_to_string(&session_file)?;
    let mut session: Value = serde_json::from_str(&raw)?;
    mutate(&mut session)?;
    let now = chrono::Utc::now().to_rfc3339();
    session["updated_at"] = Value::String(now.clone());
    session["last_heartbeat"] = Value::String(now);
    fs::write(session_file, serde_json::to_string_pretty(&session)?)?;
    Ok(())
}

/// Read the tail of `logs/session.log` bounded to `max_bytes`.
fn read_log_tail(
    session_dir: &std::path::Path,
    max_bytes: usize,
    diagnostics: &mut Vec<String>,
) -> Option<String> {
    let log_path = session_dir.join("logs").join("session.log");
    if !log_path.exists() {
        return None;
    }
    match fs::read_to_string(&log_path) {
        Ok(content) => {
            if content.len() > max_bytes {
                // Grab the tail of `max_bytes` bytes from the end while preserving
                // valid UTF-8 by going char-by-char from the end.
                let mut bytes = 0usize;
                let mut chars: Vec<char> = Vec::new();
                for ch in content.chars().rev() {
                    bytes += ch.len_utf8();
                    if bytes > max_bytes {
                        break;
                    }
                    chars.push(ch);
                }
                chars.into_iter().rev().collect::<String>().into()
            } else {
                Some(content)
            }
        }
        Err(e) => {
            diagnostics.push(format!("Cannot read log tail: {e}"));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Helper: create a minimal session.json in a temp sessions directory.
    fn write_test_session(sessions_root: &std::path::Path, id: &str, status: &str) {
        let session_dir = sessions_root.join(id);
        fs::create_dir_all(session_dir.join("logs")).unwrap();
        let session = serde_json::json!({
            "schema_version": 1,
            "session_id": id,
            "adapter": "fake",
            "status": status,
            "workspace_root": "F:/Elaina",
            "updated_at": "2026-06-02T10:00:00Z"
        });
        fs::write(
            session_dir.join("session.json"),
            serde_json::to_string_pretty(&session).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn empty_missing_session_dir_returns_empty_list() {
        let tmp = std::env::temp_dir().join(format!("elaina_ca_test_empty_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        // Dir does not exist → enabled=false, empty list.
        let list = list_sessions_from(&tmp, false);
        assert_eq!(list.version, "coding-agent-sessions-v1");
        assert!(!list.enabled);
        assert_eq!(list.total, 0);
        assert!(list.sessions.is_empty());
    }

    #[test]
    fn valid_session_file_round_trips() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_test_roundtrip_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        write_test_session(&tmp, "cs_20260602_100000", "running");

        let list = list_sessions_from(&tmp, false);
        assert_eq!(list.version, "coding-agent-sessions-v1");
        assert!(list.enabled);
        assert_eq!(list.total, 1);
        assert_eq!(list.sessions[0].session_id, "cs_20260602_100000");
        assert_eq!(list.sessions[0].adapter, "fake");

        let detail = get_session_from(&tmp, "cs_20260602_100000");
        assert_eq!(detail.version, "coding-agent-session-v1");
        assert!(detail.session.is_some());
        assert_eq!(detail.session.unwrap().session_id, "cs_20260602_100000");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn malformed_session_file_reports_diagnostic() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_test_malformed_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // Write a session dir with invalid JSON in session.json.
        let bad_dir = tmp.join("cs_bad");
        fs::create_dir_all(&bad_dir).unwrap();
        fs::write(bad_dir.join("session.json"), b"not valid json {{{").unwrap();

        let list = list_sessions_from(&tmp, false);
        assert!(!list.diagnostics.is_empty());
        assert!(list.diagnostics.iter().any(|d| d.contains("Malformed")));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn archived_sessions_filtered_when_excluded() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_test_archived_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        write_test_session(&tmp, "cs_running", "running");
        write_test_session(&tmp, "cs_archived", "archived");

        let list = list_sessions_from(&tmp, false);
        assert_eq!(list.total, 1);
        assert_eq!(list.sessions[0].session_id, "cs_running");

        let list_all = list_sessions_from(&tmp, true);
        assert_eq!(list_all.total, 2);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn get_session_with_unknown_id_returns_diagnostic() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_test_unknown_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let detail = get_session_from(&tmp, "cs_00000000_nonexistent");
        assert_eq!(detail.version, "coding-agent-session-v1");
        assert!(detail.session.is_none());
        assert!(!detail.diagnostics.is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn pending_approval_update_preserves_adapter_extra_fields() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_test_pending_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        write_test_session(&tmp, "cs_pending", "running");
        let session_file = tmp.join("cs_pending").join("session.json");
        let mut raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&session_file).unwrap()).unwrap();
        raw["pid"] = serde_json::json!(4242);
        fs::write(&session_file, serde_json::to_string_pretty(&raw).unwrap()).unwrap();

        set_pending_approval_from(
            &tmp,
            "cs_pending",
            serde_json::json!({
                "approval_id": "cs_pending:commit:001",
                "session_id": "cs_pending",
                "action_kind": "commit",
                "summary": "Review and commit 1 changed file"
            }),
        )
        .unwrap();

        let pending: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&session_file).unwrap()).unwrap();
        assert_eq!(pending["pid"], 4242);
        assert_eq!(pending["status"], "waiting_approval");
        assert_eq!(
            pending["pending_approval"]["approval_id"],
            "cs_pending:commit:001"
        );

        record_approval_decision_from(&tmp, "cs_pending", true, "commit", "confirmed").unwrap();
        let decided: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&session_file).unwrap()).unwrap();
        assert_eq!(decided["pid"], 4242);
        assert_eq!(decided["status"], "finished");
        assert!(decided.get("pending_approval").is_none());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn planned_start_session_writes_start_approval() {
        let tmp = std::env::temp_dir().join(format!(
            "elaina_ca_test_planned_start_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let approval = create_planned_start_session_from(
            &tmp,
            "cp_20260602_120000",
            "codex",
            "Fix the failing test",
            "F:/Elaina",
            Some("turn_001"),
            "用 codex 帮我修测试",
            None,
        )
        .unwrap();

        assert_eq!(approval["action_kind"], "start_session");
        assert_eq!(approval["adapter"], "codex");
        assert_eq!(approval["goal"], "Fix the failing test");

        let session_file = tmp.join("cp_20260602_120000").join("session.json");
        let session: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&session_file).unwrap()).unwrap();
        assert_eq!(session["status"], "planned");
        assert_eq!(session["pending_approval"]["action_kind"], "start_session");
        assert_eq!(session["user_request_id"], "turn_001");

        record_approval_decision_from(
            &tmp,
            "cp_20260602_120000",
            false,
            "start_session",
            "rejected",
        )
        .unwrap();
        let rejected: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&session_file).unwrap()).unwrap();
        assert_eq!(rejected["status"], "cancelled");
        assert!(rejected.get("pending_approval").is_none());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
