use super::installer::{bounded_command, essential_env};
use crate::infra::hub_worker::paths::external_path;
use anyhow::{bail, Context, Result};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::process::Command;

#[derive(Clone, Debug)]
pub(super) struct PreparedWorkspace {
    pub source_root: PathBuf,
    pub workspace_root: PathBuf,
    pub base_commit: String,
    pub branch: String,
}
pub(super) fn checked_id(id: &str) -> Result<()> {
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
pub(super) fn exact_git_directory(directory: &Path) -> Result<String> {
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

pub(super) fn isolated_git_environment(control: &Path) -> Result<BTreeMap<String, String>> {
    std::fs::create_dir_all(control)?;
    let empty = control.join("empty.gitconfig");
    std::fs::write(&empty, "")?;
    let empty = external_path(&empty).to_string_lossy().into_owned();
    Ok(BTreeMap::from([
        ("GIT_CONFIG_GLOBAL".into(), empty.clone()),
        ("GIT_CONFIG_SYSTEM".into(), empty),
        ("GIT_TERMINAL_PROMPT".into(), "0".into()),
    ]))
}

pub(super) fn scoped_git_environment(
    control: &Path,
    directory: &Path,
) -> Result<BTreeMap<String, String>> {
    let mut env = isolated_git_environment(control)?;
    env.insert("GIT_CONFIG_COUNT".into(), "1".into());
    env.insert("GIT_CONFIG_KEY_0".into(), "safe.directory".into());
    env.insert("GIT_CONFIG_VALUE_0".into(), exact_git_directory(directory)?);
    Ok(env)
}

pub(super) fn git_command(root: &Path, directory: &Path) -> Result<Command> {
    let exact = exact_git_directory(directory)?;
    let home = root.join("Data/Runtime/Stardust/code/git-control");
    std::fs::create_dir_all(home.join("hooks"))?;
    let mut command = Command::new("git");
    command
        .arg("-c")
        .arg(format!(
            "core.hooksPath={}",
            external_path(&home.join("hooks")).display()
        ))
        .arg("-c")
        .arg(format!("safe.directory={exact}"))
        .arg("-C")
        .arg(&exact)
        .env_clear()
        .envs(essential_env(&home))
        .envs(isolated_git_environment(&home)?);
    Ok(command)
}
async fn git(root: &Path, directory: &Path, args: &[&str]) -> Result<String> {
    bounded_command(
        git_command(root, directory)?.args(args),
        Duration::from_secs(60),
    )
    .await
}
pub(super) async fn prepare(
    root: &Path,
    source: &str,
    session_id: &str,
    base_ref: Option<&str>,
) -> Result<PreparedWorkspace> {
    checked_id(session_id)?;
    let source = Path::new(source);
    if !source.is_absolute() {
        bail!("Source repository must be an absolute path");
    }
    let source = source
        .canonicalize()
        .context("Source repository is unavailable")?;
    let actual = PathBuf::from(
        git(root, &source, &["rev-parse", "--show-toplevel"])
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
        root,
        &source,
        &["rev-parse", "--verify", "--end-of-options", &expression],
    )
    .await?
    .trim()
    .to_owned();
    if base_commit.len() != 40 && base_commit.len() != 64 {
        bail!("Git did not return a canonical base commit");
    }
    let parent = root.join("Data/Runtime/Stardust/code/workspaces");
    std::fs::create_dir_all(&parent)?;
    let workspace_root = parent.canonicalize()?.join(session_id);
    let branch = format!("codex/stardust-{session_id}");
    if workspace_root.exists() {
        bail!("Owned workspace already exists; it is preserved rather than replaced");
    }
    // Git errors leave any partial worktree untouched for explicit review.
    let mut command = git_command(root, &source)?;
    command
        .args(["worktree", "add", "-b"])
        .arg(&branch)
        .arg(external_path(&workspace_root))
        .arg(&base_commit);
    bounded_command(&mut command, Duration::from_secs(60))
        .await
        .context("Could not prepare an isolated Git worktree; the source checkout was not used")?;
    let workspace_root = workspace_root.canonicalize()?;
    let verified = PathBuf::from(
        git(root, &workspace_root, &["rev-parse", "--show-toplevel"])
            .await?
            .trim(),
    )
    .canonicalize()?;
    if verified != workspace_root
        || git(root, &workspace_root, &["rev-parse", "HEAD"])
            .await?
            .trim()
            != base_commit
    {
        bail!("Prepared worktree identity did not match the requested workspace");
    }
    Ok(PreparedWorkspace {
        source_root: source,
        workspace_root,
        base_commit,
        branch,
    })
}
pub(super) async fn verify(
    root: &Path,
    prepared: &crate::interface::stardust_code::CodePreparedWorkspace,
) -> Result<()> {
    let source = Path::new(&prepared.source_root).canonicalize()?;
    let workspace = Path::new(&prepared.worktree_path).canonicalize()?;
    let owned = root
        .join("Data/Runtime/Stardust/code/workspaces")
        .canonicalize()?;
    if source == workspace
        || !workspace.starts_with(&owned)
        || workspace.parent() != Some(owned.as_path())
    {
        bail!("Persisted coding workspace is not an exact owned isolated worktree");
    }
    let id = workspace
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| anyhow::anyhow!("Invalid workspace directory"))?;
    checked_id(id)?;
    if prepared.branch != format!("codex/stardust-{id}") {
        bail!("Persisted worktree branch identity does not match its owned directory");
    }
    let actual = PathBuf::from(
        git(root, &workspace, &["rev-parse", "--show-toplevel"])
            .await?
            .trim(),
    )
    .canonicalize()?;
    if actual != workspace {
        bail!("Worktree path resolved to another checkout");
    }
    let source_common = PathBuf::from(
        git(
            root,
            &source,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )
        .await?
        .trim(),
    )
    .canonicalize()?;
    let common = PathBuf::from(
        git(
            root,
            &workspace,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )
        .await?
        .trim(),
    )
    .canonicalize()?;
    if common != source_common
        || git(root, &workspace, &["symbolic-ref", "--short", "HEAD"])
            .await?
            .trim()
            != prepared.branch
    {
        bail!("Owned worktree no longer belongs to its recorded repository/branch; changes were preserved");
    }
    git(
        root,
        &workspace,
        &["merge-base", "--is-ancestor", &prepared.base_ref, "HEAD"],
    )
    .await
    .context("Worktree no longer descends from its recorded base commit")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let root =
                std::env::temp_dir().join(crate::interface::new_protocol_id("owned_git_scope"));
            std::fs::create_dir_all(&root).unwrap();
            Self(root.canonicalize().unwrap())
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn display_paths_cannot_be_ids() {
        for id in ["../source", ".", "x/y", "x\\y", ""] {
            assert!(checked_id(id).is_err())
        }
        assert!(checked_id("code_session_123").is_ok());
    }

    #[test]
    fn git_scope_is_canonical_exact_and_never_a_parent_or_wildcard() {
        let fixture = Fixture::new();
        let directory = fixture.0.join("selected");
        std::fs::create_dir_all(&directory).unwrap();
        let exact = exact_git_directory(&directory).unwrap();
        let command = git_command(&fixture.0, &directory).unwrap();
        let args: Vec<_> = command.as_std().get_args().collect();
        assert_eq!(args[2], "-c");
        assert_eq!(args[3], OsStr::new(&format!("safe.directory={exact}")));
        assert_eq!(args[4], "-C");
        assert_eq!(args[5], OsStr::new(&exact));
        let env = scoped_git_environment(&fixture.0.join("native-control"), &directory).unwrap();
        assert_eq!(env["GIT_CONFIG_COUNT"], "1");
        assert_eq!(env["GIT_CONFIG_KEY_0"], "safe.directory");
        assert_eq!(env["GIT_CONFIG_VALUE_0"], exact);
        assert_eq!(env.len(), 6);
        assert_eq!(env["GIT_CONFIG_GLOBAL"], env["GIT_CONFIG_SYSTEM"]);
        assert!(std::fs::read(&env["GIT_CONFIG_GLOBAL"]).unwrap().is_empty());
        assert_ne!(
            env["GIT_CONFIG_VALUE_0"],
            exact_git_directory(&fixture.0).unwrap()
        );
        #[cfg(unix)]
        {
            let wildcard = fixture.0.join("*");
            std::fs::create_dir(&wildcard).unwrap();
            assert!(exact_git_directory(&wildcard).is_err());
            assert!(git_command(&fixture.0, &wildcard).is_err());
            assert!(scoped_git_environment(&fixture.0, &wildcard).is_err());
        }
    }

    #[tokio::test]
    async fn real_git_prepares_verifies_and_uses_only_the_owned_native_scope() {
        let fixture = Fixture::new();
        let source = fixture.0.join("selected-source");
        std::fs::create_dir_all(&source).unwrap();
        git(&fixture.0, &source, &["init", "--quiet"])
            .await
            .unwrap();
        std::fs::write(source.join("tracked.txt"), "committed base\n").unwrap();
        git(&fixture.0, &source, &["add", "tracked.txt"])
            .await
            .unwrap();
        git(
            &fixture.0,
            &source,
            &[
                "-c",
                "user.name=Owned Git fixture",
                "-c",
                "user.email=owned@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--quiet",
                "-m",
                "owned base",
            ],
        )
        .await
        .unwrap();
        std::fs::write(source.join("tracked.txt"), "preserved source draft\n").unwrap();
        let prepared = prepare(
            &fixture.0,
            source.to_str().unwrap(),
            "exact_owned_workspace",
            Some("HEAD"),
        )
        .await
        .unwrap();
        assert_ne!(prepared.source_root, prepared.workspace_root);
        assert_eq!(
            std::fs::read_to_string(source.join("tracked.txt")).unwrap(),
            "preserved source draft\n"
        );
        assert_eq!(
            std::fs::read_to_string(prepared.workspace_root.join("tracked.txt")).unwrap(),
            "committed base\n"
        );
        let record = crate::interface::stardust_code::CodePreparedWorkspace {
            source_root: prepared.source_root.to_str().unwrap().into(),
            worktree_path: prepared.workspace_root.to_str().unwrap().into(),
            branch: prepared.branch,
            base_ref: prepared.base_commit.clone(),
        };
        verify(&fixture.0, &record).await.unwrap();
        let control = fixture.0.join("native-control");
        let native_env = scoped_git_environment(&control, &prepared.workspace_root).unwrap();
        let mut native = Command::new("git");
        native
            .arg("-C")
            .arg(external_path(&prepared.workspace_root))
            .args(["rev-parse", "HEAD"])
            .env_clear()
            .envs(essential_env(&control))
            .envs(&native_env);
        assert_eq!(
            bounded_command(&mut native, Duration::from_secs(20))
                .await
                .unwrap()
                .trim(),
            prepared.base_commit
        );
        let mut forged = record;
        forged.worktree_path = forged.source_root.clone();
        assert!(verify(&fixture.0, &forged).await.is_err());
    }
}
