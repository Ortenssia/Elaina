from Loader.config_loader import ModelRoute, ProviderConfig, RuntimeConfig
from Service.providers.client_factory import build_openai_compat_clients


def _runtime_config() -> RuntimeConfig:
    return RuntimeConfig(
        reason_primary=ModelRoute(provider="mock", model="reason"),
        reason_backup=ModelRoute(provider="mock", model="backup"),
        vision_primary=ModelRoute(provider="mock", model="vision"),
        asr_primary=ModelRoute(provider="mock", model="asr"),
        tts_primary=ModelRoute(provider="mock", model="tts"),
        providers={
            "mock": ProviderConfig(
                base_url="https://example.test/v1/",
                api_key="test",
                timeout_seconds=30,
                max_tokens=2048,
                temperature=0.7,
            ),
        },
    )


def test_build_openai_compat_clients_uses_provider_defaults():
    clients = build_openai_compat_clients(_runtime_config())

    client = clients["mock"]
    assert client.base_url == "https://example.test/v1"
    assert client.api_key == "test"
    assert client.timeout_seconds == 30
    assert client.max_tokens == 2048
    assert client.temperature == 0.7


def test_build_openai_compat_clients_supports_vision_overrides():
    clients = build_openai_compat_clients(
        _runtime_config(),
        max_tokens_cap=512,
        temperature_override=0.2,
    )

    client = clients["mock"]
    assert client.max_tokens == 512
    assert client.temperature == 0.2
