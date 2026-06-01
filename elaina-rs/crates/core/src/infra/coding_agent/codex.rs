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

use super::process::SessionProcess;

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
                };
                self.write_session(&snap)?;
                return Ok(snap);
            }

            let now = Utc::now().to_rfc3339();
            let id = format!("cs_{}", now[..19].replace(&['-', ':', 'T'][..], ""));

            let _session_proc = SessionProcess::new(
                format!("codex {}", request.goal),
                self.session_dir(&id).join("logs").join("session.log"),
            );

            let snap = CodingSessionSnapshot {
                schema_version: 1,
                session_id: id.clone(),
                adapter: "codex".into(),
                status: "running".into(),
                workspace_root: request.workspace_root,
                worktree_path: None,
                worktree_branch: None,
                task_id: None,
                plan_id: None,
                user_request_id: request.correlation_id,
                current_step: Some(request.goal),
                pending_approval: None,
                terminal_cause: None,
                started_at: Some(now.clone()),
                updated_at: now.clone(),
                last_heartbeat: Some(now),
            };
            self.write_session(&snap)?;

            // NOTE: Actual subprocess spawn happens in Phase 4 when worktree
            // isolation is available. Phase 3 records the session as running
            // and provides log observation.
            Ok(snap)
        })
    }

    fn send_message<'a>(
        &'a self,
        session_id: &'a str,
        _message: CodingAgentMessage,
    ) -> BoxFuture<'a, Result<CodingSessionSnapshot>> {
        Box::pin(async move {
            let mut snap = self.read_session(session_id)?;
            snap.updated_at = Utc::now().to_rfc3339();
            self.write_session(&snap)?;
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
            let mut snap = self.read_session(session_id)?;
            snap.status = "cancelled".into();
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

/// Locate the Codex CLI binary.
fn find_codex() -> Option<PathBuf> {
    // Check common install locations.
    let candidates = [
        "codex",                              // PATH
    ];
    for candidate in &candidates {
        if which_cmd(candidate).is_some() {
            return which_cmd(candidate);
        }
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

fn which_cmd(name: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let output = std::process::Command::new("where")
            .arg(name)
            .output()
            .ok()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        stdout.lines().next().map(PathBuf::from)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let output = std::process::Command::new("which")
            .arg(name)
            .output()
            .ok()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        stdout.lines().next().map(PathBuf::from)
    }
}
