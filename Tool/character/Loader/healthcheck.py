from __future__ import annotations

from typing import Any

from Loader.runtime_paths import get_config_dir, get_project_root


def healthcheck() -> dict[str, Any]:
    """Return a lightweight runtime health report for scripts and tests."""
    root_dir = get_project_root()
    config_dir = get_config_dir()
    checks = {
        "root_exists": root_dir.exists(),
        "config_exists": config_dir.exists(),
        "setting_exists": (config_dir / "setting.yaml").exists(),
    }
    return {
        "status": "ok" if all(checks.values()) else "degraded",
        "root_dir": str(root_dir),
        "checks": checks,
    }
