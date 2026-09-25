//! Bounded bridge for memory work that mixes synchronous repositories and async providers.
use crate::{AppError, Result};
use std::{
    future::Future,
    sync::{Arc, OnceLock},
    time::Duration,
};
use tokio::sync::Semaphore;

const QUEUE_TIMEOUT: Duration = Duration::from_secs(5);

pub(super) async fn run<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    static LIMIT: OnceLock<Arc<Semaphore>> = OnceLock::new();
    execute(
        LIMIT.get_or_init(|| Arc::new(Semaphore::new(4))).clone(),
        QUEUE_TIMEOUT,
        work,
    )
    .await
}

pub(super) async fn run_async<T: Send + 'static, F: Future<Output = Result<T>>>(
    work: impl FnOnce() -> F + Send + 'static,
) -> Result<T> {
    let runtime = tokio::runtime::Handle::current();
    run(move || runtime.block_on(work())).await
}

async fn execute<T: Send + 'static>(
    limit: Arc<Semaphore>,
    wait: Duration,
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    let permit = tokio::time::timeout(wait, limit.acquire_owned())
        .await
        .map_err(|_| AppError::Other("Memory workers busy: admission timed out".into()))?
        .map_err(|_| AppError::Other("Memory worker admission closed".into()))?;
    tokio::task::spawn_blocking(move || {
        // Cancellation cannot stop synchronous I/O. The actual worker owns its
        // slot until exit, preventing cancelled callers from oversubscribing it.
        let _permit = permit;
        work()
    })
    .await
    .map_err(|error| AppError::Other(format!("Memory worker failed: {error}")))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "current_thread")]
    async fn locked_database_does_not_block_async_heartbeat() {
        use super::super::MemoryService;
        use crate::infra::database::postgres_memory::PostgresMemoryRepository;
        use crate::infra::loader::config::RuntimeConfig;
        let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
        let database = repo.database().clone();
        let service = MemoryService::new(repo, std::collections::HashMap::new(), RuntimeConfig::default());
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let blocker = tokio::task::spawn_blocking(move || {
            let mut connection = database.connection().unwrap();
            let mut transaction = connection.transaction().unwrap();
            transaction
                .batch_execute("LOCK TABLE world_book IN ACCESS EXCLUSIVE MODE")
                .unwrap();
            started_tx.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(350));
            transaction.commit().unwrap();
        });
        started_rx.await.unwrap();
        let finished = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let signal = finished.clone();
        let heartbeat = async move {
            let mut ticks = 0;
            while !signal.load(std::sync::atomic::Ordering::Acquire) {
                tokio::time::sleep(Duration::from_millis(10)).await;
                ticks += 1;
            }
            ticks
        };
        let request = async {
            let result = service.get_memory_context("database lock heartbeat").await;
            finished.store(true, std::sync::atomic::Ordering::Release);
            result.unwrap();
        };
        let (_, ticks) = tokio::join!(request, heartbeat);
        blocker.await.unwrap();
        assert!(
            ticks >= 5,
            "async executor stalled; only {ticks} heartbeat ticks"
        );
    }
}
