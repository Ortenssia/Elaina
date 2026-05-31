# -*- coding: utf-8 -*-
import html
import re
import time
import threading
from urllib.parse import unquote
from PySide6.QtCore import Qt, QTimer, QPoint, QPropertyAnimation, QEasingCurve, Signal, QParallelAnimationGroup
from PySide6.QtWidgets import (
    QWidget, QFrame, QVBoxLayout, QHBoxLayout, QPushButton, QLineEdit, QLabel,
    QGraphicsOpacityEffect, QStyle, QDialog, QTabWidget, QTableWidget,
    QTableWidgetItem, QTextEdit, QHeaderView, QMessageBox, QCheckBox
)
from PySide6.QtGui import QFont, QColor, QIcon, QCursor, QTextDocument
from Main.utils import PROJ


class SpeechBubble(QWidget):
    def __init__(self, parent=None, is_user=False):
        super().__init__(parent)
        self.companion = parent
        self.is_user = is_user
        self.setObjectName("SpeechBubble")
        self.setWindowFlags(
            Qt.WindowType.FramelessWindowHint |
            Qt.WindowType.WindowStaysOnTopHint |
            Qt.WindowType.Tool
        )
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
        self.setAttribute(Qt.WidgetAttribute.WA_ShowWithoutActivating, True)
        
        # Setup opacity effect for smooth fading on the shell widget
        self.opacity_effect = QGraphicsOpacityEffect(self)
        self.setGraphicsEffect(self.opacity_effect)
        self.opacity_effect.setOpacity(0.0)
        
        # Layout directly on SpeechBubble
        self.layout = QVBoxLayout(self)
        self.layout.setContentsMargins(13, 10, 13, 10)
        self.layout.setSizeConstraint(QVBoxLayout.SizeConstraint.SetNoConstraint)
        
        # Text label (rich text)
        self.label = QLabel(self)
        self.label.setWordWrap(True)
        self.label.setTextFormat(Qt.TextFormat.RichText)
        self.label.setAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignTop)
        self.label.setStyleSheet("background: transparent; border: none;")
        self.layout.addWidget(self.label)
        
        self.font_family = "LXGW WenKai, Microsoft YaHei UI, sans-serif"
        
        # Auto-fade timer
        self.fade_timer = QTimer(self)
        self.fade_timer.setSingleShot(True)
        self.fade_timer.timeout.connect(self.fade_out)

        self.hard_hide_timer = QTimer(self)
        self.hard_hide_timer.setSingleShot(True)
        self.hard_hide_timer.timeout.connect(self.force_hide)
        
        self.setCursor(Qt.CursorShape.PointingHandCursor)

    def mouseDoubleClickEvent(self, event):
        self.fade_out()
        event.accept()

    def show_text(self, text: str, anchor: QPoint, width: int = 300, is_user: bool = False, auto_fade: bool = True, is_interaction: bool = False):
        text = self._normalize_text(text)
        if not text:
            self.fade_out()
            return

        self.is_user = is_user
        if is_interaction:
            width = min(width, 260)
        self.width_limit = width
        self.fade_timer.stop()
        self.hard_hide_timer.stop()
        self.is_interaction = is_interaction
        self.setMinimumSize(0, 0)
        self.setMaximumSize(16777215, 16777215)
        
        if not self.is_user:
            text_color = "#1a1a2e"
            font_weight = "bold"
        else:
            text_color = "#ffffff"
            font_weight = "bold"
        
        # Format text to bold and nice line spacing
        escaped_text = html.escape(text).replace("\n", "<br>")
        formatted_text = f"<div style='font-family: {self.font_family}; font-size: 13.5px; font-weight: {font_weight}; line-height: 1.35; color: {text_color};'>{escaped_text}</div>"
        
        doc = QTextDocument()
        doc.setHtml(formatted_text)
        ideal_width = int(doc.idealWidth()) + 26
        actual_width = min(width, max(120, ideal_width))

        doc.setTextWidth(actual_width - 26)
        text_height = int(doc.size().height())

        self.label.setText(formatted_text)
        self.label.setFixedWidth(actual_width - 26)
        self.label.setFixedHeight(text_height)

        self.setFixedWidth(actual_width)
        self.setFixedHeight(text_height + 20)
        self.move(anchor.x(), anchor.y())

        self.show()
        self.fade_in()
        self.update() # Force repaint

        if is_interaction:
            has_voice = False
            if self.companion is not None:
                voice_btn = getattr(getattr(self.companion, "toolbar", None), "voice_btn", None)
                has_voice = bool(getattr(self.companion, "voice_enabled", False) and voice_btn and voice_btn.isChecked())
            if has_voice:
                self.fade_timer.stop()
                self.hard_hide_timer.stop()
            else:
                self.fade_timer.start(1600)
                self.hard_hide_timer.start(2200)
        else:
            if auto_fade:
                # Dynamic read duration: 3.5s baseline + 0.08s per character, capped at 12s
                duration_ms = int(max(3500, min(12000, 3500 + len(text) * 80)))
                self.fade_timer.start(duration_ms)
            else:
                # Proportional failsafe timeout: minimum 16s, self-adjusting for long texts
                failsafe_ms = int(max(16000, len(text) * 150))
                self.fade_timer.start(failsafe_ms)

    def start_stream(self, anchor: QPoint, width: int = 300, is_user: bool = False):
        self.is_user = is_user
        self.width_limit = width
        self.show_text("...", anchor, width, is_user)
        self.fade_timer.stop()

    def update_stream(self, text: str, anchor: QPoint):
        text = self._normalize_text(text)
        if not text.strip():
            return
        
        if not self.is_user:
            text_color = "#1a1a2e"
            font_weight = "bold"
        else:
            text_color = "#ffffff"
            font_weight = "bold"
            
        width = getattr(self, "width_limit", 300)
        self.setMinimumSize(0, 0)
        self.setMaximumSize(16777215, 16777215)
        escaped_text = html.escape(text).replace("\n", "<br>")
        formatted_text = f"<div style='font-family: {self.font_family}; font-size: 13.5px; font-weight: {font_weight}; line-height: 1.35; color: {text_color};'>{escaped_text}</div>"
        
        doc = QTextDocument()
        doc.setHtml(formatted_text)
        ideal_width = int(doc.idealWidth()) + 26
        actual_width = min(width, max(120, ideal_width))

        doc.setTextWidth(actual_width - 26)
        text_height = int(doc.size().height())

        self.label.setText(formatted_text)
        self.label.setFixedWidth(actual_width - 26)
        self.label.setFixedHeight(text_height)

        self.setFixedWidth(actual_width)
        self.setFixedHeight(text_height + 20)
        self.move(anchor.x(), anchor.y())
        self.update() # Force repaint

    def finish_stream(self):
        raw_text = self.label.text()
        clean_text = re.sub(r'<[^<]+?>', '', raw_text)
        duration_ms = int(max(3500, min(12000, 3500 + len(clean_text) * 80)))
        self.fade_timer.start(duration_ms)

    def paintEvent(self, event):
        from PySide6.QtGui import QPainter, QPainterPath, QPen, QLinearGradient, QColor
        painter = QPainter(self)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)
        
        # Draw background and border with rounded corners
        if not self.is_user:
            # Elaina: Glassmorphic silver/white gradient
            grad = QLinearGradient(0, 0, self.width(), self.height())
            grad.setColorAt(0, QColor(240, 240, 245, 235)) # 0.92 opacity
            grad.setColorAt(1, QColor(200, 200, 210, 235))
            border_color = QColor(255, 255, 255, 150) # 0.6 opacity
        else:
            # User: Glassmorphic blue-indigo gradient
            grad = QLinearGradient(0, 0, self.width(), self.height())
            grad.setColorAt(0, QColor(26, 26, 46, 230)) # 0.90 opacity
            grad.setColorAt(1, QColor(15, 32, 67, 230))
            border_color = QColor(233, 69, 96, 150) # 0.6 opacity
            
        rect = self.rect().adjusted(1, 1, -1, -1)
        
        path = QPainterPath()
        path.addRoundedRect(rect, 16, 16)
        
        painter.fillPath(path, grad)
        
        pen = QPen(border_color, 1.5)
        painter.setPen(pen)
        painter.drawPath(path)

    def fade_in(self):
        self.anim = QPropertyAnimation(self.opacity_effect, b"opacity")
        self.anim.setDuration(250)
        self.anim.setStartValue(self.opacity_effect.opacity())
        self.anim.setEndValue(1.0)
        self.anim.setEasingCurve(QEasingCurve.Type.OutCubic)
        self.anim.start()

    def fade_out(self):
        self.fade_timer.stop()
        self.anim = QPropertyAnimation(self.opacity_effect, b"opacity")
        self.anim.setDuration(400)
        self.anim.setStartValue(self.opacity_effect.opacity())
        self.anim.setEndValue(0.0)
        self.anim.setEasingCurve(QEasingCurve.Type.InCubic)
        self.anim.finished.connect(self.hide)
        self.anim.start()

    def force_hide(self):
        self.fade_timer.stop()
        self.hard_hide_timer.stop()
        if hasattr(self, "anim"):
            self.anim.stop()
        self.opacity_effect.setOpacity(0.0)
        self.hide()

    @staticmethod
    def _normalize_text(text: str) -> str:
        text = html.unescape(str(text or ""))
        if re.search(r"%[0-9A-Fa-f]{2}", text):
            decoded = unquote(text)
            if decoded.strip():
                text = decoded
        text = text.replace("\r\n", "\n").replace("\r", "\n")
        text = re.sub(r"[ \t]+\n", "\n", text)
        text = re.sub(r"\n[ \t]+", "\n", text)
        text = re.sub(r"\n{2,}", "\n", text)
        text = re.sub(r"[ \t]{2,}", " ", text)
        return text.strip()
