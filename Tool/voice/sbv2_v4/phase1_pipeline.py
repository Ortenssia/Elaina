#!/usr/bin/env python3
"""Phase 1 CLI orchestrator for Style-Bert-VITS2-RP v4 high-purity cleaning & bucketing."""

from __future__ import annotations

import argparse
import json
import os
import sys
from collections import Counter
from pathlib import Path
from typing import Any

import numpy as np
import soundfile as sf

# Allow reusing repository pause/alignment primitives from Tool/voice/utterance_segmentation.py
VOICE_TOOL_DIR = Path(__file__).resolve().parents[1]
if str(VOICE_TOOL_DIR) not in sys.path:
    sys.path.insert(0, str(VOICE_TOOL_DIR))

from utterance_segmentation import (  # noqa: E402
    AlignedSpan,
    SegmentationConfig,
    SpeechIsland,
    allocate_complete_unit_bounds,
    assemble_speech_islands,
    split_aligned_spans,
)

from .config import Phase1Config, RawAsset, detect_capabilities, discover_raw_assets  # noqa: E402
from .dataset_export import export_clean_bundle, upload_bundle_to_hf  # noqa: E402
from .emotion_bucket import (  # noqa: E402
    Emotion2VecRuntime,
    assign_emotion_bucket,
    enforce_bucket_minimums,
    extract_prosody_for_file,
)
from .review_html import (  # noqa: E402
    render_acceptance_review_html,
    render_bucket_and_quarantine_html,
)
from .separation import (  # noqa: E402
    AudioSeparatorRunner,
    decode_to_wav44k_float,
    load_mono_float,
    probe_audio_metrics,
    run_fixed_acceptance_windows,
    sha256_file,
)
from .speaker_purify import (  # noqa: E402
    AsrQualitySignals,
    EcapaRuntime,
    OverlapDetectorRuntime,
    SpeakerVerificationScores,
    WeSpeakerRuntime,
    build_enrollment_manifest,
    compute_centroid,
    compute_subwindow_slices,
    cosine_similarity,
    evaluate_speaker_candidate,
    load_enrollment_manifest,
)


def download_hf_inputs(config: Phase1Config, hf_token: str | None = None) -> tuple[Path, Path]:
    """Download raw media and pure Elaina enrollment refs from private HF repos."""
    from huggingface_hub import snapshot_download

    token = hf_token or os.environ.get("HF_TOKEN") or os.environ.get("HUGGINGFACE_HUB_TOKEN")
    if not token:
        raise RuntimeError("HF_TOKEN is required to pull private datasets from Hugging Face.")

    raw_snapshot = Path(
        snapshot_download(
            repo_id=config.raw_hf_repo,
            repo_type="dataset",
            local_dir=str(config.work_root / "00_hf_raw"),
            token=token,
        )
    )
    raw_dir = raw_snapshot / "Voice" / "Data" / "Raw"
    if not raw_dir.exists():
        raw_dir = raw_snapshot

    char_snapshot = Path(
        snapshot_download(
            repo_id=config.character_hf_repo,
            repo_type="dataset",
            local_dir=str(config.work_root / "00_hf_char"),
            allow_patterns=["Characters/Elaina/Voice/ref/**/*.wav"],
            token=token,
        )
    )
    ref_dir = char_snapshot / "Characters" / "Elaina" / "Voice" / "ref"
    return raw_dir, ref_dir


_SILERO_VAD_CACHE: tuple[Any, Any] | None = None


def _run_silero_vad_islands(wav_path: Path, config: Phase1Config) -> list[SpeechIsland]:
    """Detect speech islands with Silero VAD on 16 kHz resampled mono audio."""
    global _SILERO_VAD_CACHE
    import torch
    from scipy.signal import resample_poly

    mono, sr = load_mono_float(wav_path)
    wav_16k = resample_poly(mono, 16000, sr).astype(np.float32) if sr != 16000 else mono

    if _SILERO_VAD_CACHE is None:
        _SILERO_VAD_CACHE = torch.hub.load(
            repo_or_dir="snakers4/silero-vad",
            model="silero_vad",
            force_reload=False,
            trust_repo=True,
        )
    model, utils = _SILERO_VAD_CACHE
    get_speech_timestamps = utils[0]
    timestamps = get_speech_timestamps(
        torch.from_numpy(wav_16k),
        model,
        sampling_rate=16000,
        threshold=config.vad_threshold,
        min_silence_duration_ms=config.vad_min_silence_ms,
        min_speech_duration_ms=250,
    )
    return [
        SpeechIsland(start=float(t["start"]) / 16000.0, end=float(t["end"]) / 16000.0)
        for t in timestamps
    ]


def segment_and_transcribe_asset(
    *,
    asset: RawAsset,
    vocals_wav: Path,
    segments_dir: Path,
    config: Phase1Config,
    whisper_model: Any,
    align_model: Any,
    align_metadata: Any,
    device: str,
) -> list[dict[str, Any]]:
    """Apply Silero VAD + WhisperX word-level alignment + pause-aware utterance splitting."""
    import whisperx

    asset_seg_dir = segments_dir / asset.asset_id
    cache_index = asset_seg_dir / "segments.json"
    if cache_index.is_file():
        return json.loads(cache_index.read_text(encoding="utf-8"))

    asset_seg_dir.mkdir(parents=True, exist_ok=True)
    mono, sr = load_mono_float(vocals_wav)
    total_duration = float(mono.size) / float(sr)

    seg_cfg = SegmentationConfig(
        min_utterance_seconds=config.min_duration_sec,
        soft_max_seconds=config.soft_max_sec,
        hard_max_seconds=config.hard_max_sec,
        sentence_pause_seconds=config.sentence_pause_sec,
        head_pad_seconds=config.head_pad_sec,
        tail_pad_seconds=config.tail_pad_sec,
    )

    islands = _run_silero_vad_islands(vocals_wav, config)
    boundaries = assemble_speech_islands(islands, seg_cfg, audio_duration=total_duration)

    audio_16k = whisperx.load_audio(str(vocals_wav))
    candidates: list[dict[str, Any]] = []
    seg_counter = 0

    for boundary in boundaries:
        if not boundary.accepted:
            continue
        start_16k = max(0, int(round(boundary.start * 16000)))
        end_16k = min(len(audio_16k), int(round(boundary.end * 16000)))
        chunk_16k = audio_16k[start_16k:end_16k]
        chunk_dur = float(len(chunk_16k)) / 16000.0
        if chunk_dur < config.min_duration_sec:
            continue

        result = whisper_model.transcribe(
            chunk_16k,
            batch_size=config.whisper_batch_size,
            language=config.language,
        )
        segments = result.get("segments", [])
        if not segments:
            continue

        aligned = whisperx.align(
            segments,
            align_model,
            align_metadata,
            chunk_16k,
            device,
            return_char_alignments=False,
        )
        aligned_segments = aligned.get("segments", [])
        spans: list[AlignedSpan] = []
        avg_logprobs: list[float] = []
        comp_ratios: list[float] = []
        prev_span_end = 0.0
        for seg in aligned_segments:
            txt = str(seg.get("text", "")).strip()
            s_t = max(prev_span_end, float(seg.get("start", 0.0)))
            e_t = min(float(seg.get("end", 0.0)), chunk_dur)
            if txt and e_t > s_t:
                spans.append(AlignedSpan(text=txt, start=s_t, end=e_t))
                prev_span_end = e_t
            if seg.get("avg_logprob") is not None:
                avg_logprobs.append(float(seg["avg_logprob"]))
            if seg.get("compression_ratio") is not None:
                comp_ratios.append(float(seg["compression_ratio"]))

        if not spans:
            continue

        units = split_aligned_spans(spans, seg_cfg)
        accepted_units = [u for u in units if u.accepted]
        if not accepted_units:
            continue

        bounds = allocate_complete_unit_bounds(accepted_units, chunk_dur)
        avg_lp = float(np.mean(avg_logprobs)) if avg_logprobs else None
        max_cr = float(np.max(comp_ratios)) if comp_ratios else None

        for unit, (rel_start, rel_end) in zip(accepted_units, bounds, strict=True):
            abs_start = boundary.start + rel_start
            abs_end = boundary.start + rel_end
            s_idx = max(0, int(round(abs_start * sr)))
            e_idx = min(mono.size, int(round(abs_end * sr)))
            clip_samples = mono[s_idx:e_idx]
            if clip_samples.size == 0:
                continue
            seg_counter += 1
            clip_id = f"{asset.asset_id}_seg{seg_counter:04d}"
            clip_wav = asset_seg_dir / f"{clip_id}.wav"
            sf.write(str(clip_wav), clip_samples, sr, subtype="FLOAT")

            candidates.append(
                {
                    "clip_id": clip_id,
                    "asset_id": asset.asset_id,
                    "source_kind": asset.source_kind,
                    "episode_id": asset.episode_id,
                    "special_flags": list(asset.special_flags),
                    "start_sec": round(abs_start, 3),
                    "end_sec": round(abs_end, 3),
                    "duration_sec": round(float(clip_samples.size) / float(sr), 4),
                    "wav_path": str(clip_wav),
                    "audio_sha256": sha256_file(clip_wav),
                    "text": unit.text.strip(),
                    "boundary_reason": unit.boundary_reason,
                    "avg_logprob": avg_lp,
                    "compression_ratio": max_cr,
                }
            )

    cache_index.write_text(json.dumps(candidates, ensure_ascii=False, indent=2), encoding="utf-8")
    return candidates


def run_full_phase1_pipeline(
    config: Phase1Config,
    *,
    enrollment_manifest: Path | None = None,
    negative_ref_dir: Path | None = None,
    limit_assets: int | None = None,
) -> dict[str, Any]:
    """Execute full Phase 1 GPU pipeline: separate -> VAD/ASR -> purify -> bucket -> export."""
    import torch
    import whisperx

    dirs = config.ensure_dirs()
    assets = discover_raw_assets(config.raw_root)
    if limit_assets is not None:
        assets = assets[:limit_assets]
    if not assets:
        raise RuntimeError(f"No raw media assets discovered under {config.raw_root}")

    # 1. Validate / create enrollment manifest
    manifest_path = enrollment_manifest or (dirs["enrollment"] / "enrollment_manifest.json")
    if not manifest_path.is_file():
        build_enrollment_manifest(config.enrollment_ref_dir, manifest_path)
    enrollment_paths, enrollment_hashes = load_enrollment_manifest(manifest_path)

    device = "cuda" if torch.cuda.is_available() else "cpu"

    # 2. Separation (with optional Drama CD dry-track probe bypass)
    separator = AudioSeparatorRunner(config)
    vocals_by_asset: dict[str, Path] = {}
    separation_routes: dict[str, str] = {}
    for idx, asset in enumerate(assets, start=1):
        decoded_wav = dirs["decoded"] / f"{asset.asset_id}.wav"
        if not decoded_wav.is_file():
            decode_to_wav44k_float(asset.path, decoded_wav, sample_rate=config.sample_rate)

        if asset.source_kind == "dramaCD" and config.dramacd_bypass_dry_tracks:
            is_dry, res_ratio = separator.probe_dramacd_dry_bypass(
                decoded_wav,
                dirs["separated"] / f"{asset.asset_id}_dry_probe",
            )
            if is_dry:
                mono_dst = dirs["separated"] / asset.asset_id / "vocals_raw_dry.wav"
                if not mono_dst.is_file():
                    mono_dst.parent.mkdir(parents=True, exist_ok=True)
                    sf.write(str(mono_dst), *load_mono_float(decoded_wav), subtype="FLOAT")
                vocals_by_asset[asset.asset_id] = mono_dst
                separation_routes[asset.asset_id] = f"raw_dry_bypass(res={res_ratio:.4f})"
                print(
                    f"[SEP {idx}/{len(assets)}] {asset.asset_id}: dry bypass (residual={res_ratio:.4f})",
                    flush=True,
                )
                continue

        print(f"[SEP {idx}/{len(assets)}] {asset.asset_id}: BS-RoFormer ...", flush=True)
        stems = separator.separate_file(
            decoded_wav,
            dirs["separated"] / asset.asset_id,
            run_dereverb=config.enable_dereverb,
        )
        assert stems["final_vocals"] is not None
        vocals_by_asset[asset.asset_id] = stems["final_vocals"]
        separation_routes[asset.asset_id] = "bs_roformer_dereverb" if config.enable_dereverb else "bs_roformer"

    del separator
    if torch.cuda.is_available():
        torch.cuda.empty_cache()

    # 3. VAD + WhisperX Japanese alignment
    whisper_model = whisperx.load_model(
        config.whisper_model,
        device=device,
        compute_type=config.whisper_compute_type if device == "cuda" else "int8",
        language=config.language,
    )
    align_model, align_metadata = whisperx.load_align_model(
        language_code=config.language,
        device=device,
    )

    all_candidates: list[dict[str, Any]] = []
    for idx, asset in enumerate(assets, start=1):
        print(f"[ASR {idx}/{len(assets)}] {asset.asset_id} ...", flush=True)
        segs = segment_and_transcribe_asset(
            asset=asset,
            vocals_wav=vocals_by_asset[asset.asset_id],
            segments_dir=dirs["segments"],
            config=config,
            whisper_model=whisper_model,
            align_model=align_model,
            align_metadata=align_metadata,
            device=device,
        )
        print(f"  -> {len(segs)} utterance candidates", flush=True)
        all_candidates.extend(segs)

    # Free WhisperX VRAM before speaker/emotion models
    del whisper_model, align_model
    if torch.cuda.is_available():
        torch.cuda.empty_cache()

    # 4. Multi-layer speaker & overlap purification
    wespeaker = WeSpeakerRuntime(config.wespeaker_model, device=device)
    elaina_wesp_embs = [wespeaker.embed_waveform(*load_mono_float(p)) for p in enrollment_paths]
    elaina_wesp_centroid = compute_centroid(elaina_wesp_embs)

    ecapa: EcapaRuntime | None = None
    elaina_ecapa_centroid: np.ndarray | None = None
    if config.use_ecapa_crosscheck:
        try:
            ecapa = EcapaRuntime(
                config.ecapa_model,
                cache_dir=config.work_root / ".model_cache" / "ecapa",
                device=device,
            )
            elaina_ecapa_centroid = compute_centroid(
                [ecapa.embed_waveform(*load_mono_float(p)) for p in enrollment_paths]
            )
        except Exception as exc:
            print(f"[WARN] ECAPA cross-check degraded ({exc}); continuing with WeSpeaker only.")

    negative_centroids: list[np.ndarray] = []
    if negative_ref_dir and negative_ref_dir.is_dir():
        for neg_wav in sorted(negative_ref_dir.rglob("*.wav")):
            negative_centroids.append(wespeaker.embed_waveform(*load_mono_float(neg_wav)))

    overlap_det = (
        OverlapDetectorRuntime(config.overlap_model)
        if config.use_overlap_detector
        else None
    )
    if overlap_det and overlap_det.error:
        print(f"[INFO] Overlap detector status ({overlap_det.mode}): {overlap_det.error}")

    accepted: list[dict[str, Any]] = []
    quarantine: list[dict[str, Any]] = []
    rejected_counts: Counter[str] = Counter()
    embeddings_by_clip_id: dict[str, np.ndarray] = {}

    print(f"\n[PURIFY] Scoring {len(all_candidates)} candidate utterances...", flush=True)
    for c_idx, cand in enumerate(all_candidates, start=1):
        if c_idx % 200 == 0 or c_idx == len(all_candidates):
            print(
                f"[PURIFY {c_idx}/{len(all_candidates)}] accepted={len(accepted)} "
                f"quarantine={len(quarantine)} rejected={sum(rejected_counts.values())}",
                flush=True,
            )
        wav_path = Path(cand["wav_path"])
        mono, sr = load_mono_float(wav_path)
        audio_m = probe_audio_metrics(wav_path)

        try:
            wesp_vec = wespeaker.embed_waveform(mono, sr)
        except ValueError:
            rejected_counts["nan_speaker_embedding"] += 1
            continue

        wesp_sim = cosine_similarity(wesp_vec, elaina_wesp_centroid)
        ecapa_sim: float | None = None
        if ecapa is not None and elaina_ecapa_centroid is not None:
            ecapa_sim = cosine_similarity(ecapa.embed_waveform(mono, sr), elaina_ecapa_centroid)

        # Active-speech sliding sub-window consistency check (only on clips passing quarantine prefilter)
        sub_sims: list[float] = []
        if wesp_sim >= config.quarantine_sim_threshold and audio_m.duration_sec >= config.subwindow_min_clip_sec:
            clip_rms = float(np.sqrt(np.mean(mono * mono)) + 1e-9)
            for s_i, e_i in compute_subwindow_slices(
                mono.size,
                sr,
                window_sec=config.subwindow_sec,
                hop_sec=config.subwindow_hop_sec,
                min_clip_sec=config.subwindow_min_clip_sec,
            ):
                seg = mono[s_i:e_i]
                seg_rms = float(np.sqrt(np.mean(seg * seg)))
                if seg_rms < config.subwindow_min_rms_ratio * clip_rms:
                    continue
                try:
                    sub_vec = wespeaker.embed_waveform(seg, sr)
                    sub_sims.append(cosine_similarity(sub_vec, elaina_wesp_centroid))
                except ValueError:
                    sub_sims.append(0.0)

        max_neg = (
            max(cosine_similarity(wesp_vec, neg) for neg in negative_centroids)
            if negative_centroids
            else None
        )
        overlap_ratio = (
            overlap_det.overlap_ratio_for_file(wav_path, audio_m.duration_sec)
            if overlap_det is not None
            else None
        )

        scores = SpeakerVerificationScores(
            wespeaker_sim=round(wesp_sim, 4),
            ecapa_sim=round(ecapa_sim, 4) if ecapa_sim is not None else None,
            subwindow_sims=tuple(round(v, 4) for v in sub_sims),
            max_negative_sim=round(max_neg, 4) if max_neg is not None else None,
            overlap_ratio=round(overlap_ratio, 4) if overlap_ratio is not None else None,
            overlap_detector_mode=overlap_det.mode if overlap_det else "unavailable",
        )
        decision = evaluate_speaker_candidate(
            scores=scores,
            audio_metrics=audio_m,
            asr_signals=AsrQualitySignals(
                text=str(cand["text"]),
                avg_logprob=cand.get("avg_logprob"),
                compression_ratio=cand.get("compression_ratio"),
            ),
            config=config,
            special_flags=tuple(cand.get("special_flags", ())),
        )

        enriched = dict(cand)
        enriched.update(
            {
                "tier": decision.tier,
                "purify_reasons": list(decision.reasons),
                "wespeaker_sim": scores.wespeaker_sim,
                "ecapa_sim": scores.ecapa_sim,
                "min_subwindow_sim": scores.min_subwindow_sim,
                "overlap_ratio": scores.overlap_ratio,
                "overlap_detector_mode": scores.overlap_detector_mode,
                "rms_dbfs": audio_m.rms_dbfs,
                "snr_proxy_db": audio_m.snr_proxy_db,
                "clipping_ratio": audio_m.clipping_ratio,
            }
        )

        if decision.accepted and (decision.tier == "gold" or config.include_silver_in_train):
            accepted.append(enriched)
            embeddings_by_clip_id[str(cand["clip_id"])] = wesp_vec
        elif decision.tier == "quarantine":
            quarantine.append(enriched)
        else:
            for reason in decision.reasons or ("rejected",):
                rejected_counts[reason] += 1

    # 5. Multi-emotion bucketing (emotion2vec+ large + prosody)
    emo_runtime = Emotion2VecRuntime(config.emotion_model)
    prosodies = [extract_prosody_for_file(Path(r["wav_path"]), str(r["text"])) for r in accepted]
    rms_med = float(np.median([p.rms_dbfs for p in prosodies])) if prosodies else -22.0
    pitch_vals = [p.pitch_median_hz for p in prosodies if p.pitch_median_hz > 0]
    pitch_med = float(np.median(pitch_vals)) if pitch_vals else 250.0

    print(f"\n[EMOTION] Bucketing {len(accepted)} accepted utterances...", flush=True)
    for e_idx, (row, pros) in enumerate(zip(accepted, prosodies, strict=True), start=1):
        if e_idx % 200 == 0 or e_idx == len(accepted):
            print(f"[EMOTION {e_idx}/{len(accepted)}]", flush=True)
        emo_scores = emo_runtime.predict_file(Path(row["wav_path"]))
        assignment = assign_emotion_bucket(
            emo_scores,
            pros,
            str(row["text"]),
            corpus_rms_median_dbfs=rms_med,
            corpus_pitch_median_hz=pitch_med,
            allowed_buckets=config.target_buckets,
        )
        row["style"] = assignment.bucket
        row["emotion_confidence"] = assignment.confidence
        row["emotion_reason"] = assignment.reason
        row["emotion2vec_scores"] = emo_scores
        row["prosody"] = pros.to_dict()

    accepted, fold_report = enforce_bucket_minimums(
        accepted,
        min_bucket_seconds=config.min_bucket_seconds,
        min_bucket_clips=config.min_bucket_clips,
        fallback_bucket=config.fallback_bucket,
    )

    # 6. Export clean bundle + HTML review sheet
    manifest = export_clean_bundle(
        accepted_records=accepted,
        quarantine_records=quarantine,
        rejected_summary=dict(rejected_counts),
        embeddings_by_clip_id=embeddings_by_clip_id,
        enrollment_hashes=enrollment_hashes,
        fold_report=fold_report,
        bundle_dir=dirs["bundle"],
        config=config,
    )

    review_path = render_bucket_and_quarantine_html(
        accepted_records=accepted,
        quarantine_records=quarantine,
        output_html=dirs["review"] / "bucket_and_quarantine_review.html",
    )
    manifest["review_html"] = str(review_path)
    return manifest


def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="SBV2-RP v4 Phase 1 Data Pipeline")
    parser.add_argument("--raw-root", type=Path, default=None)
    parser.add_argument("--work-root", type=Path, default=None)
    parser.add_argument("--ref-dir", type=Path, default=None)
    parser.add_argument("--clean-hf-repo", type=str, default=None)

    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("check-env", help="Report local/Colab dependency capabilities")
    sub.add_parser("discover", help="Dry-run raw asset discovery and special-track flags")

    enroll = sub.add_parser("prepare-enrollment", help="Build SHA-256 verified enrollment manifest")
    enroll.add_argument("--output", type=Path, default=None)

    acc = sub.add_parser("acceptance", help="Run Gate 1 fixed-window separation acceptance")
    acc.add_argument("--no-dereverb-test", action="store_true")

    run_p = sub.add_parser("run", help="Run full Phase 1 cleaning, purification, and bucketing")
    run_p.add_argument("--enable-dereverb", action="store_true")
    run_p.add_argument(
        "--dramacd-bypass-dry",
        action=argparse.BooleanOptionalAction,
        default=True,
        help="Bypass BS-RoFormer on dry studio Drama CD tracks (default: enabled)",
    )
    run_p.add_argument("--allow-voice-changer-tracks", action="store_true")
    run_p.add_argument("--negative-ref-dir", type=Path, default=None)
    run_p.add_argument("--limit-assets", type=int, default=None)

    up = sub.add_parser("upload", help="Upload reviewed bundle to private HF dataset")
    up.add_argument("--bundle-dir", type=Path, default=None)
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = _build_parser()
    args = parser.parse_args(argv)

    cfg = Phase1Config()
    if args.raw_root:
        cfg.raw_root = args.raw_root
    if args.work_root:
        cfg.work_root = args.work_root
    if args.ref_dir:
        cfg.enrollment_ref_dir = args.ref_dir
    if args.clean_hf_repo:
        cfg.clean_hf_repo = args.clean_hf_repo

    if args.command == "check-env":
        print(json.dumps(detect_capabilities(), ensure_ascii=False, indent=2))
        return 0

    if args.command == "discover":
        assets = discover_raw_assets(cfg.raw_root)
        by_kind = Counter(a.source_kind for a in assets)
        flagged = [a.to_dict() for a in assets if a.special_flags]
        print(
            json.dumps(
                {
                    "raw_root": str(cfg.raw_root),
                    "total_assets": len(assets),
                    "counts_by_kind": dict(by_kind),
                    "flagged_special_tracks": flagged,
                },
                ensure_ascii=False,
                indent=2,
            )
        )
        return 0

    if args.command == "prepare-enrollment":
        dirs = cfg.ensure_dirs()
        out = args.output or (dirs["enrollment"] / "enrollment_manifest.json")
        payload = build_enrollment_manifest(cfg.enrollment_ref_dir, out)
        print(f"Created enrollment manifest with {len(payload['entries'])} verified files: {out}")
        return 0

    if args.command == "acceptance":
        dirs = cfg.ensure_dirs()
        reports = run_fixed_acceptance_windows(cfg, test_dereverb=not args.no_dereverb_test)
        html_path = render_acceptance_review_html(
            reports,
            dirs["review"] / "acceptance_review.html",
        )
        print(f"Acceptance review HTML: {html_path}")
        return 0

    if args.command == "run":
        cfg.enable_dereverb = bool(args.enable_dereverb)
        cfg.dramacd_bypass_dry_tracks = bool(args.dramacd_bypass_dry)
        cfg.quarantine_voice_changer_tracks = not bool(args.allow_voice_changer_tracks)
        manifest = run_full_phase1_pipeline(
            cfg,
            negative_ref_dir=args.negative_ref_dir,
            limit_assets=args.limit_assets,
        )
        print(json.dumps(manifest["counts"], ensure_ascii=False, indent=2))
        print(f"Review HTML: {manifest['review_html']}")
        return 0

    if args.command == "upload":
        dirs = cfg.ensure_dirs()
        bundle_dir = args.bundle_dir or dirs["bundle"]
        url = upload_bundle_to_hf(bundle_dir, cfg.clean_hf_repo)
        print(f"Uploaded clean bundle to {cfg.clean_hf_repo}: {url}")
        return 0

    return 1


if __name__ == "__main__":
    raise SystemExit(main())
