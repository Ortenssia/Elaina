from __future__ import annotations

from dataclasses import dataclass, field
import os
from pathlib import Path
from typing import Any

import yaml


@dataclass
class ProviderConfig:
    base_url: str
    api_key: str
    timeout_seconds: int = 60
    max_tokens: int = 96
    temperature: float = 0.4


@dataclass
class ModelRoute:
    provider: str
    model: str


@dataclass
class RoastConfig:
    interval_minutes: int = 5
    style: str = "sarcastic"
    length: str = "medium"


@dataclass
class CompanionConfig:
    mic_mode: str = "quick"
    tts_speech_mode: str = "ja_only"
    voice_thoughts: bool = False
    interactive_mode: bool = False
    roast: RoastConfig = field(default_factory=RoastConfig)
    skin: str = ""
    alarm_sound: str = "小自恋的得意之声.wav"
    session_id: str = "default"


@dataclass
class RuntimeConfig:
    reason_primary: ModelRoute
    reason_backup: ModelRoute
    vision_primary: ModelRoute
    asr_primary: ModelRoute
    tts_primary: ModelRoute
    providers: dict[str, ProviderConfig]
    companion: CompanionConfig = field(default_factory=CompanionConfig)


def _load_yaml(path: Path) -> dict[str, Any]:
    return yaml.safe_load(path.read_text(encoding="utf-8"))


def _env_expand(value: str) -> str:
    if value.startswith("${") and value.endswith("}"):
        key = value[2:-1].strip()
        # Allow inline literal form like ${https://...} or ${sk-...}
        if "://" in key or key.startswith("sk-"):
            return key
        return os.getenv(key, "")
    return value


def _provider_from_dict(raw: dict[str, Any]) -> ProviderConfig:
    return ProviderConfig(
        base_url=_env_expand(str(raw["base_url"])),
        api_key=_env_expand(str(raw["api_key"])),
        timeout_seconds=int(raw.get("timeout_seconds", 60)),
        max_tokens=int(raw.get("max_tokens", 96)),
        temperature=float(raw.get("temperature", 0.4)),
    )


def _build_runtime_config(
    models: dict[str, Any], providers: dict[str, Any], companion: dict[str, Any] | None = None
) -> RuntimeConfig:
    reason_primary = models["reason_primary"]
    reason_backup = models["reason_backup"]
    vision_primary = models["vision_primary"]
    asr_primary = models["asr_primary"]
    tts_primary = models["tts_primary"]
    provider_map: dict[str, ProviderConfig] = {
        name: _provider_from_dict(cfg) for name, cfg in providers.items()
    }

    comp_cfg = CompanionConfig()
    if companion:
        comp_cfg.mic_mode = str(companion.get("mic_mode", "quick"))
        comp_cfg.tts_speech_mode = str(companion.get("tts_speech_mode", "ja_only"))
        comp_cfg.voice_thoughts = bool(companion.get("voice_thoughts", False))
        comp_cfg.interactive_mode = bool(companion.get("interactive_mode", False))
        comp_cfg.skin = str(companion.get("skin", ""))
        comp_cfg.alarm_sound = str(companion.get("alarm_sound", "小自恋的得意之声.wav"))
        comp_cfg.session_id = str(companion.get("session_id", "default"))
        
        raw_roast = companion.get("roast", {})
        comp_cfg.roast = RoastConfig(
            interval_minutes=int(raw_roast.get("interval_minutes", 5)),
            style=str(raw_roast.get("style", "sarcastic")),
            length=str(raw_roast.get("length", "medium"))
        )

    return RuntimeConfig(
        reason_primary=ModelRoute(
            provider=reason_primary["provider"],
            model=reason_primary["model"],
        ),
        reason_backup=ModelRoute(
            provider=reason_backup["provider"],
            model=reason_backup["model"],
        ),
        vision_primary=ModelRoute(
            provider=vision_primary["provider"],
            model=vision_primary["model"],
        ),
        asr_primary=ModelRoute(
            provider=asr_primary["provider"],
            model=asr_primary["model"],
        ),
        tts_primary=ModelRoute(
            provider=tts_primary["provider"],
            model=tts_primary["model"],
        ),
        providers=provider_map,
        companion=comp_cfg,
    )


def load_runtime_config(config_dir: Path) -> RuntimeConfig:
    setting_path = config_dir / "setting.yaml"
    runtime_path = config_dir / "runtime.yaml"
    legacy_runtime_config_path = config_dir / "runtime.config.yaml"
    if setting_path.exists():
        raw_yaml = _load_yaml(setting_path)
        runtime = raw_yaml.get("runtime", {})
        models = runtime.get("models", {})
        providers = runtime.get("providers", {})
        companion = raw_yaml.get("companion", {})
        return _build_runtime_config(models=models, providers=providers, companion=companion)
    if runtime_path.exists():
        raw_yaml = _load_yaml(runtime_path)
        runtime = raw_yaml.get("runtime", {})
        models = runtime.get("models", {})
        providers = runtime.get("providers", {})
        companion = raw_yaml.get("companion", {})
        return _build_runtime_config(models=models, providers=providers, companion=companion)
    if legacy_runtime_config_path.exists():
        raw_yaml = _load_yaml(legacy_runtime_config_path)
        runtime = raw_yaml.get("runtime", {})
        models = runtime.get("models", {})
        providers = runtime.get("providers", {})
        companion = raw_yaml.get("companion", {})
        return _build_runtime_config(models=models, providers=providers, companion=companion)

    # Legacy fallback: split files.
    models = _load_yaml(config_dir / "models.yaml")["models"]
    providers = _load_yaml(config_dir / "providers.yaml")["providers"]
    return _build_runtime_config(models=models, providers=providers)


def save_runtime_config(config_dir: Path, config: RuntimeConfig) -> None:
    """Saves the runtime config back to setting.yaml while preserving structure and comments."""
    setting_path = config_dir / "setting.yaml"
    if not setting_path.exists():
        return

    content = setting_path.read_text(encoding="utf-8")

    # Contract environment variables to keep placeholders
    def _env_contract(prov_name: str, key_type: str, value: str) -> str:
        if value.startswith("${") and value.endswith("}"):
            return value
        env_var = f"{prov_name.upper()}_{key_type.upper()}"
        env_val = os.getenv(env_var)
        if env_val and env_val == value:
            return f"${{{env_var}}}"
        return value

    # Default comments for known providers to keep setting.yaml annotated
    default_comments = {
        "MainmodelAPI": "      # OpenAI-compatible endpoint for reasoning model",
        "MultimodelAPI": "      # OpenAI-compatible endpoint for vision model",
        "SpeechAPI": "      # OpenAI-compatible endpoint for ASR/TTS"
    }

    # 1. Rebuild the providers block
    prov_lines = ["  providers:"]
    for name, prov in config.providers.items():
        prov_lines.append(f"    {name}:")
        if name in default_comments:
            prov_lines.append(default_comments[name])
        
        base_url_val = _env_contract(name, "base_url", prov.base_url)
        api_key_val = _env_contract(name, "api_key", prov.api_key)

        prov_lines.append(f"      base_url: {base_url_val}")
        prov_lines.append(f"      api_key: {api_key_val}")
        prov_lines.append(f"      timeout_seconds: {prov.timeout_seconds}")
        prov_lines.append(f"      max_tokens: {prov.max_tokens}")
        prov_lines.append(f"      temperature: {prov.temperature}")
        prov_lines.append("")
    
    if prov_lines[-1] == "":
        prov_lines.pop()
    new_providers_block = "\n".join(prov_lines)

    # 2. Rebuild the models block
    model_lines = ["  models:"]
    for model_key in ["reason_primary", "reason_backup", "vision_primary", "asr_primary", "tts_primary"]:
        m_route = getattr(config, model_key)
        model_lines.append(f"    {model_key}:")
        model_lines.append(f"      provider: {m_route.provider}")
        model_lines.append(f"      model: {m_route.model}")
        model_lines.append("")
    
    if model_lines[-1] == "":
        model_lines.pop()
    new_models_block = "\n".join(model_lines)

    # 3. Rebuild the companion block
    comp = config.companion
    comp_lines = [
        "companion:",
        f"  alarm_sound: \"{comp.alarm_sound}\"",
        f"  mic_mode: {comp.mic_mode}",
        f"  tts_speech_mode: {comp.tts_speech_mode}",
        f"  voice_thoughts: {str(comp.voice_thoughts).lower()}",
        f"  interactive_mode: {str(comp.interactive_mode).lower()}",
        f"  skin: \"{comp.skin}\"",
        f"  session_id: \"{comp.session_id}\"",
        "  roast:",
        f"    interval_minutes: {comp.roast.interval_minutes}",
        f"    style: {comp.roast.style}",
        f"    length: {comp.roast.length}"
    ]
    new_companion_block = "\n".join(comp_lines)

    # Block replacement helper
    def _replace_block(text: str, block_header: str, indent_level: int, new_block_content: str) -> str:
        lines = text.splitlines()
        start_idx = -1
        for idx, line in enumerate(lines):
            # Match the exact block header with correct indentation
            if line.startswith(" " * indent_level + block_header) or line.strip() == block_header.strip():
                actual_indent = len(line) - len(line.lstrip())
                if actual_indent == indent_level:
                    start_idx = idx
                    break
        if start_idx == -1:
            return text

        # Find the end of this block: lines with same/less indentation
        end_idx = len(lines)
        for idx in range(start_idx + 1, len(lines)):
            line = lines[idx]
            stripped = line.strip()
            if stripped and not stripped.startswith("#"):
                line_indent = len(line) - len(line.lstrip())
                if line_indent <= indent_level:
                    end_idx = idx
                    break

        new_lines = lines[:start_idx] + [new_block_content] + lines[end_idx:]
        return "\n".join(new_lines)

    # Apply replacement blocks
    content = _replace_block(content, "providers:", 2, new_providers_block)
    content = _replace_block(content, "models:", 2, new_models_block)
    content = _replace_block(content, "companion:", 0, new_companion_block)

    # Standardize endings
    content = content.strip() + "\n"
    setting_path.write_text(content, encoding="utf-8")
