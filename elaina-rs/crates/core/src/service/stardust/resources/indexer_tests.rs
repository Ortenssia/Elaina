//! The knowledge indexer against real PostgreSQL (isolated schema), the
//! fixture embedder and a scripted one.
use super::indexer::{IndexState, KnowledgeIndexStatus, KnowledgeIndexer};
use super::StardustResourcesService;
use crate::domain::stardust::resources::{ResourceRecord, ResourceRef};
use crate::infra::database::postgres_workbench::PostgresWorkbenchRepository;
use crate::infra::embedding::fixture::{fixture_vector, FixtureEmbedder, FIXTURE_IDENTITY};
use crate::interface::bus::EventBus;
use crate::interface::embedding::{EmbedRole, EmbedderState, TextEmbedder};
use crate::interface::event_types::AppEvent;
use crate::AppError;
use futures::future::BoxFuture;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::broadcast::Receiver;

fn setup() -> (
    Arc<PostgresWorkbenchRepository>,
    Arc<StardustResourcesService>,
) {
    let store = Arc::new(PostgresWorkbenchRepository::new_for_tests().unwrap());
    (store.clone(), StardustResourcesService::new(store))
}

fn member(record: &ResourceRecord) -> ResourceRef {
    ResourceRef {
        id: record.id.clone(),
        revision: record.current_revision,
    }
}

async fn until(
    indexer: &KnowledgeIndexer,
    what: &str,
    done: impl Fn(&KnowledgeIndexStatus) -> bool,
) -> KnowledgeIndexStatus {
    for _ in 0..600 {
        let status = indexer.status().unwrap();
        if done(&status) {
            return status;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the index never became {what}: {:?}", indexer.status());
}

fn complete(status: &KnowledgeIndexStatus) -> bool {
    status.state == IndexState::Idle
        && status
            .knowledge
            .iter()
            .all(|knowledge| knowledge.embedded == knowledge.chunks)
}

fn index_events(events: &mut Receiver<AppEvent>) -> Vec<Value> {
    let mut found = vec![];
    loop {
        match events.try_recv() {
            Ok(AppEvent::Object(event)) if event.payload["event"] == "knowledge_index" => {
                assert_eq!(event.payload["workspace"], "resources");
                found.push(event.payload["status"].clone());
            }
            Ok(_) => {}
            Err(_) => return found,
        }
    }
}

#[tokio::test]
async fn the_indexer_covers_current_members_and_follows_changes() {
    let (store, resources) = setup();
    let (bus, _) = EventBus::new(256);
    let mut events = bus.subscribe();
    let alpha = resources
        .create_note("Alpha", &"alpha line of text\n".repeat(120))
        .unwrap();
    let beta = resources.create_note("Beta", "beta").unwrap();
    let knowledge = resources
        .create_knowledge("KB", vec![member(&alpha), member(&beta)])
        .unwrap();
    assert!(
        resources.knowledge_index_status().is_err(),
        "no indexer yet"
    );
    let indexer = KnowledgeIndexer::start(
        store.clone(),
        Arc::new(FixtureEmbedder),
        bus,
        Duration::ZERO,
    );
    resources.attach_indexer(indexer.clone()).unwrap();
    assert!(resources.attach_indexer(indexer.clone()).is_err());
    let done = until(&indexer, "complete", complete).await;
    assert_eq!(done.embedder, FIXTURE_IDENTITY);
    assert!(done.knowledge[0].chunks >= 3, "{done:?}");
    let sent = index_events(&mut events);
    assert!(sent.iter().any(|status| status["state"] == "indexing"));
    let last = sent.last().unwrap();
    assert_eq!(last["state"], "idle");
    assert_eq!(
        last["knowledge"][0]["embedded"],
        last["knowledge"][0]["chunks"]
    );

    // A membership change wakes the indexer; a deleted base leaves the status.
    let gamma = resources.create_note("Gamma", "gamma").unwrap();
    resources
        .update_knowledge(&knowledge.id, 1, "KB", vec![member(&beta), member(&gamma)])
        .unwrap();
    let updated = until(&indexer, "updated", |status| {
        complete(status) && status.knowledge[0].revision == 2
    })
    .await;
    assert_eq!(
        (updated.knowledge[0].chunks, updated.knowledge[0].embedded),
        (2, 2)
    );
    resources.delete_knowledge(&knowledge.id, 2).unwrap();
    until(&indexer, "empty", |status| status.knowledge.is_empty()).await;
}

/// An embedder whose readiness the test sets.
struct Scripted {
    state: Mutex<EmbedderState>,
}
impl TextEmbedder for Scripted {
    fn identity(&self) -> &str {
        "scripted::v1"
    }
    fn state(&self) -> EmbedderState {
        self.state.lock().unwrap().clone()
    }
    fn embed<'a>(
        &'a self,
        _role: EmbedRole,
        texts: &'a [String],
    ) -> BoxFuture<'a, crate::Result<Vec<Vec<f32>>>> {
        Box::pin(async move {
            match self.state() {
                EmbedderState::Ready => Ok(texts.iter().map(|text| fixture_vector(text)).collect()),
                _ => Err(AppError::Other("not ready".into())),
            }
        })
    }
}

#[tokio::test]
async fn loading_waits_failures_are_reported_and_a_new_embedder_replaces_old_vectors() {
    let (store, resources) = setup();
    let alpha = resources.create_note("Alpha", "alpha").unwrap();
    let knowledge = resources
        .create_knowledge("KB", vec![member(&alpha)])
        .unwrap();
    let (bus, _) = EventBus::new(256);
    let fixture = KnowledgeIndexer::start(
        store.clone(),
        Arc::new(FixtureEmbedder),
        bus.clone(),
        Duration::ZERO,
    );
    until(&fixture, "complete", complete).await;

    let scripted = Arc::new(Scripted {
        state: Mutex::new(EmbedderState::Loading),
    });
    let indexer = KnowledgeIndexer::start(store.clone(), scripted.clone(), bus, Duration::ZERO);
    resources.attach_indexer(indexer.clone()).unwrap();
    until(&indexer, "loading", |status| {
        status.state == IndexState::Loading
    })
    .await;
    *scripted.state.lock().unwrap() = EmbedderState::Ready;
    until(&indexer, "complete", complete).await;
    let old = store.knowledge_coverage(FIXTURE_IDENTITY).unwrap();
    assert_eq!(old[0].embedded, 0, "the old embedder's vectors are dropped");

    *scripted.state.lock().unwrap() = EmbedderState::Unavailable("python is missing".into());
    let beta = resources.create_note("Beta", "beta").unwrap();
    resources
        .update_knowledge(&knowledge.id, 1, "KB", vec![member(&alpha), member(&beta)])
        .unwrap();
    let failed = until(&indexer, "unavailable", |status| {
        status.state == IndexState::Unavailable
    })
    .await;
    assert_eq!(failed.error.as_deref(), Some("python is missing"));
    assert_eq!(
        (failed.knowledge[0].chunks, failed.knowledge[0].embedded),
        (2, 1)
    );
    *scripted.state.lock().unwrap() = EmbedderState::Ready;
    let retried = resources.retry_knowledge_index().unwrap();
    assert_eq!(retried.embedder, "scripted::v1");
    let done = until(&indexer, "retried", complete).await;
    assert_eq!(done.error, None);
}
