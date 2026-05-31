from Service.memory.models import CharacterState
from Service.memory.consolidator import (
    build_consolidation_user_prompt,
    consolidate_memory_exchange,
)


class FakeRepo:
    def __init__(self):
        self.states = {
            "mood": CharacterState(key="mood", val_text="Teasing"),
            "intimacy": CharacterState(key="intimacy", val_text="normal", val_num=50.0),
        }
        self.dialogue_turns = []
        self.state_updates = []
        self.facts = []
        self.milestones = []

    def get_character_state(self, key):
        return self.states.get(key)

    def add_dialogue_turn(self, sender, zh_text, ja_text="", mood_state="", session_id="default"):
        self.dialogue_turns.append((sender, zh_text, ja_text, mood_state))

    def set_character_state(self, key, val_text="", val_num=0.0):
        self.state_updates.append((key, val_text, val_num))
        self.states[key] = CharacterState(key=key, val_text=val_text, val_num=val_num)

    def upsert_user_fact(self, key, value, confidence=1.0):
        self.facts.append((key, value, confidence))

    def add_episodic_milestone(self, event_type, event_description):
        self.milestones.append((event_type, event_description))


class FakeClient:
    def __init__(self, response):
        self.response = response
        self.calls = []

    def chat(self, model, system_prompt, user_prompt):
        self.calls.append((model, system_prompt, user_prompt))
        return self.response


def test_build_consolidation_user_prompt_includes_exchange_and_state():
    prompt = build_consolidation_user_prompt(
        user_input="我喜欢咖啡",
        ja_text="コーヒーですね",
        zh_text="原来如此",
        current_intimacy=33.0,
        current_mood="Normal",
    )

    assert "User: 我喜欢咖啡" in prompt
    assert "Elaina: 原来如此 (JA: コーヒーですね)" in prompt
    assert "Intimacy Score: 33.0/100" in prompt
    assert "Mood: Normal" in prompt


def test_consolidate_memory_exchange_applies_model_updates():
    repo = FakeRepo()
    client = FakeClient(
        """```json
{
  "facts": [{"key": "Favorite Drink", "value": "coffee", "confidence": 0.9}],
  "intimacy_delta": 5,
  "mood": "Happy",
  "milestone": "User shared a stable preference.",
  "new_lore": {"key": "咖啡", "value": "用户喜欢咖啡。"}
}
```"""
    )

    result = consolidate_memory_exchange(
        repo=repo,
        client=client,
        model="reason",
        user_input="我喜欢咖啡",
        ja_text="コーヒーですね",
        zh_text="原来如此",
    )

    assert repo.dialogue_turns == [
        ("user", "我喜欢咖啡", "", "Teasing"),
        ("elaina", "原来如此", "コーヒーですね", "Teasing"),
    ]
    assert ("intimacy", "friendly", 55.0) in repo.state_updates
    assert ("mood", "Happy", 0.0) in repo.state_updates
    assert repo.facts == [("favorite_drink", "coffee", 0.9)]
    assert repo.milestones == [("user_interaction", "User shared a stable preference.")]
    assert result.mood == "Happy"
    assert result.intimacy == 55.0
    assert result.intimacy_level == "friendly"
    assert result.facts_count == 1
    assert result.new_lore == {"key": "咖啡", "value": "用户喜欢咖啡。"}
    assert client.calls[0][0] == "reason"
