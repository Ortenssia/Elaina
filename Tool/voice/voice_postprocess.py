#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Elaina Voice Post-Processing Pipeline.

4-stage industrial pipeline:
  A. Quality grading by similarity score
  B. Spectral denoising (noisereduce)
  C. Loudness normalization + silence trimming
  D. Training manifest generation (CosyVoice + GPT-SoVITS)

Usage:
  python voice_postprocess.py                    # full run
  python voice_postprocess.py --dry-run          # stats only
  python voice_postprocess.py --sim-gold 0.80    # stricter gold threshold
"""
from __future__ import annotations

import argparse
import json
import re
import shutil
import sys
import time
from pathlib import Path

import numpy as np
import soundfile as sf

PROJ = Path(__file__).resolve().parents[2]
DATA_DIR = PROJ / "Voice" / "Data"
PROCESS_DIR = DATA_DIR / "Process"
SEGMENTS_DIR = PROCESS_DIR / "ecapa"       # VAD + ECAPA speaker-matched segments
PROCESSED_DIR = PROCESS_DIR / "postprocess" # denoised + normalized output
# Staging manifests written here; final DataSet packaging is done by package_dataset.py
MANIFEST_DIR = PROCESSED_DIR

# ─── defaults ───
DEFAULT_GOLD = 0.75
DEFAULT_REJECT = 0.55
TARGET_PEAK = 0.891  # -1 dBFS safety limiter
TARGET_RMS_DB = -20.0
SILENCE_THRESHOLD = 0.005
MIN_LEADING_SILENCE = 0.15  # seconds
DATASET_SR = 44100


def load_all_metadata() -> list[dict]:
    """Load metadata.json from every source/episode directory."""
    all_segments = []
    for source_dir in sorted(SEGMENTS_DIR.iterdir()):
        if not source_dir.is_dir():
            continue
        for ep_dir in sorted(source_dir.iterdir()):
            if not ep_dir.is_dir() or not ep_dir.name.startswith("ep"):
                continue
            meta_path = ep_dir / "metadata.json"
            if not meta_path.exists():
                print(f"  [WARN] No metadata.json in {source_dir.name}/{ep_dir.name}, skipping")
                continue
            with open(meta_path, "r", encoding="utf-8") as f:
                entries = json.load(f)
            for entry in entries:
                # Resolve path relative to PROJ
                entry["abs_path"] = str(PROJ / entry["path"])
                entry["episode"] = ep_dir.name
                entry["source"] = source_dir.name
            all_segments.extend(entries)
    return all_segments


def grade_segments(
    segments: list[dict], gold_thresh: float, reject_thresh: float
) -> tuple[list[dict], list[dict], list[dict]]:
    """Split segments into gold / silver / reject tiers."""
    gold, silver, reject = [], [], []
    for seg in segments:
        sim = seg.get("similarity", 0)
        if sim >= gold_thresh:
            seg["quality_tier"] = "gold"
            gold.append(seg)
        elif sim >= reject_thresh:
            seg["quality_tier"] = "silver"
            silver.append(seg)
        else:
            seg["quality_tier"] = "reject"
            reject.append(seg)
    return gold, silver, reject


def print_tier_stats(name: str, tier: list[dict], emoji: str) -> None:
    if not tier:
        print(f"  {emoji} {name}: 0 segments")
        return
    sims = [s["similarity"] for s in tier]
    durs = [s["duration"] for s in tier]
    total_dur = sum(durs)
    print(
        f"  {emoji} {name}: {len(tier)} segments, "
        f"{total_dur:.1f}s ({total_dur/60:.1f}min), "
        f"sim {min(sims):.3f}~{max(sims):.3f}"
    )


def denoise_audio(audio: np.ndarray, sr: int) -> np.ndarray:
    """Apply light spectral gating noise reduction."""
    import noisereduce as nr

    return nr.reduce_noise(
        y=audio,
        sr=sr,
        prop_decrease=0.35,
        n_fft=512,
        win_length=256,
        hop_length=128,
    )


def normalize_rms(audio: np.ndarray, target_db: float = TARGET_RMS_DB, peak_limit: float = TARGET_PEAK) -> np.ndarray:
    """Normalize perceived loudness while only limiting peaks when necessary."""
    rms = np.sqrt(np.mean(audio**2))
    if rms < 1e-6:
        return audio
    gain = 10 ** ((target_db - 20 * np.log10(rms)) / 20.0)
    audio = audio * gain
    peak = np.abs(audio).max()
    if peak > peak_limit:
        audio = audio * (peak_limit / peak)
    return audio


def remove_dc_offset(audio: np.ndarray) -> np.ndarray:
    """Remove DC offset (center waveform around zero)."""
    return audio - np.mean(audio)


def trim_silence(
    audio: np.ndarray,
    sr: int,
    threshold: float = SILENCE_THRESHOLD,
    min_silence: float = MIN_LEADING_SILENCE,
) -> np.ndarray:
    """Trim leading/trailing silence beyond min_silence duration."""
    min_samples = int(min_silence * sr)
    abs_audio = np.abs(audio)

    # Find first sample above threshold
    above = np.where(abs_audio > threshold)[0]
    if len(above) == 0:
        return audio  # all silent, don't touch

    start = max(0, above[0] - min_samples)
    end = min(len(audio), above[-1] + min_samples + 1)
    return audio[start:end]


def process_single(seg: dict, out_dir: Path, do_denoise: bool = True) -> dict | None:
    """Process a single segment: denoise, normalize, trim, save."""
    src = Path(seg["abs_path"])
    if not src.exists():
        return None

    try:
        audio, sr = sf.read(str(src))
    except Exception as e:
        print(f"    [ERR] Failed to read {src.name}: {e}")
        return None

    # Mono
    if len(audio.shape) > 1:
        audio = np.mean(audio, axis=1)

    # DC offset
    audio = remove_dc_offset(audio)

    # Denoise
    if do_denoise:
        try:
            audio = denoise_audio(audio, sr)
        except Exception as e:
            print(f"    [WARN] Denoise failed for {src.name}: {e}")

    # Trim silence
    audio = trim_silence(audio, sr)

    # RMS normalize keeps anime-style breath and soft endings more natural than peak matching.
    audio = normalize_rms(audio)

    if sr != DATASET_SR:
        import torch
        import torchaudio

        audio = torchaudio.functional.resample(
            torch.from_numpy(audio.astype(np.float32)),
            orig_freq=sr,
            new_freq=DATASET_SR,
        ).numpy()
        sr = DATASET_SR

    # Output path: processed_44100/<source>/ep01/ep01_seg0000_sim0.93.wav
    ep_out = out_dir / seg.get("source", "unknown") / seg["episode"]
    ep_out.mkdir(parents=True, exist_ok=True)
    out_path = ep_out / src.name
    sf.write(str(out_path), audio, sr, subtype="PCM_16")

    new_dur = len(audio) / sr
    return {
        "wav_path": str(out_path.relative_to(PROJ)),
        "abs_path": str(out_path),
        "text": seg.get("text", ""),
        "speaker": "Elaina",
        "language": "ja",
        "duration": round(new_dur, 3),
        "similarity": round(seg.get("similarity", 0), 4),
        "quality_tier": seg.get("quality_tier", "unknown"),
        "episode": seg.get("episode", ""),
        "source": seg.get("source", ""),
        "original_path": seg.get("path", ""),
    }


def write_manifest_json(entries: list[dict], out_path: Path) -> None:
    """Write JSON manifest."""
    with open(out_path, "w", encoding="utf-8") as f:
        json.dump(entries, f, ensure_ascii=False, indent=2)
    print(f"  [MANIFEST] JSON: {out_path} ({len(entries)} entries)")


def write_filelist_txt(entries: list[dict], out_path: Path) -> None:
    """Write GPT-SoVITS style filelist: wav_path|speaker|language|text"""
    with open(out_path, "w", encoding="utf-8") as f:
        for e in entries:
            line = f"{e['abs_path']}|{e['speaker']}|{e['language']}|{e['text']}\n"
            f.write(line)
    print(f"  [MANIFEST] Filelist: {out_path} ({len(entries)} lines)")


def main() -> int:
    # Fix Windows GBK encoding for emoji output
    import io
    sys.stdout = io.TextIOWrapper(sys.stdout.buffer, encoding="utf-8", errors="replace")
    sys.stderr = io.TextIOWrapper(sys.stderr.buffer, encoding="utf-8", errors="replace")

    parser = argparse.ArgumentParser(description="Elaina Voice Post-Processing Pipeline")
    parser.add_argument("--sim-gold", type=float, default=DEFAULT_GOLD,
                        help=f"Gold tier threshold (default {DEFAULT_GOLD})")
    parser.add_argument("--sim-reject", type=float, default=DEFAULT_REJECT,
                        help=f"Reject tier threshold (default {DEFAULT_REJECT})")
    parser.add_argument("--denoise", action="store_true",
                        help="Enable noisereduce denoising (default: False)")
    parser.add_argument("--dry-run", action="store_true",
                        help="Print stats only, don't process")
    args = parser.parse_args()

    print("=" * 70)
    print("ELAINA VOICE POST-PROCESSING PIPELINE")
    print("=" * 70)

    # ── Stage A: Load & Grade ──
    print("\n[Stage A] Loading all segment metadata...")
    segments = load_all_metadata()
    print(f"  Loaded {len(segments)} total segments from {SEGMENTS_DIR}")

    if not segments:
        print("  ERROR: No segments found!")
        return 1

    gold, silver, reject = grade_segments(segments, args.sim_gold, args.sim_reject)

    print(f"\n[Stage B] Quality grading (gold≥{args.sim_gold}, reject<{args.sim_reject}):")
    print_tier_stats("Gold", gold, "🥇")
    print_tier_stats("Silver", silver, "🥈")
    print_tier_stats("Reject", reject, "🗑️")

    keep = gold + silver
    keep.sort(key=lambda x: (-x["similarity"], x["episode"]))

    total_keep_dur = sum(s["duration"] for s in keep)
    total_reject_dur = sum(s["duration"] for s in reject)
    print(f"\n  ✅ Keeping: {len(keep)} segments ({total_keep_dur:.1f}s = {total_keep_dur/60:.1f}min)")
    print(f"  ❌ Rejecting: {len(reject)} segments ({total_reject_dur:.1f}s = {total_reject_dur/60:.1f}min)")

    if args.dry_run:
        print("\n[DRY RUN] No files written. Exiting.")
        return 0

    # ── Stage C: Denoise + Normalize ──
    do_denoise = args.denoise
    if do_denoise:
        # Verify noisereduce is available
        try:
            import noisereduce
            ver = getattr(noisereduce, "__version__", "installed")
            print(f"\n[Stage C] Spectral denoising + normalization (noisereduce {ver})...")
        except ImportError:
            print("\n[Stage C] WARNING: noisereduce not installed, skipping denoise")
            do_denoise = False
    else:
        print("\n[Stage C] Normalization only (denoise disabled by default)...")

    # Clean output directory
    if PROCESSED_DIR.exists():
        shutil.rmtree(PROCESSED_DIR)
    PROCESSED_DIR.mkdir(parents=True, exist_ok=True)

    processed_entries = []
    t0 = time.time()
    total = len(keep)

    for i, seg in enumerate(keep):
        if (i + 1) % 50 == 0 or i == 0 or i == total - 1:
            elapsed = time.time() - t0
            rate = (i + 1) / elapsed if elapsed > 0 else 0
            eta = (total - i - 1) / rate if rate > 0 else 0
            print(
                f"  [{i+1}/{total}] {seg['episode']}/{Path(seg['abs_path']).name} "
                f"(sim={seg['similarity']:.2f}) "
                f"[{elapsed:.0f}s elapsed, ETA {eta:.0f}s]"
            )

        result = process_single(seg, PROCESSED_DIR, do_denoise=do_denoise)
        if result:
            processed_entries.append(result)

    elapsed_total = time.time() - t0
    print(f"\n  Processed {len(processed_entries)}/{total} segments in {elapsed_total:.1f}s")

    # ── Stage D: Manifest Generation ──
    print("\n[Stage D] Generating training manifests...")

    # Sort by episode then segment order
    processed_entries.sort(key=lambda x: (x["episode"], x["original_path"]))

    # JSON manifest
    manifest_json = MANIFEST_DIR / "training_manifest.json"
    write_manifest_json(processed_entries, manifest_json)

    # GPT-SoVITS filelist
    filelist_txt = MANIFEST_DIR / "filelist.txt"
    write_filelist_txt(processed_entries, filelist_txt)

    # Final summary
    gold_count = sum(1 for e in processed_entries if e["quality_tier"] == "gold")
    silver_count = sum(1 for e in processed_entries if e["quality_tier"] == "silver")
    total_dur = sum(e["duration"] for e in processed_entries)

    print(f"\n{'=' * 70}")
    print(f"PIPELINE COMPLETE")
    print(f"{'=' * 70}")
    print(f"  Total processed:   {len(processed_entries)} segments")
    print(f"  Total duration:    {total_dur:.1f}s ({total_dur/60:.1f} min)")
    print(f"  Gold tier:         {gold_count} segments")
    print(f"  Silver tier:       {silver_count} segments")
    print(f"  Rejected:          {len(reject)} segments")
    print(f"  Processing time:   {elapsed_total:.1f}s")
    print(f"  Output directory:  {PROCESSED_DIR}")
    print(f"  JSON manifest:     {manifest_json}")
    print(f"  Filelist (SoVITS): {filelist_txt}")
    print(f"{'=' * 70}")

    # Save summary
    summary = {
        "total_processed": len(processed_entries),
        "total_duration_seconds": round(total_dur, 2),
        "total_duration_minutes": round(total_dur / 60, 2),
        "gold_count": gold_count,
        "silver_count": silver_count,
        "rejected_count": len(reject),
        "denoised": do_denoise,
        "gold_threshold": args.sim_gold,
        "reject_threshold": args.sim_reject,
        "processing_time_seconds": round(elapsed_total, 1),
    }
    summary_path = MANIFEST_DIR / "postprocess_summary.json"
    with open(summary_path, "w", encoding="utf-8") as f:
        json.dump(summary, f, ensure_ascii=False, indent=2)
    print(f"\n  Summary saved to: {summary_path}")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
