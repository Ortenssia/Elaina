"""Portable configuration, asset discovery, and capability diagnostics for SBV2 v4 Phase 1."""

from __future__ import annotations

import importlib.util
import os
import re
import shutil
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parents[3]
VOICE_ROOT = REPO_ROOT / "Voice"
DEFAULT_RAW_ROOT = VOICE_ROOT / "Data" / "Raw"
DEFAULT_WORK_ROOT = VOICE_ROOT / "Training" / "sbv2-rp-v4" / "phase1"
DEFAULT_REF_ROOT = REPO_ROOT / "Characters" / "Elaina" / "Voice" / "ref"
DEFAULT_ACCEPTANCE_SPEC = REPO_ROOT / "Tool" / "voice" / "cleaning_acceptance_windows.json"

AUDIO_VIDEO_EXTS = {".mp4", ".mkv", ".mov", ".wav", ".mp3", ".flac", ".m4a", ".ogg"}
VOICE_CHANGER_PATTERNS = (
    re.compile(r"変声機"),
    re.compile(r"voice.?changer", re.IGNORECASE),
)
ALTERED_VOICE_EPISODE_HINTS = (
    re.compile(r"(?:^|[\s_-])12(?:\.mp4|$)"),
)


@dataclass(frozen=True)
class RawAsset:
    """Single source media file discovered from Voice/Data/Raw or HF snapshot."""

    asset_id: str
    source_kind: str  # "anime" | "dramaCD" | "bonus"
    episode_id: str
    title: str
    path: Path
    relative_path: str
    size_bytes: int
    special_flags: tuple[str, ...] = ()

    @property
    def is_voice_changer(self) -> bool:
        return "voice_changer_review" in self.special_flags

    def to_dict(self) -> dict[str, Any]:
        return {
            "asset_id": self.asset_id,
            "source_kind": self.source_kind,
            "episode_id": self.episode_id,
            "title": self.title,
            "path": str(self.path),
            "relative_path": self.relative_path,
            "size_bytes": self.size_bytes,
            "special_flags": list(self.special_flags),
        }


@dataclass
class Phase1Config:
    """End-to-end Phase 1 cleaning, speaker purification, and bucketing configuration."""

    # Hugging Face repositories (private by default)
    raw_hf_repo: str = "Ortensia/Elaina-raw-data"
    character_hf_repo: str = "Ortensia/Elaina-character-assets"
    clean_hf_repo: str = "Ortensia/Elaina-clean-v4"

    # Local / Colab roots (never hard-coded to a user profile or drive letter)
    raw_root: Path = field(default_factory=lambda: DEFAULT_RAW_ROOT)
    work_root: Path = field(default_factory=lambda: DEFAULT_WORK_ROOT)
    enrollment_ref_dir: Path = field(default_factory=lambda: DEFAULT_REF_ROOT)
    acceptance_spec_path: Path = field(default_factory=lambda: DEFAULT_ACCEPTANCE_SPEC)

    # Canonical audio settings (matches Tool/voice/README.md)
    sample_rate: int = 44100
    target_peak_dbfs: float = -1.0

    # Stage 1: BS-RoFormer vocal separation + gated de-reverb
    vocal_model: str = "model_bs_roformer_ep_317_sdr_12.9755.ckpt"
    dereverb_model: str = "dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt"
    enable_dereverb: bool = False  # Gate 1 verified: de-reverb attenuates >6 kHz air; off by default
    dramacd_bypass_dry_tracks: bool = True  # Gate 1 verified: 36/38 Drama CD tracks are dry studio audio
    dramacd_dry_residual_ratio: float = 0.08

    # Stage 2: VAD + WhisperX Japanese alignment
    whisper_model: str = "large-v3"
    whisper_batch_size: int = 16
    whisper_compute_type: str = "float16"
    language: str = "ja"
    vad_threshold: float = 0.50
    vad_min_silence_ms: int = 120
    sentence_pause_sec: float = 0.65
    soft_max_sec: float = 8.0
    hard_max_sec: float = 12.0
    head_pad_sec: float = 0.12
    tail_pad_sec: float = 0.20

    # Stage 3: Multi-speaker & overlap purification
    wespeaker_model: str = "pyannote/wespeaker-voxceleb-resnet34-LM"
    ecapa_model: str = "speechbrain/spkrec-ecapa-voxceleb"
    overlap_model: str = "pyannote/segmentation-3.0"
    use_ecapa_crosscheck: bool = True
    use_overlap_detector: bool = True
    gold_sim_threshold: float = 0.68
    silver_sim_threshold: float = 0.62
    quarantine_sim_threshold: float = 0.55
    ecapa_min_sim: float = 0.58
    min_subwindow_sim: float = 0.45
    max_subwindow_drop: float = 0.25
    subwindow_sec: float = 2.0
    subwindow_hop_sec: float = 0.8
    subwindow_min_clip_sec: float = 3.2
    subwindow_min_rms_ratio: float = 0.25
    negative_margin_threshold: float = 0.08
    max_overlap_ratio: float = 0.05
    quarantine_voice_changer_tracks: bool = True

    # Audio & ASR hygiene gates
    min_duration_sec: float = 1.2
    max_duration_sec: float = 12.0
    min_snr_db: float = 12.0
    max_clipping_ratio: float = 0.005
    min_rms_dbfs: float = -42.0
    min_asr_avg_logprob: float = -0.85
    max_asr_compression_ratio: float = 2.2
    min_japanese_char_ratio: float = 0.50

    # Stage 4: Multi-emotion bucketing
    emotion_model: str = "iic/emotion2vec_plus_large"
    target_buckets: tuple[str, ...] = (
        "Neutral",
        "Happy",
        "Angry",
        "Sad",
        "Smug",
        "Whisper",
    )
    min_bucket_seconds: float = 90.0
    min_bucket_clips: int = 20
    fallback_bucket: str = "Neutral"

    # Stage 5: Leak-free splitting & SBV2 packaging
    speaker_name: str = "Elaina"
    eval_fixed_count: int = 30
    val_ratio: float = 0.05
    seed: int = 42
    include_silver_in_train: bool = True

    def ensure_dirs(self) -> dict[str, Path]:
        dirs = {
            "work": self.work_root,
            "decoded": self.work_root / "01_decoded",
            "separated": self.work_root / "02_separated",
            "acceptance": self.work_root / "02_acceptance",
            "segments": self.work_root / "03_segments",
            "purified": self.work_root / "04_purified",
            "enrollment": self.work_root / "04_enrollment",
            "bucketed": self.work_root / "05_bucketed",
            "review": self.work_root / "06_review_html",
            "bundle": self.work_root / "07_clean_bundle",
        }
        for path in dirs.values():
            path.mkdir(parents=True, exist_ok=True)
        return dirs

    def to_dict(self) -> dict[str, Any]:
        payload = asdict(self)
        for key, value in list(payload.items()):
            if isinstance(value, Path):
                payload[key] = str(value)
        return payload


def _classify_source_kind(rel_posix: str) -> str:
    lowered = rel_posix.lower()
    if "ドラマ" in rel_posix or "drama" in lowered:
        return "dramaCD"
    if "花絮" in rel_posix or "bonus" in lowered or "pv" in lowered:
        return "bonus"
    return "anime"


def _extract_episode_id(source_kind: str, stem: str, fallback_index: int) -> str:
    if source_kind == "anime":
        match = re.search(r"(\d{1,2})\s*$", stem)
        if match:
            return f"ep{int(match.group(1)):02d}"
    if source_kind == "dramaCD":
        p_match = re.search(r",P(\d+)\)", stem)
        if p_match:
            return f"cd{int(p_match.group(1)):02d}"
        lead_match = re.search(r"-\s*(\d+)\.", stem)
        if lead_match:
            return f"cd{int(lead_match.group(1)):02d}"
    return f"{source_kind}_{fallback_index:02d}"


def _detect_special_flags(source_kind: str, filename: str) -> tuple[str, ...]:
    flags: list[str] = []
    if any(pattern.search(filename) for pattern in VOICE_CHANGER_PATTERNS):
        flags.append("voice_changer_review")
    if source_kind == "anime" and any(
        pattern.search(filename) for pattern in ALTERED_VOICE_EPISODE_HINTS
    ):
        flags.append("multi_persona_episode_review")
    if source_kind == "bonus":
        flags.append("bonus_promo_review")
    return tuple(flags)


def discover_raw_assets(raw_root: Path) -> list[RawAsset]:
    """Discover raw anime, Drama CD, and bonus assets deterministically."""
    if not raw_root.exists():
        return []

    files = sorted(
        path
        for path in raw_root.rglob("*")
        if path.is_file() and path.suffix.lower() in AUDIO_VIDEO_EXTS
    )

    assets: list[RawAsset] = []
    counters: dict[str, int] = {"anime": 0, "dramaCD": 0, "bonus": 0}
    seen_ids: set[str] = set()

    for path in files:
        rel_posix = path.relative_to(raw_root).as_posix()
        source_kind = _classify_source_kind(rel_posix)
        counters[source_kind] += 1
        episode_id = _extract_episode_id(source_kind, path.stem, counters[source_kind])
        asset_id = f"{source_kind}_{episode_id}"
        suffix = 2
        while asset_id in seen_ids:
            asset_id = f"{source_kind}_{episode_id}_{suffix}"
            suffix += 1
        seen_ids.add(asset_id)

        assets.append(
            RawAsset(
                asset_id=asset_id,
                source_kind=source_kind,
                episode_id=episode_id,
                title=path.stem,
                path=path.resolve(),
                relative_path=rel_posix,
                size_bytes=path.stat().st_size,
                special_flags=_detect_special_flags(source_kind, path.name),
            )
        )

    return assets


def _module_available(module_name: str) -> bool:
    try:
        return importlib.util.find_spec(module_name) is not None
    except (ImportError, ValueError):
        return False


def detect_capabilities() -> dict[str, dict[str, str]]:
    """Report explicit supported / degraded / unsupported status for each dependency."""
    caps: dict[str, dict[str, str]] = {}

    ffmpeg = shutil.which("ffmpeg")
    caps["ffmpeg"] = {
        "status": "supported" if ffmpeg else "unsupported",
        "detail": ffmpeg or "ffmpeg binary not found on PATH",
    }

    cuda_status = "unsupported"
    cuda_detail = "torch not installed"
    if _module_available("torch"):
        import torch

        if torch.cuda.is_available():
            cuda_status = "supported"
            cuda_detail = f"CUDA {torch.version.cuda} ({torch.cuda.get_device_name(0)})"
        else:
            cuda_status = "degraded"
            cuda_detail = "torch available on CPU only (use Colab A100 for full corpus)"
    caps["cuda"] = {"status": cuda_status, "detail": cuda_detail}

    optional_pkgs = {
        "audio_separator": "BS-RoFormer vocal separation and Mel-Band RoFormer de-reverb",
        "whisperx": "WhisperX large-v3 Japanese transcription and word-level alignment",
        "pyannote.audio": "WeSpeaker ResNet34-LM verification and neural overlap detection",
        "speechbrain": "ECAPA-TDNN secondary speaker verification cross-check",
        "funasr": "emotion2vec+ large multi-emotion posterior extraction",
        "huggingface_hub": "Private HF dataset download and clean bundle upload",
        "soundfile": "44.1 kHz float32 / PCM_16 WAV I/O",
        "scipy": "Resampling and acoustic prosody filtering",
    }
    for pkg, purpose in optional_pkgs.items():
        present = _module_available(pkg.split(".")[0])
        if pkg == "pyannote.audio" and present:
            present = _module_available("pyannote.audio")
        caps[pkg] = {
            "status": "supported" if present else "unsupported",
            "detail": purpose if present else f"Missing {pkg} ({purpose})",
        }

    hf_token_present = bool(os.environ.get("HF_TOKEN") or os.environ.get("HUGGINGFACE_HUB_TOKEN"))
    caps["hf_token"] = {
        "status": "supported" if hf_token_present else "degraded",
        "detail": (
            "HF token found in environment"
            if hf_token_present
            else "No HF_TOKEN in environment (required for private HF datasets and gated pyannote models)"
        ),
    }

    return caps
