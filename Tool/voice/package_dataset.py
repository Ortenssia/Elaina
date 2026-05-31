#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Package processed voice segments into a versioned training DataSet.

This is the final stage of the voice data pipeline. It reads from
Process/postprocess/ (denoised + normalized segments), collects provenance
information from Process/ecapa/ metadata, and writes a self-contained,
timestamped DataSet directory under Voice/Data/DataSets/.

Directory structure of the generated DataSet:
    DataSets/Elaina_YYYYMMDD_HHMMSS_<sources>/
        wavs/                   WAV files organised by episode sub-directory
        filelist.txt            GPT-SoVITS / Style-Bert-VITS2 format
        manifest.json           Full per-segment metadata
        dataset_info.json       Provenance: sources, timestamp, statistics

Usage:
    python package_dataset.py                                # all sources
    python package_dataset.py --sources anime                # anime only
    python package_dataset.py --sources anime dramaCD        # explicit
    python package_dataset.py --min-sim 0.60 --dry-run       # preview
"""
from __future__ import annotations

import argparse
import io
import json
import re
import shutil
import sys
from datetime import datetime, timezone, timedelta
from pathlib import Path

import numpy as np
import soundfile as sf

PROJ = Path(__file__).resolve().parents[2]
DATA_DIR = PROJ / "Voice" / "Data"
PROCESS_DIR = DATA_DIR / "Process"
POSTPROCESS_DIR = PROCESS_DIR / "postprocess"    # denoised + normalized WAVs
ECAPA_DIR = PROCESS_DIR / "ecapa"               # metadata.json per episode
DATASETS_DIR = DATA_DIR / "DataSets"
DATASETS_DIR.mkdir(parents=True, exist_ok=True)

# Source name → display label used in the DataSet directory name
SOURCE_LABELS: dict[str, str] = {
    "anime": "anime",
    "dramaCD": "dramaCD",
    "extras": "extras",
}

DEFAULT_MIN_SIM = 0.55
SPEAKER = "Elaina"
LANGUAGE = "ja"


# ──────────────────────────────────────────────────────────────────────────────
# Helpers
# ──────────────────────────────────────────────────────────────────────────────

def _now_local() -> datetime:
    """Return current local time with UTC+8 offset (project timezone)."""
    tz = timezone(timedelta(hours=8))
    return datetime.now(tz=tz)


def _sanitize_text(text: str) -> str:
    """Normalize Japanese transcript text for filelist compatibility."""
    text = text.replace(" ", "、")
    text = re.sub(r'[~…★♪—\-_+=@#￥%&*（）()\[\]{}|\\\/;:\'"<>]', "", text)
    text = text.replace(",", "、").replace(".", "。").replace("?", "？").replace("!", "！")
    text = re.sub(r"、+", "、", text)
    text = re.sub(r"。+", "。", text)
    return text.strip()


def _discover_sources() -> list[str]:
    """Return names of source sub-directories that actually have processed data."""
    if not POSTPROCESS_DIR.exists():
        return []
    sources = []
    for d in POSTPROCESS_DIR.iterdir():
        if d.is_dir() and d.name in SOURCE_LABELS:
            sources.append(d.name)
    return sources


def load_postprocess_segments(min_sim: float) -> list[dict]:
    """Scan postprocess/ for all WAV files and pair with ecapa metadata."""
    if not POSTPROCESS_DIR.exists():
        print(f"ERROR: postprocess directory not found: {POSTPROCESS_DIR}")
        print("  Run voice_postprocess.py first.")
        return []

    # Build a lookup from WAV stem → metadata entry from ecapa
    ecapa_meta: dict[str, dict] = {}
    for meta_file in sorted(ECAPA_DIR.glob("*/*/metadata.json")):
        try:
            with open(meta_file, "r", encoding="utf-8") as f:
                entries = json.load(f)
            for entry in entries:
                stem = Path(entry.get("path", "")).stem
                if stem:
                    ecapa_meta[stem] = entry
        except Exception as e:
            print(f"  [WARN] Failed to read {meta_file}: {e}")

    segments: list[dict] = []
    for wav_path in sorted(POSTPROCESS_DIR.rglob("*.wav")):
        stem = wav_path.stem
        meta = ecapa_meta.get(stem, {})
        sim = float(meta.get("similarity", 0.0))
        if sim < min_sim:
            continue
        try:
            info = sf.info(str(wav_path))
            duration = info.duration
            sr = info.samplerate
        except Exception:
            continue
        segments.append({
            "wav_path": wav_path,
            "stem": stem,
            "source": wav_path.parent.parent.name,
            "episode": meta.get("episode", wav_path.parent.name),
            "text": _sanitize_text(meta.get("text", "")),
            "similarity": sim,
            "quality_tier": meta.get("quality_tier", "unknown"),
            "duration": round(duration, 3),
            "sample_rate": sr,
        })

    segments.sort(key=lambda x: (x["source"], x["episode"], x["stem"]))
    return segments


def infer_sources_from_segments(segments: list[dict]) -> list[str]:
    """Infer which Raw sources contributed to the segments based on directory structure."""
    found: set[str] = {s["source"] for s in segments if s["source"] in SOURCE_LABELS}
    return sorted(found) if found else list(SOURCE_LABELS.keys())


def build_dataset_name(sources: list[str], now: datetime) -> str:
    """Compose the DataSet directory name."""
    ts = now.strftime("%Y%m%d_%H%M%S")
    src_label = "+".join(SOURCE_LABELS.get(s, s) for s in sorted(sources))
    return f"Elaina_{ts}_{src_label}"


def package(
    segments: list[dict],
    sources: list[str],
    dry_run: bool = False,
) -> Path | None:
    """Copy WAVs and write manifests into a new DataSet directory."""
    now = _now_local()
    ds_name = build_dataset_name(sources, now)
    ds_dir = DATASETS_DIR / ds_name

    total_duration = sum(s["duration"] for s in segments)
    gold = sum(1 for s in segments if s["quality_tier"] == "gold")
    silver = sum(1 for s in segments if s["quality_tier"] == "silver")

    print(f"\n{'='*70}")
    print(f"DATASET: {ds_name}")
    print(f"  Segments:  {len(segments)}")
    print(f"  Duration:  {total_duration:.1f}s ({total_duration/60:.1f} min)")
    print(f"  Gold/Silver: {gold}/{silver}")
    print(f"  Output:    {ds_dir}")
    print(f"{'='*70}")

    if dry_run:
        print("\n[DRY RUN] No files written.")
        return None

    wavs_dir = ds_dir / "wavs"
    wavs_dir.mkdir(parents=True, exist_ok=True)

    filelist_lines: list[str] = []
    manifest_entries: list[dict] = []

    for seg in segments:
        src_wav: Path = seg["wav_path"]
        ep_wav_dir = wavs_dir / seg["source"] / seg["episode"]
        ep_wav_dir.mkdir(parents=True, exist_ok=True)
        dst_wav = ep_wav_dir / src_wav.name

        shutil.copy2(src_wav, dst_wav)

        # Filelist line: absolute path | speaker | language | text
        filelist_lines.append(f"{dst_wav}|{SPEAKER}|{LANGUAGE}|{seg['text']}\n")

        manifest_entries.append({
            "wav_path": str(dst_wav),
            "episode": seg["episode"],
            "text": seg["text"],
            "speaker": SPEAKER,
            "language": LANGUAGE,
            "duration": seg["duration"],
            "sample_rate": seg["sample_rate"],
            "similarity": seg["similarity"],
            "quality_tier": seg["quality_tier"],
        })

    # filelist.txt
    filelist_path = ds_dir / "filelist.txt"
    filelist_path.write_text("".join(filelist_lines), encoding="utf-8")
    print(f"  [WRITTEN] filelist.txt  ({len(filelist_lines)} lines)")

    # manifest.json
    manifest_path = ds_dir / "manifest.json"
    manifest_path.write_text(
        json.dumps(manifest_entries, ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    print(f"  [WRITTEN] manifest.json ({len(manifest_entries)} entries)")

    # dataset_info.json
    dataset_info = {
        "name": ds_name,
        "created_at": now.isoformat(),
        "sources": sources,
        "speaker": SPEAKER,
        "language": LANGUAGE,
        "total_segments": len(segments),
        "total_duration_seconds": round(total_duration, 2),
        "total_duration_minutes": round(total_duration / 60, 2),
        "gold_count": gold,
        "silver_count": silver,
        "sample_rate": 44100,
        "raw_dir": str(DATA_DIR / "Raw"),
        "process_dir": str(PROCESS_DIR),
    }
    info_path = ds_dir / "dataset_info.json"
    info_path.write_text(
        json.dumps(dataset_info, ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    print(f"  [WRITTEN] dataset_info.json")
    print(f"\n  DataSet ready: {ds_dir}\n")
    return ds_dir


# ──────────────────────────────────────────────────────────────────────────────
# Main
# ──────────────────────────────────────────────────────────────────────────────

def main() -> int:
    # Fix Windows GBK encoding for emoji output
    sys.stdout = io.TextIOWrapper(sys.stdout.buffer, encoding="utf-8", errors="replace")
    sys.stderr = io.TextIOWrapper(sys.stderr.buffer, encoding="utf-8", errors="replace")

    parser = argparse.ArgumentParser(
        description="Package processed segments into a versioned DataSet."
    )
    parser.add_argument(
        "--sources", nargs="+", choices=list(SOURCE_LABELS.keys()), default=None,
        help="Data sources to tag in the DataSet name (default: auto-detect)",
    )
    parser.add_argument(
        "--min-sim", type=float, default=DEFAULT_MIN_SIM,
        help=f"Minimum speaker similarity to include (default {DEFAULT_MIN_SIM})",
    )
    parser.add_argument(
        "--dry-run", action="store_true",
        help="Preview segment counts and duration without writing any files",
    )
    args = parser.parse_args()

    print("=" * 70)
    print("ELAINA VOICE DATASET PACKAGER")
    print("=" * 70)
    print(f"\nScanning: {POSTPROCESS_DIR}")
    print(f"Min similarity: {args.min_sim}")

    segments = load_postprocess_segments(args.min_sim)
    if not segments:
        print("ERROR: No segments found. Check that voice_postprocess.py has been run.")
        return 1

    sources = args.sources or infer_sources_from_segments(segments)
    print(f"Sources: {sources}")

    ds_dir = package(segments, sources, dry_run=args.dry_run)
    return 0 if (args.dry_run or ds_dir is not None) else 1


if __name__ == "__main__":
    raise SystemExit(main())
