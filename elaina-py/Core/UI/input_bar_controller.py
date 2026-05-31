# -*- coding: utf-8 -*-
from __future__ import annotations

from PySide6.QtCore import QEasingCurve, QPropertyAnimation


class InputBarController:
    """Handles input-bar visibility and focus animations."""

    def __init__(self, companion) -> None:
        self.companion = companion
        self.animation = None

    def set_visible(self, checked: bool) -> None:
        input_bar = self.companion.input_bar
        opacity = self.companion.input_bar_opacity

        if checked:
            input_bar.show()
            self.companion.window_controller.layout_widgets()
            self.animation = QPropertyAnimation(opacity, b"opacity")
            self.animation.setDuration(220)
            self.animation.setStartValue(0.0)
            self.animation.setEndValue(1.0)
            self.animation.setEasingCurve(QEasingCurve.OutCubic)
            self.animation.start()
            input_bar.input_entry.setFocus()
        else:
            self.animation = QPropertyAnimation(opacity, b"opacity")
            self.animation.setDuration(180)
            self.animation.setStartValue(opacity.opacity())
            self.animation.setEndValue(0.0)
            self.animation.setEasingCurve(QEasingCurve.InCubic)
            self.animation.finished.connect(input_bar.hide)
            self.animation.start()
