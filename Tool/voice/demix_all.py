#!/usr/bin/env python
"""Run Demucs vocal separation for every extracted episode in a source directory.

This is a thin batch wrapper around demix_and_transcribe.demix_vocals so the
Demucs output layout stays consistent with the main pipeline.

Usage:
    python demix_all.py --source anime
    python demix_all.py --source dramaCD
"""

from __future__ import annotations

import argparse
import sys

from demix_and_transcribe import DEMIX_BASE, EXTRACTED_DIR, demix_vocals


def main() -> int:
    parser = argparse.ArgumentParser(description="Batch-run Demucs vocal separation for a source directory.")
    parser.add_argument(
        "--source", required=True, choices=["anime", "dramaCD"],
        help="Source sub-directory under Process/extracted/ (anime | dramaCD)",
    )
    args = parser.parse_args()

    raw_dir = EXTRACTED_DIR / args.source
    if not raw_dir.exists():
        print(f"ERROR: Extracted source directory not found: {raw_dir}")
        print("  Run extract_audio.py or prepare_drama_cd.py first.")
        return 1

    raw_files = sorted(raw_dir.glob("ep*.wav"))
    if not raw_files:
        print(f"No ep*.wav files found in {raw_dir}")
        return 0

    demix_dir = DEMIX_BASE / args.source
    for raw_path in raw_files:
        ep_tag = raw_path.stem
        print(f"[{ep_tag}] Checking Demucs vocals...")
        vocals = demix_vocals(raw_path, demix_dir)
        if vocals and vocals.exists():
            print(f"[{ep_tag}] Vocals ready: {vocals}")
        else:
            print(f"[{ep_tag}] Demucs separation failed.")
            return 1

    print("All demixing complete!")
    return 0


if __name__ == "__main__":
    sys.exit(main())
