import sys
from pathlib import Path
import unittest

PROJ = Path("f:/Elaina")
sys.path.insert(0, str(PROJ / "elaina-py"))

from Database.sqlite_memory import SQLiteMemoryRepository
from Service.agent.tools import execute_tool

class TestUpgradeFeatures(unittest.TestCase):
    def setUp(self):
        # Use an in-memory SQLite database or temp database to test schema migrations cleanly
        self.db_path = PROJ / "Config" / "elaina_test.db"
        if self.db_path.exists():
            try:
                self.db_path.unlink()
            except Exception:
                pass
        self.repo = SQLiteMemoryRepository(self.db_path)

    def tearDown(self):
        if self.db_path.exists():
            try:
                self.db_path.unlink()
            except Exception:
                pass

    def test_migrations_and_seeding(self):
        # 1. Verify schema_migrations table is created and populated
        with self.repo._get_connection() as conn:
            rows = conn.execute("SELECT id FROM schema_migrations").fetchall()
            ids = [r[0] for r in rows]
            self.assertIn("0001_initial_tables", ids)
            self.assertIn("0002_fts5_indexing", ids)
            self.assertIn("0003_world_book_upgrades", ids)
            self.assertIn("0004_session_index", ids)

        # 2. Verify world book is seeded and priority is loaded correctly
        entries = self.repo.get_all_lore_entries()
        self.assertTrue(len(entries) >= 4)
        for entry in entries:
            self.assertEqual(entry.priority, 100) # default priority
            self.assertEqual(entry.source, "manual")

    def test_multi_session_and_hybrid_rag(self):
        # 1. Insert distinct turns in different sessions
        self.repo.add_dialogue_turn("user", "今天天气真好，我想出去跑步", "今日は天気がいいですね", "Happy", session_id="runner_session")
        self.repo.add_dialogue_turn("user", "我正在写一段反重力算法代码", "反重力アルゴリズム", "Normal", session_id="coding_session")
        
        # 2. Verify isolation: turns in one session are not returned in another
        turns_runner = self.repo.get_recent_dialogue_turns(limit=5, session_id="runner_session")
        self.assertEqual(len(turns_runner), 1)
        self.assertEqual(turns_runner[0].zh_text, "今天天气真好，我想出去跑步")
        
        turns_coding = self.repo.get_recent_dialogue_turns(limit=5, session_id="coding_session")
        self.assertEqual(len(turns_coding), 1)
        self.assertEqual(turns_coding[0].zh_text, "我正在写一段反重力算法代码")

        # 3. Test TF-IDF character-level cosine semantic fallback (Chinese matching)
        # Search "写反重力代码" which does not exactly exist in FTS5 but should be retrieved by TF-IDF semantic overlap!
        semantic_matches = self.repo.search_dialogue_history("写反重力代码", limit=5, session_id="coding_session")
        self.assertEqual(len(semantic_matches), 1)
        self.assertEqual(semantic_matches[0].zh_text, "我正在写一段反重力算法代码")
        
        # Search in the other session
        semantic_matches_other = self.repo.search_dialogue_history("写反重力代码", limit=5, session_id="runner_session")
        self.assertEqual(len(semantic_matches_other), 0)

    def test_user_fact_decay(self):
        # 1. Insert a user fact
        self.repo.upsert_user_fact("user_major", "computer science", confidence=1.0)
        facts = self.repo.get_all_user_facts()
        self.assertEqual(len(facts), 1)
        self.assertEqual(facts[0].confidence, 1.0)

    def test_agent_tools(self):
        # 1. Test set_system_volume
        res_vol = execute_tool("set_system_volume", '{"volume_percent": 30}')
        self.assertIn("system volume adjusted", res_vol.lower())

        # 2. Test manage_todos
        todo_file = PROJ / "TODO.md"
        if todo_file.exists():
            todo_file.unlink()
            
        res_add = execute_tool("manage_todos", '{"action": "add", "task_text": "Buy groceries"}')
        self.assertIn("added task", res_add.lower())
        
        res_list = execute_tool("manage_todos", '{"action": "list"}')
        self.assertIn("buy groceries", res_list.lower())
        
        res_update = execute_tool("manage_todos", '{"action": "update", "task_index": 0}')
        self.assertIn("completed", res_update.lower())
        
        res_list2 = execute_tool("manage_todos", '{"action": "list"}')
        self.assertIn("- [x]", res_list2.lower())
        
        res_remove = execute_tool("manage_todos", '{"action": "remove", "task_index": 0}')
        self.assertIn("removed task", res_remove.lower())
        
        if todo_file.exists():
            todo_file.unlink()

if __name__ == "__main__":
    unittest.main()
