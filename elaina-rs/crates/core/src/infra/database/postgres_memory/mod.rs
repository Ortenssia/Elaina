//! PostgreSQL implementation of the character memory and operational ledgers.

mod consolidation;
mod query_terms;

use crate::interface::memory_types::{
    MemoryConsolidationJob, MemoryConsolidationResult, MemoryDelta,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::domain::task::{ActionPlan, TaskRecord};
use crate::infra::database::models::*;
use crate::infra::database::social_account_ledger::SocialAccountLedger;
use crate::infra::database::{MemoryRepo, SecurityLedger, TaskLedger};
use crate::interface::command::CommandKind;
use crate::interface::social_account::{
    ConnectorPolicy, ConnectorStatus, SocialAuditEntry, SocialInboundEvent, SocialOutboundDraft,
};
use crate::interface::{AppObject, ObjectMetadata, ObjectType};
use crate::{AppError, Result};

use super::postgres::{PgExecutor, PostgresDatabase};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ManagedLoreSyncReport {
    pub entries: usize,
    pub removed: usize,
}

pub struct PostgresMemoryRepository {
    metadata: ObjectMetadata,
    database: Arc<PostgresDatabase>,
}

impl PostgresMemoryRepository {
    pub fn new(database: Arc<PostgresDatabase>) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "database.memory",
                ObjectType::Repository,
                "PostgreSQL Memory Repository",
            ),
            database,
        }
    }

    pub fn database(&self) -> &Arc<PostgresDatabase> {
        &self.database
    }

    #[cfg(test)]
    pub fn new_for_tests() -> Result<Self> {
        Ok(Self::new(Arc::new(PostgresDatabase::isolated_from_env()?)))
    }

    pub fn sync_managed_lore_entries(
        &self,
        source: &str,
        entries: &[LoreEntry],
    ) -> Result<ManagedLoreSyncReport> {
        let source = source.trim();
        if source.is_empty() || !source.starts_with("canon.character.") {
            return Err(AppError::Config(format!(
                "Managed lore source is invalid: {source:?}"
            )));
        }
        let mut desired = HashSet::new();
        for entry in entries {
            let key = entry.key.trim();
            if key.is_empty() || entry.source != source || !desired.insert(key.to_string()) {
                return Err(AppError::Config(format!(
                    "Managed lore entry has an invalid source or duplicate key: {key:?}"
                )));
            }
        }

        let mut conn = self.database.connection()?;
        let mut tx = conn.transaction()?;
        for key in &desired {
            if let Some(row) =
                tx.query_opt("SELECT source FROM world_book WHERE key = $1", &[key])?
            {
                let existing: String = row.get(0);
                if existing != source {
                    return Err(AppError::Config(format!(
                        "Canonical World Book key {key:?} collides with source {existing:?}"
                    )));
                }
            }
        }
        let existing: HashSet<String> = tx
            .query("SELECT key FROM world_book WHERE source = $1", &[&source])?
            .into_iter()
            .map(|row| row.get(0))
            .collect();
        for entry in entries {
            tx.execute(
                "INSERT INTO world_book
                 (key,value,is_active,source,secondary_keys,priority,insertion_position,
                  scan_depth,scope,match_mode,case_sensitive)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)
                 ON CONFLICT (key) DO UPDATE SET
                   value=excluded.value,is_active=excluded.is_active,source=excluded.source,
                   secondary_keys=excluded.secondary_keys,priority=excluded.priority,
                   insertion_position=excluded.insertion_position,scan_depth=excluded.scan_depth,
                   scope=excluded.scope,match_mode=excluded.match_mode,
                   case_sensitive=excluded.case_sensitive",
                &[
                    &entry.key.trim(),
                    &entry.value.trim(),
                    &entry.is_active,
                    &source,
                    &entry.secondary_keys.trim(),
                    &entry.priority,
                    &entry.insertion_position,
                    &entry.scan_depth,
                    &entry.scope,
                    &entry.match_mode,
                    &entry.case_sensitive,
                ],
            )?;
        }
        let stale: Vec<String> = existing.difference(&desired).cloned().collect();
        for key in &stale {
            tx.execute(
                "DELETE FROM world_book WHERE key = $1 AND source = $2",
                &[key, &source],
            )?;
        }
        tx.commit()?;
        Ok(ManagedLoreSyncReport {
            entries: entries.len(),
            removed: stale.len(),
        })
    }

    fn all_lore(&self) -> Result<Vec<LoreEntry>> {
        let mut conn = self.database.connection()?;
        Ok(conn
            .query(
                "SELECT key,value,is_active,source,secondary_keys,priority,insertion_position,
                        scan_depth,scope,match_mode,case_sensitive
                 FROM world_book ORDER BY key",
                &[],
            )?
            .into_iter()
            .map(lore_from_row)
            .collect())
    }

    /// The row owner is explicit even when textual session IDs are reused.
    fn recent_owned_turns(
        &self,
        limit: usize,
        session_id: &str,
        room: bool,
    ) -> Result<Vec<DialogueTurn>> {
        let mut conn = self.database.connection()?;
        let mut turns: Vec<_> = conn
            .query(
                "SELECT sender,zh_text,ja_text,timestamp,mood_state FROM dialogue_history
             WHERE session_id=$1 AND (mood_state='stardust_room')=$3 ORDER BY id DESC LIMIT $2",
                &[&session_id, &(limit as i64), &room],
            )?
            .into_iter()
            .map(dialogue_from_row_without_id)
            .collect();
        turns.reverse();
        Ok(turns)
    }
    fn search_owned_history(
        &self,
        query: &str,
        limit: usize,
        session_id: &str,
        room: bool,
    ) -> Result<Vec<DialogueTurn>> {
        let clean = clean_dialogue_query(query);
        if clean.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let candidate_limit = limit.saturating_mul(64).clamp(128, 512) as i64;
        let patterns = query_terms::patterns(&clean);
        let mut conn = self.database.connection()?;
        let mut turns: Vec<(i64, DialogueTurn)> = conn
            .query(
                "SELECT id,sender,zh_text,ja_text,timestamp,mood_state
                 FROM dialogue_history WHERE session_id=$1 AND (mood_state='stardust_room')=$3 ORDER BY id DESC LIMIT $2",
                &[&session_id, &candidate_limit, &room],
            )?
            .into_iter()
            .map(dialogue_from_row_with_id)
            .collect();
        let keyword = conn.query(
            "SELECT id,sender,zh_text,ja_text,timestamp,mood_state
             FROM dialogue_history WHERE session_id=$1 AND (mood_state='stardust_room')=$5
             AND (zh_text ILIKE ANY($2::text[]) OR ja_text ILIKE ANY($2::text[]))
             ORDER BY greatest(similarity(zh_text,$3),similarity(ja_text,$3)) DESC,id DESC
             LIMIT $4",
            &[
                &session_id,
                &patterns,
                &clean,
                &(limit.saturating_mul(4).clamp(4, 64) as i64),
                &room,
            ],
        )?;
        let keyword_turns: Vec<(i64, DialogueTurn)> =
            keyword.into_iter().map(dialogue_from_row_with_id).collect();
        let keyword_ids = keyword_turns.iter().map(|item| item.0).collect::<Vec<_>>();
        let mut ids = turns.iter().map(|item| item.0).collect::<HashSet<_>>();
        for turn in keyword_turns {
            if ids.insert(turn.0) {
                turns.push(turn);
            }
        }
        let hit_ids = rank_dialogue_turn_ids(&clean, limit, &turns, keyword_ids);
        if hit_ids.is_empty() {
            return Ok(Vec::new());
        }

        // Recall coherent exchanges rather than detached utterances. For a
        // user/room hit include the following reply; for an assistant hit
        // include the preceding prompt. Probe only the ranked hits through
        // the (session_id, id) index instead of computing a window over the
        // entire session. The predicates preserve adjacency even when IDs
        // have gaps or other sessions are interleaved.
        let rows = conn.query(
            "WITH hits AS (
                 SELECT id,sender FROM dialogue_history
                 WHERE session_id=$1 AND id=ANY($2) AND (mood_state='stardust_room')=$3
             ), selected_ids AS (
                 SELECT id FROM hits
                 UNION
                 SELECT CASE WHEN hit.sender IN ('user','room') THEN
                     (SELECT next_turn.id FROM dialogue_history next_turn
                      WHERE next_turn.session_id=$1 AND next_turn.id>hit.id
                        AND (next_turn.mood_state='stardust_room')=$3
                      ORDER BY next_turn.id ASC LIMIT 1)
                     ELSE
                     (SELECT previous_turn.id FROM dialogue_history previous_turn
                      WHERE previous_turn.session_id=$1 AND previous_turn.id<hit.id
                        AND (previous_turn.mood_state='stardust_room')=$3
                      ORDER BY previous_turn.id DESC LIMIT 1)
                 END
                 FROM hits hit
             )
             SELECT d.sender,d.zh_text,d.ja_text,d.timestamp,d.mood_state
             FROM dialogue_history d
             JOIN selected_ids selected ON selected.id=d.id
             WHERE d.session_id=$1 AND (d.mood_state='stardust_room')=$3
             ORDER BY d.id ASC",
            &[&session_id, &hit_ids, &room],
        )?;
        Ok(rows.into_iter().map(dialogue_from_row_without_id).collect())
    }

    fn count(&self, table: &'static str) -> Result<i64> {
        let allowed = [
            "dialogue_history",
            "user_facts",
            "episodic_milestones",
            "world_book",
            "security_audit_log",
            "security_grants",
        ];
        if !allowed.contains(&table) {
            return Err(AppError::Database(format!("invalid count table: {table}")));
        }
        let mut conn = self.database.connection()?;
        Ok(conn
            .query_one(
                &format!(
                    "SELECT count(*)::bigint FROM {table}{}",
                    if table == "dialogue_history" {
                        " WHERE mood_state <> 'stardust_room'"
                    } else {
                        ""
                    }
                ),
                &[],
            )?
            .get(0))
    }

    fn memory_counts(&self) -> Result<HashMap<String, i64>> {
        let mut conn = self.database.connection()?;
        let custom: i64 = conn
            .query_one(
                "SELECT count(*)::bigint FROM world_book
                 WHERE source NOT LIKE 'canon.character.%'",
                &[],
            )?
            .get(0);
        Ok(HashMap::from([
            ("dialogue_history".into(), self.count("dialogue_history")?),
            ("user_facts".into(), self.count("user_facts")?),
            (
                "episodic_milestones".into(),
                self.count("episodic_milestones")?,
            ),
            ("world_book_total".into(), self.count("world_book")?),
            (
                "security_audit_log".into(),
                self.count("security_audit_log")?,
            ),
            ("security_grants".into(), self.count("security_grants")?),
            ("world_book_custom".into(), custom),
        ]))
    }
}

impl MemoryRepo for PostgresMemoryRepository {
    fn record_memory_exchange(
        &self,
        user: &str,
        ja: &str,
        zh: &str,
        session: &str,
        enqueue: bool,
    ) -> Result<()> {
        self.record_exchange(user, ja, zh, session, enqueue)
    }
    fn claim_memory_consolidation(&self) -> Result<Option<MemoryConsolidationJob>> {
        self.claim_consolidation()
    }
    fn fail_memory_consolidation(&self, job: &MemoryConsolidationJob, error: &str) -> Result<()> {
        self.fail_consolidation(job, error)
    }
    fn retry_failed_memory_consolidations(&self) -> Result<()> {
        self.retry_failed_consolidations()
    }
    fn memory_consolidation_status(&self, limit: usize) -> Result<serde_json::Value> {
        self.consolidation_status(limit)
    }
    fn resolve_memory_consolidation(
        &self,
        id: i64,
        skip: bool,
        reason: &str,
        actor: &str,
    ) -> Result<()> {
        self.resolve_consolidation(id, skip, reason, actor)
    }

    fn apply_memory_delta(
        &self,
        job: Option<&MemoryConsolidationJob>,
        delta: &MemoryDelta,
    ) -> Result<Option<MemoryConsolidationResult>> {
        self.apply_delta(job, delta)
    }

    fn persistence_health(&self) -> Result<serde_json::Value> {
        self.database.health_snapshot()
    }

    fn add_dialogue_turn(
        &self,
        sender: &str,
        zh_text: &str,
        ja_text: &str,
        mood_state: &str,
        session_id: &str,
    ) -> Result<()> {
        let mut conn = self.database.connection()?;
        conn.execute(
            "INSERT INTO dialogue_history(sender,zh_text,ja_text,mood_state,session_id)
             VALUES($1,$2,$3,$4,$5)",
            &[&sender, &zh_text, &ja_text, &mood_state, &session_id],
        )?;
        Ok(())
    }

    fn get_recent_dialogue_turns(
        &self,
        limit: usize,
        session_id: &str,
    ) -> Result<Vec<DialogueTurn>> {
        self.recent_owned_turns(limit, session_id, false)
    }
    fn search_dialogue_history(
        &self,
        query: &str,
        limit: usize,
        session_id: &str,
    ) -> Result<Vec<DialogueTurn>> {
        self.search_owned_history(query, limit, session_id, false)
    }
    fn record_room_exchange(
        &self,
        session_id: &str,
        participant: &str,
        context: &str,
        reply: &str,
    ) -> Result<()> {
        let mut connection = self.database.connection()?;
        let mut transaction = connection.transaction()?;
        let insert = "INSERT INTO dialogue_history(sender,zh_text,ja_text,mood_state,session_id) VALUES($1,$2,'','stardust_room',$3)";
        transaction.execute(insert, &[&"room", &context, &session_id])?;
        transaction.execute(insert, &[&participant, &reply, &session_id])?;
        transaction.commit()
    }

    fn get_recent_room_turns(&self, limit: usize, session_id: &str) -> Result<Vec<DialogueTurn>> {
        self.recent_owned_turns(limit, session_id, true)
    }
    fn search_room_history(
        &self,
        query: &str,
        limit: usize,
        session_id: &str,
    ) -> Result<Vec<DialogueTurn>> {
        self.search_owned_history(query, limit, session_id, true)
    }

    fn upsert_user_fact(&self, key: &str, value: &str, confidence: f64) -> Result<()> {
        let mut conn = self.database.connection()?;
        conn.execute(
            "INSERT INTO user_facts(fact_key,fact_value,confidence,updated_at)
             VALUES($1,$2,$3,elaina_utc_now()) ON CONFLICT(fact_key) DO UPDATE SET
             fact_value=excluded.fact_value,confidence=excluded.confidence,
             updated_at=excluded.updated_at",
            &[&key, &value, &confidence],
        )?;
        Ok(())
    }

    fn get_all_user_facts(&self) -> Result<Vec<UserFact>> {
        let mut conn = self.database.connection()?;
        Ok(conn
            .query(
                "SELECT fact_key,fact_value,confidence,updated_at FROM user_facts
                 ORDER BY updated_at DESC",
                &[],
            )?
            .into_iter()
            .map(|row| {
                let updated: String = row.get(3);
                UserFact {
                    key: row.get(0),
                    value: row.get(1),
                    confidence: time_decay(row.get(2), &updated),
                    updated_at: parse_dt(&updated),
                }
            })
            .collect())
    }

    fn set_character_state(&self, key: &str, val_text: &str, val_num: f64) -> Result<()> {
        let mut conn = self.database.connection()?;
        conn.execute(
            "INSERT INTO character_state(key,val_text,val_num,updated_at)
             VALUES($1,$2,$3,elaina_utc_now()) ON CONFLICT(key) DO UPDATE SET
             val_text=excluded.val_text,val_num=excluded.val_num,updated_at=excluded.updated_at",
            &[&key, &val_text, &val_num],
        )?;
        Ok(())
    }

    fn get_character_state(&self, key: &str) -> Result<Option<CharacterState>> {
        let mut conn = self.database.connection()?;
        Ok(conn
            .query_opt(
                "SELECT key,val_text,val_num,updated_at FROM character_state WHERE key=$1",
                &[&key],
            )?
            .map(character_state_from_row))
    }

    fn get_all_character_states(&self) -> Result<HashMap<String, CharacterState>> {
        let mut conn = self.database.connection()?;
        Ok(conn
            .query(
                "SELECT key,val_text,val_num,updated_at FROM character_state",
                &[],
            )?
            .into_iter()
            .map(|row| {
                let state = character_state_from_row(row);
                (state.key.clone(), state)
            })
            .collect())
    }

    fn add_episodic_milestone(&self, event_type: &str, description: &str) -> Result<()> {
        let mut conn = self.database.connection()?;
        conn.execute(
            "INSERT INTO episodic_milestones(event_type,event_description) VALUES($1,$2)",
            &[&event_type, &description],
        )?;
        Ok(())
    }

    fn get_recent_milestones(&self, limit: usize) -> Result<Vec<serde_json::Value>> {
        let mut conn = self.database.connection()?;
        Ok(conn
            .query(
                "SELECT event_type,event_description,timestamp FROM episodic_milestones
                 ORDER BY id DESC LIMIT $1",
                &[&(limit as i64)],
            )?
            .into_iter()
            .map(|row| {
                serde_json::json!({
                    "event_type": row.get::<_,String>(0),
                    "event_description": row.get::<_,String>(1),
                    "timestamp": row.get::<_,String>(2),
                })
            })
            .collect())
    }

    fn get_recent_memory_milestones(&self, limit: usize) -> Result<Vec<serde_json::Value>> {
        let audit: Vec<String> = crate::domain::memory::rules::AUDIT_MILESTONE_EVENT_TYPES
            .iter()
            .map(|kind| kind.to_string())
            .collect();
        let mut conn = self.database.connection()?;
        Ok(conn
            .query(
                "SELECT event_type,event_description,timestamp FROM episodic_milestones
                 WHERE NOT (event_type = ANY($2))
                 ORDER BY id DESC LIMIT $1",
                &[&(limit as i64), &audit],
            )?
            .into_iter()
            .map(|row| {
                serde_json::json!({
                    "event_type": row.get::<_,String>(0),
                    "event_description": row.get::<_,String>(1),
                    "timestamp": row.get::<_,String>(2),
                })
            })
            .collect())
    }

    fn add_lore_entry(
        &self,
        key: &str,
        value: &str,
        is_active: bool,
        source: &str,
        secondary_keys: &str,
        priority: i32,
        insertion_position: &str,
        scan_depth: i32,
        scope: &str,
        match_mode: &str,
        case_sensitive: bool,
    ) -> Result<()> {
        let mut conn = self.database.connection()?;
        conn.execute(
            "INSERT INTO world_book
             (key,value,is_active,source,secondary_keys,priority,insertion_position,scan_depth,
              scope,match_mode,case_sensitive)
             VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value,is_active=excluded.is_active,
             source=excluded.source,secondary_keys=excluded.secondary_keys,
             priority=excluded.priority,insertion_position=excluded.insertion_position,
             scan_depth=excluded.scan_depth,scope=excluded.scope,match_mode=excluded.match_mode,
             case_sensitive=excluded.case_sensitive",
            &[
                &key.trim(),
                &value.trim(),
                &is_active,
                &source,
                &secondary_keys.trim(),
                &priority,
                &insertion_position,
                &scan_depth,
                &scope,
                &match_mode,
                &case_sensitive,
            ],
        )?;
        Ok(())
    }

    fn delete_lore_entry(&self, key: &str) -> Result<()> {
        self.database
            .connection()?
            .execute("DELETE FROM world_book WHERE key=$1", &[&key.trim()])?;
        Ok(())
    }

    fn get_all_lore_entries(&self) -> Result<Vec<LoreEntry>> {
        self.all_lore()
    }

    fn query_lore_entries(&self, text: &str) -> Result<Vec<LoreEntry>> {
        if text.trim().is_empty() {
            return Ok(Vec::new());
        }
        let mut matched: Vec<_> = self
            .all_lore()?
            .into_iter()
            .filter(|entry| entry.is_active && is_lore_triggered(entry, text))
            .collect();
        matched.sort_by_key(|entry| -entry.priority);
        Ok(matched)
    }

    fn get_memory_counts(&self) -> Result<HashMap<String, i64>> {
        self.memory_counts()
    }

    fn get_memory_snapshot(&self, limit: usize) -> Result<serde_json::Value> {
        let mut conn = self.database.connection()?;
        let dialogue = conn
            .query(
                "SELECT id,timestamp,sender,zh_text,ja_text,mood_state FROM dialogue_history
                 WHERE mood_state <> 'stardust_room' ORDER BY id DESC LIMIT $1",
                &[&(limit as i64)],
            )?
            .into_iter()
            .map(|r| serde_json::json!({"id":r.get::<_,i64>(0),"timestamp":r.get::<_,String>(1),"sender":r.get::<_,String>(2),"zh_text":r.get::<_,String>(3),"ja_text":r.get::<_,String>(4),"mood_state":r.get::<_,String>(5)}))
            .collect::<Vec<_>>();
        let facts = conn.query("SELECT fact_key,fact_value,confidence,updated_at FROM user_facts ORDER BY updated_at DESC", &[])?.into_iter().map(|r| serde_json::json!({"fact_key":r.get::<_,String>(0),"fact_value":r.get::<_,String>(1),"confidence":r.get::<_,f64>(2),"updated_at":r.get::<_,String>(3)})).collect::<Vec<_>>();
        let milestones = conn.query("SELECT id,event_type,event_description,timestamp FROM episodic_milestones ORDER BY id DESC LIMIT $1", &[&(limit as i64)])?.into_iter().map(|r| serde_json::json!({"id":r.get::<_,i64>(0),"event_type":r.get::<_,String>(1),"event_description":r.get::<_,String>(2),"timestamp":r.get::<_,String>(3)})).collect::<Vec<_>>();
        let lore = conn.query("SELECT key,value,is_active,source,created_at FROM world_book ORDER BY created_at DESC,key LIMIT $1", &[&(limit as i64)])?.into_iter().map(|r| serde_json::json!({"key":r.get::<_,String>(0),"value":r.get::<_,String>(1),"is_active":r.get::<_,bool>(2),"source":r.get::<_,String>(3),"created_at":r.get::<_,String>(4)})).collect::<Vec<_>>();
        Ok(serde_json::json!({
            "counts": self.memory_counts()?,
            "dialogue_history": dialogue,
            "user_facts": facts,
            "episodic_milestones": milestones,
            "world_book": lore,
            "security_audit_log": self.get_security_audit_log(limit)?,
            "security_grants": self.get_security_grants()?,
        }))
    }

    fn clear_memory(
        &self,
        dialogue_history: bool,
        user_facts: bool,
        milestones: bool,
        reset_character: bool,
        custom_lore: bool,
    ) -> Result<HashMap<String, i64>> {
        let mut conn = self.database.connection()?;
        let mut tx = conn.transaction()?;
        if dialogue_history || user_facts || milestones || reset_character {
            consolidation::lock(&mut tx)?;
            // Preserve any foreign-owner linked jobs while clearing Lumos derivation.
            tx.execute("DELETE FROM memory_consolidation_jobs j USING dialogue_history u, dialogue_history a
                        WHERE j.user_turn_id=u.id AND j.assistant_turn_id=a.id
                          AND u.mood_state <> 'stardust_room' AND a.mood_state <> 'stardust_room'", &[])?;
        }
        let mut affected = HashMap::new();
        if dialogue_history {
            affected.insert(
                "dialogue_history".into(),
                tx.execute(
                    "DELETE FROM dialogue_history WHERE mood_state <> 'stardust_room'",
                    &[],
                )? as i64,
            );
        }
        if user_facts {
            affected.insert(
                "user_facts".into(),
                tx.execute("DELETE FROM user_facts", &[])? as i64,
            );
        }
        if milestones {
            affected.insert(
                "episodic_milestones".into(),
                tx.execute("DELETE FROM episodic_milestones", &[])? as i64,
            );
        }
        if reset_character {
            affected.insert(
                "character_state".into(),
                tx.execute("DELETE FROM character_state", &[])? as i64,
            );
            tx.execute("INSERT INTO character_state(key,val_text,val_num) VALUES('intimacy','polite',20.0),('mood','Normal',0.0)", &[])?;
        }
        if custom_lore {
            affected.insert(
                "world_book_custom".into(),
                tx.execute(
                    "DELETE FROM world_book WHERE source NOT LIKE 'canon.character.%'",
                    &[],
                )? as i64,
            );
        }
        tx.commit()?;
        Ok(affected)
    }

    fn clear_memory_by_time_range(
        &self,
        start: &str,
        end: &str,
        dialogue_history: bool,
        user_facts: bool,
        milestones: bool,
        custom_lore: bool,
    ) -> Result<HashMap<String, i64>> {
        let mut conn = self.database.connection()?;
        let mut tx = conn.transaction()?;
        if dialogue_history || user_facts || milestones {
            consolidation::lock(&mut tx)?;
            // Preserve any foreign-owner linked jobs while clearing Lumos derivation.
            tx.execute("DELETE FROM memory_consolidation_jobs j USING dialogue_history u, dialogue_history a
                        WHERE j.user_turn_id=u.id AND j.assistant_turn_id=a.id
                          AND u.mood_state <> 'stardust_room' AND a.mood_state <> 'stardust_room'", &[])?;
        }
        let mut affected = HashMap::new();
        if dialogue_history {
            affected.insert(
                "dialogue_history".into(),
                tx.execute(
                    "DELETE FROM dialogue_history WHERE mood_state <> 'stardust_room' AND timestamp BETWEEN $1 AND $2",
                    &[&start, &end],
                )? as i64,
            );
        }
        if user_facts {
            affected.insert(
                "user_facts".into(),
                tx.execute(
                    "DELETE FROM user_facts WHERE updated_at BETWEEN $1 AND $2",
                    &[&start, &end],
                )? as i64,
            );
        }
        if milestones {
            affected.insert(
                "episodic_milestones".into(),
                tx.execute(
                    "DELETE FROM episodic_milestones WHERE timestamp BETWEEN $1 AND $2",
                    &[&start, &end],
                )? as i64,
            );
        }
        if custom_lore {
            affected.insert(
                "world_book_custom".into(),
                tx.execute(
                    "DELETE FROM world_book
                     WHERE source NOT LIKE 'canon.character.%'
                       AND created_at BETWEEN $1 AND $2",
                    &[&start, &end],
                )? as i64,
            );
        }
        tx.commit()?;
        Ok(affected)
    }

    fn clear_memory_by_keyword(
        &self,
        keyword: &str,
        dialogue_history: bool,
        user_facts: bool,
        milestones: bool,
        custom_lore: bool,
    ) -> Result<HashMap<String, i64>> {
        let keyword = keyword.trim();
        if keyword.is_empty() {
            return Ok(HashMap::new());
        }
        let like = format!("%{}%", escape_like_pattern(keyword));
        let mut conn = self.database.connection()?;
        let mut tx = conn.transaction()?;
        if dialogue_history || user_facts || milestones {
            consolidation::lock(&mut tx)?;
            // Preserve any foreign-owner linked jobs while clearing Lumos derivation.
            tx.execute("DELETE FROM memory_consolidation_jobs j USING dialogue_history u, dialogue_history a
                        WHERE j.user_turn_id=u.id AND j.assistant_turn_id=a.id
                          AND u.mood_state <> 'stardust_room' AND a.mood_state <> 'stardust_room'", &[])?;
        }
        let mut affected = HashMap::new();
        if dialogue_history {
            affected.insert("dialogue_history".into(), tx.execute("DELETE FROM dialogue_history WHERE mood_state <> 'stardust_room' AND (zh_text ILIKE $1 ESCAPE '\\' OR ja_text ILIKE $1 ESCAPE '\\' OR sender ILIKE $1 ESCAPE '\\')", &[&like])? as i64);
        }
        if user_facts {
            affected.insert("user_facts".into(), tx.execute("DELETE FROM user_facts WHERE fact_key ILIKE $1 ESCAPE '\\' OR fact_value ILIKE $1 ESCAPE '\\'", &[&like])? as i64);
        }
        if milestones {
            affected.insert("episodic_milestones".into(), tx.execute("DELETE FROM episodic_milestones WHERE event_type ILIKE $1 ESCAPE '\\' OR event_description ILIKE $1 ESCAPE '\\'", &[&like])? as i64);
        }
        if custom_lore {
            affected.insert(
                "world_book_custom".into(),
                tx.execute(
                    "DELETE FROM world_book
                     WHERE source NOT LIKE 'canon.character.%'
                       AND (key ILIKE $1 ESCAPE '\\' OR value ILIKE $1 ESCAPE '\\')",
                    &[&like],
                )? as i64,
            );
        }
        tx.commit()?;
        Ok(affected)
    }

    fn get_cached_embeddings(
        &self,
        namespace: &str,
        text_hashes: &[String],
    ) -> Result<HashMap<String, Vec<f32>>> {
        if text_hashes.is_empty() {
            return Ok(HashMap::new());
        }
        let mut conn = self.database.connection()?;
        let mut embeddings = HashMap::new();
        for chunk in text_hashes.chunks(256) {
            let hashes = chunk.to_vec();
            for row in conn.query("SELECT text_hash,embedding FROM embedding_cache WHERE namespace=$1 AND text_hash=ANY($2)", &[&namespace, &hashes])? {
                embeddings.insert(row.get(0), row.get(1));
            }
        }
        Ok(embeddings)
    }

    fn get_cached_embedding(&self, namespace: &str, text_hash: &str) -> Result<Option<Vec<f32>>> {
        let mut conn = self.database.connection()?;
        Ok(conn
            .query_opt(
                "SELECT embedding FROM embedding_cache WHERE namespace=$1 AND text_hash=$2",
                &[&namespace, &text_hash],
            )?
            .map(|row| row.get(0)))
    }

    fn insert_cached_embedding(
        &self,
        namespace: &str,
        text_hash: &str,
        text: &str,
        embedding: &[f32],
    ) -> Result<()> {
        let mut conn = self.database.connection()?;
        let embedding = embedding.to_vec();
        conn.execute("INSERT INTO embedding_cache(namespace,text_hash,text,embedding,dim,created_at) VALUES($1,$2,$3,$4,$5,elaina_utc_now()) ON CONFLICT(namespace,text_hash) DO UPDATE SET text=excluded.text,embedding=excluded.embedding,dim=excluded.dim,created_at=excluded.created_at", &[&namespace,&text_hash,&text,&embedding,&(embedding.len() as i32)])?;
        Ok(())
    }
}

impl SecurityLedger for PostgresMemoryRepository {
    fn append_security_audit(
        &self,
        decision: &crate::interface::security::SecurityDecision,
        correlation_id: Option<&str>,
        causation_id: Option<&str>,
    ) -> Result<()> {
        let mut conn = self.database.connection()?;
        let kind = serde_json::to_string(&decision.kind)?;
        let allowed_sources = serde_json::to_string(&decision.allowed_sources)?;
        conn.execute("INSERT INTO security_audit_log(command_id,correlation_id,causation_id,source,target,kind,protected,allowed,reason,allowed_sources) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)", &[&decision.command_id,&correlation_id.unwrap_or(""),&causation_id.unwrap_or(""),&decision.source,&decision.target,&kind,&decision.protected,&decision.allowed,&decision.reason,&allowed_sources])?;
        Ok(())
    }

    fn get_security_audit_log(&self, limit: usize) -> Result<Vec<serde_json::Value>> {
        let mut conn = self.database.connection()?;
        Ok(conn.query("SELECT id,timestamp,command_id,correlation_id,causation_id,source,target,kind,protected,allowed,reason,allowed_sources FROM security_audit_log ORDER BY id DESC LIMIT $1", &[&(limit as i64)])?.into_iter().map(|r| serde_json::json!({"id":r.get::<_,i64>(0),"timestamp":r.get::<_,String>(1),"command_id":r.get::<_,String>(2),"correlation_id":r.get::<_,String>(3),"causation_id":r.get::<_,String>(4),"source":r.get::<_,String>(5),"target":r.get::<_,String>(6),"kind":r.get::<_,String>(7),"protected":r.get::<_,bool>(8),"allowed":r.get::<_,bool>(9),"reason":r.get::<_,String>(10),"allowed_sources":r.get::<_,String>(11)})).collect())
    }

    fn get_security_grants(&self) -> Result<Vec<SecurityGrant>> {
        let mut conn = self.database.connection()?;
        Ok(conn.query("SELECT id,source,target,kind,allowed,reason,scope_json,expires_at,granted_by,created_at,updated_at FROM security_grants ORDER BY updated_at DESC,id DESC", &[])?.into_iter().map(security_grant_from_row).collect())
    }

    fn get_security_grant(
        &self,
        source: &str,
        target: &str,
        kind: &CommandKind,
    ) -> Result<Option<SecurityGrant>> {
        Ok(self
            .get_security_grant_candidates(source, target, kind)?
            .into_iter()
            .next())
    }

    fn get_security_grant_candidates(
        &self,
        source: &str,
        target: &str,
        kind: &CommandKind,
    ) -> Result<Vec<SecurityGrant>> {
        let kind = command_kind_key(kind)?;
        let mut conn = self.database.connection()?;
        Ok(conn.query("SELECT id,source,target,kind,allowed,reason,scope_json,expires_at,granted_by,created_at,updated_at FROM security_grants WHERE source=$1 AND target=$2 AND allowed AND (kind='' OR kind=$3) AND (expires_at IS NULL OR expires_at='' OR expires_at > elaina_utc_now()) ORDER BY CASE WHEN kind=$3 THEN 0 ELSE 1 END,updated_at DESC LIMIT 8", &[&source,&target,&kind])?.into_iter().map(security_grant_from_row).collect())
    }

    fn upsert_security_grant(
        &self,
        source: &str,
        target: &str,
        kind: Option<&CommandKind>,
        reason: &str,
        scope_json: &serde_json::Value,
        expires_at: Option<&str>,
        granted_by: &str,
    ) -> Result<SecurityGrant> {
        let kind = kind.map(command_kind_key).transpose()?.unwrap_or_default();
        let mut conn = self.database.connection()?;
        let row = conn.query_one("INSERT INTO security_grants(source,target,kind,allowed,reason,scope_json,expires_at,granted_by,created_at,updated_at) VALUES($1,$2,$3,TRUE,$4,$5,$6,$7,elaina_utc_now(),elaina_utc_now()) ON CONFLICT(source,target,kind) DO UPDATE SET allowed=TRUE,reason=excluded.reason,scope_json=excluded.scope_json,expires_at=excluded.expires_at,granted_by=excluded.granted_by,updated_at=excluded.updated_at RETURNING id,source,target,kind,allowed,reason,scope_json,expires_at,granted_by,created_at,updated_at", &[&source,&target,&kind,&reason,&scope_json,&expires_at,&granted_by])?;
        Ok(security_grant_from_row(row))
    }

    fn revoke_security_grant(
        &self,
        source: &str,
        target: &str,
        kind: Option<&CommandKind>,
    ) -> Result<()> {
        let kind = kind.map(command_kind_key).transpose()?.unwrap_or_default();
        self.database.connection()?.execute("UPDATE security_grants SET allowed=FALSE,updated_at=elaina_utc_now() WHERE source=$1 AND target=$2 AND kind=$3", &[&source,&target,&kind])?;
        Ok(())
    }
}

impl TaskLedger for PostgresMemoryRepository {
    fn upsert_task_record(&self, task: &TaskRecord) -> Result<()> {
        let payload = serde_json::to_value(task)?;
        let status = serde_json::to_value(&task.status)?
            .as_str()
            .unwrap_or("pending")
            .to_string();
        self.database.connection()?.execute("INSERT INTO task_records(id,status,priority,payload_json,created_at,updated_at) VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT(id) DO UPDATE SET status=excluded.status,priority=excluded.priority,payload_json=excluded.payload_json,updated_at=excluded.updated_at", &[&task.id,&status,&task.priority,&payload,&task.created_at.to_rfc3339(),&task.updated_at.to_rfc3339()])?;
        Ok(())
    }
    fn list_task_records(&self) -> Result<Vec<TaskRecord>> {
        let mut c = self.database.connection()?;
        c.query(
            "SELECT payload_json FROM task_records ORDER BY priority DESC,created_at",
            &[],
        )?
        .into_iter()
        .map(|row| serde_json::from_value(row.get(0)).map_err(AppError::from))
        .collect()
    }
    fn get_task_record(&self, id: &str) -> Result<Option<TaskRecord>> {
        let mut c = self.database.connection()?;
        c.query_opt("SELECT payload_json FROM task_records WHERE id=$1", &[&id])?
            .map(|row| serde_json::from_value(row.get(0)).map_err(AppError::from))
            .transpose()
    }
    fn upsert_action_plan(&self, plan: &ActionPlan) -> Result<()> {
        let payload = serde_json::to_value(plan)?;
        let status = serde_json::to_value(&plan.status)?
            .as_str()
            .unwrap_or("planned")
            .to_string();
        self.database.connection()?.execute("INSERT INTO action_plans(id,task_id,status,payload_json,created_at,updated_at) VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT(id) DO UPDATE SET task_id=excluded.task_id,status=excluded.status,payload_json=excluded.payload_json,updated_at=excluded.updated_at",&[&plan.id,&plan.task_id,&status,&payload,&plan.created_at.to_rfc3339(),&plan.updated_at.to_rfc3339()])?;
        Ok(())
    }
    fn list_action_plans(&self) -> Result<Vec<ActionPlan>> {
        let mut c = self.database.connection()?;
        c.query(
            "SELECT payload_json FROM action_plans ORDER BY created_at",
            &[],
        )?
        .into_iter()
        .map(|row| serde_json::from_value(row.get(0)).map_err(AppError::from))
        .collect()
    }
    fn get_action_plan(&self, id: &str) -> Result<Option<ActionPlan>> {
        let mut c = self.database.connection()?;
        c.query_opt("SELECT payload_json FROM action_plans WHERE id=$1", &[&id])?
            .map(|row| serde_json::from_value(row.get(0)).map_err(AppError::from))
            .transpose()
    }
}

impl SocialAccountLedger for PostgresMemoryRepository {
    fn save_social_connector_policy(&self, p: &ConnectorPolicy) -> Result<()> {
        let j = serde_json::to_value(p)?;
        self.database.connection()?.execute("INSERT INTO social_connector_policy(connector_id,platform,policy_json,updated_at) VALUES($1,$2,$3,elaina_utc_now()) ON CONFLICT(connector_id) DO UPDATE SET platform=excluded.platform,policy_json=excluded.policy_json,updated_at=excluded.updated_at",&[&p.connector_id,&p.platform,&j])?;
        Ok(())
    }
    fn get_social_connector_policy(&self, id: &str) -> Result<Option<ConnectorPolicy>> {
        json_opt(self.database.connection()?.query_opt(
            "SELECT policy_json FROM social_connector_policy WHERE connector_id=$1",
            &[&id],
        )?)
    }
    fn list_social_connector_ids(&self) -> Result<Vec<String>> {
        Ok(self
            .database
            .connection()?
            .query("SELECT connector_id FROM social_connector_policy", &[])?
            .into_iter()
            .map(|r| r.get(0))
            .collect())
    }
    fn save_social_connector_status(&self, s: &ConnectorStatus) -> Result<()> {
        let j = serde_json::to_value(s)?;
        self.database.connection()?.execute("INSERT INTO social_connector_status(connector_id,platform,status_json,updated_at) VALUES($1,$2,$3,elaina_utc_now()) ON CONFLICT(connector_id) DO UPDATE SET platform=excluded.platform,status_json=excluded.status_json,updated_at=excluded.updated_at",&[&s.connector_id,&s.platform,&j])?;
        Ok(())
    }
    fn get_social_connector_status(&self, id: &str) -> Result<Option<ConnectorStatus>> {
        json_opt(self.database.connection()?.query_opt(
            "SELECT status_json FROM social_connector_status WHERE connector_id=$1",
            &[&id],
        )?)
    }
    fn delete_social_connector(&self, id: &str) -> Result<()> {
        let mut c = self.database.connection()?;
        let mut t = c.transaction()?;
        t.execute(
            "DELETE FROM social_connector_policy WHERE connector_id=$1",
            &[&id],
        )?;
        t.execute(
            "DELETE FROM social_connector_status WHERE connector_id=$1",
            &[&id],
        )?;
        t.commit()?;
        Ok(())
    }
    fn save_social_inbox_event(&self, e: &SocialInboundEvent) -> Result<()> {
        let j = serde_json::to_value(e)?;
        self.database.connection()?.execute("INSERT INTO social_inbox(event_id,connector_id,platform,conversation_id,sender_id,event_json,received_at) VALUES($1,$2,$3,$4,$5,$6,$7)",&[&e.event_id,&e.connector_id,&e.platform,&e.conversation_id,&e.sender_id,&j,&e.received_at.to_rfc3339()])?;
        Ok(())
    }
    fn list_social_inbox(&self, id: &str) -> Result<Vec<SocialInboundEvent>> {
        json_list(self.database.connection()?.query("SELECT event_json FROM social_inbox WHERE connector_id=$1 ORDER BY received_at DESC LIMIT 200",&[&id])?)
    }
    fn count_social_inbox(&self, id: &str) -> Result<u64> {
        count_where(&self.database, "social_inbox", id)
    }
    fn trim_social_inbox(&self, id: &str, n: usize) -> Result<usize> {
        Ok(self.database.connection()?.execute("DELETE FROM social_inbox WHERE event_id IN(SELECT event_id FROM social_inbox WHERE connector_id=$1 ORDER BY received_at LIMIT $2)",&[&id,&(n as i64)])? as usize)
    }
    fn purge_social_inbox(&self, id: &str) -> Result<usize> {
        Ok(self
            .database
            .connection()?
            .execute("DELETE FROM social_inbox WHERE connector_id=$1", &[&id])? as usize)
    }
    fn save_social_draft(&self, d: &SocialOutboundDraft) -> Result<()> {
        let j = serde_json::to_value(d)?;
        self.database.connection()?.execute("INSERT INTO social_drafts(draft_id,connector_id,platform,conversation_id,draft_json) VALUES($1,$2,$3,$4,$5) ON CONFLICT(draft_id) DO UPDATE SET connector_id=excluded.connector_id,platform=excluded.platform,conversation_id=excluded.conversation_id,draft_json=excluded.draft_json",&[&d.draft_id,&d.connector_id,&d.platform,&d.conversation_id,&j])?;
        Ok(())
    }
    fn get_social_draft(&self, id: &str) -> Result<Option<SocialOutboundDraft>> {
        json_opt(self.database.connection()?.query_opt(
            "SELECT draft_json FROM social_drafts WHERE draft_id=$1",
            &[&id],
        )?)
    }
    fn list_social_drafts(&self, id: &str) -> Result<Vec<SocialOutboundDraft>> {
        json_list(self.database.connection()?.query("SELECT draft_json FROM social_drafts WHERE connector_id=$1 ORDER BY created_at DESC LIMIT 200",&[&id])?)
    }
    fn count_social_drafts(&self, id: &str) -> Result<u64> {
        count_where(&self.database, "social_drafts", id)
    }
    fn purge_social_drafts(&self, id: &str) -> Result<usize> {
        Ok(self
            .database
            .connection()?
            .execute("DELETE FROM social_drafts WHERE connector_id=$1", &[&id])?
            as usize)
    }
    fn save_social_audit_entry(&self, e: &SocialAuditEntry) -> Result<()> {
        let j = serde_json::to_value(e)?;
        self.database.connection()?.execute("INSERT INTO social_audit(audit_id,connector_id,platform,entry_json,created_at) VALUES($1,$2,$3,$4,$5)",&[&e.audit_id,&e.connector_id,&e.platform,&j,&e.created_at])?;
        Ok(())
    }
    fn list_social_audit(&self, id: &str) -> Result<Vec<SocialAuditEntry>> {
        json_list(self.database.connection()?.query("SELECT entry_json FROM social_audit WHERE connector_id=$1 ORDER BY created_at DESC LIMIT 500",&[&id])?)
    }
    fn count_social_audit(&self, id: &str) -> Result<u64> {
        count_where(&self.database, "social_audit", id)
    }
    fn trim_social_audit(&self, id: &str, n: usize) -> Result<usize> {
        Ok(self.database.connection()?.execute("DELETE FROM social_audit WHERE audit_id IN(SELECT audit_id FROM social_audit WHERE connector_id=$1 ORDER BY created_at LIMIT $2)",&[&id,&(n as i64)])? as usize)
    }
    fn purge_social_audit(&self, id: &str) -> Result<usize> {
        Ok(self
            .database
            .connection()?
            .execute("DELETE FROM social_audit WHERE connector_id=$1", &[&id])? as usize)
    }
}

impl AppObject for PostgresMemoryRepository {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

fn json_opt<T: serde::de::DeserializeOwned>(row: Option<tokio_postgres::Row>) -> Result<Option<T>> {
    row.map(|r| serde_json::from_value(r.get(0)).map_err(Into::into))
        .transpose()
}
fn json_list<T: serde::de::DeserializeOwned>(rows: Vec<tokio_postgres::Row>) -> Result<Vec<T>> {
    rows.into_iter()
        .map(|r| serde_json::from_value(r.get(0)).map_err(Into::into))
        .collect()
}
fn count_where(db: &PostgresDatabase, table: &'static str, id: &str) -> Result<u64> {
    let allowed = ["social_inbox", "social_drafts", "social_audit"];
    if !allowed.contains(&table) {
        return Err(AppError::Database("invalid social count table".into()));
    }
    let mut c = db.connection()?;
    Ok(c.query_one(
        &format!("SELECT count(*)::bigint FROM {table} WHERE connector_id=$1"),
        &[&id],
    )?
    .get::<_, i64>(0) as u64)
}
fn command_kind_key(kind: &CommandKind) -> Result<String> {
    kind.validate_unambiguous()?;
    Ok(serde_json::to_string(kind)?)
}
fn security_grant_from_row(row: tokio_postgres::Row) -> SecurityGrant {
    SecurityGrant {
        id: row.get(0),
        source: row.get(1),
        target: row.get(2),
        kind: row.get(3),
        allowed: row.get(4),
        reason: row.get(5),
        scope_json: row.get(6),
        expires_at: row.get(7),
        granted_by: row.get(8),
        created_at: row.get(9),
        updated_at: row.get(10),
    }
}
fn lore_from_row(row: tokio_postgres::Row) -> LoreEntry {
    LoreEntry {
        key: row.get(0),
        value: row.get(1),
        is_active: row.get(2),
        source: row.get(3),
        secondary_keys: row.get(4),
        priority: row.get(5),
        insertion_position: row.get(6),
        scan_depth: row.get(7),
        scope: row.get(8),
        match_mode: row.get(9),
        case_sensitive: row.get(10),
    }
}
fn dialogue_from_row_without_id(row: tokio_postgres::Row) -> DialogueTurn {
    DialogueTurn {
        sender: row.get(0),
        zh_text: row.get(1),
        ja_text: row.get(2),
        timestamp: parse_dt(&row.get::<_, String>(3)),
        mood_state: row.get(4),
    }
}
fn dialogue_from_row_with_id(row: tokio_postgres::Row) -> (i64, DialogueTurn) {
    let id = row.get(0);
    (
        id,
        DialogueTurn {
            sender: row.get(1),
            zh_text: row.get(2),
            ja_text: row.get(3),
            timestamp: parse_dt(&row.get::<_, String>(4)),
            mood_state: row.get(5),
        },
    )
}
fn character_state_from_row(row: tokio_postgres::Row) -> CharacterState {
    let updated: String = row.get(3);
    CharacterState {
        key: row.get(0),
        val_text: row.get(1),
        val_num: row.get(2),
        updated_at: parse_dt(&updated),
    }
}
pub(crate) fn parse_dt(value: &str) -> chrono::NaiveDateTime {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|v| v.naive_utc())
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f"))
        .unwrap_or_else(|_| chrono::Utc::now().naive_utc())
}
fn time_decay(confidence: f64, updated: &str) -> f64 {
    let days = (chrono::Utc::now().naive_utc() - parse_dt(updated)).num_hours() as f64 / 24.0;
    (confidence - 0.05 * days).max(0.1)
}
fn escape_like_pattern(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}
fn clean_dialogue_query(query: &str) -> String {
    query
        .split_whitespace()
        .map(|token| {
            token
                .trim_matches(|ch| matches!(ch, '"' | '\'' | '*'))
                .to_lowercase()
        })
        .filter(|token| !token.is_empty() && token != "and" && token != "or")
        .collect::<Vec<_>>()
        .join(" ")
}

fn rank_dialogue_turn_ids(
    clean: &str,
    limit: usize,
    all: &[(i64, DialogueTurn)],
    keyword: Vec<i64>,
) -> Vec<i64> {
    let docs = all
        .iter()
        .map(|(id, t)| (*id, format!("{} {}", t.zh_text, t.ja_text)))
        .collect::<Vec<_>>();
    let ranked = tfidf_search(clean, &docs);
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for id in ranked.into_iter().map(|v| v.0).chain(keyword) {
        if seen.insert(id) {
            out.push(id);
        }
    }
    out.truncate(limit);
    out
}
fn tfidf_search(query: &str, documents: &[(i64, String)]) -> Vec<(i64, f64)> {
    let qg = ngrams(query);
    if qg.is_empty() {
        return vec![];
    }
    let qtf = counter(&qg);
    let mut dvs = Vec::new();
    let mut df = HashMap::new();
    let mut terms = qtf.keys().cloned().collect::<HashSet<_>>();
    for (_, text) in documents {
        let tf = counter(&ngrams(text));
        for term in tf.keys() {
            *df.entry(term.clone()).or_insert(0usize) += 1;
        }
        terms.extend(tf.keys().cloned());
        dvs.push(tf);
    }
    let n = documents.len() as f64;
    let idf = terms
        .into_iter()
        .map(|t| {
            let d = *df.get(&t).unwrap_or(&0) as f64;
            let v = ((n + 1.0) / (d + 1.0)).ln() + 1.0;
            (t, v)
        })
        .collect::<HashMap<_, _>>();
    let (qv, qn) = normalize(&qtf, &idf);
    if qn == 0.0 {
        return vec![];
    }
    let mut r = documents
        .iter()
        .zip(dvs.iter())
        .map(|((id, _), dv)| {
            let dot = qv
                .iter()
                .filter_map(|(t, q)| dv.get(t).map(|d| q * d * idf.get(t).unwrap_or(&1.0)))
                .sum::<f64>();
            let dn = dv
                .iter()
                .map(|(t, d)| (d * idf.get(t).unwrap_or(&1.0)).powi(2))
                .sum::<f64>()
                .sqrt();
            (*id, if dn > 0.0 { dot / (qn * dn) } else { 0.0 })
        })
        .filter(|(_, s)| *s > 0.05)
        .collect::<Vec<_>>();
    r.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    r
}
fn ngrams(text: &str) -> Vec<String> {
    let c = text.to_lowercase().chars().collect::<Vec<_>>();
    let mut g = c.iter().map(ToString::to_string).collect::<Vec<_>>();
    g.extend(c.windows(2).map(|w| format!("{}{}", w[0], w[1])));
    g
}
fn counter(g: &[String]) -> HashMap<String, f64> {
    let mut m = HashMap::new();
    for v in g {
        *m.entry(v.clone()).or_insert(0.0) += 1.0;
    }
    m
}
fn normalize(tf: &HashMap<String, f64>, idf: &HashMap<String, f64>) -> (HashMap<String, f64>, f64) {
    let mut v = HashMap::new();
    let mut n = 0.0;
    for (t, c) in tf {
        let w = c * idf.get(t).unwrap_or(&1.0);
        v.insert(t.clone(), w);
        n += w * w;
    }
    (v, n.sqrt())
}

fn is_lore_triggered(entry: &LoreEntry, text: &str) -> bool {
    let keys = entry
        .key
        .split(',')
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .collect::<Vec<_>>();
    let primary = match entry.match_mode.as_str() {
        "word" => keys.iter().any(|k| {
            regex::Regex::new(&format!(r"(?i)\b{}\b", regex::escape(k)))
                .map(|r| r.is_match(text))
                .unwrap_or(false)
        }),
        "regex" => keys.iter().any(|k| {
            regex::Regex::new(&format!(
                "{}{}",
                if entry.case_sensitive { "" } else { "(?i)" },
                k
            ))
            .map(|r| r.is_match(text))
            .unwrap_or(false)
        }),
        "exact" => keys.iter().any(|k| {
            if entry.case_sensitive {
                text == *k
            } else {
                text.to_lowercase() == k.to_lowercase()
            }
        }),
        _ => {
            let hay = if entry.case_sensitive {
                text.to_string()
            } else {
                text.to_lowercase()
            };
            keys.iter().any(|k| {
                hay.contains(&if entry.case_sensitive {
                    (*k).to_string()
                } else {
                    k.to_lowercase()
                })
            })
        }
    };
    if !primary {
        return false;
    }
    let secondary = entry
        .secondary_keys
        .split(',')
        .map(str::trim)
        .filter(|k| !k.is_empty());
    if entry.case_sensitive {
        secondary.into_iter().all(|k| text.contains(k))
    } else {
        let lower = text.to_lowercase();
        secondary
            .into_iter()
            .all(|k| lower.contains(&k.to_lowercase()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lore(key: &str, value: &str, source: &str) -> LoreEntry {
        LoreEntry {
            key: key.to_string(),
            value: value.to_string(),
            is_active: true,
            source: source.to_string(),
            secondary_keys: String::new(),
            priority: 100,
            insertion_position: "in_context".to_string(),
            scan_depth: 5,
            scope: "global".to_string(),
            match_mode: "substring".to_string(),
            case_sensitive: false,
        }
    }

    #[test]
    fn dialogue_fact_embedding_and_snapshot_round_trip() {
        let repo = PostgresMemoryRepository::new_for_tests().unwrap();
        repo.add_dialogue_turn("user", "还记得那座城吗", "", "Normal", "companion")
            .unwrap();
        repo.upsert_user_fact("favorite_city", "罗贝塔", 0.9)
            .unwrap();
        repo.insert_cached_embedding("lore", "hash", "罗贝塔", &[0.25, 0.5])
            .unwrap();

        assert_eq!(
            repo.get_recent_dialogue_turns(4, "companion")
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            repo.search_dialogue_history("那座城", 4, "companion")
                .unwrap()
                .len(),
            1
        );
        assert_eq!(repo.get_all_user_facts().unwrap()[0].value, "罗贝塔");
        assert_eq!(
            repo.get_cached_embedding("lore", "hash").unwrap(),
            Some(vec![0.25, 0.5])
        );
        let snapshot = repo.get_memory_snapshot(8).unwrap();
        assert_eq!(snapshot["counts"]["dialogue_history"], 1);
        assert_eq!(snapshot["dialogue_history"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn room_exchange_is_atomic_and_never_enqueues_daily_derivation() {
        let repo = PostgresMemoryRepository::new_for_tests().unwrap();
        let session = "stardust.room.atomic";
        repo.record_room_exchange(session, "alice", "Room context", "Private reply")
            .unwrap();
        assert_eq!(repo.get_recent_room_turns(8, session).unwrap().len(), 2);
        assert!(repo
            .get_recent_dialogue_turns(8, session)
            .unwrap()
            .is_empty());
        assert!(repo.claim_memory_consolidation().unwrap().is_none());
        let mut connection = repo.database.connection().unwrap();
        connection.execute("ALTER TABLE dialogue_history ADD CONSTRAINT reject_fixture_participant CHECK (sender <> 'blocked')", &[]).unwrap();
        drop(connection);
        assert!(repo
            .record_room_exchange(session, "blocked", "Must roll back", "Rejected reply")
            .is_err());
        let turns = repo.get_recent_room_turns(8, session).unwrap();
        assert_eq!(turns.len(), 2);
        assert!(turns.iter().all(|turn| turn.zh_text != "Must roll back"));
    }

    #[test]
    fn daily_and_room_recall_isolate_reused_session_ids_and_adjacent_exchanges() {
        let repo = PostgresMemoryRepository::new_for_tests().unwrap();
        let session = "shared-session";
        repo.add_dialogue_turn("user", "Recall daily tea", "", "Normal", session)
            .unwrap();
        repo.add_dialogue_turn("room", "Recall room coffee", "", "stardust_room", session)
            .unwrap();
        repo.add_dialogue_turn("elaina", "Daily tea reply", "", "Normal", session)
            .unwrap();
        repo.add_dialogue_turn("alice", "Room coffee reply", "", "stardust_room", session)
            .unwrap();
        let daily = repo.get_recent_dialogue_turns(8, session).unwrap();
        let room = repo.get_recent_room_turns(8, session).unwrap();
        assert_eq!(daily.len(), 2);
        assert_eq!(room.len(), 2);
        assert!(daily.iter().all(|turn| turn.mood_state != "stardust_room"));
        assert!(room.iter().all(|turn| turn.mood_state == "stardust_room"));
        let daily_recall = repo
            .search_dialogue_history("daily tea", 8, session)
            .unwrap();
        let room_recall = repo.search_room_history("room coffee", 8, session).unwrap();
        assert_eq!(daily_recall.len(), 2);
        assert_eq!(room_recall.len(), 2);
        assert!(daily_recall
            .iter()
            .all(|turn| turn.mood_state != "stardust_room"));
        assert!(room_recall
            .iter()
            .all(|turn| turn.mood_state == "stardust_room"));
    }

    #[test]
    fn daily_snapshots_and_cleanup_preserve_all_stardust_room_participants() {
        let repo = PostgresMemoryRepository::new_for_tests().unwrap();
        let room_a = "stardust.room.participant_a";
        let room_b = "stardust.room.participant_b";
        repo.add_dialogue_turn(
            "room",
            "shared-match room context",
            "",
            "stardust_room",
            room_a,
        )
        .unwrap();
        repo.add_dialogue_turn(
            "alice",
            "shared-match private reply",
            "",
            "stardust_room",
            room_a,
        )
        .unwrap();
        repo.add_dialogue_turn(
            "room",
            "shared-match different context",
            "",
            "stardust_room",
            room_b,
        )
        .unwrap();
        repo.add_dialogue_turn(
            "bob",
            "shared-match different reply",
            "",
            "stardust_room",
            room_b,
        )
        .unwrap();
        let expected_a = repo.get_recent_room_turns(8, room_a).unwrap();
        let expected_b = repo.get_recent_room_turns(8, room_b).unwrap();
        let assert_rooms = || {
            assert_eq!(
                serde_json::to_value(repo.get_recent_room_turns(8, room_a).unwrap()).unwrap(),
                serde_json::to_value(&expected_a).unwrap()
            );
            assert_eq!(
                serde_json::to_value(repo.get_recent_room_turns(8, room_b).unwrap()).unwrap(),
                serde_json::to_value(&expected_b).unwrap()
            );
        };
        repo.add_dialogue_turn("user", "shared-match daily", "", "Normal", "default")
            .unwrap();
        let snapshot = repo.get_memory_snapshot(100).unwrap();
        assert_eq!(snapshot["counts"]["dialogue_history"], 1);
        assert_eq!(snapshot["dialogue_history"].as_array().unwrap().len(), 1);
        assert_eq!(snapshot["dialogue_history"][0]["mood_state"], "Normal");
        let deleted = repo
            .clear_memory_by_keyword("shared-match", true, false, false, false)
            .unwrap();
        assert_eq!(deleted["dialogue_history"], 1);
        assert_rooms();
        repo.add_dialogue_turn("user", "daily by time", "", "Normal", "default")
            .unwrap();
        let deleted = repo
            .clear_memory_by_time_range("0000", "9999", true, false, false, false)
            .unwrap();
        assert_eq!(deleted["dialogue_history"], 1);
        assert_rooms();
        repo.record_memory_exchange("daily job", "", "daily reply", "default", true)
            .unwrap();
        let deleted = repo.clear_memory(true, false, false, false, false).unwrap();
        assert_eq!(deleted["dialogue_history"], 2);
        assert_rooms();
        assert_eq!(
            repo.get_memory_snapshot(100).unwrap()["dialogue_history"]
                .as_array()
                .unwrap()
                .len(),
            0
        );
        assert_eq!(repo.get_memory_counts().unwrap()["dialogue_history"], 0);
        assert!(repo.claim_memory_consolidation().unwrap().is_none());
    }

    #[test]
    fn memory_milestones_exclude_the_audit_trail() {
        let repo = PostgresMemoryRepository::new_for_tests().unwrap();
        repo.add_episodic_milestone("memory_maintenance", "一起在雨里等过车")
            .unwrap();
        for kind in crate::domain::memory::rules::AUDIT_MILESTONE_EVENT_TYPES {
            repo.add_episodic_milestone(kind, "Scheduler queued startup self-check")
                .unwrap();
        }
        let memories = repo.get_recent_memory_milestones(10).unwrap();
        assert_eq!(memories.len(), 1);
        assert_eq!(memories[0]["event_description"], "一起在雨里等过车");
        // The audit trail itself is preserved.
        assert_eq!(repo.get_recent_milestones(10).unwrap().len(), 5);
    }
}
