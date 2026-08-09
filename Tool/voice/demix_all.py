#!/usr/bin/env python3
"""Run profiled vocal/background separation for extracted episodes."""
from __future__ import annotations

import argparse
from pathlib import Path

from voice_separation import (
    PROFILES,
    SeparationError,
    profile_for_source,
    separate_audio,
)

PROJ = Path(__file__).resolve().parents[2]
EXTRACTED_DIR = PROJ / "Voice" / "Data" / "Process" / "extracted"
DEMIX_BASE = PROJ / "Voice" / "Data" / "Process" / "demucs"
DEMUCS_MODEL_DIR = PROJ / "Voice" / "Engines" / "Demucs"
HF_MODEL_DIR = PROJ / "Voice" / "Engines" / "HuggingFace"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", required=True, choices=["anime", "dramaCD"])
    parser.add_argument(
        "--profile", choices=sorted(PROFILES), default=None,
        help="Named separation profile (default is source-aware)",
    )
    parser.add_argument("--force", action="store_true", help="Ignore a verified cache entry")
    args = parser.parse_args()

    raw_dir = EXTRACTED_DIR / args.source
    if not raw_dir.exists():
        print(f"ERROR: Extracted source directory not found: {raw_dir}")
        return 1
    raw_files = sorted(raw_dir.glob("ep*.wav"))
    if not raw_files:
        print(f"ERROR: No ep*.wav files found in {raw_dir}")
        return 1

    output_dir = DEMIX_BASE / args.source
    profile = PROFILES[args.profile] if args.profile else profile_for_source(args.source)
    for raw_path in raw_files:
        print(f"[{raw_path.stem}] Separating with profile={profile.name}...")
        try:
            vocals, residual, manifest = separate_audio(
                raw_path,
                output_dir,
                profile,
                model_cache_dir=DEMUCS_MODEL_DIR,
                hf_cache_dir=HF_MODEL_DIR,
                force=args.force,
            )
        except SeparationError as exc:
            print(f"ERROR: {exc}")
            return 1
        print(f"  vocals:  {vocals}")
        print(f"  residual:{residual}")
        print(f"  manifest:{manifest}")

    print(f"Completed {len(raw_files)} separation runs with profile={profile.name}.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
