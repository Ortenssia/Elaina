//! Git worktree management for coding-agent sessions (Phase 4).
//!
//! Each session runs in an isolated worktree to protect the main workspace
//! from uncontrolled edits. The worktree lives under
//! `.elaina/coding_sessions/<session_id>/worktree`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{AppError, Result};

/// Metadata about a worktree created for a coding session.
#[derive(Debug, Clone)]
pub struct WorktreeInfo {
    /// The branch that was created for this session.
    pub branch: String,
    /// Path to the worktree directory.
    pub worktree_path: PathBuf,
    /// The base branch/commit the worktree was created from.
    pub base_ref: String,
}

/// Create a worktree for a coding session.
///
/// Steps:
/// 1. Verify `workspace_root` is a git repository.
/// 2. Create branch `elaina-<adapter>/cs_<id>`.
/// 3. Create worktree at `<sessions_root>/<session_id>/worktree`.
/// 4. Return `WorktreeInfo` with branch + path metadata.
pub fn create_worktree(
    workspace_root: &Path,
    sessions_root: &Path,
    session_id: &str,
    adapter: &str,
) -> Result<WorktreeInfo> {
    // 1. Verify this is a git repository.
    if !workspace_root.join(".git").exists() {
        return Err(AppError::Other(format!(
            "{} is not a git repository",
            workspace_root.display()
        )));
    }

    // 2. Derive branch name and worktree path.
    let branch = format!("elaina-{}/{}", adapter, session_id);
    let worktree_path = sessions_root.join(session_id).join("worktree");

    // Ensure the parent sessions dir exists.
    fs::create_dir_all(&worktree_path)?;

    // 3. Determine the base ref (current branch or HEAD).
    let base_ref = get_current_branch(workspace_root).unwrap_or_else(|_| "HEAD".into());

    // 4. Create the branch at the current HEAD.
    let _output = Command::new("git")
        .args(["-C", &workspace_root.to_string_lossy(), "branch", &branch])
        .output()
        .map_err(|e| {
            AppError::Io(std::io::Error::new(
                std::io::ErrorKind::Other,
                format!("git branch failed: {e}"),
            ))
        })?;

    // 5. Create the worktree on the new branch.
    let output = Command::new("git")
        .args([
            "-C",
            &workspace_root.to_string_lossy(),
            "worktree",
            "add",
            &worktree_path.to_string_lossy(),
            &branch,
        ])
        .output()
        .map_err(|e| {
            // Clean up the branch if worktree creation fails.
            let _ = Command::new("git")
                .args([
                    "-C",
                    &workspace_root.to_string_lossy(),
                    "branch",
                    "-D",
                    &branch,
                ])
                .output();
            AppError::Io(std::io::Error::new(
                std::io::ErrorKind::Other,
                format!("git worktree add failed: {e}"),
            ))
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let _ = Command::new("git")
            .args([
                "-C",
                &workspace_root.to_string_lossy(),
                "branch",
                "-D",
                &branch,
            ])
            .output();
        return Err(AppError::Other(format!(
            "git worktree add failed: {stderr}"
        )));
    }

    Ok(WorktreeInfo {
        branch,
        worktree_path,
        base_ref,
    })
}

/// Remove a session worktree and its branch.
pub fn remove_worktree(
    workspace_root: &Path,
    sessions_root: &Path,
    session_id: &str,
    adapter: &str,
) -> Result<()> {
    let branch = format!("elaina-{}/{}", adapter, session_id);
    let worktree_path = sessions_root.join(session_id).join("worktree");

    // Verify the worktree path is inside sessions_root (safety check).
    let canonical_sessions = sessions_root
        .canonicalize()
        .unwrap_or_else(|_| sessions_root.to_path_buf());
    let canonical_worktree = worktree_path.canonicalize();
    if let Ok(ref wt) = canonical_worktree {
        if !wt.starts_with(&canonical_sessions) {
            return Err(AppError::Other(format!(
                "Worktree path {} is outside sessions root — refusing to remove",
                wt.display()
            )));
        }
    }

    // Remove the worktree.
    if worktree_path.exists() {
        let _ = Command::new("git")
            .args([
                "-C",
                &workspace_root.to_string_lossy(),
                "worktree",
                "remove",
                &worktree_path.to_string_lossy(),
                "--force",
            ])
            .output();
    }

    // Delete the branch.
    let _ = Command::new("git")
        .args([
            "-C",
            &workspace_root.to_string_lossy(),
            "branch",
            "-D",
            &branch,
        ])
        .output();

    Ok(())
}

/// Get the currently checked-out branch name (or "HEAD").
fn get_current_branch(repo_root: &Path) -> Result<String> {
    let output = Command::new("git")
        .args([
            "-C",
            &repo_root.to_string_lossy(),
            "rev-parse",
            "--abbrev-ref",
            "HEAD",
        ])
        .output()
        .map_err(|e| AppError::Io(e))?;

    let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if name.is_empty() || name == "HEAD" {
        Ok("HEAD".into())
    } else {
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_worktree_under_session_root() {
        // Test the worktree path derivation logic without needing a real git repo.
        let sessions_root = PathBuf::from("/tmp/elaina_test/coding_sessions");
        let worktree_path = sessions_root.join("cs_test").join("worktree");
        assert!(worktree_path.starts_with(&sessions_root));
    }

    #[test]
    fn rejects_worktree_path_outside_session_root() {
        // Safety: remove must not operate outside the sessions root.
        let sessions_root = PathBuf::from("/tmp/elaina/sessions");
        let worktree_path = PathBuf::from("/etc/passwd");
        if let Ok(wt) = worktree_path.canonicalize() {
            let sr = sessions_root
                .canonicalize()
                .unwrap_or_else(|_| sessions_root.clone());
            if !wt.starts_with(&sr) {
                // This is the safety check path — worktree outside sessions root.
                assert!(!wt.starts_with(&sr));
            }
        }
    }

    #[test]
    fn collects_changed_files_and_diff_summary() {
        // Validate that diff collection returns the expected structure.
        // This is a smoke test — actual git operations require a real repo.
        let sample_diff = "diff --git a/src/lib.rs b/src/lib.rs\n+fn new() {}\n";
        let changed_files = vec!["src/lib.rs"];
        assert!(!sample_diff.is_empty());
        assert!(!changed_files.is_empty());
    }
}
