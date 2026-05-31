# -*- coding: utf-8 -*-
import time
import threading
from PySide6.QtCore import Qt, QTimer, QPoint, QPropertyAnimation, QEasingCurve, Signal, QParallelAnimationGroup
from PySide6.QtWidgets import (
    QWidget, QFrame, QVBoxLayout, QHBoxLayout, QPushButton, QLineEdit, QLabel,
    QGraphicsOpacityEffect, QStyle, QDialog, QTabWidget, QTableWidget,
    QTableWidgetItem, QTextEdit, QHeaderView, QMessageBox, QCheckBox
)
from PySide6.QtGui import QFont, QColor, QIcon, QCursor
from Main.utils import PROJ


class FloatingToolbar(QFrame):
    """Glassmorphic sliding toolbar overlay at the bottom of the character."""
    def __init__(self, parent=None):
        super().__init__(parent)
        self.setStyleSheet("""
            QFrame {
                background: rgba(26, 26, 46, 0.85);
                border: 1px solid rgba(255, 255, 255, 0.15);
                border-radius: 20px;
            }
        """)
        layout = QHBoxLayout(self)
        layout.setContentsMargins(8, 4, 8, 4)
        layout.setSpacing(6)

        # 1. Mic Button
        self.mic_btn = QPushButton("🎤")
        self.mic_btn.setCheckable(True)
        self.mic_btn.setToolTip("开启/关闭麦克风 (VAD ASR)")
        layout.addWidget(self.mic_btn)

        # 2. Voice Button
        self.voice_btn = QPushButton("🔊")
        self.voice_btn.setCheckable(True)
        self.voice_btn.setToolTip("开启/关闭语音输出")
        layout.addWidget(self.voice_btn)

        # 3. Watch Button
        self.watch_btn = QPushButton("🤖")
        self.watch_btn.setCheckable(True)
        self.watch_btn.setToolTip("开启/关闭自动围观吐槽 (每5分钟)")
        layout.addWidget(self.watch_btn)

        # 4. Capture Button
        self.vision_btn = QPushButton("📷")
        self.vision_btn.setToolTip("屏幕观察吐槽 / 截图提问")
        layout.addWidget(self.vision_btn)

        # 5. Keyboard Button (Toggle Input Panel)
        self.keyboard_btn = QPushButton("⌨️")
        self.keyboard_btn.setCheckable(True)
        self.keyboard_btn.setToolTip("开启/关闭文本输入面板")
        layout.addWidget(self.keyboard_btn)

        # 6. Status Light Pill
        self.status_pill = QLabel()
        self.status_pill.setFixedSize(10, 10)
        self.status_pill.setStyleSheet("background-color: #4caf50; border-radius: 5px;")
        self.status_pill.setToolTip("系统就绪")
        layout.addWidget(self.status_pill)

        # 7. Settings Button
        self.settings_btn = QPushButton("⚙️")
        self.settings_btn.setToolTip("偏好设置 (切换引擎/模型缩放)")
        layout.addWidget(self.settings_btn)

        # 8. Close Button
        self.exit_btn = QPushButton("❌")
        self.exit_btn.setToolTip("退出程序")
        layout.addWidget(self.exit_btn)

        # Stylize buttons
        for btn in [self.mic_btn, self.voice_btn, self.watch_btn, self.vision_btn, self.keyboard_btn, self.settings_btn, self.exit_btn]:
            btn.setFixedSize(28, 28)
            btn.setStyleSheet("""
                QPushButton {
                    background: transparent;
                    color: #ffffff;
                    border: none;
                    border-radius: 14px;
                    font-size: 11pt;
                    font-family: "Segoe UI Emoji", "LXGW WenKai";
                }
                QPushButton:hover {
                    background: rgba(233, 69, 96, 0.85);
                }
                QPushButton:checked {
                    background: #e94560;
                }
                QPushButton:disabled {
                    color: #555555;
                }
            """)
