from __future__ import annotations

import json
from typing import Protocol

from Service.dialogue.json_parser import parse_json_object_response
from Service.memory.rules import sanitize_memory_key


class MemoryMaintenanceRepository(Protocol):
    def get_memory_snapshot(self, limit: int = 80) -> dict[str, object]:
        ...

    def upsert_user_fact(self, key: str, value: str, confidence: float = 1.0) -> None:
        ...

    def add_episodic_milestone(self, event_type: str, event_description: str) -> None:
        ...


class MemoryMaintenanceClient(Protocol):
    def chat(self, model: str, system_prompt: str, user_prompt: str) -> str:
        ...


MAINTENANCE_SYSTEM_PROMPT = (
    "You are Elaina's memory librarian. Audit the SQLite memory snapshot for an AI companion.\n"
    "Find duplicate, stale, low-value, or overly transient memories. Preserve meaningful relationship history.\n"
    "Return only a strict JSON object. Do not write markdown."
)


def run_memory_maintenance(
    *,
    repo: MemoryMaintenanceRepository,
    client: MemoryMaintenanceClient,
    model: str,
    apply_safe_updates: bool = True,
) -> dict[str, object]:
    snapshot = repo.get_memory_snapshot(limit=80)
    response_raw = client.chat(
        model=model,
        system_prompt=MAINTENANCE_SYSTEM_PROMPT,
        user_prompt=build_memory_maintenance_prompt(snapshot),
    )

    data = parse_json_object_response(response_raw)
    data["applied"] = apply_memory_maintenance_updates(
        repo,
        data,
        apply_safe_updates=apply_safe_updates,
    )
    return data


def build_memory_maintenance_prompt(snapshot: dict[str, object]) -> str:
    return f"""
Memory snapshot JSON:
{json.dumps(snapshot, ensure_ascii=False, default=str)}

Return this exact JSON shape:
{{
  "summary": "short Chinese maintenance report",
  "suggested_cleanup": [
    {{"area": "dialogue_history|user_facts|episodic_milestones|world_book_custom", "keyword": "keyword or exact key", "reason": "why"}}
  ],
  "facts_to_upsert": [
    {{"key": "snake_case_key", "value": "stable fact", "confidence": 0.0}}
  ],
  "milestones_to_add": [
    {{"event_type": "memory_maintenance", "event_description": "important relationship summary"}}
  ]
}}
Rules:
- facts_to_upsert must contain only stable, high-confidence facts already supported by the snapshot.
- milestones_to_add must contain only genuinely important long-term summaries.
- suggested_cleanup can include deletion candidates, but do not assume they will be deleted automatically.
- Keep the result concise.
"""


def apply_memory_maintenance_updates(
    repo: MemoryMaintenanceRepository,
    data: dict[str, object],
    *,
    apply_safe_updates: bool,
) -> dict[str, int]:
    applied = {"facts": 0, "milestones": 0}
    if not apply_safe_updates:
        return applied

    for fact in data.get("facts_to_upsert", [])[:10]:
        key = str(fact.get("key", "")).strip()
        value = str(fact.get("value", "")).strip()
        confidence = float(fact.get("confidence", 0.9))
        sanitized_key = sanitize_memory_key(key)
        if sanitized_key and value and confidence >= 0.75:
            repo.upsert_user_fact(sanitized_key, value, confidence)
            applied["facts"] += 1

    for milestone in data.get("milestones_to_add", [])[:5]:
        event_type = str(milestone.get("event_type", "memory_maintenance")).strip()
        event_type = event_type or "memory_maintenance"
        description = str(milestone.get("event_description", "")).strip()
        if description:
            repo.add_episodic_milestone(event_type, description)
            applied["milestones"] += 1

    return applied
