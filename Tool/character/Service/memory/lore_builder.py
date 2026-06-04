from __future__ import annotations

from typing import Protocol

from Service.dialogue.json_parser import parse_json_object_response


class LoreBuilderClient(Protocol):
    def chat(self, model: str, system_prompt: str, user_prompt: str) -> str:
        ...


SEED_LORE_SYSTEM_PROMPT = (
    "You are a creative world builder for the anime universe of 'Wandering Witch: The Journey of Elaina'.\n"
    "Take the user's seed term and expand it into a high-quality, concise lore entry suitable for prompt injection.\n"
    "You must output a single strictly valid JSON object with 'keywords' (comma-separated synonyms and translations) and 'lore' (2-3 sentences backstory description).\n"
    "Do not write any other text or explanation. Only output a valid JSON object."
)

TEXT_LORE_SYSTEM_PROMPT = (
    "You are an expert lore builder. Analyze the raw text and extract a concise, dense, and informative World Book lore entry.\n"
    "You must output a single strictly valid JSON object with 'keywords' (comma-separated trigger keywords, maximum 3) and 'lore' (condensed summary of the background story, maximum 150 words).\n"
    "Do not write any other text or explanation. Only output a valid JSON object."
)


def generate_lore_from_seed(
    *,
    client: LoreBuilderClient,
    model: str,
    seed_word: str,
) -> dict[str, object]:
    response_raw = client.chat(
        model=model,
        system_prompt=SEED_LORE_SYSTEM_PROMPT,
        user_prompt=build_seed_lore_prompt(seed_word),
    )
    return parse_json_object_response(response_raw)


def extract_lore_from_text(
    *,
    client: LoreBuilderClient,
    model: str,
    raw_text: str,
) -> dict[str, object]:
    response_raw = client.chat(
        model=model,
        system_prompt=TEXT_LORE_SYSTEM_PROMPT,
        user_prompt=build_text_lore_prompt(raw_text),
    )
    return parse_json_object_response(response_raw)


def build_seed_lore_prompt(seed_word: str) -> str:
    return f"""
Seed Term: {seed_word}

Generate a lore entry in JSON format.
Example:
{{
  "keywords": "灰之魔女,伊蕾娜",
  "lore": "灰之魔女伊蕾娜是年纪轻轻就获得了最高阶称号的天才魔女。她性格自恋但非常热爱金钱与美食，正在世界各地周游旅行。"
}}
"""


def build_text_lore_prompt(raw_text: str) -> str:
    return f"""
Raw Background Text:
{raw_text}

Extract the main concepts and output a JSON object.
Example:
{{
  "keywords": "和平国,徽章",
  "lore": "和平国是一个表面推崇绝对和平的虚构国度，国内所有的魔女都必须佩戴特定的和平徽章，但背地里却暗藏着反叛的危机。"
}}
"""
