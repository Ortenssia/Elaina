#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Workshop voice cleanup stage.

This is intentionally narrow: it only prepares raw/epXX.wav and runs Demucs
vocal separation. Speaker matching and reference building are separate GUI
stages so the user can inspect each checkpoint.
"""
from __future__ import annotations

import argparse
import shutil
import subprocess
import sys
from pathlib import Path


PROJ = Path(__file__).resolve().parents[2]
DATA_DIR = PROJ / "Voice" / "Data"
PROCESS_DIR = DATA_DIR / "Process"
EXTRACTED_DIR = PROCESS_DIR / "extracted"  # base; actual = EXTRACTED_DIR / source_name
DEMIX = PROCESS_DIR / "demucs"
TARGET_SR = 44100


import numpy as np


def _load_and_resample(source: Path, target_sr: int = TARGET_SR) -> np.ndarray:
    """Load an audio file, convert to mono, and resample to target_sr using torch/torchaudio or fallback."""
    import soundfile as sf
    import torch
    import torchaudio

    # If it is not a WAV, we might need ffmpeg to convert it to a temporary WAV first
    if source.suffix.lower() != ".wav":
        ffmpeg = shutil.which("ffmpeg")
        if not ffmpeg:
            raise RuntimeError(f"Source {source.name} is not WAV and ffmpeg was not found in PATH.")
        temp_wav = source.parent / f"_temp_conv_{source.stem}.wav"
        cmd = [ffmpeg, "-y", "-i", str(source), "-vn", "-ac", "1", "-ar", str(target_sr), str(temp_wav)]
        subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            data, sr = sf.read(str(temp_wav))
        finally:
            if temp_wav.exists():
                temp_wav.unlink()
    else:
        data, sr = sf.read(str(source))

    if len(data.shape) > 1:
        data = np.mean(data, axis=1)

    if sr != target_sr:
        data_tensor = torch.from_numpy(data).float()
        data_tensor = torchaudio.functional.resample(data_tensor, orig_freq=sr, new_freq=target_sr)
        data = data_tensor.numpy()

    return data


def _copy_or_convert_sources(sources: list[Path], target: Path) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    if len(sources) == 1:
        _copy_or_convert_source(sources[0], target)
        return

    chunks = []
    for src in sources:
        print(f"[SOURCE] Reading and resampling: {src}")
        chunk = _load_and_resample(src, target_sr=TARGET_SR)
        chunks.append(chunk)

    concatenated = np.concatenate(chunks)
    import soundfile as sf
    sf.write(str(target), concatenated, TARGET_SR, subtype="PCM_16")
    print(f"[SOURCE] Concatenated {len(sources)} sources into standard 44.1kHz WAV: {target}")


def _copy_or_convert_source(source: Path, target: Path) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    if source.suffix.lower() == ".wav":
        try:
            if source.resolve() == target.resolve():
                print(f"[SOURCE] Already prepared: {target}")
                return
        except OSError:
            pass
        data = _load_and_resample(source, target_sr=TARGET_SR)
        import soundfile as sf
        sf.write(str(target), data, TARGET_SR, subtype="PCM_16")
        print(f"[SOURCE] Converted WAV source to standard 44.1kHz mono PCM16: {target}")
        return

    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("Source is not WAV and ffmpeg was not found in PATH. Please install ffmpeg or import a WAV file.")

    cmd = [
        ffmpeg,
        "-y",
        "-i",
        str(source),
        "-vn",
        "-ac",
        "1",
        "-ar",
        str(TARGET_SR),
        str(target),
    ]
    print("[SOURCE] Converting source with ffmpeg:")
    print(" ".join(cmd))
    subprocess.run(cmd, check=True)
    print(f"[SOURCE] Converted source to: {target}")


def main() -> int:
    parser = argparse.ArgumentParser(description="Prepare source audio and run Demucs only.")
    parser.add_argument("--source", required=True, nargs="+", help="Original anime/game/episode audio path(s).")
    parser.add_argument("--episode", type=int, default=0, help="Episode index used for extracted/<src>/epXX.wav.")
    parser.add_argument(
        "--src-type", required=True, choices=["anime", "dramaCD"],
        help="Source category (anime | dramaCD) — determines the sub-directory under Process/extracted/."
    )
    args = parser.parse_args()

    sources = [Path(s) for s in args.source]
    for source in sources:
        if not source.exists():
            print(f"ERROR: source file does not exist: {source}")
            return 1

    raw_dir = EXTRACTED_DIR / args.src_type
    raw_dir.mkdir(parents=True, exist_ok=True)

    ep_tag = f"ep{args.episode:02d}"
    target = raw_dir / f"{ep_tag}.wav"
    try:
        _copy_or_convert_sources(sources, target)
    except Exception as exc:
        print(f"ERROR: failed to prepare extracted audio: {exc}")
        return 1

    try:
        from demix_and_transcribe import demix_vocals
    except Exception as exc:
        print(f"ERROR: failed to import Demucs pipeline: {exc}")
        return 1

    vocals = demix_vocals(target, DEMIX)
    if not vocals or not vocals.exists():
        print("ERROR: Demucs did not produce vocals.wav. Check whether demucs is installed in the CosyVoice3 environment.")
        return 1

    print(f"[CLEAN] Demucs vocals ready: {vocals}")
    print("[CLEAN] Stage 1 complete. Continue with Silero VAD + SpeechBrain matching in the workshop.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
