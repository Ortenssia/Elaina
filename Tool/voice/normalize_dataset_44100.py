#!/usr/bin/env python
"""Normalize a voice-training filelist to 44.1kHz mono PCM16 WAV files.

The original wav files are left untouched. Converted files are written to a
separate output root, and a new filelist is generated with updated paths.
"""

from __future__ import annotations

import argparse
import json
import shutil
from pathlib import Path

import numpy as np
import soundfile as sf
import torch
import torchaudio


PROJ = Path(__file__).resolve().parents[2]
DATA_DIR = PROJ / "Voice" / "Data"
DATASETS_DIR = DATA_DIR / "DataSets"
PROCESS_DIR = DATA_DIR / "Process"

TARGET_SR = 44100


def _latest_dataset_dir() -> Path | None:
    """Return the most recently created DataSet directory, or None."""
    if not DATASETS_DIR.exists():
        return None
    candidates = sorted(
        [d for d in DATASETS_DIR.iterdir() if d.is_dir()],
        key=lambda d: d.name,
        reverse=True,
    )
    return candidates[0] if candidates else None


def _load_mono(path: Path) -> tuple[np.ndarray, int]:
    audio, sr = sf.read(str(path), always_2d=False)
    if audio.ndim > 1:
        audio = np.mean(audio, axis=1)
    return audio.astype(np.float32), int(sr)


def _resample(audio: np.ndarray, orig_sr: int, target_sr: int = TARGET_SR) -> np.ndarray:
    if orig_sr == target_sr:
        return audio.astype(np.float32)
    tensor = torch.from_numpy(audio).float()
    return torchaudio.functional.resample(tensor, orig_freq=orig_sr, new_freq=target_sr).numpy()


def _safe_rel_output_name(src: Path, index: int) -> Path:
    episode = src.parent.name if src.parent.name else "unknown"
    return Path(episode) / f"{index:05d}_{src.stem}.wav"


def _resolve_source_path(src_str: str) -> Path | None:
    src = Path(src_str)
    if src.exists():
        return src
    # Fallback: legacy postprocess path that may appear in older filelist entries
    fallback = Path(src_str.replace(
        r"Voice\Data\Process\postprocess",
        r"Voice\Data\Process\postprocess",
    ))
    if fallback != src and fallback.exists():
        return fallback
    return None


def normalize_filelist(input_filelist: Path, output_root: Path, output_filelist: Path) -> dict:
    output_root.mkdir(parents=True, exist_ok=True)
    output_filelist.parent.mkdir(parents=True, exist_ok=True)

    lines = input_filelist.read_text(encoding="utf-8").splitlines()
    new_lines: list[str] = []
    manifest_items: list[dict] = []
    skipped: list[dict] = []

    for index, line in enumerate(lines):
        if not line.strip():
            continue
        parts = line.split("|", 3)
        if len(parts) != 4:
            skipped.append({"line": line, "reason": "invalid_filelist_line"})
            continue

        src_str, speaker, lang, text = parts
        src = _resolve_source_path(src_str)
        if src is None:
            skipped.append({"line": line, "reason": "missing_source_wav"})
            continue

        out_path = output_root / _safe_rel_output_name(src, index)
        out_path.parent.mkdir(parents=True, exist_ok=True)

        audio, sr = _load_mono(src)
        converted = _resample(audio, sr, TARGET_SR)
        peak = float(np.max(np.abs(converted))) if converted.size else 0.0
        if peak > 1.0:
            converted = converted / peak * 0.98

        sf.write(str(out_path), converted, TARGET_SR, subtype="PCM_16")
        duration = float(len(converted) / TARGET_SR)
        new_lines.append(f"{out_path}|{speaker}|{lang}|{text}\n")
        manifest_items.append(
            {
                "source": str(src),
                "output": str(out_path),
                "source_sample_rate": sr,
                "target_sample_rate": TARGET_SR,
                "duration_sec": duration,
                "speaker": speaker,
                "language": lang,
            }
        )

    output_filelist.write_text("".join(new_lines), encoding="utf-8")
    manifest = {
        "input_filelist": str(input_filelist),
        "output_filelist": str(output_filelist),
        "output_root": str(output_root),
        "target_sample_rate": TARGET_SR,
        "channels": 1,
        "subtype": "PCM_16",
        "converted_count": len(manifest_items),
        "skipped_count": len(skipped),
        "items": manifest_items,
        "skipped": skipped,
    }
    manifest_path = output_filelist.with_suffix(".manifest.json")
    manifest_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2), encoding="utf-8")
    return manifest


def main() -> None:
    latest = _latest_dataset_dir()

    parser = argparse.ArgumentParser(description="Normalize a voice dataset filelist to 44.1kHz mono PCM16 WAV.")
    parser.add_argument(
        "--input-filelist",
        type=Path,
        default=latest / "filelist.txt" if latest else None,
        help="Source filelist.txt (default: latest DataSet)",
    )
    parser.add_argument(
        "--output-root",
        type=Path,
        default=PROCESS_DIR / "postprocess",
        help="Root directory for resampled WAV files (default: Process/postprocess)",
    )
    parser.add_argument(
        "--output-filelist",
        type=Path,
        default=latest / "filelist_44100.txt" if latest else None,
        help="Output filelist path (default: <latest DataSet>/filelist_44100.txt)",
    )
    parser.add_argument(
        "--activate",
        action="store_true",
        help="Back up the active filelist.txt and replace it with the generated 44.1kHz filelist.",
    )
    args = parser.parse_args()

    if args.input_filelist is None:
        print("ERROR: No DataSet found in Voice/Data/DataSets/. Run package_dataset.py first.")
        raise SystemExit(1)
    if args.output_filelist is None:
        args.output_filelist = args.input_filelist.with_name("filelist_44100.txt")

    manifest = normalize_filelist(args.input_filelist, args.output_root, args.output_filelist)
    print(f"Converted: {manifest['converted_count']}")
    print(f"Skipped: {manifest['skipped_count']}")
    print(f"Output filelist: {args.output_filelist}")

    if args.activate:
        backup = args.input_filelist.with_name("filelist_before_44100.txt")
        shutil.copy2(args.input_filelist, backup)
        shutil.copy2(args.output_filelist, args.input_filelist)
        print(f"Backed up active filelist to: {backup}")
        print(f"Activated 44.1kHz filelist: {args.input_filelist}")


if __name__ == "__main__":
    main()
