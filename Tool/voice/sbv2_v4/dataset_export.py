"""Leak-free dataset splitting, Style-Bert-VITS2 v4 bundle export, and private HF upload."""

from __future__ import annotations

import json
import random
from collections import defaultdict
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

import numpy as np
import soundfile as sf

from .config import Phase1Config
from .separation import load_mono_float, sha256_file


def condition_wav_to_44k_pcm16(
    src_wav: Path,
    dst_wav: Path,
    *,
    target_sr: int = 44100,
    target_peak_dbfs: float = -1.0,
) -> dict[str, Any]:
    """Export canonical 44.1 kHz mono PCM_16 WAV with gentle peak ceiling (no hard clipping)."""
    mono, sr = load_mono_float(src_wav)
    if sr != target_sr:
        from scipy.signal import resample_poly

        mono = resample_poly(mono, target_sr, sr).astype(np.float32)

    # Remove DC offset
    mono = mono - float(np.mean(mono))
    peak = float(np.max(np.abs(mono))) if mono.size else 0.0
    ceiling = float(10.0 ** (target_peak_dbfs / 20.0))
    if peak > 1e-6:
        # Attenuate hot clips or gently lift very quiet clips by at most +12 dB
        gain = min(ceiling / peak, 4.0)
        mono = np.clip(mono * gain, -ceiling, ceiling).astype(np.float32)

    dst_wav.parent.mkdir(parents=True, exist_ok=True)
    sf.write(str(dst_wav), mono, target_sr, subtype="PCM_16")
    return {
        "path": str(dst_wav),
        "sample_rate": target_sr,
        "duration_sec": round(float(mono.size) / float(target_sr), 4),
        "sha256": sha256_file(dst_wav),
    }


def compute_style_vectors_table(
    records: list[dict[str, Any]],
    embeddings_by_clip_id: dict[str, np.ndarray],
    *,
    default_style: str = "Neutral",
) -> tuple[np.ndarray, dict[str, int]]:
    """Compute duplicate-free (num_styles, D) style_vectors.npy and style2id mapping.

    Avoids Style-Bert-VITS2's upstream default_style.py bug where a 'Neutral/'
    subdirectory causes duplicate 'Neutral' entries in style2id.
    """
    grouped: dict[str, list[np.ndarray]] = defaultdict(list)
    all_vecs: list[np.ndarray] = []

    for row in records:
        clip_id = str(row["clip_id"])
        vec = embeddings_by_clip_id.get(clip_id)
        if vec is None:
            continue
        arr = np.asarray(vec, dtype=np.float32).reshape(-1)
        if np.isnan(arr).any():
            continue
        grouped[str(row["style"])].append(arr)
        all_vecs.append(arr)

    if not all_vecs:
        raise ValueError("Cannot compute style_vectors.npy: no valid embeddings available.")

    # Index 0 is always Neutral (mean of Neutral bucket if available, else global mean)
    ordered_styles = [default_style] + sorted(
        style for style in grouped if style != default_style and grouped[style]
    )

    vectors: list[np.ndarray] = []
    style2id: dict[str, int] = {}
    for idx, style in enumerate(ordered_styles):
        vecs = grouped[style] if grouped[style] else all_vecs
        mean_vec = np.mean(np.stack(vecs, axis=0), axis=0).astype(np.float32)
        vectors.append(mean_vec)
        style2id[style] = idx

    return np.stack(vectors, axis=0), style2id


def build_leak_free_splits(
    accepted_records: list[dict[str, Any]],
    *,
    enrollment_hashes: set[str] | None = None,
    eval_fixed_count: int = 30,
    val_ratio: float = 0.05,
    seed: int = 42,
) -> dict[str, list[dict[str, Any]]]:
    """Deterministically partition clean records into train / val / eval_30 with zero overlap.

    - Any clip whose audio SHA-256 matches an enrollment reference is excluded.
    - Fixed eval set prioritizes gold-tier utterances stratified across active emotion buckets.
    - Validation set is stratified across buckets from the remaining pool.
    """
    excluded = set(enrollment_hashes or ())
    filtered: list[dict[str, Any]] = []
    seen_hashes: set[str] = set()
    leaked_count = 0

    for row in accepted_records:
        audio_hash = str(row.get("audio_sha256", "")).lower()
        if audio_hash and audio_hash in excluded:
            leaked_count += 1
            continue
        if audio_hash and audio_hash in seen_hashes:
            continue
        if audio_hash:
            seen_hashes.add(audio_hash)
        filtered.append(dict(row))

    rng = random.Random(seed)
    by_style: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for row in filtered:
        by_style[str(row["style"])].append(row)

    for style in by_style:
        # Sort deterministically by tier (gold first) then clip_id, then shuffle within tier
        gold = sorted(
            [r for r in by_style[style] if r.get("tier") == "gold"],
            key=lambda r: str(r["clip_id"]),
        )
        silver = sorted(
            [r for r in by_style[style] if r.get("tier") != "gold"],
            key=lambda r: str(r["clip_id"]),
        )
        rng.shuffle(gold)
        rng.shuffle(silver)
        by_style[style] = gold + silver

    # Round-robin stratified pick for fixed eval_30 (capped at <=15% of total corpus)
    target_eval = min(eval_fixed_count, max(0, int(len(filtered) * 0.15)))
    eval_rows: list[dict[str, Any]] = []
    eval_ids: set[str] = set()
    style_names = sorted(by_style.keys())
    cursors = {style: 0 for style in style_names}

    while len(eval_rows) < target_eval:
        progressed = False
        for style in style_names:
            if len(eval_rows) >= target_eval:
                break
            pool = by_style[style]
            # Keep at least 2 items per style for train/val when possible
            if cursors[style] < max(0, len(pool) - 2):
                item = pool[cursors[style]]
                cursors[style] += 1
                eval_rows.append(item)
                eval_ids.add(str(item["clip_id"]))
                progressed = True
        if not progressed:
            break

    train_rows: list[dict[str, Any]] = []
    val_rows: list[dict[str, Any]] = []
    for style in style_names:
        remaining = [r for r in by_style[style] if str(r["clip_id"]) not in eval_ids]
        if not remaining:
            continue
        n_val = max(1, int(round(len(remaining) * val_ratio))) if len(remaining) >= 4 else 0
        val_rows.extend(remaining[:n_val])
        train_rows.extend(remaining[n_val:])

    return {
        "train": sorted(train_rows, key=lambda r: str(r["clip_id"])),
        "val": sorted(val_rows, key=lambda r: str(r["clip_id"])),
        "eval_30": sorted(eval_rows, key=lambda r: str(r["clip_id"])),
        "excluded_enrollment_leaks": [{"count": leaked_count}] if leaked_count else [],
    }


def _format_esd_line(rel_wav_posix: str, speaker: str, text: str) -> str:
    clean_text = text.replace("|", " ").replace("\n", " ").strip()
    return f"{rel_wav_posix}|{speaker}|JP|{clean_text}"


def export_clean_bundle(
    *,
    accepted_records: list[dict[str, Any]],
    quarantine_records: list[dict[str, Any]],
    rejected_summary: dict[str, int],
    embeddings_by_clip_id: dict[str, np.ndarray],
    enrollment_hashes: set[str],
    fold_report: dict[str, Any],
    bundle_dir: Path,
    config: Phase1Config,
) -> dict[str, Any]:
    """Write complete Style-Bert-VITS2 v4 dataset bundle ready for L1/L2/L3 and HF upload."""
    bundle_dir.mkdir(parents=True, exist_ok=True)
    wavs_root = bundle_dir / "wavs"
    wavs_root.mkdir(parents=True, exist_ok=True)

    splits = build_leak_free_splits(
        accepted_records,
        enrollment_hashes=enrollment_hashes,
        eval_fixed_count=config.eval_fixed_count,
        val_ratio=config.val_ratio,
        seed=config.seed,
    )

    exported_records: list[dict[str, Any]] = []
    split_lines: dict[str, list[str]] = {"train": [], "val": [], "eval_30": []}
    exported_embeddings: dict[str, np.ndarray] = {}

    for split_name in ("train", "val", "eval_30"):
        for row in splits[split_name]:
            clip_id = str(row["clip_id"])
            style = str(row["style"])
            src_wav = Path(str(row["wav_path"]))
            rel_wav = Path(style) / f"{clip_id}.wav"
            dst_wav = wavs_root / rel_wav

            cond_meta = condition_wav_to_44k_pcm16(
                src_wav,
                dst_wav,
                target_sr=config.sample_rate,
                target_peak_dbfs=config.target_peak_dbfs,
            )

            # Save matching 256-dim WeSpeaker style embedding beside WAV (`*.wav.npy`)
            emb = embeddings_by_clip_id.get(clip_id)
            if emb is not None:
                arr = np.asarray(emb, dtype=np.float32).reshape(-1)
                np.save(str(dst_wav) + ".npy", arr)
                exported_embeddings[clip_id] = arr

            rel_posix = rel_wav.as_posix()
            split_lines[split_name].append(
                _format_esd_line(rel_posix, config.speaker_name, str(row["text"]))
            )

            out_row = dict(row)
            out_row["split"] = split_name
            out_row["bundle_wav"] = f"wavs/{rel_posix}"
            out_row["bundle_wav_sha256"] = cond_meta["sha256"]
            out_row["duration_sec"] = cond_meta["duration_sec"]
            exported_records.append(out_row)

    # Write Style-Bert-VITS2 lists
    (bundle_dir / "train.list").write_text("\n".join(split_lines["train"]) + "\n", encoding="utf-8")
    (bundle_dir / "val.list").write_text("\n".join(split_lines["val"]) + "\n", encoding="utf-8")
    (bundle_dir / "eval_30.list").write_text("\n".join(split_lines["eval_30"]) + "\n", encoding="utf-8")
    # esd.list contains train + val (eval_30 stays strictly held out)
    esd_lines = split_lines["train"] + split_lines["val"]
    (bundle_dir / "esd.list").write_text("\n".join(esd_lines) + "\n", encoding="utf-8")

    # Compute duplicate-free style_vectors.npy & style2id.json using train+val only (no eval leak)
    train_val_rows = [r for r in exported_records if r["split"] in {"train", "val"}]
    style_table_info: dict[str, Any] = {"style2id": {}, "shape": None}
    if exported_embeddings and train_val_rows:
        style_vecs, style2id = compute_style_vectors_table(
            train_val_rows,
            exported_embeddings,
            default_style=config.fallback_bucket,
        )
        np.save(bundle_dir / "style_vectors.npy", style_vecs)
        (bundle_dir / "style2id.json").write_text(
            json.dumps(style2id, ensure_ascii=False, indent=2),
            encoding="utf-8",
        )
        style_table_info = {"style2id": style2id, "shape": list(style_vecs.shape)}

    # Write JSONL metadata & quarantine records
    with (bundle_dir / "metadata.jsonl").open("w", encoding="utf-8") as handle:
        for row in exported_records:
            handle.write(json.dumps(row, ensure_ascii=False) + "\n")
    with (bundle_dir / "quarantine.jsonl").open("w", encoding="utf-8") as handle:
        for row in quarantine_records:
            handle.write(json.dumps(row, ensure_ascii=False) + "\n")
    (bundle_dir / "rejected_summary.json").write_text(
        json.dumps(rejected_summary, ensure_ascii=False, indent=2),
        encoding="utf-8",
    )

    # Per-bucket final stats
    bucket_stats: dict[str, dict[str, Any]] = defaultdict(lambda: {"clips": 0, "seconds": 0.0})
    for row in train_val_rows:
        st = str(row["style"])
        bucket_stats[st]["clips"] += 1
        bucket_stats[st]["seconds"] += float(row["duration_sec"])
    for st in bucket_stats:
        bucket_stats[st]["seconds"] = round(float(bucket_stats[st]["seconds"]), 2)

    manifest = {
        "schema_version": 1,
        "created_at_utc": datetime.now(UTC).isoformat(),
        "speaker": config.speaker_name,
        "source_hf_repo": config.raw_hf_repo,
        "target_hf_repo": config.clean_hf_repo,
        "sample_rate": config.sample_rate,
        "counts": {
            "train": len(split_lines["train"]),
            "val": len(split_lines["val"]),
            "eval_30": len(split_lines["eval_30"]),
            "quarantine": len(quarantine_records),
            "rejected_total": sum(rejected_summary.values()),
        },
        "total_train_val_seconds": round(
            sum(float(r["duration_sec"]) for r in train_val_rows), 2
        ),
        "buckets_train_val": dict(sorted(bucket_stats.items())),
        "bucket_fold_report": fold_report,
        "style_vectors": style_table_info,
        "rejected_reasons": rejected_summary,
        "config": config.to_dict(),
    }
    (bundle_dir / "dataset_manifest.json").write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    return manifest


def upload_bundle_to_hf(
    bundle_dir: Path,
    repo_id: str,
    *,
    token: str | None = None,
    commit_message: str = "Upload Elaina SBV2 v4 Phase 1 cleaned & bucketed dataset",
) -> str:
    """Upload the verified clean dataset bundle to a private Hugging Face dataset repo."""
    from huggingface_hub import HfApi

    api = HfApi(token=token)
    api.create_repo(repo_id=repo_id, repo_type="dataset", private=True, exist_ok=True)
    result = api.upload_folder(
        folder_path=str(bundle_dir),
        repo_id=repo_id,
        repo_type="dataset",
        commit_message=commit_message,
    )
    return str(result)
