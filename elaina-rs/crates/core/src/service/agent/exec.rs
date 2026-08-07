//! `execute_command` / `execute_code` capabilities (V7 Agent Runtime).
//!
//! Both descriptors are DANGEROUS and grant-gated. Their implementations are
//! retained as development scaffolding, but bootstrap intentionally does not
//! register them until process-tree and cancellation containment is proven on
//! Windows and Unix.
//!
//! Safety model (per V7 plan §Security):
//! - The command/code string is passed as a SINGLE argument to `{shell} -c`,
//!   never concatenated into a command template, so no shell metacharacter
//!   interpolation of a user-controlled template occurs.
//! - The current timeout kills and reaps the direct process only. This is not a
//!   complete process-tree sandbox and is why the capabilities stay inactive.
//! - stdout/stderr are each capped at 50 KiB.
//! - The working directory must stay within the project root.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures::future::BoxFuture;
use serde_json::{json, Value};
use tokio::io::AsyncReadExt;
use tokio::process::Command;

use crate::infra::loader::paths::get_project_root;
use crate::interface::{
    AppObject, Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
    ObjectMetadata, ObjectType,
};
use crate::{AppError, Result};

const OUTPUT_CAP: usize = 50 * 1024;
const CMD_MAX: usize = 4096;
const CODE_MAX: usize = 32_768;
const CMD_TIMEOUT_DEFAULT: u64 = 30;
const CMD_TIMEOUT_MAX: u64 = 120;
const CODE_TIMEOUT_DEFAULT: u64 = 60;
const CODE_TIMEOUT_MAX: u64 = 300;

/// Result of a subprocess execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
    pub timed_out: bool,
}

impl ExecResult {
    fn timed_out(stdout: String, stderr: String, truncated: bool) -> Self {
        Self {
            exit_code: -1,
            stdout,
            stderr,
            truncated,
            timed_out: true,
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "exit_code": self.exit_code,
            "stdout": self.stdout,
            "stderr": self.stderr,
            "truncated": self.truncated,
            "timed_out": self.timed_out,
        })
    }
}

#[cfg(target_os = "windows")]
fn resolve_shell() -> (String, &'static str) {
    // The project runs under git-bash; prefer MSYS sh, fall back to cmd.exe.
    if Path::new("/usr/bin/sh").exists() {
        ("/usr/bin/sh".to_string(), "-c")
    } else {
        ("cmd.exe".to_string(), "/c")
    }
}

#[cfg(not(target_os = "windows"))]
fn resolve_shell() -> (String, &'static str) {
    ("/bin/sh".to_string(), "-c")
}

#[cfg(target_os = "windows")]
fn python_candidates() -> Vec<(&'static str, Vec<&'static str>)> {
    vec![("py", vec!["-3"]), ("python", vec![]), ("python3", vec![])]
}

#[cfg(not(target_os = "windows"))]
fn python_candidates() -> Vec<(&'static str, Vec<&'static str>)> {
    vec![("python3", vec![]), ("python", vec![])]
}

/// Find the first working Python interpreter, returning its program and any
/// leading arguments (e.g. `py -3`).
async fn resolve_python() -> Option<(String, Vec<String>)> {
    for (program, args) in python_candidates() {
        let mut probe = Command::new(program);
        probe.args(&args).arg("--version");
        probe.stdout(Stdio::null()).stderr(Stdio::null());
        if let Ok(status) = probe.status().await {
            if status.success() {
                return Some((
                    program.to_string(),
                    args.iter().map(|value| value.to_string()).collect(),
                ));
            }
        }
    }
    None
}

/// Read an async stream to EOF, capping at [`OUTPUT_CAP`] bytes. Returns the
/// captured text and whether it was truncated.
async fn read_capped<R: AsyncReadExt + Unpin>(mut reader: R) -> (String, bool) {
    let mut collected: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut truncated = false;
    loop {
        match reader.read(&mut chunk).await {
            Ok(0) => break,
            Ok(n) => {
                if collected.len() < OUTPUT_CAP {
                    let room = OUTPUT_CAP - collected.len();
                    let take = n.min(room);
                    collected.extend_from_slice(&chunk[..take]);
                    if take < n {
                        truncated = true;
                    }
                } else {
                    truncated = true;
                }
            }
            Err(_) => break,
        }
    }
    let mut text = String::from_utf8_lossy(&collected).into_owned();
    if truncated {
        text.push_str("\n-- TRUNCATED (output capped at 50 KiB) --");
    }
    (text, truncated)
}

/// Spawn `program` with `args` in `workdir`, capturing capped output under a
/// wall-clock timeout. On timeout the child is killed and reaped.
async fn run_with_timeout(
    program: &str,
    args: &[String],
    workdir: &Path,
    timeout_secs: u64,
) -> Result<ExecResult> {
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(workdir)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = command
        .spawn()
        .map_err(|err| AppError::Other(format!("failed to spawn process: {err}")))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AppError::Other("child stdout unavailable".into()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| AppError::Other("child stderr unavailable".into()))?;
    let out_task = tokio::spawn(read_capped(stdout));
    let err_task = tokio::spawn(read_capped(stderr));

    match tokio::time::timeout(Duration::from_secs(timeout_secs), child.wait()).await {
        Ok(wait_result) => {
            let status =
                wait_result.map_err(|err| AppError::Other(format!("process error: {err}")))?;
            let (stdout, out_trunc) = out_task.await.unwrap_or_default();
            let (stderr, err_trunc) = err_task.await.unwrap_or_default();
            Ok(ExecResult {
                exit_code: status.code().unwrap_or(-1),
                stdout,
                stderr,
                truncated: out_trunc || err_trunc,
                timed_out: false,
            })
        }
        Err(_elapsed) => {
            let _ = child.start_kill();
            let _ = child.wait().await;
            let (stdout, out_trunc) = out_task.await.unwrap_or_default();
            let (stderr, err_trunc) = err_task.await.unwrap_or_default();
            Ok(ExecResult::timed_out(
                stdout,
                stderr,
                out_trunc || err_trunc,
            ))
        }
    }
}

/// Resolve a working directory within the project root (default: the root).
fn resolve_workdir(root: &Path, workdir: Option<&str>) -> Result<PathBuf> {
    let canonical_root = fs::canonicalize(root)?;
    let requested = match workdir {
        Some(value) if !value.is_empty() => value,
        _ => return Ok(canonical_root),
    };
    let raw = Path::new(requested);
    if raw
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(AppError::Api(
            "workdir must not contain '..' components".into(),
        ));
    }
    let absolute = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        let mut resolved = canonical_root.clone();
        for component in raw.components() {
            if let Component::Normal(segment) = component {
                resolved.push(segment);
            }
        }
        resolved
    };
    let canonical_workdir = fs::canonicalize(&absolute)
        .map_err(|error| AppError::Api(format!("workdir is unavailable or invalid: {error}")))?;
    if !canonical_workdir.starts_with(&canonical_root) {
        return Err(AppError::Api(
            "workdir must stay within the project root".into(),
        ));
    }
    if !canonical_workdir.is_dir() {
        return Err(AppError::Api("workdir does not exist".into()));
    }
    Ok(canonical_workdir)
}

/// Run a shell command. The command is a single argument to `{shell} -c`.
pub async fn execute_command(
    root: &Path,
    command: &str,
    workdir: Option<&str>,
    timeout_secs: u64,
) -> Result<ExecResult> {
    let cwd = resolve_workdir(root, workdir)?;
    let (shell, shell_arg) = resolve_shell();
    let args = vec![shell_arg.to_string(), command.to_string()];
    run_with_timeout(&shell, &args, &cwd, timeout_secs).await
}

/// Run Python code by writing it to a scratch file and invoking the interpreter.
pub async fn execute_code(root: &Path, code: &str, timeout_secs: u64) -> Result<ExecResult> {
    let (python, base_args) = resolve_python().await.ok_or_else(|| {
        AppError::Unsupported("no usable Python interpreter found on this platform".into())
    })?;

    let scratch = root.join(".code_exec_scratch");
    tokio::fs::create_dir_all(&scratch).await?;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or(0);
    let unique = SCRATCH_COUNTER.fetch_add(1, Ordering::Relaxed);
    let script = scratch.join(format!("exec_{nanos}_{unique}.py"));
    tokio::fs::write(&script, code).await?;

    let mut args = base_args;
    args.push(script.to_string_lossy().into_owned());
    let result = run_with_timeout(&python, &args, &scratch, timeout_secs).await;

    let _ = tokio::fs::remove_file(&script).await;
    result
}

static SCRATCH_COUNTER: AtomicU64 = AtomicU64::new(0);

// ── capability.execute_command ────────────────────────────────────────────

/// Governed wrapper exposing [`execute_command`]. Dangerous, grant-gated.
pub struct ExecCommandCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl ExecCommandCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.execute_command",
                ObjectType::Capability,
                "Execute Command Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.execute_command".into(),
                kind: CapabilityKind::Custom("agent_exec".into()),
                name: "Execute Command".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["command"],
                    "properties": {
                        "command": {
                            "type": "string",
                            "description": "Shell command to run through the resolved system shell (max 4096 chars)."
                        },
                        "workdir": {
                            "type": "string",
                            "description": "Optional working directory within the project root."
                        },
                        "timeout_secs": {
                            "type": "integer",
                            "description": "Timeout seconds (default 30, max 120).",
                            "default": 30
                        }
                    },
                    "additionalProperties": false
                }),
                output_schema: exec_output_schema(),
                description: "Runs a shell command under a timeout with capped output. Dangerous, grant-gated, and not enabled in the default agent profile.".into(),
                extra: exec_extra(),
            },
        }
    }
}

impl Default for ExecCommandCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for ExecCommandCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for ExecCommandCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let command = match input.payload.get("command").and_then(Value::as_str) {
                Some(value) if !value.is_empty() => value,
                _ => return Err(AppError::Api("execute_command requires a 'command'".into())),
            };
            if command.chars().count() > CMD_MAX {
                return Err(AppError::Api(format!(
                    "command exceeds {CMD_MAX} characters"
                )));
            }
            let workdir = input.payload.get("workdir").and_then(Value::as_str);
            let timeout_secs = clamp_timeout(
                input.payload.get("timeout_secs").and_then(Value::as_u64),
                CMD_TIMEOUT_DEFAULT,
                CMD_TIMEOUT_MAX,
            );

            let root = get_project_root();
            let result = execute_command(&root, command, workdir, timeout_secs).await?;
            Ok(CapabilityOutput {
                payload: result.to_json(),
                artifacts: vec![],
            })
        })
    }
}

// ── capability.execute_code ───────────────────────────────────────────────

/// Governed wrapper exposing [`execute_code`]. Dangerous, grant-gated.
pub struct ExecCodeCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl ExecCodeCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.execute_code",
                ObjectType::Capability,
                "Execute Code Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.execute_code".into(),
                kind: CapabilityKind::Custom("agent_exec".into()),
                name: "Execute Code".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["code"],
                    "properties": {
                        "code": {
                            "type": "string",
                            "description": "Python code to execute (max 32768 chars)."
                        },
                        "timeout_secs": {
                            "type": "integer",
                            "description": "Timeout seconds (default 60, max 300).",
                            "default": 60
                        }
                    },
                    "additionalProperties": false
                }),
                output_schema: exec_output_schema(),
                description: "Runs Python code under a timeout with capped output. Dangerous, grant-gated, and not enabled in the default agent profile.".into(),
                extra: exec_extra(),
            },
        }
    }
}

impl Default for ExecCodeCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for ExecCodeCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for ExecCodeCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let code = match input.payload.get("code").and_then(Value::as_str) {
                Some(value) if !value.is_empty() => value,
                _ => return Err(AppError::Api("execute_code requires 'code'".into())),
            };
            if code.chars().count() > CODE_MAX {
                return Err(AppError::Api(format!("code exceeds {CODE_MAX} characters")));
            }
            let timeout_secs = clamp_timeout(
                input.payload.get("timeout_secs").and_then(Value::as_u64),
                CODE_TIMEOUT_DEFAULT,
                CODE_TIMEOUT_MAX,
            );

            let root = get_project_root();
            let result = execute_code(&root, code, timeout_secs).await?;
            Ok(CapabilityOutput {
                payload: result.to_json(),
                artifacts: vec![],
            })
        })
    }
}

fn clamp_timeout(requested: Option<u64>, default: u64, max: u64) -> u64 {
    requested.unwrap_or(default).clamp(1, max)
}

fn exec_output_schema() -> Value {
    json!({
        "type": "object",
        "required": ["exit_code", "stdout", "stderr", "truncated", "timed_out"],
        "properties": {
            "exit_code": { "type": "integer" },
            "stdout": { "type": "string" },
            "stderr": { "type": "string" },
            "truncated": { "type": "boolean" },
            "timed_out": { "type": "boolean" }
        }
    })
}

fn exec_extra() -> Value {
    json!({
        "source": "system.agent",
        "sensitivity": "dangerous",
        "owner_layer": "service",
        "owner_path": "service/agent/exec",
        "ui_category": "system",
        "agent_usable": false,
        "requires_grant": true,
        "execution_model": "sync",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        get_project_root()
    }

    #[tokio::test]
    async fn command_runs_and_captures_stdout() {
        let result = execute_command(&root(), "echo hello", None, 30)
            .await
            .unwrap();
        assert_eq!(result.exit_code, 0);
        assert!(result.stdout.contains("hello"));
        assert!(!result.timed_out);
    }

    #[tokio::test]
    async fn command_nonzero_exit_is_reported() {
        let result = execute_command(&root(), "exit 42", None, 30).await.unwrap();
        assert_eq!(result.exit_code, 42);
    }

    #[tokio::test]
    async fn command_timeout_is_enforced() {
        #[cfg(target_os = "windows")]
        let long_running = "ping -n 6 127.0.0.1 >NUL";
        #[cfg(not(target_os = "windows"))]
        let long_running = "sleep 5";

        let result = execute_command(&root(), long_running, None, 1)
            .await
            .unwrap();
        assert!(
            result.timed_out,
            "the process must hit the configured timeout"
        );
    }

    #[tokio::test]
    async fn empty_command_errors() {
        let cap = ExecCommandCapability::new();
        let out = cap
            .execute(CapabilityInput {
                payload: json!({ "command": "" }),
                context: json!({}),
            })
            .await;
        assert!(out.is_err());
    }

    #[tokio::test]
    async fn workdir_outside_root_errors() {
        let err = execute_command(&root(), "echo hi", Some("../.."), 5).await;
        assert!(err.is_err());
    }

    #[tokio::test]
    async fn code_runs_when_python_available() {
        if resolve_python().await.is_none() {
            return; // environment without Python — skip
        }
        let result = execute_code(&root(), "print('hi from python')", 30)
            .await
            .unwrap();
        assert_eq!(result.exit_code, 0);
        assert!(result.stdout.contains("hi from python"));
    }
}
