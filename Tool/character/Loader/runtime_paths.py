from __future__ import annotations

import sys
from pathlib import Path


def get_project_root() -> Path:
    """Return the runtime project root for both source and packaged builds."""
    start = Path(sys.executable).parent if getattr(sys, "frozen", False) else Path(__file__).resolve().parent
    for candidate in (start, *start.parents):
        if (candidate / "Config").exists() and (candidate / "Characters").exists():
            return candidate
        if (candidate / "elaina-py").exists() and (candidate / "Config").exists():
            return candidate
    return start


def get_config_dir() -> Path:
    return get_project_root() / "Config"


def get_elaina_model_dir() -> Path:
    return get_project_root() / "Characters" / "Elaina"


def get_persona_path() -> Path:
    persona_path = get_elaina_model_dir() / "Persona" / "elaina.yaml"
    if persona_path.exists():
        return persona_path
    return get_config_dir() / "persona" / "elaina.yaml"


def get_memory_db_path() -> Path:
    db_path = get_elaina_model_dir() / "Background" / "Elaina_Memory.db"
    if db_path.exists():
        return db_path
    fallback = get_elaina_model_dir() / "Elaina_Memory.db"
    if fallback.exists():
        return fallback
    return get_config_dir() / "elaina_memory.db"
