from pathlib import Path

from Loader.config_loader import load_runtime_config


def _project_root() -> Path:
    for candidate in Path(__file__).resolve().parents:
        if (candidate / "Config" / "setting.yaml").exists():
            return candidate
    raise AssertionError("Could not locate project root with Config/setting.yaml")


def test_load_runtime_config(monkeypatch) -> None:
    monkeypatch.setenv("MAINMODELAPI_BASE_URL", "https://api.deepseek.com")
    monkeypatch.setenv("MAINMODELAPI_API_KEY", "test-main-key")
    monkeypatch.setenv("MULTIMODELAPI_BASE_URL", "https://dashscope.aliyuncs.com/compatible-mode/v1")
    monkeypatch.setenv("MULTIMODELAPI_API_KEY", "test-multi-key")
    monkeypatch.setenv("SPEECHAPI_BASE_URL", "https://api.deepseek.com")
    monkeypatch.setenv("SPEECHAPI_API_KEY", "test-speech-key")
    monkeypatch.setenv("LMSTUDIO_BASE_URL", "http://127.0.0.1:1234/v1")
    monkeypatch.setenv("LMSTUDIO_API_KEY", "lm-studio")

    cfg = load_runtime_config(_project_root() / "Config")
    assert cfg.reason_primary.provider
    assert cfg.reason_primary.model
    assert cfg.vision_primary.provider
    assert cfg.asr_primary.provider
    assert cfg.tts_primary.provider
    assert isinstance(cfg.companion.interactive_mode, bool)
    assert "LMStudio" in cfg.providers
    assert cfg.providers["LMStudio"].base_url.startswith("http")
