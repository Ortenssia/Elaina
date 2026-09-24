//! Persistent, optional CPU embedding worker. Loading never blocks a Talk turn.

use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex as AsyncMutex;
use tokio::time::timeout;

use crate::infra::loader::paths::get_project_root;
use crate::{AppError, Result};

pub const LOCAL_E5_PROVIDER: &str = "local_e5_small";
pub const LOCAL_E5_MODEL: &str = "intfloat/multilingual-e5-small";
const EMBED_TIMEOUT: Duration = Duration::from_secs(10);
const START_TIMEOUT: Duration = Duration::from_secs(120);

type SharedWorker = Arc<AsyncMutex<Worker>>;

enum State {
    Unstarted,
    Starting,
    Ready(SharedWorker),
    Failed,
}

#[derive(Clone)]
pub struct LocalE5Embedder {
    state: Arc<Mutex<State>>,
    index_started: Arc<AtomicBool>,
    index_ready: Arc<AtomicBool>,
}

struct Worker {
    _child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl LocalE5Embedder {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(State::Unstarted)),
            index_started: Arc::new(AtomicBool::new(false)),
            index_ready: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn begin_indexing(&self) -> bool {
        !self.index_started.swap(true, Ordering::AcqRel)
    }

    pub fn mark_index_ready(&self) {
        self.index_ready.store(true, Ordering::Release);
    }

    pub fn is_index_ready(&self) -> bool {
        self.index_ready.load(Ordering::Acquire) && self.is_ready()
    }

    /// Starts loading in a background task on first use and returns immediately.
    pub fn is_ready(&self) -> bool {
        self.ready_worker().is_some()
    }

    fn ready_worker(&self) -> Option<SharedWorker> {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        match &*state {
            State::Ready(worker) => Some(worker.clone()),
            State::Starting | State::Failed => None,
            State::Unstarted => {
                *state = State::Starting;
                let shared = self.state.clone();
                tokio::spawn(async move {
                    match timeout(START_TIMEOUT, Worker::start()).await {
                        Ok(Ok(worker)) => {
                            tracing::info!("Local E5 semantic retrieval is ready");
                            *shared.lock().unwrap_or_else(|error| error.into_inner()) =
                                State::Ready(Arc::new(AsyncMutex::new(worker)));
                        }
                        Ok(Err(error)) => {
                            tracing::warn!(%error, "Local E5 unavailable; keyword lore retrieval remains active");
                            *shared.lock().unwrap_or_else(|error| error.into_inner()) =
                                State::Failed;
                        }
                        Err(_) => {
                            tracing::warn!(
                                "Local E5 startup timed out; keyword lore retrieval remains active"
                            );
                            *shared.lock().unwrap_or_else(|error| error.into_inner()) =
                                State::Failed;
                        }
                    }
                });
                None
            }
        }
    }

    pub async fn embed_batch(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        let worker = self
            .ready_worker()
            .ok_or_else(|| AppError::Other("Local E5 worker is loading or unavailable".into()))?;
        let result = timeout(EMBED_TIMEOUT, worker.lock().await.embed_batch(texts)).await;
        match result {
            Ok(Ok(embeddings)) => Ok(embeddings),
            outcome => {
                *self.state.lock().unwrap_or_else(|error| error.into_inner()) = State::Failed;
                Err(AppError::Other(format!(
                    "Local E5 worker failed: {outcome:?}"
                )))
            }
        }
    }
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
        command
            .arg("-u")
            .arg(script)
            .arg(model_dir)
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
