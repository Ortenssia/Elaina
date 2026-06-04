from __future__ import annotations

import re
from dataclasses import dataclass
from typing import Generator


@dataclass
class BilingualReply:
    """Parsed bilingual response from Elaina."""

    ja_text: str
    zh_text: str
    mood: str = "Normal"


def parse_bilingual(raw: str) -> BilingualReply:
    """Parse JA / ZH formatted output into bilingual parts with high robustness."""
    # First, extract mood if present at the top
    mood_match = re.search(r"【MOOD】\s*\n?([a-zA-Z\s]+)(?:【|\[|$)", raw, re.IGNORECASE)
    extracted_mood = "Normal"
    if mood_match:
        m = mood_match.group(1).strip()
        valid_moods = {"Happy", "Teasing", "Sulking", "Angry", "Proud", "Normal", "Neutral"}
        for vm in valid_moods:
            if vm.lower() in m.lower():
                extracted_mood = vm
                break

    # Strip mood tag block so it doesn't interfere with standard JA/ZH parser
    clean_raw = re.sub(r"【MOOD】.*?(?=【JA】|【ZH】|【JP】|\[JA\]|\[ZH\]|JA:|ZH:|$)", "", raw, flags=re.IGNORECASE | re.DOTALL).strip()

    patterns_ja = [
        r"【JA】\s*\n?(.*?)(?:【ZH】|$)",
        r"\[JA\]\s*\n?(.*?)(?:\[ZH\]|$)",
        r"(?:JA|JP|JAPANESE)\s*[:：]\s*\n?(.*?)(?:(?:ZH|CN|CHINESE)\s*[:：]|$)",
        r"(?:日文|日语)\s*[:：]\s*\n?(.*?)(?:(?:中文|国语|汉语)\s*[:：]|$)",
    ]
    patterns_zh = [
        r"【ZH】\s*\n?(.*?)$",
        r"\[ZH\]\s*\n?(.*?)$",
        r"(?:ZH|CN|CHINESE)\s*[:：]\s*\n?(.*?)$",
        r"(?:中文|国语|汉语)\s*[:：]\s*\n?(.*?)$",
    ]

    ja_text = ""
    zh_text = ""

    for pattern in patterns_ja:
        match = re.search(pattern, clean_raw, re.DOTALL | re.IGNORECASE)
        if match and match.group(1).strip():
            ja_text = match.group(1).strip()
            break

    for pattern in patterns_zh:
        match = re.search(pattern, clean_raw, re.DOTALL | re.IGNORECASE)
        if match and match.group(1).strip():
            zh_text = match.group(1).strip()
            break

    if ja_text and zh_text:
        return BilingualReply(ja_text=ja_text, zh_text=zh_text, mood=extracted_mood)

    def has_japanese(text: str) -> bool:
        return bool(re.search(r"[\u3040-\u309F]", text))

    paragraphs = [paragraph.strip() for paragraph in clean_raw.split("\n\n") if paragraph.strip()]
    if len(paragraphs) == 2:
        first, second = paragraphs
        if has_japanese(first) and not has_japanese(second):
            return BilingualReply(ja_text=first, zh_text=second, mood=extracted_mood)
        if has_japanese(second) and not has_japanese(first):
            return BilingualReply(ja_text=second, zh_text=first, mood=extracted_mood)

    if not ja_text and not zh_text:
        if has_japanese(clean_raw):
            return BilingualReply(ja_text=clean_raw.strip(), zh_text=clean_raw.strip(), mood=extracted_mood)
        return BilingualReply(ja_text="", zh_text=clean_raw.strip(), mood=extracted_mood)

    if not zh_text:
        return BilingualReply(ja_text=ja_text, zh_text=ja_text, mood=extracted_mood)

    if not ja_text:
        if has_japanese(zh_text):
            return BilingualReply(ja_text=zh_text, zh_text=zh_text, mood=extracted_mood)
        return BilingualReply(ja_text="", zh_text=zh_text, mood=extracted_mood)

    return BilingualReply(ja_text=ja_text, zh_text=zh_text, mood=extracted_mood)


class BilingualStreamParser:
    def __init__(self) -> None:
        self.buffer = ""
        self.ja_text = ""
        self.zh_text = ""
        self.mood_text = ""
        self.emitted_mood = None
        self.last_ja_idx = 0
        self.last_zh_idx = 0
        self.tags_ja = ["【JA】", "[JA]", "JA:", "日文:", "日语:", "【JP】", "[JP]", "JP:"]
        self.tags_zh = ["【ZH】", "[ZH]", "ZH:", "中文:", "国语:", "汉语:", "CN:", "[CN]", "【CN】"]
        self.tags_mood = ["【MOOD】", "[MOOD]", "MOOD:"]

    def add_chunk(self, chunk: str) -> Generator[dict[str, str], None, None]:
        self.buffer += chunk
        self._reparse_buffer(allow_partial_tag=True)

        if not self.emitted_mood and self.mood_text:
            cleaned = self.mood_text.strip().split("\n")[0].strip().rstrip("】").rstrip("]").strip()
            valid_moods = {"Happy", "Teasing", "Sulking", "Angry", "Proud", "Normal", "Neutral"}
            matched_mood = None
            for m in valid_moods:
                if m.lower() in cleaned.lower():
                    matched_mood = m
                    break
            if matched_mood:
                self.emitted_mood = matched_mood
                yield {"type": "mood", "text": matched_mood}

        if len(self.zh_text) > self.last_zh_idx:
            new_zh = self.zh_text[self.last_zh_idx:]
            self.last_zh_idx = len(self.zh_text)
            yield {"type": "zh_token", "text": new_zh}

        if len(self.ja_text) > self.last_ja_idx:
            new_ja_full = self.ja_text[self.last_ja_idx:]
            pattern = r"([^。！？\.!\?]*[。！？\.!\?]+)"
            matches = list(re.finditer(pattern, new_ja_full))
            if matches:
                for match in matches:
                    sentence = match.group(1)
                    if sentence.strip():
                        yield {"type": "ja_sentence", "text": sentence.strip()}
                    self.last_ja_idx += match.end()

    def finalize(self) -> Generator[dict[str, str], None, None]:
        self._reparse_buffer(allow_partial_tag=False)

        if not self.emitted_mood and self.mood_text:
            cleaned = self.mood_text.strip().split("\n")[0].strip().rstrip("】").rstrip("]").strip()
            valid_moods = {"Happy", "Teasing", "Sulking", "Angry", "Proud", "Normal", "Neutral"}
            matched_mood = None
            for m in valid_moods:
                if m.lower() in cleaned.lower():
                    matched_mood = m
                    break
            if matched_mood:
                self.emitted_mood = matched_mood
                yield {"type": "mood", "text": matched_mood}

        if len(self.zh_text) > self.last_zh_idx:
            new_zh = self.zh_text[self.last_zh_idx:]
            self.last_zh_idx = len(self.zh_text)
            yield {"type": "zh_token", "text": new_zh}

        if len(self.ja_text) > self.last_ja_idx:
            remaining_ja = self.ja_text[self.last_ja_idx:].strip()
            if remaining_ja:
                yield {"type": "ja_sentence", "text": remaining_ja}
            self.last_ja_idx = len(self.ja_text)

    def _reparse_buffer(self, *, allow_partial_tag: bool) -> None:
        tags = self._find_tags()
        self.ja_text = ""
        self.zh_text = ""
        self.mood_text = ""
        last_idx = 0
        current_mode = "unknown"

        for idx, tag_len, tag_type in tags:
            previous_segment = self.buffer[last_idx:idx]
            if current_mode == "ja":
                self.ja_text += previous_segment
            elif current_mode == "zh":
                self.zh_text += previous_segment
            elif current_mode == "mood":
                self.mood_text += previous_segment
            current_mode = tag_type
            last_idx = idx + tag_len

        remaining = self.buffer[last_idx:]
        if allow_partial_tag:
            remaining = self._strip_partial_tag_suffix(remaining)

        if current_mode == "ja":
            self.ja_text += remaining
        elif current_mode == "zh":
            self.zh_text += remaining
        elif current_mode == "mood":
            self.mood_text += remaining
        elif re.search(r"[\u3040-\u309F]", remaining):
            self.ja_text += remaining
        else:
            self.zh_text += remaining

    def _find_tags(self) -> list[tuple[int, int, str]]:
        tags: list[tuple[int, int, str]] = []
        for tag in self.tags_ja:
            tags.extend(self._find_tag_variants(tag, "ja"))
        for tag in self.tags_zh:
            tags.extend(self._find_tag_variants(tag, "zh"))
        for tag in self.tags_mood:
            tags.extend(self._find_tag_variants(tag, "mood"))
        tags.sort(key=lambda item: item[0])
        return tags

    def _find_tag_variants(self, tag: str, tag_type: str) -> list[tuple[int, int, str]]:
        variants = [tag, tag.replace(":", "：")]
        found: list[tuple[int, int, str]] = []
        upper_buffer = self.buffer.upper()
        for variant in variants:
            idx = upper_buffer.find(variant.upper())
            if idx != -1:
                found.append((idx, len(variant), tag_type))
        return found

    def _strip_partial_tag_suffix(self, remaining: str) -> str:
        partial_len = 0
        upper_remaining = remaining.upper()
        tag_variants = []
        for tag in self.tags_ja + self.tags_zh + self.tags_mood:
            tag_variants.append(tag.upper())
            tag_variants.append(tag.replace(":", "：").upper())

        for length in range(1, len(remaining) + 1):
            suffix = upper_remaining[-length:]
            if any(tag.startswith(suffix) for tag in tag_variants):
                partial_len = length

        if partial_len > 0:
            return remaining[:-partial_len]
        return remaining
