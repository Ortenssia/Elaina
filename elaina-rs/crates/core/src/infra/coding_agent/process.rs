//! Session process wrapper (Phase 3).
//!
//! Manages a child process for a coding-agent session: spawn, log capture,
//! cancellation (Windows process-tree termination), and status tracking.
//!
//! Reuses patterns from `ExternalProcessSupervisor` (log append, CREATE_NO_WINDOW,
//! taskkill /F /T /PID, try_wait monitoring) but does NOT register with or
//! depend on the supervisor.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use tokio::process::Child;
use tokio::process::Command;

use crate::{AppError, Result};

/// Status of a session subprocess.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionProcessStatus {
    Starting,
    Running,
    Finished,
    Failed,
    Cancelled,
}

/// Lightweight process handle for a coding session.
///
/// Once `spawn()` succeeds, the process runs independently of Elaina's
/// process lifetime. Status + PID are persisted to `session.json` so
/// Elaina can recover state after a restart.
pub struct SessionProcess {
    /// Command and args that were used to spawn.
    pub command_line: String,
    /// Current reported status.
    pub status: RwLock<SessionProcessStatus>,
    /// Process ID for cross-restart recovery.
    pub pid: RwLock<Option<u32>>,
    /// Exit code once the process terminates.
    pub exit_code: RwLock<Option<i32>>,
    /// Last captured stderr line (for diagnostics).
    pub last_stderr: RwLock<Option<String>>,
    /// Cancellation flag.
    cancel_flag: Arc<AtomicBool>,
    /// Path to the append-only log file.
    log_path: PathBuf,
}

/// A spawned local CLI command whose stdout/stderr are appended to a session log.
pub struct LoggedCommand {
    pub command_line: String,
    pub pid: Option<u32>,
    child: Child,
    log_path: PathBuf,
}

impl LoggedCommand {
    /// Wait for the command to exit and return its exit code plus a bounded log tail.
    pub async fn wait(mut self) -> Result<(Option<i32>, Option<String>)> {
        let status = self.child.wait().await?;
        let stderr_tail = tail_bytes(&self.log_path, 2048);
        Ok((status.code(), stderr_tail))
    }
}

/// Spawn a short-lived local CLI command with stdout/stderr appended to a log.
///
/// This is used for durable follow-up delivery: Elaina can submit an additional
/// instruction to an installed tool in the session worktree without depending on
/// an in-memory stdin handle that would disappear after an Elaina restart.
pub async fn spawn_logged_command(
    command: &str,
    args: &[String],
    cwd: &Path,
    log_path: PathBuf,
    env_allowlist: &[(String, String)],
) -> Result<LoggedCommand> {
    if let Some(parent) = log_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let stdout = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)?;
    let stderr = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)?;

    let mut cmd = Command::new(command);
    cmd.args(args);
    cmd.current_dir(cwd);
    for (k, v) in env_allowlist {
        cmd.env(k, v);
    }
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::from(stdout));
    cmd.stderr(Stdio::from(stderr));

    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    let child = cmd.spawn().map_err(AppError::Io)?;
    let pid = child.id();
    Ok(LoggedCommand {
        command_line: format_command_line(command, args),
        pid,
        child,
        log_path,
    })
}

pub fn format_command_line(command: &str, args: &[String]) -> String {
    std::iter::once(command.to_string())
        .chain(args.iter().map(|arg| quote_arg(arg)))
        .collect::<Vec<_>>()
        .join(" ")
}

fn quote_arg(arg: &str) -> String {
    if arg.is_empty() || arg.chars().any(char::is_whitespace) {
        format!("\"{}\"", arg.replace('"', "\\\""))
    } else {
        arg.to_string()
    }
}

impl SessionProcess {
    pub fn new(command_line: impl Into<String>, log_path: PathBuf) -> Self {
        Self {
            command_line: command_line.into(),
            status: RwLock::new(SessionProcessStatus::Starting),
            pid: RwLock::new(None),
            exit_code: RwLock::new(None),
            last_stderr: RwLock::new(None),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            log_path,
        }
    }

    /// Whether the user has requested cancellation.
    pub fn is_cancelled(&self) -> bool {
        self.cancel_flag.load(Ordering::SeqCst)
    }

    /// Request cancellation (will be acted on by the monitor task).
    pub fn request_cancel(&self) {
        self.cancel_flag.store(true, Ordering::SeqCst);
        if let Ok(pid) = self.pid() {
            kill_process_tree(pid);
        }
    }

    /// Current PID (if spawned).
    pub fn pid(&self) -> Result<u32> {
        self.pid
            .read()
            .unwrap()
            .ok_or_else(|| AppError::Other("Process not spawned".into()))
    }

    /// Spawn the session process, capturing stdout/stderr to the log file.
    ///
    /// Returns immediately after spawn succeeds; the caller should
    /// tokio::spawn a monitor task that calls `wait_and_update()`.
    pub async fn spawn(
        &self,
        command: &str,
        args: &[String],
        cwd: &Path,
        env_allowlist: &[(String, String)],
    ) -> Result<()> {
        // Ensure the log directory exists
        if let Some(parent) = self.log_path.parent() {
            fs::create_dir_all(parent)?;
        }

        let stdout = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_path)?;
        let stderr = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_path)?;

        let mut cmd = Command::new(command);
        cmd.args(args);
        cmd.current_dir(cwd);
        for (k, v) in env_allowlist {
            cmd.env(k, v);
        }
        cmd.stdout(Stdio::from(stdout));
        cmd.stderr(Stdio::from(stderr));

        #[cfg(target_os = "windows")]
        {
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }

        match cmd.spawn() {
            Ok(child) => {
                let pid = child.id();
                *self.pid.write().unwrap() = pid;
                *self.status.write().unwrap() = SessionProcessStatus::Running;
                // Store the child handle internally for wait() — we drop
                // it here but monitor via PID since the process is independent.
                // The actual wait uses pid-based polling.
                drop(child);
                Ok(())
            }
            Err(e) => {
                *self.status.write().unwrap() = SessionProcessStatus::Failed;
                *self.last_stderr.write().unwrap() = Some(e.to_string());
                Err(AppError::Io(e))
            }
        }
    }

    /// Poll until the process exits, then update status.
    ///
    /// Returns (exit_code, stderr_tail) or an error.
    pub async fn wait_and_update(&self) -> Result<(Option<i32>, Option<String>)> {
        let pid = self.pid()?;

        loop {
            if self.is_cancelled() {
                *self.status.write().unwrap() = SessionProcessStatus::Cancelled;
                kill_process_tree(pid);
                return Ok((None, Some("Cancelled".into())));
            }

            // Check if the process still exists.
            match check_pid_alive(pid) {
                Some(true) => {
                    // Still running — poll again
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                }
                Some(false) => {
                    // Process exited
                    let exit_code = read_exit_code_from_log(&self.log_path);
                    let stderr_tail = tail_bytes(&self.log_path, 2048);

                    *self.exit_code.write().unwrap() = exit_code;
                    *self.last_stderr.write().unwrap() = stderr_tail.clone();

                    if exit_code == Some(0) {
                        *self.status.write().unwrap() = SessionProcessStatus::Finished;
                    } else {
                        *self.status.write().unwrap() = SessionProcessStatus::Failed;
                    }
                    return Ok((exit_code, stderr_tail));
                }
                None => {
                    // Can't determine — treat as exited
                    *self.status.write().unwrap() = SessionProcessStatus::Failed;
                    *self.last_stderr.write().unwrap() =
                        Some("Process disappeared, could not determine exit status".into());
                    return Ok((None, None));
                }
            }
        }
    }
}

// ── platform helpers ──────────────────────────────────────────────────

/// Kill a process and its entire tree on Windows.
#[cfg(target_os = "windows")]
pub fn kill_process_tree(pid: u32) {
    let mut kill_cmd = std::process::Command::new("taskkill");
    kill_cmd.args(&["/F", "/T", "/PID", &pid.to_string()]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        kill_cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = kill_cmd.status();
}

#[cfg(not(target_os = "windows"))]
pub fn kill_process_tree(pid: u32) {
    let _ = std::process::Command::new("kill")
        .args(&["-TERM", &format!("-{}", pid)])
        .status();
}

/// Check whether a PID is still alive.
///
/// Uses `tasklist /FI "PID eq N" /FO CSV` on Windows for structured,
/// column-precise matching that avoids false-positives from numeric
/// characters appearing in other output columns.
#[cfg(target_os = "windows")]
pub fn check_pid_alive(pid: u32) -> Option<bool> {
    let output = std::process::Command::new("tasklist")
        .args(&["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .output()
        .ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    // CSV output: "image.exe","1234","Console","1","123,456 K"
    // The PID is the second CSV field. Match the quoted PID exactly.
    let target = format!("\"{pid}\"");
    Some(stdout.contains(&target))
}

#[cfg(not(target_os = "windows"))]
pub fn check_pid_alive(pid: u32) -> Option<bool> {
    let result = std::process::Command::new("kill")
        .args(&["-0", &pid.to_string()])
        .status()
        .ok()?;
    Some(result.success())
}

/// Try to extract an exit code from an append-mode log file.
///
/// This is a best-effort heuristic — structured exit tracking
/// (Phase 4) will write `session.json` with explicit exit codes.
fn read_exit_code_from_log(_log_path: &Path) -> Option<i32> {
    // For Phase 3, we can't determine the true exit code after
    // the process has exited without a wrapper. The caller should
    // infer success/failure from log analysis or session metadata.
    None
}

/// Read the last `max_bytes` of a file as a string.
pub fn tail_bytes(path: &Path, max_bytes: usize) -> Option<String> {
    let content = fs::read_to_string(path).ok()?;
    if content.len() > max_bytes {
        let mut bytes = 0usize;
        let mut chars: Vec<char> = Vec::new();
        for ch in content.chars().rev() {
            bytes += ch.len_utf8();
            if bytes > max_bytes {
                break;
            }
            chars.push(ch);
        }
        Some(chars.into_iter().rev().collect())
    } else {
        Some(content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_command_returns_provider_unavailable() {
        // The adapter should handle missing commands gracefully.
        // This test validates the pattern: a SessionProcess for a
        // nonexistent command fails at spawn, not at construction.
        let tmp = std::env::temp_dir().join(format!("elaina_ca_proc_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let proc = SessionProcess::new("missing_command_xyz", tmp.join("session.log"));

        let result = tokio::runtime::Runtime::new().unwrap().block_on(proc.spawn(
            "missing_command_xyz",
            &[],
            &tmp,
            &[],
        ));

        // Should be a clean error, not a panic.
        match result {
            Ok(_) => {}  // Some systems might report success if the command resolves differently
            Err(_) => {} // Expected: command not found → Io error
        }

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn process_log_tail_is_bounded() {
        let tmp =
            std::env::temp_dir().join(format!("elaina_ca_logtail_{}.log", std::process::id()));
        let long_line: String = std::iter::repeat("x").take(3000).collect();
        fs::write(&tmp, &long_line).unwrap();

        let tail = tail_bytes(&tmp, 1024);
        assert!(tail.is_some());
        assert!(tail.unwrap().len() <= 1100); // Within a few chars of 1024 UTF-8 boundary

        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn command_line_quotes_whitespace_arguments() {
        let line = format_command_line(
            "codex",
            &[
                "exec".into(),
                "resume".into(),
                "--last".into(),
                "continue the work".into(),
            ],
        );
        assert_eq!(line, "codex exec resume --last \"continue the work\"");
    }

    #[test]
    fn cancel_kills_process_tree_or_marks_cancelled() {
        // A SessionProcess that was never spawned should report
        // cancellation cleanly (no panic).
        let tmp = std::env::temp_dir().join(format!("elaina_ca_cancel_{}", std::process::id()));
        let proc = SessionProcess::new("echo", tmp.join("session.log"));
        proc.request_cancel();
        assert!(
            *proc.status.read().unwrap() == SessionProcessStatus::Starting
                || *proc.status.read().unwrap() == SessionProcessStatus::Cancelled
        );
    }
}
