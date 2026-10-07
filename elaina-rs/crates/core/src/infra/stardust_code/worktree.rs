//! The Code workspace's worktrees, through the worker Git helpers with an
//! isolated configuration, until the workspace is deleted in Workbench 0.6
//! step 5.
use crate::infra::hub_worker::worktree::{self as git, GitArea, Prepared};
pub(super) use crate::infra::hub_worker::worktree::{checked_id, scoped_git_environment};
use anyhow::{bail, Result};
use std::path::{Path, PathBuf};
use tokio::process::Command;

#[derive(Clone, Debug)]
pub(super) struct PreparedWorkspace {
    pub source_root: PathBuf,
    pub workspace_root: PathBuf,
    pub base_commit: String,
    pub branch: String,
}

fn area(root: &Path) -> GitArea {
    let base = root
        .join("Data")
        .join("Runtime")
        .join("Stardust")
        .join("code");
    GitArea {
        control: base.join("git-control"),
        worktrees: base.join("workspaces"),
        user_config: false,
    }
}

fn branch(id: &str) -> String {
    format!("codex/stardust-{id}")
}

pub(super) fn git_command(root: &Path, directory: &Path) -> Result<Command> {
    git::git_command(&area(root), directory)
}

pub(super) async fn prepare(
    root: &Path,
    source: &str,
    session_id: &str,
    base_ref: Option<&str>,
) -> Result<PreparedWorkspace> {
    let prepared = git::prepare(
        &area(root),
        source,
        session_id,
        base_ref,
        &branch(session_id),
    )
    .await?;
    Ok(PreparedWorkspace {
        source_root: prepared.source_root,
        workspace_root: prepared.worktree,
        base_commit: prepared.base_commit,
        branch: prepared.branch,
    })
}

pub(super) async fn verify(
    root: &Path,
    prepared: &crate::interface::stardust_code::CodePreparedWorkspace,
) -> Result<()> {
    let worktree = Path::new(&prepared.worktree_path).canonicalize()?;
    let id = worktree
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| anyhow::anyhow!("Invalid workspace directory"))?;
    if prepared.branch != branch(id) {
        bail!("Persisted worktree branch identity does not match its owned directory");
    }
    git::verify(
        &area(root),
        &Prepared {
            source_root: PathBuf::from(&prepared.source_root),
            worktree,
            base_commit: prepared.base_ref.clone(),
            branch: prepared.branch.clone(),
        },
    )
    .await
}
