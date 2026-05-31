# -*- coding: utf-8 -*-
from __future__ import annotations

import json
import math
import random
import time
from pathlib import Path
from typing import Any

from PySide6.QtCore import Qt, Signal, QTimer
from PySide6.QtOpenGLWidgets import QOpenGLWidget
from PySide6.QtWidgets import QWidget
from PySide6.QtGui import (
    QPainter, QPixmap, QImage, QRadialGradient, QBrush, QColor,
    QPen, QPainterPath, QTransform
)

HEAD_KEYWORDS = {
    "face", "eyebrow", "eyelash", "irides", "eyewhite", "eyewear",
    "ears", "nose", "mouth", "cheek", "blush",
    "眼", "眉", "嘴", "鼻", "脸", "耳",
}
BODY_KEYWORDS = {
    "neck", "topwear", "bottomwear", "legwear", "footwear",
    "handwear", "objects", "body", "torso", "arm", "hand", "leg",
    "脖", "颈", "衣", "裙", "腿", "脚", "鞋", "手", "身体",
}


class PSDCanvas(QWidget):
    """A standard 2D QWidget overlay to draw PSD layers cleanly, avoiding OpenGL driver glitches."""
    def __init__(self, parent_widget: Live2DWidget) -> None:
        super().__init__(parent_widget)
        self.widget = parent_widget
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
        self.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents, True)  # Clicks pass through to Live2DWidget

    def paintEvent(self, event) -> None:
        self.widget.paint_psd_on_canvas(self)


class Live2DWidget(QOpenGLWidget):
    """Unified Qt widget supporting standard Live2D models (.model3.json) and 2.5D PSD layered models (.psd)."""
    psd_loaded_sig = Signal(list, list)  # layers_data, frame_size

    def __init__(self, model_path: str | Path, parent: Any = None) -> None:
        super().__init__(parent)
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
        self.setAutoFillBackground(False)
        self.model_path = Path(model_path)
        self.companion = parent
        
        # Common Live2D/PSD fields
        self._model: Any = None
        self._live2d: Any = None
        self._mouth_open = 0.0
        self._mouth_visual = 0.0
        self._tilt_x = 0.0
        self._tilt_y = 0.0
        self._blink_next_at = time.time() + random.uniform(2.2, 4.8)
        self._blink_start = 0.0
        self._blink_duration = 0.16
        self._motion_group = "Idle"
        self._motion_start = 0.0
        self._motion_duration = 0.9
        self._transient_mood = ""
        self._transient_mood_until = 0.0
        self._breath_phase = random.uniform(0.0, math.tau)

        # PSD Engine specific fields
        self._is_psd_mode = self.model_path.suffix.lower() == ".psd"
        self._psd_layers: list[dict] = []
        self._psd_frame_size = [1280, 1280]
        self._psd_opacity = 0.0
        self._psd_loading = False

        # Child 2D canvas widget to draw PSD layers glitch-free
        self._psd_canvas = PSDCanvas(self)
        self._psd_canvas.setGeometry(0, 0, self.width(), self.height())
        if self._is_psd_mode:
            self._psd_canvas.show()
        else:
            self._psd_canvas.hide()

        # Connect internal signal for thread-safe UI updating
        self.psd_loaded_sig.connect(self._on_psd_loaded)

        self._fade_timer = QTimer(self)
        self._fade_timer.setInterval(16)  # ~60fps fade
        self._fade_timer.timeout.connect(self._fade_step)

        self._physics_timer = QTimer(self)
        self._physics_timer.setInterval(16)  # ~60fps physics / wind sway
        self._physics_timer.timeout.connect(self.update)

    def resizeEvent(self, event) -> None:
        super().resizeEvent(event)
        if hasattr(self, "_psd_canvas"):
            self._psd_canvas.setGeometry(0, 0, self.width(), self.height())

    def update(self) -> None:
        super().update()
        if hasattr(self, "_psd_canvas") and self._is_psd_mode:
            self._psd_canvas.update()

    def initializeGL(self) -> None:
        if self._is_psd_mode:
            # Under PSD mode, we skip standard Cubism GL setup
            self._async_load_psd(self.model_path)
            self._physics_timer.start()
            return

        try:
            import live2d.v3 as live2d

            self._live2d = live2d
            if hasattr(live2d, "init"):
                live2d.init()
            self.load_model(self.model_path)
        except Exception as exc:
            print(f"[Live2DWidget] Live2D initialization skipped: {exc}")

    def resizeGL(self, width: int, height: int) -> None:
        if not self._is_psd_mode and self._model and hasattr(self._model, "Resize"):
            self._model.Resize(width, height)

    def paintGL(self) -> None:
        # Standard Live2D GL drawing
        if self._is_psd_mode or not self._model:
            return
        try:
            if hasattr(self._model, "Update"):
                self._model.Update()
            if hasattr(self._model, "Draw"):
                self._model.Draw()
        except Exception as exc:
            print(f"[Live2DWidget] Draw failed: {exc}")

    def paintEvent(self, event) -> None:
        if self._is_psd_mode:
            pass
        else:
            super().paintEvent(event)

    # ---------- PSD 2.5D CUSTOM RENDERING ENGINE ----------
    def paint_psd_on_canvas(self, canvas_widget: QWidget) -> None:
        painter = QPainter(canvas_widget)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)
        painter.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform)

        if not self._psd_layers:
            painter.end()
            return

        c_w, c_h = self._psd_frame_size

        # Fit original canvas maintaining aspect ratio
        scale = min(self.width() / c_w, self.height() / c_h)
        offset_x = (self.width() - c_w * scale) / 2
        offset_y = (self.height() - c_h * scale) / 2

        # 2.5D parallax coordinates.
        # See-through PSD slices are flat cut-outs, not a rigged skeleton. Keep
        # depth offsets subtle so connected body parts do not visually detach.
        focus_depth = 0.55
        max_shift_x = 8.0
        max_shift_y = 5.0

        painter.setOpacity(self._psd_opacity)

        face_bounds = None
        mouth_bounds = None

        t = time.time()
        blink_scale_y = self._blink_scale(t)
        breath_offset, breath_expand = self._breath_values(t)
        motion = self._motion_values(t)
        visual_mood = self._visual_mood(t)
        self._mouth_visual += (self._mouth_open - self._mouth_visual) * (
            0.50 if self._mouth_open > self._mouth_visual else 0.24
        )

        for layer in self._psd_layers:
            if not layer.get("visible", True):
                continue
            d = layer.get("shift_depth", layer["depth"])

            # Shift is proportional to depth offset relative to focus depth
            shift_x = (focus_depth - d) * max_shift_x * (self._tilt_x / 30.0)
            shift_y = (focus_depth - d) * max_shift_y * (self._tilt_y / 30.0)

            # Original PSD layer bounds
            lx = layer["x"]
            ly = layer["y"]
            lw = layer["w"]
            lh = layer["h"]

            # Scaled and shifted draw coordinates
            draw_x = offset_x + (lx + shift_x) * scale
            draw_y = offset_y + (ly + shift_y) * scale
            draw_w = lw * scale
            draw_h = lh * scale

            name_lower = layer["name"].lower().strip()

            is_mouth = "mouth" in name_lower or "嘴" in name_lower
            is_eyebrow = "eyebrow" in name_lower or "眉" in name_lower
            is_eye = any(k in name_lower for k in ("eyelash", "irides", "eyewhite", "眼")) and "eyebrow" not in name_lower

            # Apply breathing vertical shift. PSD slices are not rigged, so the
            # body expansion stays deliberately small while the head gets a
            # soft counter-bob.
            is_head_layer = any(kw in name_lower for kw in HEAD_KEYWORDS) or "hair" in name_lower or "发" in name_lower or "髪" in name_lower
            if is_head_layer:
                draw_x += motion["head_x"] * scale
                draw_y += (breath_offset * 0.55 + motion["head_y"]) * scale
            else:
                if any(kw in name_lower for kw in BODY_KEYWORDS):
                    original_h = draw_h
                    draw_h = draw_h * (1.0 + breath_expand * 0.006)
                    draw_y -= (draw_h - original_h) * 0.42
                draw_y += (breath_offset * 0.22 + motion["body_y"]) * scale

            # Capture face layer bounds for drawing mood overlays
            if name_lower == "face" or name_lower == "脸":
                face_bounds = (draw_x, draw_y, draw_w, draw_h)
            elif not face_bounds and ("face" in name_lower or "脸" in name_lower) and "shadow" not in name_lower and "eyebrow" not in name_lower and "eyelash" not in name_lower:
                face_bounds = (draw_x, draw_y, draw_w, draw_h)

            if is_eyebrow:
                draw_y += self._eyebrow_offset(visual_mood, self._mouth_visual) * scale

            # Eye blinking vertical scaling (applied to eyelashes and irides/pupils/whites)
            if is_eye:
                mood_squint = 0.94 if visual_mood in ("Happy", "Teasing", "Proud") else 1.0
                if visual_mood in ("Sulking", "Sad", "Depressed"):
                    mood_squint = 0.90
                center_y = draw_y + draw_h / 2
                draw_h = draw_h * blink_scale_y * mood_squint
                draw_y = center_y - draw_h / 2

            # Mouth dynamic vertical scaling (Lip-sync simulation)
            if is_mouth:
                base_scale_w = 1.0 + 0.15 * self._mouth_visual
                base_scale_h = 1.0 + 0.45 * self._mouth_visual
                original_w = draw_w
                original_h = draw_h
                draw_w = max(draw_w * base_scale_w, 4.0 * scale)
                draw_h = max(draw_h * base_scale_h, 1.2 * scale)
                draw_x -= (draw_w - original_w) / 2.0
                draw_y -= (draw_h - original_h) / 2.0
                mouth_bounds = (draw_x, draw_y, draw_w, draw_h)

            # Apply local wind shear physics transform to hair layers
            is_hair = "hair" in name_lower or "发" in name_lower or "髪" in name_lower
            if is_hair:
                painter.save()
                # Sinusoidal wind sway shear factor
                shx = 0.03 * math.sin(t * 2.5) + 0.01 * math.sin(t * 6.0)
                
                # Shear around the top-center of the hair layer
                anchor_x = draw_x + draw_w / 2
                anchor_y = draw_y
                
                transform = QTransform()
                transform.translate(anchor_x, anchor_y)
                transform.shear(shx, 0.0)
                transform.translate(-anchor_x, -anchor_y)
                painter.setTransform(transform, combine=True)

            if is_mouth:
                painter.save()
                opacity = max(0.0, 1.0 - (self._mouth_visual / 0.3))
                painter.setOpacity(opacity)

            painter.drawPixmap(draw_x, draw_y, draw_w, draw_h, layer["pixmap"])

            if is_mouth:
                painter.restore()

            if is_hair:
                painter.restore()

        if mouth_bounds:
            self._draw_procedural_mouth(painter, mouth_bounds, face_bounds, self._mouth_visual, visual_mood)

        # Render procedural vector anime mood overlays
        if face_bounds and self.companion:
            fx, fy, fw, fh = face_bounds

            if visual_mood in ("Happy", "Teasing", "Proud"):
                # Draw soft pink cheek blush
                lc_x = fx + fw * 0.3
                lc_y = fy + fh * 0.65
                rc_x = fx + fw * 0.7
                rc_y = fy + fh * 0.65
                rx = fw * 0.12
                ry = fh * 0.06

                # Left Cheek
                grad_l = QRadialGradient(lc_x, lc_y, rx)
                grad_l.setColorAt(0.0, QColor(255, 120, 140, 180))
                grad_l.setColorAt(1.0, QColor(255, 120, 140, 0))
                painter.setBrush(QBrush(grad_l))
                painter.setPen(Qt.PenStyle.NoPen)
                painter.drawEllipse(lc_x - rx, lc_y - ry, rx * 2, ry * 2)

                # Right Cheek
                grad_r = QRadialGradient(rc_x, rc_y, rx)
                grad_r.setColorAt(0.0, QColor(255, 120, 140, 180))
                grad_r.setColorAt(1.0, QColor(255, 120, 140, 0))
                painter.setBrush(QBrush(grad_r))
                painter.drawEllipse(rc_x - rx, rc_y - ry, rx * 2, ry * 2)

            elif visual_mood == "Angry":
                # Draw red anger mark 💢 on top-right temple forehead
                ax = fx + fw * 0.8
                ay = fy + fh * 0.35
                r = fw * 0.07

                painter.save()
                pen = QPen(QColor(230, 40, 70, 220), 2.5)
                pen.setCapStyle(Qt.PenCapStyle.RoundCap)
                painter.setPen(pen)
                painter.setBrush(Qt.BrushStyle.NoBrush)

                # Draw 4 arcs
                painter.drawArc(ax - r, ay - r, r, r, 0 * 16, 90 * 16)
                painter.drawArc(ax + r/2, ay - r, r, r, 90 * 16, 90 * 16)
                painter.drawArc(ax - r, ay + r/2, r, r, 270 * 16, 90 * 16)
                painter.drawArc(ax + r/2, ay + r/2, r, r, 180 * 16, 90 * 16)

                # Connect curves with lines
                painter.drawLine(ax - r, ay - r/2, ax - r/2, ay - r/2)
                painter.drawLine(ax - r/2, ay - r/2, ax - r/2, ay - r)
                painter.drawLine(ax + r, ay - r/2, ax + r/2, ay - r/2)
                painter.drawLine(ax + r/2, ay - r/2, ax + r/2, ay - r)
                painter.drawLine(ax - r, ay + r/2, ax - r/2, ay + r/2)
                painter.drawLine(ax - r/2, ay + r/2, ax - r/2, ay + r)
                painter.drawLine(ax + r, ay + r/2, ax + r/2, ay + r/2)
                painter.drawLine(ax + r/2, ay + r/2, ax + r/2, ay + r)

                painter.restore()

            elif visual_mood in ("Sulking", "Sad", "Depressed"):
                # Draw light blue sweat drop on top-left temple and parallel shading lines
                sx = fx + fw * 0.2
                sy = fy + fh * 0.35
                sw = fw * 0.08
                sh = fh * 0.15

                painter.save()
                painter.setRenderHint(QPainter.RenderHint.Antialiasing)

                # Sweat drop path
                path = QPainterPath()
                path.moveTo(sx, sy - sh / 2)
                path.cubicTo(sx - sw / 2, sy + sh / 4, sx - sw / 2, sy + sh / 2, sx, sy + sh / 2)
                path.cubicTo(sx + sw / 2, sy + sh / 2, sx + sw / 2, sy + sh / 4, sx, sy - sh / 2)

                painter.setPen(QPen(QColor(100, 180, 255, 220), 1.5))
                painter.setBrush(QColor(150, 220, 255, 160))
                painter.drawPath(path)

                # 3 parallel black/dark shading lines
                pen_line = QPen(QColor(30, 50, 100, 140), 1.5)
                painter.setPen(pen_line)
                line_spacing = fw * 0.04
                painter.drawLine(sx - line_spacing, sy - sh/2, sx - line_spacing, sy + sh)
                painter.drawLine(sx, sy - sh/2, sx, sy + sh * 1.2)
                painter.drawLine(sx + line_spacing, sy - sh/2, sx + line_spacing, sy + sh)

                painter.restore()

        painter.end()

    def _blink_scale(self, now: float) -> float:
        if self._blink_start <= 0.0 and now >= self._blink_next_at:
            self._blink_start = now
            self._blink_duration = random.uniform(0.13, 0.19)

        if self._blink_start > 0.0:
            progress = (now - self._blink_start) / max(self._blink_duration, 0.01)
            if progress < 1.0:
                closed = math.sin(math.pi * progress) ** 0.72
                return max(0.14, 1.0 - 0.90 * closed)

            double_blink = random.random() < 0.18
            self._blink_start = 0.0
            self._blink_next_at = now + (random.uniform(0.16, 0.28) if double_blink else random.uniform(2.4, 5.8))

        return 1.0

    def _breath_values(self, now: float) -> tuple[float, float]:
        phase = now * (math.tau / 3.8) + self._breath_phase
        smooth_wave = math.sin(phase) * 0.82 + math.sin(phase * 2.0 + 0.8) * 0.18
        breath_offset = 1.05 * smooth_wave
        breath_expand = max(0.0, smooth_wave)
        return breath_offset, breath_expand

    def _motion_values(self, now: float) -> dict[str, float]:
        elapsed = now - self._motion_start
        if elapsed < 0.0 or elapsed > self._motion_duration:
            return {"head_x": 0.0, "head_y": 0.0, "body_y": 0.0}

        progress = elapsed / max(self._motion_duration, 0.01)
        pulse = math.sin(math.pi * progress) * (1.0 - 0.18 * progress)
        group = self._motion_group
        if group == "Tap":
            return {"head_x": 0.0, "head_y": -4.5 * pulse, "body_y": -1.8 * pulse}
        if group == "Flick":
            sway = math.sin(math.tau * progress * 1.15)
            return {"head_x": 4.2 * sway * pulse, "head_y": -1.3 * pulse, "body_y": 0.0}
        if group == "Idle":
            return {"head_x": 0.0, "head_y": -1.2 * pulse, "body_y": -0.4 * pulse}
        return {"head_x": 0.0, "head_y": 0.0, "body_y": 0.0}

    def _visual_mood(self, now: float) -> str:
        if self._transient_mood and now < self._transient_mood_until:
            return self._transient_mood
        self._transient_mood = ""
        return getattr(self.companion, "current_mood", "Normal") if self.companion else "Normal"

    @staticmethod
    def _eyebrow_offset(mood: str, mouth_open: float) -> float:
        if mood in ("Happy", "Teasing", "Proud"):
            return -1.2 - mouth_open * 0.8
        if mood == "Angry":
            return 1.0
        if mood in ("Sulking", "Sad", "Depressed"):
            return 1.4
        return -mouth_open * 0.35

    def _draw_procedural_mouth(
        self,
        painter: QPainter,
        mouth_bounds: tuple[float, float, float, float],
        face_bounds: tuple[float, float, float, float] | None,
        open_amount: float,
        mood: str,
    ) -> None:
        if open_amount <= 0.08:
            return

        mx, my, mw, mh = mouth_bounds
        smile = mood in ("Happy", "Teasing", "Proud")

        if face_bounds:
            _fx, _fy, fw, fh = face_bounds
            min_w = fw * 0.035
            min_h = fh * 0.010
            # Calculate mouth width stably based on face width (9%) rather than cropped layer bounds
            width = fw * 0.09 * (1.0 - open_amount * 0.08)
            if open_amount <= 0.16:
                width *= 0.82 if smile else 0.70
            height = width * 0.55 * open_amount
        else:
            min_w = mw
            min_h = mh
            width = max(mw * 0.46, min_w)
            if open_amount <= 0.16:
                width *= 0.82 if smile else 0.70
            height = max(mh * (0.18 + open_amount * 0.45), min_h * (0.35 + open_amount * 0.85))

        cx = mx + mw / 2.0
        cy = my + mh / 2.0
        lower_y = cy + height * (0.30 + 0.28 * min(1.0, open_amount))
        curve_y = cy - height * (0.35 if smile else 0.20)

        # Closed path representing the open mouth cavity
        cavity_path = QPainterPath()
        cavity_path.moveTo(cx - width * 0.45, cy)
        cavity_path.cubicTo(cx - width * 0.18, curve_y, cx + width * 0.18, curve_y, cx + width * 0.45, cy)
        cavity_path.cubicTo(cx + width * 0.18, lower_y + height * 0.14, cx - width * 0.18, lower_y + height * 0.14, cx - width * 0.45, cy)
        cavity_path.closeSubpath()

        painter.save()
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)

        # 1. Draw filled mouth cavity
        if open_amount > 0.09:
            # Soft warm red/pink mouth cavity
            cavity_color = QColor(220, 100, 120, int(150 + 105 * min(1.0, open_amount)))
            painter.setBrush(QBrush(cavity_color))
            painter.setPen(Qt.PenStyle.NoPen)
            painter.drawPath(cavity_path)

            # 2. Draw upper teeth (white arch) clipped inside cavity
            teeth_path = QPainterPath()
            teeth_path.moveTo(cx - width * 0.35, cy + height * 0.04)
            teeth_y = cy + height * 0.12
            teeth_path.cubicTo(cx - width * 0.15, teeth_y, cx + width * 0.15, teeth_y, cx + width * 0.35, cy + height * 0.04)
            teeth_path.lineTo(cx + width * 0.35, cy + height * 0.01)
            teeth_path.lineTo(cx - width * 0.35, cy + height * 0.01)
            teeth_path.closeSubpath()

            painter.save()
            painter.setClipPath(cavity_path)
            painter.setBrush(QColor(255, 255, 255, 240))
            painter.drawPath(teeth_path)
            painter.restore()

            # 3. Draw tongue (light pink oval) clipped inside cavity
            tongue_path = QPainterPath()
            tongue_cx = cx
            tongue_cy = lower_y + height * 0.05
            tongue_rx = width * 0.22
            tongue_ry = height * 0.18
            tongue_path.addEllipse(tongue_cx - tongue_rx, tongue_cy - tongue_ry, tongue_rx * 2, tongue_ry * 2)

            painter.save()
            painter.setClipPath(cavity_path)
            painter.setBrush(QColor(255, 140, 160, 220))
            painter.drawPath(tongue_path)
            painter.restore()

        # 4. Draw upper lip outline
        pen_color = QColor(92, 52, 68, int(180 + 75 * min(1.0, open_amount)))
        pen_width = max(1.0, width * 0.045)
        
        pen = QPen(pen_color, pen_width)
        pen.setCapStyle(Qt.PenCapStyle.RoundCap)
        painter.setPen(pen)
        painter.setBrush(Qt.BrushStyle.NoBrush)

        upper_path = QPainterPath()
        upper_path.moveTo(cx - width * 0.45, cy)
        upper_path.cubicTo(cx - width * 0.18, curve_y, cx + width * 0.18, curve_y, cx + width * 0.45, cy)
        painter.drawPath(upper_path)

        # 5. Draw lower lip outline
        if open_amount > 0.09:
            lower_pen = QPen(pen_color, pen_width * 0.8)
            lower_pen.setCapStyle(Qt.PenCapStyle.RoundCap)
            painter.setPen(lower_pen)

            lower_lip_path = QPainterPath()
            lower_lip_path.moveTo(cx - width * 0.28, lower_y)
            lower_lip_path.cubicTo(
                cx - width * 0.10,
                lower_y + height * 0.14,
                cx + width * 0.10,
                lower_y + height * 0.14,
                cx + width * 0.28,
                lower_y,
            )
            painter.drawPath(lower_lip_path)

        painter.restore()

    def hit_test(self, px, py) -> str | None:
        """Determines which visible layer (non-transparent pixel) is clicked at (px, py)."""
        if not self._is_psd_mode:
            return None

        c_w, c_h = self._psd_frame_size
        scale = min(self.width() / c_w, self.height() / c_h)
        offset_x = (self.width() - c_w * scale) / 2
        offset_y = (self.height() - c_h * scale) / 2

        focus_depth = 0.55
        max_shift_x = 8.0
        max_shift_y = 5.0

        # Traverse layers from front to back (reverse order of sorted back-to-front layers)
        for lay in reversed(self._psd_layers):
            d = lay.get("shift_depth", lay["depth"])
            shift_x = (focus_depth - d) * max_shift_x * (self._tilt_x / 30.0)
            shift_y = (focus_depth - d) * max_shift_y * (self._tilt_y / 30.0)

            draw_x = offset_x + (lay["x"] + shift_x) * scale
            draw_y = offset_y + (lay["y"] + shift_y) * scale
            draw_w = lay["w"] * scale
            draw_h = lay["h"] * scale

            # Simple bounding box overlap check first
            if draw_x <= px <= draw_x + draw_w and draw_y <= py <= draw_y + draw_h:
                qimg = lay.get("qimage")
                if qimg:
                    # Convert to QImage pixel index
                    img_x = int((px - draw_x) / scale)
                    img_y = int((py - draw_y) / scale)

                    if 0 <= img_x < qimg.width() and 0 <= img_y < qimg.height():
                        # Alpha value transparency check
                        if qimg.pixelColor(img_x, img_y).alpha() > 30:
                            return lay["name"]
        return None
    def load_model(self, model_path: str | Path) -> None:
        self.model_path = Path(model_path)
        self._is_psd_mode = self.model_path.suffix.lower() == ".psd"

        if self._is_psd_mode:
            self._model = None
            self._psd_opacity = 0.0
            self._psd_layers = []
            self.update()
            self._async_load_psd(self.model_path)
            self._physics_timer.start()
            if hasattr(self, "_psd_canvas"):
                self._psd_canvas.show()
                self._psd_canvas.raise_()
        else:
            self._psd_layers = []
            self._fade_timer.stop()
            self._physics_timer.stop()
            if hasattr(self, "_psd_canvas"):
                self._psd_canvas.hide()

            if not self._live2d:
                try:
                    import live2d.v3 as live2d
                    self._live2d = live2d
                    if hasattr(live2d, "init"):
                        live2d.init()
                except Exception as exc:
                    print(f"[Live2DWidget] Live2D init failed on runtime load: {exc}")
                    return

            try:
                model_cls = getattr(self._live2d, "LAppModel", None)
                if model_cls is None:
                    return
                model = model_cls()
                if hasattr(model, "LoadModelJson"):
                    model.LoadModelJson(str(self.model_path))
                self._model = model
                self.resizeGL(max(self.width(), 1), max(self.height(), 1))
                self.update()
            except Exception as exc:
                print(f"[Live2DWidget] Live2D Model load failed: {exc}")
                self._model = None

    def _async_load_psd(self, model_path: Path):
        if self._psd_loading:
            return
        self._psd_loading = True

        cache_dir = model_path.parent / f"{model_path.stem}_cache_v3"
        layout_path = cache_dir / "model_layout.json"
        
        # Auto-clean old cache with null characters or shrunk mouth, or if PSD has been modified
        cache_exists = cache_dir.exists() and layout_path.exists()
        if cache_exists:
            try:
                # Force rebuild if the PSD file is newer than the cache layout
                if model_path.stat().st_mtime > layout_path.stat().st_mtime:
                    print(f"[PSD Loading] PSD file {model_path.name} is newer than cache. Forcing cache regeneration...")
                    import shutil
                    shutil.rmtree(cache_dir, ignore_errors=True)
                    cache_exists = False
            except Exception as e:
                print(f"[PSD Loading] Error checking PSD modification time: {e}")

        if cache_exists:
            try:
                layout_txt = layout_path.read_text(encoding="utf-8")
                is_old_format = "\\u0000" in layout_txt or "\u0000" in layout_txt
                has_shrunk_mouth = False
                if not is_old_format:
                    try:
                        layout_data = json.loads(layout_txt)
                        for lay in layout_data.get("layers", []):
                            if "mouth" in lay.get("name", "").lower() and lay.get("height", 0) < 2:
                                has_shrunk_mouth = True
                                break
                    except Exception:
                        pass
                if is_old_format or has_shrunk_mouth:
                    print("[PSD Loading] Old or shrunk mouth cache detected. Forcing cache regeneration...")
                    import shutil
                    shutil.rmtree(cache_dir, ignore_errors=True)
                    cache_exists = False
            except Exception:
                pass

        def worker():
            try:
                import json
                from PySide6.QtGui import QImage

                # Load depth configurations
                json_path = model_path.with_suffix(".psd.json")
                parts = {}
                frame_size = [1280, 1280]
                if json_path.exists():
                    try:
                        p_data = json.loads(json_path.read_text(encoding="utf-8"))
                        parts = p_data.get("parts", {})
                        frame_size = p_data.get("frame_size", [1280, 1280])
                    except Exception as je:
                        print(f"[PSD Loading] Error parsing JSON layout: {je}")

                layers_data = []

                if cache_exists:
                    print(f"[PSD Loading] Cache package found. Loading slices from {cache_dir}...")
                    layout = json.loads(layout_path.read_text(encoding="utf-8"))
                    for lay in layout["layers"]:
                        img_path = cache_dir / lay["filename"]
                        if img_path.exists():
                            # QImage loading is thread-safe
                            qimg = QImage(str(img_path))
                            layers_data.append({
                                "name": lay["name"].replace("\u0000", "").replace("\x00", "").strip(),
                                "qimage": qimg,
                                "x": lay["x"],
                                "y": lay["y"],
                                "w": lay["width"],
                                "h": lay["height"],
                                "depth": lay.get("depth", 0.5),
                                "visible": lay.get("visible", True)
                            })
                else:
                    print(f"[PSD Loading] Cache not found. Generating slice package for {model_path.name}...")
                    cache_dir.mkdir(parents=True, exist_ok=True)
                    
                    from psd_tools import PSDImage
                    import numpy as np
                    from PIL import Image

                    psd = PSDImage.open(model_path)
                    manifest_layers = []

                    # NumPy-accelerated vectorized transparent color keying
                    def key_out_background(pil_img, tolerance=15):
                        img_rgba = pil_img.convert("RGBA")
                        arr = np.array(img_rgba)
                        if arr[0, 0, 3] < 50:
                            return pil_img
                        bg_color = arr[0, 0, :3]  # corner pixel background color
                        diff = np.linalg.norm(arr[..., :3] - bg_color[:3], axis=-1)
                        mask = diff < tolerance
                        arr[mask, 3] = 0
                        return Image.fromarray(arr, "RGBA")

                    for idx, layer in enumerate(psd):
                        name_lower = layer.name.lower().strip()
                        is_bg = "background" in name_lower or "reference" in name_lower or "画布" in name_lower
                        if is_bg or layer.width == 0 or layer.height == 0:
                            continue

                        safe_name = "".join(c for c in layer.name if c.isalnum() or c in ('-', '_')).strip()
                        filename = f"{idx:02d}_{safe_name}.png"
                        out_path = cache_dir / filename

                        layer_img = layer.topil().convert("RGBA")
                        arr = np.array(layer_img)
                        non_transparent = np.where(alpha > 40)

                        if non_transparent[0].size > 0 and non_transparent[1].size > 0:
                            ymin, ymax = non_transparent[0].min(), non_transparent[0].max()
                            xmin, xmax = non_transparent[1].min(), non_transparent[1].max()

                            # Expand bounding box by 15 pixels to protect anti-aliasing and soft edges
                            ymin = max(0, ymin - 15)
                            ymax = min(layer_img.height - 1, ymax + 15)
                            xmin = max(0, xmin - 15)
                            xmax = min(layer_img.width - 1, xmax + 15)

                            layer_img = layer_img.crop((xmin, ymin, xmax + 1, ymax + 1))
                            layer_left = int(layer.left + xmin)
                            layer_top = int(layer.top + ymin)
                            layer_width = int(xmax - xmin + 1)
                            layer_height = int(ymax - ymin + 1)
                        else:
                            layer_left = int(layer.left)
                            layer_top = int(layer.top)
                            layer_width = int(layer.width)
                            layer_height = int(layer.height)

                        layer_img.save(out_path, "PNG")

                        # Match layout parts to map depth_median
                        depth_val = 0.5
                        for p_name, p_val in parts.items():
                            if p_name.lower() == name_lower or p_name.lower() in name_lower or name_lower in p_name.lower():
                                depth_val = p_val.get("depth_median", 0.5)
                                break

                        manifest_layers.append({
                            "name": layer.name.replace("\u0000", "").replace("\x00", "").strip(),
                            "filename": filename,
                            "width": layer_width,
                            "height": layer_height,
                            "x": layer_left,
                            "y": layer_top,
                            "z_index": idx,
                            "depth": depth_val,
                            "visible": layer.is_visible()
                        })

                        qimg = QImage(str(out_path))
                        layers_data.append({
                            "name": layer.name.replace("\u0000", "").replace("\x00", "").strip(),
                            "qimage": qimg,
                            "x": layer_left,
                            "y": layer_top,
                            "w": layer_width,
                            "h": layer_height,
                            "depth": depth_val,
                            "visible": layer.is_visible()
                        })

                    # Write manifest cache JSON
                    layout_data = {
                        "model_name": model_path.stem,
                        "canvas_width": psd.width,
                        "canvas_height": psd.height,
                        "layers": manifest_layers
                    }
                    layout_path.write_text(json.dumps(layout_data, indent=2, ensure_ascii=False), encoding="utf-8")
                    print(f"[PSD Loading] Cache package written successfully.")

                self.psd_loaded_sig.emit(layers_data, frame_size)
            except Exception as e:
                print(f"[PSD Loading] Error in background loader thread: {e}")
                self.psd_loaded_sig.emit([], [1280, 1280])

        import threading
        threading.Thread(target=worker, daemon=True).start()
    def _on_psd_loaded(self, layers_data, frame_size):
        from PySide6.QtGui import QPixmap
        self._psd_loading = False
        self._psd_layers = []
        self._psd_frame_size = frame_size

        for lay in layers_data:
            lay["name"] = lay["name"].replace("\u0000", "").replace("\x00", "").strip()

        # Identify stable group depths. Rendering order still uses each layer's
        # own depth, but motion uses rigid groups to avoid cut-out separation.
        face_depth = 0.3568
        body_depth = 0.55
        for lay in layers_data:
            if "face" in lay["name"].lower() or "脸" in lay["name"]:
                face_depth = lay["depth"]
                break
        for lay in layers_data:
            if "topwear" in lay["name"].lower() or "衣" in lay["name"]:
                body_depth = lay["depth"]
                break

        for lay in layers_data:
            pixmap = QPixmap.fromImage(lay["qimage"])
            
            depth = lay["depth"]
            name_lower = lay["name"].lower()
            if "eyebrow" in name_lower or "眉" in name_lower:
                depth = 0.33  # face is 0.356, eyebrow should be drawn after face
            elif "eyewear" in name_lower or "眼镜" in name_lower:
                depth = 0.32  # eyewear should be drawn after face
            elif "mouth" in name_lower or "嘴" in name_lower:
                depth = 0.15  # mouth should be drawn after eyewear and hair!
            elif "nose" in name_lower or "鼻" in name_lower:
                depth = 0.30  # nose should be drawn after mouth
            elif "behind" in name_lower or "后" in name_lower:
                depth = 0.82  # drawn behind body/legs but in front of back hair

            # Keep physically connected regions on the same motion plane. This
            # prevents PSD slices from opening gaps while following the mouse.
            is_hair = "hair" in name_lower or "发" in name_lower or "髪" in name_lower
            if is_hair:
                shift_depth = depth  # Use individual hair depth for gorgeous 2.5D parallax!
            elif any(kw in name_lower for kw in HEAD_KEYWORDS):
                shift_depth = face_depth
            elif any(kw in name_lower for kw in BODY_KEYWORDS):
                shift_depth = body_depth
            else:
                shift_depth = body_depth

            self._psd_layers.append({
                "name": lay["name"],
                "pixmap": pixmap,
                "qimage": lay["qimage"],
                "x": lay["x"],
                "y": lay["y"],
                "w": lay["w"],
                "h": lay["h"],
                "depth": depth,
                "shift_depth": shift_depth,
                "visible": lay.get("visible", True)
            })

        self._psd_layers.sort(key=lambda x: x["depth"], reverse=True)

        # Trigger smooth fade-in
        self._psd_opacity = 0.0
        self._fade_timer.start()
        self.update()

    def _fade_step(self):
        self._psd_opacity += 0.05
        if self._psd_opacity >= 1.0:
            self._psd_opacity = 1.0
            self._fade_timer.stop()
        self.update()

    # ---------- CONTROLLER API CALLS ----------
    def set_mouth_open(self, value: float) -> None:
        self._mouth_open = max(0.0, min(1.0, float(value)))
        if not self._is_psd_mode:
            if self._model and hasattr(self._model, "SetParameterValue"):
                self._model.SetParameterValue("ParamMouthOpenY", self._mouth_open)
        self.update()

    def apply_physics_sway(self, tilt_x: float, tilt_y: float) -> None:
        self._tilt_x = float(tilt_x)
        self._tilt_y = float(tilt_y)
        if not self._is_psd_mode:
            if self._model and hasattr(self._model, "SetParameterValue"):
                self._model.SetParameterValue("ParamAngleX", self._tilt_x)
                self._model.SetParameterValue("ParamAngleY", self._tilt_y)
        self.update()

    def set_transient_expression(self, mood: str, duration: float = 1.6) -> None:
        allowed = {"Normal", "Happy", "Teasing", "Sulking", "Angry", "Proud", "Sad", "Depressed"}
        if mood not in allowed:
            return
        self._transient_mood = mood
        self._transient_mood_until = time.time() + max(0.2, float(duration))
        self.update()

    def play_random_motion(self, group: str) -> None:
        if self._is_psd_mode:
            self._motion_group = group if group in {"Tap", "Flick", "Idle"} else "Idle"
            self._motion_start = time.time()
            self._motion_duration = 0.72 if self._motion_group == "Tap" else 0.95
            self.update()
            return

        # Standard Live2D motion play
        if not self._is_psd_mode and self._model and hasattr(self._model, "StartRandomMotion"):
            self._model.StartRandomMotion(group, 3)
            self.update()
