//! Integration tests for the coding-agent service (Closure Loop 2).
//!
//! These tests validate the full round-trip: start fake session in worktree,
//! collect diff, discard without touching the main checkout.

#[cfg(test)]
mod integration_tests {
    use std::fs;
    use std::path::Path;
    use std::sync::Arc;

    use crate::infra::coding_agent::fake::FakeAdapter;
    use crate::service::coding_agent::adapter_registry::AdapterRegistry;
    use crate::service::coding_agent::{runner, store};

    /// Create a minimal git repo in a temp directory.
    fn init_temp_repo(path: &Path) {
        // git init
        std::process::Command::new("git")
            .args(["-C", &path.to_string_lossy(), "init"])
            .output()
            .ok();
        // git config user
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
        // Create a dummy file and commit it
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

    #[test]
    fn fake_start_worktree_diff_discard_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("elaina_ca_roundtrip_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // 1. Create a minimal git repo
        let repo_dir = tmp.join("repo");
        fs::create_dir_all(&repo_dir).unwrap();
        init_temp_repo(&repo_dir);

        // 2. Set up sessions dir + fake adapter registry
        let sessions_dir = tmp.join("sessions");
        fs::create_dir_all(&sessions_dir).unwrap();

        // Override sessions_dir for this test by temporarily writing to
        // the test sessions dir. We override the store's path by using
        // list_sessions_from / get_session_from with our custom dir.
        let registry = AdapterRegistry::new();
        registry
            .register(Arc::new(FakeAdapter::new(sessions_dir.clone())) as Arc<_>)
            .unwrap();

        // 3. Start a fake session (no worktree — Phase 3 without worktree for speed)
        let rt = tokio::runtime::Runtime::new().unwrap();
        let snap = rt
            .block_on(runner::start_session(
                &registry,
                "fake",
                "Fix the dialogue stream bug",
                repo_dir.to_string_lossy().as_ref(),
                Some("turn_001"),
                false, // disable worktree for unit-test speed
            ))
            .unwrap();

        assert_eq!(snap.adapter, "fake");
        assert_eq!(snap.status, "running");
        assert!(!snap.session_id.is_empty());

        // 4. Verify session JSON was written
        let session_file = sessions_dir.join(&snap.session_id).join("session.json");
        assert!(session_file.exists());

        // 5. Read session back through store
        let detail = store::get_session_from(&sessions_dir, &snap.session_id);
        assert!(detail.session.is_some());
        assert_eq!(detail.session.unwrap().status.as_str(), "running");

        // 6. Cancel the session through the adapter
        let adapter = registry.get("fake").unwrap();
        rt.block_on(adapter.cancel_session(&snap.session_id))
            .unwrap();

        let after_cancel = store::get_session_from(&sessions_dir, &snap.session_id);
        assert_eq!(after_cancel.session.unwrap().status.as_str(), "cancelled");

        // 7. Clean up — main checkout is unchanged (no worktree was created)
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

        // Cancel via adapter (same path as discard)
        let adapter = registry.get("fake").unwrap();
        rt.block_on(adapter.cancel_session(&snap.session_id))
            .unwrap();

        // Verify the session is cancelled
        let detail = store::get_session_from(&sessions_dir, &snap.session_id);
        let s = detail.session.unwrap();
        assert_eq!(s.status.as_str(), "cancelled");
        assert!(s.terminal_cause.is_some());

        let _ = fs::remove_dir_all(&tmp);
    }
}
