"""Manual test: PySide6 window renders See-Through layered PSD model in 2.5D."""
import sys
import math
from pathlib import Path

PROJ = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(PROJ / "elaina-py" / "Core"))

from PySide6.QtCore import Qt, QTimer
from PySide6.QtWidgets import QApplication, QMainWindow, QVBoxLayout, QWidget, QLabel
from PySide6.QtGui import QFont, QPalette, QColor
from Loader.config_loader import load_runtime_config
from Loader.model_path_resolver import ModelPathResolver
from Renderer.live2d_widget import Live2DWidget

PSD_PATH = str(ModelPathResolver(PROJ).resolve(load_runtime_config(PROJ / "Config")))


class PSDTestWindow(QMainWindow):
    def __init__(self):
        super().__init__()
        self.setWindowTitle("Elaina 2.5D PSD Renderer Test")
        self.resize(450, 600)
        
        # UI Setup
        central = QWidget()
        central.setObjectName("Central")
        self.setCentralWidget(central)
        
        # Sleek dark background
        central.setStyleSheet("""
            QWidget#Central {
                background: qlineargradient(x1:0, y1:0, x2:0, y2:1, stop:0 #1a1a2e, stop:1 #16213e);
            }
        """)

        layout = QVBoxLayout(central)
        layout.setContentsMargins(10, 10, 10, 10)
        
        # Info labels
        self.title_label = QLabel("Elaina 2.5D PSD Renderer (Siggraph '26)")
        self.title_label.setFont(QFont("Microsoft YaHei UI", 12, QFont.Bold))
        self.title_label.setStyleSheet("color: #e94560;")
        self.title_label.setAlignment(Qt.AlignmentFlag.AlignCenter)
        layout.addWidget(self.title_label)

        self.info_label = QLabel("Move mouse over window to test parallax. Loading PSD...")
        self.info_label.setFont(QFont("Microsoft YaHei UI", 9))
        self.info_label.setStyleSheet("color: #aaa;")
        self.info_label.setAlignment(Qt.AlignmentFlag.AlignCenter)
        layout.addWidget(self.info_label)

        # 2.5D Widget
        self.l2d = Live2DWidget(PSD_PATH, self)
        layout.addWidget(self.l2d, stretch=1)

        # Simulation states
        self.timer_count = 0
        self.current_mood = "Normal"
        self.voice_enabled = False
        
        # Timer to update status and simulate lip sync and mood cycling
        self.sim_timer = QTimer(self)
        self.sim_timer.timeout.connect(self.simulate_states)
        self.sim_timer.start(16)  # 60 FPS

        self.setMouseTracking(True)
        central.setMouseTracking(True)
        self.l2d.setMouseTracking(True)

        # Trigger automatic window grab after 4 seconds
        QTimer.singleShot(4000, self.grab_screenshot)
        # Trigger automatic quit after 5 seconds for automated testing
        QTimer.singleShot(5000, QApplication.quit)

    def grab_screenshot(self):
        # Grabs the actual 2D canvas overlay containing the composted layers
        if hasattr(self.l2d, "_psd_canvas") and self.l2d._is_psd_mode:
            pix = self.l2d._psd_canvas.grab()
        else:
            pix = self.l2d.grabFramebuffer()
        save_path = "C:/Users/20476/.gemini/antigravity-ide/brain/a486e5a2-a632-46ce-ad84-e501a248df6a/test_render.png"
        pix.save(save_path, "PNG")
        print(f"[TEST] Automatically grabbed window screenshot to: {save_path}")

    def simulate_states(self):
        self.timer_count += 1
        
        # Cycle moods every 180 ticks (~3 seconds)
        moods = ["Normal", "Happy", "Angry", "Sulking"]
        mood_idx = (self.timer_count // 180) % len(moods)
        self.current_mood = moods[mood_idx]

        # Simulate talking: oscillate mouth open every few seconds
        if (self.timer_count // 120) % 2 == 1:
            phase = self.timer_count * 0.25
            mouth_val = abs(math.sin(phase) * 0.4 + math.sin(phase * 0.5) * 0.6)
            self.l2d.set_mouth_open(mouth_val)
            self.info_label.setText(f"🎙️ Talk (Sync)... | Mood Overlay: {self.current_mood}")
        else:
            self.l2d.set_mouth_open(0.0)
            self.info_label.setText(f"👀 Hover / Click to hit-test! | Mood Overlay: {self.current_mood}")

    def mouseMoveEvent(self, event):
        # Map cursor relative to window center to head tilt [-30, 30]
        pos = event.position()
        tilt_x = (pos.x() / self.width() - 0.5) * 60.0
        tilt_y = (pos.y() / self.height() - 0.5) * 60.0
        self.l2d.apply_physics_sway(tilt_x, tilt_y)

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            self.press_pos = event.position()
            event.accept()

    def mouseReleaseEvent(self, event):
        if event.button() == Qt.LeftButton:
            if hasattr(self, "press_pos") and (event.position() - self.press_pos).manhattanLength() < 5:
                pos = event.position()
                # Map coordinate to widget relative position
                widget_pos = self.l2d.mapFromParent(pos.toPoint())
                hit_part = self.l2d.hit_test(widget_pos.x(), widget_pos.y())
                if hit_part:
                    print(f"[TEST] Hit target: {hit_part}")
                    self.title_label.setText(f"🎯 Hit: {hit_part}")
                else:
                    self.title_label.setText("Elaina 2.5D PSD Renderer (Siggraph '26)")
            event.accept()


def main():
    app = QApplication(sys.argv)
    
    # Palette styling
    p = app.palette()
    p.setColor(QPalette.Window, QColor("#1a1a2e"))
    p.setColor(QPalette.WindowText, QColor("#e0e0e0"))
    app.setPalette(p)

    win = PSDTestWindow()
    win.show()
    
    print("[DEBUG] App started, event loop running...")
    sys.exit(app.exec())


if __name__ == "__main__":
    main()
