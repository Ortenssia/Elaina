from __future__ import annotations

from dataclasses import dataclass, field
from datetime import datetime


@dataclass
class DialogueTurn:
    sender: str  # 'user' or 'elaina'
    zh_text: str
    ja_text: str = ""
    timestamp: datetime = field(default_factory=datetime.now)
    mood_state: str = ""


@dataclass
class UserFact:
    key: str
    value: str
    confidence: float = 1.0
    updated_at: datetime = field(default_factory=datetime.now)


@dataclass
class LoreEntry:
    key: str  # Trigger keywords (comma-separated, e.g. "魔法师,魔女,魔法")
    value: str  # Lore content description
    is_active: bool = True
    source: str = "manual"
    secondary_keys: str = ""
    priority: int = 100



@dataclass
class CharacterState:
    key: str
    val_text: str = ""
    val_num: float = 0.0
    updated_at: datetime = field(default_factory=datetime.now)


@dataclass
class MemoryContext:
    short_term_history: list[DialogueTurn] = field(default_factory=list)
    user_facts: list[UserFact] = field(default_factory=list)
    character_states: dict[str, CharacterState] = field(default_factory=dict)
    relevant_history: list[DialogueTurn] = field(default_factory=list)
    lore_entries: list[LoreEntry] = field(default_factory=list)
