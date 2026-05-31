import sys
from pathlib import Path

PROJ = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(PROJ / "elaina-py"))
sys.path.insert(0, str(PROJ))

from PySide6.QtCore import QTimer
from PySide6.QtWidgets import QApplication
from Tool.debug.manual.manual_test_psd_render import PSDTestWindow

def main():
    app = QApplication(sys.argv)
    
    win = PSDTestWindow()
    win.show()
    
    # Quit automatically after 2 seconds
    QTimer.singleShot(2000, app.quit)
    
    print("[DEBUG] App started, event loop running...")
    app.exec()
    print("[DEBUG] App exited cleanly.")

if __name__ == "__main__":
    main()
