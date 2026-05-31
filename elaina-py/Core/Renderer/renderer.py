# -*- coding: utf-8 -*-
from PySide6.QtCore import QObject, Signal

class Live2DRenderer(QObject):
    mouth_open_updated = Signal(float)
    motion_triggered = Signal(str)

    def __init__(self, widget=None):
        super().__init__()
        self.widget = widget

    def set_mouth_open(self, value: float):
        if self.widget and hasattr(self.widget, "set_mouth_open"):
            self.widget.set_mouth_open(value)

    def play_random_motion(self, group: str):
        if self.widget and hasattr(self.widget, "play_random_motion"):
            self.widget.play_random_motion(group)
