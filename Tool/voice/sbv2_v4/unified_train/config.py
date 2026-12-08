"""Portable configuration for Single-Stage Unified Style-Prosody SBV2-RP training."""

from __future__ import annotations

from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any

from ..l1_train.config import DEFAULT_ENGINE_ROOT, REPO_ROOT, Phase2L1Config

DEFAULT_UNIFIED_WORK_ROOT = REPO_ROOT / "Voice" / "Training" / "sbv2-rp-v4" / "phase4_unified"
DEFAULT_EMOTION_SSL_MODEL = "audeering/wav2vec2-large-robust-12-ft-emotion-msp-dim"


@dataclass
class UnifiedTrainConfig(Phase2L1Config):
    """Configuration for single-stage unified emotion+prosody conditioning & fast tempo."""

    model_name: str = "Elaina_RP_v7_Unified"
    dataset_hf_repo: str = "Ortensia/Elaina-clean-v7"
    dataset_bundle_zip: str = "elaina_clean_v7_bundle.zip"
    output_hf_repo: str = "Ortensia/Elaina-sbv2-v7-unified"
    work_root: Path = field(default_factory=lambda: DEFAULT_UNIFIED_WORK_ROOT)
    sbv2_rp_root: Path = field(default_factory=lambda: DEFAULT_ENGINE_ROOT)

    # Frozen paralinguistic emotion SSL + 8D physical acoustic prosody layout (total = 256)
    emotion_ssl_model_id: str = DEFAULT_EMOTION_SSL_MODEL
    prosody_dim: int = 256
    pca_dim: int = 245  # 245 PCA slots + 3 (ADV) + 8 physical = 256 (ONNX ABI invariant)
    active_pca_dim: int = 48  # High-SNR leading PCs kept non-zero; [48:245] zeroed out
    adapter_hidden_dim: int = 256
    style_cond_dropout: float = 0.05
    token_bert_dropout: float = 0.20
    pause_compress_power: float = 1.35

    # Expressive rare-mode oversampling (angry / shout / fast / whisper)
    use_expressive_oversampling: bool = True
    max_expressive_weight: float = 4.0

    # Optional warm-start from converged L1 checkpoint + EMA
    l1_warmstart_ema_path: Path | None = None
    l1_warmstart_ckpt_path: Path | None = None
    reset_style_proj_zero: bool = True

    # Prior-through-vocoder supervision disabled by default (pointwise inverse-flow losses cause metallic phase buzz);
    # replaced with phase-free forward normalizing-flow contrastive KL supervision (`c_kl_contrast`).
    c_z_prior: float = 0.0
    c_z_contrast: float = 0.0
    contrast_margin: float = 0.06
    c_mel_prior: float = 0.0
    c_wavlm_prior: float = 0.0
    c_kl_contrast: float = 0.75
    kl_contrast_margin: float = 0.12
    prior_train_noise_scale: float = 0.55
    prior_loss_warmup_steps: int = 150

    # Two-phase unified schedule:
    # Stage 1 freezes text encoder backbone (`enc_p.emb`/`tone_emb`/`encoder`) for `freeze_text_epochs`
    # so `style_proj`, `prior_film`, `sdp_style_cond`, `dp_style_cond`, and `flow_style_adapter`
    # immediately absorb emotion/duration variance before text memorization can occur.
    epochs: int = 60
    freeze_text_epochs: int = 8
    batch_size: int = 12
    segment_size: int = 49152
    num_workers: int = 4
    learning_rate: float = 1.0e-4
    style_adapter_lr_scale: float = 2.5
    duration_lr_scale: float = 1.2
    flow_lr_scale: float = 1.0
    decoder_lr_scale: float = 0.8
    text_encoder_lr_scale: float = 0.15
    disc_lr_scale: float = 0.85
    mrd_lr_scale: float = 1.0
    weight_decay: float = 1.0e-4
    lr_schedule: str = "cosine"
    min_lr_ratio: float = 0.1
    warmup_epochs: int = 3
    mrd_warmup_steps: int = 120
    dur_warmup_steps: int = 80
    ema_decay: float = 0.998
    ema_start_step: int = 100
    eval_every_epochs: int = 10
    keep_ckpts: int = 2

    def to_unified_meta_dict(self) -> dict[str, Any]:
        payload = asdict(self)
        for key, value in list(payload.items()):
            if isinstance(value, Path):
                payload[key] = str(value)
        payload["architecture"] = "3.0.0-RP-JP-Extra-Unified-EmoProsody256"
        return payload
