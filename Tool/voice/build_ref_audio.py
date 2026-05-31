"""Build clean Japanese reference audio for Elaina TTS.

Pipeline:
  1. Scan all extracted voice segments across 12 episodes
  2. Filter by similarity score + duration
  3. Noise reduction with noisereduce
  4. Select top-N candidates and concatenate into reference audio

Usage:
  python scripts/build_ref_audio.py           # full pipeline
  python scripts/build_ref_audio.py --preview # preview top candidates only
"""
from __future__ import annotations

import argparse
import os
import re
from pathlib import Path

PROJ = Path(__file__).resolve().parents[2]
VOICE_ENGINES = PROJ / "Voice" / "Engines"
WHISPER_MODEL_DIR = VOICE_ENGINES / "Whisper"
HF_MODEL_DIR = VOICE_ENGINES / "HuggingFace"
CACHE_DIR = VOICE_ENGINES / "Cache"
os.environ["XDG_CACHE_HOME"] = str(CACHE_DIR)
os.environ["HF_HOME"] = str(HF_MODEL_DIR)

import numpy as np
import soundfile as sf

DATA_DIR = PROJ / "Voice" / "Data"
PROCESS_DIR = DATA_DIR / "Process"
PROCESSED = PROCESS_DIR / "postprocess"   # denoised + normalized segments
SEGMENTS = PROCESS_DIR / "ecapa"          # raw matched segments (fallback)
REF = PROCESS_DIR / "ref"                 # speaker-matching reference clips

# --- thresholds ---
MIN_SIMILARITY = 0.75
MIN_DURATION_SEC = 2.0
MAX_DURATION_SEC = 10.0
TOP_N = 1                           # number of best segments to combine (set to 1 for pristine single-voice reference)
TARGET_REF_DURATION = 8.0           # 6-10s is the sweet spot for Japanese anime character reference prompts
TARGET_SR = 44100
BEST_REF_NAME = "Elaina_best.wav"


def parse_segment_filename(path: Path) -> dict:
    """Parse ep01_seg0000_sim0.94.wav into structured info."""
    name = path.stem
    m = re.match(r'(ep\d+)_seg(\d+)_sim(\d+\.\d+)', name)
    if not m:
        return {}
    return {
        'episode': m.group(1),
        'seg_id': int(m.group(2)),
        'similarity': float(m.group(3)),
    }


def _candidate_roots(source: str) -> list[Path]:
    if source == "processed":
        return [PROCESSED] if PROCESSED.exists() else []
    if source == "segments":
        return [SEGMENTS] if SEGMENTS.exists() else []
    # Prefer post-processed audio; fall back to raw ecapa segments
    return [p for p in (PROCESSED, SEGMENTS) if p.exists()]


def scan_segments(min_similarity: float, source: str = "auto") -> list[dict]:
    """Scan all segments, return sorted by quality (similarity * duration bonus)."""
    all_segs = []
    for root in _candidate_roots(source):
        for wav_path in sorted(root.glob("ep*/*.wav")):
            info = parse_segment_filename(wav_path)
            if not info:
                continue

            try:
                audio_info = sf.info(str(wav_path))
            except Exception:
                continue

            dur = audio_info.duration
            if dur < MIN_DURATION_SEC or dur > MAX_DURATION_SEC:
                continue
            if info['similarity'] < min_similarity:
                continue

            info['path'] = wav_path
            info['duration'] = dur
            info['sample_rate'] = audio_info.samplerate
            info['source_root'] = root.name

            # Japanese anime lines often carry identity in compact 4-7s phrases:
            # long monologues drift in emotion, very short clips lack prosody.
            dur_ideal = 5.5
            dur_penalty = abs(dur - dur_ideal) / dur_ideal
            sr_bonus = 0.02 if audio_info.samplerate >= TARGET_SR else 0.0
            info['score'] = info['similarity'] + sr_bonus - 0.05 * dur_penalty
            all_segs.append(info)

    all_segs.sort(key=lambda x: x['score'], reverse=True)
    return all_segs


def denoise(audio: np.ndarray, sr: int) -> np.ndarray:
    """Light spectral gating noise reduction.

    Anime dialogue already loses some air through Demucs, so keep this gentle.
    Heavy gating makes cloned speech sound plasticky and removes breath/noise cues.
    """
    try:
        import noisereduce as nr
        reduced = nr.reduce_noise(
            y=audio,
            sr=sr,
            prop_decrease=0.35,
            n_fft=512,
            win_length=256,
            hop_length=128,
        )
        return reduced
    except ImportError:
        print("  [WARN] noisereduce not available, skipping denoise")
        return audio


def _to_mono(audio: np.ndarray) -> np.ndarray:
    if len(audio.shape) > 1:
        return np.mean(audio, axis=1)
    return audio


def _resample(audio: np.ndarray, orig_sr: int, target_sr: int) -> np.ndarray:
    if orig_sr == target_sr:
        return audio.astype(np.float32)
    try:
        import torch
        import torchaudio

        return torchaudio.functional.resample(
            torch.from_numpy(audio.astype(np.float32)),
            orig_freq=orig_sr,
            new_freq=target_sr,
        ).numpy()
    except Exception:
        from scipy.signal import resample_poly
        from math import gcd

        g = gcd(orig_sr, target_sr)
        return resample_poly(audio, target_sr // g, orig_sr // g).astype(np.float32)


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


def process_segment(info: dict, out_dir: Path, idx: int, target_sr: int, do_denoise: bool) -> Path | None:
    """Denoise a segment and save to out_dir."""
    wav_path = info['path']
    audio, sr = sf.read(str(wav_path))
    audio = _to_mono(audio)

    clean = denoise(audio, sr) if do_denoise else audio
    clean = _resample(clean, sr, target_sr)
    clean = _normalize_rms(clean, target_db=-20.0)
    clean = _fade_edges(clean, target_sr)

    out_name = (
        f"candidate_{idx:02d}_"
        f"{info['episode']}_"
        f"sim{info['similarity']:.2f}_"
        f"dur{info['duration']:.1f}s.wav"
    )
    out_path = out_dir / out_name
    sf.write(str(out_path), clean, target_sr, subtype="PCM_16")
    return out_path


def build_reference(candidates: list[Path], sr: int = TARGET_SR) -> np.ndarray:
    """Concatenate candidate audio files with small gaps into reference array."""
    gap_samples = int(sr * 0.18)
    gap = np.zeros(gap_samples, dtype=np.float32)

    parts = []
    total = 0
    for cp in candidates:
        audio, file_sr = sf.read(str(cp))
        audio = _to_mono(audio)
        audio = _resample(audio, file_sr, sr)
        audio = _normalize_rms(audio, target_db=-20.0)
        parts.append(audio)
        parts.append(gap)
        total += len(audio)
        if total / sr >= TARGET_REF_DURATION:
            break

    return np.concatenate(parts) if parts else np.array([])


def preview_candidates(segments: list[dict], n: int = 20):
    """Print top-N candidates for manual review."""
    print(f"\n{'='*80}")
    print(f"TOP {n} CANDIDATES (from {len(segments)} filtered)")
    print(f"{'='*80}")
    print(f"{'#':<4} {'Episode':<8} {'Sim':<8} {'Dur':<8} {'Score':<8} {'Path'}")
    print("-" * 80)
    for i, s in enumerate(segments[:n]):
        print(
            f"{i:<4} {s['episode']:<8} {s['similarity']:.3f}   "
            f"{s['duration']:.1f}s    {s['score']:.3f}   "
            f"{s['source_root']}/{s['path'].name} ({s['sample_rate']}Hz)"
        )


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--preview', action='store_true', help='Preview only, no processing')
    parser.add_argument('--top', type=int, default=TOP_N, help='Number of segments to combine')
    parser.add_argument('--min-sim', type=float, default=MIN_SIMILARITY)
    parser.add_argument('--source', choices=("auto", "processed", "segments"), default="auto")
    parser.add_argument('--target-sr', type=int, default=TARGET_SR)
    parser.add_argument('--skip-denoise', action='store_true', help='Keep breath/air untouched; useful when Demucs output is already clean.')
    args = parser.parse_args()

    print("=" * 60)
    print("ELAINA JAPANESE REFERENCE AUDIO BUILDER")
    print("=" * 60)

    # 1. Scan
    print("\n[1/4] Scanning segments...")
    segments = scan_segments(args.min_sim, args.source)
    print(f"  Found {len(segments)} segments matching criteria")
    print(f"  (sim >= {args.min_sim}, duration {MIN_DURATION_SEC}-{MAX_DURATION_SEC}s)")

    if not segments:
        print("  ERROR: No segments found! Try lowering --min-sim.")
        return

    # Show stats
    sims = [s['similarity'] for s in segments]
    durs = [s['duration'] for s in segments]
    print(f"  Similarity range: {min(sims):.3f} - {max(sims):.3f} (mean={np.mean(sims):.3f})")
    print(f"  Duration range: {min(durs):.1f}s - {max(durs):.1f}s")

    preview_candidates(segments, n=20)

    if args.preview:
        return

    # 2. Denoise top candidates
    print(f"\n[2/4] Preparing top {args.top * 4} candidates...")
    work_dir = PROCESS_DIR / "temp"
    work_dir.mkdir(parents=True, exist_ok=True)
    # Clear old temp files
    for old in work_dir.glob("candidate_*.wav"):
        old.unlink()

    processed = []
    # Process more than we need so we have options
    batch = segments[:args.top * 4]
    for i, seg in enumerate(batch):
        print(f"  [{i+1}/{len(batch)}] {seg['path'].name} (sim={seg['similarity']:.3f}, dur={seg['duration']:.1f}s)")
        out = process_segment(seg, work_dir, i, args.target_sr, do_denoise=not args.skip_denoise)
        if out:
            processed.append(out)

    if not processed:
        print("  ERROR: All segments failed processing!")
        return

    print(f"  Processed {len(processed)} segments")

    # 3. Build reference audio
    print(f"\n[3/4] Building reference audio (top {args.top})...")
    reference = build_reference(processed[:args.top], sr=args.target_sr)

    out_path = REF / BEST_REF_NAME
    REF.mkdir(parents=True, exist_ok=True)
    sf.write(str(out_path), reference, args.target_sr, subtype="PCM_16")
    ref_dur = len(reference) / args.target_sr
    print(f"  Reference saved: {out_path}")
    print(f"  Duration: {ref_dur:.1f}s")

    # [NEW] Automatic ASR transcription for reference audio prompt
    prompt_text = ""
    try:
        print("\n  [ASR] Transcribing reference audio using OpenAI Whisper...")
        import whisper
        import torch
        device = "cuda" if torch.cuda.is_available() else "cpu"
        WHISPER_MODEL_DIR.mkdir(parents=True, exist_ok=True)
        whisper_model = whisper.load_model("medium", device=device, download_root=str(WHISPER_MODEL_DIR))
        
        # Transcribe
        result = whisper_model.transcribe(str(out_path), language="ja")
        prompt_text = result.get("text", "").strip()
        
        # Save transcript to file
        transcript_path = out_path.with_name(f"{out_path.stem}_transcript.txt")
        transcript_path.write_text(prompt_text, encoding="utf-8")
        print(f"  [ASR] Transcript saved to: {transcript_path}")
    except Exception as e:
        print(f"  [WARN] Failed to automatically transcribe reference audio: {e}")

    # 4. Summary
    print(f"\n[4/4] Done!")
    print(f"  {'='*60}")
    print(f"  Reference audio: {out_path}")
    print(f"  Total duration: {ref_dur:.1f}s")
    if prompt_text:
        print(f"  Transcribed Japanese Prompt:")
        print(f"  > {prompt_text}")
    print(f"  Source segments:")
    for i, cp in enumerate(processed[:args.top]):
        print(f"    {i+1}. {cp.name}")
    print(f"  {'='*60}")
    print(f"\n  Next step: Update cosyvoice_server.py REF_AUDIO to:")
    print(f"  REF_AUDIO = r'{out_path}'")
    if prompt_text:
        print(f"\n  For GPT-SoVITS, copy this Prompt text:")
        print(f"  \"{prompt_text}\"")


if __name__ == "__main__":
    main()
