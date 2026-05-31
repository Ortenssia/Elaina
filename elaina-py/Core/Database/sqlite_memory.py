from __future__ import annotations

import os
import sqlite3
from datetime import datetime
from pathlib import Path

from Service.memory.models import CharacterState, DialogueTurn, UserFact, LoreEntry


class SQLiteMemoryRepository:
    """SQLite-backed memory repository with sequential migrations, multi-session sandbox, and hybrid TF-IDF RAG."""

    def __init__(self, db_path: Path) -> None:
        self.db_path = db_path
        # Ensure parent directory exists
        self.db_path.parent.mkdir(parents=True, exist_ok=True)
        self._init_db()

    def _get_connection(self):
        class ConnectionContext:
            def __init__(self, db_path):
                self.conn = sqlite3.connect(str(db_path))
                self.conn.row_factory = sqlite3.Row
            def __enter__(self) -> sqlite3.Connection:
                return self.conn
            def __exit__(self, exc_type, exc_val, exc_tb):
                try:
                    if exc_type is not None:
                        self.conn.rollback()
                    else:
                        self.conn.commit()
                finally:
                    self.conn.close()
        return ConnectionContext(self.db_path)

    def _init_db(self) -> None:
        """Initialize SQLite tables, FTS5 virtual tables, and triggers using migrations."""
        with self._get_connection() as conn:
            # Enable WAL mode for concurrent read/write and set busy timeout
            conn.execute("PRAGMA journal_mode=WAL")
            conn.execute("PRAGMA busy_timeout=5000")

            from Database.migrations import apply_migrations
            apply_migrations(conn)

            # Seed initial world book entries if table is completely empty
            cursor = conn.cursor()
            row_count = cursor.execute("SELECT COUNT(*) FROM world_book").fetchone()[0]
            if row_count == 0:
                cursor.executemany(
                    "INSERT INTO world_book (key, value, is_active) VALUES (?, ?, ?)",
                    [
                        (
                            "灰之魔女,伊蕾娜",
                            "灰之魔女伊蕾娜是旅行者，年纪轻轻就成为了最高阶的魔女。性格自恋但充满人情味，热爱金钱与美食，对世界充满务实的好奇心。",
                            1
                        ),
                        (
                            "星尘魔女,席拉",
                            "星尘魔女席拉是伊蕾娜的师父，也是沙耶的师父。性格豪爽大方，做事干练利落，与暗夜魔女芙兰是挚友兼竞争对手。",
                            1
                        ),
                        (
                            "暗夜魔女,芙兰",
                            "暗夜魔女芙兰是伊蕾娜的启蒙授业恩师，席拉的挚友。性格温柔知性，喜欢吃面包，偶有腹黑调皮的一面。",
                            1
                        ),
                        (
                            "沙耶,炭之魔女",
                            "炭之魔女沙耶是席拉的弟子，对伊蕾娜有着极度深厚的崇拜与执念。做事认真努力，性格活泼热情。",
                            1
                        )
                    ]
                )
            conn.commit()

    # --- Dialogue turns ---
    def add_dialogue_turn(self, sender: str, zh_text: str, ja_text: str = "", mood_state: str = "", session_id: str = "default") -> None:
        """Add a dialogue turn to history; triggers sync FTS index automatically."""
        with self._get_connection() as conn:
            conn.execute(
                """
                INSERT INTO dialogue_history (sender, zh_text, ja_text, mood_state, session_id)
                VALUES (?, ?, ?, ?, ?)
                """,
                (sender, zh_text, ja_text, mood_state, session_id)
            )
            conn.commit()

    def get_recent_dialogue_turns(self, limit: int = 12, session_id: str = "default") -> list[DialogueTurn]:
        """Fetch the last N dialogue turns in chronological order."""
        with self._get_connection() as conn:
            rows = conn.execute(
                """
                SELECT sender, zh_text, ja_text, timestamp, mood_state
                FROM dialogue_history
                WHERE session_id = ?
                ORDER BY id DESC LIMIT ?
                """,
                (session_id, limit)
            ).fetchall()
            
            turns = []
            for r in reversed(rows):
                # Parse SQLite datetime string
                ts = datetime.fromisoformat(r["timestamp"].replace(" ", "T")) if r["timestamp"] else datetime.now()
                turns.append(DialogueTurn(
                    sender=r["sender"],
                    zh_text=r["zh_text"],
                    ja_text=r["ja_text"],
                    timestamp=ts,
                    mood_state=r["mood_state"]
                ))
            return turns

    def search_dialogue_history(self, query: str, limit: int = 5, session_id: str = "default") -> list[DialogueTurn]:
        """Query dialogue history semantically using hybrid FTS5 and pure-Python TF-IDF cosine similarity."""
        clean_query = query.replace('"', '').replace("'", "").replace("*", "").replace("AND", "").replace("OR", "").strip()
        if not clean_query:
            return []

        # 1. Fetch all dialogue turns in this session to perform character TF-IDF
        all_turns = []
        with self._get_connection() as conn:
            rows = conn.execute(
                "SELECT id, sender, zh_text, ja_text, timestamp, mood_state FROM dialogue_history WHERE session_id = ?",
                (session_id,)
            ).fetchall()
            for r in rows:
                ts = datetime.fromisoformat(r["timestamp"].replace(" ", "T")) if r["timestamp"] else datetime.now()
                all_turns.append({
                    "id": r["id"],
                    "sender": r["sender"],
                    "zh_text": r["zh_text"],
                    "ja_text": r["ja_text"],
                    "timestamp": ts,
                    "mood_state": r["mood_state"]
                })

        if not all_turns:
            return []

        # Perform TF-IDF character n-gram cosine similarity
        documents = [(t["id"], f"{t['zh_text']} {t['ja_text']}") for t in all_turns]
        
        import math
        from collections import Counter

        def get_ngrams(text: str) -> list[str]:
            text_lower = text.lower().strip()
            grams = list(text_lower)
            for i in range(len(text_lower) - 1):
                grams.append(text_lower[i:i+2])
            return grams

        query_grams = get_ngrams(clean_query)
        if not query_grams:
            return []
        
        query_counts = Counter(query_grams)
        
        doc_counts_list = []
        all_vocab = set(query_grams)
        
        for doc_id, doc_text in documents:
            dg = get_ngrams(doc_text)
            dc = Counter(dg)
            doc_counts_list.append(dc)
            all_vocab.update(dg)
            
        doc_count = len(documents)
        idf = {}
        for term in all_vocab:
            containing = sum(1 for dc in doc_counts_list if term in dc)
            idf[term] = math.log((doc_count + 1) / (containing + 1)) + 1
            
        query_vector = {}
        query_norm = 0.0
        for term, count in query_counts.items():
            val = count * idf.get(term, 1.0)
            query_vector[term] = val
            query_norm += val * val
        query_norm = math.sqrt(query_norm)
        
        tfidf_matches = []
        if query_norm > 0:
            for idx, (doc_id, doc_text) in enumerate(documents):
                dc = doc_counts_list[idx]
                dot_product = 0.0
                doc_norm = 0.0
                for term, q_val in query_vector.items():
                    if term in dc:
                        d_val = dc[term] * idf[term]
                        dot_product += q_val * d_val
                for term, count in dc.items():
                    d_val = count * idf[term]
                    doc_norm += d_val * d_val
                doc_norm = math.sqrt(doc_norm)
                
                similarity = (dot_product / (query_norm * doc_norm)) if doc_norm > 0 else 0.0
                if similarity > 0.05:
                    tfidf_matches.append((doc_id, similarity))
            tfidf_matches.sort(key=lambda x: x[1], reverse=True)

        # 2. Keywords Match (FTS5 + Substring LIKE fallback)
        kw_match_ids = []
        with self._get_connection() as conn:
            try:
                rows = conn.execute(
                    """
                    SELECT h.id FROM dialogue_history h
                    JOIN dialogue_history_fts f ON h.id = f.rowid
                    WHERE h.session_id = ? AND dialogue_history_fts MATCH ?
                    ORDER BY rank LIMIT ?
                    """,
                    (session_id, clean_query, limit * 2)
                ).fetchall()
                kw_match_ids = [r["id"] for r in rows]
            except sqlite3.OperationalError:
                pass
                
            if not kw_match_ids:
                rows = conn.execute(
                    """
                    SELECT id FROM dialogue_history
                    WHERE session_id = ? AND (zh_text LIKE ? OR ja_text LIKE ?)
                    ORDER BY id DESC LIMIT ?
                    """,
                    (session_id, f"%{clean_query}%", f"%{clean_query}%", limit * 2)
                ).fetchall()
                kw_match_ids = [r["id"] for r in rows]

        # Combine matching IDs by merging priorities (higher priority to TF-IDF top similarities)
        combined_ids = []
        seen = set()
        for doc_id, sim in tfidf_matches:
            if doc_id not in seen:
                combined_ids.append(doc_id)
                seen.add(doc_id)
        for doc_id in kw_match_ids:
            if doc_id not in seen:
                combined_ids.append(doc_id)
                seen.add(doc_id)

        # Fetch turns for the combined IDs in the session
        matched_turns = []
        turns_by_id = {t["id"]: t for t in all_turns}
        for doc_id in combined_ids[:limit]:
            t = turns_by_id.get(doc_id)
            if t:
                matched_turns.append(DialogueTurn(
                    sender=t["sender"],
                    zh_text=t["zh_text"],
                    ja_text=t["ja_text"],
                    timestamp=t["timestamp"],
                    mood_state=t["mood_state"]
                ))
        return matched_turns

    # --- User Facts EAV ---
    def upsert_user_fact(self, key: str, value: str, confidence: float = 1.0) -> None:
        """Upsert a user fact into EAV table."""
        with self._get_connection() as conn:
            conn.execute(
                """
                INSERT OR REPLACE INTO user_facts (fact_key, fact_value, confidence, updated_at)
                VALUES (?, ?, ?, CURRENT_TIMESTAMP)
                """,
                (key, value, confidence)
            )
            conn.commit()

    def get_all_user_facts(self) -> list[UserFact]:
        """Retrieve all structured user facts, applying time decay on confidence (0.05 per day of inactivity)."""
        with self._get_connection() as conn:
            rows = conn.execute(
                "SELECT fact_key, fact_value, confidence, updated_at FROM user_facts ORDER BY updated_at DESC"
            ).fetchall()
            
            facts = []
            now = datetime.now()
            for r in rows:
                ts = datetime.fromisoformat(r["updated_at"].replace(" ", "T")) if r["updated_at"] else now
                # Implement active fact decay: confidence drops 5% per day of inactivity
                days_inactive = (now - ts).days
                decayed_confidence = max(0.1, r["confidence"] - 0.05 * days_inactive)
                facts.append(UserFact(
                    key=r["fact_key"],
                    value=r["fact_value"],
                    confidence=decayed_confidence,
                    updated_at=ts
                ))
            return facts

    # --- Maintenance ---
    def get_memory_counts(self) -> dict[str, int]:
        """Return row counts for the user-facing memory areas."""
        with self._get_connection() as conn:
            return {
                "dialogue_history": conn.execute("SELECT COUNT(*) FROM dialogue_history").fetchone()[0],
                "user_facts": conn.execute("SELECT COUNT(*) FROM user_facts").fetchone()[0],
                "episodic_milestones": conn.execute("SELECT COUNT(*) FROM episodic_milestones").fetchone()[0],
                "world_book_custom": conn.execute(
                    "SELECT COUNT(*) FROM world_book WHERE COALESCE(source, 'manual') != 'manual'"
                ).fetchone()[0],
            }

    def get_memory_snapshot(self, limit: int = 80) -> dict[str, object]:
        """Return a compact memory snapshot for AI maintenance and diagnostics."""
        with self._get_connection() as conn:
            dialogue_rows = conn.execute(
                """
                SELECT id, timestamp, sender, zh_text, ja_text, mood_state
                FROM dialogue_history
                ORDER BY id DESC LIMIT ?
                """,
                (limit,)
            ).fetchall()
            fact_rows = conn.execute(
                "SELECT fact_key, fact_value, confidence, updated_at FROM user_facts ORDER BY updated_at DESC"
            ).fetchall()
            milestone_rows = conn.execute(
                """
                SELECT id, event_type, event_description, timestamp
                FROM episodic_milestones
                ORDER BY id DESC LIMIT ?
                """,
                (limit,)
            ).fetchall()
            lore_rows = conn.execute(
                """
                SELECT key, value, is_active, source, created_at
                FROM world_book
                ORDER BY created_at DESC, key ASC LIMIT ?
                """,
                (limit,)
            ).fetchall()

            return {
                "counts": self.get_memory_counts(),
                "dialogue_history": [dict(r) for r in dialogue_rows],
                "user_facts": [dict(r) for r in fact_rows],
                "episodic_milestones": [dict(r) for r in milestone_rows],
                "world_book": [dict(r) for r in lore_rows],
            }

    def clear_memory(
        self,
        *,
        dialogue_history: bool = False,
        user_facts: bool = False,
        episodic_milestones: bool = False,
        reset_character_state: bool = False,
        custom_lore: bool = False,
    ) -> dict[str, int]:
        """Clear selected memory areas and return affected row counts."""
        affected = {
            "dialogue_history": 0,
            "user_facts": 0,
            "episodic_milestones": 0,
            "character_state": 0,
            "world_book_custom": 0,
        }
        with self._get_connection() as conn:
            if dialogue_history:
                cur = conn.execute("DELETE FROM dialogue_history")
                affected["dialogue_history"] = cur.rowcount if cur.rowcount >= 0 else 0
                conn.execute("INSERT INTO dialogue_history_fts(dialogue_history_fts) VALUES('rebuild')")

            if user_facts:
                cur = conn.execute("DELETE FROM user_facts")
                affected["user_facts"] = cur.rowcount if cur.rowcount >= 0 else 0

            if episodic_milestones:
                cur = conn.execute("DELETE FROM episodic_milestones")
                affected["episodic_milestones"] = cur.rowcount if cur.rowcount >= 0 else 0

            if reset_character_state:
                cur = conn.execute("DELETE FROM character_state")
                affected["character_state"] = cur.rowcount if cur.rowcount >= 0 else 0
                conn.execute(
                    "INSERT OR REPLACE INTO character_state (key, val_text, val_num) VALUES (?, ?, ?)",
                    ("intimacy", "polite", 20.0)
                )
                conn.execute(
                    "INSERT OR REPLACE INTO character_state (key, val_text, val_num) VALUES (?, ?, ?)",
                    ("mood", "Normal", 0.0)
                )

            if custom_lore:
                cur = conn.execute("DELETE FROM world_book WHERE COALESCE(source, 'manual') != 'manual'")
                affected["world_book_custom"] = cur.rowcount if cur.rowcount >= 0 else 0

            conn.commit()

        return affected

    def clear_memory_by_time_range(
        self,
        start_at: datetime,
        end_at: datetime,
        *,
        dialogue_history: bool = True,
        user_facts: bool = True,
        episodic_milestones: bool = True,
        custom_lore: bool = True,
    ) -> dict[str, int]:
        """Clear selected memory rows whose timestamps fall inside [start_at, end_at]."""
        start_s = start_at.strftime("%Y-%m-%d %H:%M:%S")
        end_s = end_at.strftime("%Y-%m-%d %H:%M:%S")
        affected = {
            "dialogue_history": 0,
            "user_facts": 0,
            "episodic_milestones": 0,
            "world_book_custom": 0,
        }
        with self._get_connection() as conn:
            if dialogue_history:
                cur = conn.execute(
                    "DELETE FROM dialogue_history WHERE timestamp BETWEEN ? AND ?",
                    (start_s, end_s)
                )
                affected["dialogue_history"] = cur.rowcount if cur.rowcount >= 0 else 0
                conn.execute("INSERT INTO dialogue_history_fts(dialogue_history_fts) VALUES('rebuild')")

            if user_facts:
                cur = conn.execute(
                    "DELETE FROM user_facts WHERE updated_at BETWEEN ? AND ?",
                    (start_s, end_s)
                )
                affected["user_facts"] = cur.rowcount if cur.rowcount >= 0 else 0

            if episodic_milestones:
                cur = conn.execute(
                    "DELETE FROM episodic_milestones WHERE timestamp BETWEEN ? AND ?",
                    (start_s, end_s)
                )
                affected["episodic_milestones"] = cur.rowcount if cur.rowcount >= 0 else 0

            if custom_lore:
                cur = conn.execute(
                    """
                    DELETE FROM world_book
                    WHERE COALESCE(source, 'manual') != 'manual'
                      AND created_at BETWEEN ? AND ?
                    """,
                    (start_s, end_s)
                )
                affected["world_book_custom"] = cur.rowcount if cur.rowcount >= 0 else 0

            conn.commit()
        return affected

    def clear_memory_by_keyword(
        self,
        keyword: str,
        *,
        dialogue_history: bool = True,
        user_facts: bool = True,
        episodic_milestones: bool = True,
        custom_lore: bool = True,
    ) -> dict[str, int]:
        """Clear selected memory rows containing a keyword."""
        keyword = keyword.strip()
        if not keyword:
            return {
                "dialogue_history": 0,
                "user_facts": 0,
                "episodic_milestones": 0,
                "world_book_custom": 0,
            }

        like = f"%{keyword}%"
        affected = {
            "dialogue_history": 0,
            "user_facts": 0,
            "episodic_milestones": 0,
            "world_book_custom": 0,
        }
        with self._get_connection() as conn:
            if dialogue_history:
                cur = conn.execute(
                    "DELETE FROM dialogue_history WHERE zh_text LIKE ? OR ja_text LIKE ? OR sender LIKE ?",
                    (like, like, like)
                )
                affected["dialogue_history"] = cur.rowcount if cur.rowcount >= 0 else 0
                conn.execute("INSERT INTO dialogue_history_fts(dialogue_history_fts) VALUES('rebuild')")

            if user_facts:
                cur = conn.execute(
                    "DELETE FROM user_facts WHERE fact_key LIKE ? OR fact_value LIKE ?",
                    (like, like)
                )
                affected["user_facts"] = cur.rowcount if cur.rowcount >= 0 else 0

            if episodic_milestones:
                cur = conn.execute(
                    "DELETE FROM episodic_milestones WHERE event_type LIKE ? OR event_description LIKE ?",
                    (like, like)
                )
                affected["episodic_milestones"] = cur.rowcount if cur.rowcount >= 0 else 0

            if custom_lore:
                cur = conn.execute(
                    """
                    DELETE FROM world_book
                    WHERE COALESCE(source, 'manual') != 'manual'
                      AND (key LIKE ? OR value LIKE ?)
                    """,
                    (like, like)
                )
                affected["world_book_custom"] = cur.rowcount if cur.rowcount >= 0 else 0

            conn.commit()
        return affected

    # --- Elaina Character State & Intimacy ---
    def set_character_state(self, key: str, val_text: str = "", val_num: float = 0.0) -> None:
        """Update a key in Elaina's dynamic persona status."""
        with self._get_connection() as conn:
            conn.execute(
                """
                INSERT OR REPLACE INTO character_state (key, val_text, val_num, updated_at)
                VALUES (?, ?, ?, CURRENT_TIMESTAMP)
                """,
                (key, val_text, val_num)
            )
            conn.commit()

    def get_character_state(self, key: str) -> CharacterState | None:
        """Fetch character state key."""
        with self._get_connection() as conn:
            row = conn.execute(
                "SELECT key, val_text, val_num, updated_at FROM character_state WHERE key = ?",
                (key,)
            ).fetchone()
            if not row:
                return None
            ts = datetime.fromisoformat(row["updated_at"].replace(" ", "T")) if row["updated_at"] else datetime.now()
            return CharacterState(
                key=row["key"],
                val_text=row["val_text"],
                val_num=row["val_num"],
                updated_at=ts
            )

    def get_all_character_states(self) -> dict[str, CharacterState]:
        """Fetch all dynamic state items as a map."""
        with self._get_connection() as conn:
            rows = conn.execute("SELECT key, val_text, val_num, updated_at FROM character_state").fetchall()
            states = {}
            for r in rows:
                ts = datetime.fromisoformat(r["updated_at"].replace(" ", "T")) if r["updated_at"] else datetime.now()
                states[r["key"]] = CharacterState(
                    key=r["key"],
                    val_text=r["val_text"],
                    val_num=r["val_num"],
                    updated_at=ts
                )
            return states

    # --- Episodic Milestones ---
    def add_episodic_milestone(self, event_type: str, event_description: str) -> None:
        """Add highly significant shared milestones."""
        with self._get_connection() as conn:
            conn.execute(
                """
                INSERT INTO episodic_milestones (event_type, event_description)
                VALUES (?, ?)
                """,
                (event_type, event_description)
            )
            conn.commit()

    def get_recent_milestones(self, limit: int = 10) -> list[dict[str, any]]:
        """Fetch historical relationship markers."""
        with self._get_connection() as conn:
            rows = conn.execute(
                "SELECT event_type, event_description, timestamp FROM episodic_milestones ORDER BY id DESC LIMIT ?",
                (limit,)
            ).fetchall()
            return [dict(r) for r in rows]

    # --- World Book Lore ---
    def add_lore_entry(self, key: str, value: str, is_active: bool = True, source: str = "manual", secondary_keys: str = "", priority: int = 100) -> None:
        """Upsert a World Book lore entry into sqlite."""
        with self._get_connection() as conn:
            conn.execute(
                """
                INSERT OR REPLACE INTO world_book (key, value, is_active, source, secondary_keys, priority)
                VALUES (?, ?, ?, ?, ?, ?)
                """,
                (key.strip(), value.strip(), 1 if is_active else 0, source, secondary_keys.strip(), priority)
            )
            conn.commit()

    def delete_lore_entry(self, key: str) -> None:
        """Delete a World Book lore entry from sqlite."""
        with self._get_connection() as conn:
            conn.execute("DELETE FROM world_book WHERE key = ?", (key.strip(),))
            conn.commit()

    def get_all_lore_entries(self) -> list[LoreEntry]:
        """Fetch all World Book lore entries, including secondary keys and priority."""
        with self._get_connection() as conn:
            try:
                rows = conn.execute("SELECT key, value, is_active, source, secondary_keys, priority FROM world_book ORDER BY key ASC").fetchall()
            except sqlite3.OperationalError:
                rows = conn.execute("SELECT key, value, is_active, source FROM world_book ORDER BY key ASC").fetchall()
                
            entries = []
            for r in rows:
                sec = r["secondary_keys"] if "secondary_keys" in r.keys() else ""
                pri = r["priority"] if "priority" in r.keys() else 100
                entries.append(LoreEntry(
                    key=r["key"],
                    value=r["value"],
                    is_active=bool(r["is_active"]),
                    source=r["source"] if "source" in r.keys() and r["source"] else "manual",
                    secondary_keys=sec if sec else "",
                    priority=pri if pri is not None else 100
                ))
            return entries

    def query_lore_entries(self, text: str) -> list[LoreEntry]:
        """Retrieve matching lore entries whose trigger keys exist in the query text (case-insensitive).
        Implements Silly Tavern logic: primary keywords (OR), secondary keywords (AND), and priority sorting.
        """
        if not text.strip():
            return []
        all_entries = self.get_all_lore_entries()
        matched = []
        clean_text = text.lower()
        for entry in all_entries:
            if not entry.is_active:
                continue
            
            # 1. Primary keywords check (OR gate)
            primary_keywords = [k.strip().lower() for k in entry.key.split(",") if k.strip()]
            if not any(kw in clean_text for kw in primary_keywords):
                continue
                
            # 2. Secondary keywords check (AND gate)
            if entry.secondary_keys and entry.secondary_keys.strip():
                sec_keywords = [k.strip().lower() for k in entry.secondary_keys.split(",") if k.strip()]
                if not all(skw in clean_text for skw in sec_keywords):
                    continue
                    
            matched.append(entry)
            
        # 3. Sort by priority (descending, so higher priority is matched/injected first)
        matched.sort(key=lambda x: x.priority, reverse=True)
        return matched
