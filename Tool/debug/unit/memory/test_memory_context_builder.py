from Service.memory.models import CharacterState, DialogueTurn, LoreEntry, UserFact
from Service.memory.context_builder import build_memory_context


class FakeMemoryRepo:
    def __init__(self):
        self.short_term = [
            DialogueTurn(sender="user", zh_text="短期重复内容"),
            DialogueTurn(sender="elaina", zh_text="刚才回答"),
        ]
        self.relevant = [
            DialogueTurn(sender="user", zh_text="短期重复内容"),
            DialogueTurn(sender="user", zh_text="长期相关内容"),
        ]
        self.facts = [UserFact(key="favorite_drink", value="coffee")]
        self.states = {"mood": CharacterState(key="mood", val_text="Teasing")}
        self.lore = [LoreEntry(key="和平国", value="虚构国家")]
        self.searched_queries = []
        self.lore_queries = []

    def get_recent_dialogue_turns(self, limit=12, session_id="default"):
        return self.short_term[:limit]

    def search_dialogue_history(self, query, limit=5, session_id="default"):
        self.searched_queries.append((query, limit))
        return self.relevant[:limit]

    def get_all_user_facts(self):
        return self.facts

    def get_all_character_states(self):
        return self.states

    def query_lore_entries(self, query):
        self.lore_queries.append(query)
        return self.lore


def test_build_memory_context_deduplicates_relevant_history_and_injects_lore():
    repo = FakeMemoryRepo()

    context = build_memory_context(repo, "和平国")

    assert context.short_term_history == repo.short_term
    assert context.relevant_history == [repo.relevant[1]]
    assert context.user_facts == repo.facts
    assert context.character_states == repo.states
    assert context.lore_entries == repo.lore
    assert repo.searched_queries == [("和平国", 4)]
    assert repo.lore_queries == ["和平国"]


def test_build_memory_context_skips_searches_for_blank_query():
    repo = FakeMemoryRepo()

    context = build_memory_context(repo, "   ")

    assert context.relevant_history == []
    assert context.lore_entries == []
    assert repo.searched_queries == []
    assert repo.lore_queries == []
