from __future__ import annotations

import re


ALLOWED_MOODS = {"Happy", "Teasing", "Sulking", "Proud", "Normal"}


def clamp_intimacy_score(value: float) -> float:
    return max(0.0, min(100.0, float(value)))


def classify_intimacy_level(score: float) -> str:
    score = clamp_intimacy_score(score)
    if score <= 15.0:
        return "polite_cold"
    if score <= 50.0:
        return "normal"
    if score <= 85.0:
        return "friendly"
    return "cherished"


def sanitize_memory_key(raw_key: object) -> str:
    return re.sub(
        r"[^a-z0-9_]",
        "",
        str(raw_key).lower().strip().replace(" ", "_").replace("-", "_"),
    )
