//! Background indexing of knowledge chunks: every chunk of a live knowledge
//! base's current members gets a vector from the embedder. Batches stay
//! small so another caller of the same model waits at most one batch.
//! Progress and failures are published as `knowledge_index` events and can
//! be read as a status.
use crate::infra::database::postgres_workbench::knowledge_index::ChunkVector;
use crate::infra::database::postgres_workbench::PostgresWorkbenchRepository;
use crate::interface::bus::EventBus;
use crate::interface::embedding::{EmbedRole, EmbedderState, TextEmbedder};
use crate::interface::{new_protocol_id, EventKind, ObjectEvent, OperationStatus};
use crate::Result;
use serde::Serialize;
use serde_json::json;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

/// Chunks embedded per request.
pub const INDEX_BATCH: usize = 8;
const LOADING_POLL: Duration = Duration::from_secs(2);
const RETRY_DELAY: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IndexState {
    /// Every member chunk has a vector; waiting for changes.
    Idle,
    /// Waiting for the model to load.
    Loading,
    Indexing,
    /// The model or the store failed; retried later or on request.
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeProgress {
    pub knowledge_id: String,
    pub revision: u64,
    pub chunks: usize,
    pub embedded: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeIndexStatus {
    /// The embedder identity the vectors belong to.
    pub embedder: String,
    pub state: IndexState,
    pub error: Option<String>,
    pub knowledge: Vec<KnowledgeProgress>,
}

/// How a pass ended.
enum Outcome {
    /// Nothing is pending; wait for a change.
    Done,
    /// Try again after the delay, or sooner when woken.
    Retry(Duration),
}

pub struct KnowledgeIndexer {
    store: Arc<PostgresWorkbenchRepository>,
    embedder: Arc<dyn TextEmbedder>,
    bus: EventBus,
    wake: Notify,
    state: Mutex<(IndexState, Option<String>)>,
    published: Mutex<Option<KnowledgeIndexStatus>>,
}

impl KnowledgeIndexer {
    /// Starts indexing after `delay`, then whenever woken.
    pub fn start(
        store: Arc<PostgresWorkbenchRepository>,
        embedder: Arc<dyn TextEmbedder>,
        bus: EventBus,
        delay: Duration,
    ) -> Arc<Self> {
        let indexer = Arc::new(Self {
            store,
            embedder,
            bus,
            wake: Notify::new(),
            state: Mutex::new((IndexState::Idle, None)),
            published: Mutex::new(None),
        });
        let worker = indexer.clone();
        tokio::spawn(async move {
            worker.wait(delay).await;
            loop {
                match worker.pass().await {
                    Outcome::Done => worker.wake.notified().await,
                    Outcome::Retry(delay) => worker.wait(delay).await,
                }
            }
        });
        indexer
    }

    pub fn embedder(&self) -> &Arc<dyn TextEmbedder> {
        &self.embedder
    }

    /// Runs a pass soon: the membership changed or the user asked to retry.
    pub fn wake(&self) {
        self.wake.notify_one();
    }

    pub fn status(&self) -> Result<KnowledgeIndexStatus> {
        let (state, error) = self
            .state
            .lock()
            .map(|state| state.clone())
            .unwrap_or((IndexState::Unavailable, None));
        Ok(KnowledgeIndexStatus {
            embedder: self.embedder.identity().to_owned(),
            state,
            error,
            knowledge: self
                .store
                .knowledge_coverage(self.embedder.identity())?
                .into_iter()
                .map(|row| KnowledgeProgress {
                    knowledge_id: row.knowledge_id,
                    revision: row.revision,
                    chunks: row.chunks,
                    embedded: row.embedded,
                })
                .collect(),
        })
    }

    async fn wait(&self, delay: Duration) {
        tokio::select! {
            _ = tokio::time::sleep(delay) => {}
            _ = self.wake.notified() => {}
        }
    }

    fn set(&self, state: IndexState, error: Option<String>) {
        if let Ok(mut current) = self.state.lock() {
            *current = (state, error);
        }
        self.publish();
    }

    /// Sends the status when it differs from the last one sent.
    fn publish(&self) {
        let status = match self.status() {
            Ok(status) => status,
            Err(error) => {
                tracing::warn!("Knowledge index status is unreadable: {error}");
                return;
            }
        };
        let Ok(mut published) = self.published.lock() else {
            return;
        };
        if published.as_ref() == Some(&status) {
            return;
        }
        self.bus.emit_object(
            ObjectEvent::new(
                new_protocol_id("evt"),
                "service.stardust.resources",
                EventKind::OutputDelta,
            )
            .with_target("ui.frontend")
            .with_status(OperationStatus::Delta)
            .with_payload(json!({"owner": "stardust", "workspace": "resources",
                                 "event": "knowledge_index", "status": status})),
        );
        *published = Some(status);
    }

    async fn pass(&self) -> Outcome {
        let identity = self.embedder.identity().to_owned();
        loop {
            let pending = match self.store.pending_knowledge_chunks(&identity, INDEX_BATCH) {
                Ok(pending) => pending,
                Err(error) => return self.unavailable(error.to_string()),
            };
            if pending.is_empty() {
                if let Err(error) = self.store.drop_other_chunk_embeddings(&identity) {
                    tracing::warn!("Old knowledge vectors were not removed: {error}");
                }
                self.set(IndexState::Idle, None);
                return Outcome::Done;
            }
            let texts: Vec<String> = pending.iter().map(|chunk| chunk.text.clone()).collect();
            match self.embedder.embed(EmbedRole::Passage, &texts).await {
                Ok(vectors) if vectors.len() == pending.len() => {
                    let rows: Vec<ChunkVector> = pending
                        .into_iter()
                        .zip(vectors)
                        .map(|(chunk, vector)| ChunkVector {
                            source: chunk.source,
                            chunk_index: chunk.chunk_index,
                            vector,
                        })
                        .collect();
                    if let Err(error) = self.store.store_chunk_embeddings(&identity, &rows) {
                        return self.unavailable(error.to_string());
                    }
                    self.set(IndexState::Indexing, None);
                }
                Ok(_) => {
                    return self.unavailable(
                        "The embedder returned a vector count that does not match".into(),
                    )
                }
                Err(error) => match self.embedder.state() {
                    EmbedderState::Unavailable(reason) => return self.unavailable(reason),
                    EmbedderState::Ready => return self.unavailable(error.to_string()),
                    // Starting, or released between batches: demand loads it.
                    EmbedderState::Idle | EmbedderState::Loading => {
                        self.set(IndexState::Loading, None);
                        tokio::time::sleep(LOADING_POLL).await;
                    }
                },
            }
            tokio::task::yield_now().await;
        }
    }

    fn unavailable(&self, reason: String) -> Outcome {
        tracing::warn!("Knowledge indexing paused: {reason}");
        self.set(IndexState::Unavailable, Some(reason));
        Outcome::Retry(RETRY_DELAY)
    }
}
