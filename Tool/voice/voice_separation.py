#!/usr/bin/env python3
"""Profiled, reproducible vocal/background separation for voice cleaning."""
from __future__ import annotations

import hashlib
import importlib.util
import json
import os
import subprocess
import sys
import time
from dataclasses import asdict, dataclass
from pathlib import Path


class SeparationError(RuntimeError):
    """Raised when separation cannot produce verified vocal and residual stems."""


@dataclass(frozen=True)
class SeparationProfile:
    name: str
    model: str
    shifts: int
    overlap: float
    segment_seconds: float
    jobs: int = 1
    output_format: str = "float32"

    def validate(self) -> None:
        if self.shifts < 1:
            raise ValueError("separation shifts must be at least 1")
        if not 0.0 <= self.overlap < 1.0:
            raise ValueError("separation overlap must be in [0, 1)")
        if self.segment_seconds <= 0:
            raise ValueError("separation segment length must be positive")
        if int(self.segment_seconds) != self.segment_seconds:
            raise ValueError("Demucs 4 separation segment length must be an integer")
        if self.output_format not in {"float32", "int24"}:
            raise ValueError("unsupported separation output format")


PROFILES: dict[str, SeparationProfile] = {
    # Anime has continuous music/effects. Extra overlap and two random shifts
    # reduce seam and phase artifacts at the cost of runtime.
    "anime_hq": SeparationProfile(
        name="anime_hq",
        model="htdemucs_ft",
        shifts=2,
        overlap=0.50,
        segment_seconds=7,
    ),
    # Drama CDs are usually cleaner; avoid an unnecessary second random shift
    # until paired listening proves that it improves speech preservation.
    "dramacd_hq": SeparationProfile(
        name="dramacd_hq",
        model="htdemucs_ft",
        shifts=1,
        overlap=0.50,
        segment_seconds=7,
    ),
    "diagnostic_fast": SeparationProfile(
        name="diagnostic_fast",
        model="htdemucs_ft",
        shifts=1,
        overlap=0.25,
        segment_seconds=7,
    ),
}


def profile_for_source(source: str) -> SeparationProfile:
    if source == "anime":
        return PROFILES["anime_hq"]
    if source == "dramaCD":
        return PROFILES["dramacd_hq"]
    return PROFILES["diagnostic_fast"]


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def _canonical_hash(value: object) -> str:
    encoded = json.dumps(
        value, ensure_ascii=False, sort_keys=True, separators=(",", ":")
    ).encode("utf-8")
    return hashlib.sha256(encoded).hexdigest()


def separation_identity(input_hash: str, profile: SeparationProfile) -> str:
    profile.validate()
    return _canonical_hash(
        {
            "schema_version": 1,
            "input_sha256": input_hash,
            "profile": asdict(profile),
        }
    )


def build_demucs_command(
    input_path: Path,
    output_root: Path,
    profile: SeparationProfile,
) -> list[str]:
    profile.validate()
    command = [
        sys.executable,
        "-m",
        "demucs.separate",
        "-n",
        profile.model,
        "--two-stems=vocals",
        "--shifts",
        str(profile.shifts),
        "--overlap",
        str(profile.overlap),
        "--segment",
        str(int(profile.segment_seconds)),
        "-j",
        str(profile.jobs),
    ]
    command.append("--float32" if profile.output_format == "float32" else "--int24")
    command.extend(["-o", str(output_root), str(input_path)])
    return command


def _load_cached_result(run_dir: Path, identity: str) -> tuple[Path, Path] | None:
    manifest_path = run_dir / "separation_manifest.json"
    if not manifest_path.exists():
        return None
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    if manifest.get("separation_id") != identity or manifest.get("status") != "complete":
        return None
    vocal_path = run_dir / manifest["outputs"]["vocals"]["path"]
    residual_path = run_dir / manifest["outputs"]["residual"]["path"]
    for label, path in (("vocals", vocal_path), ("residual", residual_path)):
        if not path.is_file():
            return None
        if sha256_file(path) != manifest["outputs"][label]["sha256"]:
            return None
    return vocal_path, residual_path


def separate_audio(
    input_path: Path,
    output_dir: Path,
    profile: SeparationProfile,
    *,
    model_cache_dir: Path,
    hf_cache_dir: Path,
    force: bool = False,
) -> tuple[Path, Path, Path]:
    """Run Demucs and return verified ``(vocals, residual, manifest)`` paths."""
    input_path = input_path.resolve()
    if not input_path.is_file():
        raise SeparationError(f"Input audio does not exist: {input_path}")
    if importlib.util.find_spec("demucs") is None:
        raise SeparationError(
            f"Demucs is not installed in {sys.executable}; install it in the "
            "active voice-cleaning environment before running separation."
        )

    input_hash = sha256_file(input_path)
    identity = separation_identity(input_hash, profile)
    run_dir = output_dir / profile.name / input_path.stem / identity[:12]
    if not force:
        cached = _load_cached_result(run_dir, identity)
        if cached is not None:
            return cached[0], cached[1], run_dir / "separation_manifest.json"

    run_dir.mkdir(parents=True, exist_ok=True)
    command = build_demucs_command(input_path, run_dir, profile)
    environment = os.environ.copy()
    environment["XDG_CACHE_HOME"] = str(model_cache_dir)
    environment["TORCH_HOME"] = str(model_cache_dir / "Torch")
    environment["HF_HOME"] = str(hf_cache_dir)
    started = time.perf_counter()
    completed = subprocess.run(
        command,
        check=False,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        env=environment,
    )
    runtime_seconds = round(time.perf_counter() - started, 3)
    if completed.returncode != 0:
        detail = (completed.stderr or completed.stdout or "").strip()[-3000:]
        raise SeparationError(
            f"Demucs separation failed with exit code {completed.returncode}: {detail}"
        )

    stem_dir = run_dir / profile.model / input_path.stem
    vocal_path = stem_dir / "vocals.wav"
    residual_path = stem_dir / "no_vocals.wav"
    if not vocal_path.is_file() or not residual_path.is_file():
        raise SeparationError(
            f"Demucs completed but required stems are missing under {stem_dir}"
        )

    outputs = {}
    for label, path in (("vocals", vocal_path), ("residual", residual_path)):
        outputs[label] = {
            "path": path.relative_to(run_dir).as_posix(),
            "sha256": sha256_file(path),
            "size_bytes": path.stat().st_size,
        }
    manifest = {
        "schema_version": 1,
        "status": "complete",
        "separation_id": identity,
        "input": {
            "path": str(input_path),
            "sha256": input_hash,
            "size_bytes": input_path.stat().st_size,
        },
        "profile": asdict(profile),
        "command": command,
        "runtime_seconds": runtime_seconds,
        "outputs": outputs,
    }
    manifest_path = run_dir / "separation_manifest.json"
    manifest_path.write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    return vocal_path, residual_path, manifest_path
