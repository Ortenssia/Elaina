"""Portable configuration and 3.0.0-RP-JP-Extra config builder for Phase 2 (L1)."""

from __future__ import annotations

from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parents[4]
DEFAULT_L1_WORK_ROOT = REPO_ROOT / "Voice" / "Training" / "sbv2-rp-v4" / "phase2_l1"
DEFAULT_ENGINE_ROOT = REPO_ROOT / "Voice" / "Engines" / "Style-Bert-VITS2"


@dataclass
class Phase2L1Config:
    """Configuration for Phase 2 (L1) 3.0.0-RP-JP-Extra compatible training."""

    model_name: str = "Elaina_RP_v4_L1"
    speaker_name: str = "Elaina"

    # Hugging Face repositories
    dataset_hf_repo: str = "Ortensia/Elaina-clean-v4"
    base_pretrained_hf_repo: str = "litagin/Style-Bert-VITS2-2.0-base-JP-Extra"
    dur_pretrained_hf_repo: str = "litagin/Style-Bert-VITS2-1.0-base"
    slm_model_id: str = "microsoft/wavlm-base-plus"
    bert_model_id: str = "ku-nlp/deberta-v2-large-japanese-char-wwm"
    output_hf_repo: str = "Ortensia/Elaina-sbv2-v4-l1"

    # Local / Colab paths (portable, no hard-coded drive letters or usernames)
    work_root: Path = field(default_factory=lambda: DEFAULT_L1_WORK_ROOT)
    sbv2_rp_root: Path = field(default_factory=lambda: DEFAULT_ENGINE_ROOT)

    # Audio & acoustic settings (100% identical to 3.0.0-RP-JP-Extra)
    sample_rate: int = 44100
    filter_length: int = 2048
    hop_length: int = 512
    win_length: int = 2048
    n_mel_channels: int = 128
    segment_size: int = 16384
    blank_tone_id: int = 2
    n_tones: int = 3
    n_languages: int = 1

    # Core optimizer & training schedule (tuned for ~317-392 utterances on A100 / 96GB G4)
    epochs: int = 160
    batch_size: int = 16
    num_workers: int = 2
    learning_rate: float = 1e-4
    betas: tuple[float, float] = (0.8, 0.99)
    eps: float = 1e-9
    weight_decay: float = 1e-4
    lr_schedule: str = "cosine"  # "cosine" or "exp"
    lr_decay: float = 0.9985
    min_lr_ratio: float = 0.1
    warmup_epochs: int = 5
    text_encoder_lr_scale: float = 0.5
    disc_lr_scale: float = 1.0
    mrd_lr_scale: float = 1.0
    use_fused_adamw: bool = True
    use_bucket_sampler: bool = True
    seed: int = 42
    bf16_run: bool = True
    grad_clip_g: float = 200.0
    grad_clip_d: float = 100.0

    # L1 loss weights & discriminator controls
    c_mel: float = 45.0
    c_kl: float = 1.0
    use_mrd: bool = True
    mrd_resolutions: tuple[tuple[int, int, int], ...] = (
        (1024, 120, 600),
        (2048, 240, 1200),
        (512, 50, 240),
    )
    c_mrd_adv: float = 1.0
    c_mrd_fm: float = 1.0
    mrd_warmup_steps: int = 300

    use_duration_discriminator: bool = True
    c_dur_adv: float = 1.0
    dur_warmup_steps: int = 200

    use_wavlm_discriminator: bool = True
    c_wavlm_fm: float = 1.0
    c_wavlm_adv: float = 1.0

    mel_scales: tuple[tuple[int, int, int, int], ...] = (
        (512, 128, 512, 64),
        (1024, 256, 1024, 80),
        (2048, 512, 2048, 128),
    )

    # EMA settings
    use_ema: bool = True
    ema_decay: float = 0.999
    ema_start_step: int = 200

    # Optional dataset-level online quality filter (applied during prepare without re-running Phase 1)
    min_wespeaker_sim: float = 0.65
    exclude_clip_ids: tuple[str, ...] = ()
    sanitize_ellipsis: bool = True

    # Logging, checkpointing, and periodic eval_30 synthesis
    log_interval: int = 20
    eval_every_epochs: int = 20
    keep_ckpts: int = 3
    min_best_epoch: int = 0  # 0 = auto (round(0.4 * epochs) when epochs >= 40, else 1)
    val_eval_seed: int = 12345
    eval_sdp_ratio: float = 0.2
    eval_noise_scale: float = 0.6
    eval_noise_scale_w: float = 0.8
    eval_length_scale: float = 1.0

    def effective_min_best_epoch(self) -> int:
        """Minimum epoch eligible to become best_ema, guarding against underfit early epochs."""
        if self.min_best_epoch > 0:
            return min(int(self.min_best_epoch), max(1, int(self.epochs)))
        if self.epochs >= 40:
            return max(1, int(round(self.epochs * 0.4)))
        return 1

    def ensure_dirs(self) -> dict[str, Path]:
        dirs = {
            "work": self.work_root,
            "dataset": self.work_root / "dataset",
            "pretrained": self.work_root / "pretrained",
            "checkpoints": self.work_root / "checkpoints",
            "assets": self.work_root / "model_assets" / self.model_name,
            "eval": self.work_root / "eval",
            "logs": self.work_root / "logs",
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


def build_rp_v3_config_dict(
    config: Phase2L1Config,
    *,
    train_list_path: str,
    val_list_path: str,
    style2id: dict[str, int],
    slm_model_path: str | None = None,
) -> dict[str, Any]:
    """Generate an exact 3.0.0-RP-JP-Extra config.json compatible with rp-runtime & ONNX."""
    if style2id.get("Neutral") != 0:
        raise ValueError(f"style2id must map 'Neutral' -> 0 for SBV2 compatibility, got {style2id}")

    return {
        "model_name": config.model_name,
        "train": {
            "log_interval": config.log_interval,
            "eval_interval": max(1, config.eval_every_epochs),
            "seed": config.seed,
            "epochs": config.epochs,
            "learning_rate": config.learning_rate,
            "betas": list(config.betas),
            "eps": config.eps,
            "batch_size": config.batch_size,
            "bf16_run": config.bf16_run,
            "fp16_run": False,
            "lr_decay": config.lr_decay,
            "segment_size": config.segment_size,
            "init_lr_ratio": 1,
            "warmup_epochs": config.warmup_epochs,
            "c_mel": config.c_mel,
            "c_kl": config.c_kl,
            "c_commit": 100,
            "skip_optimizer": False,
            "freeze_JP_bert": False,
            "freeze_emo": False,
            "freeze_style": False,
            "freeze_decoder": False,
            "max_steps": 0,
            "wavlm_generator_supervision": config.use_wavlm_discriminator,
            "num_workers": config.num_workers,
        },
        "data": {
            "use_jp_extra": True,
            "training_files": train_list_path,
            "validation_files": val_list_path,
            "max_wav_value": 32768.0,
            "sampling_rate": config.sample_rate,
            "filter_length": config.filter_length,
            "hop_length": config.hop_length,
            "win_length": config.win_length,
            "n_mel_channels": config.n_mel_channels,
            "mel_fmin": 0.0,
            "mel_fmax": None,
            "add_blank": True,
            "n_speakers": 1,
            "cleaned_text": True,
            "spk2id": {config.speaker_name: 0},
            "num_styles": len(style2id),
            "style2id": dict(style2id),
            "blank_tone_id": config.blank_tone_id,
        },
        "model": {
            "use_spk_conditioned_encoder": True,
            "use_noise_scaled_mas": True,
            "use_mel_posterior_encoder": False,
            "use_duration_discriminator": config.use_duration_discriminator,
            "use_wavlm_discriminator": config.use_wavlm_discriminator,
            "inter_channels": 192,
            "hidden_channels": 192,
            "filter_channels": 768,
            "n_heads": 2,
            "n_layers": 6,
            "kernel_size": 3,
            "p_dropout": 0.1,
            "resblock": "1",
            "resblock_kernel_sizes": [3, 7, 11],
            "resblock_dilation_sizes": [
                [1, 3, 5],
                [1, 3, 5],
                [1, 3, 5],
            ],
            "upsample_rates": [8, 8, 2, 2, 2],
            "upsample_initial_channel": 512,
            "upsample_kernel_sizes": [16, 16, 8, 2, 2],
            "n_layers_q": 3,
            "use_spectral_norm": False,
            "gin_channels": 512,
            "slm": {
                "model": slm_model_path or config.slm_model_id,
                "sr": 16000,
                "hidden": 768,
                "nlayers": 13,
                "initial_channel": 64,
            },
            "n_tones": config.n_tones,
            "n_languages": config.n_languages,
        },
        "version": "3.0.0-RP-JP-Extra",
    }
