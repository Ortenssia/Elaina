from Service.memory.maintenance import (
    apply_memory_maintenance_updates,
    build_memory_maintenance_prompt,
    run_memory_maintenance,
)


class FakeRepo:
    def __init__(self):
        self.snapshot = {"dialogue_history": [{"zh_text": "我喜欢夜间写代码"}]}
        self.facts = []
        self.milestones = []

    def get_memory_snapshot(self, limit=80):
        return self.snapshot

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


def test_run_memory_maintenance_applies_safe_updates():
    repo = FakeRepo()
    client = FakeClient(
        """{
          "summary": "补充稳定偏好。",
          "suggested_cleanup": [],
          "facts_to_upsert": [{"key": "Preferred Work Time", "value": "night", "confidence": 0.9}],
          "milestones_to_add": [{"event_type": "", "event_description": "用户喜欢夜间写代码。"}]
        }"""
    )

    result = run_memory_maintenance(repo=repo, client=client, model="reason")

    assert result["applied"] == {"facts": 1, "milestones": 1}
    assert repo.facts == [("preferred_work_time", "night", 0.9)]
    assert repo.milestones == [("memory_maintenance", "用户喜欢夜间写代码。")]
    assert client.calls[0][0] == "reason"


def test_apply_memory_maintenance_updates_can_skip_writes():
    repo = FakeRepo()
    applied = apply_memory_maintenance_updates(
        repo,
        {
            "facts_to_upsert": [{"key": "x", "value": "y", "confidence": 1.0}],
            "milestones_to_add": [{"event_description": "z"}],
        },
        apply_safe_updates=False,
    )

    assert applied == {"facts": 0, "milestones": 0}
    assert repo.facts == []
    assert repo.milestones == []


def test_build_memory_maintenance_prompt_includes_snapshot():
    prompt = build_memory_maintenance_prompt({"user_facts": [{"key": "name"}]})

    assert "Memory snapshot JSON" in prompt
    assert "user_facts" in prompt
    assert "suggested_cleanup" in prompt
