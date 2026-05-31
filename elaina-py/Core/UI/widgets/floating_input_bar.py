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


class FloatingInputBar(QFrame):
    """Sleek capsule text-entry box that floats above the toolbar."""
    def __init__(self, parent=None):
        super().__init__(parent)
        self.setStyleSheet("""
            QFrame {
                background: rgba(15, 52, 96, 0.92);
                border: 1px solid rgba(233, 69, 96, 0.5);
                border-radius: 16px;
            }
        """)
        layout = QHBoxLayout(self)
        layout.setContentsMargins(8, 4, 8, 4)
        layout.setSpacing(6)

        self.input_entry = QLineEdit()
        self.input_entry.setPlaceholderText("和伊蕾娜说点什么...")
        self.input_entry.setStyleSheet("""
            QLineEdit {
                background: transparent;
                color: #ffffff;
                border: none;
                padding: 2px;
                font-family: 'LXGW WenKai', 'Segoe UI', 'PingFang SC', sans-serif;
                font-size: 13px;
            }
        """)
        layout.addWidget(self.input_entry, stretch=1)

        self.send_btn = QPushButton("发送")
        self.send_btn.setStyleSheet("""
            QPushButton {
                background: #e94560;
                color: white;
                border: none;
                border-radius: 11px;
                padding: 3px 12px;
                font-family: 'LXGW WenKai', 'Segoe UI', 'PingFang SC', sans-serif;
                font-size: 12px;
                font-weight: bold;
            }
            QPushButton:hover {
                background: #ff6b81;
            }
        """)
        layout.addWidget(self.send_btn)
