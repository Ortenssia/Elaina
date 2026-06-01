//! Diff and changed-file collection for coding-agent sessions (Phase 4).

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::Result;

/// Summary of changes made during a coding session.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DiffSummary {
    /// Absolute paths of changed files (relative to worktree root).
    pub changed_files: Vec<String>,
    /// Unified diff (bounded to avoid overwhelming the UI).
    pub diff_text: String,
    /// Whether the diff was truncated.
    pub diff_truncated: bool,
    /// Number of files changed.
    pub file_count: usize,
    /// Lines added / removed (--shortstat).
    #[serde(default)]
    pub shortstat: Option<String>,
}

/// Maximum bytes of diff text before truncation.
const MAX_DIFF_BYTES: usize = 128 * 1024; // 128 KB

/// Collect a diff summary from a worktree.
///
/// Returns `None` if the worktree does not exist or is not a git repo.
pub fn collect_diff(worktree_path: &Path) -> Result<DiffSummary> {
    if !worktree_path.exists() {
        return Ok(DiffSummary {
            changed_files: Vec::new(),
            diff_text: String::new(),
            diff_truncated: false,
            file_count: 0,
            shortstat: None,
        });
    }

    let git_dir = worktree_path.join(".git");
    if !git_dir.exists() {
        return Ok(DiffSummary {
            changed_files: Vec::new(),
            diff_text: String::new(),
            diff_truncated: false,
            file_count: 0,
            shortstat: None,
        });
    }

    // Collect changed files.
    let changed_files = collect_changed_files(worktree_path)?;

    // Collect diff.
    let mut diff_text = collect_diff_text(worktree_path)?;
    let diff_truncated = diff_text.len() > MAX_DIFF_BYTES;
    if diff_truncated {
        diff_text = diff_text.chars().take(MAX_DIFF_BYTES).collect();
    }

    // Collect shortstat.
    let shortstat = collect_shortstat(worktree_path)?;

    Ok(DiffSummary {
        file_count: changed_files.len(),
        changed_files,
        diff_text,
        diff_truncated,
        shortstat,
    })
}

/// List files changed in the worktree compared to its base.
fn collect_changed_files(repo_root: &Path) -> Result<Vec<String>> {
    let output = Command::new("git")
        .args([
            "-C",
            &repo_root.to_string_lossy(),
            "diff",
            "--name-only",
            "HEAD",
        ])
        .output()
        .map_err(|e| crate::AppError::Io(e))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let files: Vec<String> = stdout
        .lines()
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect();

    // Also include untracked files.
    let untracked_output = Command::new("git")
        .args([
            "-C",
            &repo_root.to_string_lossy(),
            "ls-files",
            "--others",
            "--exclude-standard",
        ])
        .output()
        .map_err(|e| crate::AppError::Io(e))?;
    let untracked = String::from_utf8_lossy(&untracked_output.stdout);
    let mut all_files = files;
    for f in untracked.lines().filter(|l| !l.is_empty()) {
        all_files.push(f.into());
    }
    all_files.sort();
    all_files.dedup();

    Ok(all_files)
}

/// Collect the unified diff.
fn collect_diff_text(repo_root: &Path) -> Result<String> {
    let output = Command::new("git")
        .args(["-C", &repo_root.to_string_lossy(), "diff", "HEAD"])
        .output()
        .map_err(|e| crate::AppError::Io(e))?;

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Collect shortstat.
fn collect_shortstat(repo_root: &Path) -> Result<Option<String>> {
    let output = Command::new("git")
        .args(["-C", &repo_root.to_string_lossy(), "diff", "--shortstat", "HEAD"])
        .output()
        .map_err(|e| crate::AppError::Io(e))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if stdout.is_empty() {
        Ok(None)
    } else {
        Ok(Some(stdout))
    }
}

/// Read collected artifacts from the session artifacts directory.
pub fn collect_artifacts(sessions_root: &Path, session_id: &str) -> Vec<String> {
    let artifacts_dir = sessions_root.join(session_id).join("artifacts");
    if !artifacts_dir.exists() {
        return Vec::new();
    }
    let mut artifacts = Vec::new();
    if let Ok(entries) = fs::read_dir(&artifacts_dir) {
        for entry in entries.flatten() {
            if entry.path().is_file() {
                artifacts.push(entry.file_name().to_string_lossy().to_string());
            }
        }
    }
    artifacts.sort();
    artifacts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_summary_defaults_are_empty() {
        let summary = DiffSummary {
            changed_files: vec![],
            diff_text: String::new(),
            diff_truncated: false,
            file_count: 0,
            shortstat: None,
        };
        assert_eq!(summary.file_count, 0);
        assert!(!summary.diff_truncated);
    }

    #[test]
    fn collect_diff_returns_empty_for_nonexistent_path() {
        let result = collect_diff(Path::new("/nonexistent/path")).unwrap();
        assert!(result.changed_files.is_empty());
        assert!(result.diff_text.is_empty());
    }

    #[test]
    fn collect_artifacts_returns_empty_for_nonexistent_dir() {
        let arts = collect_artifacts(Path::new("/nonexistent/path"), "cs_test");
        assert!(arts.is_empty());
    }
}
