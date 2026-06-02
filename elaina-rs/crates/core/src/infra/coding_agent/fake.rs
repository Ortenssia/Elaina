//! Fake coding-tool adapter (Phase 2: test-only).
//!
//! Creates deterministic session JSON and empty log files without spawning
//! processes or touching git. Used to validate the adapter contract before
//! real Codex or Claude Code backends are wired in (Phase 3).

use chrono::Utc;
use futures::future::BoxFuture;
use std::fs;
use std::path::PathBuf;

use crate::interface::coding_adapter::{
    CodingAgentMessage, CodingAgentStartRequest, CodingSessionSnapshot, CodingToolAdapter,
};
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::Result;

// ── FakeAdapter ──────────────────────────────────────────────────────

pub struct FakeAdapter {
    metadata: ObjectMetadata,
    sessions_root: PathBuf,
}

impl FakeAdapter {
    pub fn new(sessions_root: PathBuf) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "service.coding_agent.adapter.fake",
                ObjectType::Component,
                "Fake Coding Tool Adapter",
            ),
            sessions_root,
        }
    }

    fn session_dir(&self, id: &str) -> PathBuf {
        self.sessions_root.join(id)
    }

    fn write_session_json(&self, snap: &CodingSessionSnapshot) -> Result<()> {
        let dir = self.session_dir(&snap.session_id);
        fs::create_dir_all(dir.join("logs"))?;
        let json = serde_json::to_string_pretty(snap)?;
        fs::write(dir.join("session.json"), json)?;
        Ok(())
    }

    fn read_session_json(&self, id: &str) -> Result<CodingSessionSnapshot> {
        let path = self.session_dir(id).join("session.json");
        let raw = fs::read_to_string(&path)?;
        let snap: CodingSessionSnapshot = serde_json::from_str(&raw)?;
        Ok(snap)
    }
}

impl AppObject for FakeAdapter {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl CodingToolAdapter for FakeAdapter {
    fn adapter_id(&self) -> &str {
        "fake"
    }

    fn is_installed(&self) -> bool {
        true
    }

    fn capabilities(&self) -> Vec<String> {
        vec![
            "read_status".into(),
            "read_log_tail".into(),
            "send_message".into(),
        ]
    }

    fn start_session<'a>(
        &'a self,
        request: CodingAgentStartRequest,
    ) -> BoxFuture<'a, Result<CodingSessionSnapshot>> {
        Box::pin(async move {
            let now = Utc::now().to_rfc3339();
            let id = request.session_id.clone().unwrap_or_else(|| {
                format!(
                    "cs_{}",
                    now.replace(&['-', ':', 'T', 'Z'][..], "")
                        .chars()
                        .take(15)
                        .collect::<String>()
                )
            });

            let snap = CodingSessionSnapshot {
                schema_version: 1,
                session_id: id.clone(),
                adapter: request.adapter.clone(),
                status: "starting".into(),
                workspace_root: request.workspace_root,
                worktree_path: request.worktree_path.clone(),
                worktree_branch: request.worktree_branch.clone(),
                task_id: None,
                plan_id: None,
                user_request_id: request.correlation_id.clone(),
                current_step: Some(request.goal.clone()),
                pending_approval: None,
                terminal_cause: None,
                pid: None,
                exit_code: None,
                last_stderr_tail: None,
                last_control_result: None,
                started_at: Some(now.clone()),
                updated_at: now.clone(),
                last_heartbeat: Some(now),
            };

            self.write_session_json(&snap)?;

            // Transition to "running" after deterministic short lifetime
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            let running = CodingSessionSnapshot {
                status: "running".into(),
                ..snap.clone()
            };
            self.write_session_json(&running)?;

            Ok(running)
        })
    }

    fn send_message<'a>(
        &'a self,
        session_id: &'a str,
        message: CodingAgentMessage,
    ) -> BoxFuture<'a, Result<CodingSessionSnapshot>> {
        Box::pin(async move {
            let mut snap = self.read_session_json(session_id)?;
            let now = Utc::now().to_rfc3339();
            snap.current_step = Some(message.text.clone());
            snap.last_control_result = Some(serde_json::json!({
                "kind": "delivered",
                "action": "send_message",
                "supported": true,
                "delivery": "fake_control_channel",
                "adapter": "fake",
                "session_id": session_id,
                "timestamp": now,
                "has_approval": message.approval.is_some(),
            }));
            snap.updated_at = Utc::now().to_rfc3339();
            self.write_session_json(&snap)?;
            Ok(snap)
        })
    }

    fn read_status<'a>(
        &'a self,
        session_id: &'a str,
    ) -> BoxFuture<'a, Result<CodingSessionSnapshot>> {
        Box::pin(async move { self.read_session_json(session_id) })
    }

    fn cancel_session<'a>(&'a self, session_id: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let mut snap = self.read_session_json(session_id)?;
            snap.status = "cancelled".into();
            snap.updated_at = Utc::now().to_rfc3339();
            snap.terminal_cause = Some(serde_json::json!({
                "kind": "cancelled",
                "recoverable": false,
            }));
            self.write_session_json(&snap)?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fake_adapter_reports_installed() {
        let adapter = FakeAdapter::new(PathBuf::from("/tmp/elaina_fake_test"));
        assert!(adapter.is_installed());
        assert_eq!(adapter.adapter_id(), "fake");
    }

    #[tokio::test]
    async fn fake_adapter_start_session_writes_session_json() {
        let tmp = std::env::temp_dir().join(format!("elaina_ca_fake_start_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        let adapter = FakeAdapter::new(tmp.clone());
        let req = CodingAgentStartRequest {
            adapter: "fake".into(),
            workspace_root: "F:/Elaina".into(),
            goal: "Fix the dialogue stream bug".into(),
            session_id: None,
            worktree_path: None,
            worktree_branch: None,
            network_required: false,
            network_purpose: None,
            approval_policy: "ask_before_mutation".into(),
            correlation_id: Some("turn_001".into()),
        };

        let snap = adapter.start_session(req).await.unwrap();
        assert_eq!(snap.adapter, "fake");
        assert_eq!(snap.status, "running");
        assert!(snap.session_id.len() > 0);

        // Verify file was written
        let session_file = tmp.join(&snap.session_id).join("session.json");
        assert!(session_file.exists());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn fake_adapter_status_round_trips() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_fake_status_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        let adapter = FakeAdapter::new(tmp.clone());
        let req = CodingAgentStartRequest {
            adapter: "fake".into(),
            workspace_root: "F:/Elaina".into(),
            goal: "Test roundtrip".into(),
            session_id: None,
            worktree_path: None,
            worktree_branch: None,
            network_required: false,
            network_purpose: None,
            approval_policy: "ask_before_mutation".into(),
            correlation_id: None,
        };

        let started = adapter.start_session(req).await.unwrap();
        let read = adapter.read_status(&started.session_id).await.unwrap();
        assert_eq!(read.session_id, started.session_id);
        assert_eq!(read.status, "running");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn fake_adapter_cancel_session_marks_cancelled() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_fake_cancel_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        let adapter = FakeAdapter::new(tmp.clone());
        let req = CodingAgentStartRequest {
            adapter: "fake".into(),
            workspace_root: "F:/Elaina".into(),
            goal: "Test cancel".into(),
            session_id: None,
            worktree_path: None,
            worktree_branch: None,
            network_required: false,
            network_purpose: None,
            approval_policy: "ask_before_mutation".into(),
            correlation_id: None,
        };

        let started = adapter.start_session(req).await.unwrap();
        adapter.cancel_session(&started.session_id).await.unwrap();
        let read = adapter.read_status(&started.session_id).await.unwrap();
        assert_eq!(read.status, "cancelled");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn fake_adapter_send_message_records_delivered_control_result() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_fake_message_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        let adapter = FakeAdapter::new(tmp.clone());
        let req = CodingAgentStartRequest {
            adapter: "fake".into(),
            workspace_root: "F:/Elaina".into(),
            goal: "Test message".into(),
            session_id: None,
            worktree_path: None,
            worktree_branch: None,
            network_required: false,
            network_purpose: None,
            approval_policy: "ask_before_mutation".into(),
            correlation_id: None,
        };

        let started = adapter.start_session(req).await.unwrap();
        let snap = adapter
            .send_message(
                &started.session_id,
                CodingAgentMessage {
                    text: "continue with the implementation".into(),
                    approval: None,
                },
            )
            .await
            .unwrap();

        assert_eq!(snap.status, "running");
        assert_eq!(
            snap.last_control_result.as_ref().unwrap()["kind"],
            "delivered"
        );
        assert_eq!(
            snap.last_control_result.as_ref().unwrap()["delivery"],
            "fake_control_channel"
        );

        let _ = fs::remove_dir_all(&tmp);
    }
}
