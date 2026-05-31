import requests

from Loader.config_loader import ModelRoute, ProviderConfig, RuntimeConfig
from Service.dialogue.chat_runner import run_agent_chat_with_tools


class FakeClient:
    def __init__(self, responses):
        self.responses = list(responses)
        self.calls = []

    def chat_agent(self, **kwargs):
        self.calls.append(kwargs)
        response = self.responses.pop(0)
        if isinstance(response, Exception):
            raise response
        return response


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


def test_run_agent_chat_with_tools_appends_tool_result_and_returns_final_response():
    tool_call = {
        "id": "call-1",
        "function": {"name": "read_file", "arguments": "{\"filepath\":\"README.md\"}"},
    }
    primary = FakeClient(
        [
            {"role": "assistant", "tool_calls": [tool_call]},
            {"role": "assistant", "content": "【ZH】\n完成"},
        ]
    )
    messages = [{"role": "user", "content": "读一下"}]

    response = run_agent_chat_with_tools(
        config=_runtime_config(),
        clients={"primary": primary},
        system_prompt="SYSTEM",
        messages=messages,
        tools=[],
        execute_tool_func=lambda name, arguments: "TOOL RESULT",
    )

    assert response == {"role": "assistant", "content": "【ZH】\n完成"}
    assert messages[2] == {
        "role": "tool",
        "tool_call_id": "call-1",
        "name": "read_file",
        "content": "TOOL RESULT",
    }
    assert len(primary.calls) == 2


def test_run_agent_chat_with_tools_uses_backup_on_timeout():
    primary = FakeClient([requests.ReadTimeout("slow")])
    backup = FakeClient([{"role": "assistant", "content": "【ZH】\n备用回复"}])

    response = run_agent_chat_with_tools(
        config=_runtime_config(),
        clients={"primary": primary, "backup": backup},
        system_prompt="SYSTEM",
        messages=[{"role": "user", "content": "你好"}],
        tools=[],
    )

    assert response["content"] == "【ZH】\n备用回复"
    assert primary.calls[0]["model"] == "reason"
    assert backup.calls[0]["model"] == "backup-reason"
