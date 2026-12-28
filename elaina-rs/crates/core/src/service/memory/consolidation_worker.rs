use std::sync::{atomic::Ordering, Arc};
use std::time::Duration;

use super::{consolidator, MemoryService};
use crate::interface::memory_types::{MemoryConsolidationJob, MemoryDelta};
use crate::{AppError, Result};

impl MemoryService {
    /// Start once during bootstrap (or on the first exchange in embedded use).
    /// Only a Weak reference survives idle periods, so shutdown releases storage.
    pub fn start_consolidation_worker(self: &Arc<Self>) {
        if self
            .consolidation_worker_started
            .swap(true, Ordering::AcqRel)
        {
            return;
        }
        let weak = Arc::downgrade(self);
        tokio::spawn(async move {
            if let Some(service) = weak.upgrade() {
                let repo = service.repo.clone();
                if let Err(error) =
                    database_work(move || repo.retry_failed_memory_consolidations()).await
                {
                    tracing::warn!("Could not requeue failed memory jobs: {error}");
                }
            }
            loop {
                let Some(service) = weak.upgrade() else {
                    break;
                };
                let repo = service.repo.clone();
                let job = database_work(move || repo.claim_memory_consolidation()).await;
                match job {
                    Ok(Some(job)) => {
                        let result = tokio::time::timeout(
                            Duration::from_secs(120),
                            service.derive_memory(&job),
                        )
                        .await
                        .unwrap_or_else(|_| {
                            Err(AppError::Other("Memory extraction timed out".into()))
                        });
                        let repo = service.repo.clone();
                        let handbook = service.handbook.clone();
                        let event_bus = service.event_bus.clone();
                        let id = job.id;
                        let result = database_work(move || match result {
                            Ok(delta) => {
                                let handbook_updates = delta.handbook_updates.clone();
                                repo.apply_memory_delta(Some(&job), &delta)?;
                                if !handbook_updates.is_empty() {
                                    if let Some(store) = handbook {
                                        match store.update("elaina", |doc| {
                                            doc.ensure_elaina_canon_belongings();
                                            let applied = doc.apply_auto_updates(&handbook_updates);
                                            if applied > 0 {
                                                doc.revision += 1;
                                            }
                                            Ok(applied)
                                        }) {
                                            Ok(applied) if applied > 0 => {
                                                if let Some(bus) = event_bus {
                                                    bus.emit_object(
                                                        crate::interface::ObjectEvent::new(
                                                            crate::interface::new_protocol_id("evt_handbook"),
                                                            "runtime.elaina",
                                                            crate::interface::EventKind::OutputDelta,
                                                        )
                                                        .with_status(crate::interface::OperationStatus::Finished)
                                                        .with_payload(serde_json::json!({
                                                            "event": "handbook_auto_updated",
                                                            "character_id": "elaina",
                                                            "applied": applied,
                                                        })),
                                                    );
                                                }
                                            }
                                            Ok(_) => {}
                                            Err(error) => {
                                                tracing::warn!("Could not auto-update handbook: {error}");
                                            }
                                        }
                                    }
                                }
                                Ok(())
                            }
                            Err(error) => {
                                tracing::warn!(
                                    job_id = id,
                                    attempt = job.attempt,
                                    "Memory derivation queued for retry: {error}"
                                );
                                repo.fail_memory_consolidation(&job, &error.to_string())
                            }
                        })
                        .await;
                        if let Err(error) = result {
                            // The persisted lease expires; an incomplete apply is retried.
                            tracing::warn!(job_id = id, "Could not finalize memory job: {error}");
                        }
                        // Drain a healthy backlog immediately, one job at a time.
                        continue;
                    }
                    Ok(None) => {}
                    Err(error) => tracing::warn!("Could not claim memory derivation: {error}"),
                }
                let notify = service.consolidation_notify.clone();
                drop(service);
                tokio::select! {
                    _ = notify.notified() => {}
                    _ = tokio::time::sleep(Duration::from_secs(60)) => {}
                }
            }
        });
    }

    async fn derive_memory(&self, job: &MemoryConsolidationJob) -> Result<MemoryDelta> {
        if consolidator::is_trivial_exchange(&job.user_input, &job.ja_text, &job.zh_text) {
            return Ok(MemoryDelta::default());
        }
        let config = self.current_config();
        let route = config
            .route_for(crate::infra::loader::config::ModelRole::Memory)
            .clone();
        let client = crate::infra::providers::client_factory::build_client_for_provider(
            &config,
            &route.provider,
        )
            .ok_or_else(|| AppError::Config("Memory reasoning provider is unavailable".into()))?;
        let repo = self.repo.clone();
        let states = database_work(move || repo.get_all_character_states()).await?;
        let intimacy = states.get("intimacy").map(|s| s.val_num).unwrap_or(20.0);
        let mood = states
            .get("mood")
            .map(|s| s.val_text.as_str())
            .unwrap_or("Normal");
        consolidator::extract_memory_delta(
            &client,
            &route.model,
            route.effective_thinking_mode(),
            &job.user_input,
            &job.ja_text,
            &job.zh_text,
            intimacy,
            mood,
        )
        .await
    }
}

async fn database_work<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| AppError::Other(error.to_string()))?
}

#[cfg(all(test, feature = "postgres"))]
mod tests {
    use super::*;
    use crate::infra::database::{postgres_memory::PostgresMemoryRepository, MemoryRepo};
    use crate::infra::loader::config::RuntimeConfig;

    #[tokio::test]
    async fn startup_worker_resumes_persisted_job_without_a_new_dialogue_turn() {
        let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
        repo.record_memory_exchange("嗯", "うん", "嗯", "recovery", true)
            .unwrap();
        // A newly constructed service has no in-memory history of this job.
        let service = Arc::new(MemoryService::new(
            repo.clone(),
            RuntimeConfig::default(),
        ));
        service.start_consolidation_worker();
        service.start_consolidation_worker();
        let started = std::time::Instant::now();
        loop {
            if repo.persistence_health().unwrap()["memory_consolidation"]["pending"] == 0 {
                break;
            }
            assert!(started.elapsed() < Duration::from_secs(5));
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(
            repo.get_recent_dialogue_turns(10, "recovery")
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            repo.get_character_state("intimacy")
                .unwrap()
                .unwrap()
                .val_num,
            20.0
        );
    }
}
