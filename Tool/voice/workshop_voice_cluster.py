#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Cluster cleaned vocals into candidate speakers for workshop review."""
from __future__ import annotations

import argparse
import json
import shutil
from pathlib import Path

import numpy as np
import soundfile as sf
import torch
import torchaudio

from demix_and_transcribe import (
    DEMIX,
    PROJ,
    PROCESS_DIR,
    detect_speech_segments,
    extract_embedding,
    load_embedder,
    load_vad,
)


OUT_ROOT = PROCESS_DIR / "speaker_candidates"
TARGET_SR = 44100


def _cosine(a: np.ndarray, b: np.ndarray) -> float:
    return float(np.dot(a, b) / (np.linalg.norm(a) * np.linalg.norm(b) + 1e-8))


def _assign_cluster(embedding: np.ndarray, centroids: list[np.ndarray], threshold: float) -> int:
    if not centroids:
        return 0
    scores = [_cosine(embedding, c) for c in centroids]
    best_idx = int(np.argmax(scores))
    if scores[best_idx] >= threshold:
        return best_idx
    return len(centroids)


def _normalize_rms(audio: np.ndarray, target_db: float = -20.0, peak_limit: float = 0.891) -> np.ndarray:
    audio = audio.astype(np.float32)
    audio = audio - float(np.mean(audio))
    rms = float(np.sqrt(np.mean(audio**2)))
    if rms > 1e-6:
        gain = 10 ** ((target_db - 20 * np.log10(rms)) / 20.0)
        audio = audio * gain
    peak = float(np.max(np.abs(audio))) if len(audio) else 0.0
    if peak > peak_limit:
        audio = audio * (peak_limit / peak)
    return audio


def _fade_edges(audio: np.ndarray, sr: int, fade_ms: float = 8.0) -> np.ndarray:
    fade = min(int(sr * fade_ms / 1000), len(audio) // 2)
    if fade <= 1:
        return audio
    out = audio.copy()
    ramp = np.linspace(0.0, 1.0, fade, dtype=np.float32)
    out[:fade] *= ramp
    out[-fade:] *= ramp[::-1]
    return out


def _slice_to_target_sr(source_wav: np.ndarray, source_sr: int, start: float, end: float, target_sr: int) -> np.ndarray:
    start_i = max(0, int(start * source_sr))
    end_i = min(len(source_wav), int(end * source_sr))
    chunk = source_wav[start_i:end_i].astype(np.float32)
    if source_sr != target_sr:
        chunk = torchaudio.functional.resample(
            torch.from_numpy(chunk),
            orig_freq=source_sr,
            new_freq=target_sr,
        ).numpy()
    chunk = _normalize_rms(chunk, target_db=-20.0)
    return _fade_edges(chunk, target_sr)


def main() -> int:
    parser = argparse.ArgumentParser(description="Cluster Demucs vocals by speaker timbre.")
    parser.add_argument("--episode", type=int, default=0)
    parser.add_argument("--threshold", type=float, default=0.72, help="Cosine threshold for joining an existing speaker cluster.")
    parser.add_argument("--max-speakers", type=int, default=12)
    parser.add_argument("--target-sr", type=int, default=TARGET_SR, help="Output sample rate for candidate clips.")
    args = parser.parse_args()

    ep_tag = f"ep{args.episode:02d}"
    vocals_candidates = [
        DEMIX / "htdemucs_ft" / ep_tag / "vocals.wav",
        DEMIX / ep_tag / "vocals.wav",
        DEMIX / "htdemucs" / ep_tag / "vocals.wav",
    ]
    vocals = next((p for p in vocals_candidates if p.exists()), vocals_candidates[0])
    if not vocals.exists():
        print(f"ERROR: missing Demucs vocals: {vocals}")
        return 1

    out_dir = OUT_ROOT / ep_tag
    if out_dir.exists():
        shutil.rmtree(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)

    print("[1/4] Loading Silero VAD...")
    vad_model, get_ts_fn = load_vad()
    print("[2/4] Loading SpeechBrain ECAPA embedder...")
    embedder = load_embedder()

    source_wav, source_sr = sf.read(str(vocals))
    if len(source_wav.shape) > 1:
        source_wav = np.mean(source_wav, axis=1)

    print(f"[3/4] Detecting speech segments from: {vocals}")
    speech_segments, _ = detect_speech_segments(vocals, vad_model, get_ts_fn)
    print(f"  Found {len(speech_segments)} valid speech segments")
    if not speech_segments:
        print("ERROR: no valid speech segments found.")
        return 1

    clusters: list[dict] = []
    centroids: list[np.ndarray] = []
    for start, end, chunk in speech_segments:
        emb = extract_embedding(chunk, embedder)
        if emb is None:
            continue
        idx = _assign_cluster(emb, centroids, args.threshold)
        if idx >= args.max_speakers:
            continue
        if idx == len(clusters):
            clusters.append({"embeddings": [], "segments": []})
            centroids.append(emb)
        clusters[idx]["embeddings"].append(emb)
        clusters[idx]["segments"].append({"start": start, "end": end, "duration": end - start, "chunk": chunk})
        centroids[idx] = np.mean(np.stack(clusters[idx]["embeddings"]), axis=0)

    print(f"[4/4] Writing {len(clusters)} speaker candidate folders...")
    manifest = {"episode": ep_tag, "source": str(vocals), "speakers": []}
    for idx, cluster in enumerate(clusters, start=1):
        speaker_id = f"speaker_{idx:02d}"
        speaker_dir = out_dir / speaker_id
        speaker_dir.mkdir(parents=True, exist_ok=True)
        total_duration = 0.0
        samples = []
        segment_entries = []
        for seg_idx, seg in enumerate(cluster["segments"]):
            chunk = _slice_to_target_sr(source_wav, source_sr, seg["start"], seg["end"], args.target_sr)
            out_path = speaker_dir / f"{ep_tag}_{speaker_id}_sample_{seg_idx:04d}_dur{seg['duration']:.1f}s.wav"
            sf.write(str(out_path), chunk, args.target_sr, subtype="PCM_16")
            duration = len(chunk) / args.target_sr
            total_duration += float(duration)
            segment_entries.append(
                {
                    "path": str(out_path),
                    "start": round(float(seg["start"]), 3),
                    "end": round(float(seg["end"]), 3),
                    "duration": round(float(duration), 3),
                    "sample_rate": args.target_sr,
                }
            )
            if len(samples) < 8:
                samples.append(str(out_path))
        manifest["speakers"].append(
            {
                "id": speaker_id,
                "path": str(speaker_dir),
                "segments": len(cluster["segments"]),
                "duration": round(total_duration, 2),
                "samples": samples,
                "segment_manifest": str(speaker_dir / "metadata.json"),
            }
        )
        (speaker_dir / "metadata.json").write_text(
            json.dumps(segment_entries, ensure_ascii=False, indent=2),
            encoding="utf-8",
        )
        print(f"  {speaker_id}: {len(cluster['segments'])} segments, {total_duration:.1f}s -> {speaker_dir}")

    manifest_path = out_dir / "manifest.json"
    manifest_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"Manifest saved: {manifest_path}")
    print("Open the workshop speaker list, audition candidates, then choose the character speaker.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
