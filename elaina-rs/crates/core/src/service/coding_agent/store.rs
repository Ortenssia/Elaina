//! File-backed coding-agent session store (Phase 1: read-only).
//!
//! Reads `.elaina/coding_sessions/*/session.json` and surfaces parse results
//! as a `CodingAgentSessionList` or individual `CodingAgentSessionDetail`.
//!
//! Missing directory → empty list with `enabled: false`.
//! Malformed files → recorded in `diagnostics`.
//!
//! No process execution, git mutation, or write path yet.

use std::fs;
use std::path::PathBuf;

use crate::infra::loader::paths::get_project_root;

use super::session::{
    CodingAgentSession, CodingAgentSessionDetail, CodingAgentSessionList,
};

/// Root sessions directory relative to the project root.
pub fn sessions_dir() -> PathBuf {
    get_project_root().join(".elaina").join("coding_sessions")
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

    let session: CodingAgentSession = match fs::read_to_string(&session_file)
        .and_then(|raw| {
            serde_json::from_str(&raw).map_err(|e| {
                std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string())
            })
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
        let tmp = std::env::temp_dir().join(format!("elaina_ca_test_roundtrip_{}", std::process::id()));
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
        let tmp = std::env::temp_dir().join(format!("elaina_ca_test_malformed_{}", std::process::id()));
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
        let tmp = std::env::temp_dir().join(format!("elaina_ca_test_archived_{}", std::process::id()));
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
        let tmp = std::env::temp_dir().join(format!("elaina_ca_test_unknown_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let detail = get_session_from(&tmp, "cs_00000000_nonexistent");
        assert_eq!(detail.version, "coding-agent-session-v1");
        assert!(detail.session.is_none());
        assert!(!detail.diagnostics.is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
