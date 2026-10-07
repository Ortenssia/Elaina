//! Demand-loaded CPU embeddings with bounded residency. Cold turns use keywords.
//! One worker serves Lumos memory (raw `embed_batch` with its own prefixes)
//! and, through `TextEmbedder`, the Workbench.

use crate::infra::loader::paths::get_project_root;
use crate::interface::embedding::{EmbedRole, EmbedderState, TextEmbedder};
use crate::{AppError, Result};
use futures::future::BoxFuture;
use serde_json::{json, Value};
use std::process::Stdio;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex as AsyncMutex;
use tokio::task::AbortHandle;
use tokio::time::timeout;

pub const LOCAL_E5_PROVIDER: &str = "local_e5_small";
pub const LOCAL_E5_MODEL: &str = "intfloat/multilingual-e5-small";
/// The port identity: the model and its `query: `/`passage: ` scheme, named
/// like Lumos's cache namespace for the same inputs.
pub const LOCAL_E5_IDENTITY: &str = "local-e5::intfloat/multilingual-e5-small::prefix-v1";
const EMBED_TIMEOUT: Duration = Duration::from_secs(10);
const START_TIMEOUT: Duration = Duration::from_secs(120);
const IDLE_TIMEOUT: Duration = Duration::from_secs(300);
const RETRY_DELAY: Duration = Duration::from_secs(60);
type SharedWorker = Arc<AsyncMutex<Worker>>;
type Starter = Arc<dyn Fn() -> BoxFuture<'static, Result<Worker>> + Send + Sync>;

enum Phase {
    Dormant,
    Starting(AbortHandle),
    Ready(SharedWorker),
    // Weak ownership prevents a release from killing a request already admitted.
    // New demand cannot create a second model until the old lease is gone.
    Draining(Weak<AsyncMutex<Worker>>, Option<Instant>),
    Failed(Instant),
}
struct State {
    phase: Phase,
    epoch: u64,
    last_use: Instant,
    index_started: bool,
    index_ready: bool,
    /// Why the last start or request failed, for the port's state.
    last_error: Option<String>,
}
impl Drop for State {
    fn drop(&mut self) {
        if let Phase::Starting(task) = &self.phase {
            task.abort();
        }
    }
}
#[derive(Clone)]
pub struct LocalE5Embedder {
    state: Arc<Mutex<State>>,
    start: Starter,
    idle_timeout: Duration,
    generation: Option<u64>,
}
struct Worker {
    _child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl LocalE5Embedder {
    pub fn new() -> Self {
        Self::with_starter(Arc::new(|| Box::pin(Worker::start())), IDLE_TIMEOUT)
    }
    fn with_starter(start: Starter, idle_timeout: Duration) -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                phase: Phase::Dormant,
                epoch: 0,
                last_use: Instant::now(),
                index_started: false,
                index_ready: false,
                last_error: None,
            })),
            start,
            idle_timeout,
            generation: None,
        }
    }
    /// Demand, not observation, starts loading. Returns a generation for the
    /// background indexer so release/reload cannot publish an obsolete result.
    pub fn begin_indexing(&self) -> Option<u64> {
        let (epoch, _) = self.demand()?;
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.epoch != epoch || state.index_started || state.index_ready {
            return None;
        }
        state.index_started = true;
        Some(epoch)
    }
    pub fn for_generation(&self, epoch: u64) -> Self {
        Self {
            generation: Some(epoch),
            ..self.clone()
        }
    }
    pub fn finish_indexing(&self, epoch: u64, success: bool) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.epoch == epoch && matches!(state.phase, Phase::Ready(_)) {
            state.index_started = false;
            state.index_ready = success;
        }
    }
    pub fn is_current(&self, epoch: u64) -> bool {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.epoch == epoch && matches!(state.phase, Phase::Starting(_) | Phase::Ready(_))
    }
    pub fn is_ready(&self) -> bool {
        matches!(
            self.state.lock().unwrap_or_else(|e| e.into_inner()).phase,
            Phase::Ready(_)
        )
    }
    pub fn is_index_ready(&self) -> bool {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.index_ready && matches!(state.phase, Phase::Ready(_))
    }
    fn demand(&self) -> Option<(u64, Option<SharedWorker>)> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if self.generation.is_some_and(|epoch| {
            epoch != state.epoch || !matches!(state.phase, Phase::Ready(_) | Phase::Starting(_))
        }) {
            return None;
        }
        if let Phase::Draining(worker, retry) = &state.phase {
            if worker.strong_count() != 0 {
                return None;
            }
            state.phase = retry.map(Phase::Failed).unwrap_or(Phase::Dormant);
        }
        if let Phase::Failed(retry) = state.phase {
            if Instant::now() < retry {
                return None;
            }
            state.phase = Phase::Dormant;
        }
        state.last_use = Instant::now();
        match &state.phase {
            Phase::Ready(worker) => return Some((state.epoch, Some(worker.clone()))),
            Phase::Starting(_) => return Some((state.epoch, None)),
            Phase::Dormant => {}
            _ => return None,
        }
        state.epoch += 1;
        state.index_started = false;
        state.index_ready = false;
        let epoch = state.epoch;
        let shared = Arc::downgrade(&self.state);
        let start = self.start.clone();
        let idle_timeout = self.idle_timeout;
        let task = tokio::spawn(async move {
            let result = timeout(START_TIMEOUT, start()).await;
            let Some(owner) = shared.upgrade() else {
                return;
            };
            {
                let mut state = owner.lock().unwrap_or_else(|e| e.into_inner());
                if state.epoch != epoch || !matches!(state.phase, Phase::Starting(_)) {
                    return;
                }
                match result {
                    Ok(Ok(worker)) => {
                        state.phase = Phase::Ready(Arc::new(AsyncMutex::new(worker)));
                        state.last_use = Instant::now();
                        state.last_error = None;
                        tracing::info!("Local E5 loaded on semantic demand");
                    }
                    outcome => {
                        let reason = match outcome {
                            Ok(Err(error)) => error.to_string(),
                            _ => "Local E5 model load timed out".to_string(),
                        };
                        tracing::warn!(error = %reason, "Local E5 unavailable; keyword fallback, retry after backoff");
                        state.phase = Phase::Failed(Instant::now() + RETRY_DELAY);
                        state.index_started = false;
                        state.last_error = Some(reason);
                        return;
                    }
                }
            }
            drop(owner);
            // Weak references avoid keeping an unused MemoryService/model alive.
            loop {
                tokio::time::sleep(idle_timeout.min(Duration::from_secs(30))).await;
                let Some(owner) = shared.upgrade() else {
                    return;
                };
                let mut state = owner.lock().unwrap_or_else(|e| e.into_inner());
                if state.epoch != epoch || !matches!(state.phase, Phase::Ready(_)) {
                    return;
                }
                if expire_idle(&mut state, Instant::now(), idle_timeout) {
                    tracing::info!("Local E5 unloaded after idle timeout");
                    return;
                }
            }
        });
        state.phase = Phase::Starting(task.abort_handle());
        Some((epoch, None))
    }
    /// Release is nonblocking. A started request owns its lease through response
    /// or timeout; dropping a caller cannot cancel a half-written JSON exchange.
    pub fn release(&self) -> &'static str {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.epoch += 1;
        state.index_started = false;
        state.index_ready = false;
        match std::mem::replace(&mut state.phase, Phase::Dormant) {
            Phase::Starting(task) => {
                task.abort();
                "loading_cancelled"
            }
            Phase::Ready(worker) => {
                let active = Arc::strong_count(&worker) > 1;
                state.phase = Phase::Draining(Arc::downgrade(&worker), None);
                if active {
                    "after_active_request"
                } else {
                    "unloading"
                }
            }
            Phase::Draining(worker, _) if worker.strong_count() > 0 => {
                state.phase = Phase::Draining(worker, None);
                "after_active_request"
            }
            _ => "already_unloaded",
        }
    }
    pub async fn embed_batch(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        let (epoch, worker) = self
            .demand()
            .ok_or_else(|| AppError::Other("Local E5 unavailable".into()))?;
        let worker = worker.ok_or_else(|| AppError::Other("Local E5 loading".into()))?;
        let shared = Arc::downgrade(&self.state);
        let texts = texts.to_vec();
        tokio::spawn(async move {
            let result = timeout(EMBED_TIMEOUT, async {
                worker.lock().await.embed_batch(&texts).await
            })
            .await;
            if let Some(owner) = shared.upgrade() {
                let mut state = owner.lock().unwrap_or_else(|e| e.into_inner());
                if state.epoch == epoch {
                    state.last_use = Instant::now();
                    if !matches!(&result, Ok(Ok(_))) {
                        state.last_error = Some(match &result {
                            Ok(Err(error)) => error.to_string(),
                            _ => "Local E5 inference timed out".to_string(),
                        });
                        state.index_started = false;
                        state.index_ready = false;
                        state.phase = Phase::Draining(
                            Arc::downgrade(&worker),
                            Some(Instant::now() + RETRY_DELAY),
                        );
                    }
                }
            }
            result.map_err(|_| AppError::Other("Local E5 inference timed out".into()))?
        })
        .await
        .map_err(|e| AppError::Other(format!("Local E5 task failed: {e}")))?
    }
}
/// The model's inputs for `texts` in `role`.
fn prefixed(role: EmbedRole, texts: &[String]) -> Vec<String> {
    let prefix = match role {
        EmbedRole::Query => "query: ",
        EmbedRole::Passage => "passage: ",
    };
    texts
        .iter()
        .map(|text| format!("{prefix}{}", text.trim()))
        .collect()
}
impl TextEmbedder for LocalE5Embedder {
    fn identity(&self) -> &str {
        LOCAL_E5_IDENTITY
    }
    fn state(&self) -> EmbedderState {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        match &state.phase {
            Phase::Dormant => EmbedderState::Idle,
            Phase::Starting(_) => EmbedderState::Loading,
            Phase::Ready(_) => EmbedderState::Ready,
            Phase::Draining(_, Some(retry)) | Phase::Failed(retry) if Instant::now() < *retry => {
                EmbedderState::Unavailable(
                    state
                        .last_error
                        .clone()
                        .unwrap_or_else(|| "Local E5 is unavailable".into()),
                )
            }
            Phase::Draining(..) | Phase::Failed(_) => EmbedderState::Idle,
        }
    }
    fn embed<'a>(
        &'a self,
        role: EmbedRole,
        texts: &'a [String],
    ) -> BoxFuture<'a, Result<Vec<Vec<f32>>>> {
        Box::pin(async move { self.embed_batch(&prefixed(role, texts)).await })
    }
}
fn expire_idle(state: &mut State, now: Instant, idle: Duration) -> bool {
    let idle_worker =
        matches!(&state.phase, Phase::Ready(worker) if Arc::strong_count(worker) == 1);
    if !idle_worker || now.saturating_duration_since(state.last_use) < idle {
        return false;
    }
    state.phase = Phase::Dormant;
    state.epoch += 1;
    state.index_started = false;
    state.index_ready = false;
    true
}

impl Worker {
    async fn start() -> Result<Self> {
        let root = get_project_root();
        let script = root.join("Tool/embedding/local_e5_worker.py");
        let model_dir = root.join("Data/Models/Embeddings/multilingual-e5-small");
        if !model_dir.join("model.safetensors").is_file() || !script.is_file() {
            return Err(AppError::NotFound(format!(
                "Local E5 files missing: {}",
                model_dir.display()
            )));
        }
        let interpreter = std::env::var("ELAINA_EMBEDDING_PYTHON")
            .unwrap_or_else(|_| if cfg!(windows) { "python" } else { "python3" }.into());
        let mut command = Command::new(interpreter);
        command.arg("-u").arg(script).arg(model_dir);
        Self::start_command(command).await
    }

    async fn start_command(mut command: Command) -> Result<Self> {
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command
            .spawn()
            .map_err(|error| AppError::Other(error.to_string()))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| AppError::Other("E5 stdin unavailable".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AppError::Other("E5 stdout unavailable".into()))?;
        let mut worker = Self {
            _child: child,
            stdin,
            stdout: BufReader::new(stdout),
            next_id: 0,
        };
        let mut line = String::new();
        worker
            .stdout
            .read_line(&mut line)
            .await
            .map_err(|error| AppError::Other(error.to_string()))?;
        let ready: Value =
            serde_json::from_str(&line).map_err(|error| AppError::Parse(error.to_string()))?;
        if ready["status"] != "ready" || ready["dimension"] != 384 {
            return Err(AppError::Other(format!("E5 startup failed: {ready}")));
        }
        Ok(worker)
    }

    async fn embed_batch(&mut self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        let mut result = Vec::with_capacity(texts.len());
        for chunk in texts.chunks(64) {
            self.next_id += 1;
            let request = json!({"id": self.next_id, "texts": chunk});
            self.stdin
                .write_all(request.to_string().as_bytes())
                .await
                .map_err(|error| AppError::Other(error.to_string()))?;
            self.stdin
                .write_all(b"\n")
                .await
                .map_err(|error| AppError::Other(error.to_string()))?;
            self.stdin
                .flush()
                .await
                .map_err(|error| AppError::Other(error.to_string()))?;
            let mut line = String::new();
            if self
                .stdout
                .read_line(&mut line)
                .await
                .map_err(|error| AppError::Other(error.to_string()))?
                == 0
            {
                return Err(AppError::Other("E5 worker exited".into()));
            }
            let response: Value =
                serde_json::from_str(&line).map_err(|error| AppError::Parse(error.to_string()))?;
            if response["id"] != self.next_id {
                return Err(AppError::Other("E5 response ID mismatch".into()));
            }
            let embeddings: Vec<Vec<f32>> = serde_json::from_value(response["embeddings"].clone())
                .map_err(|_| AppError::Other(format!("E5 inference failed: {response}")))?;
            if embeddings.len() != chunk.len() || embeddings.iter().any(|value| value.len() != 384)
            {
                return Err(AppError::Other("E5 embedding dimensions mismatch".into()));
            }
            result.extend(embeddings);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn the_port_prefixes_queries_and_passages_like_lumos() {
        let texts = vec![" 旅行 ".to_owned(), "line one\nline two".to_owned()];
        assert_eq!(
            prefixed(EmbedRole::Query, &texts),
            ["query: 旅行", "query: line one\nline two"]
        );
        assert_eq!(
            prefixed(EmbedRole::Passage, &texts)[1],
            "passage: line one\nline two"
        );
        assert_eq!(LocalE5Embedder::new().identity(), LOCAL_E5_IDENTITY);
        assert!(LOCAL_E5_IDENTITY.contains(LOCAL_E5_MODEL));
    }

    fn fixture(idle: Duration) -> (LocalE5Embedder, Arc<AtomicUsize>) {
        let starts = Arc::new(AtomicUsize::new(0));
        let counter = starts.clone();
        let start: Starter = Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
            Box::pin(async {
                let interpreter = std::env::var("ELAINA_EMBEDDING_PYTHON")
                    .unwrap_or_else(|_| if cfg!(windows) { "python" } else { "python3" }.into());
                let mut command = Command::new(interpreter);
                command.args([
                    "-u",
                    "-c",
                    r#"import json,sys,time
print(json.dumps({'status':'ready','dimension':384}),flush=True)
for line in sys.stdin:
 r=json.loads(line)
 if r['texts']==['slow']: time.sleep(0.15)
 print(json.dumps({'id':r['id'],'embeddings':[[0.1]*384 for _ in r['texts']]}),flush=True)
"#,
                ]);
                Worker::start_command(command).await
            })
        });
        (LocalE5Embedder::with_starter(start, idle), starts)
    }
    async fn wait_ready(local: &LocalE5Embedder) {
        timeout(START_TIMEOUT + Duration::from_secs(5), async {
            while !local.is_ready() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("worker ready");
    }
    async fn worker(local: &LocalE5Embedder) -> SharedWorker {
        match &local.state.lock().unwrap().phase {
            Phase::Ready(worker) => worker.clone(),
            _ => panic!("not ready"),
        }
    }
    #[tokio::test]
    async fn observations_are_passive_and_idle_timer_unloads() {
        let (local, starts) = fixture(Duration::from_millis(100));
        for _ in 0..10 {
            assert!(!local.is_ready());
            assert!(!local.is_index_ready());
        }
        tokio::task::yield_now().await;
        assert_eq!(starts.load(Ordering::SeqCst), 0);
        local.begin_indexing().unwrap();
        wait_ready(&local).await;
        assert_eq!(
            local.embed_batch(&["query: hello".into()]).await.unwrap()[0].len(),
            384
        );
        timeout(Duration::from_secs(5), async {
            while local.is_ready() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(starts.load(Ordering::SeqCst), 1);
        local.begin_indexing().unwrap();
        wait_ready(&local).await;
        assert_eq!(starts.load(Ordering::SeqCst), 2);
        local.release();
    }
    #[tokio::test]
    async fn release_drains_admitted_request_and_rejects_stale_indexer() {
        let (local, starts) = fixture(IDLE_TIMEOUT);
        let epoch = local.begin_indexing().unwrap();
        let old = local.for_generation(epoch);
        wait_ready(&local).await;
        let held = worker(&local).await;
        let lock = held.lock().await;
        let request_local = local.clone();
        let request =
            tokio::spawn(async move { request_local.embed_batch(&["slow".into()]).await });
        while Arc::strong_count(&held) < 3 {
            tokio::task::yield_now().await;
        }
        assert_eq!(local.release(), "after_active_request");
        assert!(local.begin_indexing().is_none());
        assert!(old.embed_batch(&["stale".into()]).await.is_err());
        old.finish_indexing(epoch, true);
        assert!(!local.is_index_ready());
        drop(lock);
        drop(held);
        assert!(request.await.unwrap().is_ok());
        local.begin_indexing().unwrap();
        wait_ready(&local).await;
        assert_eq!(starts.load(Ordering::SeqCst), 2);
        assert!(old.embed_batch(&["stale".into()]).await.is_err());
        local.release();
    }
    #[tokio::test]
    async fn release_cancels_startup_and_failure_has_retry_backoff() {
        let starts = Arc::new(AtomicUsize::new(0));
        let counter = starts.clone();
        let local = LocalE5Embedder::with_starter(
            Arc::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
                Box::pin(async { futures::future::pending().await })
            }),
            IDLE_TIMEOUT,
        );
        let epoch = local.begin_indexing().unwrap();
        tokio::task::yield_now().await;
        assert_eq!(local.release(), "loading_cancelled");
        assert!(!local.is_current(epoch));
        assert!(!local.is_ready());
        assert_eq!(starts.load(Ordering::SeqCst), 1);
        let fail = LocalE5Embedder::with_starter(
            Arc::new(|| Box::pin(async { Err(AppError::Other("fixture load failure".into())) })),
            IDLE_TIMEOUT,
        );
        fail.begin_indexing().unwrap();
        tokio::task::yield_now().await;
        assert!(fail.begin_indexing().is_none());
        {
            fail.state.lock().unwrap().phase = Phase::Failed(Instant::now());
        }
        assert!(fail.begin_indexing().is_some());
        fail.release();
    }
    #[tokio::test]
    async fn cancelled_caller_does_not_desynchronize_worker() {
        let (local, _) = fixture(IDLE_TIMEOUT);
        local.begin_indexing().unwrap();
        wait_ready(&local).await;
        let held = worker(&local).await;
        let request_local = local.clone();
        let request =
            tokio::spawn(async move { request_local.embed_batch(&["slow".into()]).await });
        while Arc::strong_count(&held) < 3 {
            tokio::task::yield_now().await;
        }
        request.abort();
        assert!(local.embed_batch(&["next".into()]).await.is_ok());
        drop(held);
        local.release();
    }
    #[cfg(any(windows, target_os = "linux"))]
    fn exited(pid: u32) -> bool {
        #[cfg(windows)]
        {
            use windows_sys::Win32::{
                Foundation::CloseHandle,
                System::Threading::{OpenProcess, WaitForSingleObject},
            };
            unsafe {
                let handle = OpenProcess(0x00100000, 0, pid);
                if handle.is_null() {
                    return true;
                }
                let result = WaitForSingleObject(handle, 0);
                CloseHandle(handle);
                result == 0
            }
        }
        #[cfg(target_os = "linux")]
        {
            !std::path::Path::new(&format!("/proc/{pid}")).exists()
        }
    }
    #[tokio::test]
    #[ignore = "requires provisioned local E5 weights and Python dependencies"]
    #[cfg(any(windows, target_os = "linux"))]
    async fn real_model_releases_process_and_reloads() {
        let local = LocalE5Embedder::new();
        assert!(!local.is_ready());
        for cycle in 0..2 {
            local.begin_indexing().unwrap();
            wait_ready(&local).await;
            let held = worker(&local).await;
            let pid = held.lock().await._child.id().unwrap();
            drop(held);
            assert!(!exited(pid));
            let vector = local
                .embed_batch(&["query: 伊蕾娜为什么成为魔女".into()])
                .await
                .unwrap();
            assert_eq!(vector[0].len(), 384);
            assert!(vector[0].iter().all(|v| v.is_finite()));
            assert_eq!(local.release(), "unloading");
            timeout(Duration::from_secs(10), async {
                while !exited(pid) {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .expect("owned E5 process must exit");
            println!("E5_REAL_CYCLE cycle={cycle} pid={pid} dimensions=384 exited=true");
        }
    }
}
