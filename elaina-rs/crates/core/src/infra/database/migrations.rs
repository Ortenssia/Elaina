use rusqlite::{Connection, Result as SqlResult};

type MigrationSteps = &'static [&'static str];
type MigrationFn = fn(&Connection) -> SqlResult<()>;

enum Migration {
    Steps(&'static str, MigrationSteps),
    Fn(&'static str, MigrationFn),
}

const MIGRATIONS: &[Migration] = &[
    Migration::Steps(
        "0001_initial_tables",
        &[
            "CREATE TABLE IF NOT EXISTS dialogue_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp TEXT DEFAULT (datetime('now')),
                session_id TEXT DEFAULT 'default',
                sender TEXT NOT NULL,
                zh_text TEXT NOT NULL,
                ja_text TEXT DEFAULT '',
                mood_state TEXT DEFAULT ''
            );",
            "CREATE TABLE IF NOT EXISTS user_facts (
                fact_key TEXT PRIMARY KEY,
                fact_value TEXT NOT NULL,
                confidence REAL DEFAULT 1.0,
                updated_at TEXT DEFAULT (datetime('now'))
            );",
            "CREATE TABLE IF NOT EXISTS character_state (
                key TEXT PRIMARY KEY,
                val_text TEXT DEFAULT '',
                val_num REAL DEFAULT 0.0,
                updated_at TEXT DEFAULT (datetime('now'))
            );",
            "CREATE TABLE IF NOT EXISTS episodic_milestones (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                event_type TEXT NOT NULL,
                event_description TEXT NOT NULL,
                timestamp TEXT DEFAULT (datetime('now'))
            );",
            "CREATE TABLE IF NOT EXISTS world_book (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL,
                is_active INTEGER DEFAULT 1,
                source TEXT DEFAULT 'manual',
                created_at TEXT DEFAULT (datetime('now'))
            );",
            "INSERT OR IGNORE INTO character_state (key, val_text, val_num)
             VALUES ('intimacy', 'polite', 20.0);",
            "INSERT OR IGNORE INTO character_state (key, val_text, val_num)
             VALUES ('mood', 'Normal', 0.0);",
        ],
    ),
    Migration::Steps(
        "0002_fts5_indexing",
        &[
            "CREATE VIRTUAL TABLE IF NOT EXISTS dialogue_history_fts USING fts5(
                zh_text,
                ja_text,
                content=dialogue_history,
                content_rowid=id
            );",
            "CREATE TRIGGER IF NOT EXISTS dialogue_history_ai AFTER INSERT ON dialogue_history BEGIN
                INSERT INTO dialogue_history_fts(rowid, zh_text, ja_text)
                VALUES (new.id, new.zh_text, new.ja_text);
            END;",
            "CREATE TRIGGER IF NOT EXISTS dialogue_history_ad AFTER DELETE ON dialogue_history BEGIN
                INSERT INTO dialogue_history_fts(dialogue_history_fts, rowid, zh_text, ja_text)
                VALUES ('delete', old.id, old.zh_text, old.ja_text);
            END;",
            "CREATE TRIGGER IF NOT EXISTS dialogue_history_au AFTER UPDATE ON dialogue_history BEGIN
                INSERT INTO dialogue_history_fts(dialogue_history_fts, rowid, zh_text, ja_text)
                VALUES ('delete', old.id, old.zh_text, old.ja_text);
                INSERT INTO dialogue_history_fts(rowid, zh_text, ja_text)
                VALUES (new.id, new.zh_text, new.ja_text);
            END;",
        ],
    ),
    Migration::Steps(
        "0003_world_book_upgrades",
        &[
            "ALTER TABLE world_book ADD COLUMN secondary_keys TEXT DEFAULT '';",
            "ALTER TABLE world_book ADD COLUMN priority INTEGER DEFAULT 100;",
        ],
    ),
    Migration::Steps(
        "0004_session_index",
        &[
            "CREATE INDEX IF NOT EXISTS idx_dialogue_session ON dialogue_history(session_id);",
        ],
    ),
    Migration::Steps(
        "0005_world_book_v0.4_upgrades",
        &[
            "ALTER TABLE world_book ADD COLUMN insertion_position TEXT DEFAULT 'in_context';",
            "ALTER TABLE world_book ADD COLUMN scan_depth INTEGER DEFAULT 5;",
            "ALTER TABLE world_book ADD COLUMN scope TEXT DEFAULT 'global';",
        ],
    ),
    Migration::Steps(
        "0006_world_book_match_mode",
        &[
            "ALTER TABLE world_book ADD COLUMN match_mode TEXT DEFAULT 'substring';",
            "ALTER TABLE world_book ADD COLUMN case_sensitive INTEGER DEFAULT 0;",
        ],
    ),
    Migration::Steps(
        "0007_lore_embeddings",
        &[
            "CREATE TABLE IF NOT EXISTS lore_embeddings (
                text TEXT PRIMARY KEY,
                embedding BLOB NOT NULL,
                created_at TEXT DEFAULT (datetime('now'))
            );",
        ],
    ),
    Migration::Steps(
        "0008_embedding_cache_namespace",
        &[
            "CREATE TABLE IF NOT EXISTS embedding_cache (
                namespace TEXT NOT NULL,
                text_hash TEXT NOT NULL,
                text TEXT NOT NULL,
                embedding BLOB NOT NULL,
                dim INTEGER NOT NULL,
                created_at TEXT DEFAULT (datetime('now')),
                PRIMARY KEY (namespace, text_hash)
            );",
            "CREATE INDEX IF NOT EXISTS idx_embedding_cache_created_at
             ON embedding_cache(created_at);",
        ],
    ),
    Migration::Steps(
        "0009_security_audit_log",
        &[
            "CREATE TABLE IF NOT EXISTS security_audit_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp TEXT DEFAULT (datetime('now')),
                command_id TEXT NOT NULL,
                correlation_id TEXT DEFAULT '',
                causation_id TEXT DEFAULT '',
                source TEXT NOT NULL,
                target TEXT NOT NULL,
                kind TEXT NOT NULL,
                protected INTEGER NOT NULL,
                allowed INTEGER NOT NULL,
                reason TEXT NOT NULL,
                allowed_sources TEXT NOT NULL DEFAULT '[]'
            );",
            "CREATE INDEX IF NOT EXISTS idx_security_audit_timestamp
             ON security_audit_log(timestamp);",
            "CREATE INDEX IF NOT EXISTS idx_security_audit_allowed
             ON security_audit_log(allowed);",
        ],
    ),
    Migration::Steps(
        "0010_security_grants",
        &[
            "CREATE TABLE IF NOT EXISTS security_grants (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                source TEXT NOT NULL,
                target TEXT NOT NULL,
                kind TEXT NOT NULL DEFAULT '',
                allowed INTEGER NOT NULL DEFAULT 1,
                reason TEXT NOT NULL DEFAULT '',
                granted_by TEXT NOT NULL DEFAULT '',
                created_at TEXT DEFAULT (datetime('now')),
                updated_at TEXT DEFAULT (datetime('now')),
                UNIQUE(source, target, kind)
            );",
            "CREATE INDEX IF NOT EXISTS idx_security_grants_source_target
             ON security_grants(source, target, allowed);",
        ],
    ),
    Migration::Steps(
        "0011_security_grant_scope_expiry",
        &[
            "ALTER TABLE security_grants ADD COLUMN scope_json TEXT NOT NULL DEFAULT '{}';",
            "ALTER TABLE security_grants ADD COLUMN expires_at TEXT DEFAULT '';",
            "CREATE INDEX IF NOT EXISTS idx_security_grants_expiry
             ON security_grants(expires_at);",
        ],
    ),
    Migration::Steps(
        "0012_task_action_plan_ledger",
        &[
            "CREATE TABLE IF NOT EXISTS task_records (
                id TEXT PRIMARY KEY,
                status TEXT NOT NULL,
                priority INTEGER NOT NULL DEFAULT 50,
                payload_json TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );",
            "CREATE INDEX IF NOT EXISTS idx_task_records_status_priority
             ON task_records(status, priority, updated_at);",
            "CREATE TABLE IF NOT EXISTS action_plans (
                id TEXT PRIMARY KEY,
                task_id TEXT NOT NULL,
                status TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );",
            "CREATE INDEX IF NOT EXISTS idx_action_plans_task_status
             ON action_plans(task_id, status, updated_at);",
        ],
    ),
    Migration::Steps(
        "0013_social_account_ledger",
        &[
            "CREATE TABLE IF NOT EXISTS social_connector_policy (
                connector_id TEXT PRIMARY KEY,
                platform TEXT NOT NULL,
                policy_json TEXT NOT NULL,
                updated_at TEXT DEFAULT (datetime('now'))
            );",
            "CREATE TABLE IF NOT EXISTS social_connector_status (
                connector_id TEXT PRIMARY KEY,
                platform TEXT NOT NULL,
                status_json TEXT NOT NULL,
                updated_at TEXT DEFAULT (datetime('now'))
            );",
            "CREATE TABLE IF NOT EXISTS social_inbox (
                event_id TEXT PRIMARY KEY,
                connector_id TEXT NOT NULL,
                platform TEXT NOT NULL,
                conversation_id TEXT NOT NULL DEFAULT '',
                sender_id TEXT NOT NULL DEFAULT '',
                event_json TEXT NOT NULL,
                received_at TEXT NOT NULL
            );",
            "CREATE INDEX IF NOT EXISTS idx_social_inbox_connector
             ON social_inbox(connector_id, received_at);",
            "CREATE TABLE IF NOT EXISTS social_drafts (
                draft_id TEXT PRIMARY KEY,
                connector_id TEXT NOT NULL,
                platform TEXT NOT NULL,
                conversation_id TEXT NOT NULL DEFAULT '',
                draft_json TEXT NOT NULL,
                created_at TEXT DEFAULT (datetime('now'))
            );",
            "CREATE INDEX IF NOT EXISTS idx_social_drafts_connector
             ON social_drafts(connector_id, created_at);",
            "CREATE TABLE IF NOT EXISTS social_audit (
                audit_id TEXT PRIMARY KEY,
                connector_id TEXT NOT NULL,
                platform TEXT NOT NULL,
                entry_json TEXT NOT NULL,
                created_at TEXT NOT NULL
            );",
            "CREATE INDEX IF NOT EXISTS idx_social_audit_connector
             ON social_audit(connector_id, created_at);",
        ],
    ),
    Migration::Fn(
        "seed_world_book",
        seed_world_book_if_empty,
    ),
    Migration::Steps(
        "0014_activity_store",
        &[
            "CREATE TABLE IF NOT EXISTS activity_instances (
                id TEXT PRIMARY KEY,
                lifecycle_state TEXT NOT NULL,
                cartridge_id TEXT NOT NULL,
                ruleset_version TEXT NOT NULL,
                state_schema_version TEXT NOT NULL,
                state_payload_json TEXT NOT NULL,
                state_content_hash TEXT NOT NULL,
                main_branch_id TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );",
            "CREATE TABLE IF NOT EXISTS activity_branches (
                id TEXT PRIMARY KEY,
                instance_id TEXT NOT NULL,
                parent_branch_id TEXT,
                fork_sequence INTEGER,
                is_god_modified INTEGER NOT NULL DEFAULT 0,
                event_count INTEGER NOT NULL DEFAULT 0,
                last_event_hash TEXT,
                last_state_hash TEXT,
                created_at_logical_time INTEGER NOT NULL,
                created_at TEXT NOT NULL
            );",
            "CREATE INDEX IF NOT EXISTS idx_activity_branches_instance
             ON activity_branches(instance_id);",
            "CREATE TABLE IF NOT EXISTS activity_events (
                id TEXT PRIMARY KEY,
                instance_id TEXT NOT NULL,
                branch_id TEXT NOT NULL,
                sequence INTEGER NOT NULL,
                previous_event_hash TEXT,
                resulting_state_hash TEXT NOT NULL,
                canonical_payload_hash TEXT NOT NULL,
                action_id TEXT NOT NULL,
                actor TEXT NOT NULL,
                visibility TEXT NOT NULL,
                logical_time INTEGER NOT NULL,
                event_json TEXT NOT NULL,
                committed_at TEXT NOT NULL,
                UNIQUE(branch_id, sequence),
                UNIQUE(instance_id, action_id)
            );",
            "CREATE INDEX IF NOT EXISTS idx_activity_events_branch
             ON activity_events(branch_id, sequence);",
            "CREATE INDEX IF NOT EXISTS idx_activity_events_instance_action
             ON activity_events(instance_id, action_id);",
            "CREATE TABLE IF NOT EXISTS activity_checkpoints (
                id TEXT PRIMARY KEY,
                instance_id TEXT NOT NULL,
                branch_id TEXT NOT NULL,
                sequence INTEGER NOT NULL,
                state_hash TEXT NOT NULL,
                event_hash TEXT NOT NULL,
                logical_time INTEGER NOT NULL,
                state_snapshot_json TEXT NOT NULL,
                created_at TEXT NOT NULL
            );",
            "CREATE INDEX IF NOT EXISTS idx_activity_checkpoints_branch
             ON activity_checkpoints(branch_id, sequence);",
            "CREATE TABLE IF NOT EXISTS activity_play_sessions (
                id TEXT PRIMARY KEY,
                instance_id TEXT NOT NULL,
                participant_id TEXT NOT NULL,
                started_at TEXT NOT NULL,
                ended_at TEXT
            );",
            "CREATE INDEX IF NOT EXISTS idx_activity_sessions_instance
             ON activity_play_sessions(instance_id);",
            "CREATE TABLE IF NOT EXISTS activity_effect_records (
                id TEXT PRIMARY KEY,
                instance_id TEXT NOT NULL,
                event_id TEXT NOT NULL,
                capability TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT 'pending',
                result_json TEXT,
                error_text TEXT,
                correlation_id TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );",
            "CREATE INDEX IF NOT EXISTS idx_activity_effects_pending
             ON activity_effect_records(instance_id, status);",
            "CREATE TABLE IF NOT EXISTS activity_audit (
                id TEXT PRIMARY KEY,
                instance_id TEXT NOT NULL,
                branch_id TEXT NOT NULL,
                event_id TEXT,
                kind TEXT NOT NULL,
                description TEXT NOT NULL,
                audit_json TEXT NOT NULL,
                created_at TEXT NOT NULL
            );",
            "CREATE INDEX IF NOT EXISTS idx_activity_audit_instance
             ON activity_audit(instance_id, created_at);",
            "CREATE TABLE IF NOT EXISTS activity_package_identities (
                id TEXT PRIMARY KEY,
                package_type TEXT NOT NULL,
                version TEXT NOT NULL,
                content_hash TEXT NOT NULL,
                metadata_json TEXT NOT NULL DEFAULT '{}',
                created_at TEXT NOT NULL
            );",
            "CREATE TABLE IF NOT EXISTS activity_participant_bindings (
                instance_id TEXT NOT NULL,
                participant_id TEXT NOT NULL,
                controller_kind TEXT NOT NULL,
                controller_label TEXT,
                team_id TEXT,
                binding_snapshot_json TEXT NOT NULL,
                created_at TEXT NOT NULL,
                PRIMARY KEY (instance_id, participant_id)
            );",
        ],
    ),
];

fn seed_world_book_if_empty(conn: &Connection) -> SqlResult<()> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM world_book", [], |r| r.get(0))?;
    if count == 0 {
        let entries = [
            (
                "灰之魔女,伊蕾娜",
                "灰之魔女伊蕾娜是旅行者，年纪轻轻就成为了最高阶的魔女。性格自恋但充满人情味，热爱金钱与美食，对世界充满务实的好奇心。",
            ),
            (
                "星尘魔女,席拉",
                "星尘魔女席拉是伊蕾娜的师父，也是沙耶的师父。性格豪爽大方，做事干练利落，与暗夜魔女芙兰是挚友兼竞争对手。",
            ),
            (
                "暗夜魔女,芙兰",
                "暗夜魔女芙兰是伊蕾娜的启蒙授业恩师，席拉的挚友。性格温柔知性，喜欢吃面包，偶有腹黑调皮的一面。",
            ),
            (
                "沙耶,炭之魔女",
                "炭之魔女沙耶是席拉的弟子，对伊蕾娜有着极度深厚的崇拜与执念。做事认真努力，性格活泼热情。",
            ),
        ];
        for (key, value) in entries {
            conn.execute(
                "INSERT INTO world_book (key, value, is_active) VALUES (?1, ?2, 1)",
                rusqlite::params![key, value],
            )?;
        }
    }
    Ok(())
}

pub fn apply_migrations(conn: &Connection) -> SqlResult<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            id TEXT PRIMARY KEY,
            applied_at TEXT DEFAULT (datetime('now'))
        );",
    )?;

    let applied: std::collections::HashSet<String> = {
        let mut stmt = conn.prepare("SELECT id FROM schema_migrations")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut set = std::collections::HashSet::new();
        for r in rows {
            set.insert(r?);
        }
        set
    };

    for mig in MIGRATIONS {
        let (id, result) = match mig {
            Migration::Steps(id, steps) => {
                if applied.contains(*id) {
                    continue;
                }
                tracing::info!("Applying migration '{}'...", id);
                let mut r = Ok(());
                for step in *steps {
                    if let Err(e) = conn.execute_batch(step) {
                        let msg = e.to_string().to_lowercase();
                        if msg.contains("duplicate column") || msg.contains("already exists") {
                            continue;
                        }
                        r = Err(e);
                        break;
                    }
                }
                (id, r)
            }
            Migration::Fn(id, f) => {
                if applied.contains(*id) {
                    continue;
                }
                tracing::info!("Applying migration '{}'...", id);
                (id, f(conn))
            }
        };

        match result {
            Ok(()) => {
                conn.execute(
                    "INSERT INTO schema_migrations (id) VALUES (?1)",
                    rusqlite::params![id],
                )?;
                tracing::info!("Migration '{}' applied.", id);
            }
            Err(e) => {
                tracing::error!("Migration '{}' failed: {}", id, e);
                return Err(e);
            }
        }
    }

    Ok(())
}
