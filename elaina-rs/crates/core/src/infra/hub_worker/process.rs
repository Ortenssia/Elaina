//! Retained bounded JSONL transport. Stdout is protocol; stderr is drained
//! independently and never treated as a response or persisted transcript.
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    process::Stdio,
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    process::{Child, ChildStdin, Command},
    sync::{mpsc, oneshot, Mutex as AsyncMutex},
};

const MAX_FRAME: usize = 1024 * 1024;
const MAX_PENDING: usize = 32;
pub(crate) enum Frame {
    Event(Value),
    Barrier(oneshot::Sender<()>),
    Closed(String),
}
type Reply = oneshot::Sender<Result<Value>>;
pub(crate) struct PendingReply {
    id: String,
    label: String,
    progress: Arc<AtomicU8>,
    rx: Option<oneshot::Receiver<Result<Value>>>,
    shared: Arc<Mutex<Shared>>,
}
impl PendingReply {
    pub async fn wait(mut self, timeout: Duration) -> Result<Value> {
        let outcome = tokio::time::timeout(timeout, self.rx.take().unwrap()).await;
        match outcome {
            Ok(Ok(r)) => r,
            Ok(Err(_)) => Err(anyhow!("Harness response channel closed")),
            Err(_) => Err(anyhow!(
                "Harness protocol request timed out: {} id={} state={}",
                self.label,
                self.id,
                request_stage(self.progress.load(Ordering::Acquire))
            )),
        }
    }
}
impl Drop for PendingReply {
    fn drop(&mut self) {
        let mut shared = self.shared.lock().unwrap();
        shared.pending.remove(&self.id);
        shared.progress.remove(&self.id);
    }
}
#[derive(Default)]
struct Shared {
    pending: HashMap<String, Reply>,
    progress: HashMap<String, Arc<AtomicU8>>,
    failure: Option<String>,
}
fn request_stage(stage: u8) -> &'static str {
    match stage {
        1 => "native_response_received",
        2 => "awaiting_observer_barrier",
        3 => "observer_committed",
        4 => "response_delivered",
        _ => "awaiting_native_response",
    }
}

pub(crate) struct JsonProcess {
    stdin: AsyncMutex<Option<ChildStdin>>,
    child: AsyncMutex<Child>,
    shared: Arc<Mutex<Shared>>,
    tree: ProcessTree,
    secrets: Vec<String>,
}
impl JsonProcess {
    pub async fn spawn(
        mut command: Command,
        secrets: Vec<String>,
    ) -> Result<(Arc<Self>, mpsc::Receiver<Frame>)> {
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x08000000);
        #[cfg(unix)]
        command.process_group(0);
        let mut child = command.spawn()?;
        let tree = ProcessTree::attach(&mut child)?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("Harness stdin is unavailable"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("Harness stdout is unavailable"))?;
        let mut stderr = child
            .stderr
            .take()
            .ok_or_else(|| anyhow!("Harness stderr is unavailable"))?;
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (tx, rx) = mpsc::channel(64);
        tokio::spawn(read_frames(stdout, shared.clone(), tx));
        // Drain all diagnostics without retaining raw provider credentials or
        // allowing a verbose child to block the protocol pipe.
        tokio::spawn(async move {
            let mut bytes = [0u8; 4096];
            while matches!(stderr.read(&mut bytes).await,Ok(n) if n>0) {}
        });
        Ok((
            Arc::new(Self {
                stdin: AsyncMutex::new(Some(stdin)),
                child: AsyncMutex::new(child),
                shared,
                tree,
                secrets,
            }),
            rx,
        ))
    }
    pub fn redact(&self, text: &str) -> String {
        redact(text, &self.secrets)
    }
    pub fn redact_batch(&self, text: &str, final_batch: bool) -> (String, String) {
        redact_batch(text, &self.secrets, final_batch)
    }
    pub fn contains_secret(&self, text: &str) -> bool {
        self.secrets
            .iter()
            .any(|s| !s.is_empty() && text.contains(s))
    }
    pub fn check_alive(&self) -> Result<()> {
        if let Some(error) = self.shared.lock().unwrap().failure.clone() {
            bail!("{error}");
        }
        Ok(())
    }
    pub async fn write(&self, value: Value) -> Result<()> {
        self.check_alive()?;
        let mut bytes = serde_json::to_vec(&value)?;
        if bytes.len() > MAX_FRAME {
            bail!("Harness command exceeded the frame bound");
        }
        bytes.push(b'\n');
        let mut guard = self.stdin.lock().await;
        let stdin = guard
            .as_mut()
            .ok_or_else(|| anyhow!("Harness process is closed"))?;
        tokio::time::timeout(Duration::from_secs(10), async {
            stdin.write_all(&bytes).await?;
            stdin.flush().await
        })
        .await
        .map_err(|_| anyhow!("Harness command pipe timed out"))??;
        Ok(())
    }
    pub async fn begin_request(&self, mut command: Value) -> Result<PendingReply> {
        let id = crate::interface::new_protocol_id("worker_rpc");
        let label = self
            .redact(
                command
                    .get("method")
                    .or_else(|| command.get("type"))
                    .and_then(Value::as_str)
                    .unwrap_or("native_request"),
            )
            .chars()
            .take(128)
            .collect();
        let progress = Arc::new(AtomicU8::new(0));
        command["id"] = json!(id);
        let (tx, rx) = oneshot::channel();
        {
            let mut guard = self.shared.lock().unwrap();
            if guard.progress.len() >= MAX_PENDING {
                bail!("Too many pending harness requests");
            }
            if let Some(e) = &guard.failure {
                bail!("{e}");
            }
            guard.pending.insert(id.clone(), tx);
            guard.progress.insert(id.clone(), progress.clone());
        }
        if let Err(e) = self.write(command).await {
            let mut shared = self.shared.lock().unwrap();
            shared.pending.remove(&id);
            shared.progress.remove(&id);
            return Err(e);
        }
        Ok(PendingReply {
            id,
            label,
            progress,
            rx: Some(rx),
            shared: self.shared.clone(),
        })
    }
    pub async fn request(&self, command: Value, timeout: Duration) -> Result<Value> {
        self.begin_request(command).await?.wait(timeout).await
    }
    pub async fn pi(&self, kind: &str, fields: Value, timeout: Duration) -> Result<Value> {
        let mut command = fields;
        command["type"] = json!(kind);
        let response = self.request(command, timeout).await?;
        if response["type"] != "response"
            || response["command"] != kind
            || response["success"] != true
        {
            bail!(
                "Pi {kind} rejected: {}",
                self.redact(response["error"].as_str().unwrap_or("invalid response"))
            );
        }
        Ok(response["data"].clone())
    }
    pub async fn acp(&self, method: &str, params: Value, timeout: Duration) -> Result<Value> {
        let response = self
            .request(
                json!({"jsonrpc":"2.0","method":method,"params":params}),
                timeout,
            )
            .await?;
        if response["jsonrpc"] != "2.0" || response.get("error").is_some() {
            bail!(
                "ACP request rejected: {}",
                self.redact(&response["error"].to_string())
            );
        }
        response
            .get("result")
            .cloned()
            .ok_or_else(|| anyhow!("ACP response omitted result"))
    }
    pub async fn close(&self) -> Result<()> {
        {
            let mut stdin = self.stdin.lock().await;
            if let Some(mut pipe) = stdin.take() {
                let _ = pipe.shutdown().await;
            }
        }
        let mut child = self.child.lock().await;
        let _status = match tokio::time::timeout(Duration::from_secs(3), child.wait()).await {
            Ok(status) => status?,
            Err(_) => {
                self.tree.terminate()?;
                child.start_kill()?;
                tokio::time::timeout(Duration::from_secs(5), child.wait())
                    .await
                    .map_err(|_| anyhow!("Harness process tree did not exit"))??
            }
        };
        seal(&self.shared, "Harness process was closed");
        // Requested close succeeds after verified process exit even if the
        // controlled termination produces a nonzero status. Unexpected exits
        // are reported separately through ProcessExit.
        self.tree.terminate()?;
        Ok(())
    }
    pub async fn terminate(&self) {
        seal(&self.shared, "Harness process was stopped");
        let _ = self.tree.terminate();
        let mut child = self.child.lock().await;
        let _ = child.start_kill();
        let _ = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
    }
    pub async fn unexpected_exit_status(&self) -> Option<i32> {
        let mut child = self.child.lock().await;
        match tokio::time::timeout(Duration::from_secs(2), child.wait()).await {
            Ok(Ok(status)) => Some(status).and_then(|s| s.code()),
            _ => {
                let _ = self.tree.terminate();
                let _ = child.start_kill();
                tokio::time::timeout(Duration::from_secs(5), child.wait())
                    .await
                    .ok()
                    .and_then(std::result::Result::ok)
                    .and_then(|s| s.code())
            }
        }
    }
}
pub(crate) fn redact(text: &str, secrets: &[String]) -> String {
    let mut text = text.to_owned();
    for secret in secrets.iter().filter(|s| !s.is_empty()) {
        text = text.replace(secret, "[credential]");
        if let Ok(encoded) = serde_json::to_string(secret) {
            let encoded = &encoded[1..encoded.len() - 1];
            if encoded != secret {
                text = text.replace(encoded, "[credential]");
            }
        }
    }
    text
}
// Retain only a possible secret prefix at a batch boundary. This ensures
// chunking cannot make known credentials visible between durable text batches.
fn redact_batch(text: &str, secrets: &[String], final_batch: bool) -> (String, String) {
    let text = redact(text, secrets);
    if final_batch {
        return (text, String::new());
    }
    let mut retained = 0;
    for secret in secrets.iter().filter(|s| !s.is_empty()) {
        let pattern = secret.as_bytes();
        let mut prefix = vec![0; pattern.len()];
        for i in 1..pattern.len() {
            let mut j = prefix[i - 1];
            while j > 0 && pattern[i] != pattern[j] {
                j = prefix[j - 1]
            }
            if pattern[i] == pattern[j] {
                j += 1
            }
            prefix[i] = j;
        }
        let mut matched = 0;
        for byte in text.bytes() {
            while matched > 0 && byte != pattern[matched] {
                matched = prefix[matched - 1]
            }
            if byte == pattern[matched] {
                matched += 1
            }
            if matched == pattern.len() {
                matched = prefix[matched - 1]
            }
        }
        retained = retained.max(matched);
    }
    let split = text.len() - retained;
    (text[..split].into(), text[split..].into())
}
fn seal(shared: &Mutex<Shared>, reason: &str) {
    let mut guard = shared.lock().unwrap();
    if guard.failure.is_none() {
        guard.failure = Some(reason.into());
    }
    for (_, reply) in guard.pending.drain() {
        let _ = reply.send(Err(anyhow!("{reason}")));
    }
    guard.progress.clear();
}
async fn read_frames(
    mut reader: impl AsyncRead + Unpin,
    shared: Arc<Mutex<Shared>>,
    events: mpsc::Sender<Frame>,
) {
    let result: Result<()> = async {
        let mut chunk = [0u8; 8192];
        let mut frame = Vec::new();
        loop {
            let count = reader.read(&mut chunk).await?;
            if count == 0 {
                if !frame.is_empty() {
                    bail!("Harness stdout ended inside a JSONL frame");
                }
                bail!("Harness stdout closed");
            }
            for piece in chunk[..count].split_inclusive(|b| *b == b'\n') {
                if frame.len().saturating_add(piece.len()) > MAX_FRAME + 2 {
                    bail!("Harness stdout frame exceeded 1 MiB");
                }
                frame.extend_from_slice(piece);
                if piece.last() != Some(&b'\n') {
                    continue;
                }
                frame.pop();
                if frame.last() == Some(&b'\r') {
                    frame.pop();
                }
                if frame.is_empty() {
                    continue;
                }
                let value: Value = serde_json::from_slice(&frame)
                    .map_err(|_| anyhow!("Harness stdout is not valid JSONL"))?;
                frame.clear();
                if !value.is_object() {
                    bail!("Harness protocol frame must be an object");
                }
                let reply_id = value
                    .get("id")
                    .and_then(Value::as_str)
                    .filter(|_| value.get("method").is_none())
                    .map(str::to_owned);
                let (reply, progress) = if let Some(id) = reply_id {
                    let mut guard = shared.lock().unwrap();
                    (guard.pending.remove(&id), guard.progress.get(&id).cloned())
                } else {
                    (None, None)
                };
                if let Some(reply) = reply {
                    if let Some(progress) = &progress {
                        progress.store(1, Ordering::Release);
                    }
                    let (tx, rx) = oneshot::channel();
                    if let Some(progress) = &progress {
                        progress.store(2, Ordering::Release);
                    }
                    if events.send(Frame::Barrier(tx)).await.is_err() || rx.await.is_err() {
                        let _ = reply.send(Err(anyhow!(
                            "Harness event journal did not commit before its response"
                        )));
                        bail!("Harness event journal did not commit before its response");
                    }
                    if let Some(progress) = &progress {
                        progress.store(3, Ordering::Release);
                    }
                    let _ = reply.send(Ok(value));
                    if let Some(progress) = &progress {
                        progress.store(4, Ordering::Release);
                    }
                } else if events.send(Frame::Event(value)).await.is_err() {
                    bail!("Harness event consumer was closed");
                }
            }
        }
    }
    .await;
    let reason = result
        .err()
        .map(|e| e.to_string())
        .unwrap_or_else(|| "Harness reader ended".into());
    seal(&shared, &reason);
    let _ = events.send(Frame::Closed(reason)).await;
}

#[cfg(windows)]
pub(crate) struct ProcessTree {
    job: isize,
}
#[cfg(windows)]
impl ProcessTree {
    pub(crate) fn attach(child: &mut Child) -> Result<Self> {
        use windows_sys::Win32::{Foundation::CloseHandle, System::JobObjects::*};
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(std::io::Error::last_os_error().into());
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let handle = child
                .raw_handle()
                .ok_or_else(|| anyhow!("Harness process handle is unavailable"))?;
            if SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of_val(&info) as u32,
            ) == 0
                || AssignProcessToJobObject(job, handle as _) == 0
            {
                let e = std::io::Error::last_os_error();
                CloseHandle(job);
                let _ = child.start_kill();
                return Err(e.into());
            }
            Ok(Self { job: job as isize })
        }
    }
    pub(crate) fn terminate(&self) -> Result<()> {
        unsafe {
            if windows_sys::Win32::System::JobObjects::TerminateJobObject(self.job as _, 1) == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
        }
        Ok(())
    }
}
#[cfg(windows)]
impl Drop for ProcessTree {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.job as _);
        }
    }
}
#[cfg(unix)]
pub(crate) struct ProcessTree {
    pid: u32,
    active: std::sync::atomic::AtomicBool,
}
#[cfg(unix)]
impl ProcessTree {
    pub(crate) fn attach(child: &mut Child) -> Result<Self> {
        Ok(Self {
            pid: child
                .id()
                .ok_or_else(|| anyhow!("Harness process has no pid"))?,
            active: std::sync::atomic::AtomicBool::new(true),
        })
    }
    pub(crate) fn terminate(&self) -> Result<()> {
        use std::sync::atomic::Ordering;
        if !self.active.load(Ordering::Acquire) {
            return Ok(());
        }
        unsafe extern "C" {
            fn kill(pid: i32, signal: i32) -> i32;
        }
        let result = unsafe { kill(-(self.pid as i32), 9) };
        if result != 0 {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() != Some(3) {
                return Err(error.into());
            }
        }
        self.active.store(false, Ordering::Release);
        Ok(())
    }
}
#[cfg(unix)]
impl Drop for ProcessTree {
    fn drop(&mut self) {
        let _ = self.terminate();
    }
}
#[cfg(not(any(windows, unix)))]
pub(crate) struct ProcessTree;
#[cfg(not(any(windows, unix)))]
impl ProcessTree {
    pub(crate) fn attach(_: &mut Child) -> Result<Self> {
        bail!("Retained harness process trees are unsupported on this OS")
    }
    pub(crate) fn terminate(&self) -> Result<()> {
        bail!("Process tree termination is unsupported on this OS")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn actual_native_waiter_labels_missing_reply_and_uncommitted_barrier() {
        let node = crate::infra::tool_discovery::find_command("node").unwrap();
        let home = std::env::temp_dir().join(crate::interface::new_protocol_id("rpc_waiter_stage"));
        std::fs::create_dir_all(&home).unwrap();
        let script = r#"let b='';process.stdin.setEncoding('utf8');process.stdin.on('data',c=>{b+=c;let i;while((i=b.indexOf('\n'))>=0){const q=JSON.parse(b.slice(0,i));b=b.slice(i+1);console.log(JSON.stringify({jsonrpc:'2.0',method:'session/update',params:{sessionId:'owned'}}));if(q.method!=='never_reply')console.log(JSON.stringify({jsonrpc:'2.0',id:q.id,result:{committed:true}}));}});process.stdin.on('end',()=>process.exit(0));"#;
        let mut command = Command::new(super::super::paths::external_path(&node));
        command
            .args(["-e", script])
            .current_dir(&home)
            .env_clear()
            .envs(std::env::vars().filter(|(name, _)| {
                matches!(name.as_str(), "SystemRoot" | "SYSTEMROOT" | "TEMP" | "TMP")
            }));
        let (process, mut events) = JsonProcess::spawn(command, Vec::new()).await.unwrap();
        let missing = process
            .begin_request(json!({"jsonrpc":"2.0","method":"never_reply"}))
            .await
            .unwrap();
        assert!(matches!(
            tokio::time::timeout(Duration::from_secs(3), events.recv())
                .await
                .unwrap(),
            Some(Frame::Event(_))
        ));
        let error = missing
            .wait(Duration::from_millis(25))
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("never_reply") && error.contains("awaiting_native_response"));
        let held = process
            .begin_request(json!({"jsonrpc":"2.0","method":"initialize"}))
            .await
            .unwrap();
        assert!(matches!(events.recv().await, Some(Frame::Event(_))));
        let Some(Frame::Barrier(ack)) = events.recv().await else {
            panic!("native response bypassed observer");
        };
        let error = held
            .wait(Duration::from_millis(25))
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("initialize") && error.contains("awaiting_observer_barrier"));
        ack.send(()).unwrap();
        let accepted = process
            .begin_request(json!({"jsonrpc":"2.0","method":"session/new"}))
            .await
            .unwrap();
        assert!(matches!(events.recv().await, Some(Frame::Event(_))));
        let Some(Frame::Barrier(ack)) = events.recv().await else {
            panic!("observer barrier missing");
        };
        ack.send(()).unwrap();
        assert_eq!(
            accepted.wait(Duration::from_secs(3)).await.unwrap()["result"]["committed"],
            true
        );
        assert!(process.shared.lock().unwrap().progress.is_empty());
        process.close().await.unwrap();
        std::fs::remove_dir_all(home).unwrap();
    }
    #[tokio::test]
    async fn fragmented_frames_pair_only_response_ids() {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (tx, rx) = oneshot::channel();
        shared.lock().unwrap().pending.insert("owned".into(), tx);
        let (mut w, r) = tokio::io::duplex(64);
        let (et, mut er) = mpsc::channel(4);
        tokio::spawn(read_frames(r, shared, et));
        w.write_all(b"{\"id\":\"owned\",\"res").await.unwrap();
        w.write_all(b"ult\":1}\r\n{\"id\":\"owned\",\"method\":\"ask\"}\n")
            .await
            .unwrap();
        if let Some(Frame::Barrier(ack)) = er.recv().await {
            ack.send(()).unwrap()
        } else {
            panic!("response bypassed journal barrier")
        };
        assert_eq!(rx.await.unwrap().unwrap()["result"], 1);
        assert!(matches!(er.recv().await,Some(Frame::Event(v)) if v["method"]=="ask"));
    }
    #[tokio::test]
    async fn oversized_unterminated_frame_fails() {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (mut w, r) = tokio::io::duplex(8192);
        let (tx, mut rx) = mpsc::channel(4);
        tokio::spawn(read_frames(r, shared, tx));
        tokio::spawn(async move {
            let _ = w.write_all(&vec![b'x'; MAX_FRAME + 3]).await;
        });
        assert!(
            matches!(rx.recv().await,Some(Frame::Closed(e)) if e.contains("bound") || e.contains("MiB"))
        );
    }
    #[test]
    fn diagnostic_redaction() {
        assert_eq!(
            redact("secret-token", &["secret-token".into()]),
            "[credential]"
        );
    }
    #[test]
    fn credential_redaction_survives_every_stream_boundary() {
        for secret in ["stardust-keyless-probe", "密钥🙂secret"] {
            for split in secret
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(secret.len()))
            {
                let (first, tail) = redact_batch(
                    &format!("before {}", &secret[..split]),
                    &[secret.into()],
                    false,
                );
                let (second, tail) = redact_batch(
                    &format!("{tail}{} after", &secret[split..]),
                    &[secret.into()],
                    true,
                );
                let visible = format!("{first}{second}");
                assert!(!visible.contains(secret), "split={split}");
                assert_eq!(visible, "before [credential] after");
                assert!(tail.is_empty());
            }
        }
        let (shown, held) = redact_batch(
            "safe stardust-keyless-",
            &["stardust-keyless-probe".into()],
            false,
        );
        assert_eq!(shown, "safe ");
        assert_eq!(held, "stardust-keyless-");
    }
}
