"""Multi-layer speaker verification, intra-clip turn-change detection, and overlap rejection."""

from __future__ import annotations

import json
import os
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any

import numpy as np

from .config import Phase1Config
from .separation import AudioQualityMetrics, sha256_file


@dataclass(frozen=True)
class SpeakerVerificationScores:
    """Speaker identity, intra-clip consistency, and overlap signals for one utterance."""

    wespeaker_sim: float
    ecapa_sim: float | None = None
    subwindow_sims: tuple[float, ...] = ()
    max_negative_sim: float | None = None
    overlap_ratio: float | None = None
    overlap_detector_mode: str = "unavailable"  # "pyannote" | "degraded_subwindow_only" | "unavailable"

    @property
    def min_subwindow_sim(self) -> float | None:
        return min(self.subwindow_sims) if self.subwindow_sims else None

    @property
    def subwindow_drop(self) -> float:
        if not self.subwindow_sims:
            return 0.0
        return float(self.wespeaker_sim - min(self.subwindow_sims))

    @property
    def negative_margin(self) -> float | None:
        if self.max_negative_sim is None:
            return None
        return float(self.wespeaker_sim - self.max_negative_sim)


@dataclass(frozen=True)
class AsrQualitySignals:
    """WhisperX transcript quality metrics."""

    text: str
    avg_logprob: float | None = None
    compression_ratio: float | None = None


@dataclass(frozen=True)
class PurificationDecision:
    """Final disposition for a candidate utterance."""

    tier: str  # "gold" | "silver" | "quarantine" | "reject"
    accepted: bool
    reasons: tuple[str, ...] = field(default_factory=tuple)

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


def l2_normalize(vec: np.ndarray) -> np.ndarray:
    arr = np.asarray(vec, dtype=np.float32).reshape(-1)
    norm = float(np.linalg.norm(arr))
    if norm <= 1e-12:
        return np.zeros_like(arr)
    return arr / norm


def cosine_similarity(a: np.ndarray, b: np.ndarray) -> float:
    na = l2_normalize(a)
    nb = l2_normalize(b)
    if float(np.linalg.norm(na)) == 0.0 or float(np.linalg.norm(nb)) == 0.0:
        return 0.0
    return float(np.clip(np.dot(na, nb), -1.0, 1.0))


def compute_centroid(embeddings: list[np.ndarray]) -> np.ndarray:
    if not embeddings:
        raise ValueError("Cannot compute speaker centroid from empty embedding list")
    normalized = [l2_normalize(e) for e in embeddings]
    return l2_normalize(np.mean(np.stack(normalized, axis=0), axis=0))


def compute_subwindow_slices(
    num_samples: int,
    sample_rate: int,
    *,
    window_sec: float = 1.5,
    hop_sec: float = 0.5,
    min_clip_sec: float = 2.4,
) -> list[tuple[int, int]]:
    """Return sliding sample slices to detect intra-clip speaker turn changes."""
    duration = float(num_samples) / float(sample_rate)
    if duration < min_clip_sec:
        return []

    win_samples = max(1, int(round(window_sec * sample_rate)))
    hop_samples = max(1, int(round(hop_sec * sample_rate)))
    if win_samples >= num_samples:
        return []

    slices: list[tuple[int, int]] = []
    start = 0
    while start + win_samples <= num_samples:
        slices.append((start, start + win_samples))
        start += hop_samples

    # Ensure tail end of clip is always covered (catches interruptions at clip end)
    if slices and slices[-1][1] < num_samples:
        tail_start = max(0, num_samples - win_samples)
        if tail_start > slices[-1][0]:
            slices.append((tail_start, num_samples))
    return slices


def japanese_char_ratio(text: str) -> float:
    """Compute share of Japanese kana/kanji/punctuation characters in text."""
    cleaned = "".join(ch for ch in text.strip() if not ch.isspace())
    if not cleaned:
        return 0.0
    jp_count = 0
    for ch in cleaned:
        code = ord(ch)
        if (
            0x3040 <= code <= 0x30FF  # Hiragana + Katakana
            or 0x4E00 <= code <= 0x9FFF  # CJK Unified Ideographs
            or 0x3000 <= code <= 0x303F  # CJK punctuation
            or ch in "ー…「」『』！？。、"
        ):
            jp_count += 1
    return jp_count / float(len(cleaned))


def evaluate_speaker_candidate(
    *,
    scores: SpeakerVerificationScores,
    audio_metrics: AudioQualityMetrics,
    asr_signals: AsrQualitySignals,
    config: Phase1Config,
    special_flags: tuple[str, ...] = (),
) -> PurificationDecision:
    """Classify one candidate utterance into gold / silver / quarantine / reject.

    Multi-speaker defense layers:
      1. Hard overlap rejection (pyannote overlap ratio).
      2. Negative-speaker prototype margin rejection (if negative prototypes provided).
      3. Intra-clip sub-window consistency check (catches Elaina + other speaker in same clip).
      4. Whole-clip WeSpeaker + optional ECAPA-TDNN dual-encoder threshold.
      5. Special track quarantine (e.g., Drama CD voice-changer tracks 18-20).
      6. Audio & ASR quality hygiene gates.
    """
    reject_reasons: list[str] = []
    quarantine_reasons: list[str] = []

    # 1. Audio & duration hygiene
    if audio_metrics.duration_sec < config.min_duration_sec:
        reject_reasons.append("too_short")
    if audio_metrics.duration_sec > config.max_duration_sec:
        quarantine_reasons.append("exceeds_max_duration")
    if audio_metrics.clipping_ratio > config.max_clipping_ratio:
        reject_reasons.append("audio_clipping")
    if audio_metrics.rms_dbfs < config.min_rms_dbfs:
        reject_reasons.append("too_quiet")
    if audio_metrics.snr_proxy_db < config.min_snr_db:
        quarantine_reasons.append("low_snr_proxy")

    # 2. ASR transcript hygiene
    text = asr_signals.text.strip()
    if not text:
        reject_reasons.append("empty_transcript")
    elif japanese_char_ratio(text) < config.min_japanese_char_ratio:
        reject_reasons.append("non_japanese_transcript")
    if (
        asr_signals.avg_logprob is not None
        and asr_signals.avg_logprob < config.min_asr_avg_logprob
    ):
        quarantine_reasons.append("low_asr_confidence")
    if (
        asr_signals.compression_ratio is not None
        and asr_signals.compression_ratio > config.max_asr_compression_ratio
    ):
        reject_reasons.append("asr_hallucination_repetition")

    # 3. Overlapped speech rejection
    if scores.overlap_ratio is not None and scores.overlap_ratio > config.max_overlap_ratio:
        reject_reasons.append("overlapped_speech")

    # 4. Negative speaker prototype margin (other character closer than margin)
    if (
        scores.negative_margin is not None
        and scores.negative_margin < config.negative_margin_threshold
    ):
        reject_reasons.append("non_target_speaker_margin")

    # 5. Whole-clip speaker similarity
    if scores.wespeaker_sim < config.quarantine_sim_threshold:
        reject_reasons.append("non_target_speaker")
    elif scores.wespeaker_sim < config.silver_sim_threshold:
        quarantine_reasons.append("borderline_speaker_similarity")

    if (
        config.use_ecapa_crosscheck
        and scores.ecapa_sim is not None
        and scores.ecapa_sim < config.ecapa_min_sim
    ):
        if scores.ecapa_sim < config.ecapa_min_sim - 0.10:
            reject_reasons.append("ecapa_speaker_mismatch")
        else:
            quarantine_reasons.append("ecapa_borderline_mismatch")

    # 6. Intra-clip sliding sub-window consistency (catches mid-clip speaker switch)
    min_sub = scores.min_subwindow_sim
    if min_sub is not None:
        if min_sub < config.min_subwindow_sim - 0.08:
            reject_reasons.append("intra_clip_speaker_switch")
        elif min_sub < config.min_subwindow_sim or scores.subwindow_drop > config.max_subwindow_drop:
            quarantine_reasons.append("intra_clip_speaker_drift")

    # 7. Special Drama CD voice-changer tracks
    if config.quarantine_voice_changer_tracks and "voice_changer_review" in special_flags:
        quarantine_reasons.append("voice_changer_track")

    if reject_reasons:
        return PurificationDecision(
            tier="reject",
            accepted=False,
            reasons=tuple(reject_reasons + quarantine_reasons),
        )
    if quarantine_reasons:
        return PurificationDecision(
            tier="quarantine",
            accepted=False,
            reasons=tuple(quarantine_reasons),
        )
    if scores.wespeaker_sim >= config.gold_sim_threshold:
        return PurificationDecision(tier="gold", accepted=True, reasons=())
    return PurificationDecision(tier="silver", accepted=True, reasons=("silver_tier_similarity",))


def build_enrollment_manifest(
    ref_dir: Path,
    manifest_path: Path,
    *,
    glob_pattern: str = "**/*.wav",
    origin: str = "Characters/Elaina/Voice/ref (manually reviewed multi-emotion pure Elaina)",
) -> dict[str, Any]:
    """Create a SHA-256 verified enrollment manifest compatible with Tool/voice/reference_integrity.py."""
    wavs = sorted(ref_dir.glob(glob_pattern))
    if not wavs:
        wavs = sorted(ref_dir.rglob("*.wav"))
    if not wavs:
        raise FileNotFoundError(f"No enrollment WAV files found under {ref_dir}")

    entries = []
    seen_hashes: set[str] = set()
    for wav in wavs:
        digest = sha256_file(wav)
        if digest in seen_hashes:
            continue
        seen_hashes.add(digest)
        entries.append(
            {
                "path": str(wav.resolve()),
                "sha256": digest,
                "approved": True,
                "role": "speaker_verification_enrollment",
                "dataset_membership": "excluded",
                "origin": origin,
            }
        )

    payload = {
        "schema_version": 1,
        "entries": entries,
    }
    manifest_path.parent.mkdir(parents=True, exist_ok=True)
    manifest_path.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")
    return payload


def load_enrollment_manifest(manifest_path: Path) -> tuple[list[Path], set[str]]:
    """Validate SHA-256 hashes and dataset_membership='excluded' for enrollment audio."""
    payload = json.loads(manifest_path.read_text(encoding="utf-8"))
    if payload.get("schema_version") != 1:
        raise ValueError("Enrollment manifest schema_version must be 1")
    entries = payload.get("entries")
    if not isinstance(entries, list) or not entries:
        raise ValueError("Enrollment manifest must contain a non-empty entries list")

    paths: list[Path] = []
    hashes: set[str] = set()
    for idx, entry in enumerate(entries):
        if not entry.get("approved"):
            continue
        if entry.get("role") != "speaker_verification_enrollment":
            raise ValueError(f"Enrollment entry {idx} has invalid role")
        if entry.get("dataset_membership") != "excluded":
            raise ValueError(f"Enrollment entry {idx} must set dataset_membership='excluded'")
        raw_path = Path(str(entry["path"]))
        resolved = raw_path if raw_path.is_absolute() else (manifest_path.parent / raw_path).resolve()
        if not resolved.is_file():
            raise FileNotFoundError(f"Enrollment WAV missing: {resolved}")
        actual = sha256_file(resolved)
        if actual != str(entry["sha256"]).lower():
            raise ValueError(f"Enrollment WAV SHA-256 mismatch: {resolved.name}")
        if actual in hashes:
            raise ValueError(f"Duplicate enrollment WAV hash: {resolved.name}")
        hashes.add(actual)
        paths.append(resolved)

    if not paths:
        raise ValueError("No approved enrollment entries found")
    return paths, hashes


class WeSpeakerRuntime:
    """Lazy wrapper around pyannote/wespeaker-voxceleb-resnet34-LM (matches SBV2 style space)."""

    def __init__(self, model_id: str, device: str | None = None, hf_token: str | None = None) -> None:
        import torch
        from pyannote.audio import Inference, Model

        token = hf_token or os.environ.get("HF_TOKEN") or os.environ.get("HUGGINGFACE_HUB_TOKEN")
        self.device = torch.device(device or ("cuda" if torch.cuda.is_available() else "cpu"))
        try:
            model = Model.from_pretrained(model_id, token=token) if token else Model.from_pretrained(model_id)
        except TypeError:
            model = Model.from_pretrained(model_id, use_auth_token=token) if token else Model.from_pretrained(model_id)
        self._inference = Inference(model, window="whole")
        self._inference.to(self.device)

    def embed_waveform(self, waveform_mono: np.ndarray, sample_rate: int) -> np.ndarray:
        import torch

        tensor = torch.from_numpy(np.asarray(waveform_mono, dtype=np.float32)).unsqueeze(0)
        vec = self._inference({"waveform": tensor, "sample_rate": int(sample_rate)})
        arr = np.asarray(vec, dtype=np.float32).reshape(-1)
        if np.isnan(arr).any():
            raise ValueError("WeSpeaker returned NaN embedding")
        return arr


class EcapaRuntime:
    """Optional SpeechBrain ECAPA-TDNN cross-check encoder."""

    def __init__(self, model_id: str, cache_dir: Path, device: str | None = None) -> None:
        import torch
        from speechbrain.inference.speaker import EncoderClassifier

        dev = device or ("cuda" if torch.cuda.is_available() else "cpu")
        self._device = dev
        self._classifier = EncoderClassifier.from_hparams(
            source=model_id,
            savedir=str(cache_dir),
            run_opts={"device": dev},
        )

    def embed_waveform(self, waveform_mono: np.ndarray, sample_rate: int) -> np.ndarray:
        import torch
        from scipy.signal import resample_poly

        wav = np.asarray(waveform_mono, dtype=np.float32).reshape(-1)
        if sample_rate != 16000:
            wav = resample_poly(wav, 16000, sample_rate).astype(np.float32)
        tensor = torch.from_numpy(wav).unsqueeze(0).to(self._device)
        with torch.no_grad():
            emb = self._classifier.encode_batch(tensor)
        return emb.squeeze().detach().cpu().numpy().astype(np.float32)


class OverlapDetectorRuntime:
    """Optional pyannote overlapped speech detector with explicit degraded fallback."""

    def __init__(self, model_id: str, hf_token: str | None = None) -> None:
        self.mode = "degraded_subwindow_only"
        self.error: str | None = None
        self._pipeline: Any | None = None

        token = hf_token or os.environ.get("HF_TOKEN") or os.environ.get("HUGGINGFACE_HUB_TOKEN")
        if not token:
            self.error = "HF_TOKEN not set; neural overlap detection disabled (degraded to sub-window consistency)."
            return

        try:
            import torch
            from pyannote.audio import Pipeline

            try:
                pipeline = Pipeline.from_pretrained("pyannote/overlapped-speech-detection", token=token)
            except TypeError:
                pipeline = Pipeline.from_pretrained("pyannote/overlapped-speech-detection", use_auth_token=token)
            if pipeline is None:
                self.error = "pyannote/overlapped-speech-detection returned None (check HF gated model terms)."
                return
            if torch.cuda.is_available():
                pipeline.to(torch.device("cuda"))
            self._pipeline = pipeline
            self.mode = "pyannote"
        except Exception as exc:  # pragma: no cover - depends on external HF gated access
            self.error = f"Neural overlap detector unavailable ({exc}); degraded to sub-window consistency."

    def overlap_ratio_for_file(self, wav_path: Path, duration_sec: float) -> float | None:
        if self._pipeline is None or duration_sec <= 0:
            return None
        try:
            import soundfile as sf
            import torch

            arr, sr = sf.read(str(wav_path), dtype="float32", always_2d=True)
            mono = arr.mean(axis=1).astype(np.float32)
            out = self._pipeline({"waveform": torch.from_numpy(mono).unsqueeze(0), "sample_rate": int(sr)})
            timeline = out.get_timeline() if hasattr(out, "get_timeline") else []
            overlapped_sec = sum(segment.duration for segment in timeline)
            return float(np.clip(overlapped_sec / duration_sec, 0.0, 1.0))
        except Exception as exc:  # pragma: no cover - defensive runtime fallback
            self.error = f"Overlap inference failed ({exc}); degraded."
            self.mode = "degraded_subwindow_only"
            self._pipeline = None
            return None
