from __future__ import annotations

import os
from pathlib import Path

from Loader.runtime_state import RuntimeState
from Service.dialogue.task_router import RouterResult, TaskRouter


class RuntimeService:
    def __init__(self, task_router: TaskRouter) -> None:
        self.state = RuntimeState()
        self.task_router = task_router

    def start(self) -> None:
        print(f"[Elaina] runtime started in mode={self.state.mode}")
        smoke_prompt = os.getenv("ELAINA_SMOKE_PROMPT", "").strip()
        if smoke_prompt:
            result = self.task_router.text_chat(smoke_prompt)
            print(f"[Elaina] {result.text}")

    def chat_text(self, user_text: str, on_consolidated_cb=None) -> RouterResult:
        return self.task_router.text_chat(user_text, on_consolidated_cb)

    def chat_with_vision(
        self, user_text: str, vision_request: str, image_paths: list[str | Path] | None = None, on_consolidated_cb=None
    ) -> RouterResult:
        return self.task_router.vision_then_reason(user_text, vision_request, image_paths, on_consolidated_cb)

    def chat_with_audio_hint(self, audio_hint: str, on_consolidated_cb=None) -> RouterResult:
        return self.task_router.asr_then_reason(audio_hint, on_consolidated_cb)

