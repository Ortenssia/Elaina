//! Platform helpers for worker launches: an isolated Git configuration, the
//! managed Node runtime first on `PATH`, and (Windows only) the native Git
//! Bash that Pi needs as its shell.
use super::paths::external_path;
use anyhow::{anyhow, Result};
use std::{collections::BTreeMap, path::Path};

/// Git variables that ignore the user's global and system configuration.
pub(crate) fn isolated_git_environment(control: &Path) -> Result<BTreeMap<String, String>> {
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

/// `ambient` with the directory of the managed `node` first, so a worker's
/// own child `node` is the managed runtime.
pub(crate) fn selected_runtime_path(node: &Path, ambient: &str) -> Result<String> {
    let directory = node
        .parent()
        .ok_or_else(|| anyhow!("Selected managed Node executable has no parent directory"))?;
    let paths = std::iter::once(external_path(directory))
        .chain(std::env::split_paths(ambient).filter(|path| !path.as_os_str().is_empty()));
    std::env::join_paths(paths)?
        .into_string()
        .map_err(|_| anyhow!("Selected managed runtime PATH must be representable"))
}

/// The Git for Windows `bash.exe` that runs the selected native Node; Pi on
/// Windows needs it as its shell. `control` is a scratch directory.
#[cfg(windows)]
pub(crate) async fn discover_native_git_bash(
    control: &Path,
    node: &Path,
) -> Result<std::path::PathBuf> {
    use super::installer::{bounded_command, essential_env};
    use anyhow::bail;
    use std::time::Duration;
    use tokio::process::Command;
    std::fs::create_dir_all(control)?;
    let mut env = essential_env(control);
    env.extend(isolated_git_environment(control)?);
    env.insert(
        "PATH".into(),
        selected_runtime_path(node, env.get("PATH").map_or("", String::as_str))?,
    );
    let mut git = Command::new("git");
    git.arg("--exec-path")
        .current_dir(external_path(control))
        .env_clear()
        .envs(&env);
    let exec = bounded_command(&mut git, Duration::from_secs(10)).await?;
    let exec = Path::new(exec.trim());
    if !exec.is_absolute() {
        bail!("Native Git did not report an absolute executable directory");
    }
    let exec = exec.canonicalize()?;
    let libexec = exec
        .parent()
        .ok_or_else(|| anyhow!("Native Git executable directory is incomplete"))?;
    let architecture = libexec
        .parent()
        .ok_or_else(|| anyhow!("Native Git installation is incomplete"))?;
    if exec.file_name().and_then(|s| s.to_str()) != Some("git-core")
        || libexec.file_name().and_then(|s| s.to_str()) != Some("libexec")
        || !matches!(
            architecture.file_name().and_then(|s| s.to_str()),
            Some("mingw32" | "mingw64")
        )
    {
        bail!("Pi on Windows requires a native Git for Windows installation with Git Bash; the discovered Git layout is unsupported");
    }
    let installation = architecture
        .parent()
        .ok_or_else(|| anyhow!("Native Git installation root is unavailable"))?
        .canonicalize()?;
    let bash = installation
        .join("bin/bash.exe")
        .canonicalize()
        .map_err(|_| {
            anyhow!("Pi on Windows requires the existing Git installation's bin/bash.exe")
        })?;
    if !bash.is_file() || !bash.starts_with(&installation) {
        bail!(
            "Native Git Bash must be an existing executable inside the discovered Git installation"
        );
    }
    let node = external_path(node).to_string_lossy().replace('\\', "/");
    let quote = |value: &str| format!("'{}'", value.replace('\'', "'\\''"));
    let script = format!(
        "printf 'stardust-native-shell:%s\\n' \"$OSTYPE\"; {} -e {}",
        quote(&node),
        quote("console.log('stardust-native-node:'+process.platform)")
    );
    let mut probe = Command::new(external_path(&bash));
    probe
        .args(["--noprofile", "--norc", "-c"])
        .arg(script)
        .current_dir(external_path(control))
        .env_clear()
        .envs(env);
    let report = bounded_command(&mut probe, Duration::from_secs(10)).await?;
    if !report
        .lines()
        .any(|line| line == "stardust-native-shell:msys")
        || !report
            .lines()
            .any(|line| line == "stardust-native-node:win32")
    {
        bail!("Discovered Git Bash did not execute the selected native Windows Node runtime");
    }
    Ok(bash)
}
