//! Codex backend adapter (Phase 3).
//!
//! Detects the locally-installed `codex` CLI and implements
//! `CodingToolAdapter` for it. Session state is persisted to
//! `.elaina/coding_sessions/<id>/session.json`.

use chrono::Utc;
use futures::future::BoxFuture;
use std::fs;
use std::path::PathBuf;

use crate::interface::coding_adapter::{
    CodingAgentMessage, CodingAgentStartRequest, CodingSessionSnapshot, CodingToolAdapter,
};
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::Result;

use super::process::{self, SessionProcess};
use super::{control, tool_discovery};

pub struct CodexAdapter {
    metadata: ObjectMetadata,
    sessions_root: PathBuf,
    /// Path to the `codex` binary (discovered at construction time).
    binary_path: Option<PathBuf>,
}

impl CodexAdapter {
    pub fn new(sessions_root: PathBuf) -> Self {
        let binary_path = find_codex();
        Self {
            metadata: ObjectMetadata::new(
                "service.coding_agent.adapter.codex",
                ObjectType::Component,
                "Codex Coding Tool Adapter",
            ),
            sessions_root,
            binary_path,
        }
    }

    #[cfg(test)]
    pub(crate) fn new_with_binary(sessions_root: PathBuf, binary_path: Option<PathBuf>) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "service.coding_agent.adapter.codex",
                ObjectType::Component,
                "Codex Coding Tool Adapter",
            ),
            sessions_root,
            binary_path,
        }
    }

    fn session_dir(&self, id: &str) -> PathBuf {
        self.sessions_root.join(id)
    }

    fn write_session(&self, snap: &CodingSessionSnapshot) -> Result<()> {
        let dir = self.session_dir(&snap.session_id);
        fs::create_dir_all(dir.join("logs"))?;
        let json = serde_json::to_string_pretty(snap)?;
        fs::write(dir.join("session.json"), json)?;
        Ok(())
    }

    fn read_session(&self, id: &str) -> Result<CodingSessionSnapshot> {
        let path = self.session_dir(id).join("session.json");
        let raw = fs::read_to_string(&path)?;
        Ok(serde_json::from_str(&raw)?)
    }
}

impl AppObject for CodexAdapter {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl CodingToolAdapter for CodexAdapter {
    fn adapter_id(&self) -> &str {
        "codex"
    }

    fn is_installed(&self) -> bool {
        self.binary_path.is_some()
    }

    fn capabilities(&self) -> Vec<String> {
        vec![
            "start_session".into(),
            "send_message".into(),
            "read_status".into(),
            "read_log_tail".into(),
            "cancel_session".into(),
        ]
    }

    fn start_session<'a>(
        &'a self,
        request: CodingAgentStartRequest,
    ) -> BoxFuture<'a, Result<CodingSessionSnapshot>> {
        Box::pin(async move {
            if !self.is_installed() {
                let now = Utc::now().to_rfc3339();
                let id = format!("cs_err_{}", now[..19].replace(&['-', ':', 'T'][..], ""));
                let snap = CodingSessionSnapshot {
                    schema_version: 1,
                    session_id: id,
                    adapter: "codex".into(),
                    status: "failed".into(),
                    workspace_root: request.workspace_root,
                    worktree_path: None,
                    worktree_branch: None,
                    task_id: None,
                    plan_id: None,
                    user_request_id: request.correlation_id.clone(),
                    current_step: Some(request.goal),
                    pending_approval: None,
                    terminal_cause: Some(serde_json::json!({
                        "kind": "adapter_error",
                        "recoverable": false,
                        "recovery_hint": "Codex CLI is not installed on this machine"
                    })),
                    started_at: Some(now.clone()),
                    updated_at: now.clone(),
                    last_heartbeat: Some(now),
                    pid: None,
                    exit_code: None,
                    last_stderr_tail: Some("Codex CLI is not installed".into()),
                    last_control_result: None,
                };
                self.write_session(&snap)?;
                return Ok(snap);
            }

            let now = Utc::now().to_rfc3339();
            let id = request
                .session_id
                .clone()
                .unwrap_or_else(|| format!("cs_{}", now[..19].replace(&['-', ':', 'T'][..], "")));

            let binary = self.binary_path.as_ref().unwrap();
            let (program, mut spawn_args) = tool_discovery::command_invocation(binary);
            spawn_args.push(request.goal.clone());
            let session_dir = self.session_dir(&id);
            let log_path = session_dir.join("logs").join("session.log");
            let cwd = request
                .worktree_path
                .as_deref()
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| std::path::PathBuf::from(&request.workspace_root));

            let session_proc = std::sync::Arc::new(SessionProcess::new(
                process::format_command_line(&program, &spawn_args),
                log_path.clone(),
            ));

            // Spawn the real process with the goal as the primary instruction.
            session_proc.spawn(&program, &spawn_args, &cwd, &[]).await?;

            let pid = session_proc.pid().ok();

            // Spawn a background monitor that updates session.json on exit.
            let session_proc_clone = session_proc.clone();
            let sessions_root_clone = self.sessions_root.clone();
            let id_clone = id.clone();
            tokio::spawn(async move {
                if let Ok((exit_code, stderr_tail)) = session_proc_clone.wait_and_update().await {
                    // Read existing snapshot, update with terminal status.
                    let snap_path = sessions_root_clone.join(&id_clone).join("session.json");
                    if let Ok(raw) = std::fs::read_to_string(&snap_path) {
                        if let Ok(mut snap) = serde_json::from_str::<CodingSessionSnapshot>(&raw) {
                            let status = if exit_code == Some(0) {
                                "finished"
                            } else if matches!(
                                &*session_proc_clone.status.read().unwrap(),
                                &super::process::SessionProcessStatus::Cancelled,
                            ) {
                                "cancelled"
                            } else {
                                "failed"
                            };
                            snap.status = status.into();
                            snap.updated_at = Utc::now().to_rfc3339();
                            snap.exit_code = exit_code;
                            if let Some(stderr) = &stderr_tail {
                                snap.last_stderr_tail = Some(stderr.clone());
                            }
                            if status != "finished" {
                                snap.terminal_cause = Some(serde_json::json!({
                                    "kind": "process_exit",
                                    "exit_code": exit_code,
                                    "last_stderr": stderr_tail,
                                    "recoverable": exit_code != Some(0),
                                    "recovery_hint": if exit_code != Some(0) {
                                        "Review the session log for details"
                                    } else {
                                        ""
                                    },
                                }));
                            }
                            let _ = std::fs::write(
                                &snap_path,
                                serde_json::to_string_pretty(&snap).unwrap_or_default(),
                            );
                        }
                    }
                }
            });

            let snap = CodingSessionSnapshot {
                schema_version: 1,
                session_id: id.clone(),
                adapter: "codex".into(),
                status: "running".into(),
                workspace_root: request.workspace_root,
                worktree_path: request.worktree_path.clone(),
                worktree_branch: request.worktree_branch.clone(),
                task_id: None,
                plan_id: None,
                user_request_id: request.correlation_id,
                current_step: Some(request.goal),
                pending_approval: None,
                terminal_cause: None,
                pid,
                exit_code: None,
                last_stderr_tail: None,
                last_control_result: None,
                started_at: Some(now.clone()),
                updated_at: now.clone(),
                last_heartbeat: Some(now),
            };
            self.write_session(&snap)?;

            Ok(snap)
        })
    }

    fn send_message<'a>(
        &'a self,
        session_id: &'a str,
        message: CodingAgentMessage,
    ) -> BoxFuture<'a, Result<CodingSessionSnapshot>> {
        Box::pin(async move {
            let session_dir = self.session_dir(session_id);
            control::append_message_observability(&session_dir, "codex", &message);
            let mut snap = self.read_session(session_id)?;

            // 1. Try durable daemon delivery first (same-runtime path).
            if super::control_daemon::daemon_is_active(session_id) {
                match super::control_daemon::deliver_via_daemon(session_id, &message.text).await {
                    Ok(true) => {
                        let now = Utc::now().to_rfc3339();
                        snap.current_step = Some(format!(
                            "follow-up message delivered to codex via control daemon"
                        ));
                        snap.last_control_result = Some(serde_json::json!({
                            "kind": "delivered",
                            "action": "send_message",
                            "supported": true,
                            "delivery": "control_daemon",
                            "adapter": "codex",
                            "session_id": session_id,
                            "timestamp": now,
                            "reattachable": false,
                            "has_approval": message.approval.is_some(),
                        }));
                        snap.updated_at = Utc::now().to_rfc3339();
                        self.write_session(&snap)?;
                        return Ok(snap);
                    }
                    Err(e) => {
                        tracing::warn!(
                            "Codex daemon delivery failed for session {}: {e}",
                            session_id
                        );
                        // Fall through to local_cli_followup
                    }
                    _ => {}
                }
            }

            // 2. Fall back to one-shot local CLI follow-up.
            if let Some(binary) = self.binary_path.as_ref() {
                control::deliver_local_cli_followup(
                    &mut snap,
                    "codex",
                    binary,
                    codex_followup_args(&message.text),
                    &session_dir,
                    &message,
                )
                .await?;
            } else {
                control::mark_control_unavailable(
                    &mut snap,
                    "codex",
                    "Codex CLI is not installed on this machine.",
                    "Install Codex or configure a future MCP adapter, then send the message again.",
                    &message,
                );
                self.write_session(&snap)?;
            }

            Ok(snap)
        })
    }

    fn read_status<'a>(
        &'a self,
        session_id: &'a str,
    ) -> BoxFuture<'a, Result<CodingSessionSnapshot>> {
        Box::pin(async move { self.read_session(session_id) })
    }

    fn cancel_session<'a>(&'a self, session_id: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            // 1. Kill control daemon if active.
            let _ = super::control_daemon::kill_daemon(session_id).await;
            // 2. Kill process by PID if one was recorded.
            if let Ok(snap) = self.read_session(session_id) {
                if let Some(pid) = snap.pid {
                    super::process::kill_process_tree(pid);
                }
            }
            let mut snap = self.read_session(session_id)?;
            snap.status = "cancelled".into();
            snap.pid = None;
            snap.updated_at = Utc::now().to_rfc3339();
            snap.terminal_cause = Some(serde_json::json!({
                "kind": "cancelled",
                "recoverable": false,
            }));
            self.write_session(&snap)?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::coding_adapter::CodingToolAdapter;

    #[tokio::test]
    async fn codex_send_message_reports_recorded_only_unsupported_control() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_codex_message_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let session_id = "cs_codex_control";
        let session_dir = tmp.join(session_id);
        fs::create_dir_all(session_dir.join("logs")).unwrap();
        fs::write(
            session_dir.join("session.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "schema_version": 1,
                "session_id": session_id,
                "adapter": "codex",
                "status": "running",
                "workspace_root": "F:/Elaina",
                "updated_at": "2026-06-02T00:00:00Z"
            }))
            .unwrap(),
        )
        .unwrap();

        let adapter = CodexAdapter::new_with_binary(tmp.clone(), None);
        let snap = adapter
            .send_message(
                session_id,
                CodingAgentMessage {
                    text: "continue".into(),
                    approval: None,
                },
            )
            .await
            .unwrap();

        let control = snap.last_control_result.unwrap();
        assert_eq!(control["kind"], "unsupported_control");
        assert_eq!(control["delivery"], "recorded_only");
        assert_eq!(control["adapter"], "codex");
        assert!(tmp.join(session_id).join("messages.jsonl").exists());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn codex_send_message_reports_followup_spawn_failure() {
        let tmp = std::env::temp_dir().join(format!(
            "elaina_ca_codex_message_spawn_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        let session_id = "cs_codex_control_spawn";
        let session_dir = tmp.join(session_id);
        fs::create_dir_all(session_dir.join("logs")).unwrap();
        fs::write(
            session_dir.join("session.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "schema_version": 1,
                "session_id": session_id,
                "adapter": "codex",
                "status": "running",
                "workspace_root": "F:/Elaina",
                "updated_at": "2026-06-02T00:00:00Z"
            }))
            .unwrap(),
        )
        .unwrap();

        let adapter = CodexAdapter::new_with_binary(
            tmp.clone(),
            Some(PathBuf::from("missing_elaina_codex_command")),
        );
        let snap = adapter
            .send_message(
                session_id,
                CodingAgentMessage {
                    text: "continue".into(),
                    approval: None,
                },
            )
            .await
            .unwrap();

        let control = snap.last_control_result.unwrap();
        assert_eq!(control["kind"], "delivery_failed");
        assert_eq!(control["delivery"], "local_cli_followup");
        assert_eq!(control["control_status"], "spawn_failed");
        assert_eq!(control["adapter"], "codex");

        let _ = fs::remove_dir_all(&tmp);
    }
}

/// Locate the Codex CLI binary.
fn find_codex() -> Option<PathBuf> {
    if let Some(path) = tool_discovery::find_command("codex") {
        return Some(path);
    }

    // Check Windows-specific location
    #[cfg(target_os = "windows")]
    {
        if let Ok(home) = std::env::var("USERPROFILE") {
            let p = PathBuf::from(home)
                .join("AppData")
                .join("Local")
                .join("Programs")
                .join("codex")
                .join("codex.exe");
            if p.exists() {
                return Some(p);
            }
        }
    }
    None
}

fn codex_followup_args(text: &str) -> Vec<String> {
    vec!["exec".into(), "resume".into(), "--last".into(), text.into()]
}
