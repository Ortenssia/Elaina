# -*- coding: utf-8 -*-
from __future__ import annotations

from pathlib import Path


class ModelPathResolver:
    """Resolves the active Live2D model path from runtime skin settings."""

    def __init__(self, project_root: Path) -> None:
        self.project_root = project_root
        self.elaina_dir = project_root / "Characters" / "Elaina"

    def resolve(self, runtime=None) -> Path:
        skin_path = self._resolve_configured_skin(runtime)
        if skin_path:
            return skin_path

        fallback = self._resolve_fallback_target()
        if fallback:
            return fallback

        return self.project_root / "Characters" / "Haru" / "Haru.model3.json"

    def _resolve_configured_skin(self, runtime) -> Path | None:
        if not runtime or not hasattr(runtime, "config") or not runtime.config:
            return None

        skin = getattr(runtime.config.companion, "skin", "")
        if not skin:
            return None

        skin_path = self.elaina_dir / skin
        if skin_path.is_file() and self._is_renderable_model(skin_path):
            return skin_path
        if skin_path.is_dir():
            model = self._first_renderable_model(skin_path)
            if model:
                return model

        alt_path = self.project_root / "Characters" / skin
        if alt_path.is_file() and self._is_renderable_model(alt_path):
            return alt_path
        if alt_path.is_dir():
            model = self._first_renderable_model(alt_path)
            if model:
                return model

        skin_name = Path(skin).name
        for path in self.elaina_dir.rglob("*"):
            if path.is_file() and path.name == skin_name and self._is_renderable_model(path):
                return path
        return None

    def _resolve_fallback_target(self) -> Path | None:
        fallback_targets = [
            "Elaina.model3.json",
            "seethrough_00001.model3.json",
            "seethrough_00001.psd",
        ]
        for target in fallback_targets:
            for path in self.elaina_dir.rglob("*"):
                if path.is_file() and path.name.lower() == target.lower() and self._is_renderable_model(path):
                    return path

        clothing_dir = self.elaina_dir / "Clothing"
        clothing_model = self._first_renderable_model(clothing_dir)
        if clothing_model:
            return clothing_model

        standard_paths = [
            self.elaina_dir / "Elaina.model3.json",
            self.elaina_dir / "seethrough_00001.model3.json",
            self.elaina_dir / "seethrough_00001.psd",
        ]
        return next((path for path in standard_paths if path.exists() and self._is_renderable_model(path)), None)

    def _first_renderable_model(self, root: Path) -> Path | None:
        if not root.exists():
            return None

        candidates = [
            path for path in root.rglob("*")
            if path.is_file() and self._is_renderable_model(path)
        ]
        if not candidates:
            return None

        candidates.sort(key=self._model_preference_key)
        return candidates[0]

    def _is_renderable_model(self, path: Path) -> bool:
        name = path.name.lower()
        suffix = path.suffix.lower()
        if any(part.lower() == "fixing" for part in path.parts):
            return False
        if name.endswith(".bak") or name.endswith("~"):
            return False
        if suffix == ".psd":
            return "_depth" not in path.stem.lower()
        return "model3.json" in name

    def _model_preference_key(self, path: Path) -> tuple[int, str]:
        parent_name = path.parent.name.lower()
        stem = path.stem.lower()
        exact_folder_model = stem == parent_name
        configured_style = "学院私服" in path.as_posix()
        suffix_rank = 0 if path.suffix.lower() == ".psd" else 1
        return (
            0 if configured_style else 1,
            0 if exact_folder_model else 1,
            suffix_rank,
            path.as_posix().lower(),
        )
