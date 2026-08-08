use rusqlite::params;
use std::sync::Mutex;

use super::migrations::apply_migrations;
use crate::interface::{
    ActivityInstanceRecord, ActivityStore, AuditRecord, BranchRecord, BranchUpdate,
    CheckpointRecord, EffectRecord, EventRecord, PlaySessionRecord,
};
use crate::Result;

/// SQLite-backed implementation of [`ActivityStore`].
///
/// Uses the same database file as the main memory repository but
/// manages its own connection (WAL mode supports concurrent readers).
pub struct SqliteActivityRepository {
    conn: Mutex<rusqlite::Connection>,
}

impl SqliteActivityRepository {
    /// Open or create the activity store at the given database path.
    pub fn new(db_path: &str) -> Result<Self> {
        if let Some(parent) = std::path::Path::new(db_path).parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = rusqlite::Connection::open(db_path)?;
        conn.execute_batch("PRAGMA journal_mode=WAL")?;
        conn.execute_batch("PRAGMA busy_timeout=5000")?;
        apply_migrations(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Create an in-memory activity store (for testing).
    pub fn new_in_memory() -> Result<Self> {
        let conn = rusqlite::Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA journal_mode=WAL")?;
        apply_migrations(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }
}

// ═══════════════════════════════════════════════════════════════════════
// ActivityStore implementation
// ═══════════════════════════════════════════════════════════════════════

impl ActivityStore for SqliteActivityRepository {
    // ── Instance lifecycle ────────────────────────────────────────────

    fn create_instance(&self, instance: &ActivityInstanceRecord) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO activity_instances
             (id, lifecycle_state, cartridge_id, ruleset_version,
              state_schema_version, state_payload_json, state_content_hash,
              main_branch_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                instance.id,
                instance.lifecycle_state,
                instance.cartridge_id,
                instance.ruleset_version,
                instance.state_schema_version,
                instance.state_payload_json,
                instance.state_content_hash,
                instance.main_branch_id,
                instance.created_at,
                instance.updated_at,
            ],
        )?;
        Ok(())
    }

    fn get_instance(&self, id: &str) -> Result<Option<ActivityInstanceRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, lifecycle_state, cartridge_id, ruleset_version,
                    state_schema_version, state_payload_json, state_content_hash,
                    main_branch_id, created_at, updated_at
             FROM activity_instances WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![id], |row| {
            Ok(ActivityInstanceRecord {
                id: row.get(0)?,
                lifecycle_state: row.get(1)?,
                cartridge_id: row.get(2)?,
                ruleset_version: row.get(3)?,
                state_schema_version: row.get(4)?,
                state_payload_json: row.get(5)?,
                state_content_hash: row.get(6)?,
                main_branch_id: row.get(7)?,
                created_at: row.get(8)?,
                updated_at: row.get(9)?,
            })
        })?;
        match rows.next() {
            Some(Ok(record)) => Ok(Some(record)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    fn update_instance_lifecycle(&self, id: &str, state: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = chrono::Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE activity_instances SET lifecycle_state = ?1, updated_at = ?2 WHERE id = ?3",
            params![state, now, id],
        )?;
        Ok(())
    }

    fn update_instance_state(
        &self,
        id: &str,
        state_payload_json: &str,
        content_hash: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = chrono::Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE activity_instances
             SET state_payload_json = ?1, state_content_hash = ?2, updated_at = ?3
             WHERE id = ?4",
            params![state_payload_json, content_hash, now, id],
        )?;
        Ok(())
    }

    // ── Branches ─────────────────────────────────────────────────────

    fn create_branch(&self, branch: &BranchRecord) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO activity_branches
             (id, instance_id, parent_branch_id, fork_sequence,
              is_god_modified, event_count, last_event_hash, last_state_hash,
              created_at_logical_time, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                branch.id,
                branch.instance_id,
                branch.parent_branch_id,
                branch.fork_sequence,
                branch.is_god_modified as i64,
                branch.event_count,
                branch.last_event_hash,
                branch.last_state_hash,
                branch.created_at_logical_time,
                branch.created_at,
            ],
        )?;
        Ok(())
    }

    fn get_branch(&self, id: &str) -> Result<Option<BranchRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, instance_id, parent_branch_id, fork_sequence,
                    is_god_modified, event_count, last_event_hash, last_state_hash,
                    created_at_logical_time, created_at
             FROM activity_branches WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![id], map_branch_row)?;
        match rows.next() {
            Some(Ok(record)) => Ok(Some(record)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    fn get_instance_branches(&self, instance_id: &str) -> Result<Vec<BranchRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, instance_id, parent_branch_id, fork_sequence,
                    is_god_modified, event_count, last_event_hash, last_state_hash,
                    created_at_logical_time, created_at
             FROM activity_branches WHERE instance_id = ?1
             ORDER BY created_at_logical_time ASC",
        )?;
        let rows = stmt.query_map(params![instance_id], map_branch_row)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    fn get_main_branch(&self, instance_id: &str) -> Result<Option<BranchRecord>> {
        let conn = self.conn.lock().unwrap();
        // The main branch has no parent_branch_id and is the first created
        let mut stmt = conn.prepare(
            "SELECT id, instance_id, parent_branch_id, fork_sequence,
                    is_god_modified, event_count, last_event_hash, last_state_hash,
                    created_at_logical_time, created_at
             FROM activity_branches
             WHERE instance_id = ?1 AND parent_branch_id IS NULL
             ORDER BY created_at_logical_time ASC LIMIT 1",
        )?;
        let mut rows = stmt.query_map(params![instance_id], map_branch_row)?;
        match rows.next() {
            Some(Ok(record)) => Ok(Some(record)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    fn delete_branch(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM activity_events WHERE branch_id = ?1",
            params![id],
        )?;
        conn.execute(
            "DELETE FROM activity_checkpoints WHERE branch_id = ?1",
            params![id],
        )?;
        conn.execute("DELETE FROM activity_branches WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ── Events ───────────────────────────────────────────────────────

    fn append_event(&self, event: &EventRecord) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO activity_events
             (id, instance_id, branch_id, sequence,
              previous_event_hash, resulting_state_hash, canonical_payload_hash,
              action_id, actor, visibility, logical_time,
              event_json, committed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                event.id,
                event.instance_id,
                event.branch_id,
                event.sequence,
                event.previous_event_hash,
                event.resulting_state_hash,
                event.canonical_payload_hash,
                event.action_id,
                event.actor,
                event.visibility,
                event.logical_time,
                event.event_json,
                event.committed_at,
            ],
        )?;
        Ok(())
    }

    fn get_event(&self, id: &str) -> Result<Option<EventRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, instance_id, branch_id, sequence,
                    previous_event_hash, resulting_state_hash, canonical_payload_hash,
                    action_id, actor, visibility, logical_time,
                    event_json, committed_at
             FROM activity_events WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![id], map_event_row)?;
        match rows.next() {
            Some(Ok(record)) => Ok(Some(record)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    fn get_branch_events(
        &self,
        branch_id: &str,
        from_sequence: i64,
        limit: i64,
    ) -> Result<Vec<EventRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, instance_id, branch_id, sequence,
                    previous_event_hash, resulting_state_hash, canonical_payload_hash,
                    action_id, actor, visibility, logical_time,
                    event_json, committed_at
             FROM activity_events
             WHERE branch_id = ?1 AND sequence >= ?2
             ORDER BY sequence ASC
             LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![branch_id, from_sequence, limit], map_event_row)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    fn get_event_by_action_id(
        &self,
        instance_id: &str,
        action_id: &str,
    ) -> Result<Option<EventRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, instance_id, branch_id, sequence,
                    previous_event_hash, resulting_state_hash, canonical_payload_hash,
                    action_id, actor, visibility, logical_time,
                    event_json, committed_at
             FROM activity_events
             WHERE instance_id = ?1 AND action_id = ?2
             LIMIT 1",
        )?;
        let mut rows = stmt.query_map(params![instance_id, action_id], map_event_row)?;
        match rows.next() {
            Some(Ok(record)) => Ok(Some(record)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    fn get_branch_event_count(&self, branch_id: &str) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM activity_events WHERE branch_id = ?1",
            params![branch_id],
            |row| row.get(0),
        )?;
        Ok(count)
    }

    fn get_last_event(&self, branch_id: &str) -> Result<Option<EventRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, instance_id, branch_id, sequence,
                    previous_event_hash, resulting_state_hash, canonical_payload_hash,
                    action_id, actor, visibility, logical_time,
                    event_json, committed_at
             FROM activity_events
             WHERE branch_id = ?1
             ORDER BY sequence DESC LIMIT 1",
        )?;
        let mut rows = stmt.query_map(params![branch_id], map_event_row)?;
        match rows.next() {
            Some(Ok(record)) => Ok(Some(record)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    // ── Checkpoints ──────────────────────────────────────────────────

    fn create_checkpoint(&self, checkpoint: &CheckpointRecord) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO activity_checkpoints
             (id, instance_id, branch_id, sequence,
              state_hash, event_hash, logical_time,
              state_snapshot_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                checkpoint.id,
                checkpoint.instance_id,
                checkpoint.branch_id,
                checkpoint.sequence,
                checkpoint.state_hash,
                checkpoint.event_hash,
                checkpoint.logical_time,
                checkpoint.state_snapshot_json,
                checkpoint.created_at,
            ],
        )?;
        Ok(())
    }

    fn get_latest_checkpoint(&self, branch_id: &str) -> Result<Option<CheckpointRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, instance_id, branch_id, sequence,
                    state_hash, event_hash, logical_time,
                    state_snapshot_json, created_at
             FROM activity_checkpoints
             WHERE branch_id = ?1
             ORDER BY sequence DESC LIMIT 1",
        )?;
        let mut rows = stmt.query_map(params![branch_id], map_checkpoint_row)?;
        match rows.next() {
            Some(Ok(record)) => Ok(Some(record)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    // ── Play sessions ────────────────────────────────────────────────

    fn create_play_session(&self, session: &PlaySessionRecord) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO activity_play_sessions
             (id, instance_id, participant_id, started_at, ended_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                session.id,
                session.instance_id,
                session.participant_id,
                session.started_at,
                session.ended_at,
            ],
        )?;
        Ok(())
    }

    fn end_play_session(&self, id: &str, ended_at: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE activity_play_sessions SET ended_at = ?1 WHERE id = ?2",
            params![ended_at, id],
        )?;
        Ok(())
    }

    // ── Effects ──────────────────────────────────────────────────────

    fn create_effect_record(&self, effect: &EffectRecord) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO activity_effect_records
             (id, instance_id, event_id, capability, payload_json,
              status, result_json, error_text, correlation_id,
              created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                effect.id,
                effect.instance_id,
                effect.event_id,
                effect.capability,
                effect.payload_json,
                effect.status,
                effect.result_json,
                effect.error_text,
                effect.correlation_id,
                effect.created_at,
                effect.updated_at,
            ],
        )?;
        Ok(())
    }

    fn update_effect_status(
        &self,
        id: &str,
        status: &str,
        result_json: Option<&str>,
        error_text: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = chrono::Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE activity_effect_records
             SET status = ?1, result_json = ?2, error_text = ?3, updated_at = ?4
             WHERE id = ?5",
            params![status, result_json, error_text, now, id],
        )?;
        Ok(())
    }

    fn get_pending_effects(&self, instance_id: &str) -> Result<Vec<EffectRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, instance_id, event_id, capability, payload_json,
                    status, result_json, error_text, correlation_id,
                    created_at, updated_at
             FROM activity_effect_records
             WHERE instance_id = ?1 AND status = 'pending'
             ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map(params![instance_id], map_effect_row)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    // ── Audit ────────────────────────────────────────────────────────

    fn append_audit_entry(&self, entry: &AuditRecord) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO activity_audit
             (id, instance_id, branch_id, event_id, kind, description, audit_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                entry.id,
                entry.instance_id,
                entry.branch_id,
                entry.event_id,
                entry.kind,
                entry.description,
                entry.audit_json,
                entry.created_at,
            ],
        )?;
        Ok(())
    }

    fn get_audit_entries(&self, instance_id: &str) -> Result<Vec<AuditRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, instance_id, branch_id, event_id, kind, description, audit_json, created_at
             FROM activity_audit WHERE instance_id = ?1
             ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map(params![instance_id], map_audit_row)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    // ── Transactional operations ─────────────────────────────────────

    fn transactional_append_event(
        &self,
        event: &EventRecord,
        branch_update: &BranchUpdate,
        effects: &[EffectRecord],
        state_payload_json: &str,
    ) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;

        // Insert the event
        tx.execute(
            "INSERT INTO activity_events
             (id, instance_id, branch_id, sequence,
              previous_event_hash, resulting_state_hash, canonical_payload_hash,
              action_id, actor, visibility, logical_time,
              event_json, committed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                event.id,
                event.instance_id,
                event.branch_id,
                event.sequence,
                event.previous_event_hash,
                event.resulting_state_hash,
                event.canonical_payload_hash,
                event.action_id,
                event.actor,
                event.visibility,
                event.logical_time,
                event.event_json,
                event.committed_at,
            ],
        )?;

        // Update the branch
        tx.execute(
            "UPDATE activity_branches
             SET event_count = ?1, last_event_hash = ?2, last_state_hash = ?3
             WHERE id = ?4",
            params![
                branch_update.event_count,
                branch_update.event_hash,
                branch_update.state_hash,
                branch_update.branch_id,
            ],
        )?;

        tx.execute(
            "UPDATE activity_instances
             SET state_payload_json = ?1, state_content_hash = ?2, updated_at = ?3
             WHERE id = ?4",
            params![
                state_payload_json,
                branch_update.state_hash,
                event.committed_at,
                event.instance_id,
            ],
        )?;

        // Insert effect records
        for effect in effects {
            tx.execute(
                "INSERT INTO activity_effect_records
                 (id, instance_id, event_id, capability, payload_json,
                  status, result_json, error_text, correlation_id,
                  created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    effect.id,
                    effect.instance_id,
                    effect.event_id,
                    effect.capability,
                    effect.payload_json,
                    effect.status,
                    effect.result_json,
                    effect.error_text,
                    effect.correlation_id,
                    effect.created_at,
                    effect.updated_at,
                ],
            )?;
        }

        tx.commit()?;
        Ok(())
    }

    fn transactional_god_mutation(
        &self,
        event: &EventRecord,
        branch_update: &BranchUpdate,
        audit: &AuditRecord,
        state_payload_json: &str,
    ) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;

        // Insert the event
        tx.execute(
            "INSERT INTO activity_events
             (id, instance_id, branch_id, sequence,
              previous_event_hash, resulting_state_hash, canonical_payload_hash,
              action_id, actor, visibility, logical_time,
              event_json, committed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                event.id,
                event.instance_id,
                event.branch_id,
                event.sequence,
                event.previous_event_hash,
                event.resulting_state_hash,
                event.canonical_payload_hash,
                event.action_id,
                event.actor,
                event.visibility,
                event.logical_time,
                event.event_json,
                event.committed_at,
            ],
        )?;

        // Update the branch (mark as god-modified)
        tx.execute(
            "UPDATE activity_branches
             SET event_count = ?1, last_event_hash = ?2, last_state_hash = ?3,
                 is_god_modified = 1
             WHERE id = ?4",
            params![
                branch_update.event_count,
                branch_update.event_hash,
                branch_update.state_hash,
                branch_update.branch_id,
            ],
        )?;

        tx.execute(
            "UPDATE activity_instances
             SET state_payload_json = ?1, state_content_hash = ?2, updated_at = ?3
             WHERE id = ?4",
            params![
                state_payload_json,
                branch_update.state_hash,
                event.committed_at,
                event.instance_id,
            ],
        )?;

        // Write audit entry
        tx.execute(
            "INSERT INTO activity_audit
             (id, instance_id, branch_id, event_id, kind, description, audit_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                audit.id,
                audit.instance_id,
                audit.branch_id,
                audit.event_id,
                audit.kind,
                audit.description,
                audit.audit_json,
                audit.created_at,
            ],
        )?;

        tx.commit()?;
        Ok(())
    }

    // ── Fault detection ──────────────────────────────────────────────

    fn verify_event_chain(&self, branch_id: &str, from_sequence: i64) -> Result<Vec<String>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, sequence, previous_event_hash, canonical_payload_hash
             FROM activity_events
             WHERE branch_id = ?1 AND sequence >= ?2
             ORDER BY sequence ASC",
        )?;
        let mut faults = Vec::new();
        let mut prev_canonical_hash: Option<String> = if from_sequence > 0 {
            conn.query_row(
                "SELECT canonical_payload_hash FROM activity_events
                 WHERE branch_id = ?1 AND sequence < ?2
                 ORDER BY sequence DESC LIMIT 1",
                params![branch_id, from_sequence],
                |row| row.get(0),
            )
            .ok()
        } else {
            None
        };

        let rows = stmt.query_map(params![branch_id, from_sequence], |row| {
            let id: String = row.get(0)?;
            let seq: i64 = row.get(1)?;
            let prev_hash: Option<String> = row.get(2)?;
            let payload_hash: String = row.get(3)?;
            Ok((id, seq, prev_hash, payload_hash))
        })?;

        for row in rows {
            let (id, seq, prev_hash, current_payload_hash) = row?;

            // Check that this event's previous_event_hash matches the
            // canonical_payload_hash of the preceding event
            if let Some(ref expected) = prev_canonical_hash {
                match &prev_hash {
                    Some(actual) if actual == expected => {}
                    Some(actual) => {
                        faults.push(format!(
                            "seq {} ({}): expected prev_hash {}, got {}",
                            seq, id, expected, actual
                        ));
                    }
                    None => {
                        faults.push(format!(
                            "seq {} ({}): expected prev_hash {}, got None",
                            seq, id, expected
                        ));
                    }
                }
            } else if prev_hash.is_some() {
                faults.push(format!(
                    "seq {} ({}): first event has unexpected prev_hash",
                    seq, id
                ));
            }

            prev_canonical_hash = Some(current_payload_hash);
        }

        Ok(faults)
    }

    fn verify_checkpoint_integrity(&self, branch_id: &str) -> Result<Vec<String>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT cp.id, cp.sequence, cp.state_hash, cp.event_hash
             FROM activity_checkpoints cp
             WHERE cp.branch_id = ?1
             ORDER BY cp.sequence ASC",
        )?;
        let mut faults = Vec::new();

        let rows = stmt.query_map(params![branch_id], |row| {
            let id: String = row.get(0)?;
            let seq: i64 = row.get(1)?;
            let state_hash: String = row.get(2)?;
            let event_hash: String = row.get(3)?;
            Ok((id, seq, state_hash, event_hash))
        })?;

        for row in rows {
            let (cp_id, seq, cp_state_hash, cp_event_hash) = row?;

            // Check that the corresponding event exists and has matching hash
            let event_matches: bool = conn
                .query_row(
                    "SELECT COUNT(*) FROM activity_events
                 WHERE branch_id = ?1 AND sequence = ?2 AND resulting_state_hash = ?3",
                    params![branch_id, seq, cp_state_hash],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap_or(0)
                > 0;

            if !event_matches {
                faults.push(format!(
                    "checkpoint {} (seq {}): no event with matching state_hash {}",
                    cp_id, seq, cp_state_hash
                ));
            }

            if seq < 0 {
                continue;
            }

            // Verify checkpoint event_hash references the corresponding event
            // canonical hash.
            let event_exists: bool = conn
                .query_row(
                    "SELECT COUNT(*) FROM activity_events
                 WHERE branch_id = ?1 AND sequence = ?2 AND canonical_payload_hash = ?3",
                    params![branch_id, seq, cp_event_hash],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap_or(0)
                > 0;

            if !event_exists {
                faults.push(format!(
                    "checkpoint {} (seq {}): event_hash {} does not match any event id",
                    cp_id, seq, cp_event_hash
                ));
            }
        }

        Ok(faults)
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Row mapping helpers
// ═══════════════════════════════════════════════════════════════════════

fn map_branch_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<BranchRecord> {
    let is_god: i64 = row.get(4)?;
    Ok(BranchRecord {
        id: row.get(0)?,
        instance_id: row.get(1)?,
        parent_branch_id: row.get(2)?,
        fork_sequence: row.get(3)?,
        is_god_modified: is_god != 0,
        event_count: row.get(5)?,
        last_event_hash: row.get(6)?,
        last_state_hash: row.get(7)?,
        created_at_logical_time: row.get(8)?,
        created_at: row.get(9)?,
    })
}

fn map_event_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<EventRecord> {
    Ok(EventRecord {
        id: row.get(0)?,
        instance_id: row.get(1)?,
        branch_id: row.get(2)?,
        sequence: row.get(3)?,
        previous_event_hash: row.get(4)?,
        resulting_state_hash: row.get(5)?,
        canonical_payload_hash: row.get(6)?,
        action_id: row.get(7)?,
        actor: row.get(8)?,
        visibility: row.get(9)?,
        logical_time: row.get(10)?,
        event_json: row.get(11)?,
        committed_at: row.get(12)?,
    })
}

fn map_checkpoint_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<CheckpointRecord> {
    Ok(CheckpointRecord {
        id: row.get(0)?,
        instance_id: row.get(1)?,
        branch_id: row.get(2)?,
        sequence: row.get(3)?,
        state_hash: row.get(4)?,
        event_hash: row.get(5)?,
        logical_time: row.get(6)?,
        state_snapshot_json: row.get(7)?,
        created_at: row.get(8)?,
    })
}

fn map_effect_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<EffectRecord> {
    Ok(EffectRecord {
        id: row.get(0)?,
        instance_id: row.get(1)?,
        event_id: row.get(2)?,
        capability: row.get(3)?,
        payload_json: row.get(4)?,
        status: row.get(5)?,
        result_json: row.get(6)?,
        error_text: row.get(7)?,
        correlation_id: row.get(8)?,
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
    })
}

fn map_audit_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AuditRecord> {
    Ok(AuditRecord {
        id: row.get(0)?,
        instance_id: row.get(1)?,
        branch_id: row.get(2)?,
        event_id: row.get(3)?,
        kind: row.get(4)?,
        description: row.get(5)?,
        audit_json: row.get(6)?,
        created_at: row.get(7)?,
    })
}

// ═══════════════════════════════════════════════════════════════════════
// Tests
// ═══════════════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    fn make_store() -> SqliteActivityRepository {
        SqliteActivityRepository::new_in_memory().unwrap()
    }

    fn sample_instance(id: &str) -> ActivityInstanceRecord {
        let now = chrono::Utc::now().to_rfc3339();
        ActivityInstanceRecord {
            id: id.to_string(),
            lifecycle_state: "draft".into(),
            cartridge_id: "test.echo".into(),
            ruleset_version: "1.0.0".into(),
            state_schema_version: "1.0.0".into(),
            state_payload_json: r#"{"counter":0}"#.into(),
            state_content_hash: "ABC123".into(),
            main_branch_id: format!("{id}.main"),
            created_at: now.clone(),
            updated_at: now,
        }
    }

    fn sample_branch(id: &str, instance_id: &str, logical_time: i64) -> BranchRecord {
        let now = chrono::Utc::now().to_rfc3339();
        BranchRecord {
            id: id.to_string(),
            instance_id: instance_id.to_string(),
            parent_branch_id: None,
            fork_sequence: None,
            is_god_modified: false,
            event_count: 0,
            last_event_hash: None,
            last_state_hash: None,
            created_at_logical_time: logical_time,
            created_at: now,
        }
    }

    fn sample_event(
        id: &str,
        instance_id: &str,
        branch_id: &str,
        sequence: i64,
        action_id: &str,
    ) -> EventRecord {
        let now = chrono::Utc::now().to_rfc3339();
        EventRecord {
            id: id.to_string(),
            instance_id: instance_id.to_string(),
            branch_id: branch_id.to_string(),
            sequence,
            previous_event_hash: None,
            resulting_state_hash: format!("state_hash_{}", sequence),
            canonical_payload_hash: format!("payload_hash_{}", id),
            action_id: action_id.to_string(),
            actor: "alice".into(),
            visibility: "public".into(),
            logical_time: sequence,
            event_json: format!(r#"{{"seq":{}}}"#, sequence),
            committed_at: now,
        }
    }

    // ── Instance tests ───────────────────────────────────────────────

    #[test]
    fn create_and_get_instance() {
        let store = make_store();
        let instance = sample_instance("test_1");
        store.create_instance(&instance).unwrap();

        let loaded = store.get_instance("test_1").unwrap().unwrap();
        assert_eq!(loaded.id, "test_1");
        assert_eq!(loaded.lifecycle_state, "draft");
        assert_eq!(loaded.cartridge_id, "test.echo");
    }

    #[test]
    fn get_nonexistent_instance() {
        let store = make_store();
        let loaded = store.get_instance("nonexistent").unwrap();
        assert!(loaded.is_none());
    }

    #[test]
    fn update_instance_lifecycle() {
        let store = make_store();
        store.create_instance(&sample_instance("test_2")).unwrap();

        store.update_instance_lifecycle("test_2", "lobby").unwrap();
        let loaded = store.get_instance("test_2").unwrap().unwrap();
        assert_eq!(loaded.lifecycle_state, "lobby");
        assert_ne!(loaded.updated_at, loaded.created_at);
    }

    #[test]
    fn update_instance_state() {
        let store = make_store();
        store.create_instance(&sample_instance("test_3")).unwrap();

        store
            .update_instance_state("test_3", r#"{"counter":42}"#, "HASH456")
            .unwrap();
        let loaded = store.get_instance("test_3").unwrap().unwrap();
        assert_eq!(loaded.state_payload_json, r#"{"counter":42}"#);
        assert_eq!(loaded.state_content_hash, "HASH456");
    }

    // ── Branch tests ─────────────────────────────────────────────────

    #[test]
    fn create_and_get_branch() {
        let store = make_store();
        let instance = sample_instance("branch_test_1");
        store.create_instance(&instance).unwrap();

        let branch = sample_branch("branch_test_1.main", "branch_test_1", 0);
        store.create_branch(&branch).unwrap();

        let loaded = store.get_branch("branch_test_1.main").unwrap().unwrap();
        assert_eq!(loaded.id, "branch_test_1.main");
        assert!(!loaded.is_god_modified);
    }

    #[test]
    fn get_main_branch() {
        let store = make_store();
        let instance = sample_instance("main_test");
        store.create_instance(&instance).unwrap();

        let branch = sample_branch("main_test.main", "main_test", 0);
        store.create_branch(&branch).unwrap();

        let loaded = store.get_main_branch("main_test").unwrap().unwrap();
        assert_eq!(loaded.id, "main_test.main");
    }

    #[test]
    fn get_instance_branches_returns_all() {
        let store = make_store();
        let instance = sample_instance("multi_branch");
        store.create_instance(&instance).unwrap();

        store
            .create_branch(&sample_branch("mb1", "multi_branch", 0))
            .unwrap();
        store
            .create_branch(&sample_branch("mb2", "multi_branch", 1))
            .unwrap();

        let branches = store.get_instance_branches("multi_branch").unwrap();
        assert_eq!(branches.len(), 2);
    }

    #[test]
    fn delete_branch_cascades() {
        let store = make_store();
        let instance = sample_instance("del_test");
        store.create_instance(&instance).unwrap();
        store
            .create_branch(&sample_branch("del_test.main", "del_test", 0))
            .unwrap();
        store
            .append_event(&sample_event(
                "del_evt_1",
                "del_test",
                "del_test.main",
                0,
                "del_action_1",
            ))
            .unwrap();

        store.delete_branch("del_test.main").unwrap();
        assert!(store.get_branch("del_test.main").unwrap().is_none());
        assert_eq!(store.get_branch_event_count("del_test.main").unwrap(), 0);
    }

    // ── Event tests ──────────────────────────────────────────────────

    #[test]
    fn append_and_get_event() {
        let store = make_store();
        let instance = sample_instance("evt_test");
        store.create_instance(&instance).unwrap();
        store
            .create_branch(&sample_branch("evt_test.main", "evt_test", 0))
            .unwrap();

        store
            .append_event(&sample_event(
                "evt_1",
                "evt_test",
                "evt_test.main",
                0,
                "action_1",
            ))
            .unwrap();

        let loaded = store.get_event("evt_1").unwrap().unwrap();
        assert_eq!(loaded.sequence, 0);
        assert_eq!(loaded.action_id, "action_1");
    }

    #[test]
    fn get_branch_events_ordered() {
        let store = make_store();
        let instance = sample_instance("ordered");
        store.create_instance(&instance).unwrap();
        store
            .create_branch(&sample_branch("ordered.main", "ordered", 0))
            .unwrap();

        for i in 0..5 {
            store
                .append_event(&sample_event(
                    &format!("ord_{}", i),
                    "ordered",
                    "ordered.main",
                    i,
                    &format!("action_{}", i),
                ))
                .unwrap();
        }

        let events = store.get_branch_events("ordered.main", 2, 10).unwrap();
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].sequence, 2);
        assert_eq!(events[0].action_id, "action_2");
    }

    #[test]
    fn action_idempotence_unique_constraint() {
        let store = make_store();
        let instance = sample_instance("idempotent");
        store.create_instance(&instance).unwrap();
        store
            .create_branch(&sample_branch("idempotent.main", "idempotent", 0))
            .unwrap();
        store
            .append_event(&sample_event(
                "e1",
                "idempotent",
                "idempotent.main",
                0,
                "same_action",
            ))
            .unwrap();

        // Appending the same action_id should fail (UNIQUE constraint)
        let result = store.append_event(&sample_event(
            "e2",
            "idempotent",
            "idempotent.main",
            1,
            "same_action",
        ));
        assert!(result.is_err());
    }

    #[test]
    fn get_event_by_action_id() {
        let store = make_store();
        let instance = sample_instance("by_action");
        store.create_instance(&instance).unwrap();
        store
            .create_branch(&sample_branch("by_action.main", "by_action", 0))
            .unwrap();
        store
            .append_event(&sample_event(
                "e_find",
                "by_action",
                "by_action.main",
                0,
                "unique_action",
            ))
            .unwrap();

        let found = store
            .get_event_by_action_id("by_action", "unique_action")
            .unwrap();
        assert!(found.is_some());
        assert_eq!(found.unwrap().id, "e_find");

        let not_found = store
            .get_event_by_action_id("by_action", "nonexistent")
            .unwrap();
        assert!(not_found.is_none());
    }

    #[test]
    fn get_last_event() {
        let store = make_store();
        let instance = sample_instance("last_evt");
        store.create_instance(&instance).unwrap();
        store
            .create_branch(&sample_branch("last_evt.main", "last_evt", 0))
            .unwrap();

        for i in 0..3 {
            store
                .append_event(&sample_event(
                    &format!("last_{}", i),
                    "last_evt",
                    "last_evt.main",
                    i,
                    &format!("a_{}", i),
                ))
                .unwrap();
        }

        let last = store.get_last_event("last_evt.main").unwrap().unwrap();
        assert_eq!(last.sequence, 2);
        assert_eq!(last.action_id, "a_2");
    }

    // ── Checkpoint tests ─────────────────────────────────────────────

    #[test]
    fn create_and_get_latest_checkpoint() {
        let store = make_store();
        let instance = sample_instance("cp_test");
        store.create_instance(&instance).unwrap();
        store
            .create_branch(&sample_branch("cp_test.main", "cp_test", 0))
            .unwrap();

        let now = chrono::Utc::now().to_rfc3339();
        store
            .create_checkpoint(&CheckpointRecord {
                id: "cp_1".into(),
                instance_id: "cp_test".into(),
                branch_id: "cp_test.main".into(),
                sequence: 5,
                state_hash: "state_5".into(),
                event_hash: "evt_5".into(),
                logical_time: 5,
                state_snapshot_json: r#"{"counter":5}"#.into(),
                created_at: now,
            })
            .unwrap();

        let latest = store
            .get_latest_checkpoint("cp_test.main")
            .unwrap()
            .unwrap();
        assert_eq!(latest.sequence, 5);
        assert_eq!(latest.state_hash, "state_5");
    }

    // ── Play session tests ───────────────────────────────────────────

    #[test]
    fn create_and_end_play_session() {
        let store = make_store();
        let instance = sample_instance("session_test");
        store.create_instance(&instance).unwrap();
        store
            .create_branch(&sample_branch("session_test.main", "session_test", 0))
            .unwrap();

        let now = chrono::Utc::now().to_rfc3339();
        store
            .create_play_session(&PlaySessionRecord {
                id: "session_1".into(),
                instance_id: "session_test".into(),
                participant_id: "alice".into(),
                started_at: now.clone(),
                ended_at: None,
            })
            .unwrap();

        let later = chrono::Utc::now().to_rfc3339();
        store.end_play_session("session_1", &later).unwrap();
    }

    // ── Effect tests ─────────────────────────────────────────────────

    #[test]
    fn create_and_query_pending_effects() {
        let store = make_store();
        let instance = sample_instance("eff_test");
        store.create_instance(&instance).unwrap();
        store
            .create_branch(&sample_branch("eff_test.main", "eff_test", 0))
            .unwrap();
        store
            .append_event(&sample_event(
                "eff_evt",
                "eff_test",
                "eff_test.main",
                0,
                "eff_action",
            ))
            .unwrap();

        let now = chrono::Utc::now().to_rfc3339();
        store
            .create_effect_record(&EffectRecord {
                id: "eff_1".into(),
                instance_id: "eff_test".into(),
                event_id: "eff_evt".into(),
                capability: "llm.narration".into(),
                payload_json: r#"{"text":"hello"}"#.into(),
                status: "pending".into(),
                result_json: None,
                error_text: None,
                correlation_id: None,
                created_at: now.clone(),
                updated_at: now,
            })
            .unwrap();

        let pending = store.get_pending_effects("eff_test").unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].capability, "llm.narration");

        store
            .update_effect_status("eff_1", "completed", Some(r#"{"ok":true}"#), None)
            .unwrap();

        let pending_after = store.get_pending_effects("eff_test").unwrap();
        assert!(pending_after.is_empty());
    }

    // ── Audit tests ──────────────────────────────────────────────────

    #[test]
    fn append_and_get_audit_entries() {
        let store = make_store();
        let instance = sample_instance("audit_test");
        store.create_instance(&instance).unwrap();
        store
            .create_branch(&sample_branch("audit_test.main", "audit_test", 0))
            .unwrap();

        let now = chrono::Utc::now().to_rfc3339();
        store
            .append_audit_entry(&AuditRecord {
                id: "audit_1".into(),
                instance_id: "audit_test".into(),
                branch_id: "audit_test.main".into(),
                event_id: None,
                kind: "god_mutate".into(),
                description: "GOD mutation applied".into(),
                audit_json: r#"{"command":"reveal"}"#.into(),
                created_at: now,
            })
            .unwrap();

        let entries = store.get_audit_entries("audit_test").unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].kind, "god_mutate");
    }

    // ── Transactional tests ──────────────────────────────────────────

    #[test]
    fn transactional_append_event_updates_branch_and_creates_effects() {
        let store = make_store();
        let instance = sample_instance("tx_test");
        store.create_instance(&instance).unwrap();
        store
            .create_branch(&sample_branch("tx_test.main", "tx_test", 0))
            .unwrap();

        let now = chrono::Utc::now().to_rfc3339();
        let event = sample_event("tx_evt", "tx_test", "tx_test.main", 0, "tx_action");
        let branch_update = BranchUpdate {
            branch_id: "tx_test.main".into(),
            event_hash: event.id.clone(),
            state_hash: "tx_state_hash".into(),
            event_count: 1,
        };
        let effects = vec![EffectRecord {
            id: "tx_eff".into(),
            instance_id: "tx_test".into(),
            event_id: "tx_evt".into(),
            capability: "test.capability".into(),
            payload_json: "{}".into(),
            status: "pending".into(),
            result_json: None,
            error_text: None,
            correlation_id: None,
            created_at: now.clone(),
            updated_at: now,
        }];

        store
            .transactional_append_event(&event, &branch_update, &effects, r#"{"value":1}"#)
            .unwrap();

        // Verify event exists
        assert!(store.get_event("tx_evt").unwrap().is_some());

        // Verify branch updated
        let branch = store.get_branch("tx_test.main").unwrap().unwrap();
        assert_eq!(branch.event_count, 1);
        assert_eq!(branch.last_state_hash.as_deref(), Some("tx_state_hash"));

        // Verify effects created
        let pending = store.get_pending_effects("tx_test").unwrap();
        assert_eq!(pending.len(), 1);

        let instance = store.get_instance("tx_test").unwrap().unwrap();
        assert_eq!(instance.state_payload_json, r#"{"value":1}"#);
        assert_eq!(instance.state_content_hash, "tx_state_hash");
    }

    #[test]
    fn transactional_god_mutation_marks_branch_and_writes_audit() {
        let store = make_store();
        let instance = sample_instance("god_test");
        store.create_instance(&instance).unwrap();
        store
            .create_branch(&sample_branch("god_test.main", "god_test", 0))
            .unwrap();

        let now = chrono::Utc::now().to_rfc3339();
        let event = sample_event("god_evt", "god_test", "god_test.main", 0, "god_action");
        let branch_update = BranchUpdate {
            branch_id: "god_test.main".into(),
            event_hash: "god_evt".into(),
            state_hash: "god_state".into(),
            event_count: 1,
        };
        let audit = AuditRecord {
            id: "god_audit".into(),
            instance_id: "god_test".into(),
            branch_id: "god_test.main".into(),
            event_id: Some("god_evt".into()),
            kind: "god_mutate".into(),
            description: "GOD override".into(),
            audit_json: r#"{"reason":"test"}"#.into(),
            created_at: now,
        };

        store
            .transactional_god_mutation(&event, &branch_update, &audit, r#"{"god":true}"#)
            .unwrap();

        // Verify branch is god-modified
        let branch = store.get_branch("god_test.main").unwrap().unwrap();
        assert!(branch.is_god_modified);
        let instance = store.get_instance("god_test").unwrap().unwrap();
        assert_eq!(instance.state_payload_json, r#"{"god":true}"#);

        // Verify audit entry
        let entries = store.get_audit_entries("god_test").unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "god_audit");
    }

    // ── Fault detection tests ────────────────────────────────────────

    #[test]
    fn verify_event_chain_intact() {
        let store = make_store();
        let instance = sample_instance("chain_ok");
        store.create_instance(&instance).unwrap();
        store
            .create_branch(&sample_branch("chain_ok.main", "chain_ok", 0))
            .unwrap();

        // Append events with proper chain: each event's previous_event_hash
        // must match the previous event's canonical_payload_hash
        let now = chrono::Utc::now().to_rfc3339();
        let payloads = ["payload_hash_a", "payload_hash_b", "payload_hash_c"];
        for i in 0..3 {
            let prev = if i > 0 {
                Some(payloads[i - 1].to_string())
            } else {
                None
            };
            store
                .append_event(&EventRecord {
                    id: format!("chain_{}", i),
                    instance_id: "chain_ok".into(),
                    branch_id: "chain_ok.main".into(),
                    sequence: i as i64,
                    previous_event_hash: prev,
                    resulting_state_hash: format!("state_{}", i),
                    canonical_payload_hash: payloads[i].to_string(),
                    action_id: format!("a_{}", i),
                    actor: "alice".into(),
                    visibility: "public".into(),
                    logical_time: i as i64,
                    event_json: format!(r#"{{"seq":{}}}"#, i),
                    committed_at: now.clone(),
                })
                .unwrap();
        }

        let faults = store.verify_event_chain("chain_ok.main", 0).unwrap();
        assert!(faults.is_empty(), "expected no faults, got: {:?}", faults);
    }

    #[test]
    fn get_branch_event_count_returns_correct_count() {
        let store = make_store();
        let instance = sample_instance("count_test");
        store.create_instance(&instance).unwrap();
        store
            .create_branch(&sample_branch("count_test.main", "count_test", 0))
            .unwrap();

        for i in 0..3 {
            store
                .append_event(&sample_event(
                    &format!("cnt_{}", i),
                    "count_test",
                    "count_test.main",
                    i,
                    &format!("ca_{}", i),
                ))
                .unwrap();
        }

        assert_eq!(store.get_branch_event_count("count_test.main").unwrap(), 3);
    }
}
