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


class LoreCaptureToast(QWidget):
    def __init__(self, parent=None):
        super().__init__(parent)
        self.setWindowFlags(
            Qt.WindowType.FramelessWindowHint |
            Qt.WindowType.WindowStaysOnTopHint |
            Qt.WindowType.Tool
        )
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
        self.resize(320, 140)
        
        self.opacity_effect = QGraphicsOpacityEffect(self)
        self.setGraphicsEffect(self.opacity_effect)
        self.opacity_effect.setOpacity(0.0)
        
        self.layout = QVBoxLayout(self)
        self.layout.setContentsMargins(15, 12, 15, 12)
        self.layout.setSpacing(8)
        
        self.setStyleSheet("""
            QWidget {
                background: rgba(26, 26, 46, 0.95);
                border: 1px solid rgba(233, 69, 96, 0.6);
                border-radius: 14px;
            }
            QLabel {
                color: #ffffff;
                font-family: 'LXGW WenKai', 'Microsoft YaHei UI', sans-serif;
                border: none;
                background: transparent;
            }
            QPushButton {
                color: #ffffff;
                border: none;
                border-radius: 6px;
                padding: 4px 10px;
                font-family: 'LXGW WenKai', 'Microsoft YaHei UI', sans-serif;
                font-size: 11px;
                font-weight: bold;
            }
            QPushButton#btn_save {
                background: #e94560;
            }
            QPushButton#btn_save:hover {
                background: #ff6b81;
            }
            QPushButton#btn_ignore {
                background: #0f2043;
            }
            QPushButton#btn_ignore:hover {
                background: #244a7c;
            }
        """)
        
        title = QLabel("📖 【捕获到新的世界书设定！】", self)
        title.setStyleSheet("font-size: 12px; font-weight: bold; color: #ff6b81;")
        self.layout.addWidget(title)
        
        self.key_label = QLabel(self)
        self.key_label.setStyleSheet("font-size: 11px; color: #aeb7d1; font-weight: bold;")
        self.layout.addWidget(self.key_label)
        
        self.val_label = QLabel(self)
        self.val_label.setStyleSheet("font-size: 11px; color: #e0e0e0;")
        self.val_label.setWordWrap(True)
        self.layout.addWidget(self.val_label)
        
        btn_row = QHBoxLayout()
        self.save_btn = QPushButton("✨ 记录入书", self)
        self.save_btn.setObjectName("btn_save")
        self.ignore_btn = QPushButton("❌ 忽略", self)
        self.ignore_btn.setObjectName("btn_ignore")
        
        btn_row.addWidget(self.save_btn)
        btn_row.addWidget(self.ignore_btn)
        self.layout.addLayout(btn_row)
        
        self.repo = None
        self.key = ""
        self.value = ""
        
        self.save_btn.clicked.connect(self._accept)
        self.ignore_btn.clicked.connect(self._reject)
        
        self.fade_timer = QTimer(self)
        self.fade_timer.setSingleShot(True)
        self.fade_timer.timeout.connect(self._fade_out)

    def trigger_toast(self, parent_window, repo, key: str, value: str):
        self.repo = repo
        self.key = key
        self.value = value
        
        self.key_label.setText(f"触发词: {key}")
        display_val = value if len(value) < 55 else value[:52] + "..."
        self.val_label.setText(f"设定: {display_val}")
        
        screen = QGuiApplication.primaryScreen()
        screen_geo = screen.geometry()
        
        x = screen_geo.right() - self.width() - 20
        y = screen_geo.bottom() - self.height() - 50
        self.move(x, y)
        
        self.show()
        self._fade_in()
        self.fade_timer.start(15000)

    def _fade_in(self):
        self.anim = QPropertyAnimation(self.opacity_effect, b"opacity")
        self.anim.setDuration(300)
        self.anim.setStartValue(0.0)
        self.anim.setEndValue(1.0)
        self.anim.setEasingCurve(QEasingCurve.Type.OutCubic)
        self.anim.start()

    def _fade_out(self):
        self.anim = QPropertyAnimation(self.opacity_effect, b"opacity")
        self.anim.setDuration(300)
        self.anim.setStartValue(1.0)
        self.anim.setEndValue(0.0)
        self.anim.setEasingCurve(QEasingCurve.Type.InCubic)
        self.anim.finished.connect(self.hide)
        self.anim.start()

    def _accept(self):
        self.fade_timer.stop()
        if self.repo:
            try:
                self.repo.add_lore_entry(self.key, self.value, True)
                print(f"[Lore Capture] Saved new lore entry: {self.key}")
            except Exception as e:
                print(f"[Lore Capture] Error saving: {e}")
        self._fade_out()

    def _reject(self):
        self.fade_timer.stop()
        self._fade_out()
