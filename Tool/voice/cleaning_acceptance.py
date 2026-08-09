#!/usr/bin/env python3
"""Prepare and score fixed separation/segmentation acceptance windows."""
from __future__ import annotations

import argparse
import csv
import hashlib
import json
import math
import shutil
import subprocess
import time
from dataclasses import asdict
from pathlib import Path

import numpy as np
import soundfile as sf

from voice_separation import PROFILES, SeparationError, separate_audio, sha256_file
from utterance_segmentation import SegmentationConfig, semantic_review_reason

PROJ = Path(__file__).resolve().parents[2]
DEFAULT_WINDOWS = Path(__file__).with_name("cleaning_acceptance_windows.json")
DEFAULT_OUTPUT = PROJ / "Voice" / "Evaluation" / "cleaning"
DEMUCS_MODEL_DIR = PROJ / "Voice" / "Engines" / "Demucs"
HF_MODEL_DIR = PROJ / "Voice" / "Engines" / "HuggingFace"
SCHEMA_VERSION = 1


def canonical_hash(value: object) -> str:
    encoded = json.dumps(
        value, ensure_ascii=False, sort_keys=True, separators=(",", ":")
    ).encode("utf-8")
    return hashlib.sha256(encoded).hexdigest()


def load_windows(path: Path) -> list[dict]:
    payload = json.loads(path.read_text(encoding="utf-8"))
    if payload.get("schema_version") != 1:
        raise ValueError("cleaning acceptance window schema_version must be 1")
    windows = payload.get("windows")
    if not isinstance(windows, list) or not windows:
        raise ValueError("cleaning acceptance suite has no windows")
    ids = [str(item.get("id", "")) for item in windows]
    if any(not item for item in ids) or len(ids) != len(set(ids)):
        raise ValueError("cleaning acceptance window ids must be non-empty and unique")
    for item in windows:
        if item.get("separation_profile") not in PROFILES:
            raise ValueError(f"unknown profile in window {item['id']}")
        if float(item.get("duration_seconds", 0)) <= 0:
            raise ValueError(f"invalid duration in window {item['id']}")
    return windows


def resolve_source(path_value: str) -> Path:
    path = Path(path_value)
    if not path.is_absolute():
        path = PROJ / path
    return path.resolve()


def extract_window(window: dict, destination: Path) -> None:
    source = resolve_source(str(window["source_path"]))
    if not source.is_file():
        raise FileNotFoundError(f"acceptance source not found: {source}")
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("ffmpeg is required for acceptance-window extraction")
    destination.parent.mkdir(parents=True, exist_ok=True)
    command = [
        ffmpeg,
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-ss",
        str(window["start_seconds"]),
        "-t",
        str(window["duration_seconds"]),
        "-i",
        str(source),
        "-vn",
        "-ar",
        "44100",
        "-c:a",
        "pcm_f32le",
        str(destination),
    ]
    completed = subprocess.run(command, check=False, capture_output=True, text=True)
    if completed.returncode != 0 or not destination.is_file():
        raise RuntimeError(f"ffmpeg extraction failed: {completed.stderr.strip()}")


def _mono(audio: np.ndarray) -> np.ndarray:
    if audio.ndim == 1:
        return audio.astype(np.float64)
    return np.mean(audio, axis=1, dtype=np.float64)


def _rms(audio: np.ndarray) -> float:
    return float(np.sqrt(np.mean(np.square(audio)))) if len(audio) else 0.0


def _db(value: float) -> float | None:
    return round(20.0 * math.log10(value), 4) if value > 1e-12 else None


def _frame_rms(audio: np.ndarray, sample_rate: int) -> np.ndarray:
    frame = max(1, int(0.040 * sample_rate))
    hop = max(1, int(0.020 * sample_rate))
    if len(audio) < frame:
        return np.array([_rms(audio)], dtype=np.float64)
    return np.array(
        [_rms(audio[start : start + frame]) for start in range(0, len(audio) - frame + 1, hop)],
        dtype=np.float64,
    )


def audio_metrics(path: Path) -> dict:
    audio, sample_rate = sf.read(str(path), always_2d=True)
    mono = _mono(audio)
    peak = float(np.max(np.abs(audio))) if len(audio) else 0.0
    frame_rms = _frame_rms(mono, sample_rate)
    return {
        "path": str(path.resolve()),
        "sha256": sha256_file(path),
        "sample_rate": sample_rate,
        "channels": int(audio.shape[1]),
        "duration_seconds": round(len(audio) / sample_rate, 6),
        "rms_dbfs": _db(_rms(mono)),
        "peak_dbfs": _db(peak),
        "clipped_sample_ratio": round(float(np.mean(np.abs(audio) >= 0.9999)), 8),
        "dc_offset": round(float(np.mean(mono)), 8),
        "frame_rms_p10_dbfs": _db(float(np.percentile(frame_rms, 10))),
        "frame_rms_p50_dbfs": _db(float(np.percentile(frame_rms, 50))),
        "frame_rms_p90_dbfs": _db(float(np.percentile(frame_rms, 90))),
    }


def paired_separation_proxies(raw_path: Path, vocal_path: Path, residual_path: Path) -> dict:
    raw, raw_sr = sf.read(str(raw_path), always_2d=True)
    vocal, vocal_sr = sf.read(str(vocal_path), always_2d=True)
    residual, residual_sr = sf.read(str(residual_path), always_2d=True)
    if len({raw_sr, vocal_sr, residual_sr}) != 1:
        return {"status": "not_available", "reason": "sample_rate_mismatch"}
    sample_count = min(len(raw), len(vocal), len(residual))
    channel_count = min(raw.shape[1], vocal.shape[1], residual.shape[1])
    raw = raw[:sample_count, :channel_count].astype(np.float64)
    vocal = vocal[:sample_count, :channel_count].astype(np.float64)
    residual = residual[:sample_count, :channel_count].astype(np.float64)
    reconstruction_error = _rms((vocal + residual - raw).reshape(-1)) / max(
        _rms(raw.reshape(-1)), 1e-12
    )

    raw_mono = _mono(raw)
    vocal_mono = _mono(vocal)
    residual_mono = _mono(residual)
    frame = max(1, int(0.040 * raw_sr))
    hop = max(1, int(0.020 * raw_sr))
    raw_frames = _frame_rms(raw_mono, raw_sr)
    vocal_frames = _frame_rms(vocal_mono, raw_sr)
    frame_count = min(len(raw_frames), len(vocal_frames))
    raw_frames = raw_frames[:frame_count]
    vocal_frames = vocal_frames[:frame_count]
    activity_threshold = max(float(np.percentile(vocal_frames, 55)), 1e-5)
    active = vocal_frames >= activity_threshold
    inactive = ~active

    def ratio_db(numerator: np.ndarray, denominator: np.ndarray, mask: np.ndarray) -> float | None:
        if not np.any(mask):
            return None
        num = _rms(numerator[mask])
        den = _rms(denominator[mask])
        return _db(num / max(den, 1e-12))

    non_speech_attenuation = ratio_db(raw_frames, vocal_frames, inactive)
    active_level_delta = ratio_db(vocal_frames, raw_frames, active)
    residual_level_delta = _db(
        _rms(residual_mono) / max(_rms(raw_mono), 1e-12)
    )
    correlation = None
    if np.std(vocal_mono) > 1e-9 and np.std(residual_mono) > 1e-9:
        correlation = round(float(np.corrcoef(vocal_mono, residual_mono)[0, 1]), 6)
    return {
        "status": "proxy_only_no_isolated_ground_truth",
        "reconstruction_error_db": _db(reconstruction_error),
        "non_speech_attenuation_db_proxy": non_speech_attenuation,
        "active_speech_level_delta_db_proxy": active_level_delta,
        "residual_level_delta_db_proxy": residual_level_delta,
        "vocal_residual_correlation_proxy": correlation,
        "activity_frame_ratio": round(float(np.mean(active)), 6),
        "interpretation": (
            "Use only for regression detection. Promote a profile only after paired "
            "raw/vocal/residual listening confirms speech preservation."
        ),
    }


def separation_route_recommendation(proxies: dict) -> dict:
    if proxies.get("status") != "proxy_only_no_isolated_ground_truth":
        return {"route": "manual_review", "reason": "proxies_unavailable"}
    attenuation = proxies.get("non_speech_attenuation_db_proxy")
    residual_delta = proxies.get("residual_level_delta_db_proxy")
    if (
        attenuation is not None
        and residual_delta is not None
        and attenuation < 3.0
        and residual_delta < -18.0
    ):
        return {
            "route": "raw_preferred_pending_listening",
            "reason": "little removable background detected; avoid unnecessary separation damage",
        }
    return {
        "route": "separated_vocals_pending_listening",
        "reason": "meaningful background/residual energy detected",
    }


def write_listening_sheet(rows: list[dict], destination: Path) -> None:
    fields = [
        "window_id",
        "raw_path",
        "vocals_path",
        "residual_path",
        "background_attenuation_1_to_5",
        "speech_preservation_1_to_5",
        "breath_fricative_preservation_1_to_5",
        "seam_or_musical_noise_1_to_5",
        "notes",
    ]
    with destination.open("w", encoding="utf-8-sig", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=fields)
        writer.writeheader()
        for row in rows:
            writer.writerow(row)


def _boundary_audio_metrics(audio: np.ndarray, sample_rate: int) -> dict:
    mono = _mono(audio)
    overall = _rms(mono)
    edge_samples = max(1, int(0.030 * sample_rate))
    head = _rms(mono[:edge_samples])
    tail = _rms(mono[-edge_samples:])
    threshold = max(overall * 0.10, 1e-5)
    active = np.flatnonzero(np.abs(mono) >= threshold)
    if len(active):
        head_context_ms = active[0] / sample_rate * 1000.0
        tail_context_ms = (len(mono) - 1 - active[-1]) / sample_rate * 1000.0
    else:
        head_context_ms = tail_context_ms = len(mono) / sample_rate * 1000.0
    return {
        "head_edge_to_body_db_proxy": _db(head / max(overall, 1e-12)),
        "tail_edge_to_body_db_proxy": _db(tail / max(overall, 1e-12)),
        "head_context_ms_proxy": round(head_context_ms, 3),
        "tail_context_ms_proxy": round(tail_context_ms, 3),
    }


def _acoustic_quarantine_row(acoustic: object) -> dict:
    """Return the same quarantine schema used by aligned ASR units."""
    start = round(float(acoustic.start), 6)
    end = round(float(acoustic.end), 6)
    return {
        "status": "quarantine",
        "start": start,
        "end": end,
        "duration": round(end - start, 6),
        "text": "",
        "asr_backend": "not_run_acoustic_quarantine",
        "acoustic_boundary_reason": acoustic.boundary_reason,
        "acoustic_boundary_confidence": acoustic.boundary_confidence,
        "aligned_boundary_reason": None,
        "aligned_boundary_confidence": None,
        "quarantine_reason": acoustic.quarantine_reason,
        "semantic_review_reason": None,
    }


def segment_window(
    vocal_path: Path,
    window_dir: Path,
    runtime_cache: dict,
) -> tuple[dict, list[dict]]:
    """Run acoustic assembly and aligned ASR on one separated vocal window."""
    from demix_and_transcribe import (
        detect_speech_segments,
        load_vad,
        load_whisper,
        transcribe_and_align_segment,
    )
    from utterance_segmentation import SegmentationConfig

    if "vad" not in runtime_cache:
        runtime_cache["vad"] = load_vad()
    if "asr" not in runtime_cache:
        runtime_cache["asr"] = load_whisper("medium", "auto")
    vad_model, get_ts_fn = runtime_cache["vad"]
    asr_backend = runtime_cache["asr"]
    config = SegmentationConfig()
    detected, full_audio_16k = detect_speech_segments(
        vocal_path,
        vad_model,
        get_ts_fn,
        vad_threshold=0.50,
        min_silence_duration_ms=120,
        speech_pad_ms=60,
        max_segment_sec=config.soft_max_seconds,
        hard_max_segment_sec=config.hard_max_seconds,
        sentence_pause_ms=int(config.sentence_pause_seconds * 1000),
        head_pad_ms=int(config.head_pad_seconds * 1000),
        tail_pad_ms=int(config.tail_pad_seconds * 1000),
    )
    vocal_audio, vocal_sr = sf.read(str(vocal_path), always_2d=True)
    vocal_mono = _mono(vocal_audio).astype(np.float32)
    utterance_dir = window_dir / "utterances"
    utterance_dir.mkdir(parents=True, exist_ok=True)
    manifest_rows = []
    listening_rows = []
    utterance_index = 0
    started = time.perf_counter()

    for detected_segment in detected:
        acoustic = detected_segment.boundary
        if not acoustic.accepted:
            manifest_rows.append(_acoustic_quarantine_row(acoustic))
            continue
        chunk = detected_segment.chunk
        peak = float(np.max(np.abs(chunk))) if len(chunk) else 0.0
        asr_audio = chunk / peak * 0.95 if peak > 0 else chunk
        units = transcribe_and_align_segment(
            asr_audio,
            asr_backend,
            absolute_seg_start=detected_segment.start,
            segmentation_config=config,
        )
        for unit in units:
            row = {
                "status": "accepted" if unit["accepted"] else "quarantine",
                "start": round(float(unit["start"]), 6),
                "end": round(float(unit["end"]), 6),
                "duration": round(float(unit["end"] - unit["start"]), 6),
                "text": unit["text"],
                "asr_backend": unit["asr_backend"],
                "acoustic_boundary_reason": acoustic.boundary_reason,
                "acoustic_boundary_confidence": acoustic.boundary_confidence,
                "aligned_boundary_reason": unit["boundary_reason"],
                "aligned_boundary_confidence": unit["boundary_confidence"],
                "quarantine_reason": unit["quarantine_reason"],
                "semantic_review_reason": semantic_review_reason(unit["text"]),
            }
            if not unit["accepted"]:
                manifest_rows.append(row)
                continue
            start_sample = max(0, int(round(unit["start"] * vocal_sr)))
            end_sample = min(len(vocal_mono), int(round(unit["end"] * vocal_sr)))
            utterance = vocal_mono[start_sample:end_sample]
            if not len(utterance):
                row["status"] = "quarantine"
                row["quarantine_reason"] = "empty_audio_slice"
                manifest_rows.append(row)
                continue
            out_path = utterance_dir / f"utt_{utterance_index:03d}.wav"
            sf.write(str(out_path), utterance, vocal_sr, subtype="PCM_24")
            row["path"] = str(out_path.resolve())
            row["sha256"] = sha256_file(out_path)
            row["boundary_audio_proxies"] = _boundary_audio_metrics(utterance, vocal_sr)
            manifest_rows.append(row)
            listening_rows.append(
                {
                    "utterance_id": f"{window_dir.name}/utt_{utterance_index:03d}",
                    "path": str(out_path.resolve()),
                    "text": unit["text"],
                    "source_start_seconds": unit["start"],
                    "source_end_seconds": unit["end"],
                    "complete_sentence_1_to_5": "",
                    "natural_head_tail_1_to_5": "",
                    "single_speaker_1_to_5": "",
                    "background_cleanliness_1_to_5": "",
                    "echo_or_reverb_1_to_5": "",
                    "notes": "",
                }
            )
            utterance_index += 1

    manifest_path = window_dir / "segmentation_manifest.json"
    manifest_path.write_text(
        json.dumps(manifest_rows, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    reasoning_rows = []
    accepted_sequence = [row for row in manifest_rows if row["status"] == "accepted"]
    for index, row in enumerate(accepted_sequence):
        if not row.get("semantic_review_reason"):
            continue
        reasoning_rows.append(
            {
                "utterance_index": index,
                "previous_text": accepted_sequence[index - 1]["text"] if index else "",
                "text": row["text"],
                "next_text": (
                    accepted_sequence[index + 1]["text"]
                    if index + 1 < len(accepted_sequence)
                    else ""
                ),
                "acoustic_boundary_reason": row["acoustic_boundary_reason"],
                "task": (
                    "Classify only: complete, intentional_fragment, truncated, or "
                    "transcription_suspect. Do not invent timestamps or request an "
                    "audio cut without aligned acoustic evidence."
                ),
            }
        )
    reasoning_path = window_dir / "text_reasoning_queue.jsonl"
    reasoning_path.write_text(
        "".join(json.dumps(item, ensure_ascii=False) + "\n" for item in reasoning_rows),
        encoding="utf-8",
    )
    accepted = [row for row in manifest_rows if row["status"] == "accepted"]
    quarantined = [row for row in manifest_rows if row["status"] == "quarantine"]
    summary = {
        "status": "complete",
        "runtime_seconds": round(time.perf_counter() - started, 3),
        "asr_backend": asr_backend.name,
        "acoustic_candidate_count": len(detected),
        "accepted_count": len(accepted),
        "quarantine_count": len(quarantined),
        "accepted_duration_seconds": round(sum(row["duration"] for row in accepted), 3),
        "manifest": str(manifest_path.resolve()),
        "text_reasoning_review_count": len(reasoning_rows),
        "text_reasoning_queue": str(reasoning_path.resolve()),
    }
    return summary, listening_rows


def write_utterance_listening_sheet(rows: list[dict], destination: Path) -> None:
    fields = [
        "utterance_id",
        "path",
        "text",
        "source_start_seconds",
        "source_end_seconds",
        "complete_sentence_1_to_5",
        "natural_head_tail_1_to_5",
        "single_speaker_1_to_5",
        "background_cleanliness_1_to_5",
        "echo_or_reverb_1_to_5",
        "notes",
    ]
    with destination.open("w", encoding="utf-8-sig", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=fields)
        writer.writeheader()
        writer.writerows(rows)


def publish_listening_stems(
    vocals: Path,
    residual: Path,
    window_dir: Path,
) -> tuple[Path, Path]:
    """Publish verified, flat listening paths while retaining internal caches."""
    window_dir.mkdir(parents=True, exist_ok=True)
    published = (
        (vocals, window_dir / "vocals.wav"),
        (residual, window_dir / "background.wav"),
    )
    for source, destination in published:
        expected_hash = sha256_file(source)
        temporary = destination.with_name(f".{destination.name}.publishing")
        try:
            shutil.copy2(source, temporary)
            if sha256_file(temporary) != expected_hash:
                raise RuntimeError(f"published stem hash mismatch: {destination}")
            temporary.replace(destination)
        finally:
            if temporary.exists():
                temporary.unlink()
    return published[0][1], published[1][1]


def run_suite(
    windows_path: Path,
    output_root: Path,
    skip_separation: bool,
    skip_segmentation: bool,
) -> Path:
    windows = load_windows(windows_path)
    selected_profiles = {
        name: asdict(PROFILES[name])
        for name in sorted({window["separation_profile"] for window in windows})
    }
    suite_contract = {
        "schema_version": SCHEMA_VERSION,
        "windows": windows,
        "separation_profiles": selected_profiles,
        "segmentation_config": asdict(SegmentationConfig()),
        "asr_policy": "auto: whisperx -> openai-whisper -> faster-whisper",
    }
    suite_id = canonical_hash(suite_contract)[:12]
    suite_dir = output_root / f"cleaning-{suite_id}"
    suite_dir.mkdir(parents=True, exist_ok=True)
    reports = []
    listening_rows = []
    utterance_listening_rows = []
    runtime_cache: dict = {}

    for window in windows:
        window_dir = suite_dir / window["id"]
        source_path = window_dir / "source.wav"
        if not source_path.exists():
            extract_window(window, source_path)
        row = {
            "window_id": window["id"],
            "source_kind": window["source_kind"],
            "review_focus": window["review_focus"],
            "raw": audio_metrics(source_path),
        }
        listen = {
            "window_id": window["id"],
            "raw_path": str(source_path.resolve()),
            "vocals_path": "",
            "residual_path": "",
            "background_attenuation_1_to_5": "",
            "speech_preservation_1_to_5": "",
            "breath_fricative_preservation_1_to_5": "",
            "seam_or_musical_noise_1_to_5": "",
            "notes": "",
        }
        if not skip_separation:
            profile = PROFILES[window["separation_profile"]]
            started = time.perf_counter()
            vocals, residual, manifest = separate_audio(
                source_path,
                suite_dir / ".separation-cache" / window["id"],
                profile,
                model_cache_dir=DEMUCS_MODEL_DIR,
                hf_cache_dir=HF_MODEL_DIR,
            )
            vocals, residual = publish_listening_stems(
                vocals,
                residual,
                window_dir,
            )
            row["separation_runtime_seconds"] = round(time.perf_counter() - started, 3)
            row["separation_manifest"] = str(manifest.resolve())
            row["vocals"] = audio_metrics(vocals)
            row["residual"] = audio_metrics(residual)
            proxies = paired_separation_proxies(source_path, vocals, residual)
            row["separation_proxies"] = proxies
            row["route_recommendation"] = separation_route_recommendation(proxies)
            listen["vocals_path"] = str(vocals.resolve())
            listen["residual_path"] = str(residual.resolve())
            if not skip_segmentation:
                segmentation, utterance_rows = segment_window(
                    vocals, window_dir, runtime_cache
                )
                row["segmentation"] = segmentation
                utterance_listening_rows.extend(utterance_rows)
            else:
                row["segmentation"] = {"status": "not_run"}
        else:
            row["separation"] = {"status": "not_run"}
        reports.append(row)
        listening_rows.append(listen)

    report = {
        "schema_version": SCHEMA_VERSION,
        "suite_id": suite_id,
        "windows_file": str(windows_path.resolve()),
        "suite_contract": suite_contract,
        "window_count": len(windows),
        "results": reports,
    }
    report_path = suite_dir / "cleaning_acceptance_report.json"
    report_path.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    write_listening_sheet(listening_rows, suite_dir / "paired_listening_sheet.csv")
    write_utterance_listening_sheet(
        utterance_listening_rows, suite_dir / "utterance_listening_sheet.csv"
    )
    return report_path


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--windows", type=Path, default=DEFAULT_WINDOWS)
    parser.add_argument("--output-root", type=Path, default=DEFAULT_OUTPUT)
    parser.add_argument("--skip-separation", action="store_true")
    parser.add_argument("--skip-segmentation", action="store_true")
    args = parser.parse_args()
    try:
        report = run_suite(
            args.windows,
            args.output_root,
            args.skip_separation,
            args.skip_segmentation,
        )
        print(f"Cleaning acceptance report: {report}")
        return 0
    except (FileNotFoundError, ValueError, RuntimeError, SeparationError) as exc:
        print(f"ERROR: {exc}")
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
