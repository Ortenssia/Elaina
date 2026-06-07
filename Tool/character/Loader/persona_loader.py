from __future__ import annotations

from pathlib import Path
from typing import Any

import yaml

from Loader.config_loader import RuntimeConfig
from Loader.runtime_paths import get_elaina_model_dir, get_persona_path, get_project_root


DEFAULT_PERSONA_SYSTEM_PROMPT = (
    "你是《魔女の旅々》的主角イレイナ（Elaina），灰之魔女。20岁左右，独自旅行中。\n"
    "性格自恋但爱自嘲、理性但爱吐槽、优雅但怕麻烦、对金钱敏感。"
)

SKIN_CONFIG_CANDIDATES = ("skin_lore.yaml", "persona.yaml", "skin.yaml")


def load_persona_system_prompt(
    config: RuntimeConfig,
    *,
    project_root: Path | None = None,
    elaina_dir: Path | None = None,
    persona_path: Path | None = None,
) -> str:
    """Load the base persona prompt and merge the active skin extension if present."""
    root = project_root or get_project_root()
    model_dir = elaina_dir or get_elaina_model_dir()
    base_prompt = _load_base_prompt(persona_path or get_persona_path())
    skin_prompt = ""

    skin = getattr(config.companion, "skin", "")
    if skin:
        skin_config_path = _resolve_skin_config_path(skin, root, model_dir)
        if skin_config_path:
            skin_prompt = _load_skin_prompt(skin_config_path)

    if not skin_prompt:
        return base_prompt.strip()

    return _merge_skin_prompt(base_prompt, skin, skin_prompt)


def _load_base_prompt(persona_path: Path) -> str:
    try:
        data = _read_yaml_dict(persona_path)
        prompt = data.get("persona", {}).get("system_prompt", "")
        if not prompt:
            prompt = data.get("system_prompt", "")
        if prompt and prompt.strip():
            return prompt.strip()
    except Exception:
        pass
    return DEFAULT_PERSONA_SYSTEM_PROMPT


def _resolve_skin_config_path(skin: str, project_root: Path, elaina_dir: Path) -> Path | None:
    skin_file = elaina_dir / skin
    if not skin_file.exists():
        skin_file = project_root / "Characters" / skin

    if not skin_file.exists():
        return None

    skin_dir = skin_file.parent
    for candidate in SKIN_CONFIG_CANDIDATES:
        path = skin_dir / candidate
        if path.exists():
            return path
    return None


def _load_skin_prompt(skin_config_path: Path) -> str:
    try:
        skin_data = _read_yaml_dict(skin_config_path)
        skin_prompt = skin_data.get("skin_prompt", "")
        if not skin_prompt:
            skin_prompt = skin_data.get("system_prompt", "")
        if not skin_prompt:
            skin_prompt = skin_data.get("description", "")
        return str(skin_prompt).strip()
    except Exception as exc:
        print(f"[persona_loader] Error loading skin config {skin_config_path}: {exc}")
        return ""


def _merge_skin_prompt(base_prompt: str, skin: str, skin_prompt: str) -> str:
    skin_name = _display_skin_name(skin)
    return (
        f"{base_prompt.strip()}\n\n"
        f"## 皮肤特装人设设定 (Active Skin Costume & Persona Extension)\n"
        f"- 当前服装/装扮: {skin_name}\n"
        f"- 特装专属人设描述及说话风格：\n"
        f"{skin_prompt.strip()}"
    )


def _display_skin_name(skin: str) -> str:
    skin_name = Path(skin).parent.name if ("/" in skin or "\\" in skin) else Path(skin).stem
    if skin_name.lower() == "elaina":
        return "默认 Elaina (Live2D)"
    if skin_name.lower() == "haru":
        return "Haru (Live2D)"
    return skin_name


def _read_yaml_dict(path: Path) -> dict[str, Any]:
    data = yaml.safe_load(path.read_text(encoding="utf-8"))
    return data if isinstance(data, dict) else {}
