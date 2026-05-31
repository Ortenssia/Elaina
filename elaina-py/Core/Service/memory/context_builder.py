from __future__ import annotations

from typing import Protocol

from Service.memory.models import CharacterState, DialogueTurn, LoreEntry, MemoryContext, UserFact


class MemoryContextRepository(Protocol):
    def get_recent_dialogue_turns(self, limit: int = 12, session_id: str = "default") -> list[DialogueTurn]:
        ...

    def search_dialogue_history(self, query: str, limit: int = 5, session_id: str = "default") -> list[DialogueTurn]:
        ...

    def get_all_user_facts(self) -> list[UserFact]:
        ...

    def get_all_character_states(self) -> dict[str, CharacterState]:
        ...

    def query_lore_entries(self, query: str) -> list[LoreEntry]:
        ...


def build_memory_context(repo: MemoryContextRepository, user_query: str, session_id: str = "default") -> MemoryContext:
    """Fetch all memory layers needed for prompt injection, sandboxed by session_id."""
    short_term_history = repo.get_recent_dialogue_turns(limit=12, session_id=session_id)
    relevant_history = _search_relevant_history(repo, user_query, short_term_history, session_id=session_id)
    lore_entries = repo.query_lore_entries(user_query) if user_query.strip() else []

    return MemoryContext(
        short_term_history=short_term_history,
        user_facts=repo.get_all_user_facts(),
        character_states=repo.get_all_character_states(),
        relevant_history=relevant_history,
        lore_entries=lore_entries,
    )


def _search_relevant_history(
    repo: MemoryContextRepository,
    user_query: str,
    short_term_history: list[DialogueTurn],
    session_id: str = "default"
) -> list[DialogueTurn]:
    if not user_query.strip():
        return []

    relevant_history = repo.search_dialogue_history(user_query, limit=4, session_id=session_id)
    short_term_texts = {turn.zh_text for turn in short_term_history}
    return [turn for turn in relevant_history if turn.zh_text not in short_term_texts]
