from Service.memory.lore_builder import (
    build_seed_lore_prompt,
    build_text_lore_prompt,
    extract_lore_from_text,
    generate_lore_from_seed,
)


class FakeClient:
    def __init__(self, response):
        self.response = response
        self.calls = []

    def chat(self, model, system_prompt, user_prompt):
        self.calls.append((model, system_prompt, user_prompt))
        return self.response


def test_generate_lore_from_seed_calls_model_and_parses_json():
    client = FakeClient('{"keywords": "扫帚", "lore": "魔女的飞行工具。"}')

    result = generate_lore_from_seed(client=client, model="reason", seed_word="扫帚")

    assert result == {"keywords": "扫帚", "lore": "魔女的飞行工具。"}
    assert client.calls[0][0] == "reason"
    assert "Seed Term: 扫帚" in client.calls[0][2]


def test_extract_lore_from_text_calls_model_and_parses_fenced_json():
    client = FakeClient('```json\n{"keywords": "和平国", "lore": "虚构国家。"}\n```')

    result = extract_lore_from_text(client=client, model="reason", raw_text="和平国设定")

    assert result == {"keywords": "和平国", "lore": "虚构国家。"}
    assert "Raw Background Text:\n和平国设定" in client.calls[0][2]


def test_lore_prompt_builders_include_examples():
    assert "Generate a lore entry" in build_seed_lore_prompt("灰之魔女")
    assert "Extract the main concepts" in build_text_lore_prompt("背景")
