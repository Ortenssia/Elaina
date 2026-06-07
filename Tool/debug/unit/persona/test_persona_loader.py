from Loader.config_loader import ModelRoute, ProviderConfig, RuntimeConfig
from Loader.persona_loader import DEFAULT_PERSONA_SYSTEM_PROMPT, load_persona_system_prompt


def _runtime_config(skin: str = "") -> RuntimeConfig:
    config = RuntimeConfig(
        reason_primary=ModelRoute(provider="mock", model="reason"),
        reason_backup=ModelRoute(provider="mock", model="backup"),
        vision_primary=ModelRoute(provider="mock", model="vision"),
        asr_primary=ModelRoute(provider="mock", model="asr"),
        tts_primary=ModelRoute(provider="mock", model="tts"),
        providers={
            "mock": ProviderConfig(base_url="https://example.test/v1", api_key="test"),
        },
    )
    config.companion.skin = skin
    return config


def test_load_persona_system_prompt_uses_default_when_persona_missing(tmp_path):
    prompt = load_persona_system_prompt(
        _runtime_config(),
        project_root=tmp_path,
        elaina_dir=tmp_path / "Characters" / "Elaina",
        persona_path=tmp_path / "missing.yaml",
    )

    assert prompt == DEFAULT_PERSONA_SYSTEM_PROMPT


def test_load_persona_system_prompt_merges_skin_extension(tmp_path):
    persona_path = tmp_path / "Config" / "persona" / "elaina.yaml"
    persona_path.parent.mkdir(parents=True)
    persona_path.write_text(
        "persona:\n  system_prompt: BASE PERSONA\n",
        encoding="utf-8",
    )
    skin_file = tmp_path / "Characters" / "Elaina" / "skins" / "haru" / "model.json"
    skin_file.parent.mkdir(parents=True)
    skin_file.write_text("{}", encoding="utf-8")
    (skin_file.parent / "skin_lore.yaml").write_text(
        "skin_prompt: SKIN STYLE\n",
        encoding="utf-8",
    )

    prompt = load_persona_system_prompt(
        _runtime_config(skin="skins/haru/model.json"),
        project_root=tmp_path,
        elaina_dir=tmp_path / "Characters" / "Elaina",
        persona_path=persona_path,
    )

    assert "BASE PERSONA" in prompt
    assert "Haru (Live2D)" in prompt
    assert "SKIN STYLE" in prompt
