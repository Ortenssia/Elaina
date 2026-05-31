from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

from Service.speech.asr import ASRService
from Service.dialogue.service import BilingualReply, DialogueService
from Service.speech.tts import TTSService
from Service.vision.service import VisionService


@dataclass
class RouterResult:
    zh_text: str = ""         # Chinese for chat bubble
    ja_text: str = ""         # Japanese for TTS
    audio_payload: str = ""   # WAV file path from TTS
    vision_summary: str = ""
    asr_text: str = ""

    @property
    def text(self) -> str:
        """Backward-compatible: returns Chinese display text."""
        return self.zh_text


class TaskRouter:
    def __init__(
        self,
        reasoner: DialogueService,
        vision: VisionService,
        asr: ASRService,
        tts: TTSService,
    ) -> None:
        self.reasoner = reasoner
        self.vision = vision
        self.asr = asr
        self.tts = tts

    def text_chat(self, user_text: str, on_consolidated_cb=None) -> RouterResult:
        reply = self.reasoner.reply_bilingual(user_prompt=user_text, on_consolidated_cb=on_consolidated_cb)
        # TTS uses Japanese text and active mood
        audio = self.tts.synthesize(reply.ja_text, mood=reply.mood)
        return RouterResult(zh_text=reply.zh_text, ja_text=reply.ja_text, audio_payload=audio)

    def vision_then_reason(
        self, user_text: str, vision_request: str, image_paths: list[str | Path] | None = None, on_consolidated_cb=None
    ) -> RouterResult:
        vision_summary = self.vision.describe(vision_request, image_paths)
        reply = self.reasoner.reply_bilingual(
            user_prompt=user_text, vision_context=vision_summary, on_consolidated_cb=on_consolidated_cb
        )
        audio = self.tts.synthesize(reply.ja_text, mood=reply.mood)
        return RouterResult(
            zh_text=reply.zh_text,
            ja_text=reply.ja_text,
            audio_payload=audio,
            vision_summary=vision_summary,
        )

    def asr_then_reason(self, audio_hint: str, on_consolidated_cb=None) -> RouterResult:
        asr_text = self.asr.transcribe(audio_hint)
        reply = self.reasoner.reply_bilingual(
            user_prompt=asr_text, audio_context=asr_text, on_consolidated_cb=on_consolidated_cb
        )
        audio = self.tts.synthesize(reply.ja_text, mood=reply.mood)
        return RouterResult(
            zh_text=reply.zh_text,
            ja_text=reply.ja_text,
            audio_payload=audio,
            asr_text=asr_text,
        )

