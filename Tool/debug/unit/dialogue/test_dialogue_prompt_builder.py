from Loader.config_loader import ProviderConfig, RuntimeConfig, ModelRoute
from Service.memory.models import CharacterState, DialogueTurn, MemoryContext, UserFact
from Service.dialogue.prompt_builder import build_dialogue_prompt


def _runtime_config(interactive_mode: bool = False) -> RuntimeConfig:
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
    config.companion.interactive_mode = interactive_mode
    return config


def test_build_dialogue_prompt_injects_memory_and_context():
    memory_context = MemoryContext(
        short_term_history=[
            DialogueTurn(sender="user", zh_text="旧问题"),
            DialogueTurn(sender="elaina", zh_text="旧回答", ja_text="古い答え"),
        ],
        user_facts=[UserFact(key="favorite_drink", value="coffee")],
        character_states={
            "intimacy": CharacterState(key="intimacy", val_text="friendly", val_num=66.0),
            "mood": CharacterState(key="mood", val_text="Teasing"),
        },
        relevant_history=[DialogueTurn(sender="user", zh_text="以前聊过项目")],
    )

    prompt = build_dialogue_prompt(
        config=_runtime_config(interactive_mode=True),
        base_system_prompt="BASE PERSONA",
        memory_context=memory_context,
        user_prompt="新问题",
        vision_context="屏幕上有代码",
        audio_context="语音文本",
    )

    assert "favorite_drink: coffee" in prompt.system_prompt
    assert "BASE PERSONA" in prompt.system_prompt
    assert "主动互动模式" in prompt.system_prompt
    assert "以前聊过项目" in prompt.system_prompt
    assert prompt.mood == "Teasing"
    assert prompt.messages[0] == {"role": "user", "content": "旧问题"}
    assert prompt.messages[1] == {"role": "assistant", "content": "【JA】\n古い答え\n【ZH】\n旧回答"}
    assert prompt.messages[-1]["content"].startswith("新问题")
    assert "[ASRテキスト]\n语音文本" in prompt.user_payload
    assert "[視覚要約]\n屏幕上有代码" in prompt.user_payload


def test_build_dialogue_prompt_uses_empty_memory_defaults():
    prompt = build_dialogue_prompt(
        config=_runtime_config(),
        base_system_prompt="BASE PERSONA",
        memory_context=MemoryContext(),
        user_prompt="你好",
    )

    assert "无（暂未了解旅行者的个人细节）" in prompt.system_prompt
    assert "检索出的相关记忆片段" in prompt.system_prompt
    assert prompt.messages == [{"role": "user", "content": "你好"}]
    assert prompt.mood == "Normal"
