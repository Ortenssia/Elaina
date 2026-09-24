//! Durable, ordered memory derivation and atomic application.
use super::PostgresMemoryRepository;
use crate::domain::memory::rules::{clamp_intimacy, classify_intimacy_level};
use crate::infra::database::postgres::{PgExecutor, PgTransaction};
use crate::interface::memory_types::{
    MemoryConsolidationJob, MemoryConsolidationResult, MemoryDelta,
};
use crate::Result;

// One character-state authority per schema. Only short database transactions
// hold this lock; provider calls never hold a connection or database lock.
pub(super) fn lock(tx: &mut PgTransaction<'_>) -> Result<()> {
    tx.query(
        "SELECT pg_advisory_xact_lock(hashtext(current_schema()), 1701)",
        &[],
    )?;
    Ok(())
}

impl PostgresMemoryRepository {
    pub(super) fn record_exchange(
        &self,
        user: &str,
        ja: &str,
        zh: &str,
        session: &str,
        enqueue: bool,
    ) -> Result<()> {
        let mut conn = self.database.connection()?;
        let mut tx = conn.transaction()?;
        lock(&mut tx)?;
        let mood: String = tx
            .query_opt("SELECT val_text FROM character_state WHERE key='mood'", &[])?
            .map(|row| row.get(0))
            .unwrap_or_else(|| "Normal".into());
        let insert = "INSERT INTO dialogue_history(sender,zh_text,ja_text,mood_state,session_id) VALUES($1,$2,$3,$4,$5) RETURNING id";
        let user_id: i64 = tx
            .query_opt(insert, &[&"user", &user, &"", &mood, &session])?
            .expect("inserted turn")
            .get(0);
        let assistant_id: i64 = tx
            .query_opt(insert, &[&"elaina", &zh, &ja, &mood, &session])?
            .expect("inserted turn")
            .get(0);
        if enqueue {
            tx.execute("INSERT INTO memory_consolidation_jobs(user_turn_id,assistant_turn_id) VALUES($1,$2)", &[&user_id, &assistant_id])?;
        }
        tx.commit()
    }

    pub(super) fn claim_consolidation(&self) -> Result<Option<MemoryConsolidationJob>> {
        let mut conn = self.database.connection()?;
        let mut tx = conn.transaction()?;
        lock(&mut tx)?;
        let Some(row) = tx.query_opt(
            "SELECT j.id,j.attempts,j.available_at<=clock_timestamp(),u.zh_text,a.ja_text,a.zh_text,j.failed
             FROM memory_consolidation_jobs j JOIN dialogue_history u ON u.id=j.user_turn_id
             JOIN dialogue_history a ON a.id=j.assistant_turn_id
             ORDER BY j.id LIMIT 1 FOR UPDATE OF j",
            &[],
        )?
        else {
            return Ok(None);
        };
        // A leased, backing-off or failed head blocks newer jobs, preserving fact/mood order.
        if row.get::<_, bool>(6) || !row.get::<_, bool>(2) {
            return Ok(None);
        }
        let id: i64 = row.get(0);
        let attempt: i32 = row.get(1);
        if attempt >= 5 {
            tx.execute("UPDATE memory_consolidation_jobs SET failed=TRUE,last_error='retry budget exhausted' WHERE id=$1", &[&id])?;
            tx.commit()?;
            return Ok(None);
        }
        let lease_token = crate::interface::new_protocol_id("memory-lease");
        tx.execute("UPDATE memory_consolidation_jobs SET lease_token=$2,attempts=attempts+1,available_at=clock_timestamp()+interval '180 seconds' WHERE id=$1", &[&id, &lease_token])?;
        tx.commit()?;
        Ok(Some(MemoryConsolidationJob {
            id,
            attempt: attempt + 1,
            lease_token,
            user_input: row.get(3),
            ja_text: row.get(4),
            zh_text: row.get(5),
        }))
    }

    pub(super) fn fail_consolidation(
        &self,
        job: &MemoryConsolidationJob,
        error: &str,
    ) -> Result<()> {
        let mut conn = self.database.connection()?;
        let mut tx = conn.transaction()?;
        lock(&mut tx)?;
        let delay = (5_i32 * 2_i32.pow(job.attempt.clamp(0, 5) as u32)).min(300);
        let error: String = error.chars().take(512).collect();
        tx.execute("UPDATE memory_consolidation_jobs SET failed=(attempts>=5),last_error=$3,available_at=clock_timestamp()+($4::integer * interval '1 second') WHERE id=$1 AND attempts=$2 AND lease_token=$5", &[&job.id, &job.attempt, &error, &delay, &job.lease_token])?;
        tx.commit()
    }

    pub(super) fn retry_failed_consolidations(&self) -> Result<()> {
        let mut conn = self.database.connection()?;
        let mut tx = conn.transaction()?;
        lock(&mut tx)?;
        tx.execute("UPDATE memory_consolidation_jobs SET failed=FALSE,attempts=0,available_at=clock_timestamp() WHERE failed", &[])?;
        tx.commit()
    }

    pub(super) fn apply_delta(
        &self,
        job: Option<&MemoryConsolidationJob>,
        delta: &MemoryDelta,
    ) -> Result<Option<MemoryConsolidationResult>> {
        let mut conn = self.database.connection()?;
        let mut tx = conn.transaction()?;
        lock(&mut tx)?;
        if let Some(job) = job {
            if tx.query_opt("SELECT 1 FROM memory_consolidation_jobs WHERE id=$1 AND attempts=$2 AND lease_token=$3 AND NOT failed AND available_at>clock_timestamp() FOR UPDATE", &[&job.id, &job.attempt, &job.lease_token])?.is_none() {
                return Ok(None);
            }
        }
        let current: f64 = tx
            .query_opt(
                "SELECT val_num FROM character_state WHERE key='intimacy' FOR UPDATE",
                &[],
            )?
            .map(|row| row.get(0))
            .unwrap_or(20.0);
        let change = if delta.intimacy_delta.is_finite() {
            delta.intimacy_delta.clamp(-5.0, 5.0)
        } else {
            0.0
        };
        let intimacy = clamp_intimacy(current + change);
        let level = classify_intimacy_level(intimacy);
        if change != 0.0 {
            tx.execute("INSERT INTO character_state(key,val_text,val_num) VALUES('intimacy',$1,$2) ON CONFLICT(key) DO UPDATE SET val_text=excluded.val_text,val_num=excluded.val_num,updated_at=elaina_utc_now()", &[&level, &intimacy])?;
        }
        let mood = match &delta.mood {
            Some(mood) => {
                tx.execute("INSERT INTO character_state(key,val_text,val_num) VALUES('mood',$1,0) ON CONFLICT(key) DO UPDATE SET val_text=excluded.val_text,updated_at=elaina_utc_now()", &[mood])?;
                mood.clone()
            }
            None => tx
                .query_opt("SELECT val_text FROM character_state WHERE key='mood'", &[])?
                .map(|row| row.get(0))
                .unwrap_or_else(|| "Normal".into()),
        };
        for fact in &delta.facts {
            tx.execute("INSERT INTO user_facts(fact_key,fact_value,confidence) VALUES($1,$2,$3) ON CONFLICT(fact_key) DO UPDATE SET fact_value=excluded.fact_value,confidence=excluded.confidence,updated_at=elaina_utc_now()", &[&fact.key, &fact.value, &fact.confidence])?;
        }
        if let Some(milestone) = &delta.milestone {
            tx.execute("INSERT INTO episodic_milestones(event_type,event_description) VALUES('user_interaction',$1)", &[milestone])?;
        }
        if let Some(job) = job {
            tx.execute(
                "DELETE FROM memory_consolidation_jobs WHERE id=$1",
                &[&job.id],
            )?;
        }
        tx.commit()?;
        Ok(Some(MemoryConsolidationResult {
            mood,
            intimacy,
            intimacy_level: level.into(),
            facts_count: delta.facts.len(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::database::MemoryRepo;
    use crate::interface::memory_types::MemoryFactUpdate;

    fn delta() -> MemoryDelta {
        MemoryDelta {
            intimacy_delta: 3.0,
            mood: Some("Happy".into()),
            facts: vec![MemoryFactUpdate {
                key: "user_tea".into(),
                value: "black tea".into(),
                confidence: 0.9,
            }],
            milestone: Some("shared tea".into()),
        }
    }

    #[test]
    fn additive_queue_migration_preserves_existing_dialogue() {
        let repo = PostgresMemoryRepository::new_for_tests().unwrap();
        repo.add_dialogue_turn("user", "existing", "", "Normal", "upgrade")
            .unwrap();
        repo.database.connection().unwrap().batch_execute("DROP TABLE memory_consolidation_jobs; DELETE FROM schema_migrations WHERE id='0002_memory_consolidation'").unwrap();
        repo.database.migrate().unwrap();
        assert_eq!(
            repo.database.health_snapshot().unwrap()["migration_count"],
            2
        );
        assert_eq!(
            repo.get_recent_dialogue_turns(10, "upgrade").unwrap()[0].zh_text,
            "existing"
        );
    }

    #[test]
    fn concurrent_deltas_do_not_lose_relationship_updates() {
        let repo = std::sync::Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let repo = repo.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    repo.apply_memory_delta(None, &delta()).unwrap();
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(
            repo.get_character_state("intimacy")
                .unwrap()
                .unwrap()
                .val_num,
            26.0
        );
        assert_eq!(repo.get_recent_milestones(10).unwrap().len(), 2);
    }

    #[test]
    fn raw_exchange_rolls_back_if_second_turn_cannot_be_written() {
        let repo = PostgresMemoryRepository::new_for_tests().unwrap();
        repo.database.connection().unwrap().batch_execute("ALTER TABLE dialogue_history ADD CONSTRAINT reject_fixture CHECK (zh_text <> 'reject_fixture')").unwrap();
        assert!(repo
            .record_memory_exchange("user", "", "reject_fixture", "test", true)
            .is_err());
        assert!(repo
            .get_recent_dialogue_turns(10, "test")
            .unwrap()
            .is_empty());
        assert!(repo.claim_memory_consolidation().unwrap().is_none());
    }

    #[test]
    fn lease_fences_stale_workers_and_completion_is_idempotent_and_ordered() {
        let repo = PostgresMemoryRepository::new_for_tests().unwrap();
        for text in ["first", "second"] {
            repo.record_memory_exchange(text, "", "reply", "test", true)
                .unwrap();
        }
        let stale = repo.claim_memory_consolidation().unwrap().unwrap();
        assert!(repo.claim_memory_consolidation().unwrap().is_none());
        repo.database.connection().unwrap().execute("UPDATE memory_consolidation_jobs SET available_at=clock_timestamp()-interval '1 second' WHERE id=$1", &[&stale.id]).unwrap();
        let fresh = repo.claim_memory_consolidation().unwrap().unwrap();
        assert_eq!(fresh.id, stale.id);
        assert!(repo
            .apply_memory_delta(Some(&stale), &delta())
            .unwrap()
            .is_none());
        // Another state writer during extraction must not lose its update.
        repo.set_character_state("intimacy", "normal", 40.0)
            .unwrap();
        assert_eq!(
            repo.apply_memory_delta(Some(&fresh), &delta())
                .unwrap()
                .unwrap()
                .intimacy,
            43.0
        );
        assert!(repo
            .apply_memory_delta(Some(&fresh), &delta())
            .unwrap()
            .is_none());
        assert_eq!(repo.get_recent_milestones(10).unwrap().len(), 1);
        let second = repo.claim_memory_consolidation().unwrap().unwrap();
        assert_eq!(second.user_input, "second");
        assert_eq!(
            repo.apply_memory_delta(Some(&second), &delta())
                .unwrap()
                .unwrap()
                .intimacy,
            46.0
        );
    }

    #[test]
    fn failed_apply_is_atomic_and_memory_clear_cancels_in_flight_derivation() {
        let repo = PostgresMemoryRepository::new_for_tests().unwrap();
        repo.record_memory_exchange("user", "", "reply", "test", true)
            .unwrap();
        let job = repo.claim_memory_consolidation().unwrap().unwrap();
        repo.database.connection().unwrap().batch_execute("ALTER TABLE episodic_milestones ADD CONSTRAINT reject_fixture CHECK (event_description <> 'shared tea')").unwrap();
        assert!(repo.apply_memory_delta(Some(&job), &delta()).is_err());
        assert_eq!(
            repo.get_character_state("intimacy")
                .unwrap()
                .unwrap()
                .val_num,
            20.0
        );
        assert!(repo.get_all_user_facts().unwrap().is_empty());
        repo.clear_memory(false, true, false, false, false).unwrap();
        assert!(repo
            .apply_memory_delta(Some(&job), &delta())
            .unwrap()
            .is_none());
        assert!(repo.get_all_user_facts().unwrap().is_empty());
    }

    #[test]
    fn retry_backoff_failed_job_diagnostics_and_restart_requeue() {
        let repo = PostgresMemoryRepository::new_for_tests().unwrap();
        repo.record_memory_exchange("user", "", "reply", "test", true)
            .unwrap();
        let mut first_lease = None;
        for attempt in 1..=5 {
            let job = repo.claim_memory_consolidation().unwrap().unwrap();
            assert_eq!(job.attempt, attempt);
            if attempt == 1 {
                first_lease = Some(job.clone());
            }
            repo.fail_memory_consolidation(&job, "fixture failure")
                .unwrap();
            assert!(repo.claim_memory_consolidation().unwrap().is_none());
            repo.database.connection().unwrap().execute("UPDATE memory_consolidation_jobs SET available_at=clock_timestamp()-interval '1 second'", &[]).unwrap();
        }
        assert_eq!(
            repo.persistence_health().unwrap()["memory_consolidation"]["failed"],
            1
        );
        repo.record_memory_exchange("newer", "", "reply", "test", true)
            .unwrap();
        assert!(
            repo.claim_memory_consolidation().unwrap().is_none(),
            "failed head must not allow newer facts to overtake it"
        );
        repo.retry_failed_memory_consolidations().unwrap();
        let restarted = repo.claim_memory_consolidation().unwrap().unwrap();
        assert_eq!(restarted.attempt, 1);
        assert!(repo
            .apply_memory_delta(first_lease.as_ref(), &delta())
            .unwrap()
            .is_none());
        assert!(repo
            .apply_memory_delta(Some(&restarted), &delta())
            .unwrap()
            .is_some());
    }
}
