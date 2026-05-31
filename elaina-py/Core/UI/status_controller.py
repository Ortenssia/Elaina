# -*- coding: utf-8 -*-
from __future__ import annotations

from PySide6.QtCore import Qt, QTimer
from PySide6.QtWidgets import QLabel


class StatusController:
    """Owns transient system banners and toolbar status indicator state."""

    def __init__(self, companion) -> None:
        self.companion = companion
        self.banner = QLabel(companion)
        self.banner.setStyleSheet("""
            QLabel {
                background: rgba(15, 52, 96, 0.88);
                border: 1px solid rgba(255, 255, 255, 0.1);
                border-radius: 8px;
                color: #8892b0;
                font-family: LXGW WenKai;
                font-size: 8.5pt;
                padding: 4px 12px;
            }
        """)
        self.banner.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.banner.hide()

        self.timer = QTimer(companion)
        self.timer.setSingleShot(True)
        self.timer.timeout.connect(self.banner.hide)

        companion.system_banner = self.banner
        companion.banner_timer = self.timer

    def add_system(self, text: str) -> None:
        self.banner.setText(text)
        self.banner.show()
        self.timer.start(3500)

    def update_status_pill(self, status: str) -> None:
        pill = self.companion.toolbar.status_pill
        if status == "ready":
            pill.setStyleSheet("background-color: #4caf50; border-radius: 5px;")
            pill.setToolTip(
                f"就绪\n"
                f"[关系评分] 亲密度: {self.companion.current_intimacy:.1f} "
                f"({self.companion.current_level_desc})\n"
                f"[当前心情] {self.companion.current_mood}"
            )
        elif status in ("● 聆听中...", "listening", "● 识别中..."):
            pill.setStyleSheet("background-color: #f44336; border-radius: 5px;")
            pill.setToolTip("麦克风激活 / 识别中")
        elif status in ("● 思考中...", "thinking", "● 语音合成中...", "processing"):
            pill.setStyleSheet("background-color: #2196f3; border-radius: 5px;")
            pill.setToolTip("思考/处理中")
        else:
            pill.setStyleSheet("background-color: #9e9e9e; border-radius: 5px;")
            pill.setToolTip(status)
