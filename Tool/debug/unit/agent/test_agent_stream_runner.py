import pytest
import requests

from Loader.config_loader import ModelRoute, ProviderConfig, RuntimeConfig
from Service.dialogue.stream_runner import stream_agent_chat


class FakeStreamClient:
    def __init__(self, chunks=None, error=None):
        self.chunks = chunks or []
        self.error = error
        self.calls = []

    def chat_agent_stream(self, **kwargs):
        self.calls.append(kwargs)
        if self.error:
            raise self.error
        yield from self.chunks


def _runtime_config() -> RuntimeConfig:
    return RuntimeConfig(
        reason_primary=ModelRoute(provider="primary", model="reason"),
        reason_backup=ModelRoute(provider="backup", model="backup-reason"),
        vision_primary=ModelRoute(provider="primary", model="vision"),
        asr_primary=ModelRoute(provider="primary", model="asr"),
        tts_primary=ModelRoute(provider="primary", model="tts"),
        providers={
            "primary": ProviderConfig(base_url="https://example.test/v1", api_key="test"),
            "backup": ProviderConfig(base_url="https://backup.test/v1", api_key="test"),
        },
    )


def test_stream_agent_chat_yields_primary_chunks():
    primary = FakeStreamClient(chunks=["a", "b"])

    chunks = list(
        stream_agent_chat(
            config=_runtime_config(),
            clients={"primary": primary},
            system_prompt="SYSTEM",
            messages=[{"role": "user", "content": "hi"}],
        )
    )

    assert chunks == ["a", "b"]
    assert primary.calls[0]["model"] == "reason"


def test_stream_agent_chat_uses_backup_on_primary_timeout():
    primary = FakeStreamClient(error=requests.ReadTimeout("slow"))
    backup = FakeStreamClient(chunks=["backup"])

    chunks = list(
        stream_agent_chat(
            config=_runtime_config(),
            clients={"primary": primary, "backup": backup},
            system_prompt="SYSTEM",
            messages=[{"role": "user", "content": "hi"}],
        )
    )

    assert chunks == ["backup"]
    assert backup.calls[0]["model"] == "backup-reason"


def test_stream_agent_chat_raises_when_primary_provider_missing():
    with pytest.raises(ValueError):
        list(
            stream_agent_chat(
                config=_runtime_config(),
                clients={},
                system_prompt="SYSTEM",
                messages=[],
            )
        )
