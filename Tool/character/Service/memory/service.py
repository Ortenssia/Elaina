from __future__ import annotations

import threading
from pathlib import Path

from Loader.config_loader import RuntimeConfig
from Loader.runtime_paths import get_project_root
from Service.providers.client_factory import build_openai_compat_clients
from Database.sqlite_memory import SQLiteMemoryRepository
from Service.memory.consolidator import consolidate_memory_exchange
from Service.memory.context_builder import build_memory_context
from Service.memory.lore_builder import (
    extract_lore_from_text as extract_lore_entry_from_text,
    generate_lore_from_seed as generate_lore_entry_from_seed,
)
from Service.memory.maintenance import run_memory_maintenance


def _get_root_dir() -> Path:
    return get_project_root()


class MemoryService:
    """Orchestrates short-term dialogue context, SQLite FTS5 semantic search, and dynamic character status."""

    def __init__(self, config: RuntimeConfig) -> None:
        self.config = config
        db_path = _get_root_dir() / "Characters" / "Elaina" / "Background" / "Elaina_Memory.db"
        if not db_path.exists():
            db_path = _get_root_dir() / "Characters" / "Elaina" / "Elaina_Memory.db"
        if not db_path.exists():
            db_path = _get_root_dir() / "Config" / "elaina_memory.db"
        self.repo = SQLiteMemoryRepository(db_path)

        self.clients = build_openai_compat_clients(config)

    def get_memory_context(self, user_query: str):
        """Fetch all layers of memory to be injected into Elaina's prompt context, sandboxed by session_id."""
        session_id = getattr(self.config.companion, "session_id", "default")
        return build_memory_context(self.repo, user_query, session_id=session_id)

    def consolidate_memory_async(self, user_input: str, ja_text: str, zh_text: str, on_consolidated_cb = None) -> None:
        """Spawn background daemon worker to process memory consolidation non-blockingly."""
        session_id = getattr(self.config.companion, "session_id", "default")
        t = threading.Thread(
            target=self._consolidate_memory_worker,
            args=(user_input, ja_text, zh_text, session_id, on_consolidated_cb),
            daemon=True
        )
        t.start()

    def _consolidate_memory_worker(self, user_input: str, ja_text: str, zh_text: str, session_id: str = "default", on_consolidated_cb = None) -> None:
        """Background extraction process: inserts dialog turns, updates intimacy and mood, and saves user facts."""
        try:
            route = self.config.reason_primary
            client = self.clients.get(route.provider)
            if not client:
                print(f"[Memory Consolidation] Error: Provider '{route.provider}' client not initialized.")
                return

            result = consolidate_memory_exchange(
                repo=self.repo,
                client=client,
                model=route.model,
                user_input=user_input,
                ja_text=ja_text,
                zh_text=zh_text,
                session_id=session_id,
            )

            print(
                "[Memory Consolidation] Success! "
                f"Intimacy={result.intimacy:.1f} ({result.intimacy_level}), "
                f"Mood={result.mood}, Facts={result.facts_count}, "
                f"NewLore={result.new_lore is not None}"
            )

            if on_consolidated_cb:
                try:
                    import inspect
                    sig = inspect.signature(on_consolidated_cb)
                    if len(sig.parameters) >= 3:
                        on_consolidated_cb(result.mood, result.intimacy, result.new_lore)
                    else:
                        on_consolidated_cb(result.mood, result.intimacy)
                except Exception as cb_err:
                    print(f"[Memory Consolidation] Callback error: {cb_err}")

        except Exception as e:
            print(f"[Memory Consolidation] Failed: {e}")

    def generate_lore_from_seed(self, seed_word: str) -> dict[str, str] | None:
        """Query LLM primary reasoner to expand a seed word into a World Book lore entry."""
        try:
            route = self.config.reason_primary
            client = self.clients.get(route.provider)
            if not client:
                return None

            return generate_lore_entry_from_seed(
                client=client,
                model=route.model,
                seed_word=seed_word,
            )
        except Exception as e:
            print(f"[Memory Service] Generate lore from seed failed: {e}")
            return None

    def extract_lore_from_text(self, raw_text: str) -> dict[str, str] | None:
        """Query LLM primary reasoner to parse long background text and extract a concise World Book entry."""
        try:
            route = self.config.reason_primary
            client = self.clients.get(route.provider)
            if not client:
                return None

            return extract_lore_entry_from_text(
                client=client,
                model=route.model,
                raw_text=raw_text,
            )
        except Exception as e:
            print(f"[Memory Service] Extract lore from text failed: {e}")
            return None

    def run_ai_maintenance(self, apply_safe_updates: bool = True) -> dict[str, object]:
        """Ask the primary model to audit memory and optionally apply safe additive updates.

        Deletions are intentionally returned as suggestions only. The UI keeps destructive
        cleanup under the user's explicit control.
        """
        route = self.config.reason_primary
        client = self.clients.get(route.provider)
        if not client:
            return {
                "summary": "AI 维护不可用：当前推理模型 provider 未初始化。",
                "applied": {"facts": 0, "milestones": 0},
                "suggested_cleanup": [],
            }

        try:
            return run_memory_maintenance(
                repo=self.repo,
                client=client,
                model=route.model,
                apply_safe_updates=apply_safe_updates,
            )
        except Exception as e:
            return {
                "summary": f"AI 维护失败: {e}",
                "applied": {"facts": 0, "milestones": 0},
                "suggested_cleanup": [],
            }
