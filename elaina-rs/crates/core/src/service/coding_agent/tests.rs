//! Integration tests for the coding-agent service (Closure Loop 2 + 7).
//!
//! These tests validate the full round-trip: start fake session in worktree,
//! collect diff, approve/discard without touching the main checkout.
//!
//! Test categories:
//!   - worktree creation and isolation
//!   - diff collection with real changes
//!   - approval flow (commit, merge_to_base, dependency_install)
//!   - discard and main-workspace safety
//!   - restart recovery diagnostics
//!   - store edge cases (approval preserving adapter fields)

#[cfg(test)]
mod integration_tests {
    use std::fs;
    use std::path::Path;
    use std::sync::Arc;

    use crate::infra::coding_agent::fake::FakeAdapter;
    use crate::service::coding_agent::adapter_registry::AdapterRegistry;
    use crate::service::coding_agent::{runner, store};

    /// Create a minimal git repo in a temp directory with an initial commit.
    fn init_temp_repo(path: &Path) {
        std::process::Command::new("git")
            .args(["-C", &path.to_string_lossy(), "init"])
            .output()
            .ok();
        std::process::Command::new("git")
            .args([
                "-C",
                &path.to_string_lossy(),
                "config",
                "user.email",
                "test@elaina.local",
            ])
            .output()
            .ok();
        std::process::Command::new("git")
            .args([
                "-C",
                &path.to_string_lossy(),
                "config",
                "user.name",
                "Elaina Test",
            ])
            .output()
            .ok();
        fs::write(path.join("README.md"), "# Test Repo\n").ok();
        std::process::Command::new("git")
            .args(["-C", &path.to_string_lossy(), "add", "README.md"])
            .output()
            .ok();
        std::process::Command::new("git")
            .args([
                "-C",
                &path.to_string_lossy(),
                "commit",
                "-m",
                "initial commit",
            ])
            .output()
            .ok();
    }

    /// Write a new file into a worktree and stage it (without committing).
    /// Creates parent directories as needed so files in subdirectories work.
    fn make_worktree_change(worktree_path: &Path, filename: &str, content: &str) {
        let file_path = worktree_path.join(filename);
        if let Some(parent) = file_path.parent() {
            fs::create_dir_all(parent).ok();
        }
        fs::write(&file_path, content).ok();
        let wt = worktree_path.to_string_lossy();
        std::process::Command::new("git")
            .args(["-C", &wt, "add", filename])
            .output()
            .ok();
    }

    // ── basic integration tests (existing) ──────────────────────────────

    #[test]
    fn fake_start_worktree_diff_discard_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("elaina_ca_roundtrip_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let repo_dir = tmp.join("repo");
        fs::create_dir_all(&repo_dir).unwrap();
        init_temp_repo(&repo_dir);

        let sessions_dir = tmp.join("sessions");
        fs::create_dir_all(&sessions_dir).unwrap();

        let registry = AdapterRegistry::new();
        registry
            .register(Arc::new(FakeAdapter::new(sessions_dir.clone())) as Arc<_>)
            .unwrap();

        let rt = tokio::runtime::Runtime::new().unwrap();
        let snap = rt
            .block_on(runner::start_session(
                &registry,
                "fake",
                "Fix the dialogue stream bug",
                repo_dir.to_string_lossy().as_ref(),
                Some("turn_001"),
                false,
            ))
            .unwrap();

        assert_eq!(snap.adapter, "fake");
        assert_eq!(snap.status, "running");
        assert!(!snap.session_id.is_empty());

        let session_file = sessions_dir.join(&snap.session_id).join("session.json");
        assert!(session_file.exists());

        let detail = store::get_session_from(&sessions_dir, &snap.session_id);
        assert!(detail.session.is_some());
        assert_eq!(detail.session.unwrap().status.as_str(), "running");

        let adapter = registry.get("fake").unwrap();
        rt.block_on(adapter.cancel_session(&snap.session_id))
            .unwrap();

        let after_cancel = store::get_session_from(&sessions_dir, &snap.session_id);
        assert_eq!(after_cancel.session.unwrap().status.as_str(), "cancelled");

        let readme = repo_dir.join("README.md");
        assert!(readme.exists());
        let content = fs::read_to_string(&readme).unwrap();
        assert_eq!(content.trim(), "# Test Repo");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn fake_session_diff_collect_returns_empty_for_no_changes() {
        let diff =
            crate::infra::coding_agent::diff::collect_diff(Path::new("/nonexistent/path")).unwrap();
        assert!(diff.changed_files.is_empty());
        assert!(diff.diff_text.is_empty());
        assert!(!diff.diff_truncated);
    }

    #[test]
    fn fake_start_with_planned_session_id_reuses_session_record() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_planned_reuse_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let sessions_dir = tmp.join("sessions");
        fs::create_dir_all(&sessions_dir).unwrap();

        let registry = AdapterRegistry::new();
        registry
            .register(Arc::new(FakeAdapter::new(sessions_dir.clone())) as Arc<_>)
            .unwrap();

        let rt = tokio::runtime::Runtime::new().unwrap();
        let snap = rt
            .block_on(runner::start_session_with_id(
                &registry,
                "fake",
                "Start approved planned session",
                &tmp.to_string_lossy(),
                Some("turn_planned"),
                false,
                Some("cp_planned_001"),
            ))
            .unwrap();

        assert_eq!(snap.session_id, "cp_planned_001");
        assert_eq!(snap.status, "running");
        assert!(sessions_dir
            .join("cp_planned_001")
            .join("session.json")
            .exists());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn discard_session_writes_archived_snapshot() {
        let tmp = std::env::temp_dir().join(format!("elaina_ca_discard_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let sessions_dir = tmp.join("sessions");
        fs::create_dir_all(&sessions_dir).unwrap();

        let registry = AdapterRegistry::new();
        registry
            .register(Arc::new(FakeAdapter::new(sessions_dir.clone())) as Arc<_>)
            .unwrap();

        let rt = tokio::runtime::Runtime::new().unwrap();
        let snap = rt
            .block_on(runner::start_session(
                &registry,
                "fake",
                "Test discard",
                &tmp.to_string_lossy(),
                None,
                false,
            ))
            .unwrap();

        let adapter = registry.get("fake").unwrap();
        rt.block_on(adapter.cancel_session(&snap.session_id))
            .unwrap();

        let detail = store::get_session_from(&sessions_dir, &snap.session_id);
        let s = detail.session.unwrap();
        assert_eq!(s.status.as_str(), "cancelled");
        assert!(s.terminal_cause.is_some());

        let _ = fs::remove_dir_all(&tmp);
    }

    // ── new: full worktree + diff + approve/discard integration ─────────

    #[test]
    fn worktree_session_makes_changes_produces_reviewable_diff() {
        let tmp = std::env::temp_dir().join(format!("elaina_ca_wt_diff_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let repo_dir = tmp.join("repo");
        fs::create_dir_all(&repo_dir).unwrap();
        init_temp_repo(&repo_dir);

        let sessions_dir = tmp.join("sessions");
        fs::create_dir_all(&sessions_dir).unwrap();

        let registry = AdapterRegistry::new();
        registry
            .register(Arc::new(FakeAdapter::new(sessions_dir.clone())) as Arc<_>)
            .unwrap();

        let rt = tokio::runtime::Runtime::new().unwrap();

        // Start session WITH worktree
        let snap = rt
            .block_on(runner::start_session(
                &registry,
                "fake",
                "Add a new source file",
                repo_dir.to_string_lossy().as_ref(),
                Some("turn_wt_diff"),
                true, // enable_worktree
            ))
            .unwrap();

        assert_eq!(snap.status, "running");
        assert!(snap.worktree_path.is_some());
        let wt_path = Path::new(snap.worktree_path.as_ref().unwrap());

        // Make a real change in the worktree
        make_worktree_change(wt_path, "src/lib.rs", "pub fn hello() -> &'static str { \"hi\" }");

        // Collect diff — should find the changed file
        let summary = crate::infra::coding_agent::diff::collect_diff(wt_path).unwrap();
        assert!(summary.file_count > 0, "Expected changed files in worktree");
        assert!(summary.changed_files.iter().any(|f| f == "src/lib.rs"));
        assert!(!summary.diff_text.is_empty());

        // Verify main checkout is NOT affected
        assert!(!repo_dir.join("src/lib.rs").exists());

        // Clean up session
        let adapter = registry.get("fake").unwrap();
        rt.block_on(adapter.cancel_session(&snap.session_id)).unwrap();

        // Verify main checkout still clean
        assert!(!repo_dir.join("src/lib.rs").exists());
        let readme = fs::read_to_string(repo_dir.join("README.md")).unwrap();
        assert_eq!(readme.trim(), "# Test Repo");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn worktree_change_creates_pending_approval_and_clears_on_decision() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_wt_approval_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let repo_dir = tmp.join("repo");
        fs::create_dir_all(&repo_dir).unwrap();
        init_temp_repo(&repo_dir);

        let sessions_dir = tmp.join("sessions");
        fs::create_dir_all(&sessions_dir).unwrap();

        let registry = AdapterRegistry::new();
        registry
            .register(Arc::new(FakeAdapter::new(sessions_dir.clone())) as Arc<_>)
            .unwrap();

        let rt = tokio::runtime::Runtime::new().unwrap();

        let snap = rt
            .block_on(runner::start_session(
                &registry,
                "fake",
                "Add feature X",
                repo_dir.to_string_lossy().as_ref(),
                Some("turn_approval"),
                true,
            ))
            .unwrap();

        let wt_path = Path::new(snap.worktree_path.as_ref().unwrap());
        make_worktree_change(wt_path, "feature.rs", "// New feature module");

        // collect_diff triggers pending_approval when files changed
        let summary = crate::infra::coding_agent::diff::collect_diff(wt_path).unwrap();
        assert!(summary.file_count > 0);

        // Use store to set pending approval (simulating what collect_diff capability does)
        let approval_json = serde_json::json!({
            "approval_id": format!("{}:commit:001", snap.session_id),
            "session_id": snap.session_id,
            "action_kind": "commit",
            "summary": "Review and commit 1 changed coding-agent file",
            "context": {
                "changed_files": summary.changed_files,
                "file_count": summary.file_count,
            }
        });
        store::set_pending_approval_from(&sessions_dir, &snap.session_id, approval_json.clone())
            .unwrap();

        // Verify pending approval is visible
        let detail = store::get_session_from(&sessions_dir, &snap.session_id);
        let session = detail.session.unwrap();
        assert_eq!(session.status.as_str(), "waiting_approval");
        assert!(session.pending_approval.is_some());
        assert_eq!(
            session.pending_approval.as_ref().unwrap()["action_kind"],
            "commit"
        );

        // Approve the commit
        store::record_approval_decision_from(
            &sessions_dir,
            &snap.session_id,
            true,
            "commit",
            "confirmed",
        )
        .unwrap();

        // After approval, pending_approval should be cleared and status updated
        let after_detail = store::get_session_from(&sessions_dir, &snap.session_id);
        let after_session = after_detail.session.unwrap();
        assert_eq!(after_session.status.as_str(), "finished");
        assert!(after_session.pending_approval.is_none());

        // Main checkout still clean
        assert!(!repo_dir.join("feature.rs").exists());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn reject_start_session_approval_cancels_session() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_reject_start_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // Create a planned session that needs start_session approval
        let approval = store::create_planned_start_session_from(
            &tmp,
            "cs_reject_start",
            "codex",
            "Fix tests",
            "F:/Elaina",
            Some("turn_reject"),
            "Please fix the tests",
            None,
        )
        .unwrap();
        assert_eq!(approval["action_kind"], "start_session");

        // User rejects the start_session plan
        store::record_approval_decision_from(
            &tmp,
            "cs_reject_start",
            false,
            "start_session",
            "rejected",
        )
        .unwrap();

        let detail = store::get_session_from(&tmp, "cs_reject_start");
        let session = detail.session.unwrap();
        assert_eq!(session.status.as_str(), "cancelled");
        assert!(session.terminal_cause.is_some());
        let tc = session.terminal_cause.unwrap();
        assert_eq!(tc["kind"], "approval_rejected");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn dependency_install_approval_records_without_blocking_session() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_dep_approval_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // Create a running session
        let session_dir = tmp.join("cs_dep_install");
        fs::create_dir_all(session_dir.join("logs")).unwrap();
        fs::write(
            session_dir.join("session.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "schema_version": 1,
                "session_id": "cs_dep_install",
                "adapter": "codex",
                "status": "running",
                "workspace_root": "F:/Elaina",
                "updated_at": "2026-06-02T10:00:00Z"
            }))
            .unwrap(),
        )
        .unwrap();

        // Set a dependency_install pending approval
        store::set_pending_approval_from(
            &tmp,
            "cs_dep_install",
            serde_json::json!({
                "approval_id": "cs_dep_install:dep:001",
                "session_id": "cs_dep_install",
                "action_kind": "dependency_install",
                "summary": "Codex wants to: pip install pytest-cov",
                "context": {
                    "command": "pip install pytest-cov",
                    "reason": "Need coverage reporting"
                }
            }),
        )
        .unwrap();

        let detail = store::get_session_from(&tmp, "cs_dep_install");
        assert_eq!(detail.session.unwrap().status.as_str(), "waiting_approval");

        // Grant the dependency install approval
        store::record_approval_decision_from(
            &tmp,
            "cs_dep_install",
            true,
            "dependency_install",
            "confirmed",
        )
        .unwrap();

        let after = store::get_session_from(&tmp, "cs_dep_install");
        let s = after.session.unwrap();
        // dependency_install stays running (execution is deferred until adapter support)
        assert_eq!(s.status.as_str(), "running");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn dangerous_command_approval_records_without_blocking() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_danger_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let session_dir = tmp.join("cs_danger");
        fs::create_dir_all(session_dir.join("logs")).unwrap();
        fs::write(
            session_dir.join("session.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "schema_version": 1,
                "session_id": "cs_danger",
                "adapter": "claude_code",
                "status": "running",
                "workspace_root": "F:/Elaina",
                "updated_at": "2026-06-02T10:00:00Z"
            }))
            .unwrap(),
        )
        .unwrap();

        store::set_pending_approval_from(
            &tmp,
            "cs_danger",
            serde_json::json!({
                "approval_id": "cs_danger:danger:001",
                "session_id": "cs_danger",
                "action_kind": "dangerous_command",
                "summary": "Claude wants to: rm -rf node_modules",
                "context": {
                    "command": "rm -rf node_modules",
                    "reason": "Clean stale dependencies"
                }
            }),
        )
        .unwrap();

        // Grant the dangerous command
        store::record_approval_decision_from(
            &tmp,
            "cs_danger",
            true,
            "dangerous_command",
            "confirmed",
        )
        .unwrap();

        let after = store::get_session_from(&tmp, "cs_danger");
        assert_eq!(after.session.unwrap().status.as_str(), "running");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn merge_to_base_approval_transitions_to_finished() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_merge_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let session_dir = tmp.join("cs_merge");
        fs::create_dir_all(session_dir.join("logs")).unwrap();
        fs::write(
            session_dir.join("session.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "schema_version": 1,
                "session_id": "cs_merge",
                "adapter": "codex",
                "status": "waiting_approval",
                "workspace_root": "F:/Elaina",
                "worktree_path": "F:/Elaina/.elaina/worktree/cs_merge",
                "pending_approval": {
                    "approval_id": "cs_merge:merge:001",
                    "session_id": "cs_merge",
                    "action_kind": "merge_to_base",
                    "summary": "Merge session branch into main"
                },
                "updated_at": "2026-06-02T10:00:00Z"
            }))
            .unwrap(),
        )
        .unwrap();

        // Grant merge approval
        store::record_approval_decision_from(
            &tmp,
            "cs_merge",
            true,
            "merge_to_base",
            "confirmed",
        )
        .unwrap();

        let detail = store::get_session_from(&tmp, "cs_merge");
        let s = detail.session.unwrap();
        assert_eq!(s.status.as_str(), "finished");
        assert!(s.pending_approval.is_none());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn restart_recovery_reports_pid_based_cancellation_support() {
        let tmp = std::env::temp_dir().join(format!("elaina_ca_restart_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let session_dir = tmp.join("cs_with_pid");
        fs::create_dir_all(session_dir.join("logs")).unwrap();
        // Simulate a session that has a PID (was running) but the process is gone
        fs::write(
            session_dir.join("session.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "schema_version": 1,
                "session_id": "cs_with_pid",
                "adapter": "codex",
                "status": "running",
                "workspace_root": "F:/Elaina",
                "pid": 99999,
                "exit_code": null,
                "started_at": "2026-06-02T09:00:00Z",
                "updated_at": "2026-06-02T09:05:00Z",
                "last_heartbeat": "2026-06-02T09:05:00Z",
                "last_control_result": {
                    "kind": "delivered",
                    "action": "send_message",
                    "delivery": "local_cli_followup",
                    "control_pid": 99998,
                    "reattachable": false
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let detail = store::get_session_from(&tmp, "cs_with_pid");
        let session = detail.session.unwrap();
        assert_eq!(session.status.as_str(), "running");
        // pid lives in the raw session.json (adapter-owned field), not the typed DTO
        let raw: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(session_dir.join("session.json")).unwrap(),
        ).unwrap();
        assert_eq!(raw["pid"], 99999);

        // After a "restart", the stale PID is still recorded.
        // The restart recovery scan would detect this PID is dead and
        // transition the session to "failed" with a "lost_process" terminal cause.
        // This test verifies the data shape is correct for that scan.
        // The stored snapshot still has the control result metadata needed
        // for the restart recovery scan to determine reattachability.
        assert!(
            raw["last_control_result"]["reattachable"].as_bool()
                == Some(false)
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn all_store_approval_kinds_produce_correct_status_transitions() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_all_kinds_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // Test every approval kind's status transition in the store
        let test_cases = vec![
            ("commit", "finished"),
            ("push", "finished"),
            ("reset", "finished"),
            ("delete", "finished"),
            ("merge_to_base", "finished"),
            ("dependency_install", "running"),
            ("dangerous_command", "running"),
        ];

        for (idx, (action_kind, expected_status)) in test_cases.iter().enumerate() {
            let sid = format!("cs_all_kinds_{idx}");
            let sd = tmp.join(&sid);
            fs::create_dir_all(sd.join("logs")).unwrap();
            fs::write(
                sd.join("session.json"),
                serde_json::to_string_pretty(&serde_json::json!({
                    "schema_version": 1,
                    "session_id": &sid,
                    "adapter": "codex",
                    "status": "waiting_approval",
                    "workspace_root": "F:/Elaina",
                    "pending_approval": {
                        "approval_id": format!("{sid}:approval:001"),
                        "session_id": &sid,
                        "action_kind": action_kind,
                        "summary": format!("Approve {}", action_kind)
                    },
                    "updated_at": "2026-06-02T10:00:00Z"
                }))
                .unwrap(),
            )
            .unwrap();

            store::record_approval_decision_from(&tmp, &sid, true, action_kind, "confirmed")
                .unwrap();

            let detail = store::get_session_from(&tmp, &sid);
            let s = detail.session.unwrap();
            assert_eq!(
                s.status.as_str(),
                *expected_status,
                "action_kind={action_kind} should transition to {expected_status}"
            );
            assert!(s.pending_approval.is_none());
        }

        let _ = fs::remove_dir_all(&tmp);
    }
}
