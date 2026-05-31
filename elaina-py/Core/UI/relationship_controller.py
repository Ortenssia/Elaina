# -*- coding: utf-8 -*-
from __future__ import annotations

from UI.toasts import LoreCaptureToast


class RelationshipController:
    """Owns companion mood/intimacy presentation and lore capture notifications."""

    def __init__(self, companion) -> None:
        self.companion = companion
        self.lore_toast = LoreCaptureToast()

    def update_mood(self, mood: str, intimacy: float) -> None:
        c = self.companion
        c.current_mood = mood
        c.current_intimacy = intimacy
        c.current_level_desc = self._relationship_level_desc(intimacy)

        c._add_system(
            f"[关系评分] 亲密度: {intimacy:.1f} ({c.current_level_desc}) | 心情: {mood}"
        )
        c._update_status_pill("ready")
        c.l2d.play_random_motion(self._motion_for_mood(mood))

    def notify_new_lore(self, lore_dict: dict) -> None:
        if not lore_dict:
            return

        key = lore_dict.get("key")
        value = lore_dict.get("value")
        if not key or not value:
            return

        repo = self.companion.runtime.task_router.reasoner.memory_service.repo
        self.lore_toast.trigger_toast(self.companion, repo, key, value)

    @staticmethod
    def _relationship_level_desc(intimacy: float) -> str:
        if intimacy <= 15.0:
            return "冷淡疏离、极具教养的魔女礼貌"
        if intimacy <= 50.0:
            return "正常的毒舌吐槽、冷静旁观的旅行者"
        if intimacy <= 85.0:
            return "温柔的旅行同伴、偶有傲娇关怀"
        return "极度信任、温馨细腻、甜度拉满的灰之魔女"

    @staticmethod
    def _motion_for_mood(mood: str) -> str:
        if mood in ("Happy", "Teasing"):
            return "Tap"
        if mood == "Sulking":
            return "Flick"
        return "Idle"
