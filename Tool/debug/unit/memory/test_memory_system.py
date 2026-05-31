from __future__ import annotations

import tempfile
from pathlib import Path
import pytest
from datetime import datetime, timedelta

from Service.memory.models import DialogueTurn, UserFact, CharacterState
from Database.sqlite_memory import SQLiteMemoryRepository
from Service.memory.service import MemoryService
from Loader.config_loader import RuntimeConfig, ProviderConfig, ModelRoute


@pytest.fixture
def temp_db_path():
    """Create a temporary file path for the SQLite database."""
    with tempfile.TemporaryDirectory() as tmpdir:
        yield Path(tmpdir) / "test_memory.db"


def test_sqlite_memory_repo_init(temp_db_path):
    """Test database schema initialization and trigger synchronization."""
    repo = SQLiteMemoryRepository(temp_db_path)
    assert temp_db_path.exists()

    # Verify initial states exist
    intimacy = repo.get_character_state("intimacy")
    assert intimacy is not None
    assert intimacy.val_num == 20.0
    assert intimacy.val_text == "polite"

    mood = repo.get_character_state("mood")
    assert mood is not None
    assert mood.val_text == "Normal"


def test_sqlite_memory_dialogue_and_fts_sync(temp_db_path):
    """Test dialogue insertion and automatic FTS5 full-text indexing synchronization."""
    repo = SQLiteMemoryRepository(temp_db_path)

    # Insert dialogue turn
    repo.add_dialogue_turn(
        sender="user",
        zh_text="其实我最喜欢喝冰美式咖啡",
        ja_text="実は私はアイスアメリカーノが一番好きです",
        mood_state="Normal"
    )

    # Insert another turn
    repo.add_dialogue_turn(
        sender="elaina",
        zh_text="是吗？冰美式咖啡可是一如既往的苦涩呢。",
        ja_text="そうですか？アイスアメリカーノは相変わらず苦いですね。",
        mood_state="Teasing"
    )

    # Assert sliding window chronological retrieval
    recent = repo.get_recent_dialogue_turns(limit=2)
    assert len(recent) == 2
    assert recent[0].sender == "user"
    assert recent[0].zh_text == "其实我最喜欢喝冰美式咖啡"
    assert recent[1].sender == "elaina"
    assert recent[1].mood_state == "Teasing"

    # Assert FTS5 virtual table trigger automatically indexed the content
    # Let's search for "冰美式" (iced Americano)
    search_results = repo.search_dialogue_history("冰美式", limit=5)
    assert len(search_results) >= 1
    assert any("冰美式咖啡" in turn.zh_text for turn in search_results)

    # Assert fallback search via LIKE also works if we search a specific term
    search_results_fallback = repo.search_dialogue_history("苦涩", limit=5)
    assert len(search_results_fallback) >= 1
    assert any("苦涩" in turn.zh_text for turn in search_results_fallback)


def test_sqlite_memory_user_facts_eav(temp_db_path):
    """Test structured user facts upsert, retrieval and key sanitization."""
    repo = SQLiteMemoryRepository(temp_db_path)

    # Insert facts
    repo.upsert_user_fact("favorite_drink", "iced latte", 0.95)
    repo.upsert_user_fact("user_major", "computer science", 0.90)

    # Upsert to overwrite
    repo.upsert_user_fact("favorite_drink", "iced americano", 0.99)

    # Fetch all
    facts = repo.get_all_user_facts()
    assert len(facts) == 2

    # Map keys
    facts_map = {f.key: f.value for f in facts}
    assert facts_map["favorite_drink"] == "iced americano"
    assert facts_map["user_major"] == "computer science"


def test_sqlite_memory_clear_selected_areas(temp_db_path):
    """Test safe cleanup for dialogue, facts, milestones, state, and generated lore."""
    repo = SQLiteMemoryRepository(temp_db_path)
    repo.add_dialogue_turn("user", "请记住我喜欢热可可", "")
    repo.upsert_user_fact("favorite_drink", "hot cocoa", 0.95)
    repo.add_episodic_milestone("first_gift", "Traveler gave Elaina a bookmark.")
    repo.set_character_state("intimacy", "friendly", 66.0)
    repo.add_lore_entry("自动设定", "这是一次自动提取的设定", source="ai_extracted")

    counts = repo.get_memory_counts()
    assert counts["dialogue_history"] == 1
    assert counts["user_facts"] == 1
    assert counts["episodic_milestones"] == 1
    assert counts["world_book_custom"] == 1

    affected = repo.clear_memory(
        dialogue_history=True,
        user_facts=True,
        episodic_milestones=True,
        reset_character_state=True,
        custom_lore=True,
    )

    assert affected["dialogue_history"] == 1
    assert affected["user_facts"] == 1
    assert affected["episodic_milestones"] == 1
    assert affected["world_book_custom"] == 1
    assert repo.get_recent_dialogue_turns() == []
    assert repo.get_all_user_facts() == []
    assert repo.get_recent_milestones() == []
    assert repo.get_character_state("intimacy").val_num == 20.0
    assert repo.get_character_state("mood").val_text == "Normal"
    assert all(entry.key != "自动设定" for entry in repo.get_all_lore_entries())


def test_sqlite_memory_clear_by_time_range_and_keyword(temp_db_path):
    """Test conditional cleanup by time range and keyword across memory tables."""
    repo = SQLiteMemoryRepository(temp_db_path)
    repo.add_dialogue_turn("user", "我正在做星图项目", "")
    repo.upsert_user_fact("current_project", "星图项目", 0.95)
    repo.add_episodic_milestone("project", "用户和伊蕾娜讨论了星图项目")
    repo.add_lore_entry("星图项目", "一个用于测试关键词清理的项目", source="ai_extracted")

    affected_keyword = repo.clear_memory_by_keyword("星图项目")
    assert affected_keyword["dialogue_history"] == 1
    assert affected_keyword["user_facts"] == 1
    assert affected_keyword["episodic_milestones"] == 1
    assert affected_keyword["world_book_custom"] == 1

    repo.add_dialogue_turn("user", "这条记录会被时间段清理", "")
    repo.upsert_user_fact("temporary_note", "time range cleanup", 0.9)
    repo.add_episodic_milestone("temporary", "time range cleanup milestone")
    repo.add_lore_entry("临时设定", "time range cleanup lore", source="ai_extracted")

    affected_time = repo.clear_memory_by_time_range(
        datetime.now() - timedelta(days=2),
        datetime.now() + timedelta(days=2),
    )
    assert affected_time["dialogue_history"] == 1
    assert affected_time["user_facts"] == 1
    assert affected_time["episodic_milestones"] == 1
    assert affected_time["world_book_custom"] == 1


def test_sqlite_character_state_and_milestones(temp_db_path):
    """Test dynamic states, boundary clamps, and relationship milestones."""
    repo = SQLiteMemoryRepository(temp_db_path)

    # Update intimacy state
    repo.set_character_state("intimacy", val_text="friendly", val_num=65.5)
    state = repo.get_character_state("intimacy")
    assert state.val_num == 65.5
    assert state.val_text == "friendly"

    # Add milestone
    repo.add_episodic_milestone("first_meeting", "Traveler met Elaina in a cozy room.")
    milestones = repo.get_recent_milestones(limit=5)
    assert len(milestones) == 1
    assert milestones[0]["event_type"] == "first_meeting"
    assert "Traveler met Elaina" in milestones[0]["event_description"]


def test_memory_service_context_compilation(temp_db_path, monkeypatch):
    """Test compiling hybrid MemoryContext for LLM dynamic prompt injection."""
    # Stub RuntimeConfig
    config = RuntimeConfig(
        reason_primary=ModelRoute(provider="mock_provider", model="gpt-4"),
        reason_backup=ModelRoute(provider="mock_provider", model="gpt-4"),
        vision_primary=ModelRoute(provider="mock_provider", model="gpt-4"),
        asr_primary=ModelRoute(provider="mock_provider", model="gpt-4"),
        tts_primary=ModelRoute(provider="mock_provider", model="gpt-4"),
        providers={
            "mock_provider": ProviderConfig(
                base_url="https://api.openai.com/v1",
                api_key="mock_key",
                timeout_seconds=30,
                max_tokens=2048,
                temperature=0.7
            )
        }
    )

    # Mock _get_root_dir inside memory_service to return directory of temp_db
    monkeypatch.setattr("Service.memory.service._get_root_dir", lambda: temp_db_path.parent)

    # Ensure SQLiteMemoryRepository gets initialized at mock location
    # Note: We need to override the repo inside the MemoryService instance
    service = MemoryService(config)
    service.repo = SQLiteMemoryRepository(temp_db_path)

    # Add seed data
    service.repo.add_dialogue_turn("user", "Hello Elaina", "ハローイレイナ")
    service.repo.upsert_user_fact("user_name", "Traveler")
    service.repo.set_character_state("intimacy", "normal", 30.0)

    # Retrieve context
    ctx = service.get_memory_context("Hello")
    
    assert len(ctx.short_term_history) == 1
    assert ctx.short_term_history[0].zh_text == "Hello Elaina"
    
    facts_map = {f.key: f.value for f in ctx.user_facts}
    assert facts_map["user_name"] == "Traveler"
    
    intimacy_state = ctx.character_states.get("intimacy")
    assert intimacy_state is not None
    assert intimacy_state.val_num == 30.0


def test_sqlite_memory_world_book(temp_db_path):
    """Test World Book (Lorebook) CRUD operations and keyword search."""
    repo = SQLiteMemoryRepository(temp_db_path)
    
    # Check default seeded entries (should have 4 seeded entries)
    seeded = repo.get_all_lore_entries()
    assert len(seeded) == 4
    seeded_keys = {entry.key for entry in seeded}
    assert "灰之魔女,伊蕾娜" in seeded_keys
    
    # Add a custom entry
    repo.add_lore_entry(
        key="和平国,平民国",
        value="和平国是一个表面崇尚和平实则暗藏危机的国度",
        is_active=True
    )
    
    entries = repo.get_all_lore_entries()
    assert len(entries) == 5
    
    # Test keyword query matching (case-insensitive substring)
    matched = repo.query_lore_entries("我想了解一下和平国的风土人情")
    assert len(matched) == 1
    assert matched[0].key == "和平国,平民国"
    assert "表面崇尚和平" in matched[0].value
    
    # Test case-insensitivity and comma separation
    matched_2 = repo.query_lore_entries("那个关于伊蕾娜和灰之魔女的传闻是什么？")
    # Should match "灰之魔女,伊蕾娜"
    assert len(matched_2) == 1
    assert "灰之魔女" in matched_2[0].value
    
    # Test active flag filtering
    repo.add_lore_entry(
        key="测试禁用",
        value="这个是不活跃的设定",
        is_active=False
    )
    matched_inactive = repo.query_lore_entries("这里有测试禁用的内容吗？")
    assert len(matched_inactive) == 0
    
    # Test delete
    repo.delete_lore_entry("测试禁用")
    all_entries = repo.get_all_lore_entries()
    assert not any(entry.key == "测试禁用" for entry in all_entries)


def test_memory_service_world_book_injection(temp_db_path, monkeypatch):
    """Test that memory service properly incorporates retrieved lore items into context."""
    # Stub RuntimeConfig
    config = RuntimeConfig(
        reason_primary=ModelRoute(provider="mock_provider", model="gpt-4"),
        reason_backup=ModelRoute(provider="mock_provider", model="gpt-4"),
        vision_primary=ModelRoute(provider="mock_provider", model="gpt-4"),
        asr_primary=ModelRoute(provider="mock_provider", model="gpt-4"),
        tts_primary=ModelRoute(provider="mock_provider", model="gpt-4"),
        providers={
            "mock_provider": ProviderConfig(
                base_url="https://api.openai.com/v1",
                api_key="mock_key",
                timeout_seconds=30,
                max_tokens=2048,
                temperature=0.7
            )
        }
    )

    # Mock _get_root_dir inside memory_service to return directory of temp_db
    monkeypatch.setattr("Service.memory.service._get_root_dir", lambda: temp_db_path.parent)

    service = MemoryService(config)
    service.repo = SQLiteMemoryRepository(temp_db_path)

    # Insert a specific world book entry
    service.repo.add_lore_entry("和平国", "和平国是个遵守和平条约的虚构国家")

    # Ask a question containing the trigger word
    ctx = service.get_memory_context("请告诉我关于和平国的故事")
    
    assert len(ctx.lore_entries) == 1
    assert ctx.lore_entries[0].key == "和平国"
    assert ctx.lore_entries[0].value == "和平国是个遵守和平条约的虚构国家"


def test_world_book_ai_generator(temp_db_path, monkeypatch):
    """Test AI-powered world book seed expansion and wiki extraction with stubbed API calls."""
    # Stub RuntimeConfig
    config = RuntimeConfig(
        reason_primary=ModelRoute(provider="mock_provider", model="gpt-4"),
        reason_backup=ModelRoute(provider="mock_provider", model="gpt-4"),
        vision_primary=ModelRoute(provider="mock_provider", model="gpt-4"),
        asr_primary=ModelRoute(provider="mock_provider", model="gpt-4"),
        tts_primary=ModelRoute(provider="mock_provider", model="gpt-4"),
        providers={
            "mock_provider": ProviderConfig(
                base_url="https://api.openai.com/v1",
                api_key="mock_key",
                timeout_seconds=30,
                max_tokens=2048,
                temperature=0.7
            )
        }
    )

    # Mock _get_root_dir inside memory_service to return directory of temp_db
    monkeypatch.setattr("Service.memory.service._get_root_dir", lambda: temp_db_path.parent)

    service = MemoryService(config)
    service.repo = SQLiteMemoryRepository(temp_db_path)

    # Mock OpenAICompatClient's chat method
    mock_chat_responses = []
    
    class MockClient:
        def __init__(self, **kwargs):
            pass
        def chat(self, model, system_prompt, user_prompt):
            return mock_chat_responses.pop(0)

    # Monkeypatch the client dictionary
    monkeypatch.setitem(service.clients, "mock_provider", MockClient())

    # 1. Test Seed Expansion
    mock_chat_responses.append('{"keywords": "飞天扫帚,扫帚", "lore": "扫帚是魔女用来在天空中飞行的经典魔法工具。"}')
    res_seed = service.generate_lore_from_seed("飞天扫帚")
    assert res_seed is not None
    assert res_seed["keywords"] == "飞天扫帚,扫帚"
    assert "扫帚是魔女用来" in res_seed["lore"]

    # 2. Test Wiki Extraction
    mock_chat_responses.append('{"keywords": "贤者之石,炼金术", "lore": "贤者之石是炼金术的终极结晶，能将普通金属变为黄金。"}')
    res_wiki = service.extract_lore_from_text("贤者之石是炼金术最神秘和伟大的造物，据说能够把贱金属转化为黄金，是炼金术士们毕生追求的目标。")
    assert res_wiki is not None
    assert res_wiki["keywords"] == "贤者之石,炼金术"
    assert "贤者之石是炼金术的终极结晶" in res_wiki["lore"]


def test_memory_service_ai_maintenance_applies_safe_updates(temp_db_path, monkeypatch):
    """Test AI memory maintenance applies additive safe updates only."""
    config = RuntimeConfig(
        reason_primary=ModelRoute(provider="mock_provider", model="gpt-4"),
        reason_backup=ModelRoute(provider="mock_provider", model="gpt-4"),
        vision_primary=ModelRoute(provider="mock_provider", model="gpt-4"),
        asr_primary=ModelRoute(provider="mock_provider", model="gpt-4"),
        tts_primary=ModelRoute(provider="mock_provider", model="gpt-4"),
        providers={
            "mock_provider": ProviderConfig(
                base_url="https://api.openai.com/v1",
                api_key="mock_key",
                timeout_seconds=30,
                max_tokens=2048,
                temperature=0.7
            )
        }
    )

    monkeypatch.setattr("Service.memory.service._get_root_dir", lambda: temp_db_path.parent)
    service = MemoryService(config)
    service.repo = SQLiteMemoryRepository(temp_db_path)
    service.repo.add_dialogue_turn("user", "我喜欢夜间写代码", "")

    class MockClient:
        def chat(self, model, system_prompt, user_prompt):
            return """{
              "summary": "记忆健康，补充一条稳定偏好。",
              "suggested_cleanup": [{"area": "dialogue_history", "keyword": "临时", "reason": "临时内容"}],
              "facts_to_upsert": [{"key": "preferred_work_time", "value": "night coding", "confidence": 0.92}],
              "milestones_to_add": [{"event_type": "memory_maintenance", "event_description": "用户倾向在夜间写代码。"}]
            }"""

    monkeypatch.setitem(service.clients, "mock_provider", MockClient())
    result = service.run_ai_maintenance(apply_safe_updates=True)

    assert result["applied"]["facts"] == 1
    assert result["applied"]["milestones"] == 1
    facts_map = {f.key: f.value for f in service.repo.get_all_user_facts()}
    assert facts_map["preferred_work_time"] == "night coding"
    assert service.repo.get_recent_milestones(limit=1)[0]["event_type"] == "memory_maintenance"
