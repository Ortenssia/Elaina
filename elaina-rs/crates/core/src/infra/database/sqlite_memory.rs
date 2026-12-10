//! Zero-config embedded SQLite implementation of `MemoryRepo`.
//!
//! Activated automatically when `ELAINA_DATABASE_URL` is absent, empty, or uses
//! a `sqlite://` URI. Provides full behavioral parity with `PostgresMemoryRepository`
//! (WAL mode, ordered consolidation queue with lease/backoff/skip/retry, Stardust room
//! isolation, adjacent-turn dialogue recall, EAV facts with time decay, managed canonical
//! lore sync, maintenance clears, and compact little-endian f32 BLOB embedding cache)
//! with zero external database services required.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};

use crate::domain::memory::rules::{clamp_intimacy, classify_intimacy_level};
use crate::infra::database::models::*;
use crate::infra::database::postgres_memory::{
    clean_dialogue_query, escape_like_pattern, is_lore_triggered, parse_dt, query_patterns,
    rank_dialogue_turn_ids, time_decay,
};
use crate::infra::database::{ManagedLoreSyncReport, MemoryRepo};
use crate::interface::memory_types::{
    MemoryConsolidationJob, MemoryConsolidationResult, MemoryDelta,
};
use crate::interface::{AppObject, ObjectMetadata, ObjectType};
use crate::{AppError, Result};

const MIGRATION_0001_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS dialogue_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp TEXT NOT NULL,
    sender TEXT NOT NULL,
    zh_text TEXT NOT NULL,
    ja_text TEXT NOT NULL DEFAULT '',
    mood_state TEXT NOT NULL DEFAULT 'Normal',
    session_id TEXT NOT NULL DEFAULT 'default'
);
CREATE INDEX IF NOT EXISTS idx_dialogue_history_session_id
    ON dialogue_history(session_id, id DESC);
CREATE INDEX IF NOT EXISTS idx_dialogue_history_timestamp
    ON dialogue_history(timestamp);

CREATE TABLE IF NOT EXISTS user_facts (
    fact_key TEXT PRIMARY KEY,
    fact_value TEXT NOT NULL,
    confidence REAL NOT NULL DEFAULT 1.0,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS character_state (
    key TEXT PRIMARY KEY,
    val_text TEXT NOT NULL DEFAULT '',
    val_num REAL NOT NULL DEFAULT 0.0,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS episodic_milestones (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp TEXT NOT NULL,
    event_type TEXT NOT NULL,
    event_description TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_episodic_milestones_timestamp
    ON episodic_milestones(timestamp);

CREATE TABLE IF NOT EXISTS world_book (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 1,
    source TEXT NOT NULL DEFAULT 'custom',
    secondary_keys TEXT NOT NULL DEFAULT '',
    priority INTEGER NOT NULL DEFAULT 10,
    insertion_position TEXT NOT NULL DEFAULT 'before_char',
    scan_depth INTEGER NOT NULL DEFAULT 10,
    scope TEXT NOT NULL DEFAULT 'global',
    match_mode TEXT NOT NULL DEFAULT 'substring',
    case_sensitive INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS embedding_cache (
    namespace TEXT NOT NULL,
    text_hash TEXT NOT NULL,
    text TEXT NOT NULL,
    embedding BLOB NOT NULL,
    dim INTEGER NOT NULL,
    created_at TEXT NOT NULL,
    PRIMARY KEY (namespace, text_hash)
);
"#;

const MIGRATION_0002_CONSOLIDATION: &str = r#"
CREATE TABLE IF NOT EXISTS memory_consolidation_jobs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_turn_id INTEGER NOT NULL REFERENCES dialogue_history(id) ON DELETE CASCADE,
    assistant_turn_id INTEGER NOT NULL REFERENCES dialogue_history(id) ON DELETE CASCADE,
    attempts INTEGER NOT NULL DEFAULT 0,
    failed INTEGER NOT NULL DEFAULT 0,
    disposition TEXT NOT NULL DEFAULT '',
    lease_token TEXT NOT NULL DEFAULT '',
    last_error TEXT NOT NULL DEFAULT '',
    available_at TEXT NOT NULL,
    resolution_reason TEXT NOT NULL DEFAULT '',
    resolved_by TEXT NOT NULL DEFAULT '',
    resolved_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_memory_consolidation_jobs_active
    ON memory_consolidation_jobs(disposition, failed, id);
"#;

const MIGRATION_0003_DISPOSITION_INDEX: &str = r#"
CREATE INDEX IF NOT EXISTS idx_memory_consolidation_jobs_turns
    ON memory_consolidation_jobs(user_turn_id, assistant_turn_id);
"#;

fn utc_now_str() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn utc_after_secs_str(secs: i64) -> String {
    (chrono::Utc::now() + chrono::Duration::seconds(secs))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn sql_err(err: rusqlite::Error) -> AppError {
    AppError::Database(format!("SQLite error: {err}"))
}

fn encode_embedding(values: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(values.len() * 4);
    for &v in values {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    bytes
}

fn decode_embedding(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

pub struct SqliteMemoryRepository {
    metadata: ObjectMetadata,
    db_path: PathBuf,
    conn: Mutex<Connection>,
}

impl SqliteMemoryRepository {
    /// Open or create a persistent SQLite database at `path` (creating parent dirs).
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path).map_err(sql_err)?;
        Self::init_connection(conn, path.to_path_buf())
    }

    /// Open an isolated in-memory SQLite database (ideal for unit tests).
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().map_err(sql_err)?;
        Self::init_connection(conn, PathBuf::from(":memory:"))
    }

    fn init_connection(conn: Connection, db_path: PathBuf) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;
             PRAGMA temp_store = MEMORY;
             PRAGMA cache_size = -4000;",
        )
        .map_err(sql_err)?;

        let repo = Self {
            metadata: ObjectMetadata::new(
                "database.memory",
                ObjectType::Repository,
                "SQLite Memory Repository",
            ),
            db_path,
            conn: Mutex::new(conn),
        };
        repo.migrate()?;
        Ok(repo)
    }

    fn lock_conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| AppError::Database("SQLite connection mutex poisoned".into()))
    }

    fn migrate(&self) -> Result<()> {
        let mut conn = self.lock_conn()?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                id TEXT PRIMARY KEY,
                applied_at TEXT NOT NULL
            );",
        )
        .map_err(sql_err)?;

        let migrations = [
            ("0001_sqlite_authority", MIGRATION_0001_SCHEMA),
            ("0002_memory_consolidation", MIGRATION_0002_CONSOLIDATION),
            ("0003_memory_job_disposition", MIGRATION_0003_DISPOSITION_INDEX),
        ];

        let tx = conn.transaction().map_err(sql_err)?;
        let now = utc_now_str();
        for (id, sql) in migrations {
            let exists: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM schema_migrations WHERE id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(sql_err)?;
            if exists.is_none() {
                tx.execute_batch(sql).map_err(sql_err)?;
                tx.execute(
                    "INSERT INTO schema_migrations (id, applied_at) VALUES (?1, ?2)",
                    params![id, &now],
                )
                .map_err(sql_err)?;
            }
        }
        tx.execute(
            "INSERT OR IGNORE INTO character_state(key, val_text, val_num, updated_at)
             VALUES ('intimacy', 'polite', 20.0, ?1), ('mood', 'Normal', 0.0, ?1)",
            params![&now],
        )
        .map_err(sql_err)?;
        tx.commit().map_err(sql_err)?;
        Ok(())
    }

    fn all_lore_conn(conn: &Connection) -> Result<Vec<LoreEntry>> {
        let mut stmt = conn
            .prepare_cached(
                "SELECT key, value, is_active, source, secondary_keys, priority,
                        insertion_position, scan_depth, scope, match_mode, case_sensitive
                 FROM world_book ORDER BY key",
            )
            .map_err(sql_err)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(LoreEntry {
                    key: row.get(0)?,
                    value: row.get(1)?,
                    is_active: row.get::<_, i64>(2)? != 0,
                    source: row.get(3)?,
                    secondary_keys: row.get(4)?,
                    priority: row.get(5)?,
                    insertion_position: row.get(6)?,
                    scan_depth: row.get(7)?,
                    scope: row.get(8)?,
                    match_mode: row.get(9)?,
                    case_sensitive: row.get::<_, i64>(10)? != 0,
                })
            })
            .map_err(sql_err)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(sql_err)?);
        }
        Ok(out)
    }

    fn memory_counts_conn(conn: &Connection) -> Result<HashMap<String, i64>> {
        let (dialogue, facts, milestones, wb_total, wb_custom): (i64, i64, i64, i64, i64) = conn
            .query_row(
                "SELECT
                    (SELECT count(*) FROM dialogue_history WHERE mood_state <> 'stardust_room'),
                    (SELECT count(*) FROM user_facts),
                    (SELECT count(*) FROM episodic_milestones),
                    (SELECT count(*) FROM world_book),
                    (SELECT count(*) FROM world_book WHERE source NOT LIKE 'canon.character.%')",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            )
            .map_err(sql_err)?;
        Ok(HashMap::from([
            ("dialogue_history".into(), dialogue),
            ("user_facts".into(), facts),
            ("episodic_milestones".into(), milestones),
            ("world_book_total".into(), wb_total),
            ("world_book_custom".into(), wb_custom),
        ]))
    }

    fn recent_owned_turns(
        &self,
        limit: usize,
        session_id: &str,
        room: bool,
    ) -> Result<Vec<DialogueTurn>> {
        let conn = self.lock_conn()?;
        let room_flag: i64 = if room { 1 } else { 0 };
        let mut stmt = conn
            .prepare_cached(
                "SELECT sender, zh_text, ja_text, timestamp, mood_state
                 FROM dialogue_history
                 WHERE session_id = ?1
                   AND (CASE WHEN mood_state = 'stardust_room' THEN 1 ELSE 0 END) = ?3
                 ORDER BY id DESC LIMIT ?2",
            )
            .map_err(sql_err)?;
        let rows = stmt
            .query_map(params![session_id, limit as i64, room_flag], |row| {
                let ts: String = row.get(3)?;
                Ok(DialogueTurn {
                    sender: row.get(0)?,
                    zh_text: row.get(1)?,
                    ja_text: row.get(2)?,
                    timestamp: parse_dt(&ts),
                    mood_state: row.get(4)?,
                })
            })
            .map_err(sql_err)?;
        let mut turns = Vec::new();
        for r in rows {
            turns.push(r.map_err(sql_err)?);
        }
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
        let patterns = query_patterns(&clean);
        let room_flag: i64 = if room { 1 } else { 0 };
        let conn = self.lock_conn()?;

        let mut stmt = conn
            .prepare(
                "SELECT id, sender, zh_text, ja_text, timestamp, mood_state
                 FROM dialogue_history
                 WHERE session_id = ?1
                   AND (CASE WHEN mood_state = 'stardust_room' THEN 1 ELSE 0 END) = ?3
                 ORDER BY id DESC LIMIT ?2",
            )
            .map_err(sql_err)?;
        let mut turns: Vec<(i64, DialogueTurn)> = stmt
            .query_map(params![session_id, candidate_limit, room_flag], |row| {
                let ts: String = row.get(4)?;
                Ok((
                    row.get(0)?,
                    DialogueTurn {
                        sender: row.get(1)?,
                        zh_text: row.get(2)?,
                        ja_text: row.get(3)?,
                        timestamp: parse_dt(&ts),
                        mood_state: row.get(5)?,
                    },
                ))
            })
            .map_err(sql_err)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(sql_err)?;

        let mut ids: HashSet<i64> = turns.iter().map(|t| t.0).collect();
        let mut keyword_ids: Vec<i64> = Vec::new();
        let kw_limit = limit.saturating_mul(4).clamp(4, 64) as i64;
        let mut kw_stmt = conn
            .prepare(
                "SELECT id, sender, zh_text, ja_text, timestamp, mood_state
                 FROM dialogue_history
                 WHERE session_id = ?1
                   AND (CASE WHEN mood_state = 'stardust_room' THEN 1 ELSE 0 END) = ?2
                   AND (lower(zh_text) LIKE lower(?3) ESCAPE '\\' OR lower(ja_text) LIKE lower(?3) ESCAPE '\\')
                 ORDER BY id DESC LIMIT ?4",
            )
            .map_err(sql_err)?;
        for pat in &patterns {
            let matched = kw_stmt
                .query_map(params![session_id, room_flag, pat, kw_limit], |row| {
                    let ts: String = row.get(4)?;
                    Ok((
                        row.get::<_, i64>(0)?,
                        DialogueTurn {
                            sender: row.get(1)?,
                            zh_text: row.get(2)?,
                            ja_text: row.get(3)?,
                            timestamp: parse_dt(&ts),
                            mood_state: row.get(5)?,
                        },
                    ))
                })
                .map_err(sql_err)?;
            for item in matched {
                let (id, turn) = item.map_err(sql_err)?;
                if !keyword_ids.contains(&id) {
                    keyword_ids.push(id);
                }
                if ids.insert(id) {
                    turns.push((id, turn));
                }
            }
        }

        let hit_ids = rank_dialogue_turn_ids(&clean, limit, &turns, keyword_ids);
        if hit_ids.is_empty() {
            return Ok(Vec::new());
        }

        // Preserve coherent prompt/reply exchanges identical to Postgres implementation.
        let mut selected: HashSet<i64> = HashSet::new();
        let mut sender_stmt = conn
            .prepare(
                "SELECT sender FROM dialogue_history
                 WHERE session_id = ?1 AND id = ?2
                   AND (CASE WHEN mood_state = 'stardust_room' THEN 1 ELSE 0 END) = ?3",
            )
            .map_err(sql_err)?;
        let mut next_stmt = conn
            .prepare(
                "SELECT id FROM dialogue_history
                 WHERE session_id = ?1 AND id > ?2
                   AND (CASE WHEN mood_state = 'stardust_room' THEN 1 ELSE 0 END) = ?3
                 ORDER BY id ASC LIMIT 1",
            )
            .map_err(sql_err)?;
        let mut prev_stmt = conn
            .prepare(
                "SELECT id FROM dialogue_history
                 WHERE session_id = ?1 AND id < ?2
                   AND (CASE WHEN mood_state = 'stardust_room' THEN 1 ELSE 0 END) = ?3
                 ORDER BY id DESC LIMIT 1",
            )
            .map_err(sql_err)?;

        for hit_id in hit_ids {
            let Some(sender): Option<String> = sender_stmt
                .query_row(params![session_id, hit_id, room_flag], |r| r.get(0))
                .optional()
                .map_err(sql_err)?
            else {
                continue;
            };
            selected.insert(hit_id);
            let pair_id: Option<i64> = if sender == "user" || sender == "room" {
                next_stmt
                    .query_row(params![session_id, hit_id, room_flag], |r| r.get(0))
                    .optional()
                    .map_err(sql_err)?
            } else {
                prev_stmt
                    .query_row(params![session_id, hit_id, room_flag], |r| r.get(0))
                    .optional()
                    .map_err(sql_err)?
            };
            if let Some(pid) = pair_id {
                selected.insert(pid);
            }
        }

        let mut ordered_ids: Vec<i64> = selected.into_iter().collect();
        ordered_ids.sort_unstable();

        let mut fetch_stmt = conn
            .prepare(
                "SELECT sender, zh_text, ja_text, timestamp, mood_state
                 FROM dialogue_history WHERE id = ?1",
            )
            .map_err(sql_err)?;
        let mut out = Vec::with_capacity(ordered_ids.len());
        for id in ordered_ids {
            if let Some(turn) = fetch_stmt
                .query_row(params![id], |row| {
                    let ts: String = row.get(3)?;
                    Ok(DialogueTurn {
                        sender: row.get(0)?,
                        zh_text: row.get(1)?,
                        ja_text: row.get(2)?,
                        timestamp: parse_dt(&ts),
                        mood_state: row.get(4)?,
                    })
                })
                .optional()
                .map_err(sql_err)?
            {
                out.push(turn);
            }
        }
        Ok(out)
    }

    fn clear_lumos_consolidation_jobs(tx: &rusqlite::Transaction<'_>) -> Result<()> {
        tx.execute(
            "DELETE FROM memory_consolidation_jobs
             WHERE id IN (
                 SELECT j.id FROM memory_consolidation_jobs j
                 JOIN dialogue_history u ON u.id = j.user_turn_id
                 JOIN dialogue_history a ON a.id = j.assistant_turn_id
                 WHERE u.mood_state <> 'stardust_room'
                   AND a.mood_state <> 'stardust_room'
             )",
            [],
        )
        .map_err(sql_err)?;
        Ok(())
    }
}

impl MemoryRepo for SqliteMemoryRepository {
    fn persistence_health(&self) -> Result<serde_json::Value> {
        let conn = self.lock_conn()?;
        let sqlite_version: String = conn
            .query_row("SELECT sqlite_version()", [], |r| r.get(0))
            .map_err(sql_err)?;
        let migration_count: i64 = conn
            .query_row("SELECT count(*) FROM schema_migrations", [], |r| r.get(0))
            .map_err(sql_err)?;
        let (pending, failed, skipped): (i64, i64, i64) = conn
            .query_row(
                "SELECT
                    SUM(CASE WHEN failed = 0 AND disposition = '' THEN 1 ELSE 0 END),
                    SUM(CASE WHEN failed != 0 AND disposition = '' THEN 1 ELSE 0 END),
                    SUM(CASE WHEN disposition = 'skipped' THEN 1 ELSE 0 END)
                 FROM memory_consolidation_jobs",
                [],
                |r| {
                    Ok((
                        r.get::<_, Option<i64>>(0)?.unwrap_or(0),
                        r.get::<_, Option<i64>>(1)?.unwrap_or(0),
                        r.get::<_, Option<i64>>(2)?.unwrap_or(0),
                    ))
                },
            )
            .map_err(sql_err)?;

        Ok(serde_json::json!({
            "backend": "sqlite",
            "memory_consolidation": {
                "pending": pending,
                "failed": failed,
                "skipped": skipped,
            },
            "database": self.db_path.display().to_string(),
            "user": "local",
            "server_version": format!("SQLite {sqlite_version}"),
            "migration_count": migration_count,
        }))
    }

    fn sync_managed_lore_entries(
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

        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(sql_err)?;
        for key in &desired {
            let existing: Option<String> = tx
                .query_row(
                    "SELECT source FROM world_book WHERE key = ?1",
                    params![key],
                    |r| r.get(0),
                )
                .optional()
                .map_err(sql_err)?;
            if let Some(existing_source) = existing {
                if existing_source != source {
                    return Err(AppError::Config(format!(
                        "Canonical World Book key {key:?} collides with source {existing_source:?}"
                    )));
                }
            }
        }

        let existing: HashSet<String> = {
            let mut stmt = tx
                .prepare("SELECT key FROM world_book WHERE source = ?1")
                .map_err(sql_err)?;
            let rows = stmt
                .query_map(params![source], |r| r.get::<_, String>(0))
                .map_err(sql_err)?
                .collect::<std::result::Result<HashSet<_>, _>>()
                .map_err(sql_err)?;
            rows
        };

        let now = utc_now_str();
        for entry in entries {
            tx.execute(
                "INSERT INTO world_book
                 (key, value, is_active, source, secondary_keys, priority, insertion_position,
                  scan_depth, scope, match_mode, case_sensitive, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                 ON CONFLICT(key) DO UPDATE SET
                   value=excluded.value, is_active=excluded.is_active, source=excluded.source,
                   secondary_keys=excluded.secondary_keys, priority=excluded.priority,
                   insertion_position=excluded.insertion_position, scan_depth=excluded.scan_depth,
                   scope=excluded.scope, match_mode=excluded.match_mode,
                   case_sensitive=excluded.case_sensitive",
                params![
                    entry.key.trim(),
                    entry.value.trim(),
                    i64::from(entry.is_active),
                    source,
                    entry.secondary_keys.trim(),
                    entry.priority,
                    entry.insertion_position,
                    entry.scan_depth,
                    entry.scope,
                    entry.match_mode,
                    i64::from(entry.case_sensitive),
                    &now,
                ],
            )
            .map_err(sql_err)?;
        }

        let stale: Vec<String> = existing.difference(&desired).cloned().collect();
        for key in &stale {
            tx.execute(
                "DELETE FROM world_book WHERE key = ?1 AND source = ?2",
                params![key, source],
            )
            .map_err(sql_err)?;
        }
        tx.commit().map_err(sql_err)?;
        Ok(ManagedLoreSyncReport {
            entries: entries.len(),
            removed: stale.len(),
        })
    }

    fn record_memory_exchange(
        &self,
        user: &str,
        ja: &str,
        zh: &str,
        session: &str,
        enqueue: bool,
    ) -> Result<()> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(sql_err)?;
        let mood: String = tx
            .query_row(
                "SELECT val_text FROM character_state WHERE key = 'mood'",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(sql_err)?
            .unwrap_or_else(|| "Normal".into());
        let now = utc_now_str();
        tx.execute(
            "INSERT INTO dialogue_history(timestamp, sender, zh_text, ja_text, mood_state, session_id)
             VALUES (?1, 'user', ?2, '', ?3, ?4)",
            params![&now, user, &mood, session],
        )
        .map_err(sql_err)?;
        let user_id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO dialogue_history(timestamp, sender, zh_text, ja_text, mood_state, session_id)
             VALUES (?1, 'elaina', ?2, ?3, ?4, ?5)",
            params![&now, zh, ja, &mood, session],
        )
        .map_err(sql_err)?;
        let assistant_id = tx.last_insert_rowid();
        if enqueue {
            tx.execute(
                "INSERT INTO memory_consolidation_jobs(user_turn_id, assistant_turn_id, available_at)
                 VALUES (?1, ?2, ?3)",
                params![user_id, assistant_id, &now],
            )
            .map_err(sql_err)?;
        }
        tx.commit().map_err(sql_err)?;
        Ok(())
    }

    fn claim_memory_consolidation(&self) -> Result<Option<MemoryConsolidationJob>> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(sql_err)?;
        let now = utc_now_str();
        let head: Option<(i64, i32, String, String, String, String, bool)> = tx
            .query_row(
                "SELECT j.id, j.attempts, j.available_at, u.zh_text, a.ja_text, a.zh_text, j.failed
                 FROM memory_consolidation_jobs j
                 JOIN dialogue_history u ON u.id = j.user_turn_id
                 JOIN dialogue_history a ON a.id = j.assistant_turn_id
                 WHERE j.disposition = ''
                   AND u.mood_state <> 'stardust_room'
                   AND a.mood_state <> 'stardust_room'
                 ORDER BY j.id LIMIT 1",
                [],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get::<_, i64>(6)? != 0,
                    ))
                },
            )
            .optional()
            .map_err(sql_err)?;

        let Some((id, attempt, available_at, user_input, ja_text, zh_text, failed)) = head else {
            return Ok(None);
        };
        if failed || available_at > now {
            return Ok(None);
        }
        if attempt >= 5 {
            tx.execute(
                "UPDATE memory_consolidation_jobs
                 SET failed = 1, last_error = 'retry budget exhausted'
                 WHERE id = ?1",
                params![id],
            )
            .map_err(sql_err)?;
            tx.commit().map_err(sql_err)?;
            return Ok(None);
        }

        let lease_token = crate::interface::new_protocol_id("memory-lease");
        let lease_until = utc_after_secs_str(180);
        tx.execute(
            "UPDATE memory_consolidation_jobs
             SET lease_token = ?2, attempts = attempts + 1, available_at = ?3
             WHERE id = ?1",
            params![id, &lease_token, &lease_until],
        )
        .map_err(sql_err)?;
        tx.commit().map_err(sql_err)?;
        Ok(Some(MemoryConsolidationJob {
            id,
            attempt: attempt + 1,
            lease_token,
            user_input,
            ja_text,
            zh_text,
        }))
    }

    fn fail_memory_consolidation(&self, job: &MemoryConsolidationJob, error: &str) -> Result<()> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(sql_err)?;
        let delay = i64::from((5_i32 * 2_i32.pow(job.attempt.clamp(0, 5) as u32)).min(300));
        let next_available = utc_after_secs_str(delay);
        let error: String = error.chars().take(512).collect();
        tx.execute(
            "UPDATE memory_consolidation_jobs
             SET failed = CASE WHEN attempts >= 5 THEN 1 ELSE 0 END,
                 last_error = ?3,
                 available_at = ?4
             WHERE id = ?1 AND attempts = ?2 AND lease_token = ?5 AND disposition = ''",
            params![job.id, job.attempt, &error, &next_available, &job.lease_token],
        )
        .map_err(sql_err)?;
        tx.commit().map_err(sql_err)?;
        Ok(())
    }

    fn retry_failed_memory_consolidations(&self) -> Result<()> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(sql_err)?;
        let now = utc_now_str();
        tx.execute(
            "UPDATE memory_consolidation_jobs
             SET failed = 0, attempts = 0, lease_token = '', available_at = ?1
             WHERE failed != 0 AND disposition = ''",
            params![&now],
        )
        .map_err(sql_err)?;
        tx.commit().map_err(sql_err)?;
        Ok(())
    }

    fn memory_consolidation_status(&self, limit: usize) -> Result<serde_json::Value> {
        let conn = self.lock_conn()?;
        let (pending, failed, skipped): (i64, i64, i64) = conn
            .query_row(
                "SELECT
                    SUM(CASE WHEN failed = 0 AND disposition = '' THEN 1 ELSE 0 END),
                    SUM(CASE WHEN failed != 0 AND disposition = '' THEN 1 ELSE 0 END),
                    SUM(CASE WHEN disposition = 'skipped' THEN 1 ELSE 0 END)
                 FROM memory_consolidation_jobs",
                [],
                |r| {
                    Ok((
                        r.get::<_, Option<i64>>(0)?.unwrap_or(0),
                        r.get::<_, Option<i64>>(1)?.unwrap_or(0),
                        r.get::<_, Option<i64>>(2)?.unwrap_or(0),
                    ))
                },
            )
            .map_err(sql_err)?;
        let mut stmt = conn
            .prepare(
                "SELECT id, attempts, failed, disposition, last_error, available_at,
                        resolution_reason, resolved_by, resolved_at
                 FROM memory_consolidation_jobs
                 ORDER BY CASE WHEN disposition = 'skipped' THEN 2 WHEN failed != 0 THEN 0 ELSE 1 END, id
                 LIMIT ?1",
            )
            .map_err(sql_err)?;
        let jobs: Vec<serde_json::Value> = stmt
            .query_map(params![limit.clamp(1, 100) as i64], |r| {
                let disposition: String = r.get(3)?;
                let is_failed = r.get::<_, i64>(2)? != 0;
                let status = if disposition == "skipped" {
                    "skipped"
                } else if is_failed {
                    "failed"
                } else {
                    "pending"
                };
                Ok(serde_json::json!({
                    "id": r.get::<_, i64>(0)?,
                    "attempts": r.get::<_, i32>(1)?,
                    "status": status,
                    "last_error": r.get::<_, String>(4)?,
                    "available_at": r.get::<_, String>(5)?,
                    "resolution_reason": r.get::<_, String>(6)?,
                    "resolved_by": r.get::<_, String>(7)?,
                    "resolved_at": r.get::<_, Option<String>>(8)?,
                }))
            })
            .map_err(sql_err)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(sql_err)?;
        Ok(serde_json::json!({
            "counts": {
                "pending": pending,
                "failed": failed,
                "skipped": skipped,
            },
            "jobs": jobs,
        }))
    }

    fn resolve_memory_consolidation(
        &self,
        id: i64,
        skip: bool,
        reason: &str,
        actor: &str,
    ) -> Result<()> {
        let reason = reason.trim();
        if id <= 0 || reason.is_empty() || reason.chars().count() > 512 || actor.trim().is_empty() {
            return Err(AppError::Parse(
                "Memory job resolution requires a valid id, actor and 1-512 character reason"
                    .into(),
            ));
        }
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(sql_err)?;
        let now = utc_now_str();
        let changed = if skip {
            tx.execute(
                "UPDATE memory_consolidation_jobs
                 SET disposition = 'skipped', resolution_reason = ?2, resolved_by = ?3,
                     resolved_at = ?4, lease_token = ''
                 WHERE id = ?1 AND failed != 0 AND disposition = ''",
                params![id, reason, actor, &now],
            )
            .map_err(sql_err)?
        } else {
            tx.execute(
                "UPDATE memory_consolidation_jobs
                 SET failed = 0, attempts = 0, lease_token = '', available_at = ?4,
                     resolution_reason = ?2, resolved_by = ?3, resolved_at = ?4
                 WHERE id = ?1 AND failed != 0 AND disposition = ''",
                params![id, reason, actor, &now],
            )
            .map_err(sql_err)?
        };
        if changed != 1 {
            return Err(AppError::Conflict {
                code: "memory_job_not_failed".into(),
                message: "任务状态已改变，或已跳过；请刷新后再操作".into(),
                details: serde_json::json!({ "job_id": id }),
            });
        }
        tx.commit().map_err(sql_err)?;
        Ok(())
    }

    fn apply_memory_delta(
        &self,
        job: Option<&MemoryConsolidationJob>,
        delta: &MemoryDelta,
    ) -> Result<Option<MemoryConsolidationResult>> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(sql_err)?;
        let now = utc_now_str();
        if let Some(job) = job {
            let valid: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM memory_consolidation_jobs
                     WHERE id = ?1 AND attempts = ?2 AND lease_token = ?3
                       AND failed = 0 AND disposition = '' AND available_at > ?4",
                    params![job.id, job.attempt, &job.lease_token, &now],
                    |r| r.get(0),
                )
                .optional()
                .map_err(sql_err)?;
            if valid.is_none() {
                return Ok(None);
            }
        }

        let current: f64 = tx
            .query_row(
                "SELECT val_num FROM character_state WHERE key = 'intimacy'",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(sql_err)?
            .unwrap_or(20.0);
        let change = if delta.intimacy_delta.is_finite() {
            delta.intimacy_delta.clamp(-5.0, 5.0)
        } else {
            0.0
        };
        let intimacy = clamp_intimacy(current + change);
        let level = classify_intimacy_level(intimacy);
        if change != 0.0 {
            tx.execute(
                "INSERT INTO character_state(key, val_text, val_num, updated_at)
                 VALUES ('intimacy', ?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET
                   val_text = excluded.val_text,
                   val_num = excluded.val_num,
                   updated_at = excluded.updated_at",
                params![level, intimacy, &now],
            )
            .map_err(sql_err)?;
        }

        let mood = match &delta.mood {
            Some(mood) => {
                tx.execute(
                    "INSERT INTO character_state(key, val_text, val_num, updated_at)
                     VALUES ('mood', ?1, 0.0, ?2)
                     ON CONFLICT(key) DO UPDATE SET
                       val_text = excluded.val_text,
                       updated_at = excluded.updated_at",
                    params![mood, &now],
                )
                .map_err(sql_err)?;
                mood.clone()
            }
            None => tx
                .query_row(
                    "SELECT val_text FROM character_state WHERE key = 'mood'",
                    [],
                    |r| r.get(0),
                )
                .optional()
                .map_err(sql_err)?
                .unwrap_or_else(|| "Normal".into()),
        };

        for fact in &delta.facts {
            tx.execute(
                "INSERT INTO user_facts(fact_key, fact_value, confidence, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(fact_key) DO UPDATE SET
                   fact_value = excluded.fact_value,
                   confidence = excluded.confidence,
                   updated_at = excluded.updated_at",
                params![&fact.key, &fact.value, fact.confidence, &now],
            )
            .map_err(sql_err)?;
        }
        if let Some(milestone) = &delta.milestone {
            tx.execute(
                "INSERT INTO episodic_milestones(timestamp, event_type, event_description)
                 VALUES (?1, 'user_interaction', ?2)",
                params![&now, milestone],
            )
            .map_err(sql_err)?;
        }
        if let Some(job) = job {
            tx.execute(
                "DELETE FROM memory_consolidation_jobs WHERE id = ?1",
                params![job.id],
            )
            .map_err(sql_err)?;
        }
        tx.commit().map_err(sql_err)?;
        Ok(Some(MemoryConsolidationResult {
            mood,
            intimacy,
            intimacy_level: level.into(),
            facts_count: delta.facts.len(),
        }))
    }

    fn add_dialogue_turn(
        &self,
        sender: &str,
        zh_text: &str,
        ja_text: &str,
        mood_state: &str,
        session_id: &str,
    ) -> Result<()> {
        let conn = self.lock_conn()?;
        let now = utc_now_str();
        conn.execute(
            "INSERT INTO dialogue_history(timestamp, sender, zh_text, ja_text, mood_state, session_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![&now, sender, zh_text, ja_text, mood_state, session_id],
        )
        .map_err(sql_err)?;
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
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(sql_err)?;
        let now = utc_now_str();
        tx.execute(
            "INSERT INTO dialogue_history(timestamp, sender, zh_text, ja_text, mood_state, session_id)
             VALUES (?1, 'room', ?2, '', 'stardust_room', ?3)",
            params![&now, context, session_id],
        )
        .map_err(sql_err)?;
        tx.execute(
            "INSERT INTO dialogue_history(timestamp, sender, zh_text, ja_text, mood_state, session_id)
             VALUES (?1, ?2, ?3, '', 'stardust_room', ?4)",
            params![&now, participant, reply, session_id],
        )
        .map_err(sql_err)?;
        tx.commit().map_err(sql_err)?;
        Ok(())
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
        let conn = self.lock_conn()?;
        let now = utc_now_str();
        conn.execute(
            "INSERT INTO user_facts(fact_key, fact_value, confidence, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(fact_key) DO UPDATE SET
               fact_value = excluded.fact_value,
               confidence = excluded.confidence,
               updated_at = excluded.updated_at",
            params![key, value, confidence, &now],
        )
        .map_err(sql_err)?;
        Ok(())
    }

    fn get_all_user_facts(&self) -> Result<Vec<UserFact>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare_cached(
                "SELECT fact_key, fact_value, confidence, updated_at
                 FROM user_facts ORDER BY updated_at DESC",
            )
            .map_err(sql_err)?;
        let rows = stmt
            .query_map([], |row| {
                let updated: String = row.get(3)?;
                let conf: f64 = row.get(2)?;
                Ok(UserFact {
                    key: row.get(0)?,
                    value: row.get(1)?,
                    confidence: time_decay(conf, &updated),
                    updated_at: parse_dt(&updated),
                })
            })
            .map_err(sql_err)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(sql_err)?);
        }
        Ok(out)
    }

    fn set_character_state(&self, key: &str, val_text: &str, val_num: f64) -> Result<()> {
        let conn = self.lock_conn()?;
        let now = utc_now_str();
        conn.execute(
            "INSERT INTO character_state(key, val_text, val_num, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(key) DO UPDATE SET
               val_text = excluded.val_text,
               val_num = excluded.val_num,
               updated_at = excluded.updated_at",
            params![key, val_text, val_num, &now],
        )
        .map_err(sql_err)?;
        Ok(())
    }

    fn get_character_state(&self, key: &str) -> Result<Option<CharacterState>> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT key, val_text, val_num, updated_at FROM character_state WHERE key = ?1",
            params![key],
            |row| {
                let updated: String = row.get(3)?;
                Ok(CharacterState {
                    key: row.get(0)?,
                    val_text: row.get(1)?,
                    val_num: row.get(2)?,
                    updated_at: parse_dt(&updated),
                })
            },
        )
        .optional()
        .map_err(sql_err)
    }

    fn get_all_character_states(&self) -> Result<HashMap<String, CharacterState>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare_cached("SELECT key, val_text, val_num, updated_at FROM character_state")
            .map_err(sql_err)?;
        let rows = stmt
            .query_map([], |row| {
                let updated: String = row.get(3)?;
                Ok(CharacterState {
                    key: row.get(0)?,
                    val_text: row.get(1)?,
                    val_num: row.get(2)?,
                    updated_at: parse_dt(&updated),
                })
            })
            .map_err(sql_err)?;
        let mut map = HashMap::new();
        for r in rows {
            let state = r.map_err(sql_err)?;
            map.insert(state.key.clone(), state);
        }
        Ok(map)
    }

    fn add_episodic_milestone(&self, event_type: &str, description: &str) -> Result<()> {
        let conn = self.lock_conn()?;
        let now = utc_now_str();
        conn.execute(
            "INSERT INTO episodic_milestones(timestamp, event_type, event_description)
             VALUES (?1, ?2, ?3)",
            params![&now, event_type, description],
        )
        .map_err(sql_err)?;
        Ok(())
    }

    fn get_recent_milestones(&self, limit: usize) -> Result<Vec<serde_json::Value>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare_cached(
                "SELECT event_type, event_description, timestamp
                 FROM episodic_milestones ORDER BY id DESC LIMIT ?1",
            )
            .map_err(sql_err)?;
        let rows = stmt
            .query_map(params![limit as i64], |r| {
                Ok(serde_json::json!({
                    "event_type": r.get::<_, String>(0)?,
                    "event_description": r.get::<_, String>(1)?,
                    "timestamp": r.get::<_, String>(2)?,
                }))
            })
            .map_err(sql_err)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(sql_err)?);
        }
        Ok(out)
    }

    fn get_recent_memory_milestones(&self, limit: usize) -> Result<Vec<serde_json::Value>> {
        let audit: HashSet<&str> = crate::domain::memory::rules::AUDIT_MILESTONE_EVENT_TYPES
            .iter()
            .copied()
            .collect();
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT event_type, event_description, timestamp
                 FROM episodic_milestones ORDER BY id DESC",
            )
            .map_err(sql_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(sql_err)?;
        let mut out = Vec::new();
        for r in rows {
            let (event_type, event_description, timestamp) = r.map_err(sql_err)?;
            if !audit.contains(event_type.as_str()) {
                out.push(serde_json::json!({
                    "event_type": event_type,
                    "event_description": event_description,
                    "timestamp": timestamp,
                }));
                if out.len() >= limit {
                    break;
                }
            }
        }
        Ok(out)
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
        let conn = self.lock_conn()?;
        let now = utc_now_str();
        conn.execute(
            "INSERT INTO world_book
             (key, value, is_active, source, secondary_keys, priority, insertion_position,
              scan_depth, scope, match_mode, case_sensitive, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(key) DO UPDATE SET
               value = excluded.value, is_active = excluded.is_active, source = excluded.source,
               secondary_keys = excluded.secondary_keys, priority = excluded.priority,
               insertion_position = excluded.insertion_position, scan_depth = excluded.scan_depth,
               scope = excluded.scope, match_mode = excluded.match_mode,
               case_sensitive = excluded.case_sensitive",
            params![
                key.trim(),
                value.trim(),
                i64::from(is_active),
                source,
                secondary_keys.trim(),
                priority,
                insertion_position,
                scan_depth,
                scope,
                match_mode,
                i64::from(case_sensitive),
                &now,
            ],
        )
        .map_err(sql_err)?;
        Ok(())
    }

    fn delete_lore_entry(&self, key: &str) -> Result<()> {
        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM world_book WHERE key = ?1", params![key.trim()])
            .map_err(sql_err)?;
        Ok(())
    }

    fn get_all_lore_entries(&self) -> Result<Vec<LoreEntry>> {
        let conn = self.lock_conn()?;
        Self::all_lore_conn(&conn)
    }

    fn query_lore_entries(&self, text: &str) -> Result<Vec<LoreEntry>> {
        if text.trim().is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.lock_conn()?;
        let mut matched: Vec<_> = Self::all_lore_conn(&conn)?
            .into_iter()
            .filter(|entry| entry.is_active && is_lore_triggered(entry, text))
            .collect();
        matched.sort_by_key(|entry| -entry.priority);
        Ok(matched)
    }

    fn get_memory_counts(&self) -> Result<HashMap<String, i64>> {
        let conn = self.lock_conn()?;
        Self::memory_counts_conn(&conn)
    }

    fn get_memory_snapshot(&self, limit: usize) -> Result<serde_json::Value> {
        let conn = self.lock_conn()?;
        let lim = limit as i64;
        let dialogue: Vec<serde_json::Value> = {
            let mut stmt = conn
                .prepare(
                    "SELECT id, timestamp, sender, zh_text, ja_text, mood_state
                     FROM dialogue_history
                     WHERE mood_state <> 'stardust_room'
                     ORDER BY id DESC LIMIT ?1",
                )
                .map_err(sql_err)?;
            let rows = stmt
                .query_map(params![lim], |r| {
                    Ok(serde_json::json!({
                        "id": r.get::<_, i64>(0)?,
                        "timestamp": r.get::<_, String>(1)?,
                        "sender": r.get::<_, String>(2)?,
                        "zh_text": r.get::<_, String>(3)?,
                        "ja_text": r.get::<_, String>(4)?,
                        "mood_state": r.get::<_, String>(5)?,
                    }))
                })
                .map_err(sql_err)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(sql_err)?;
            rows
        };
        let facts: Vec<serde_json::Value> = {
            let mut stmt = conn
                .prepare(
                    "SELECT fact_key, fact_value, confidence, updated_at
                     FROM user_facts ORDER BY updated_at DESC",
                )
                .map_err(sql_err)?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(serde_json::json!({
                        "fact_key": r.get::<_, String>(0)?,
                        "fact_value": r.get::<_, String>(1)?,
                        "confidence": r.get::<_, f64>(2)?,
                        "updated_at": r.get::<_, String>(3)?,
                    }))
                })
                .map_err(sql_err)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(sql_err)?;
            rows
        };
        let milestones: Vec<serde_json::Value> = {
            let mut stmt = conn
                .prepare(
                    "SELECT id, event_type, event_description, timestamp
                     FROM episodic_milestones ORDER BY id DESC LIMIT ?1",
                )
                .map_err(sql_err)?;
            let rows = stmt
                .query_map(params![lim], |r| {
                    Ok(serde_json::json!({
                        "id": r.get::<_, i64>(0)?,
                        "event_type": r.get::<_, String>(1)?,
                        "event_description": r.get::<_, String>(2)?,
                        "timestamp": r.get::<_, String>(3)?,
                    }))
                })
                .map_err(sql_err)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(sql_err)?;
            rows
        };
        let lore: Vec<serde_json::Value> = {
            let mut stmt = conn
                .prepare(
                    "SELECT key, value, is_active, source, created_at
                     FROM world_book ORDER BY created_at DESC, key LIMIT ?1",
                )
                .map_err(sql_err)?;
            let rows = stmt
                .query_map(params![lim], |r| {
                    Ok(serde_json::json!({
                        "key": r.get::<_, String>(0)?,
                        "value": r.get::<_, String>(1)?,
                        "is_active": r.get::<_, i64>(2)? != 0,
                        "source": r.get::<_, String>(3)?,
                        "created_at": r.get::<_, String>(4)?,
                    }))
                })
                .map_err(sql_err)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(sql_err)?;
            rows
        };
        Ok(serde_json::json!({
            "counts": Self::memory_counts_conn(&conn)?,
            "dialogue_history": dialogue,
            "user_facts": facts,
            "episodic_milestones": milestones,
            "world_book": lore,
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
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(sql_err)?;
        if dialogue_history || user_facts || milestones || reset_character {
            Self::clear_lumos_consolidation_jobs(&tx)?;
        }
        let mut affected = HashMap::new();
        if dialogue_history {
            affected.insert(
                "dialogue_history".into(),
                tx.execute(
                    "DELETE FROM dialogue_history WHERE mood_state <> 'stardust_room'",
                    [],
                )
                .map_err(sql_err)? as i64,
            );
        }
        if user_facts {
            affected.insert(
                "user_facts".into(),
                tx.execute("DELETE FROM user_facts", []).map_err(sql_err)? as i64,
            );
        }
        if milestones {
            affected.insert(
                "episodic_milestones".into(),
                tx.execute("DELETE FROM episodic_milestones", [])
                    .map_err(sql_err)? as i64,
            );
        }
        if reset_character {
            affected.insert(
                "character_state".into(),
                tx.execute("DELETE FROM character_state", [])
                    .map_err(sql_err)? as i64,
            );
            let now = utc_now_str();
            tx.execute(
                "INSERT INTO character_state(key, val_text, val_num, updated_at)
                 VALUES ('intimacy', 'polite', 20.0, ?1), ('mood', 'Normal', 0.0, ?1)",
                params![&now],
            )
            .map_err(sql_err)?;
        }
        if custom_lore {
            affected.insert(
                "world_book_custom".into(),
                tx.execute(
                    "DELETE FROM world_book WHERE source NOT LIKE 'canon.character.%'",
                    [],
                )
                .map_err(sql_err)? as i64,
            );
        }
        tx.commit().map_err(sql_err)?;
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
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(sql_err)?;
        if dialogue_history || user_facts || milestones {
            Self::clear_lumos_consolidation_jobs(&tx)?;
        }
        let mut affected = HashMap::new();
        if dialogue_history {
            affected.insert(
                "dialogue_history".into(),
                tx.execute(
                    "DELETE FROM dialogue_history
                     WHERE mood_state <> 'stardust_room' AND timestamp BETWEEN ?1 AND ?2",
                    params![start, end],
                )
                .map_err(sql_err)? as i64,
            );
        }
        if user_facts {
            affected.insert(
                "user_facts".into(),
                tx.execute(
                    "DELETE FROM user_facts WHERE updated_at BETWEEN ?1 AND ?2",
                    params![start, end],
                )
                .map_err(sql_err)? as i64,
            );
        }
        if milestones {
            affected.insert(
                "episodic_milestones".into(),
                tx.execute(
                    "DELETE FROM episodic_milestones WHERE timestamp BETWEEN ?1 AND ?2",
                    params![start, end],
                )
                .map_err(sql_err)? as i64,
            );
        }
        if custom_lore {
            affected.insert(
                "world_book_custom".into(),
                tx.execute(
                    "DELETE FROM world_book
                     WHERE source NOT LIKE 'canon.character.%'
                       AND created_at BETWEEN ?1 AND ?2",
                    params![start, end],
                )
                .map_err(sql_err)? as i64,
            );
        }
        tx.commit().map_err(sql_err)?;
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
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(sql_err)?;
        if dialogue_history || user_facts || milestones {
            Self::clear_lumos_consolidation_jobs(&tx)?;
        }
        let mut affected = HashMap::new();
        if dialogue_history {
            affected.insert(
                "dialogue_history".into(),
                tx.execute(
                    "DELETE FROM dialogue_history
                     WHERE mood_state <> 'stardust_room'
                       AND (lower(zh_text) LIKE lower(?1) ESCAPE '\\'
                            OR lower(ja_text) LIKE lower(?1) ESCAPE '\\'
                            OR lower(sender) LIKE lower(?1) ESCAPE '\\')",
                    params![&like],
                )
                .map_err(sql_err)? as i64,
            );
        }
        if user_facts {
            affected.insert(
                "user_facts".into(),
                tx.execute(
                    "DELETE FROM user_facts
                     WHERE lower(fact_key) LIKE lower(?1) ESCAPE '\\'
                        OR lower(fact_value) LIKE lower(?1) ESCAPE '\\'",
                    params![&like],
                )
                .map_err(sql_err)? as i64,
            );
        }
        if milestones {
            affected.insert(
                "episodic_milestones".into(),
                tx.execute(
                    "DELETE FROM episodic_milestones
                     WHERE lower(event_type) LIKE lower(?1) ESCAPE '\\'
                        OR lower(event_description) LIKE lower(?1) ESCAPE '\\'",
                    params![&like],
                )
                .map_err(sql_err)? as i64,
            );
        }
        if custom_lore {
            affected.insert(
                "world_book_custom".into(),
                tx.execute(
                    "DELETE FROM world_book
                     WHERE source NOT LIKE 'canon.character.%'
                       AND (lower(key) LIKE lower(?1) ESCAPE '\\'
                            OR lower(value) LIKE lower(?1) ESCAPE '\\')",
                    params![&like],
                )
                .map_err(sql_err)? as i64,
            );
        }
        tx.commit().map_err(sql_err)?;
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
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare_cached(
                "SELECT embedding FROM embedding_cache
                 WHERE namespace = ?1 AND text_hash = ?2",
            )
            .map_err(sql_err)?;
        let mut out = HashMap::new();
        for hash in text_hashes {
            if let Some(blob) = stmt
                .query_row(params![namespace, hash], |r| r.get::<_, Vec<u8>>(0))
                .optional()
                .map_err(sql_err)?
            {
                out.insert(hash.clone(), decode_embedding(&blob));
            }
        }
        Ok(out)
    }

    fn get_cached_embedding(&self, namespace: &str, text_hash: &str) -> Result<Option<Vec<f32>>> {
        let conn = self.lock_conn()?;
        let blob: Option<Vec<u8>> = conn
            .query_row(
                "SELECT embedding FROM embedding_cache
                 WHERE namespace = ?1 AND text_hash = ?2",
                params![namespace, text_hash],
                |r| r.get(0),
            )
            .optional()
            .map_err(sql_err)?;
        Ok(blob.map(|b| decode_embedding(&b)))
    }

    fn insert_cached_embedding(
        &self,
        namespace: &str,
        text_hash: &str,
        text: &str,
        embedding: &[f32],
    ) -> Result<()> {
        let conn = self.lock_conn()?;
        let blob = encode_embedding(embedding);
        let now = utc_now_str();
        conn.execute(
            "INSERT INTO embedding_cache(namespace, text_hash, text, embedding, dim, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(namespace, text_hash) DO UPDATE SET
               text = excluded.text,
               embedding = excluded.embedding,
               dim = excluded.dim,
               created_at = excluded.created_at",
            params![namespace, text_hash, text, &blob, embedding.len() as i32, &now],
        )
        .map_err(sql_err)?;
        Ok(())
    }
}

impl AppObject for SqliteMemoryRepository {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::memory_types::MemoryFactUpdate;

    #[test]
    fn sqlite_health_dialogue_room_isolation_and_adjacent_recall_work() {
        let repo = SqliteMemoryRepository::open_in_memory().unwrap();
        let health = repo.persistence_health().unwrap();
        assert_eq!(health["backend"], "sqlite");
        assert_eq!(health["migration_count"], 3);
        assert_eq!(health["memory_consolidation"]["pending"], 0);

        repo.record_memory_exchange("京都の紅茶が好き", "いいですね", "我也喜欢京都红茶", "s1", false)
            .unwrap();
        repo.record_room_exchange("s1", "elaina", "房间里的讨论", "这是房间回复")
            .unwrap();

        let daily = repo.get_recent_dialogue_turns(10, "s1").unwrap();
        assert_eq!(daily.len(), 2);
        assert!(daily.iter().all(|t| t.mood_state != "stardust_room"));

        let room = repo.get_recent_room_turns(10, "s1").unwrap();
        assert_eq!(room.len(), 2);
        assert!(room.iter().all(|t| t.mood_state == "stardust_room"));

        let hits = repo.search_dialogue_history("京都红茶", 2, "s1").unwrap();
        assert_eq!(hits.len(), 2, "adjacent user+elaina exchange should be recalled together");
        assert_eq!(hits[0].sender, "user");
        assert_eq!(hits[1].sender, "elaina");
    }

    #[test]
    fn sqlite_consolidation_queue_lease_retry_skip_and_delta_apply_match_contract() {
        let repo = SqliteMemoryRepository::open_in_memory().unwrap();
        repo.record_memory_exchange("我喜欢喝红茶", "紅茶ですね", "你喜欢喝红茶呢", "s1", true)
            .unwrap();
        repo.record_memory_exchange("第二句", "はい", "好的", "s1", true)
            .unwrap();

        let job = repo.claim_memory_consolidation().unwrap().expect("head job claimed");
        assert_eq!(job.attempt, 1);
        // Head-of-line blocking: second claim while head is leased must return None.
        assert!(repo.claim_memory_consolidation().unwrap().is_none());

        let delta = MemoryDelta {
            intimacy_delta: 4.0,
            mood: Some("Happy".into()),
            facts: vec![MemoryFactUpdate {
                key: "favorite_drink".into(),
                value: "红茶".into(),
                confidence: 0.95,
            }],
            milestone: Some("聊到喜欢的红茶".into()),
            handbook_updates: Vec::new(),
        };
        let applied = repo.apply_memory_delta(Some(&job), &delta).unwrap().unwrap();
        assert_eq!(applied.mood, "Happy");
        assert!((applied.intimacy - 24.0).abs() < 1e-6);
        assert_eq!(applied.facts_count, 1);

        let facts = repo.get_all_user_facts().unwrap();
        assert_eq!(facts.len(), 1);
        assert_eq!(facts[0].key, "favorite_drink");

        // Second job should now be claimable.
        let job2 = repo.claim_memory_consolidation().unwrap().expect("second job unblocked");
        assert!(job2.id > job.id);
    }

    #[test]
    fn sqlite_managed_lore_embeddings_and_maintenance_clear_preserve_canon() {
        let repo = SqliteMemoryRepository::open_in_memory().unwrap();
        let canon = vec![LoreEntry {
            key: "灰之魔女".into(),
            value: "伊蕾娜的称号".into(),
            is_active: true,
            source: "canon.character.elaina".into(),
            secondary_keys: "".into(),
            priority: 100,
            insertion_position: "before_char".into(),
            scan_depth: 10,
            scope: "global".into(),
            match_mode: "substring".into(),
            case_sensitive: false,
        }];
        let report = repo
            .sync_managed_lore_entries("canon.character.elaina", &canon)
            .unwrap();
        assert_eq!(report, ManagedLoreSyncReport { entries: 1, removed: 0 });

        repo.add_lore_entry(
            "自定义词条",
            "测试内容",
            true,
            "custom",
            "",
            10,
            "before_char",
            10,
            "global",
            "substring",
            false,
        )
        .unwrap();

        let matched = repo.query_lore_entries("灰之魔女登场").unwrap();
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].key, "灰之魔女");

        // Clear custom lore must NOT remove canonical character lore.
        let cleared = repo.clear_memory(false, false, false, false, true).unwrap();
        assert_eq!(cleared["world_book_custom"], 1);
        assert_eq!(repo.get_all_lore_entries().unwrap().len(), 1);

        // Embedding binary BLOB round-trip
        let vec_in = vec![0.25_f32, -0.5, 1.0, 0.125];
        repo.insert_cached_embedding("lore", "h1", "hello", &vec_in)
            .unwrap();
        let vec_out = repo.get_cached_embedding("lore", "h1").unwrap().unwrap();
        assert_eq!(vec_out, vec_in);
    }
}
