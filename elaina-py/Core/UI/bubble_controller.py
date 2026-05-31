# -*- coding: utf-8 -*-
from __future__ import annotations

import re

from PySide6.QtCore import QEasingCurve, QPoint, QParallelAnimationGroup, QPropertyAnimation
from PySide6.QtGui import QGuiApplication

from UI.widgets.speech_bubble import SpeechBubble


class BubbleController:
    """Owns floating speech bubbles and their stream/archive animations."""

    def __init__(self, companion) -> None:
        self.companion = companion
        self.user_bubble = SpeechBubble(parent=companion, is_user=True)
        self.user_bubble.companion = companion
        self.elaina_bubble = SpeechBubble(parent=companion, is_user=False)
        self.elaina_bubble.companion = companion
        self._archive_groups = []

    def geometry(self, width: int = 300, is_user: bool = False) -> tuple[QPoint, int]:
        screen = QGuiApplication.primaryScreen()
        screen_geo = screen.geometry() if screen else self.companion.geometry()
        companion_w = max(self.companion.width(), 1)
        companion_h = max(self.companion.height(), 1)
        gap = 12

        left_x = self.companion.x() - width - gap
        right_x = self.companion.x() + companion_w + gap
        left_fits = left_x >= screen_geo.left() + gap
        right_fits = right_x + width <= screen_geo.right() - gap

        if right_fits:
            anchor_x = right_x
        elif left_fits:
            anchor_x = left_x
        else:
            anchor_x = screen_geo.right() - width - gap

        anchor_x = max(screen_geo.left() + gap, min(screen_geo.right() - width - gap, anchor_x))
        if is_user:
            anchor_y = self.companion.y() + max(92, int(companion_h * 0.34))
        else:
            anchor_y = self.companion.y() + max(24, int(companion_h * 0.10))
        anchor_y = max(screen_geo.top() + gap, min(screen_geo.bottom() - 120, anchor_y))
        return QPoint(int(anchor_x), int(anchor_y)), width

    def add_message(
        self,
        who: str,
        text: str,
        color: str = "",
        auto_fade: bool = True,
        is_interaction: bool = False,
    ) -> None:
        is_user = who in ("You", "You (语音)", "You (截图提问)")
        width = 260 if is_interaction else 360
        anchor, width = self.geometry(width, is_user)

        if is_user:
            self.archive_current_bubble_upwards(self.user_bubble)
            self.user_bubble.show_text(text, anchor, width, is_user=True)
        else:
            self.archive_current_bubble_upwards(self.elaina_bubble)
            self.elaina_bubble.show_text(text, anchor, width, is_user=False, auto_fade=auto_fade, is_interaction=is_interaction)
        self._separate_visible_bubbles()

    def add_elaina(self, zh_text: str, auto_fade: bool = True, is_interaction: bool = False) -> None:
        zh_text = self._strip_thoughts(zh_text)
        self.add_message("Elaina", zh_text, auto_fade=auto_fade, is_interaction=is_interaction)

    def display_reply(self, text: str, auto_fade: bool = True, is_interaction: bool = False) -> None:
        self.add_elaina(text, auto_fade=auto_fade, is_interaction=is_interaction)
        self.companion.l2d.play_random_motion("Idle")

    def reply_anchor(self, bubble_w: int = 300, is_user: bool = False) -> QPoint:
        anchor, _ = self.geometry(bubble_w, is_user)
        return anchor

    def start_reply_stream(self, width: int = 300, is_user: bool = False) -> None:
        if is_user:
            self.archive_current_bubble_upwards(self.user_bubble)
            self.user_bubble.start_stream(
                self.reply_anchor(width, is_user=True),
                width=width,
                is_user=True,
            )
        else:
            self.archive_current_bubble_upwards(self.elaina_bubble)
            self.elaina_bubble.start_stream(
                self.reply_anchor(width, is_user=False),
                width=width,
                is_user=False,
            )
        self._separate_visible_bubbles()

    def update_elaina_stream(self, text: str) -> None:
        clean_display = re.sub(r"\[REMINDER:\s*([^|\]]+)\s*\|\s*([^\]]+)\]", "", text)
        anchor, _ = self.geometry(300, is_user=False)
        self.elaina_bubble.update_stream(clean_display, anchor)
        self._separate_visible_bubbles()

    def finish_elaina_stream(self, final_text: str = "", auto_fade: bool = True) -> None:
        if final_text.strip():
            anchor, _ = self.geometry(300, is_user=False)
            self.elaina_bubble.update_stream(final_text, anchor)
            self._separate_visible_bubbles()
        if auto_fade:
            self.elaina_bubble.finish_stream()
        else:
            self.elaina_bubble.fade_timer.stop()

    def start_fade_timer(self) -> None:
        if getattr(self.elaina_bubble, "is_interaction", False):
            self.elaina_bubble.fade_timer.start(50)  # Interaction bubbles already have a 2s hard cap.
        else:
            self.elaina_bubble.fade_timer.start(4000)

    def start_text_fallback_timer(self, _reason: str = "") -> None:
        if getattr(self.elaina_bubble, "is_interaction", False):
            self.elaina_bubble.fade_timer.start(1600)
            self.elaina_bubble.hard_hide_timer.start(2200)
        else:
            self.elaina_bubble.finish_stream()

    def fade_active_bubble(self) -> None:
        self.elaina_bubble.fade_out()

    def hide_all(self) -> None:
        self.user_bubble.hide()
        self.elaina_bubble.hide()

    def close_all(self) -> None:
        self.user_bubble.close()
        self.elaina_bubble.close()

    def move_with_companion(self) -> None:
        screen = QGuiApplication.primaryScreen()
        screen_geo = screen.geometry() if screen else self.companion.geometry()

        if self.user_bubble.isVisible():
            bubble_w = self.user_bubble.width() or 250
            anchor, _ = self.geometry(bubble_w, is_user=True)
            self.user_bubble.move(anchor)

        if self.elaina_bubble.isVisible():
            bubble_w = self.elaina_bubble.width() or 250
            anchor, _ = self.geometry(bubble_w, is_user=False)
            self.elaina_bubble.move(anchor)

        self._separate_visible_bubbles()

    def archive_current_bubble_upwards(self, bubble: SpeechBubble) -> None:
        if not bubble.isVisible() or bubble.opacity_effect.opacity() < 0.05:
            return

        start_pos = bubble.pos()
        end_pos = QPoint(start_pos.x(), start_pos.y() - 100)
        bubble.mouseDoubleClickEvent = lambda event: event.accept()
        bubble.fade_timer.stop()

        anim_pos = QPropertyAnimation(bubble, b"pos")
        anim_pos.setDuration(900)
        anim_pos.setStartValue(start_pos)
        anim_pos.setEndValue(end_pos)
        anim_pos.setEasingCurve(QEasingCurve.Type.OutCubic)

        anim_fade = QPropertyAnimation(bubble.opacity_effect, b"opacity")
        anim_fade.setDuration(900)
        anim_fade.setStartValue(bubble.opacity_effect.opacity())
        anim_fade.setEndValue(0.0)
        anim_fade.setEasingCurve(QEasingCurve.Type.InCubic)

        group = QParallelAnimationGroup(bubble)
        group.addAnimation(anim_pos)
        group.addAnimation(anim_fade)
        self._archive_groups.append(group)

        def cleanup() -> None:
            bubble.close()
            if group in self._archive_groups:
                self._archive_groups.remove(group)

        group.finished.connect(cleanup)
        group.start()

        if bubble.is_user:
            self.user_bubble = SpeechBubble(parent=self.companion, is_user=True)
            self.user_bubble.companion = self.companion
        else:
            self.elaina_bubble = SpeechBubble(parent=self.companion, is_user=False)
            self.elaina_bubble.companion = self.companion

    def _separate_visible_bubbles(self) -> None:
        if not self.user_bubble.isVisible() or not self.elaina_bubble.isVisible():
            return

        screen = QGuiApplication.primaryScreen()
        screen_geo = screen.geometry() if screen else self.companion.geometry()
        gap = 10
        bottom_guard = 140

        user_rect = self.user_bubble.geometry().adjusted(0, -gap, 0, gap)
        elaina_rect = self.elaina_bubble.geometry().adjusted(0, -gap, 0, gap)
        if not user_rect.intersects(elaina_rect):
            return

        user_target_y = self.elaina_bubble.y() + self.elaina_bubble.height() + gap
        max_user_y = screen_geo.bottom() - bottom_guard - self.user_bubble.height()
        if user_target_y <= max_user_y:
            self.user_bubble.move(self.user_bubble.x(), int(user_target_y))
            return

        elaina_target_y = self.user_bubble.y() - self.elaina_bubble.height() - gap
        min_elaina_y = screen_geo.top() + gap
        if elaina_target_y >= min_elaina_y:
            self.elaina_bubble.move(self.elaina_bubble.x(), int(elaina_target_y))
            return

        # Last resort for very small screens: keep the user bubble close but
        # move it to the opposite horizontal side.
        width = self.user_bubble.width() or 260
        companion_w = max(self.companion.width(), 1)
        right_x = self.companion.x() + companion_w + gap
        left_x = self.companion.x() - width - gap
        if self.elaina_bubble.x() >= self.companion.x() and left_x >= screen_geo.left() + gap:
            target_x = left_x
        elif right_x + width <= screen_geo.right() - gap:
            target_x = right_x
        else:
            target_x = max(screen_geo.left() + gap, min(screen_geo.right() - width - gap, self.user_bubble.x()))
        target_y = max(screen_geo.top() + gap, min(max_user_y, user_target_y))
        self.user_bubble.move(int(target_x), int(target_y))

    @staticmethod
    def _strip_thoughts(text: str) -> str:
        if "（内心：" in text:
            text = text.split("（内心：", 1)[0].strip()
        if "(内心:" in text:
            text = text.split("(内心:", 1)[0].strip()
        return text
