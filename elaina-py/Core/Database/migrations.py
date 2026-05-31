# -*- coding: utf-8 -*-
from __future__ import annotations

import sqlite3
from typing import Callable

MIGRATIONS: list[tuple[str, list[str] | Callable[[sqlite3.Cursor], None]]] = [
    (
        "0001_initial_tables",
        [
            """
            CREATE TABLE IF NOT EXISTS dialogue_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp DATETIME DEFAULT CURRENT_TIMESTAMP,
                session_id TEXT DEFAULT 'default',
                sender TEXT NOT NULL,
                zh_text TEXT NOT NULL,
                ja_text TEXT DEFAULT '',
                mood_state TEXT DEFAULT ''
            );
            """,
            """
            CREATE TABLE IF NOT EXISTS user_facts (
                fact_key TEXT PRIMARY KEY,
                fact_value TEXT NOT NULL,
                confidence REAL DEFAULT 1.0,
                updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
            );
            """,
            """
            CREATE TABLE IF NOT EXISTS character_state (
                key TEXT PRIMARY KEY,
                val_text TEXT DEFAULT '',
                val_num REAL DEFAULT 0.0,
                updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
            );
            """,
            """
            CREATE TABLE IF NOT EXISTS episodic_milestones (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                event_type TEXT NOT NULL,
                event_description TEXT NOT NULL,
                timestamp DATETIME DEFAULT CURRENT_TIMESTAMP
            );
            """,
            """
            CREATE TABLE IF NOT EXISTS world_book (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL,
                is_active INTEGER DEFAULT 1,
                source TEXT DEFAULT 'manual',
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            );
            """,
            """
            INSERT OR IGNORE INTO character_state (key, val_text, val_num) VALUES ('intimacy', 'polite', 20.0);
            """,
            """
            INSERT OR IGNORE INTO character_state (key, val_text, val_num) VALUES ('mood', 'Normal', 0.0);
            """
        ]
    ),
    (
        "0002_fts5_indexing",
        [
            """
            CREATE VIRTUAL TABLE IF NOT EXISTS dialogue_history_fts USING fts5(
                zh_text, 
                ja_text, 
                content=dialogue_history, 
                content_rowid=id
            );
            """,
            """
            CREATE TRIGGER IF NOT EXISTS dialogue_history_ai AFTER INSERT ON dialogue_history BEGIN
                INSERT INTO dialogue_history_fts(rowid, zh_text, ja_text) 
                VALUES (new.id, new.zh_text, new.ja_text);
            END;
            """,
            """
            CREATE TRIGGER IF NOT EXISTS dialogue_history_ad AFTER DELETE ON dialogue_history BEGIN
                INSERT INTO dialogue_history_fts(dialogue_history_fts, rowid, zh_text, ja_text) 
                VALUES('delete', old.id, old.zh_text, old.ja_text);
            END;
            """,
            """
            CREATE TRIGGER IF NOT EXISTS dialogue_history_au AFTER UPDATE ON dialogue_history BEGIN
                INSERT INTO dialogue_history_fts(dialogue_history_fts, rowid, zh_text, ja_text) 
                VALUES('delete', old.id, old.zh_text, old.ja_text);
                INSERT INTO dialogue_history_fts(rowid, zh_text, ja_text) 
                VALUES (new.id, new.zh_text, new.ja_text);
            END;
            """
        ]
    ),
    (
        "0003_world_book_upgrades",
        [
            # Add new columns safely using standard SQL support
            "ALTER TABLE world_book ADD COLUMN secondary_keys TEXT DEFAULT '';",
            "ALTER TABLE world_book ADD COLUMN priority INTEGER DEFAULT 100;"
        ]
    ),
    (
        "0004_session_index",
        [
            "CREATE INDEX IF NOT EXISTS idx_dialogue_session ON dialogue_history(session_id);"
        ]
    )
]


def apply_migrations(conn: sqlite3.Connection) -> None:
    """Safely apply all migrations to the active database connection sequentially."""
    cursor = conn.cursor()
    
    # Create migrations log table if not exists
    cursor.execute("""
        CREATE TABLE IF NOT EXISTS schema_migrations (
            id TEXT PRIMARY KEY,
            applied_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );
    """)
    
    # Read applied migrations
    applied = {row[0] for row in cursor.execute("SELECT id FROM schema_migrations").fetchall()}
    
    for mig_id, steps in MIGRATIONS:
        if mig_id in applied:
            continue
            
        print(f"[Migrations] Applying migration '{mig_id}'...")
        try:
            if isinstance(steps, list):
                for step in steps:
                    try:
                        cursor.execute(step)
                    except sqlite3.OperationalError as oe:
                        # Fallback for idempotent schema additions (e.g. duplicate columns)
                        if "duplicate column" in str(oe).lower() or "already exists" in str(oe).lower():
                            pass
                        else:
                            raise
            elif callable(steps):
                steps(cursor)
                
            cursor.execute("INSERT INTO schema_migrations (id) VALUES (?)", (mig_id,))
            conn.commit()
            print(f"[Migrations] Migration '{mig_id}' applied successfully.")
        except Exception as e:
            conn.rollback()
            print(f"[Migrations] Failed applying migration '{mig_id}': {e}")
            raise
