"""Minimal test: PySide6 OpenGL window renders Live2D Haru model."""
import sys
from pathlib import Path

PROJ = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(PROJ / "elaina-py" / "Core"))

from PySide6.QtCore import Qt
from PySide6.QtOpenGLWidgets import QOpenGLWidget
from PySide6.QtWidgets import QApplication
from PySide6.QtGui import QGuiApplication
import live2d.v3 as live2d

MODEL_PATH = str(PROJ / "Characters" / "Haru" / "Haru.model3.json")


class TestWindow(QOpenGLWidget):
    def __init__(self):
        super().__init__()
        self.setWindowFlags(Qt.WindowType.FramelessWindowHint)
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
        self.resize(400, 500)
        self.model = None
        self._frame = 0

    def initializeGL(self):
        self.makeCurrent()
        live2d.glInit()
        self.model = live2d.LAppModel()
        self.model.LoadModelJson(MODEL_PATH)
        self.model.SetAutoBlinkEnable(True)
        self.model.SetAutoBreathEnable(True)
        self.model.SetLipSyncN(5)
        self.startTimer(int(1000 / 60))
        print("[OK] Model loaded, 60fps timer started")

    def resizeGL(self, w, h):
        if self.model:
            self.model.Resize(w, h)

    def paintGL(self):
        live2d.clearBuffer()
        if self.model:
            self.model.Update()
            self.model.Draw()

    def timerEvent(self, event):
        self._frame += 1
        if self._frame == 60:
            self.model.StartRandomMotion("Idle", live2d.MotionPriority.FORCE.value)
        if self._frame % 120 == 0:
            self.model.SetRandomExpression()
        self.update()

    def mousePressEvent(self, event):
        if self.model:
            self.model.Touch(event.position().x(), event.position().y())
            self.model.StartRandomMotion("TapBody", live2d.MotionPriority.FORCE.value)

    def mouseMoveEvent(self, event):
        if self.model:
            self.model.Drag(event.position().x(), event.position().y())


def main():
    live2d.init()
    try:
        app = QApplication(sys.argv)
        win = TestWindow()
        win.show()
        print("[OK] Window shown, running...")
        app.exec()
    finally:
        live2d.dispose()


if __name__ == "__main__":
    main()
