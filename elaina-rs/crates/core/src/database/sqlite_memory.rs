use rusqlite::params;
use std::collections::HashMap;
use std::sync::Mutex;

use super::migrations::apply_migrations;
use super::models::*;
use super::MemoryRepo;
use crate::interface::command::CommandKind;
use crate::interface::{AppObject, ObjectMetadata, ObjectType};
use crate::service::task::{ActionPlan, TaskRecord};
use crate::Result;

pub struct SQLiteMemoryRepository {
    pub(crate) metadata: ObjectMetadata,
    pub(crate) conn: Mutex<rusqlite::Connection>,
}

impl SQLiteMemoryRepository {
    pub fn new(db_path: &str) -> Result<Self> {
        if let Some(parent) = std::path::Path::new(db_path).parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = rusqlite::Connection::open(db_path)?;
        conn.execute_batch("PRAGMA journal_mode=WAL")?;
        conn.execute_batch("PRAGMA busy_timeout=5000")?;
        apply_migrations(&conn)?;
        Ok(Self {
            metadata: ObjectMetadata::new(
                "database.memory",
                ObjectType::Repository,
                "SQLite Memory Repository",
            ),
            conn: Mutex::new(conn),
        })
    }

    pub fn new_in_memory() -> Result<Self> {
        let conn = rusqlite::Connection::open_in_memory()?;
        apply_migrations(&conn)?;
        Ok(Self {
            metadata: ObjectMetadata::new(
                "database.memory",
                ObjectType::Repository,
                "SQLite Memory Repository",
            ),
            conn: Mutex::new(conn),
        })
    }

    /// Lock the connection mutex, recovering from a poisoned state if
    /// another thread panicked while holding the lock. SQLite WAL mode
    /// ensures the connection remains usable after recovery.
    fn lock_conn(&self) -> std::sync::MutexGuard<'_, rusqlite::Connection> {
        match self.conn.lock() {
            Ok(guard) => guard,
            Err(poisoned) => {
                tracing::error!(
                    "SQLite connection Mutex was poisoned (a DB operation panicked). \
                     Recovering the connection — data integrity should be intact."
                );
                poisoned.into_inner()
            }
        }
    }
}

impl MemoryRepo for SQLiteMemoryRepository {
    // ── Dialogue turns ──────────────────────────────────────────
    fn add_dialogue_turn(
        &self,
        sender: &str,
        zh_text: &str,
        ja_text: &str,
        mood_state: &str,
        session_id: &str,
    ) -> Result<()> {
        self.impl_add_dialogue_turn(sender, zh_text, ja_text, mood_state, session_id)
    }

    fn get_recent_dialogue_turns(
        &self,
        limit: usize,
        session_id: &str,
    ) -> Result<Vec<DialogueTurn>> {
        self.impl_get_recent_dialogue_turns(limit, session_id)
    }

    fn search_dialogue_history(
        &self,
        query: &str,
        limit: usize,
        session_id: &str,
    ) -> Result<Vec<DialogueTurn>> {
        self.impl_search_dialogue_history(query, limit, session_id)
    }

    // ── User facts (EAV) ────────────────────────────────────────
    fn upsert_user_fact(&self, key: &str, value: &str, confidence: f64) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "INSERT OR REPLACE INTO user_facts (fact_key, fact_value, confidence, updated_at)
             VALUES (?1, ?2, ?3, datetime('now'))",
            params![key, value, confidence],
        )?;
        Ok(())
    }

    fn get_all_user_facts(&self) -> Result<Vec<UserFact>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT fact_key, fact_value, confidence, updated_at
             FROM user_facts ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let updated_at_str: String = row.get(3)?;
            Ok(UserFact {
                key: row.get(0)?,
                value: row.get(1)?,
                confidence: time_decay(row.get::<_, f64>(2)?, &updated_at_str),
                updated_at: parse_dt(&updated_at_str),
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    // ── Character state (EAV) ────────────────────────────────────
    fn set_character_state(&self, key: &str, val_text: &str, val_num: f64) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "INSERT OR REPLACE INTO character_state (key, val_text, val_num, updated_at)
             VALUES (?1, ?2, ?3, datetime('now'))",
            params![key, val_text, val_num],
        )?;
        Ok(())
    }

    fn get_character_state(&self, key: &str) -> Result<Option<CharacterState>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT key, val_text, val_num, updated_at FROM character_state WHERE key = ?1",
        )?;
        let mut rows = stmt.query_map(params![key], |row| {
            let updated_at_str: String = row.get(3)?;
            Ok(CharacterState {
                key: row.get(0)?,
                val_text: row.get(1)?,
                val_num: row.get(2)?,
                updated_at: parse_dt(&updated_at_str),
            })
        })?;
        Ok(rows.next().transpose()?)
    }

    fn get_all_character_states(&self) -> Result<HashMap<String, CharacterState>> {
        let conn = self.lock_conn();
        let mut stmt =
            conn.prepare("SELECT key, val_text, val_num, updated_at FROM character_state")?;
        let rows = stmt.query_map([], |row| {
            let updated_at_str: String = row.get(3)?;
            Ok((
                row.get::<_, String>(0)?,
                CharacterState {
                    key: row.get(0)?,
                    val_text: row.get(1)?,
                    val_num: row.get(2)?,
                    updated_at: parse_dt(&updated_at_str),
                },
            ))
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    // ── Episodic milestones ──────────────────────────────────────
    fn add_episodic_milestone(&self, event_type: &str, description: &str) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO episodic_milestones (event_type, event_description)
             VALUES (?1, ?2)",
            params![event_type, description],
        )?;
        Ok(())
    }

    fn get_recent_milestones(&self, limit: usize) -> Result<Vec<serde_json::Value>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT event_type, event_description, timestamp
             FROM episodic_milestones ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            let ts: String = row.get(2)?;
            Ok(serde_json::json!({
                "event_type": row.get::<_, String>(0)?,
                "event_description": row.get::<_, String>(1)?,
                "timestamp": ts,
            }))
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    // ── World Book lore ──────────────────────────────────────────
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
        self.impl_add_lore_entry(
            key,
            value,
            is_active,
            source,
            secondary_keys,
            priority,
            insertion_position,
            scan_depth,
            scope,
            match_mode,
            case_sensitive,
        )
    }

    fn delete_lore_entry(&self, key: &str) -> Result<()> {
        self.impl_delete_lore_entry(key)
    }

    fn get_all_lore_entries(&self) -> Result<Vec<LoreEntry>> {
        self.impl_get_all_lore_entries()
    }

    fn query_lore_entries(&self, text: &str) -> Result<Vec<LoreEntry>> {
        self.impl_query_lore_entries(text)
    }

    // ── Maintenance ──────────────────────────────────────────────
    fn get_memory_counts(&self) -> Result<HashMap<String, i64>> {
        let conn = self.lock_conn();
        Ok(HashMap::from([
            ("dialogue_history".into(), count(&conn, "dialogue_history")?),
            ("user_facts".into(), count(&conn, "user_facts")?),
            (
                "episodic_milestones".into(),
                count(&conn, "episodic_milestones")?,
            ),
            ("world_book_total".into(), count(&conn, "world_book")?),
            (
                "security_audit_log".into(),
                count(&conn, "security_audit_log")?,
            ),
            ("security_grants".into(), count(&conn, "security_grants")?),
            (
                "world_book_custom".into(),
                conn.query_row(
                    "SELECT COUNT(*) FROM world_book WHERE COALESCE(source,'manual') != 'manual'",
                    [],
                    |r| r.get(0),
                )?,
            ),
        ]))
    }

    fn get_memory_snapshot(&self, limit: usize) -> Result<serde_json::Value> {
        let conn = self.lock_conn();
        let dialogue = query_as_json(
            &conn,
            "SELECT id, timestamp, sender, zh_text, ja_text, mood_state
             FROM dialogue_history ORDER BY id DESC LIMIT ?1",
            params![limit as i64],
        )?;
        let facts = query_as_json(
            &conn,
            "SELECT fact_key, fact_value, confidence, updated_at
             FROM user_facts ORDER BY updated_at DESC",
            params![],
        )?;
        let milestones = query_as_json(
            &conn,
            "SELECT id, event_type, event_description, timestamp
             FROM episodic_milestones ORDER BY id DESC LIMIT ?1",
            params![limit as i64],
        )?;
        let lore = query_as_json(
            &conn,
            "SELECT key, value, is_active, source, created_at
             FROM world_book ORDER BY created_at DESC, key ASC LIMIT ?1",
            params![limit as i64],
        )?;
        let security_audit = query_as_json(
            &conn,
            "SELECT id, timestamp, command_id, correlation_id, causation_id,
                    source, target, kind, protected, allowed, reason, allowed_sources
             FROM security_audit_log ORDER BY id DESC LIMIT ?1",
            params![limit as i64],
        )?;
        let security_grants = query_as_json(
            &conn,
            "SELECT id, source, target, kind, allowed, reason, scope_json, expires_at,
                    granted_by, created_at, updated_at
             FROM security_grants ORDER BY updated_at DESC, id DESC",
            params![],
        )?;

        let counts = self.get_memory_counts()?;

        Ok(serde_json::json!({
            "counts": counts,
            "dialogue_history": dialogue,
            "user_facts": facts,
            "episodic_milestones": milestones,
            "world_book": lore,
            "security_audit_log": security_audit,
            "security_grants": security_grants,
        }))
    }

    fn append_security_audit(
        &self,
        decision: &crate::interface::security::SecurityDecision,
        correlation_id: Option<&str>,
        causation_id: Option<&str>,
    ) -> Result<()> {
        let conn = self.lock_conn();
        let kind = serde_json::to_string(&decision.kind)?;
        let allowed_sources = serde_json::to_string(&decision.allowed_sources)?;
        conn.execute(
            "INSERT INTO security_audit_log (
                command_id, correlation_id, causation_id, source, target, kind,
                protected, allowed, reason, allowed_sources
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                &decision.command_id,
                correlation_id.unwrap_or(""),
                causation_id.unwrap_or(""),
                &decision.source,
                &decision.target,
                kind,
                if decision.protected { 1 } else { 0 },
                if decision.allowed { 1 } else { 0 },
                &decision.reason,
                allowed_sources,
            ],
        )?;
        Ok(())
    }

    fn get_security_audit_log(&self, limit: usize) -> Result<Vec<serde_json::Value>> {
        let conn = self.lock_conn();
        Ok(query_as_json(
            &conn,
            "SELECT id, timestamp, command_id, correlation_id, causation_id,
                    source, target, kind, protected, allowed, reason, allowed_sources
             FROM security_audit_log ORDER BY id DESC LIMIT ?1",
            params![limit as i64],
        )?)
    }

    fn get_security_grants(&self) -> Result<Vec<SecurityGrant>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, source, target, kind, allowed, reason, scope_json, expires_at,
                    granted_by, created_at, updated_at
             FROM security_grants ORDER BY updated_at DESC, id DESC",
        )?;
        let rows = stmt.query_map([], row_to_security_grant)?;
        Ok(rows.filter_map(|row| row.ok()).collect())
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
        let conn = self.lock_conn();
        let kind_json = command_kind_key(kind)?;
        let mut stmt = conn.prepare(
            "SELECT id, source, target, kind, allowed, reason, scope_json, expires_at,
                    granted_by, created_at, updated_at
             FROM security_grants
             WHERE source = ?1
               AND target = ?2
               AND allowed = 1
               AND (kind = '' OR kind = ?3)
               AND (expires_at IS NULL OR expires_at = '' OR datetime(expires_at) > datetime('now'))
             ORDER BY CASE WHEN kind = ?3 THEN 0 ELSE 1 END, updated_at DESC
             LIMIT 8",
        )?;
        let rows = stmt.query_map(params![source, target, kind_json], row_to_security_grant)?;
        Ok(rows.filter_map(|row| row.ok()).collect())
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
        let conn = self.lock_conn();
        let kind_key = match kind {
            Some(kind) => command_kind_key(kind)?,
            None => String::new(),
        };
        let scope_json = serde_json::to_string(scope_json)?;
        let expires_at = expires_at.unwrap_or("");
        conn.execute(
            "INSERT INTO security_grants
             (source, target, kind, allowed, reason, scope_json, expires_at, granted_by, created_at, updated_at)
             VALUES (?1, ?2, ?3, 1, ?4, ?5, ?6, ?7, datetime('now'), datetime('now'))
             ON CONFLICT(source, target, kind) DO UPDATE SET
                allowed = 1,
                reason = excluded.reason,
                scope_json = excluded.scope_json,
                expires_at = excluded.expires_at,
                granted_by = excluded.granted_by,
                updated_at = datetime('now')",
            params![
                source, target, kind_key, reason, scope_json, expires_at, granted_by
            ],
        )?;
        get_security_grant_exact(&conn, source, target, &kind_key)
    }

    fn revoke_security_grant(
        &self,
        source: &str,
        target: &str,
        kind: Option<&CommandKind>,
    ) -> Result<()> {
        let conn = self.lock_conn();
        let kind_key = match kind {
            Some(kind) => command_kind_key(kind)?,
            None => String::new(),
        };
        conn.execute(
            "UPDATE security_grants
             SET allowed = 0, updated_at = datetime('now')
             WHERE source = ?1 AND target = ?2 AND kind = ?3",
            params![source, target, kind_key],
        )?;
        Ok(())
    }

    fn upsert_task_record(&self, task: &TaskRecord) -> Result<()> {
        let conn = self.lock_conn();
        let payload = serde_json::to_string(task)?;
        let status = serde_json::to_value(&task.status)?
            .as_str()
            .unwrap_or("pending")
            .to_string();
        conn.execute(
            "INSERT INTO task_records (id, status, priority, payload_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                status = excluded.status,
                priority = excluded.priority,
                payload_json = excluded.payload_json,
                updated_at = excluded.updated_at",
            params![
                task.id,
                status,
                task.priority,
                payload,
                task.created_at.to_rfc3339(),
                task.updated_at.to_rfc3339()
            ],
        )?;
        Ok(())
    }

    fn list_task_records(&self) -> Result<Vec<TaskRecord>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT payload_json FROM task_records ORDER BY priority DESC, created_at ASC",
        )?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        Ok(rows
            .filter_map(|row| row.ok())
            .filter_map(|payload| serde_json::from_str::<TaskRecord>(&payload).ok())
            .collect())
    }

    fn get_task_record(&self, id: &str) -> Result<Option<TaskRecord>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare("SELECT payload_json FROM task_records WHERE id = ?1")?;
        let res = stmt.query_row(params![id], |row| row.get::<_, String>(0));
        match res {
            Ok(payload) => Ok(serde_json::from_str::<TaskRecord>(&payload).ok()),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn upsert_action_plan(&self, plan: &ActionPlan) -> Result<()> {
        let conn = self.lock_conn();
        let payload = serde_json::to_string(plan)?;
        let status = serde_json::to_value(&plan.status)?
            .as_str()
            .unwrap_or("planned")
            .to_string();
        conn.execute(
            "INSERT INTO action_plans (id, task_id, status, payload_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                task_id = excluded.task_id,
                status = excluded.status,
                payload_json = excluded.payload_json,
                updated_at = excluded.updated_at",
            params![
                plan.id,
                plan.task_id,
                status,
                payload,
                plan.created_at.to_rfc3339(),
                plan.updated_at.to_rfc3339()
            ],
        )?;
        Ok(())
    }

    fn list_action_plans(&self) -> Result<Vec<ActionPlan>> {
        let conn = self.lock_conn();
        let mut stmt =
            conn.prepare("SELECT payload_json FROM action_plans ORDER BY created_at ASC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        Ok(rows
            .filter_map(|row| row.ok())
            .filter_map(|payload| serde_json::from_str::<ActionPlan>(&payload).ok())
            .collect())
    }

    fn get_action_plan(&self, id: &str) -> Result<Option<ActionPlan>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare("SELECT payload_json FROM action_plans WHERE id = ?1")?;
        let res = stmt.query_row(params![id], |row| row.get::<_, String>(0));
        match res {
            Ok(payload) => Ok(serde_json::from_str::<ActionPlan>(&payload).ok()),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn clear_memory(
        &self,
        dialogue_history: bool,
        user_facts: bool,
        milestones: bool,
        reset_character: bool,
        custom_lore: bool,
    ) -> Result<HashMap<String, i64>> {
        let conn = self.lock_conn();
        let mut affected = HashMap::new();

        if dialogue_history {
            let n = conn.execute("DELETE FROM dialogue_history", [])?;
            affected.insert("dialogue_history".into(), n as i64);
            let _ = conn.execute(
                "INSERT INTO dialogue_history_fts(dialogue_history_fts) VALUES('rebuild')",
                [],
            );
        }
        if user_facts {
            let n = conn.execute("DELETE FROM user_facts", [])?;
            affected.insert("user_facts".into(), n as i64);
        }
        if milestones {
            let n = conn.execute("DELETE FROM episodic_milestones", [])?;
            affected.insert("episodic_milestones".into(), n as i64);
        }
        if reset_character {
            let n = conn.execute("DELETE FROM character_state", [])?;
            affected.insert("character_state".into(), n as i64);
            conn.execute(
                "INSERT OR REPLACE INTO character_state (key, val_text, val_num)
                 VALUES ('intimacy', 'polite', 20.0)",
                [],
            )?;
            conn.execute(
                "INSERT OR REPLACE INTO character_state (key, val_text, val_num)
                 VALUES ('mood', 'Normal', 0.0)",
                [],
            )?;
        }
        if custom_lore {
            let n = conn.execute(
                "DELETE FROM world_book WHERE COALESCE(source,'manual') != 'manual'",
                [],
            )?;
            affected.insert("world_book_custom".into(), n as i64);
        }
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
        let conn = self.lock_conn();
        let mut affected = HashMap::new();

        if dialogue_history {
            let n = conn.execute(
                "DELETE FROM dialogue_history WHERE timestamp BETWEEN ?1 AND ?2",
                params![start, end],
            )?;
            affected.insert("dialogue_history".into(), n as i64);
            let _ = conn.execute(
                "INSERT INTO dialogue_history_fts(dialogue_history_fts) VALUES('rebuild')",
                [],
            );
        }
        if user_facts {
            let n = conn.execute(
                "DELETE FROM user_facts WHERE updated_at BETWEEN ?1 AND ?2",
                params![start, end],
            )?;
            affected.insert("user_facts".into(), n as i64);
        }
        if milestones {
            let n = conn.execute(
                "DELETE FROM episodic_milestones WHERE timestamp BETWEEN ?1 AND ?2",
                params![start, end],
            )?;
            affected.insert("episodic_milestones".into(), n as i64);
        }
        if custom_lore {
            let n = conn.execute(
                "DELETE FROM world_book WHERE COALESCE(source,'manual') != 'manual'
                 AND created_at BETWEEN ?1 AND ?2",
                params![start, end],
            )?;
            affected.insert("world_book_custom".into(), n as i64);
        }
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
        let kw = keyword.trim();
        if kw.is_empty() {
            return Ok(HashMap::new());
        }
        let like = format!("%{}%", escape_like_pattern(kw));
        let conn = self.lock_conn();
        let mut affected = HashMap::new();

        if dialogue_history {
            let n = conn.execute(
                "DELETE FROM dialogue_history WHERE zh_text LIKE ?1 ESCAPE '\\' \
                 OR ja_text LIKE ?1 ESCAPE '\\' \
                 OR sender LIKE ?1 ESCAPE '\\'",
                params![like],
            )?;
            affected.insert("dialogue_history".into(), n as i64);
            let _ = conn.execute(
                "INSERT INTO dialogue_history_fts(dialogue_history_fts) VALUES('rebuild')",
                [],
            );
        }
        if user_facts {
            let n = conn.execute(
                "DELETE FROM user_facts WHERE fact_key LIKE ?1 ESCAPE '\\' \
                 OR fact_value LIKE ?1 ESCAPE '\\'",
                params![like],
            )?;
            affected.insert("user_facts".into(), n as i64);
        }
        if milestones {
            let n = conn.execute(
                "DELETE FROM episodic_milestones
                 WHERE event_type LIKE ?1 ESCAPE '\\' \
                 OR event_description LIKE ?1 ESCAPE '\\'",
                params![like],
            )?;
            affected.insert("episodic_milestones".into(), n as i64);
        }
        if custom_lore {
            let n = conn.execute(
                "DELETE FROM world_book WHERE COALESCE(source,'manual') != 'manual'
                 AND (key LIKE ?1 ESCAPE '\\' OR value LIKE ?1 ESCAPE '\\')",
                params![like],
            )?;
            affected.insert("world_book_custom".into(), n as i64);
        }
        Ok(affected)
    }

    fn get_cached_embedding(&self, namespace: &str, text_hash: &str) -> Result<Option<Vec<f32>>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT embedding FROM embedding_cache WHERE namespace = ?1 AND text_hash = ?2",
        )?;
        let res = stmt.query_row(params![namespace, text_hash], |row| {
            let bytes: Vec<u8> = row.get(0)?;
            let vec = bytes
                .chunks_exact(4)
                .map(|chunk| f32::from_le_bytes(chunk.try_into().unwrap()))
                .collect::<Vec<f32>>();
            Ok(vec)
        });
        match res {
            Ok(vec) => Ok(Some(vec)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn insert_cached_embedding(
        &self,
        namespace: &str,
        text_hash: &str,
        text: &str,
        embedding: &[f32],
    ) -> Result<()> {
        let conn = self.lock_conn();
        let bytes: Vec<u8> = embedding.iter().flat_map(|x| x.to_le_bytes()).collect();
        conn.execute(
            "INSERT OR REPLACE INTO embedding_cache
             (namespace, text_hash, text, embedding, dim, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, datetime('now'))",
            params![namespace, text_hash, text, bytes, embedding.len() as i64],
        )?;
        Ok(())
    }
}

// ── Helpers ─────────────────────────────────────────────────────

pub(crate) fn parse_dt(s: &str) -> chrono::NaiveDateTime {
    let s = s.replace('T', " ");
    chrono::NaiveDateTime::parse_from_str(&s, "%Y-%m-%d %H:%M:%S")
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(&s, "%Y-%m-%d %H:%M"))
        .unwrap_or_else(|_| chrono::Utc::now().naive_utc())
}

/// Escape SQLite LIKE pattern metacharacters (`%`, `_`) and the escape
/// character itself (`\`) so the keyword is matched literally.
fn escape_like_pattern(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn time_decay(confidence: f64, updated_at: &str) -> f64 {
    let ts = parse_dt(updated_at);
    let now = chrono::Utc::now().naive_utc();
    let days = (now - ts).num_hours() as f64 / 24.0;
    (confidence - 0.05 * days).max(0.1)
}

fn count(conn: &rusqlite::Connection, table: &str) -> rusqlite::Result<i64> {
    conn.query_row(&format!("SELECT COUNT(*) FROM {}", table), [], |r| r.get(0))
}

fn command_kind_key(kind: &CommandKind) -> Result<String> {
    serde_json::to_string(kind).map_err(Into::into)
}

fn row_to_security_grant(row: &rusqlite::Row<'_>) -> rusqlite::Result<SecurityGrant> {
    let scope_text: String = row.get(6)?;
    let scope_json = serde_json::from_str(&scope_text).unwrap_or_else(|_| serde_json::json!({}));
    let expires_at: String = row.get(7)?;
    Ok(SecurityGrant {
        id: row.get(0)?,
        source: row.get(1)?,
        target: row.get(2)?,
        kind: row.get(3)?,
        allowed: row.get::<_, i64>(4)? != 0,
        reason: row.get(5)?,
        scope_json,
        expires_at: if expires_at.is_empty() {
            None
        } else {
            Some(expires_at)
        },
        granted_by: row.get(8)?,
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
    })
}

fn get_security_grant_exact(
    conn: &rusqlite::Connection,
    source: &str,
    target: &str,
    kind: &str,
) -> Result<SecurityGrant> {
    let mut stmt = conn.prepare(
        "SELECT id, source, target, kind, allowed, reason, scope_json, expires_at,
                granted_by, created_at, updated_at
         FROM security_grants
         WHERE source = ?1 AND target = ?2 AND kind = ?3
         LIMIT 1",
    )?;
    let grant = stmt.query_row(params![source, target, kind], row_to_security_grant)?;
    Ok(grant)
}

fn query_as_json(
    conn: &rusqlite::Connection,
    sql: &str,
    params: &[&dyn rusqlite::types::ToSql],
) -> rusqlite::Result<Vec<serde_json::Value>> {
    let mut stmt = conn.prepare(sql)?;
    let column_names: Vec<String> = stmt.column_names().iter().map(|c| c.to_string()).collect();
    let count = column_names.len();
    let rows = stmt.query_map(params, move |row| {
        let mut map = serde_json::Map::new();
        for i in 0..count {
            let val: serde_json::Value = match row.get_ref(i) {
                Ok(rusqlite::types::ValueRef::Null) => serde_json::Value::Null,
                Ok(rusqlite::types::ValueRef::Integer(v)) => serde_json::json!(v),
                Ok(rusqlite::types::ValueRef::Real(v)) => serde_json::json!(v),
                Ok(rusqlite::types::ValueRef::Text(v)) => {
                    serde_json::Value::String(String::from_utf8_lossy(v).to_string())
                }
                _ => serde_json::Value::Null,
            };
            map.insert(column_names[i].clone(), val);
        }
        Ok(serde_json::Value::Object(map))
    })?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

impl AppObject for SQLiteMemoryRepository {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_conn_recovers_from_poisoned_mutex() {
        let repo = SQLiteMemoryRepository::new_in_memory().unwrap();
        // Poison the mutex by panicking while holding the lock
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = repo.conn.lock().unwrap();
            panic!("simulated panic inside DB operation");
        }));
        assert!(result.is_err());
        // After poisoning, lock_conn should recover and return a usable guard
        let guard = repo.lock_conn();
        // Verify the connection is still usable
        guard
            .execute_batch("CREATE TABLE IF NOT EXISTS test_recovery (id INTEGER);")
            .unwrap();
    }

    #[test]
    fn escape_like_pattern_escapes_special_chars() {
        assert_eq!(escape_like_pattern("hello"), "hello");
        assert_eq!(escape_like_pattern("100%"), "100\\%");
        assert_eq!(escape_like_pattern("a_b"), "a\\_b");
        assert_eq!(escape_like_pattern(r"path\to"), "path\\\\to");
        assert_eq!(escape_like_pattern("%wild_card%"), "\\%wild\\_card\\%");
    }

    #[test]
    fn escape_like_pattern_noop_on_safe_input() {
        assert_eq!(escape_like_pattern("hello world"), "hello world");
        assert_eq!(escape_like_pattern("abc123"), "abc123");
        assert_eq!(escape_like_pattern(""), "");
    }
}
