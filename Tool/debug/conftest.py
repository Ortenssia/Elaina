"""Pytest bootstrap for the reorganized project layout."""

from __future__ import annotations

import sys
from pathlib import Path


def _find_project_root() -> Path:
    for candidate in Path(__file__).resolve().parents:
        if (candidate / "elaina-py").is_dir() and (candidate / "Config").is_dir():
            return candidate
    raise RuntimeError("Unable to locate project root containing elaina-py and Config")


SRC_DIR = _find_project_root() / "elaina-py" / "Core"
if str(SRC_DIR) not in sys.path:
    sys.path.insert(0, str(SRC_DIR))
