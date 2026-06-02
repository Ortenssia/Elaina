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
/// Covers staged changes, unstaged changes, and untracked files.
/// Returns an empty summary (not an error) if the worktree does not exist
/// or is not a git repo.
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

    // Collect changed files (staged + unstaged + untracked).
    // Errors from any single git command are logged but do not block
    // the diff — individual failures produce empty partial results while
    // the overall diff may still have useful data from other commands.
    let changed_files = collect_changed_files(worktree_path);

    // Collect diff from both staged and working-tree changes.
    let mut diff_text = collect_diff_text(worktree_path)?;
    let cached_diff = collect_cached_diff_text(worktree_path)?;
    if !cached_diff.is_empty() {
        if !diff_text.is_empty() {
            diff_text.push('\n');
        }
        diff_text.push_str(&cached_diff);
    }
    // Truncate to MAX_DIFF_BYTES by actual byte count, not char count.
    let diff_truncated = diff_text.len() > MAX_DIFF_BYTES;
    if diff_truncated {
        let mut byte_count = 0usize;
        diff_text = diff_text
            .chars()
            .take_while(|ch| {
                byte_count += ch.len_utf8();
                byte_count <= MAX_DIFF_BYTES
            })
            .collect::<String>();
    }

    // Collect shortstat (staged + unstaged combined).
    let shortstat = collect_shortstat(worktree_path);

    Ok(DiffSummary {
        file_count: changed_files.len(),
        changed_files,
        diff_text,
        diff_truncated,
        shortstat,
    })
}

/// Collect files that are changed (unstaged + staged + untracked).
///
/// Individual git command failures are logged but do not fail the
/// overall collection; other commands may still return useful data.
fn collect_changed_files(repo_root: &Path) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    let repo = repo_root.to_string_lossy();

    // Unstaged changes
    match Command::new("git")
        .args(["-C", &repo, "diff", "--name-only", "HEAD"])
        .output()
    {
        Ok(output) => {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                if !line.is_empty() {
                    all.push(line.to_string());
                }
            }
        }
        Err(e) => tracing::warn!("git diff --name-only failed for {repo}: {e}"),
    }

    // Staged changes
    match Command::new("git")
        .args(["-C", &repo, "diff", "--cached", "--name-only", "HEAD"])
        .output()
    {
        Ok(output) => {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                if !line.is_empty() {
                    all.push(line.to_string());
                }
            }
        }
        Err(e) => tracing::warn!("git diff --cached --name-only failed for {repo}: {e}"),
    }

    // Untracked files
    match Command::new("git")
        .args(["-C", &repo, "ls-files", "--others", "--exclude-standard"])
        .output()
    {
        Ok(output) => {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                if !line.is_empty() {
                    all.push(line.to_string());
                }
            }
        }
        Err(e) => tracing::warn!("git ls-files failed for {repo}: {e}"),
    }

    all.sort();
    all.dedup();
    all
}

/// Collect the unified diff of unstaged working-tree changes.
fn collect_diff_text(repo_root: &Path) -> Result<String> {
    let output = Command::new("git")
        .args(["-C", &repo_root.to_string_lossy(), "diff", "HEAD"])
        .output()
        .map_err(|e| crate::AppError::Io(e))?;

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Collect the unified diff of staged (cached) changes.
fn collect_cached_diff_text(repo_root: &Path) -> Result<String> {
    let output = Command::new("git")
        .args([
            "-C",
            &repo_root.to_string_lossy(),
            "diff",
            "--cached",
            "HEAD",
        ])
        .output()
        .map_err(|e| crate::AppError::Io(e))?;

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Collect shortstat from staged + unstaged changes.
///
/// Individual git command failures are logged but do not fail the
/// overall collection.
fn collect_shortstat(repo_root: &Path) -> Option<String> {
    let repo = repo_root.to_string_lossy();
    let mut parts: Vec<String> = Vec::new();

    // Unstaged shortstat
    match Command::new("git")
        .args(["-C", &repo, "diff", "--shortstat", "HEAD"])
        .output()
    {
        Ok(output) => {
            let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !s.is_empty() {
                parts.push(format!("unstaged: {s}"));
            }
        }
        Err(e) => tracing::warn!("git diff --shortstat failed for {repo}: {e}"),
    }

    // Staged shortstat
    match Command::new("git")
        .args(["-C", &repo, "diff", "--cached", "--shortstat", "HEAD"])
        .output()
    {
        Ok(output) => {
            let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !s.is_empty() {
                parts.push(format!("staged: {s}"));
            }
        }
        Err(e) => tracing::warn!("git diff --cached --shortstat failed for {repo}: {e}"),
    }

    if parts.is_empty() {
        None
    } else {
        Some(parts.join("; "))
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
