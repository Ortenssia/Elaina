from __future__ import annotations

import os
from pathlib import Path


def load_dotenv(dotenv_path: Path) -> None:
    if not dotenv_path.exists():
        return
    for line in dotenv_path.read_text(encoding="utf-8").splitlines():
        item = line.strip()
        if not item or item.startswith("#") or "=" not in item:
            continue
        key, value = item.split("=", 1)
        key = key.strip()
        value = value.strip().strip('"').strip("'")
        if not key:
            continue
        current = os.environ.get(key)
        if current is None or not str(current).strip():
            os.environ[key] = value

def save_dotenv(dotenv_path: Path, updates: dict[str, str]) -> None:
    """Updates or adds keys to .env file preserving comments and formatting."""
    lines = []
    if dotenv_path.exists():
        lines = dotenv_path.read_text(encoding="utf-8").splitlines()
        
    new_lines = []
    updated_keys = set()
    
    for line in lines:
        stripped = line.strip()
        if not stripped or stripped.startswith("#") or "=" not in stripped:
            new_lines.append(line)
            continue
            
        key, _ = line.split("=", 1)
        key = key.strip()
        
        if key in updates:
            new_lines.append(f'{key}="{updates[key]}"')
            updated_keys.add(key)
        else:
            new_lines.append(line)
            
    # Add new keys
    for key, value in updates.items():
        if key not in updated_keys:
            new_lines.append(f'{key}="{value}"')
            
    # Also update current env
    for key, value in updates.items():
        os.environ[key] = value
            
    dotenv_path.write_text("\n".join(new_lines) + "\n", encoding="utf-8")
