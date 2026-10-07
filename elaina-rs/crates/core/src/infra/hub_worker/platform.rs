//! Platform helpers for workers and the hub: the environments they get, an
//! isolated Git configuration, the managed Node runtime first on `PATH`, the
//! shell acceptance commands run in, and (Windows only) the native Git Bash
//! that Pi needs as its shell.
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

/// Variables every worker and hub command gets from the process environment.
pub const BASE_VARIABLES: [&str; 14] = [
    "PATH",
    "SystemRoot",
    "SYSTEMROOT",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
    "TEMP",
    "TMP",
    "TMPDIR",
    "LANG",
    "LC_ALL",
    "TZ",
    "TERM",
    "COLORTERM",
];
/// Where the user's tools find their configuration.
pub const HOME_VARIABLES: [&str; 10] = [
    "HOME",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "XDG_STATE_HOME",
];

/// The named variables that are set in this process.
pub fn variables(names: &[&str]) -> BTreeMap<String, String> {
    names
        .iter()
        .filter_map(|name| {
            std::env::var(name)
                .ok()
                .map(|value| ((*name).to_owned(), value))
        })
        .collect()
}

/// The user's environment without credentials: base variables and the home
/// and configuration directories.
pub fn user_environment() -> BTreeMap<String, String> {
    let mut env = variables(&BASE_VARIABLES);
    env.extend(variables(&HOME_VARIABLES));
    env
}

/// How a shell command line ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellOutcome {
    /// `None` when the command timed out or was killed by a signal.
    pub exit_code: Option<i32>,
    /// The tail of standard output, then standard error, within the limit.
    pub output: String,
    pub duration_ms: u64,
    pub timed_out: bool,
}

/// Keeps the last `limit` bytes of a stream.
async fn tail(mut reader: impl tokio::io::AsyncRead + Unpin, limit: usize) -> Vec<u8> {
    use tokio::io::AsyncReadExt;
    let mut kept = Vec::new();
    let mut chunk = [0u8; 8192];
    while let Ok(count) = reader.read(&mut chunk).await {
        if count == 0 {
            break;
        }
        kept.extend_from_slice(&chunk[..count]);
        if kept.len() > limit * 2 {
            kept.drain(..kept.len() - limit);
        }
    }
    if kept.len() > limit {
        kept.drain(..kept.len() - limit);
    }
    kept
}

/// Runs one command line through the platform shell (`cmd /d /s /c` on
/// Windows, `/bin/sh -c` elsewhere) in `cwd`, killing its whole process
/// tree at `timeout`.
pub async fn run_shell_line(
    line: &str,
    cwd: &Path,
    env: &BTreeMap<String, String>,
    timeout: std::time::Duration,
    limit: usize,
) -> Result<ShellOutcome> {
    use std::process::Stdio;
    use tokio::process::Command;
    if line.trim().is_empty() || line.chars().any(|c| c.is_control() && c != '\t') {
        anyhow::bail!("A command line is one nonempty line");
    }
    #[cfg(windows)]
    let mut command = {
        let shell = env
            .get("COMSPEC")
            .cloned()
            .unwrap_or_else(|| "cmd.exe".into());
        let mut command = Command::new(shell);
        command
            .args(["/d", "/s", "/c"])
            .raw_arg(format!("\"{line}\""));
        command.creation_flags(0x08000000);
        command
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg(line).process_group(0);
        command
    };
    command
        .current_dir(external_path(cwd))
        .env_clear()
        .envs(env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let started = std::time::Instant::now();
    let mut child = command.spawn()?;
    let tree = super::process::ProcessTree::attach(&mut child)?;
    let stdout = tokio::spawn(tail(child.stdout.take().unwrap(), limit));
    let stderr = tokio::spawn(tail(child.stderr.take().unwrap(), limit));
    let (exit_code, timed_out) = match tokio::time::timeout(timeout, child.wait()).await {
        Ok(status) => (status?.code(), false),
        Err(_) => {
            let _ = tree.terminate();
            let _ = child.start_kill();
            let _ = child.wait().await;
            (None, true)
        }
    };
    let _ = tree.terminate();
    let out = stdout.await.unwrap_or_default();
    let err = stderr.await.unwrap_or_default();
    let mut output = String::from_utf8_lossy(&out).into_owned();
    if !err.is_empty() {
        if !output.is_empty() && !output.ends_with('\n') {
            output.push('\n');
        }
        output.push_str(&String::from_utf8_lossy(&err));
    }
    if output.len() > limit {
        let mut start = output.len() - limit;
        while !output.is_char_boundary(start) {
            start += 1;
        }
        output = output[start..].to_owned();
    }
    Ok(ShellOutcome {
        exit_code,
        output,
        duration_ms: started.elapsed().as_millis() as u64,
        timed_out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn shell_lines_report_exit_codes_output_and_timeouts() {
        let dir = std::env::temp_dir();
        let env = user_environment();
        let second = std::time::Duration::from_secs(20);
        let ok = run_shell_line("echo hub-check", &dir, &env, second, 4096)
            .await
            .unwrap();
        assert_eq!(ok.exit_code, Some(0));
        assert!(ok.output.contains("hub-check"));
        let failed = run_shell_line("exit 3", &dir, &env, second, 4096)
            .await
            .unwrap();
        assert_eq!(failed.exit_code, Some(3));
        let chained = run_shell_line("echo first&& echo second", &dir, &env, second, 4096)
            .await
            .unwrap();
        assert!(chained.output.contains("first") && chained.output.contains("second"));
        let slow = if cfg!(windows) {
            "ping -n 30 127.0.0.1"
        } else {
            "sleep 30"
        };
        let stopped = run_shell_line(slow, &dir, &env, std::time::Duration::from_secs(1), 4096)
            .await
            .unwrap();
        assert!(stopped.timed_out && stopped.exit_code.is_none());
        assert!(stopped.duration_ms < 15_000);
        let long = run_shell_line(
            if cfg!(windows) {
                "for /l %i in (1,1,400) do @echo line-%i"
            } else {
                "for i in $(seq 1 400); do echo line-$i; done"
            },
            &dir,
            &env,
            second,
            64,
        )
        .await
        .unwrap();
        assert!(long.output.len() <= 64 && long.output.contains("line-400"));
        assert!(run_shell_line("", &dir, &env, second, 64).await.is_err());
        let credentials = user_environment();
        assert!(!credentials.contains_key("OPENAI_API_KEY"));
    }
}
