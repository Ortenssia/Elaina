"""Configuration for Phase 3 (L2) Route-A Acoustic Prosody & Zero-Init Conditioning."""

from __future__ import annotations

from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any

from ..l1_train.config import DEFAULT_ENGINE_ROOT, REPO_ROOT, Phase2L1Config

DEFAULT_L2_WORK_ROOT = REPO_ROOT / "Voice" / "Training" / "sbv2-rp-v4" / "phase3_l2"


@dataclass
class Phase3L2Config(Phase2L1Config):
    """Phase 3 (L2) configuration extending Phase 2.1 (L1) with acoustic prosody adapters."""

    model_name: str = "Elaina_RP_v4_L2"
    output_hf_repo: str = "Ortensia/Elaina-sbv2-v4-l2"
    work_root: Path = field(default_factory=lambda: DEFAULT_L2_WORK_ROOT)
    sbv2_rp_root: Path = field(default_factory=lambda: DEFAULT_ENGINE_ROOT)

    # Warm-start from finished Phase 2 (L1) EMA checkpoint (local path or HF repo/file)
    l1_warmstart_path: Path | None = None
    l1_warmstart_hf_repo: str = "Ortensia/Elaina-sbv2-v4-l1"
    l1_warmstart_hf_filename: str = (
        "model_assets/Elaina_RP_v4_L1_G4Opt/Elaina_RP_v4_L1_G4Opt_best_ema.safetensors"
    )

    # L2 Prosody Reference Encoder & Zero-Init Adapter hyperparameters
    n_ref_mels: int = 128
    prosody_bottleneck_dim: int = 64
    prosody_embed_dim: int = 256
    ref_crop_min_frames: int = 96   # ~1.11s at 44.1 kHz / hop 512
    ref_crop_max_frames: int = 215  # ~2.50s at 44.1 kHz / hop 512
    ref_crop_ratio_range: tuple[float, float] = (0.45, 0.75)
    ref_spec_mask_prob: float = 0.25
    style_cond_dropout: float = 0.12  # CFG-style null conditioning for intensity scaling
    use_global_g_mod: bool = True
    use_film_enc_p: bool = True

    # Two-stage warm-start schedule & differential LRs
    epochs: int = 120
    freeze_base_epochs: int = 10  # Stage 1: train only L2 adapters against frozen L1 manifold
    batch_size: int = 16
    segment_size: int = 32768
    num_workers: int = 4
    learning_rate: float = 1.0e-4
    l2_adapter_lr_scale: float = 2.0
    base_acoustic_lr_scale: float = 0.6
    text_encoder_lr_scale: float = 0.3
    disc_lr_scale: float = 0.8
    mrd_lr_scale: float = 1.0
    weight_decay: float = 1e-4
    lr_schedule: str = "cosine"
    min_lr_ratio: float = 0.1
    warmup_epochs: int = 5
    grad_clip_g: float = 200.0
    grad_clip_d: float = 100.0

    # Discriminator & EMA timing for warm-started L2
    mrd_warmup_steps: int = 150
    dur_warmup_steps: int = 100
    ema_decay: float = 0.998
    ema_start_step: int = 120
    eval_every_epochs: int = 20
    keep_ckpts: int = 2

    # Intensity sweep evaluated on Route-A anchor clips
    eval_intensities: tuple[float, ...] = (0.0, 1.0, 1.3)

    def to_l2_meta_dict(self) -> dict[str, Any]:
        payload = asdict(self)
        for key, value in list(payload.items()):
            if isinstance(value, Path):
                payload[key] = str(value)
        payload["architecture"] = "3.0.0-RP-JP-Extra-L2-ProsodyFiLM"
        return payload
