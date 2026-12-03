"""Multi-emotion bucketing combining emotion2vec+ posteriors, prosody, and Elaina lexical cues."""

from __future__ import annotations

import re
from collections import defaultdict
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

import numpy as np

from .separation import load_mono_float

# Lexical markers for Elaina's signature smug/teasing delivery ("小自恋 / 得意 / 轻嘲")
SMUG_LEXICAL_PATTERNS = (
    re.compile(r"ふふ(?:っ|ふ)?"),
    re.compile(r"そう、私です"),
    re.compile(r"私です(?:ね|よ|わ)?"),
    re.compile(r"当然です"),
    re.compile(r"天才"),
    re.compile(r"美少女"),
    re.compile(r"灰の魔女"),
    re.compile(r"さすが(?:私|わたし)"),
    re.compile(r"でしょう(?:ね|か)?[？?]?$"),
    re.compile(r"お安い御用"),
)

WHISPER_LEXICAL_PATTERNS = (
    re.compile(r"しっ(?:[！!。…])"),
    re.compile(r"ひそひそ"),
    re.compile(r"内緒"),
    re.compile(r"こっそり"),
)


@dataclass(frozen=True)
class AcousticProsody:
    """Lightweight acoustic prosody features extracted from a 44.1 kHz mono clip."""

    rms_dbfs: float
    pitch_median_hz: float
    pitch_iqr_hz: float
    voiced_ratio: float
    high_band_ratio: float
    chars_per_sec: float

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass(frozen=True)
class EmotionAssignment:
    """Result of assigning an utterance to a Style-Bert-VITS2 style bucket."""

    bucket: str
    confidence: float
    reason: str
    top_emotion2vec: str
    top_emotion2vec_score: float

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


def extract_acoustic_prosody(
    samples: np.ndarray,
    sample_rate: int,
    text: str,
) -> AcousticProsody:
    """Estimate RMS, F0 median/IQR via frame autocorrelation, voicing ratio, and speaking rate."""
    mono = np.asarray(samples, dtype=np.float32).reshape(-1)
    duration = float(mono.size) / float(sample_rate) if mono.size else 0.0
    rms = float(np.sqrt(np.mean(mono * mono))) if mono.size else 0.0
    rms_dbfs = float(20.0 * np.log10(max(rms, 1e-9)))

    # Autocorrelation F0 tracker in 120 Hz - 520 Hz (female anime voice range)
    frame_len = max(256, int(sample_rate * 0.040))
    hop_len = max(128, int(sample_rate * 0.020))
    min_lag = max(1, int(sample_rate / 520.0))
    max_lag = max(min_lag + 1, int(sample_rate / 120.0))

    f0_values: list[float] = []
    voiced_frames = 0
    total_frames = 0
    if mono.size >= frame_len and max_lag < frame_len:
        window = np.hanning(frame_len).astype(np.float32)
        for start in range(0, mono.size - frame_len + 1, hop_len):
            total_frames += 1
            frame = mono[start : start + frame_len]
            frame_rms = float(np.sqrt(np.mean(frame * frame)))
            if frame_rms < 0.01:
                continue
            centered = (frame - float(np.mean(frame))) * window
            autocorr = np.correlate(centered, centered, mode="full")[frame_len - 1 :]
            zero_lag = float(autocorr[0])
            if zero_lag <= 1e-9:
                continue
            search = autocorr[min_lag : max_lag + 1]
            peak_offset = int(np.argmax(search))
            peak_ratio = float(search[peak_offset] / zero_lag)
            if peak_ratio >= 0.35:
                voiced_frames += 1
                lag = min_lag + peak_offset
                f0_values.append(float(sample_rate) / float(lag))

    voiced_ratio = float(voiced_frames / max(total_frames, 1))
    pitch_median = float(np.median(f0_values)) if f0_values else 0.0
    pitch_iqr = (
        float(np.percentile(f0_values, 75) - np.percentile(f0_values, 25))
        if len(f0_values) >= 4
        else 0.0
    )

    # High-band (>4.5 kHz) energy share helps separate breathy whispers from normal speech
    fft_size = min(32768, max(1024, 1 << int(np.ceil(np.log2(max(mono.size, 1024))))))
    if mono.size:
        seg = mono[:fft_size] * np.hanning(min(mono.size, fft_size))
        spec = np.abs(np.fft.rfft(seg, n=fft_size)) ** 2
        freqs = np.fft.rfftfreq(fft_size, d=1.0 / float(sample_rate))
        high_band_ratio = float(np.sum(spec[freqs >= 4500.0]) / (np.sum(spec) + 1e-12))
    else:
        high_band_ratio = 0.0

    non_space_chars = len("".join(ch for ch in text.strip() if not ch.isspace()))
    chars_per_sec = float(non_space_chars / max(duration, 0.1))

    return AcousticProsody(
        rms_dbfs=round(rms_dbfs, 2),
        pitch_median_hz=round(pitch_median, 1),
        pitch_iqr_hz=round(pitch_iqr, 1),
        voiced_ratio=round(voiced_ratio, 4),
        high_band_ratio=round(high_band_ratio, 5),
        chars_per_sec=round(chars_per_sec, 2),
    )


def extract_prosody_for_file(wav_path: Path, text: str) -> AcousticProsody:
    mono, sr = load_mono_float(wav_path)
    return extract_acoustic_prosody(mono, sr, text)


def normalize_emotion2vec_scores(raw_labels: list[str], raw_scores: list[float]) -> dict[str, float]:
    """Normalize FunASR emotion2vec+ labels (e.g. '开心/happy') into canonical English keys."""
    canonical: dict[str, float] = {}
    for label, score in zip(raw_labels, raw_scores, strict=False):
        lower = str(label).lower()
        key = "other"
        for candidate in (
            "angry",
            "disgusted",
            "fearful",
            "happy",
            "neutral",
            "sad",
            "surprised",
            "unknown",
            "other",
        ):
            if candidate in lower:
                key = candidate
                break
        canonical[key] = max(canonical.get(key, 0.0), float(score))
    return canonical


def assign_emotion_bucket(
    emotion_scores: dict[str, float],
    prosody: AcousticProsody,
    text: str,
    *,
    corpus_rms_median_dbfs: float = -22.0,
    corpus_pitch_median_hz: float = 250.0,
    allowed_buckets: tuple[str, ...] = ("Neutral", "Happy", "Angry", "Sad", "Smug", "Whisper"),
) -> EmotionAssignment:
    """Map emotion2vec+ posteriors + prosody + lexical markers into Elaina's style buckets."""
    scores = {k.lower(): float(v) for k, v in emotion_scores.items()}
    if scores:
        top_emo, top_score = max(scores.items(), key=lambda item: item[1])
    else:
        top_emo, top_score = "neutral", 0.0

    p_angry = scores.get("angry", 0.0) + 0.35 * scores.get("disgusted", 0.0)
    p_happy = scores.get("happy", 0.0) + 0.25 * scores.get("surprised", 0.0)
    p_sad = scores.get("sad", 0.0) + 0.30 * scores.get("fearful", 0.0)
    p_neutral = scores.get("neutral", 0.0)

    rms_rel = prosody.rms_dbfs - corpus_rms_median_dbfs
    pitch_rel = prosody.pitch_median_hz - corpus_pitch_median_hz
    smug_cue = any(pattern.search(text) for pattern in SMUG_LEXICAL_PATTERNS)
    whisper_cue = any(pattern.search(text) for pattern in WHISPER_LEXICAL_PATTERNS)

    # 1. Whisper: distinctly quiet, breathier / less voiced (or explicit whisper cue)
    if "Whisper" in allowed_buckets and (
        (rms_rel <= -6.5 and prosody.voiced_ratio <= 0.48)
        or (whisper_cue and rms_rel <= -3.5)
    ):
        conf = min(0.95, 0.55 + abs(rms_rel) * 0.03)
        return EmotionAssignment(
            bucket="Whisper",
            confidence=round(conf, 3),
            reason="low_rms_breathy_prosody" if not whisper_cue else "whisper_lexical_and_soft_rms",
            top_emotion2vec=top_emo,
            top_emotion2vec_score=round(top_score, 4),
        )

    # 2. Angry: strong angry/disgusted posterior or energetic scolding/tsukkomi
    if "Angry" in allowed_buckets and (
        p_angry >= 0.45
        or (p_angry >= 0.32 and (rms_rel >= 1.5 or "！" in text or "!" in text))
    ):
        return EmotionAssignment(
            bucket="Angry",
            confidence=round(min(0.99, p_angry), 3),
            reason="emotion2vec_angry_prosody",
            top_emotion2vec=top_emo,
            top_emotion2vec_score=round(top_score, 4),
        )

    # 3. Smug ("小自恋 / 得意 / 轻嘲"): playful/self-confident Elaina cadence distinct from excited Happy
    if "Smug" in allowed_buckets and (
        (smug_cue and p_sad < 0.35 and p_angry < 0.40)
        or (
            0.22 <= p_happy <= 0.68
            and p_neutral >= 0.18
            and prosody.pitch_iqr_hz >= 28.0
            and -3.0 <= rms_rel <= 3.0
            and prosody.chars_per_sec <= 7.8
        )
    ):
        conf = min(0.95, max(0.60, 0.50 * p_happy + 0.35 * p_neutral + (0.20 if smug_cue else 0.0)))
        return EmotionAssignment(
            bucket="Smug",
            confidence=round(conf, 3),
            reason="smug_lexical_and_playful_prosody" if smug_cue else "controlled_playful_prosody",
            top_emotion2vec=top_emo,
            top_emotion2vec_score=round(top_score, 4),
        )

    # 4. Happy: clearly bright/upbeat posterior or elevated pitch + happy score
    if "Happy" in allowed_buckets and (
        p_happy >= 0.48 or (p_happy >= 0.35 and pitch_rel >= 15.0)
    ):
        return EmotionAssignment(
            bucket="Happy",
            confidence=round(min(0.99, p_happy), 3),
            reason="emotion2vec_happy_bright",
            top_emotion2vec=top_emo,
            top_emotion2vec_score=round(top_score, 4),
        )

    # 5. Sad: sad/fearful posterior or soft downward cadence
    if "Sad" in allowed_buckets and (
        p_sad >= 0.42 or (p_sad >= 0.30 and rms_rel <= -2.0 and pitch_rel <= -10.0)
    ):
        return EmotionAssignment(
            bucket="Sad",
            confidence=round(min(0.99, p_sad), 3),
            reason="emotion2vec_sad_soft",
            top_emotion2vec=top_emo,
            top_emotion2vec_score=round(top_score, 4),
        )

    # 6. Default: Neutral
    return EmotionAssignment(
        bucket="Neutral",
        confidence=round(max(p_neutral, 0.50), 3),
        reason="default_neutral_narrative",
        top_emotion2vec=top_emo,
        top_emotion2vec_score=round(top_score, 4),
    )


def enforce_bucket_minimums(
    records: list[dict[str, Any]],
    *,
    min_bucket_seconds: float = 150.0,
    min_bucket_clips: int = 30,
    fallback_bucket: str = "Neutral",
) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    """Fold sparse non-Neutral emotion buckets back into Neutral so style centroids stay stable."""
    stats: dict[str, dict[str, float | int]] = defaultdict(lambda: {"clips": 0, "seconds": 0.0})
    for row in records:
        bucket = str(row["style"])
        stats[bucket]["clips"] = int(stats[bucket]["clips"]) + 1
        stats[bucket]["seconds"] = float(stats[bucket]["seconds"]) + float(row["duration_sec"])

    folded_buckets: dict[str, dict[str, Any]] = {}
    active_buckets: set[str] = {fallback_bucket}
    for bucket, info in stats.items():
        if bucket == fallback_bucket:
            continue
        if float(info["seconds"]) >= min_bucket_seconds and int(info["clips"]) >= min_bucket_clips:
            active_buckets.add(bucket)
        else:
            folded_buckets[bucket] = {
                "clips": int(info["clips"]),
                "seconds": round(float(info["seconds"]), 2),
                "folded_into": fallback_bucket,
                "reason": (
                    f"below_minimum_threshold(min_seconds={min_bucket_seconds}, "
                    f"min_clips={min_bucket_clips})"
                ),
            }

    updated: list[dict[str, Any]] = []
    for row in records:
        copied = dict(row)
        original = str(copied["style"])
        copied["original_style"] = original
        if original not in active_buckets:
            copied["style"] = fallback_bucket
            copied["style_folded_reason"] = folded_buckets[original]["reason"]
        else:
            copied["style_folded_reason"] = None
        updated.append(copied)

    report = {
        "active_buckets": sorted(active_buckets, key=lambda name: (name != fallback_bucket, name)),
        "folded_buckets": folded_buckets,
        "pre_fold_stats": {
            k: {"clips": int(v["clips"]), "seconds": round(float(v["seconds"]), 2)}
            for k, v in sorted(stats.items())
        },
    }
    return updated, report


class Emotion2VecRuntime:
    """Lazy FunASR wrapper for iic/emotion2vec_plus_large on Colab GPU."""

    def __init__(self, model_id: str = "iic/emotion2vec_plus_large", device: str | None = None) -> None:
        import torch
        from funasr import AutoModel

        dev = device or ("cuda:0" if torch.cuda.is_available() else "cpu")
        self._model = AutoModel(model=model_id, hub="hf", device=dev, disable_update=True)

    def predict_file(self, wav_path: Path) -> dict[str, float]:
        res = self._model.generate(
            str(wav_path),
            granularity="utterance",
            extract_embedding=False,
        )
        if not res:
            return {"neutral": 1.0}
        first = res[0]
        labels = list(first.get("labels", []))
        scores = [float(x) for x in first.get("scores", [])]
        return normalize_emotion2vec_scores(labels, scores)
