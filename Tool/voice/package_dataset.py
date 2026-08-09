#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Package processed voice segments into a reproducible training dataset.

Metadata is joined by ``(source, episode, stem)``.  Missing or ambiguous
provenance is a hard error: silently pairing a WAV with another episode's text
is worse than stopping the package operation.
"""
from __future__ import annotations

import argparse
import hashlib
import io
import json
import re
import shutil
import sys
from datetime import datetime
from pathlib import Path

import soundfile as sf

PROJ = Path(__file__).resolve().parents[2]
DATA_DIR = PROJ / "Voice" / "Data"
PROCESS_DIR = DATA_DIR / "Process"
POSTPROCESS_DIR = PROCESS_DIR / "postprocess"
ECAPA_DIR = PROCESS_DIR / "ecapa"
POSTPROCESS_MANIFEST = POSTPROCESS_DIR / "training_manifest.json"
POSTPROCESS_SUMMARY = POSTPROCESS_DIR / "postprocess_summary.json"
DATASETS_DIR = DATA_DIR / "DataSets"

SOURCE_LABELS: dict[str, str] = {
    "anime": "anime",
    "dramaCD": "dramaCD",
    "extras": "extras",
}
DEFAULT_MIN_SIM = 0.68
SPEAKER = "Elaina"
LANGUAGE = "ja"
PIPELINE_VERSION = "voice-dataset-v2"
SegmentKey = tuple[str, str, str]


def _now_local() -> datetime:
    return datetime.now().astimezone()


def _sanitize_text(text: str) -> str:
    text = text.replace(" ", "、")
    text = re.sub(r'[~…★♪—\-_+=@#￥%&*（）()\[\]{}|\\\/;:\'"<>]', "", text)
    text = text.replace(",", "、").replace(".", "。").replace("?", "？").replace("!", "！")
    text = re.sub(r"、+", "、", text)
    text = re.sub(r"。+", "。", text)
    text = re.sub(r"([？！])。", r"\1", text)
    return text.strip()


def _sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def _canonical_hash(value: object) -> str:
    payload = json.dumps(
        value, ensure_ascii=False, sort_keys=True, separators=(",", ":")
    ).encode("utf-8")
    return hashlib.sha256(payload).hexdigest()


def _portable_repo_path(path: Path) -> str:
    return path.resolve().relative_to(PROJ.resolve()).as_posix()


def _segment_key(source: str, episode: str, path_value: str | Path) -> SegmentKey:
    stem = Path(str(path_value).replace("\\", "/")).stem
    if not source or not episode or not stem:
        raise ValueError(
            f"Incomplete segment identity: source={source!r}, "
            f"episode={episode!r}, path={path_value!r}"
        )
    return source, episode, stem


def _add_unique(index: dict[SegmentKey, dict], key: SegmentKey, entry: dict, label: str) -> None:
    if key in index:
        raise ValueError(f"Ambiguous {label} metadata for {key}")
    index[key] = entry


def _load_ecapa_index() -> dict[SegmentKey, dict]:
    index: dict[SegmentKey, dict] = {}
    for meta_file in sorted(ECAPA_DIR.glob("*/*/metadata.json")):
        source = meta_file.parent.parent.name
        episode = meta_file.parent.name
        entries = json.loads(meta_file.read_text(encoding="utf-8"))
        for entry in entries:
            key = _segment_key(source, episode, entry.get("path", ""))
            _add_unique(index, key, entry, "ECAPA")
    return index


def _load_postprocess_index() -> dict[SegmentKey, dict]:
    if not POSTPROCESS_MANIFEST.exists():
        raise FileNotFoundError(
            f"Postprocess manifest is required: {POSTPROCESS_MANIFEST}"
        )
    index: dict[SegmentKey, dict] = {}
    entries = json.loads(POSTPROCESS_MANIFEST.read_text(encoding="utf-8"))
    for entry in entries:
        key = _segment_key(
            str(entry.get("source", "")),
            str(entry.get("episode", "")),
            entry.get("wav_path") or entry.get("original_path") or "",
        )
        _add_unique(index, key, entry, "postprocess")
    return index


def _discover_sources() -> list[str]:
    if not POSTPROCESS_DIR.exists():
        return []
    return sorted(
        path.name
        for path in POSTPROCESS_DIR.iterdir()
        if path.is_dir() and path.name in SOURCE_LABELS
    )


def load_postprocess_segments(min_sim: float) -> list[dict]:
    """Load processed WAVs with collision-safe, two-stage provenance."""
    if not POSTPROCESS_DIR.exists():
        raise FileNotFoundError(f"Postprocess directory not found: {POSTPROCESS_DIR}")

    ecapa_index = _load_ecapa_index()
    post_index = _load_postprocess_index()
    segments: list[dict] = []
    seen_keys: set[SegmentKey] = set()

    for wav_path in sorted(POSTPROCESS_DIR.glob("*/*/*.wav")):
        relative = wav_path.relative_to(POSTPROCESS_DIR)
        source, episode = relative.parts[0], relative.parts[1]
        key = _segment_key(source, episode, wav_path)
        if key in seen_keys:
            raise ValueError(f"Duplicate postprocess WAV identity: {key}")
        seen_keys.add(key)

        post_meta = post_index.get(key)
        ecapa_meta = ecapa_index.get(key)
        if post_meta is None or ecapa_meta is None:
            missing = []
            if post_meta is None:
                missing.append("postprocess manifest")
            if ecapa_meta is None:
                missing.append("ECAPA metadata")
            raise ValueError(f"Missing {' and '.join(missing)} for {key}")

        sim = float(post_meta.get("similarity", ecapa_meta.get("similarity", 0.0)))
        if sim < min_sim:
            continue
        info = sf.info(str(wav_path))
        text = _sanitize_text(str(post_meta.get("text") or ecapa_meta.get("text") or ""))
        if not text:
            raise ValueError(f"Empty transcript for {key}")

        segments.append(
            {
                "key": key,
                "wav_path": wav_path,
                "source_path": _portable_repo_path(wav_path),
                "stem": key[2],
                "source": source,
                "episode": episode,
                "text": text,
                "similarity": round(sim, 6),
                "quality_tier": str(post_meta.get("quality_tier", "unknown")),
                "duration": round(float(info.duration), 6),
                "sample_rate": int(info.samplerate),
                "audio_sha256": _sha256_file(wav_path),
                "original_path": str(
                    post_meta.get("original_path") or ecapa_meta.get("path") or ""
                ).replace("\\", "/"),
                "ref_match": ecapa_meta.get("ref_match"),
            }
        )

    unpaired_manifest_rows = set(post_index).difference(seen_keys)
    if unpaired_manifest_rows:
        preview = sorted(unpaired_manifest_rows)[:5]
        raise ValueError(
            f"Postprocess manifest has {len(unpaired_manifest_rows)} rows without WAVs; "
            f"first entries: {preview}"
        )

    segments.sort(key=lambda item: item["key"])
    return segments


def infer_sources_from_segments(segments: list[dict]) -> list[str]:
    return sorted({item["source"] for item in segments})


def source_manifest_rows(segments: list[dict]) -> list[dict]:
    return [
        {
            "segment_id": "/".join(seg["key"]),
            "source_path": seg["source_path"],
            "original_path": seg["original_path"],
            "audio_sha256": seg["audio_sha256"],
            "text": seg["text"],
            "similarity": seg["similarity"],
            "quality_tier": seg["quality_tier"],
            "duration": seg["duration"],
            "sample_rate": seg["sample_rate"],
            "ref_match": seg["ref_match"],
        }
        for seg in segments
    ]


def dataset_identity(segments: list[dict]) -> tuple[str, list[dict]]:
    rows = source_manifest_rows(segments)
    return _canonical_hash({"pipeline": PIPELINE_VERSION, "segments": rows}), rows


def build_dataset_name(sources: list[str], dataset_id: str) -> str:
    source_label = "+".join(SOURCE_LABELS.get(source, source) for source in sources)
    return f"Elaina_{PIPELINE_VERSION}_{dataset_id[:12]}_{source_label}"


def _load_processing_summary() -> dict:
    if not POSTPROCESS_SUMMARY.exists():
        return {"status": "not_available"}
    return json.loads(POSTPROCESS_SUMMARY.read_text(encoding="utf-8"))


def package(
    segments: list[dict],
    sources: list[str],
    dry_run: bool = False,
    output_root: Path = DATASETS_DIR,
) -> Path | None:
    dataset_id, source_rows = dataset_identity(segments)
    dataset_name = build_dataset_name(sources, dataset_id)
    dataset_dir = output_root / dataset_name
    total_duration = sum(float(item["duration"]) for item in segments)
    tier_counts = {
        tier: sum(1 for item in segments if item["quality_tier"] == tier)
        for tier in ("gold", "silver", "unknown")
    }

    print("\n" + "=" * 70)
    print(f"DATASET: {dataset_name}")
    print(f"  Dataset ID: {dataset_id}")
    print(f"  Segments:   {len(segments)}")
    print(f"  Duration:   {total_duration / 60:.2f} min")
    print(f"  Gold/Silver: {tier_counts['gold']}/{tier_counts['silver']}")
    print(f"  Output:     {dataset_dir}")
    print("=" * 70)

    if dry_run:
        print("\n[DRY RUN] No files written.")
        return None

    if dataset_dir.exists():
        info_path = dataset_dir / "dataset_info.json"
        if info_path.exists():
            existing = json.loads(info_path.read_text(encoding="utf-8"))
            if existing.get("dataset_id") == dataset_id:
                print("  [REUSED] Identical versioned dataset already exists.")
                return dataset_dir
        raise FileExistsError(f"Refusing to overwrite dataset directory: {dataset_dir}")

    wavs_dir = dataset_dir / "wavs"
    wavs_dir.mkdir(parents=True, exist_ok=False)
    filelist_lines: list[str] = []
    manifest_entries: list[dict] = []

    for segment in segments:
        destination_relative = Path("wavs") / segment["source"] / segment["episode"] / segment["wav_path"].name
        destination = dataset_dir / destination_relative
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(segment["wav_path"], destination)
        copied_hash = _sha256_file(destination)
        if copied_hash != segment["audio_sha256"]:
            raise IOError(f"Hash mismatch after copy: {destination}")

        # This compatibility filelist is absolute by design; manifest paths are portable.
        filelist_lines.append(
            f"{destination.resolve()}|{SPEAKER}|{LANGUAGE}|{segment['text']}\n"
        )
        manifest_entries.append(
            {
                "segment_id": "/".join(segment["key"]),
                "wav_path": destination_relative.as_posix(),
                "source": segment["source"],
                "episode": segment["episode"],
                "text": segment["text"],
                "speaker": SPEAKER,
                "language": LANGUAGE,
                "duration": segment["duration"],
                "sample_rate": segment["sample_rate"],
                "similarity": segment["similarity"],
                "quality_tier": segment["quality_tier"],
                "audio_sha256": copied_hash,
                "source_path": segment["source_path"],
                "original_path": segment["original_path"],
                "ref_match": segment["ref_match"],
            }
        )

    (dataset_dir / "filelist.txt").write_text("".join(filelist_lines), encoding="utf-8")
    (dataset_dir / "manifest.json").write_text(
        json.dumps(manifest_entries, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    (dataset_dir / "source_manifest.json").write_text(
        json.dumps(source_rows, ensure_ascii=False, indent=2), encoding="utf-8"
    )

    info = {
        "name": dataset_name,
        "dataset_id": dataset_id,
        "pipeline_version": PIPELINE_VERSION,
        "created_at": _now_local().isoformat(),
        "sources": sources,
        "speaker": SPEAKER,
        "language": LANGUAGE,
        "total_segments": len(segments),
        "total_duration_seconds": round(total_duration, 3),
        "total_duration_minutes": round(total_duration / 60, 3),
        "quality_tier_counts": tier_counts,
        "sample_rates": sorted({item["sample_rate"] for item in segments}),
        "source_manifest_sha256": _canonical_hash(source_rows),
        "processing_summary": _load_processing_summary(),
        "path_contract": "manifest paths are dataset- or repository-relative POSIX paths",
    }
    (dataset_dir / "dataset_info.json").write_text(
        json.dumps(info, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    print(f"\n  Dataset ready: {dataset_dir}")
    return dataset_dir


def main() -> int:
    sys.stdout = io.TextIOWrapper(sys.stdout.buffer, encoding="utf-8", errors="replace")
    sys.stderr = io.TextIOWrapper(sys.stderr.buffer, encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(
        description="Package processed voice segments with strict provenance."
    )
    parser.add_argument("--sources", nargs="+", choices=list(SOURCE_LABELS), default=None)
    parser.add_argument("--min-sim", type=float, default=DEFAULT_MIN_SIM)
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--output-root", type=Path, default=DATASETS_DIR)
    args = parser.parse_args()

    print("=" * 70)
    print("ELAINA REPRODUCIBLE VOICE DATASET PACKAGER")
    print("=" * 70)
    try:
        segments = load_postprocess_segments(args.min_sim)
        if args.sources:
            selected = set(args.sources)
            segments = [item for item in segments if item["source"] in selected]
        if not segments:
            raise ValueError("No segments satisfy the requested source and similarity filters")
        sources = infer_sources_from_segments(segments)
        result = package(segments, sources, dry_run=args.dry_run, output_root=args.output_root)
        return 0 if args.dry_run or result is not None else 1
    except (FileNotFoundError, ValueError, FileExistsError, IOError) as exc:
        print(f"ERROR: {exc}")
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
