//! Durable control daemon for coding-agent follow-up message delivery (Closure Loop 1).
//!
//! The daemon keeps a per-session stdin pipe open to the coding tool process,
//! so `send_message` can deliver follow-up instructions without spawning a new
//! one-shot subprocess each time. The daemon is stored in a global registry keyed
//! by session_id, and reattachment across restarts is reported honestly:
//!
//! - Same runtime: write to daemon stdin → structured `delivered` control result.
//! - After restart: daemon is gone → PID-based recovery reports `lost_process`
//!   and the session becomes observable-only.
//!
//! The daemon does NOT survive Elaina restart — that requires a durable IPC
//! transport (MCP daemon, socket, or PTY wrapper). This module provides the
//! in-memory control path that gives the best experience during a single runtime
//! session.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, RwLock};

use chrono::Utc;
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

use crate::interface::coding_adapter::CodingSessionSnapshot;
use crate::Result;

use super::{control, process};

/// A running control daemon for a single coding session.
///
/// Holds the child process handle and a writable stdin via a tokio Mutex.
/// The daemon background-monitors the process and updates session.json on exit.
pub struct ControlDaemon {
    pub session_id: String,
    pub adapter: String,
    pub pid: u32,
    /// Tokio child process — kept alive so we can write to stdin.
    child: Mutex<Option<Child>>,
    /// Path to the session directory for status updates.
    session_dir: PathBuf,
}

impl ControlDaemon {
    fn new(
        session_id: String,
        adapter: String,
        pid: u32,
        child: Child,
        session_dir: PathBuf,
    ) -> Self {
        Self {
            session_id,
            adapter,
            pid,
            child: Mutex::new(Some(child)),
            session_dir,
        }
    }

    /// Write a message to the daemon's stdin, returning the write result.
    pub async fn write_message(&self, text: &str) -> Result<()> {
        let mut guard = self.child.lock().await;
        let child = guard
            .as_mut()
            .ok_or_else(|| crate::AppError::Other("Control daemon child handle was dropped".into()))?;
        let stdin = child
            .stdin
            .as_mut()
            .ok_or_else(|| crate::AppError::Other("Control daemon stdin was not captured".into()))?;
        stdin.write_all(text.as_bytes()).await?;
        stdin.write_all(b"\n").await?;
        Ok(())
    }

    /// Kill the daemon process tree and drop the handle.
    pub async fn kill(&self) -> Result<()> {
        process::kill_process_tree(self.pid);
        let mut guard = self.child.lock().await;
        if let Some(mut child) = guard.take() {
            let _ = child.kill().await;
        }
        Ok(())
    }

    /// Spawn a background monitor that waits for the process to exit and
    /// updates session.json with the terminal status.
    ///
    /// Only overwrites status to `"finished"` when the session is still
    /// `"running"` — never clobbers a prior `"cancelled"` or `"failed"`.
    pub fn spawn_exit_monitor(self: &Arc<Self>) {
        let daemon = self.clone();
        let session_dir = self.session_dir.clone();

        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;

                // Check if the PID is still alive.
                if !process::check_pid_alive(daemon.pid).unwrap_or(false) {
                    // Process is dead — update session.json, but only if
                    // the session is still running (don't clobber cancelled/failed).
                    let snap_path = session_dir.join("session.json");
                    if let Ok(raw) = fs::read_to_string(&snap_path) {
                        if let Ok(mut snap) =
                            serde_json::from_str::<CodingSessionSnapshot>(&raw)
                        {
                            if snap.status == "running" {
                                snap.status = "finished".into();
                                snap.updated_at = Utc::now().to_rfc3339();
                                snap.last_heartbeat = Some(Utc::now().to_rfc3339());
                                snap.pid = None;
                                if let Err(e) = control::write_session_snapshot(&session_dir, &snap) {
                                    tracing::warn!(
                                        "Failed to write terminal session snapshot for {}: {e}",
                                        daemon.session_id
                                    );
                                }
                            }
                        }
                    }

                    // Drop the child handle so write_message will fail cleanly.
                    let mut guard = daemon.child.lock().await;
                    *guard = None;

                    // Remove the daemon from the global registry to prevent
                    // unbounded growth (memory leak).
                    crate::infra::coding_agent::control_daemon::DAEMON_REGISTRY
                        .remove(&daemon.session_id);
                    break;
                }
            }
        });
    }
}

/// Global registry of active control daemons, keyed by session_id.
static DAEMON_REGISTRY: std::sync::LazyLock<DaemonRegistry> =
    std::sync::LazyLock::new(DaemonRegistry::new);

struct DaemonRegistry {
    daemons: RwLock<HashMap<String, Arc<ControlDaemon>>>,
}

impl DaemonRegistry {
    fn new() -> Self {
        Self {
            daemons: RwLock::new(HashMap::new()),
        }
    }

    fn insert(&self, session_id: String, daemon: Arc<ControlDaemon>) {
        self.daemons.write().unwrap().insert(session_id, daemon);
    }

    fn get(&self, session_id: &str) -> Option<Arc<ControlDaemon>> {
        self.daemons.read().unwrap().get(session_id).cloned()
    }

    fn remove(&self, session_id: &str) -> Option<Arc<ControlDaemon>> {
        self.daemons.write().unwrap().remove(session_id)
    }
}

/// Spawn a control daemon for a session, keeping stdin open for follow-up messages.
///
/// The daemon wraps an already-spawned child process. The caller must have
/// already started the coding tool with `Stdio::piped()` for stdin.
///
/// Returns the daemon Arc (already registered in the global registry).
pub async fn spawn_control_daemon(
    session_id: String,
    adapter: String,
    command: &str,
    args: &[String],
    cwd: &Path,
    session_dir: PathBuf,
    log_path: PathBuf,
) -> Result<Arc<ControlDaemon>> {
    // Ensure log directory exists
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
    cmd.stdin(Stdio::piped()); // Keep stdin open for follow-up messages
    cmd.stdout(Stdio::from(stdout));
    cmd.stderr(Stdio::from(stderr));

    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let child = cmd.spawn().map_err(crate::AppError::Io)?;
    let pid = child.id().filter(|&p| p > 0).ok_or_else(|| {
        crate::AppError::Other("Failed to obtain a valid PID for the control daemon process".into())
    })?;

    let daemon = Arc::new(ControlDaemon::new(
        session_id.clone(),
        adapter,
        pid,
        child,
        session_dir,
    ));
    daemon.spawn_exit_monitor();

    DAEMON_REGISTRY.insert(session_id, daemon.clone());
    Ok(daemon)
}

/// Try to deliver a message to a running session through its control daemon.
///
/// Returns `true` if the daemon was found and the message was written, or
/// `false` if no daemon is registered (e.g., after restart).
pub async fn deliver_via_daemon(session_id: &str, text: &str) -> Result<bool> {
    match DAEMON_REGISTRY.get(session_id) {
        Some(daemon) => {
            daemon.write_message(text).await?;
            Ok(true)
        }
        None => Ok(false),
    }
}

/// Kill and deregister the daemon for a session.
pub async fn kill_daemon(session_id: &str) -> Result<bool> {
    match DAEMON_REGISTRY.remove(session_id) {
        Some(daemon) => {
            daemon.kill().await?;
            Ok(true)
        }
        None => Ok(false),
    }
}

/// Whether a daemon is currently registered (activated in this runtime).
pub fn daemon_is_active(session_id: &str) -> bool {
    DAEMON_REGISTRY.get(session_id).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daemon_registry_get_unknown_returns_none() {
        assert!(DAEMON_REGISTRY.get("nonexistent").is_none());
    }

    #[test]
    fn daemon_is_active_returns_false_for_unknown() {
        assert!(!daemon_is_active("never_spawned"));
    }

    #[test]
    fn kill_unknown_daemon_returns_false() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt.block_on(kill_daemon("nonexistent")).unwrap();
        assert!(!result);
    }

    #[test]
    fn deliver_via_daemon_returns_false_for_unknown() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt
            .block_on(deliver_via_daemon("nonexistent", "hello"))
            .unwrap();
        assert!(!result);
    }
}
