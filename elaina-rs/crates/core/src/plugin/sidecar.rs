//! Bounded, cancellation-owned transport for installed plugin executables.
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};

use crate::{AppError, Result};

pub(super) const REQUEST_LIMIT: usize = 64 * 1024;
pub(super) const OUTPUT_LIMIT: usize = 50 * 1024;
const INVOCATION_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub(super) struct SidecarOutput {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

pub(super) async fn invoke(path: &Path, request: &[u8]) -> Result<SidecarOutput> {
    invoke_with_timeout(path, request, INVOCATION_TIMEOUT).await
}

async fn invoke_with_timeout(
    path: &Path,
    request: &[u8],
    deadline: Duration,
) -> Result<SidecarOutput> {
    if request.len() > REQUEST_LIMIT {
        return Err(AppError::Parse("Plugin request exceeds 64 KiB".into()));
    }
    let mut command = sidecar_command(path)?;
    command
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.as_std_mut().process_group(0);
    }
    let mut child = command.spawn().map_err(|error| {
        if path
            .extension()
            .and_then(|value| value.to_str())
            .is_some_and(|extension| {
                matches!(
                    extension.to_ascii_lowercase().as_str(),
                    "js" | "mjs" | "cjs"
                )
            })
            && error.kind() == std::io::ErrorKind::NotFound
        {
            AppError::Unsupported(
                "Node.js was not found; install Node or set ELAINA_PLUGIN_NODE to its executable"
                    .into(),
            )
        } else {
            AppError::Io(error)
        }
    })?;
    let mut tree = match ProcessTree::attach(&child) {
        Ok(tree) => tree,
        Err(error) => {
            let _ = child.kill().await;
            return Err(error);
        }
    };
    let mut stdin = child.stdin.take().expect("piped stdin");
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    // These futures are polled together and dropped together. A blocked write,
    // inherited pipe, or noisy stderr cannot escape the invocation deadline.
    let outcome = tokio::time::timeout(deadline, async {
        let (_, stdout, stderr, status) = tokio::try_join!(
            async {
                stdin.write_all(request).await?;
                stdin.shutdown().await?;
                drop(stdin);
                Ok::<_, AppError>(())
            },
            read_bounded(stdout, "stdout"),
            read_bounded(stderr, "stderr"),
            async { child.wait().await.map_err(AppError::Io) },
        )?;
        Ok(SidecarOutput {
            status,
            stdout,
            stderr,
        })
    })
    .await;
    tree.stop();
    if !matches!(outcome, Ok(Ok(_))) {
        // Tokio also kills on drop; explicitly wait here to reap the direct
        // child on ordinary error/timeout paths. Task cancellation drops both
        // the process tree guard and the kill-on-drop child.
        let _ = tokio::time::timeout(Duration::from_secs(1), child.kill()).await;
    }
    outcome.map_err(|_| {
        AppError::Other("Plugin sidecar timed out after its invocation deadline".into())
    })?
}

async fn read_bounded(stream: impl AsyncRead + Unpin, name: &str) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    stream
        .take((OUTPUT_LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .await?;
    if bytes.len() > OUTPUT_LIMIT {
        return Err(AppError::Parse(format!("Plugin {name} exceeds 50 KiB")));
    }
    Ok(bytes)
}

fn sidecar_command(path: &Path) -> Result<Command> {
    let command_path = command_safe_path(path);
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut command =
        match extension.as_str() {
            "js" | "mjs" | "cjs" => {
                let executable = std::env::var_os("ELAINA_PLUGIN_NODE")
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| "node".into());
                let mut command = Command::new(executable);
                // The entrypoint is an argv item, never a shell command.
                command.arg(&command_path);
                command
            }
            "ts" | "mts" | "cts" => return Err(AppError::Unsupported(
                "Compile TypeScript to JavaScript and set runtime_impl to the compiled entrypoint"
                    .into(),
            )),
            "cmd" | "bat" if cfg!(windows) => {
                let mut command = Command::new("cmd");
                command.arg("/C").arg(&command_path);
                command
            }
            "ps1" if cfg!(windows) => {
                let mut command = Command::new("powershell");
                command
                    .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                    .arg(&command_path);
                command
            }
            _ => Command::new(&command_path),
        };
    if let Some(parent) = path.parent() {
        command.current_dir(command_safe_path(parent));
    }
    Ok(command)
}

fn command_safe_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let raw = path.to_string_lossy();
        if let Some(stripped) = raw.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{stripped}"));
        }
        if let Some(stripped) = raw.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    path.to_path_buf()
}

#[cfg(windows)]
struct ProcessTree(windows_sys::Win32::Foundation::HANDLE);
// This uniquely owned kernel handle moves with its invocation task.
#[cfg(windows)]
unsafe impl Send for ProcessTree {}

#[cfg(windows)]
impl ProcessTree {
    fn attach(child: &Child) -> Result<Self> {
        use windows_sys::Win32::System::JobObjects::*;
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let job = Self(handle);
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let process = child
            .raw_handle()
            .ok_or_else(|| AppError::Other("Plugin process handle unavailable".into()))?;
        if unsafe {
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &limits as *const _ as *const _,
                std::mem::size_of_val(&limits) as u32,
            )
        } == 0
            || unsafe { AssignProcessToJobObject(handle, process) } == 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(job)
    }
    fn stop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.0);
            }
            self.0 = std::ptr::null_mut();
        }
    }
}

#[cfg(unix)]
struct ProcessTree(Option<i32>);
#[cfg(unix)]
impl ProcessTree {
    fn attach(child: &Child) -> Result<Self> {
        let pid = child
            .id()
            .ok_or_else(|| AppError::Other("Plugin process ID unavailable".into()))?;
        Ok(Self(Some(pid as i32)))
    }
    fn stop(&mut self) {
        if let Some(pid) = self.0.take() {
            extern "C" {
                fn kill(pid: i32, signal: i32) -> i32;
            }
            // SIGKILL the invocation's private process group, never the host group.
            unsafe {
                kill(-pid, 9);
            }
        }
    }
}

#[cfg(not(any(windows, unix)))]
struct ProcessTree;
#[cfg(not(any(windows, unix)))]
impl ProcessTree {
    fn attach(_: &Child) -> Result<Self> {
        Err(AppError::Unsupported(
            "Plugin process ownership is unsupported on this platform".into(),
        ))
    }
    fn stop(&mut self) {}
}

impl Drop for ProcessTree {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new(script: &str) -> Self {
            let root = std::env::temp_dir().join(crate::interface::new_protocol_id("plugin-stdio"));
            std::fs::create_dir_all(&root).unwrap();
            let path = root.join("fixture.cjs");
            std::fs::write(&path, script).unwrap();
            Self(path)
        }
        fn root(&self) -> &Path {
            self.0.parent().unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(self.root());
        }
    }

    #[tokio::test]
    #[ignore = "requires Node.js; run focused plugin tests with --include-ignored"]
    async fn stdout_stderr_are_independently_bounded_and_io_write_has_a_deadline() {
        for pipe in ["stdout", "stderr"] {
            let fixture = Fixture::new(&format!(
                "process.{pipe}.write('x'.repeat(51201)); setInterval(() => {{}}, 1000);"
            ));
            let error = invoke_with_timeout(&fixture.0, b"{}", Duration::from_secs(2))
                .await
                .err()
                .unwrap();
            assert!(
                error
                    .to_string()
                    .contains(&format!("{pipe} exceeds 50 KiB")),
                "{error}"
            );
        }
        let fixture = Fixture::new("setInterval(() => {}, 1000);");
        let started = std::time::Instant::now();
        let error = invoke_with_timeout(
            &fixture.0,
            &vec![b'x'; REQUEST_LIMIT],
            Duration::from_millis(200),
        )
        .await
        .err()
        .unwrap();
        assert!(error.to_string().contains("timed out"), "{error}");
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    async fn wait_for_file(path: &Path) {
        tokio::time::timeout(Duration::from_secs(3), async {
            while !path.exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("fixture process should start and write its heartbeat");
    }

    #[tokio::test]
    #[ignore = "requires Node.js; run focused plugin tests with --include-ignored"]
    async fn timeout_and_cancellation_stop_descendant_heartbeats() {
        for cancel in [false, true] {
            let fixture = Fixture::new(
                r#"
const { spawn } = require('node:child_process');
const code = "const fs=require('node:fs'); let n=0; setInterval(()=>fs.writeFileSync('heartbeat',String(++n)),20);";
spawn(process.execPath, ['-e', code], {stdio:'ignore'});
setInterval(() => {}, 1000);
"#,
            );
            let heartbeat = fixture.root().join("heartbeat");
            let path = fixture.0.clone();
            let invocation = tokio::spawn(async move {
                invoke_with_timeout(&path, b"{}", Duration::from_secs(1)).await
            });
            wait_for_file(&heartbeat).await;
            if cancel {
                invocation.abort();
                assert!(invocation.await.unwrap_err().is_cancelled());
            } else {
                let error = invocation.await.unwrap().err().unwrap();
                assert!(error.to_string().contains("timed out"));
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
            let stopped = std::fs::read(&heartbeat).unwrap();
            tokio::time::sleep(Duration::from_millis(150)).await;
            assert_eq!(
                std::fs::read(&heartbeat).unwrap(),
                stopped,
                "owned descendant must stop after timeout/cancellation"
            );
        }
    }
}
