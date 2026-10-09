"""Shared multimodal helpers with no import-time configuration loading."""

import base64
import json
import os
from pathlib import Path


def load_env_file():
    """Manually parse .env file to avoid external package dependencies."""
    curr = Path(__file__).resolve().parent
    for _ in range(6):
        env_path = curr / ".env"
        if env_path.exists():
            with open(env_path, 'r', encoding='utf-8') as f:
                for line in f:
                    line = line.strip()
                    if not line or line.startswith("#"):
                        continue
                    if "=" in line:
                        k, v = line.split("=", 1)
                        v = v.strip().strip('"').strip("'")
                        os.environ[k.strip()] = v
            break
        curr = curr.parent


def extract_json_payload(text: str) -> dict:
    """Robustly extract and parse JSON from LLM/VLM text response."""
    text = text.strip()
    try:
        return json.loads(text)
    except Exception:
        pass

    start = text.find('{')
    end = text.rfind('}')
    if start != -1 and end != -1 and end > start:
        json_str = text[start:end+1]
        try:
            return json.loads(json_str)
        except Exception:
            pass

    raise ValueError(f"Failed to find valid JSON block in content: {text[:100]}...")


def encode_image_base64(image_path: Path) -> str:
    """Encode local image file to base64 string."""
    with open(image_path, "rb") as image_file:
        encoded = base64.b64encode(image_file.read()).decode('utf-8')
    ext = image_path.suffix.lower().replace(".", "")
    mime = "image/jpeg" if ext in ["jpg", "jpeg"] else f"image/{ext}"
    return f"data:{mime};base64,{encoded}"


def construct_text_prompt(context_lines: list[dict], target_idx: int) -> str:
    """Build a roleplay dialogue context prompt for the LLM."""
    target_line = context_lines[target_idx]
    dialogue_str = ""
    for idx, item in enumerate(context_lines):
        speaker_marker = f"[Line {idx}]"
        if idx == target_idx:
            speaker_marker = f"👉 [Line {idx} (Target)]"
        dialogue_str += f"{speaker_marker}: {item['text']}\n"

    prompt = f"""You are an expert script analyzer for the anime "Wandering Witch: The Journey of Elaina" (魔女の旅々).
Your task is to analyze the following dialogue transcript segment and determine if the target line (indicated by 👉) is spoken by the main character, Elaina (イレイナ), or by someone else.

Character Profiles for Context:
1. Elaina (イレイナ) [Standard Translation: 伊蕾娜]:
   - Self-Reference pronoun: Almost always refers to herself using "私" (わたし - Watashi).
   - Highly Flexible Speech Styles:
     a) Public / Formal Speech: Speaks politely and formally (uses desu/masu form: 〜です, 〜ます, 〜ですね, 〜でしょうか) when interacting with strangers, villagers, or customers.
     b) Private / Casual Speech: Speaks informally (using plain verb endings, 〜だ, 〜ね, 〜よ) when talking to close friends/mentors (like Saya or Fran), or when showing annoyance, panic, or raw emotion.
     c) Inner Monologue / Narration: Very frequent voiceover/monologue segments. The tone is calm, highly analytical, literary, often sarcastic, and frequently narcissistic (e.g., complimenting her own beauty and talent: "そう、私です！"). These monologues usually use plain or narrative registers.
   - Core Personality: Calm, intelligent, proud, sharp-tongued, occasionally cynical, but deep down empathetic and curious.
   - Voiced by: Kaede Hondo (本渡楓).
2. Other Characters:
   - Saya (サヤ): Speaks enthusiastically, often using informal, hyperactive, or highly emotional tones. Highly attached to Elaina (often refers to Elaina with high affection).
   - Fran (フラン): Elaina's teacher. Speaks gently, often using relaxed, slightly teasing, maternal or mysterious tones.
   - Amnesia (アムネシア): Speaks formally but has a distinct straightforward style.
   - Various villagers/side characters: Speak informally, coarsely, or in distinct non-polite registers.

--- Dialogue Window ---
{dialogue_str}
----------------------

Analyze the target line: "{target_line['text']}"
Consider the dialogue flow: What was said before, what was said after, and the speech style of the target line.
Does it match Elaina's multi-faceted persona, self-referencing pronoun (私) if present, and her public formal / private casual / narrative speech patterns?

You must output your decision in strict JSON format. Do not write any markdown codeblock or extra text.
Format:
{{
  "is_elaina": true or false,
  "reason": "A brief explanation of why this line matches or does not match Elaina's diverse speech patterns."
}}
"""
    return prompt
