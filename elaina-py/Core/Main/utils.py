# -*- coding: utf-8 -*-
import os
import sys
import ctypes
import json
from pathlib import Path
from PySide6.QtCore import QObject, Signal, QTimer

def _resolve_project_root() -> Path:
    """Find the real project root from source runs and PyInstaller builds."""
    start = Path(sys.executable).parent if getattr(sys, "frozen", False) else Path(__file__).resolve().parent
    for candidate in (start, *start.parents):
        if (candidate / "Config").exists() and (candidate / "Models").exists():
            return candidate
        if (candidate / "elaina-py").exists() and (candidate / "Config").exists():
            return candidate
    return start

PROJ = _resolve_project_root()

# Ensure elaina-py/Core is in sys.path
if str(PROJ / "elaina-py" / "Core") not in sys.path:
    sys.path.insert(0, str(PROJ / "elaina-py" / "Core"))

# Model and Engine Paths
ELAINA_MODEL_DIR = PROJ / "Models" / "Elaina"
ELAINA_MODEL_PATH = ELAINA_MODEL_DIR / "Elaina.model3.json"
SEE_THROUGH_MODEL_PATH = ELAINA_MODEL_DIR / "seethrough_00001.model3.json"
SEE_THROUGH_PSD_PATH = ELAINA_MODEL_DIR / "Clothing" / "学院私服" / "学院私服.psd"

STYLE_BERT_VITS2_DIR = PROJ / "Voice" / "Engines" / "Style-Bert-VITS2"
STYLE_BERT_VITS2_PY = Path(
    os.environ.get(
        "STYLE_BERT_VITS2_PYTHON",
        str(STYLE_BERT_VITS2_DIR / "venv" / "Scripts" / "python.exe")
    )
)
STYLE_BERT_VITS2_API = STYLE_BERT_VITS2_DIR / "server_fastapi.py"

COSYVOICE_PY = Path(os.environ.get("COSYVOICE_PYTHON", str(PROJ / ".conda" / "envs" / "CosyVoice3" / "python.exe")))
GPT_SOVITS_PY = Path(os.environ.get("GPT_SOVITS_PYTHON", str(PROJ / ".conda" / "envs" / "GPTSoVITS" / "python.exe")))
TTS_SERVER = PROJ / "Voice" / "Engines" / "CosyVoice" / "cosyvoice_server.py"
GPT_SOVITS_DIR = PROJ / "Voice" / "Engines" / "GPT-SoVITS"
GPT_SOVITS_API = GPT_SOVITS_DIR / "api_v2.py"
GPT_SOVITS_CONFIG = Path(
    os.environ.get(
        "GPT_SOVITS_TTS_CONFIG",
        str(GPT_SOVITS_DIR / "GPT_SoVITS" / "configs" / "tts_infer.yaml"),
    )
)

_SINGLE_INSTANCE_HANDLE = None

def _acquire_single_instance_lock() -> bool:
    """Prevent multiple desktop companion windows from being launched at once."""
    global _SINGLE_INSTANCE_HANDLE
    if sys.platform != "win32":
        return True
    try:
        CreateMutex = ctypes.windll.kernel32.CreateMutexW
        handle = CreateMutex(None, False, "Global\\ElainaCompanionSingleInstanceMutex")
        already_exists = ctypes.get_last_error() == 183
        _SINGLE_INSTANCE_HANDLE = handle
        return not already_exists
    except Exception:
        return True
