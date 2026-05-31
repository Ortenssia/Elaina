from __future__ import annotations

from dataclasses import dataclass
from typing import Any, Protocol

from Service.memory.models import CharacterState
from Service.dialogue.json_parser import parse_json_object_response
from Service.memory.rules import (
    ALLOWED_MOODS,
    classify_intimacy_level,
    clamp_intimacy_score,
    sanitize_memory_key,
)


class MemoryConsolidationRepository(Protocol):
    def get_character_state(self, key: str) -> CharacterState | None:
        ...

    def add_dialogue_turn(
        self, sender: str, zh_text: str, ja_text: str = "", mood_state: str = "", session_id: str = "default"
    ) -> None:
        ...

    def set_character_state(self, key: str, val_text: str = "", val_num: float = 0.0) -> None:
        ...

    def upsert_user_fact(self, key: str, value: str, confidence: float = 1.0) -> None:
        ...

    def add_episodic_milestone(self, event_type: str, event_description: str) -> None:
        ...


class MemoryConsolidationClient(Protocol):
    def chat(self, model: str, system_prompt: str, user_prompt: str) -> str:
        ...


@dataclass
class MemoryConsolidationResult:
    mood: str
    intimacy: float
    intimacy_level: str
    facts_count: int
    new_lore: object | None = None


CONSOLIDATION_SYSTEM_PROMPT = (
    "You are the memory consolidation assistant for Elaina, an AI companion.\n"
    "Your task is to analyze the latest dialogue exchange between the User and Elaina, "
    "and output a single, strictly valid JSON object containing updates for user facts, "
    "intimacy level adjustments, Elaina's immediate emotional mood, and potential new lore concepts.\n"
    "Do not write any other text or explanation. Only output a valid JSON object."
)


def consolidate_memory_exchange(
    *,
    repo: MemoryConsolidationRepository,
    client: MemoryConsolidationClient,
    model: str,
    user_input: str,
    ja_text: str,
    zh_text: str,
    session_id: str = "default",
) -> MemoryConsolidationResult:
    current_mood = _current_mood(repo)
    repo.add_dialogue_turn("user", user_input, "", current_mood, session_id=session_id)
    repo.add_dialogue_turn("elaina", zh_text, ja_text, current_mood, session_id=session_id)

    current_intimacy = _current_intimacy(repo)
    user_prompt = build_consolidation_user_prompt(
        user_input=user_input,
        ja_text=ja_text,
        zh_text=zh_text,
        current_intimacy=current_intimacy,
        current_mood=current_mood,
    )
    response_raw = client.chat(
        model=model,
        system_prompt=CONSOLIDATION_SYSTEM_PROMPT,
        user_prompt=user_prompt,
    )
    data = parse_json_object_response(response_raw)
    return apply_memory_consolidation_data(repo, data, current_intimacy)


def build_consolidation_user_prompt(
    *,
    user_input: str,
    ja_text: str,
    zh_text: str,
    current_intimacy: float,
    current_mood: str,
) -> str:
    return f"""
Latest Exchange:
User: {user_input}
Elaina: {zh_text} (JA: {ja_text})

Current State:
- Intimacy Score: {current_intimacy}/100
- Mood: {current_mood}

Analyze the exchange and output a JSON object with:
1. "facts": A list of new, high-confidence facts about the user that were explicitly stated.
   Each fact must have a "key" (snake_case, e.g. "user_major", "favorite_drink"), "value" (string, e.g. "computer science", "iced latte"), and "confidence" (float 0.0 to 1.0).
   Only capture persistent facts about the user (e.g. name, job, likes, projects, habits). Do not include transient states. Return an empty list [] if no new facts were stated.
2. "intimacy_delta": An integer between -5 and +5 reflecting how this exchange affects their relationship.
   - Positive (+1 to +5): If the user was warm, complimented Elaina, shared nice details, or expressed high trust.
   - Negative (-1 to -5): If the user was rude, abusive, extremely toxic, or offensive.
   - Zero (0): Standard questions, technical coding tasks, or neutral banter.
3. "mood": Elaina's new emotional state based on this exchange and her anime persona.
   - Choices: "Happy", "Teasing", "Sulking", "Proud", "Normal".
   - "Happy" / "Teasing" for playful banter or praise. "Proud" if user praised her elegance/achievements. "Sulking" if user was toxic/annoying. "Normal" for neutral conversation.
4. "milestone": (Optional string) A short sentence description if a major milestone was reached (e.g. "User stayed up past 2 AM coding with Elaina", "User gave Elaina a heartfelt compliment"). Otherwise, null.
5. "new_lore": (Optional object) If a new specific noun, terminology, background concept, proper name, or custom setting was introduced or discussed in detail (either by user or Elaina), output a lore object to save it. Otherwise, null.
   The lore object must contain:
   - "key": (string) 1-3 comma-separated trigger keywords (e.g. "Antigravity,反重力").
   - "value": (string) A concise, descriptive definition or background summary of this term (1-2 sentences).

Output format must be ONLY the raw JSON object.
Example:
{{
  "facts": [{{"key": "favorite_drink", "value": "espresso", "confidence": 0.9}}],
  "intimacy_delta": 1,
  "mood": "Happy",
  "milestone": null,
  "new_lore": {{
    "key": "SeeThrough,透视镜",
    "value": "SeeThrough是一个支持Live2D透明背景渲染的桌面宠物开发框架"
  }}
}}
"""


def apply_memory_consolidation_data(
    repo: MemoryConsolidationRepository,
    data: dict[str, Any],
    current_intimacy: float,
) -> MemoryConsolidationResult:
    delta = int(data.get("intimacy_delta", 0))
    new_intimacy = clamp_intimacy_score(current_intimacy + delta)
    level_desc = classify_intimacy_level(new_intimacy)
    repo.set_character_state("intimacy", val_text=level_desc, val_num=float(new_intimacy))

    new_mood = str(data.get("mood", "Normal"))
    if new_mood in ALLOWED_MOODS:
        repo.set_character_state("mood", val_text=new_mood, val_num=0.0)

    facts = data.get("facts", [])
    for fact in facts:
        key = fact.get("key")
        value = fact.get("value")
        confidence = float(fact.get("confidence", 1.0))
        if key and value:
            sanitized_key = sanitize_memory_key(key)
            if sanitized_key:
                repo.upsert_user_fact(sanitized_key, str(value), confidence)

    milestone = data.get("milestone")
    if milestone:
        repo.add_episodic_milestone("user_interaction", str(milestone))

    return MemoryConsolidationResult(
        mood=new_mood,
        intimacy=new_intimacy,
        intimacy_level=level_desc,
        facts_count=len(facts),
        new_lore=data.get("new_lore"),
    )


def _current_mood(repo: MemoryConsolidationRepository) -> str:
    mood_state = repo.get_character_state("mood")
    return mood_state.val_text if mood_state else "Normal"


def _current_intimacy(repo: MemoryConsolidationRepository) -> float:
    intimacy_state = repo.get_character_state("intimacy")
    return intimacy_state.val_num if intimacy_state else 20.0
