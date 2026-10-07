//! Git for coding workers: owned worktrees, snapshots of a worker's work,
//! squash merges into a base branch and their removal. Every command trusts
//! exactly one directory and runs with hooks disabled. An area either
//! isolates Git from the user's global and system configuration (the Code
//! workspace) or uses it (the Coding Hub, so line endings, filters and the
//! user's identity apply as they would to the user's own Git).
use super::{
    installer::{bounded_command, bounded_output, essential_env},
    paths::external_path,
    platform::{isolated_git_environment, user_environment},
};
use anyhow::{anyhow, bail, Context, Result};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{io::AsyncReadExt, process::Command};

const GIT_TIMEOUT: Duration = Duration::from_secs(120);

/// Where an owner keeps its worktrees and its Git control files.
#[derive(Clone, Debug)]
pub struct GitArea {
    pub control: PathBuf,
    pub worktrees: PathBuf,
    /// Whether Git uses the user's global and system configuration.
    pub user_config: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prepared {
    pub source_root: PathBuf,
    pub worktree: PathBuf,
    pub base_commit: String,
    pub branch: String,
}

/// The author of the commits the hub writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitIdentity {
    pub name: String,
    pub email: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiffStat {
    pub files: u32,
    pub insertions: u32,
    pub deletions: u32,
}

/// A worktree's whole state as a commit object, without touching the
/// worker's index or branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    /// `None` when the worktree equals its base commit.
    pub commit: Option<String>,
    pub diff: DiffStat,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MergeOutcome {
    Merged {
        commit: String,
    },
    /// Nothing changed; the files both sides touched differently.
    Conflicts {
        files: Vec<String>,
    },
    /// The base branch already holds every change.
    NothingToMerge,
}

fn checked_id(id: &str) -> Result<()> {
    if id.is_empty()
        || id.len() > 128
        || id == "."
        || id == ".."
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        bail!("Invalid owned session identifier");
    }
    Ok(())
}

fn exact_git_directory(directory: &Path) -> Result<String> {
    let canonical = directory.canonicalize()?;
    if !canonical.is_dir() || canonical.file_name() == Some(OsStr::new("*")) {
        bail!("Git trust requires an exact directory without a wildcard final component");
    }
    let external = external_path(&canonical);
    let value = external
        .to_str()
        .context("Git trust requires a representable directory path")?;
    if value.chars().any(char::is_control) {
        bail!("Git trust directory cannot contain control characters");
    }
    Ok(value.to_owned())
}

/// A Git command in `directory`, trusting it alone, with hooks disabled.
fn git_command(area: &GitArea, directory: &Path) -> Result<Command> {
    let exact = exact_git_directory(directory)?;
    std::fs::create_dir_all(area.control.join("hooks"))?;
    let mut command = Command::new("git");
    command
        .arg("-c")
        .arg(format!(
            "core.hooksPath={}",
            external_path(&area.control.join("hooks")).display()
        ))
        .arg("-c")
        .arg(format!("safe.directory={exact}"))
        .arg("-C")
        .arg(&exact)
        .env_clear();
    if area.user_config {
        command
            .envs(user_environment())
            .env("GIT_TERMINAL_PROMPT", "0");
    } else {
        command
            .envs(essential_env(&area.control))
            .envs(isolated_git_environment(&area.control)?);
    }
    Ok(command)
}

pub async fn git(area: &GitArea, directory: &Path, args: &[&str]) -> Result<String> {
    bounded_command(git_command(area, directory)?.args(args), GIT_TIMEOUT).await
}

/// Runs a Git command that may exit nonzero; returns its exit code and output.
async fn git_status(mut command: Command, args: &[&str]) -> Result<(Option<i32>, String, String)> {
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let mut child = command.spawn()?;
    let mut stdout = child.stdout.take().unwrap().take(4 * 1024 * 1024);
    let mut stderr = child.stderr.take().unwrap().take(1024 * 1024);
    let run = async {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let (_, _, status) = tokio::try_join!(
            stdout.read_to_end(&mut out),
            stderr.read_to_end(&mut err),
            child.wait()
        )?;
        Ok::<_, std::io::Error>((
            status.code(),
            String::from_utf8_lossy(&out).into_owned(),
            String::from_utf8_lossy(&err).into_owned(),
        ))
    };
    tokio::time::timeout(GIT_TIMEOUT, run)
        .await
        .map_err(|_| anyhow!("Git timed out"))?
        .map_err(Into::into)
}

/// Adds a worktree on a new `branch` at the commit `base_ref` names.
pub async fn prepare(
    area: &GitArea,
    source: &str,
    id: &str,
    base_ref: Option<&str>,
    branch: &str,
) -> Result<Prepared> {
    checked_id(id)?;
    let source = Path::new(source);
    if !source.is_absolute() {
        bail!("Source repository must be an absolute path");
    }
    let source = source
        .canonicalize()
        .context("Source repository is unavailable")?;
    let actual = PathBuf::from(
        git(area, &source, &["rev-parse", "--show-toplevel"])
            .await?
            .trim(),
    )
    .canonicalize()?;
    if actual != source {
        bail!("Select the Git repository root rather than a nested directory");
    }
    let selected = base_ref.unwrap_or("HEAD");
    if selected.is_empty()
        || selected.len() > 256
        || selected.starts_with('-')
        || selected.chars().any(char::is_control)
    {
        bail!("Invalid Git base reference");
    }
    let expression = format!("{selected}^{{commit}}");
    let base_commit = git(
        area,
        &source,
        &["rev-parse", "--verify", "--end-of-options", &expression],
    )
    .await?
    .trim()
    .to_owned();
    if base_commit.len() != 40 && base_commit.len() != 64 {
        bail!("Git did not return a canonical base commit");
    }
    std::fs::create_dir_all(&area.worktrees)?;
    let worktree = area.worktrees.canonicalize()?.join(id);
    if worktree.exists() {
        bail!("Owned worktree already exists; it is preserved rather than replaced");
    }
    // Git errors leave any partial worktree untouched for explicit review.
    let mut command = git_command(area, &source)?;
    command
        .args(["worktree", "add", "-b"])
        .arg(branch)
        .arg(external_path(&worktree))
        .arg(&base_commit);
    bounded_command(&mut command, GIT_TIMEOUT)
        .await
        .context("Could not prepare an isolated Git worktree; the source checkout was not used")?;
    let worktree = worktree.canonicalize()?;
    let verified = PathBuf::from(
        git(area, &worktree, &["rev-parse", "--show-toplevel"])
            .await?
            .trim(),
    )
    .canonicalize()?;
    if verified != worktree
        || git(area, &worktree, &["rev-parse", "HEAD"]).await?.trim() != base_commit
    {
        bail!("Prepared worktree identity did not match the requested workspace");
    }
    Ok(Prepared {
        source_root: source,
        worktree,
        base_commit,
        branch: branch.to_owned(),
    })
}

/// Checks that a recorded worktree is still the exact owned checkout of its
/// repository and branch, descending from its base commit.
pub async fn verify(area: &GitArea, prepared: &Prepared) -> Result<()> {
    let source = prepared.source_root.canonicalize()?;
    let worktree = prepared.worktree.canonicalize()?;
    let owned = area.worktrees.canonicalize()?;
    if source == worktree || worktree.parent() != Some(owned.as_path()) {
        bail!("Recorded worktree is not an exact owned isolated worktree");
    }
    let id = worktree
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| anyhow!("Invalid worktree directory"))?;
    checked_id(id)?;
    let actual = PathBuf::from(
        git(area, &worktree, &["rev-parse", "--show-toplevel"])
            .await?
            .trim(),
    )
    .canonicalize()?;
    if actual != worktree {
        bail!("Worktree path resolved to another checkout");
    }
    let common = |directory: PathBuf| async move {
        PathBuf::from(
            git(
                area,
                &directory,
                &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            )
            .await?
            .trim(),
        )
        .canonicalize()
        .map_err(anyhow::Error::from)
    };
    if common(worktree.clone()).await? != common(source.clone()).await?
        || git(area, &worktree, &["symbolic-ref", "--short", "HEAD"])
            .await?
            .trim()
            != prepared.branch
    {
        bail!("Owned worktree no longer belongs to its recorded repository and branch; changes were preserved");
    }
    git(
        area,
        &worktree,
        &["merge-base", "--is-ancestor", &prepared.base_commit, "HEAD"],
    )
    .await
    .context("Worktree no longer descends from its recorded base commit")?;
    Ok(())
}

fn identity_env(command: &mut Command, identity: &GitIdentity) {
    for (role, value) in [("NAME", &identity.name), ("EMAIL", &identity.email)] {
        command.env(format!("GIT_AUTHOR_{role}"), value);
        command.env(format!("GIT_COMMITTER_{role}"), value);
    }
}

/// The user's Git identity in `source`, or the hub's own when none is set.
pub async fn user_identity(area: &GitArea, source: &Path) -> GitIdentity {
    let read = |key: &'static str| async move {
        git(area, source, &["config", "--get", key])
            .await
            .ok()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty() && !value.chars().any(char::is_control))
    };
    GitIdentity {
        name: read("user.name")
            .await
            .unwrap_or_else(|| "Stardust Coding Hub".into()),
        email: read("user.email")
            .await
            .unwrap_or_else(|| "coding-hub@stardust.invalid".into()),
    }
}

/// Writes the worktree's whole state into a commit object through a
/// temporary index: committed, uncommitted and untracked files, honoring
/// `.gitignore`. The worker's own index and branch stay untouched.
pub async fn snapshot(
    area: &GitArea,
    worktree: &Path,
    base_commit: &str,
    message: &str,
    identity: &GitIdentity,
) -> Result<Snapshot> {
    std::fs::create_dir_all(&area.control)?;
    let index = area
        .control
        .join(crate::interface::new_protocol_id("snapshot_index"));
    let result = async {
        let with_index = |args: &[&str]| indexed_git(area, worktree, &index, args);
        stage_everything(area, worktree, &index).await?;
        let tree = bounded_command(&mut with_index(&["write-tree"])?, GIT_TIMEOUT)
            .await?
            .trim()
            .to_owned();
        let numstat = bounded_command(
            &mut with_index(&["diff", "--cached", "--numstat", "--no-renames", base_commit])?,
            GIT_TIMEOUT,
        )
        .await?;
        let mut diff = DiffStat::default();
        for line in numstat.lines().filter(|line| !line.trim().is_empty()) {
            let mut parts = line.splitn(3, '\t');
            let added = parts.next().unwrap_or("-");
            let removed = parts.next().unwrap_or("-");
            diff.files += 1;
            diff.insertions += added.parse::<u32>().unwrap_or(0);
            diff.deletions += removed.parse::<u32>().unwrap_or(0);
        }
        let base_tree = git(
            area,
            worktree,
            &["rev-parse", &format!("{base_commit}^{{tree}}")],
        )
        .await?
        .trim()
        .to_owned();
        if tree == base_tree {
            return Ok(Snapshot { commit: None, diff });
        }
        let mut commit = git_command(area, worktree)?;
        commit.args(["commit-tree", &tree, "-p", "HEAD", "-m", message]);
        identity_env(&mut commit, identity);
        let commit = bounded_command(&mut commit, GIT_TIMEOUT)
            .await?
            .trim()
            .to_owned();
        Ok(Snapshot {
            commit: Some(commit),
            diff,
        })
    }
    .await;
    let _ = std::fs::remove_file(&index);
    result
}

/// A Git command in `worktree` that uses `index` instead of the worktree's own.
fn indexed_git(area: &GitArea, worktree: &Path, index: &Path, args: &[&str]) -> Result<Command> {
    let mut command = git_command(area, worktree)?;
    command
        .env("GIT_INDEX_FILE", external_path(index))
        .args(args);
    Ok(command)
}

/// Fills the temporary `index` with the worktree's whole state: committed,
/// uncommitted and untracked files, honoring `.gitignore`.
async fn stage_everything(area: &GitArea, worktree: &Path, index: &Path) -> Result<()> {
    bounded_command(&mut indexed_git(area, worktree, index, &["read-tree", "HEAD"])?, GIT_TIMEOUT).await?;
    bounded_command(&mut indexed_git(area, worktree, index, &["add", "-A"])?, GIT_TIMEOUT).await?;
    Ok(())
}

/// The worktree's whole state as a patch against `base_commit`, read through
/// a temporary index like `snapshot`; the worktree, its index and its branch
/// stay untouched. Text in other encodings is replaced lossily.
pub async fn patch(area: &GitArea, worktree: &Path, base_commit: &str) -> Result<String> {
    std::fs::create_dir_all(&area.control)?;
    let index = area
        .control
        .join(crate::interface::new_protocol_id("patch_index"));
    let result = async {
        stage_everything(area, worktree, &index).await?;
        let output = bounded_output(
            &mut indexed_git(
                area,
                worktree,
                &index,
                &[
                    "-c",
                    "core.quotepath=false",
                    "diff",
                    "--cached",
                    "--no-renames",
                    "--no-color",
                    "--no-ext-diff",
                    base_commit,
                ],
            )?,
            GIT_TIMEOUT,
        )
        .await?;
        Ok(String::from_utf8_lossy(&output).into_owned())
    }
    .await;
    let _ = std::fs::remove_file(&index);
    result
}

/// The checkout that has `branch` checked out, if any.
async fn checkout_of(area: &GitArea, source: &Path, branch: &str) -> Result<Option<PathBuf>> {
    let listing = git(area, source, &["worktree", "list", "--porcelain"]).await?;
    let wanted = format!("branch refs/heads/{branch}");
    let mut current: Option<PathBuf> = None;
    for line in listing.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            current = Some(PathBuf::from(path));
        } else if line == wanted {
            return Ok(current);
        }
    }
    Ok(None)
}

/// Squash-merges `snapshot` into `branch` of `source` as one commit. A
/// checked-out branch fast-forwards its checkout, which Git refuses when
/// local changes would be overwritten; nothing is stashed or reset.
pub async fn merge(
    area: &GitArea,
    source: &Path,
    branch: &str,
    snapshot: &str,
    message: &str,
    identity: &GitIdentity,
) -> Result<MergeOutcome> {
    let (code, _, _) = git_status(
        git_command(area, source)?,
        &["check-ref-format", "--branch", branch],
    )
    .await?;
    if code != Some(0) || branch.starts_with('-') {
        bail!("The task's base must be a branch to merge into");
    }
    let reference = format!("refs/heads/{branch}");
    let tip = git(
        area,
        source,
        &["rev-parse", "--verify", "--end-of-options", &reference],
    )
    .await
    .context("The base branch does not exist")?
    .trim()
    .to_owned();
    let (code, out, err) = git_status(
        git_command(area, source)?,
        &[
            "merge-tree",
            "--write-tree",
            "--name-only",
            "--no-messages",
            &tip,
            snapshot,
        ],
    )
    .await?;
    let mut lines = out.lines();
    let tree = lines.next().unwrap_or_default().trim().to_owned();
    match code {
        Some(0) => {}
        Some(1) => {
            return Ok(MergeOutcome::Conflicts {
                files: lines
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .map(str::to_owned)
                    .collect(),
            })
        }
        _ => bail!("Git could not compute the merge: {}", err.trim()),
    }
    let tip_tree = git(area, source, &["rev-parse", &format!("{tip}^{{tree}}")])
        .await?
        .trim()
        .to_owned();
    if tree == tip_tree {
        return Ok(MergeOutcome::NothingToMerge);
    }
    let mut commit = git_command(area, source)?;
    commit.args(["commit-tree", &tree, "-p", &tip, "-m", message]);
    identity_env(&mut commit, identity);
    let merged = bounded_command(&mut commit, GIT_TIMEOUT)
        .await?
        .trim()
        .to_owned();
    match checkout_of(area, source, branch).await? {
        Some(checkout) => {
            let (code, _, err) = git_status(
                git_command(area, &checkout)?,
                &["merge", "--ff-only", "--no-edit", &merged],
            )
            .await?;
            if code != Some(0) {
                bail!(
                    "The checkout of {branch} could not fast-forward; its local changes were kept: {}",
                    err.trim()
                );
            }
        }
        None => {
            git(area, source, &["update-ref", &reference, &merged, &tip])
                .await
                .context("The base branch moved; nothing was merged")?;
        }
    }
    Ok(MergeOutcome::Merged { commit: merged })
}

/// Removes an owned worktree and its branch, discarding their changes.
pub async fn remove(area: &GitArea, source: &Path, worktree: &Path, branch: &str) -> Result<()> {
    let owned = area.worktrees.canonicalize()?;
    let worktree = &worktree
        .canonicalize()
        .unwrap_or_else(|_| worktree.to_path_buf());
    if worktree.parent() != Some(owned.as_path()) {
        bail!("Only owned worktrees are removed");
    }
    if worktree.exists() {
        git(
            area,
            source,
            &[
                "worktree",
                "remove",
                "--force",
                "--force",
                &external_path(worktree).to_string_lossy(),
            ],
        )
        .await?;
    } else {
        git(area, source, &["worktree", "prune"]).await?;
    }
    let reference = format!("refs/heads/{branch}");
    if git(
        area,
        source,
        &["rev-parse", "--verify", "--quiet", &reference],
    )
    .await
    .is_ok()
    {
        git(area, source, &["branch", "-D", "--end-of-options", branch]).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
