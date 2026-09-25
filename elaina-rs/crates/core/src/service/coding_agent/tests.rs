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

    // ── new: full worktree + diff + approve/discard integration ─────────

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

}
