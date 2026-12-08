#!/usr/bin/env python3
"""Single-Stage Unified Style-Prosody Trainer (`SynthesizerTrnUnified`).

Features:
  1. Loads precomputed non-collapsible 256-D `*.emo_prosody.npy` vectors.
  2. `ExpressiveBucketBatchSampler` oversamples rare high-arousal/angry/fast/whisper clips (`1.0-4.0x`)
     while grouping similar spectrogram lengths per batch.
  3. Stage 1 freezes lexical text encoder layers (`enc_p.emb`/`tone_emb`/`encoder`) + `enc_q`/`dec`
     for `freeze_text_epochs` so `style_proj`, `prior_film`, `sdp_style_cond`, `dp_style_cond`,
     and `flow_style_adapter` immediately lock onto emotion & tempo variance before Stage 2 joint
     fine-tuning on lossless 44.1 kHz audio.
  4. Deterministic `fork_rng` validation tracking `prosody_kl_gain`, `prosody_dur_gain`, and
     `prosody_mel_gain` (`s_vec` active vs null `intensity=0.0`).
"""

from __future__ import annotations

import gc
import json
import math
import os
import random
import shutil
import time
from pathlib import Path
from typing import Any

import numpy as np
import torch
from torch import nn
from torch.utils.data import BatchSampler, DataLoader

from ..l1_train.config import build_rp_v3_config_dict
from ..l1_train.discriminators import MultiResolutionDiscriminator
from ..l1_train.ema import GeneratorEMA
from ..l1_train.losses_l1 import (
    MultiScaleMelLoss,
    discriminator_loss,
    feature_matching_loss,
    generator_loss,
    kl_loss,
    masked_duration_disc_loss,
    masked_duration_gen_loss,
    warmup_weight,
)
from ..l1_train.prepare_dataset import (
    convert_v2_g0_to_rp_v3,
    download_pretrained_weights,
    ensure_sbv2_rp_on_path,
    prepare_l1_dataset,
)
from ..l1_train.trainer import (
    L1Collate,
    L1TextAudioDataset,
    L1WavLMLoss,
    _load_matching_state,
    _load_safetensors_dict,
    _make_adamw,
    _make_lr_lambda,
    build_adamw_param_groups,
)
from .config import UnifiedTrainConfig
from .model_unified import SynthesizerTrnUnified
from .prosody_features import PROSODY_DIM, compute_expressive_sampling_weight


class UnifiedTextAudioDataset(L1TextAudioDataset):
    """JP-Extra dataset reading `*.emo_prosody.npy` 256-D emotion+prosody vectors & sampling weights."""

    def __init__(
        self,
        cleaned_list_path: Path,
        *,
        config: UnifiedTrainConfig,
        spk2id: dict[str, int],
        cache_spec: bool = True,
    ) -> None:
        super().__init__(cleaned_list_path, config=config, spk2id=spk2id, cache_spec=cache_spec)
        self.sample_weights: list[float] = []
        for wav_path, _spk, _lang, _phones, _tones in self.items:
            emo_p = Path(f"{wav_path}.emo_prosody.npy")
            if not emo_p.is_file():
                raise FileNotFoundError(
                    f"Missing unified prosody file `{emo_p}`. Run `extract_dataset_unified_prosody` first."
                )
            s_vec = np.load(emo_p).astype(np.float32).reshape(-1)
            if s_vec.size != PROSODY_DIM:
                raise ValueError(f"{emo_p}: expected {PROSODY_DIM} dims, got {s_vec.size}")
            w = (
                compute_expressive_sampling_weight(s_vec, max_weight=config.max_expressive_weight)
                if config.use_expressive_oversampling
                else 1.0
            )
            self.sample_weights.append(w)

    def __getitem__(self, idx: int) -> tuple[torch.Tensor, ...]:
        from style_bert_vits2_rp.constants import Languages
        from style_bert_vits2_rp.models import commons
        from style_bert_vits2_rp.nlp import cleaned_text_to_sequence

        wav_path, spk, _lang, phones, tones = self.items[idx]
        phone_ids, tone_ids, lang_ids = cleaned_text_to_sequence(phones, tones, Languages.JP)
        phone_ids = commons.intersperse(phone_ids, 0)
        tone_ids = commons.intersperse(tone_ids, self.config.blank_tone_id)
        lang_ids = commons.intersperse(lang_ids, 0)

        bert_path = Path(str(wav_path).replace(".WAV", ".wav").replace(".wav", ".bert.pt"))
        bert = torch.load(bert_path, map_location="cpu", weights_only=True).float()
        if bert.shape != (1024, len(phone_ids)):
            raise RuntimeError(
                f"BERT length mismatch for {wav_path.name}: {tuple(bert.shape)} vs (1024, {len(phone_ids)})"
            )

        spec, wav = self._load_audio_and_spec(wav_path)
        sid = torch.LongTensor([int(self.spk2id.get(spk, 0))])
        s_vec = torch.from_numpy(
            np.load(f"{wav_path}.emo_prosody.npy").astype(np.float32).reshape(-1)
        )
        return (
            torch.LongTensor(phone_ids),
            spec,
            wav,
            sid,
            torch.LongTensor(tone_ids),
            torch.LongTensor(lang_ids),
            bert,
            s_vec,
        )


class ExpressiveBucketBatchSampler(BatchSampler):
    """Length-bucketed batch sampler with stochastic integer oversampling of expressive utterances."""

    def __init__(
        self,
        lengths: list[int],
        weights: list[float],
        *,
        batch_size: int,
        drop_last: bool = True,
        jitter: float = 0.15,
        seed: int = 42,
    ) -> None:
        if batch_size <= 0:
            raise ValueError(f"batch_size must be positive, got {batch_size}")
        if len(lengths) != len(weights):
            raise ValueError("lengths and weights must have identical length")
        self.lengths = [max(1, int(v)) for v in lengths]
        self.weights = [max(1.0, float(w)) for w in weights]
        self.batch_size = int(batch_size)
        self.drop_last = bool(drop_last)
        self.jitter = float(max(0.0, jitter))
        self.seed = int(seed)
        self._epoch = 0

    def set_epoch(self, epoch: int) -> None:
        self._epoch = int(epoch)

    def _expand_indices(self, rng: random.Random) -> list[int]:
        expanded: list[int] = []
        for idx, w in enumerate(self.weights):
            base_rep = int(math.floor(w))
            frac = w - float(base_rep)
            reps = base_rep + (1 if rng.random() < frac else 0)
            expanded.extend([idx] * max(1, reps))
        return expanded

    def __len__(self) -> int:
        expected = sum(self.weights)
        n = max(len(self.lengths), int(round(expected)))
        if self.drop_last and n >= self.batch_size:
            return n // self.batch_size
        return max(1, (n + self.batch_size - 1) // self.batch_size)

    def __iter__(self):
        rng = random.Random(self.seed + self._epoch)
        self._epoch += 1
        expanded = self._expand_indices(rng)
        scored = [
            (self.lengths[idx] * rng.uniform(1.0 - self.jitter, 1.0 + self.jitter), idx)
            for idx in expanded
        ]
        scored.sort(key=lambda pair: pair[0])
        ordered = [idx for _, idx in scored]
        drop = self.drop_last and len(ordered) >= self.batch_size
        batches = [
            ordered[i : i + self.batch_size]
            for i in range(0, len(ordered), self.batch_size)
            if (len(ordered) - i >= self.batch_size) or (not drop)
        ]
        rng.shuffle(batches)
        yield from batches


def _per_example_kl(
    z_p: torch.Tensor,
    logs_q: torch.Tensor,
    m_p: torch.Tensor,
    logs_p: torch.Tensor,
    z_mask: torch.Tensor,
) -> torch.Tensor:
    """Compute per-example frame-normalized forward KL `[B]` cleanly in FP32."""
    z_p_f = z_p.float()
    logs_q_f = logs_q.float()
    m_p_f = m_p.float()
    logs_p_f = logs_p.float()
    mask_f = z_mask.float()
    kl_map = (
        logs_p_f
        - logs_q_f
        - 0.5
        + 0.5 * ((z_p_f - m_p_f) ** 2) * torch.exp(-2.0 * logs_p_f)
    )
    denom = (mask_f.sum(dim=[1, 2]) * float(z_p_f.size(1))).clamp_min(1.0)
    return (kl_map * mask_f).sum(dim=[1, 2]) / denom


def _apply_stage1_freeze_policy(net_u: SynthesizerTrnUnified, *, stage1: bool) -> None:
    """In Stage 1, freeze lexical text embeddings/encoder + `enc_q`/`dec` so style/dur/flow align first."""
    for name, param in net_u.named_parameters():
        if not stage1:
            param.requires_grad = True
            continue
        if name.startswith(
            (
                "prior_film.",
                "sdp_style_cond.",
                "dp_style_cond.",
                "flow_style_adapter.",
                "base.enc_p.style_proj.",
                "base.enc_p.proj.",
                "base.sdp.",
                "base.dp.",
                "base.flow.",
            )
        ):
            param.requires_grad = True
        else:
            param.requires_grad = False


@torch.no_grad()
def evaluate_unified_validation(
    net_u: SynthesizerTrnUnified,
    val_loader: DataLoader,
    mel_loss_fn: MultiScaleMelLoss,
    *,
    device: torch.device,
    hop_length: int,
    segment_size: int,
    eval_seed: int = 12345,
) -> dict[str, float]:
    """Deterministically measure Mel, KL, and Duration gains of active `s_vec` vs null (`0.0`)."""
    from style_bert_vits2_rp.models import commons

    was_training = net_u.training
    net_u.eval()

    mel_ref, mel_null = [], []
    prior_mel_ref, prior_mel_null = [], []
    kl_ref, kl_null = [], []
    dur_ref, dur_null = [], []
    fork_devices = [device.index or 0] if device.type == "cuda" else []
    seg_frames = int(segment_size) // int(hop_length)
    prior_eval_noise = 0.5

    prev_dec_grads = [p.requires_grad for p in net_u.base.dec.parameters()]
    for p in net_u.base.dec.parameters():
        p.requires_grad_(False)
    try:
        for batch_idx, batch in enumerate(val_loader):
            (
                x,
                x_lengths,
                spec,
                spec_lengths,
                y,
                _y_lengths,
                speakers,
                tone,
                language,
                bert,
                style_vec,
            ) = [t.to(device, non_blocking=True) for t in batch]

            b_seed = int(eval_seed) + batch_idx * 9973
            with torch.random.fork_rng(devices=fork_devices, enabled=True):
                torch.manual_seed(b_seed)
                if device.type == "cuda":
                    torch.cuda.manual_seed_all(b_seed)
                out_r = net_u(
                    x, x_lengths, spec, spec_lengths, speakers, tone, language, bert, style_vec,
                    emotion_intensity=1.0,
                )
                y_hat_r, l_dur_r, ids_r, z_mask_r, g_spk_r = (
                    out_r[0], out_r[1], out_r[3], out_r[5], out_r[8]
                )
                (_z_r, z_p_r, m_p_r, logs_p_r, _m_q_r, logs_q_r) = out_r[6]
                y_slice_r = commons.slice_segments(y, ids_r * hop_length, segment_size)
                lm_r, _ = mel_loss_fn(y_slice_r, y_hat_r)
                lk_r = kl_loss(z_p_r, logs_q_r, m_p_r, logs_p_r, z_mask_r)

                s_eff_r = net_u.prepare_s_eff(style_vec, emotion_intensity=1.0)
                z_pr_r = net_u.sample_prior_latent_aligned(
                    m_p_r, logs_p_r, z_mask_r, g_spk_r, s_eff_r, noise_scale=prior_eval_noise
                )
                z_pr_r_sl = commons.slice_segments(z_pr_r, ids_r, seg_frames)
                o_pr_r = net_u.base.dec(
                    z_pr_r_sl.to(next(net_u.base.dec.parameters()).dtype),
                    g=g_spk_r.to(next(net_u.base.dec.parameters()).dtype),
                )
                lpm_r, _ = mel_loss_fn(y_slice_r, o_pr_r)

                mel_ref.append(float(lm_r.item()))
                prior_mel_ref.append(float(lpm_r.item()))
                kl_ref.append(float(lk_r.item()))
                dur_ref.append(float(torch.mean(l_dur_r.float()).item()))

            with torch.random.fork_rng(devices=fork_devices, enabled=True):
                torch.manual_seed(b_seed)
                if device.type == "cuda":
                    torch.cuda.manual_seed_all(b_seed)
                out_n = net_u(
                    x, x_lengths, spec, spec_lengths, speakers, tone, language, bert, style_vec,
                    emotion_intensity=0.0,
                )
                y_hat_n, l_dur_n, ids_n, z_mask_n, g_spk_n = (
                    out_n[0], out_n[1], out_n[3], out_n[5], out_n[8]
                )
                (_z_n, z_p_n, m_p_n, logs_p_n, _m_q_n, logs_q_n) = out_n[6]
                y_slice_n = commons.slice_segments(y, ids_n * hop_length, segment_size)
                lm_n, _ = mel_loss_fn(y_slice_n, y_hat_n)
                lk_n = kl_loss(z_p_n, logs_q_n, m_p_n, logs_p_n, z_mask_n)

                s_eff_n = net_u.prepare_s_eff(style_vec, emotion_intensity=0.0)
                z_pr_n = net_u.sample_prior_latent_aligned(
                    m_p_n, logs_p_n, z_mask_n, g_spk_n, s_eff_n, noise_scale=prior_eval_noise
                )
                # Evaluate null prior on the SAME slice coordinates `ids_r` as active prior!
                z_pr_n_sl = commons.slice_segments(z_pr_n, ids_r, seg_frames)
                o_pr_n = net_u.base.dec(
                    z_pr_n_sl.to(next(net_u.base.dec.parameters()).dtype),
                    g=g_spk_n.to(next(net_u.base.dec.parameters()).dtype),
                )
                lpm_n, _ = mel_loss_fn(y_slice_r, o_pr_n)

                mel_null.append(float(lm_n.item()))
                prior_mel_null.append(float(lpm_n.item()))
                kl_null.append(float(lk_n.item()))
                dur_null.append(float(torch.mean(l_dur_n.float()).item()))
    finally:
        for p, prev in zip(net_u.base.dec.parameters(), prev_dec_grads, strict=True):
            p.requires_grad_(prev)

    if was_training:
        net_u.train()

    mr = float(np.mean(mel_ref)) if mel_ref else 0.0
    mn = float(np.mean(mel_null)) if mel_null else 0.0
    pmr = float(np.mean(prior_mel_ref)) if prior_mel_ref else 0.0
    pmn = float(np.mean(prior_mel_null)) if prior_mel_null else 0.0
    kr = float(np.mean(kl_ref)) if kl_ref else 0.0
    kn = float(np.mean(kl_null)) if kl_null else 0.0
    dr = float(np.mean(dur_ref)) if dur_ref else 0.0
    dn = float(np.mean(dur_null)) if dur_null else 0.0
    return {
        "val_mel_ref": round(mr, 5),
        "val_mel_null": round(mn, 5),
        "prosody_mel_gain": round(mn - mr, 5),
        "val_prior_mel_ref": round(pmr, 5),
        "val_prior_mel_null": round(pmn, 5),
        "prior_mel_gain": round(pmn - pmr, 5),
        "val_kl_ref": round(kr, 5),
        "val_kl_null": round(kn, 5),
        "prosody_kl_gain": round(kn - kr, 5),
        "val_dur_ref": round(dr, 5),
        "val_dur_null": round(dn, 5),
        "prosody_dur_gain": round(dn - dr, 5),
    }


def upload_unified_artifacts_to_hf(
    config: UnifiedTrainConfig,
    *,
    hf_token: str | None = None,
    commit_message: str = "Upload Elaina SBV2-RP Unified Style-Prosody model & ONNX/eval",
) -> str:
    from huggingface_hub import HfApi

    dirs = config.ensure_dirs()
    token = hf_token or os.environ.get("HF_TOKEN") or os.environ.get("HUGGINGFACE_HUB_TOKEN")
    api = HfApi(token=token)
    api.create_repo(repo_id=config.output_hf_repo, repo_type="model", private=True, exist_ok=True)
    api.upload_folder(
        folder_path=str(dirs["assets"]),
        path_in_repo=f"model_assets/{config.model_name}",
        repo_id=config.output_hf_repo,
        repo_type="model",
        commit_message=commit_message,
    )
    if dirs["eval"].is_dir() and any(dirs["eval"].rglob("*.wav")):
        api.upload_folder(
            folder_path=str(dirs["eval"]),
            path_in_repo=f"eval/{config.model_name}",
            repo_id=config.output_hf_repo,
            repo_type="model",
            commit_message=f"{commit_message} (eval)",
        )
    if dirs["logs"].is_dir() and any(dirs["logs"].iterdir()):
        api.upload_folder(
            folder_path=str(dirs["logs"]),
            path_in_repo=f"logs/{config.model_name}",
            repo_id=config.output_hf_repo,
            repo_type="model",
            commit_message=f"{commit_message} (logs)",
        )
    return f"https://huggingface.co/{config.output_hf_repo}"


def run_unified_training(
    config: UnifiedTrainConfig,
    *,
    dataset_dir_override: Path | None = None,
    hf_token: str | None = None,
    resume: bool = True,
    upload_after: bool = False,
) -> dict[str, Any]:
    """Run single-stage unified Style-Prosody training (`SynthesizerTrnUnified`)."""
    ensure_sbv2_rp_on_path(config.sbv2_rp_root)
    from style_bert_vits2_rp.models import commons
    from style_bert_vits2_rp.models.models import (
        DurationDiscriminator,
        MultiPeriodDiscriminator,
        SynthesizerTrn,
        WavLMDiscriminator,
    )
    from style_bert_vits2_rp.nlp.symbols import SYMBOLS_V3

    dirs = config.ensure_dirs()
    ds_dir = (dataset_dir_override if dataset_dir_override is not None else dirs["dataset"]).resolve()
    cfg_json = dirs["work"] / "config.json"

    if not (ds_dir / "train.cleaned").is_file() or not cfg_json.is_file():
        prepare_l1_dataset(
            config,
            dataset_dir=ds_dir,
            hf_token=hf_token,
            skip_download=(ds_dir / "train.list").is_file(),
        )

    # Sync unified multi-anchor bank into model_assets & config.json if extracted
    uni_s2i_path = ds_dir / "unified_style2id.json"
    uni_sv_path = ds_dir / "unified_style_vectors.npy"
    if uni_s2i_path.is_file() and uni_sv_path.is_file():
        uni_s2i = json.loads(uni_s2i_path.read_text(encoding="utf-8"))
        shutil.copy2(uni_sv_path, dirs["assets"] / "style_vectors.npy")
        shutil.copy2(uni_s2i_path, dirs["assets"] / "style2id.json")
        if (ds_dir / "unified_anchor_bank.json").is_file():
            shutil.copy2(ds_dir / "unified_anchor_bank.json", dirs["assets"] / "unified_anchor_bank.json")
        if (ds_dir / "prosody_projector.npz").is_file():
            shutil.copy2(ds_dir / "prosody_projector.npz", dirs["assets"] / "prosody_projector.npz")
        rp_cfg = build_rp_v3_config_dict(
            config,
            train_list_path=str(ds_dir / "train.cleaned"),
            val_list_path=str(ds_dir / "val.cleaned"),
            style2id=uni_s2i,
            slm_model_path=config.slm_model_id,
        )
        cfg_text = json.dumps(rp_cfg, ensure_ascii=False, indent=2)
        cfg_json.write_text(cfg_text, encoding="utf-8")
        (dirs["assets"] / "config.json").write_text(cfg_text, encoding="utf-8")
    else:
        rp_cfg = json.loads(cfg_json.read_text(encoding="utf-8"))
        shutil.copy2(cfg_json, dirs["assets"] / "config.json")

    (dirs["assets"] / "unified_config.json").write_text(
        json.dumps(config.to_unified_meta_dict(), ensure_ascii=False, indent=2),
        encoding="utf-8",
    )

    spk2id: dict[str, int] = rp_cfg["data"]["spk2id"]
    random.seed(config.seed)
    np.random.seed(config.seed)
    torch.manual_seed(config.seed)
    if torch.cuda.is_available():
        torch.cuda.manual_seed_all(config.seed)
        torch.backends.cuda.matmul.allow_tf32 = True
        torch.backends.cudnn.allow_tf32 = True

    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    use_bf16 = bool(config.bf16_run and device.type == "cuda" and torch.cuda.is_bf16_supported())

    train_ds = UnifiedTextAudioDataset(ds_dir / "train.cleaned", config=config, spk2id=spk2id)
    val_ds = UnifiedTextAudioDataset(ds_dir / "val.cleaned", config=config, spk2id=spk2id)
    collate_fn = L1Collate()

    sampler = ExpressiveBucketBatchSampler(
        train_ds.approx_frames,
        train_ds.sample_weights,
        batch_size=config.batch_size,
        drop_last=len(train_ds) >= config.batch_size,
        seed=config.seed,
    )
    train_loader = DataLoader(
        train_ds,
        batch_sampler=sampler,
        num_workers=config.num_workers,
        pin_memory=(device.type == "cuda"),
        collate_fn=collate_fn,
        persistent_workers=(config.num_workers > 0),
    )
    val_loader = DataLoader(
        val_ds,
        batch_size=min(8, len(val_ds)),
        shuffle=False,
        num_workers=0,
        pin_memory=(device.type == "cuda"),
        drop_last=False,
        collate_fn=collate_fn,
    )

    m_cfg = rp_cfg["model"]
    base_g = SynthesizerTrn(
        n_vocab=len(SYMBOLS_V3),
        spec_channels=config.filter_length // 2 + 1,
        segment_size=config.segment_size // config.hop_length,
        n_speakers=len(spk2id),
        n_tones=config.n_tones,
        n_languages=config.n_languages,
        mas_noise_scale_initial=0.01,
        noise_scale_delta=2e-6,
        use_spk_conditioned_encoder=m_cfg["use_spk_conditioned_encoder"],
        use_noise_scaled_mas=m_cfg["use_noise_scaled_mas"],
        use_mel_posterior_encoder=m_cfg["use_mel_posterior_encoder"],
        use_duration_discriminator=config.use_duration_discriminator,
        use_wavlm_discriminator=config.use_wavlm_discriminator,
        inter_channels=m_cfg["inter_channels"],
        hidden_channels=m_cfg["hidden_channels"],
        filter_channels=m_cfg["filter_channels"],
        n_heads=m_cfg["n_heads"],
        n_layers=m_cfg["n_layers"],
        kernel_size=m_cfg["kernel_size"],
        p_dropout=m_cfg["p_dropout"],
        resblock=m_cfg["resblock"],
        resblock_kernel_sizes=m_cfg["resblock_kernel_sizes"],
        resblock_dilation_sizes=m_cfg["resblock_dilation_sizes"],
        upsample_rates=m_cfg["upsample_rates"],
        upsample_initial_channel=m_cfg["upsample_initial_channel"],
        upsample_kernel_sizes=m_cfg["upsample_kernel_sizes"],
        n_layers_q=m_cfg["n_layers_q"],
        use_spectral_norm=m_cfg["use_spectral_norm"],
        gin_channels=m_cfg["gin_channels"],
    )
    net_g = SynthesizerTrnUnified(
        base_g,
        prosody_dim=config.prosody_dim,
        adapter_hidden_dim=config.adapter_hidden_dim,
        pause_compress_power=config.pause_compress_power,
        token_bert_dropout=config.token_bert_dropout,
    ).to(device)

    net_d = MultiPeriodDiscriminator(use_spectral_norm=m_cfg["use_spectral_norm"]).to(device)
    net_mrd = (
        MultiResolutionDiscriminator(
            resolutions=config.mrd_resolutions,
            use_spectral_norm=m_cfg["use_spectral_norm"],
        ).to(device)
        if config.use_mrd
        else None
    )
    net_dur_disc = (
        DurationDiscriminator(
            m_cfg["hidden_channels"],
            m_cfg["hidden_channels"],
            3,
            0.1,
            gin_channels=m_cfg["gin_channels"],
        ).to(device)
        if config.use_duration_discriminator
        else None
    )
    net_wd = (
        WavLMDiscriminator(
            m_cfg["slm"]["hidden"],
            m_cfg["slm"]["nlayers"],
            m_cfg["slm"]["initial_channel"],
        ).to(device)
        if config.use_wavlm_discriminator
        else None
    )
    wavlm_loss = (
        L1WavLMLoss(
            config.slm_model_id,
            net_wd,
            model_sr=config.sample_rate,
            slm_sr=m_cfg["slm"]["sr"],
        ).to(device)
        if net_wd is not None
        else None
    )
    mel_loss_fn = MultiScaleMelLoss(sample_rate=config.sample_rate, scales=config.mel_scales).to(
        device
    )

    g_groups = build_adamw_param_groups(
        net_g,
        base_lr=config.learning_rate,
        weight_decay=config.weight_decay,
        prefix_lr_scales={
            "prior_film.": config.style_adapter_lr_scale,
            "sdp_style_cond.": config.style_adapter_lr_scale,
            "dp_style_cond.": config.style_adapter_lr_scale,
            "flow_style_adapter.": config.style_adapter_lr_scale,
            "base.enc_p.style_proj.": config.style_adapter_lr_scale,
            "base.sdp.": config.duration_lr_scale,
            "base.dp.": config.duration_lr_scale,
            "base.flow.": config.flow_lr_scale,
            "base.dec.": config.decoder_lr_scale,
            "base.enc_q.": config.decoder_lr_scale,
            "base.enc_p.": config.text_encoder_lr_scale,
        },
    )
    optim_g = _make_adamw(
        g_groups,
        betas=config.betas,
        eps=config.eps,
        device=device,
        use_fused=config.use_fused_adamw,
    )

    d_modules: list[tuple[str, nn.Module]] = [("mpd", net_d)]
    d_params = list(net_d.parameters())
    if net_mrd is not None:
        d_modules.append(("mrd", net_mrd))
        d_params.extend(net_mrd.parameters())
    optim_d = _make_adamw(
        build_adamw_param_groups(
            d_modules,
            base_lr=config.learning_rate,
            weight_decay=config.weight_decay,
            prefix_lr_scales={"mpd.": config.disc_lr_scale, "mrd.": config.mrd_lr_scale},
        ),
        betas=config.betas,
        eps=config.eps,
        device=device,
        use_fused=config.use_fused_adamw,
    )
    optim_dur = (
        _make_adamw(
            build_adamw_param_groups(
                net_dur_disc,
                base_lr=config.learning_rate * config.disc_lr_scale,
                weight_decay=config.weight_decay,
            ),
            betas=config.betas,
            eps=config.eps,
            device=device,
            use_fused=config.use_fused_adamw,
        )
        if net_dur_disc is not None
        else None
    )
    optim_wd = (
        _make_adamw(
            build_adamw_param_groups(
                net_wd,
                base_lr=config.learning_rate * config.disc_lr_scale,
                weight_decay=config.weight_decay,
            ),
            betas=config.betas,
            eps=config.eps,
            device=device,
            use_fused=config.use_fused_adamw,
        )
        if net_wd is not None
        else None
    )

    lr_fn = _make_lr_lambda(
        config.warmup_epochs,
        config.lr_decay,
        total_epochs=config.epochs,
        lr_schedule=config.lr_schedule,
        min_lr_ratio=config.min_lr_ratio,
    )
    sched_g = torch.optim.lr_scheduler.LambdaLR(optim_g, lr_lambda=lr_fn)
    sched_d = torch.optim.lr_scheduler.LambdaLR(optim_d, lr_lambda=lr_fn)
    sched_dur = torch.optim.lr_scheduler.LambdaLR(optim_dur, lr_lambda=lr_fn) if optim_dur else None
    sched_wd = torch.optim.lr_scheduler.LambdaLR(optim_wd, lr_lambda=lr_fn) if optim_wd else None

    ema = (
        GeneratorEMA(net_g, decay=config.ema_decay, start_step=config.ema_start_step)
        if config.use_ema
        else None
    )

    start_epoch = 1
    global_step = 0
    best_score = float("inf")
    best_epoch = 0

    latest_ckpt = dirs["checkpoints"] / "unified_latest.pt"
    if resume and latest_ckpt.is_file():
        print(f"[UNIFIED RESUME] Loading {latest_ckpt}", flush=True)
        ckpt = torch.load(latest_ckpt, map_location=device, weights_only=False)
        net_g.load_state_dict(ckpt["net_g"])
        net_d.load_state_dict(ckpt["net_d"])
        if net_mrd is not None and ckpt.get("net_mrd"):
            net_mrd.load_state_dict(ckpt["net_mrd"])
        if net_dur_disc is not None and ckpt.get("net_dur_disc"):
            net_dur_disc.load_state_dict(ckpt["net_dur_disc"])
        if net_wd is not None and ckpt.get("net_wd"):
            net_wd.load_state_dict(ckpt["net_wd"])
        optim_g.load_state_dict(ckpt["optim_g"])
        optim_d.load_state_dict(ckpt["optim_d"])
        if optim_dur is not None and ckpt.get("optim_dur"):
            optim_dur.load_state_dict(ckpt["optim_dur"])
        if optim_wd is not None and ckpt.get("optim_wd"):
            optim_wd.load_state_dict(ckpt["optim_wd"])
        if ckpt.get("sched_g"):
            sched_g.load_state_dict(ckpt["sched_g"])
        if ckpt.get("sched_d"):
            sched_d.load_state_dict(ckpt["sched_d"])
        if sched_dur is not None and ckpt.get("sched_dur"):
            sched_dur.load_state_dict(ckpt["sched_dur"])
        if sched_wd is not None and ckpt.get("sched_wd"):
            sched_wd.load_state_dict(ckpt["sched_wd"])
        if ema is not None and ckpt.get("ema"):
            ema.load_state_dict(ckpt["ema"])
        start_epoch = int(ckpt["epoch"]) + 1
        global_step = int(ckpt["global_step"])
        best_score = float(ckpt.get("best_score", float("inf")))
        best_epoch = int(ckpt.get("best_epoch", 0))
    else:
        pre = download_pretrained_weights(config, hf_token=hf_token)
        if pre.get("G"):
            g0_state = convert_v2_g0_to_rp_v3(
                _load_safetensors_dict(pre["G"]),
                n_speakers=len(spk2id),
                sbv2_rp_root=config.sbv2_rp_root,
            )
            _load_matching_state(net_g.base, g0_state, "G_0->v3-RP (base)")
        if pre.get("D"):
            _load_matching_state(net_d, _load_safetensors_dict(pre["D"]), "D_0(MPD)")
        if net_wd is not None and pre.get("WD"):
            _load_matching_state(net_wd, _load_safetensors_dict(pre["WD"]), "WD_0(WavLM)")
        if net_dur_disc is not None and pre.get("DUR"):
            _load_matching_state(net_dur_disc, _load_safetensors_dict(pre["DUR"]), "DUR_0")

        if config.l1_warmstart_ckpt_path is not None and config.l1_warmstart_ckpt_path.is_file():
            l1_ckpt = torch.load(config.l1_warmstart_ckpt_path, map_location="cpu", weights_only=False)
            if l1_ckpt.get("net_g"):
                _load_matching_state(net_g.base, l1_ckpt["net_g"], "L1_full->base")
            if l1_ckpt.get("net_d"):
                _load_matching_state(net_d, l1_ckpt["net_d"], "L1_full->MPD")
            if net_mrd is not None and l1_ckpt.get("net_mrd"):
                _load_matching_state(net_mrd, l1_ckpt["net_mrd"], "L1_full->MRD")
            if net_dur_disc is not None and l1_ckpt.get("net_dur_disc"):
                _load_matching_state(net_dur_disc, l1_ckpt["net_dur_disc"], "L1_full->DurDisc")
            if net_wd is not None and l1_ckpt.get("net_wd"):
                _load_matching_state(net_wd, l1_ckpt["net_wd"], "L1_full->WD")

        if config.l1_warmstart_ema_path is not None and config.l1_warmstart_ema_path.is_file():
            _load_matching_state(
                net_g.base,
                _load_safetensors_dict(config.l1_warmstart_ema_path),
                f"L1_EMA({config.l1_warmstart_ema_path.name})->base",
            )

        if config.reset_style_proj_zero:
            net_g.reset_base_style_proj_zero()
            print("[INIT] Reset base.enc_p.style_proj to zero for clean 256-D unified s_vec uptake", flush=True)

        if ema is not None:
            ema = GeneratorEMA(net_g, decay=config.ema_decay, start_step=config.ema_start_step)

    print(
        f"[UNIFIED] Device={device}, bf16={use_bf16}, epochs={config.epochs} "
        f"(stage1_freeze_text={config.freeze_text_epochs}), bs={config.batch_size}, "
        f"seg={config.segment_size}, mean_oversample={np.mean(train_ds.sample_weights):.2f}x",
        flush=True,
    )

    metrics_log_path = dirs["logs"] / "unified_train_metrics.jsonl"
    eval_history: list[dict[str, Any]] = []
    t_train_start = time.time()

    for epoch in range(start_epoch, config.epochs + 1):
        sampler.set_epoch(epoch)
        stage1 = epoch <= config.freeze_text_epochs
        _apply_stage1_freeze_policy(net_g, stage1=stage1)
        if epoch == config.freeze_text_epochs + 1 and torch.cuda.is_available():
            torch.cuda.empty_cache()

        net_g.train()
        net_d.train()
        if net_mrd is not None:
            net_mrd.train()
        if net_dur_disc is not None:
            net_dur_disc.train()
        if net_wd is not None:
            net_wd.train()

        epoch_t0 = time.time()
        epoch_mel_sum = 0.0
        epoch_kl_sum = 0.0
        epoch_dur_sum = 0.0
        epoch_batches = 0

        for batch in train_loader:
            if net_g.use_noise_scaled_mas:
                cur_mas = net_g.mas_noise_scale_initial - net_g.noise_scale_delta * global_step
                net_g.current_mas_noise_scale = max(float(cur_mas), 0.0)

            (
                x,
                x_lengths,
                spec,
                spec_lengths,
                y,
                _y_lengths,
                speakers,
                tone,
                language,
                bert,
                style_vec,
            ) = [t.to(device, non_blocking=True) for t in batch]

            style_drop_mask = (
                torch.rand(x.size(0), device=device) < config.style_cond_dropout
                if config.style_cond_dropout > 0.0
                else None
            )

            with torch.amp.autocast(device_type=device.type, dtype=torch.bfloat16, enabled=use_bf16):
                (
                    y_hat,
                    l_length,
                    _attn,
                    ids_slice,
                    x_mask,
                    z_mask,
                    (_z, z_p, m_p, logs_p, _m_q, logs_q),
                    (hidden_x, logw, logw_),
                    g_spk,
                ) = net_g(
                    x,
                    x_lengths,
                    spec,
                    spec_lengths,
                    speakers,
                    tone,
                    language,
                    bert,
                    style_vec,
                    style_drop_mask=style_drop_mask,
                )
                y_slice = commons.slice_segments(
                    y, ids_slice * config.hop_length, config.segment_size
                )

            loss_mpd_d_val = 0.0
            loss_mrd_d_val = 0.0
            loss_dur_d_val = 0.0
            loss_wd_val = 0.0
            grad_norm_d = 0.0

            if not stage1:
                with torch.amp.autocast(device_type=device.type, dtype=torch.bfloat16, enabled=use_bf16):
                    y_d_r, y_d_g, _, _ = net_d(y_slice, y_hat.detach())
                    loss_mpd_d, _, _ = discriminator_loss(y_d_r, y_d_g)
                    loss_mrd_d = torch.zeros((), device=device, dtype=torch.float32)
                    if net_mrd is not None:
                        m_r, m_g, _, _ = net_mrd(y_slice, y_hat.detach())
                        loss_mrd_d, _, _ = discriminator_loss(m_r, m_g)
                    loss_disc_all = loss_mpd_d + loss_mrd_d

                optim_d.zero_grad(set_to_none=True)
                loss_disc_all.backward()
                grad_norm_d = float(torch.nn.utils.clip_grad_norm_(d_params, config.grad_clip_d).item())
                optim_d.step()
                loss_mpd_d_val = float(loss_mpd_d.detach().item())
                loss_mrd_d_val = float(loss_mrd_d.detach().item())

                if wavlm_loss is not None and optim_wd is not None:
                    loss_slm_d = wavlm_loss.discriminator(y_slice.squeeze(1), y_hat.squeeze(1))
                    optim_wd.zero_grad(set_to_none=True)
                    loss_slm_d.backward()
                    torch.nn.utils.clip_grad_norm_(net_wd.parameters(), config.grad_clip_d)
                    optim_wd.step()
                    loss_wd_val = float(loss_slm_d.detach().item())

            if net_dur_disc is not None and optim_dur is not None:
                with torch.amp.autocast(device_type=device.type, dtype=torch.bfloat16, enabled=use_bf16):
                    y_dur_r, y_dur_g = net_dur_disc(
                        hidden_x.detach(),
                        x_mask.detach(),
                        logw_.detach(),
                        logw.detach(),
                        g_spk.detach(),
                    )
                    loss_dur_d = masked_duration_disc_loss(y_dur_r, y_dur_g, x_mask.detach())
                optim_dur.zero_grad(set_to_none=True)
                loss_dur_d.backward()
                torch.nn.utils.clip_grad_norm_(net_dur_disc.parameters(), config.grad_clip_d)
                optim_dur.step()
                loss_dur_d_val = float(loss_dur_d.detach().item())

            mrd_w = warmup_weight(global_step, config.mrd_warmup_steps)
            dur_w = warmup_weight(global_step, config.dur_warmup_steps)

            loss_mel_raw, per_scale_mel = mel_loss_fn(y_slice, y_hat)
            loss_kl = kl_loss(z_p, logs_q, m_p, logs_p, z_mask) * config.c_kl
            loss_dur = torch.sum(l_length.float())

            # Prior-Through-Vocoder & Contrastive Latent Emotion Supervision (active non-dropped rows)
            prior_w = warmup_weight(global_step, config.prior_loss_warmup_steps)
            need_prior = prior_w > 0.0 and (
                config.c_kl_contrast > 0.0
                or config.c_z_prior > 0.0
                or config.c_z_contrast > 0.0
                or config.c_mel_prior > 0.0
                or config.c_wavlm_prior > 0.0
            )
            loss_kl_contrast = torch.zeros((), device=device, dtype=torch.float32)
            loss_z_prior = torch.zeros((), device=device, dtype=torch.float32)
            loss_z_contrast = torch.zeros((), device=device, dtype=torch.float32)
            loss_mel_prior = torch.zeros((), device=device, dtype=torch.float32)
            loss_wavlm_prior = torch.zeros((), device=device, dtype=torch.float32)

            if need_prior:
                keep_mask = (
                    ~style_drop_mask
                    if style_drop_mask is not None
                    else torch.ones(x.size(0), device=device, dtype=torch.bool)
                )
                if bool(torch.any(keep_mask)):
                    need_inv_prior = (
                        config.c_z_prior > 0.0
                        or config.c_z_contrast > 0.0
                        or config.c_mel_prior > 0.0
                        or config.c_wavlm_prior > 0.0
                    )
                    if config.c_kl_contrast > 0.0 and int(keep_mask.sum().item()) >= 2:
                        s_eff_active = net_g.prepare_s_eff(style_vec[keep_mask], emotion_intensity=1.0)
                        kl_true_ex = _per_example_kl(
                            z_p[keep_mask],
                            logs_q[keep_mask],
                            m_p[keep_mask],
                            logs_p[keep_mask],
                            z_mask[keep_mask],
                        )
                        was_train = net_g.training
                        net_g.eval()
                        try:
                            with torch.no_grad():
                                s_shuf = torch.roll(s_eff_active, shifts=1, dims=0)
                                with torch.amp.autocast(
                                    device_type=device.type, dtype=torch.bfloat16, enabled=use_bf16
                                ):
                                    _, m_p_s, logs_p_s, _ = net_g.encode_text_styled(
                                        x[keep_mask],
                                        x_lengths[keep_mask],
                                        tone[keep_mask],
                                        language[keep_mask],
                                        bert[keep_mask],
                                        s_shuf,
                                        g_spk[keep_mask].detach(),
                                        pre_fused_192=False,
                                    )
                                    attn_k = _attn[keep_mask].detach().squeeze(1)
                                    m_p_s_exp = torch.matmul(attn_k, m_p_s.transpose(1, 2)).transpose(1, 2)
                                    logs_p_s_exp = torch.matmul(attn_k, logs_p_s.transpose(1, 2)).transpose(1, 2)
                                    g_flow_s = net_g.compute_g_flow(g_spk[keep_mask].detach(), s_shuf)
                                    z_p_s = net_g.base.flow(
                                        _z[keep_mask].detach(),
                                        z_mask[keep_mask],
                                        g=g_flow_s,
                                    )
                                kl_shuf_ex = _per_example_kl(
                                    z_p_s,
                                    logs_q[keep_mask].detach(),
                                    m_p_s_exp,
                                    logs_p_s_exp,
                                    z_mask[keep_mask],
                                )
                        finally:
                            net_g.train(was_train)
                        loss_kl_contrast = torch.nn.functional.relu(
                            float(config.kl_contrast_margin) + kl_true_ex - kl_shuf_ex.detach()
                        ).mean()

                    if need_inv_prior:
                        with torch.amp.autocast(device_type=device.type, dtype=torch.bfloat16, enabled=use_bf16):
                            s_eff_active = net_g.prepare_s_eff(style_vec[keep_mask], emotion_intensity=1.0)
                            z_prior = net_g.sample_prior_latent_aligned(
                                m_p[keep_mask],
                                logs_p[keep_mask],
                                z_mask[keep_mask],
                                g_spk[keep_mask].detach(),
                                s_eff_active,
                                noise_scale=config.prior_train_noise_scale,
                            )
                        z_det = _z[keep_mask].detach().float()
                        zm_k = z_mask[keep_mask].float()
                        z_denom = (zm_k.sum(dim=[1, 2]) * float(z_det.size(1))).clamp_min(1.0)
                        l1_true_ex = torch.abs(z_prior.float() - z_det).sum(dim=[1, 2]) / z_denom
                        loss_z_prior = l1_true_ex.mean()

                        if config.c_z_contrast > 0.0 and s_eff_active.size(0) >= 2:
                            with torch.no_grad():
                                s_shuf = torch.roll(s_eff_active, shifts=1, dims=0)
                                with torch.amp.autocast(
                                    device_type=device.type, dtype=torch.bfloat16, enabled=use_bf16
                                ):
                                    z_prior_shuf = net_g.sample_prior_latent_aligned(
                                        m_p[keep_mask].detach(),
                                        logs_p[keep_mask].detach(),
                                        z_mask[keep_mask],
                                        g_spk[keep_mask].detach(),
                                        s_shuf,
                                        noise_scale=config.prior_train_noise_scale,
                                    )
                                l1_shuf_ex = (
                                    torch.abs(z_prior_shuf.float() - z_det).sum(dim=[1, 2]) / z_denom
                                )
                            loss_z_contrast = torch.nn.functional.relu(
                                float(config.contrast_margin) + l1_true_ex - l1_shuf_ex.detach()
                            ).mean()

                        if config.c_mel_prior > 0.0 or (config.c_wavlm_prior > 0.0 and wavlm_loss is not None):
                            z_prior_sl = commons.slice_segments(
                                z_prior, ids_slice[keep_mask], config.segment_size // config.hop_length
                            )
                            prev_dec_grads = [p.requires_grad for p in net_g.base.dec.parameters()]
                            for p in net_g.base.dec.parameters():
                                p.requires_grad_(False)
                            try:
                                with torch.amp.autocast(
                                    device_type=device.type, dtype=torch.bfloat16, enabled=use_bf16
                                ):
                                    dec_dtype = next(net_g.base.dec.parameters()).dtype
                                    o_prior = net_g.base.dec(
                                        z_prior_sl.to(dec_dtype),
                                        g=g_spk[keep_mask].detach().to(dec_dtype),
                                    )
                            finally:
                                for p, prev in zip(net_g.base.dec.parameters(), prev_dec_grads, strict=True):
                                    p.requires_grad_(prev)

                            y_slice_k = y_slice[keep_mask]
                            if config.c_mel_prior > 0.0:
                                loss_mel_prior, _ = mel_loss_fn(y_slice_k, o_prior)
                            if config.c_wavlm_prior > 0.0 and wavlm_loss is not None:
                                loss_wavlm_prior = wavlm_loss.feature_matching_only(
                                    y_slice_k.squeeze(1), o_prior.squeeze(1)
                                )

            loss_prior_total = prior_w * (
                config.c_kl_contrast * loss_kl_contrast
                + config.c_z_prior * loss_z_prior
                + config.c_z_contrast * loss_z_contrast
                + config.c_mel_prior * loss_mel_prior
                + config.c_wavlm_prior * loss_wavlm_prior
            )

            loss_dur_gen = torch.zeros((), device=device, dtype=torch.float32)
            if net_dur_disc is not None:
                with torch.amp.autocast(device_type=device.type, dtype=torch.bfloat16, enabled=use_bf16):
                    _, y_dur_g = net_dur_disc(hidden_x, x_mask, logw_, logw, g_spk)
                    loss_dur_gen = masked_duration_gen_loss(y_dur_g, x_mask)

            if stage1:
                # In Stage 1 (`enc_p.emb`/`enc_q`/`dec` frozen), optimize prior KL, duration, and prior acoustic emotion losses
                loss_gen_all = loss_kl + loss_dur + dur_w * config.c_dur_adv * loss_dur_gen + loss_prior_total
                loss_lm_fm = torch.zeros((), device=device, dtype=torch.float32)
            else:
                with torch.amp.autocast(device_type=device.type, dtype=torch.bfloat16, enabled=use_bf16):
                    _y_d_r, y_d_g, fmap_r, fmap_g = net_d(y_slice, y_hat)
                    loss_mpd_gen, _ = generator_loss(y_d_g)
                    loss_mpd_fm = feature_matching_loss(fmap_r, fmap_g)

                    loss_mrd_gen = torch.zeros((), device=device, dtype=torch.float32)
                    loss_mrd_fm = torch.zeros((), device=device, dtype=torch.float32)
                    if net_mrd is not None:
                        _m_r, m_g, mfmap_r, mfmap_g = net_mrd(y_slice, y_hat)
                        loss_mrd_gen, _ = generator_loss(m_g)
                        loss_mrd_fm = feature_matching_loss(mfmap_r, mfmap_g)

                loss_lm_fm = torch.zeros((), device=device, dtype=torch.float32)
                loss_lm_gen = torch.zeros((), device=device, dtype=torch.float32)
                if wavlm_loss is not None:
                    loss_lm_fm, loss_lm_gen = wavlm_loss.generator_and_fm(
                        y_slice.squeeze(1), y_hat.squeeze(1)
                    )

                loss_gen_all = (
                    loss_mpd_gen
                    + loss_mpd_fm
                    + loss_mel_raw * config.c_mel
                    + loss_dur
                    + loss_kl
                    + mrd_w * (config.c_mrd_adv * loss_mrd_gen + config.c_mrd_fm * loss_mrd_fm)
                    + dur_w * config.c_dur_adv * loss_dur_gen
                    + config.c_wavlm_fm * loss_lm_fm
                    + config.c_wavlm_adv * loss_lm_gen
                    + loss_prior_total
                )

            optim_g.zero_grad(set_to_none=True)
            loss_gen_all.backward()
            trainable_g = [p for p in net_g.parameters() if p.requires_grad]
            grad_norm_g = float(torch.nn.utils.clip_grad_norm_(trainable_g, config.grad_clip_g).item())
            optim_g.step()

            global_step += 1
            ema_decay_eff = ema.update(net_g, global_step) if ema is not None else 0.0
            epoch_mel_sum += float(loss_mel_raw.detach().item())
            epoch_kl_sum += float(loss_kl.detach().item())
            epoch_dur_sum += float(loss_dur.detach().item())
            epoch_batches += 1

            if global_step % config.log_interval == 0 or global_step == 1:
                rec = {
                    "epoch": epoch,
                    "stage": 1 if stage1 else 2,
                    "step": global_step,
                    "lr_max": round(max(float(pg["lr"]) for pg in optim_g.param_groups), 7),
                    "loss_mel_raw": round(float(loss_mel_raw.detach().item()), 4),
                    "loss_mel_prior": round(float(loss_mel_prior.detach().item()), 4),
                    "loss_kl_contrast": round(float(loss_kl_contrast.detach().item()), 4),
                    "loss_z_prior": round(float(loss_z_prior.detach().item()), 4),
                    "loss_z_contrast": round(float(loss_z_contrast.detach().item()), 4),
                    "loss_kl": round(float(loss_kl.detach().item()), 4),
                    "loss_dur": round(float(loss_dur.detach().item()), 4),
                    "loss_mpd_d": round(loss_mpd_d_val, 4),
                    "loss_mrd_d": round(loss_mrd_d_val, 4),
                    "loss_dur_d": round(loss_dur_d_val, 4),
                    "loss_wd_d": round(loss_wd_val, 4),
                    "loss_lm_fm": round(float(loss_lm_fm.detach().item()), 4),
                    "grad_g": round(grad_norm_g, 2),
                    "grad_d": round(grad_norm_d, 2),
                    "style_proj_norm": round(float(net_g.base.enc_p.style_proj.weight.detach().norm().item()), 4),
                    "film_norm": round(float(net_g.prior_film.fc2.weight.detach().norm().item()), 4),
                    "sdp_cond_norm": round(float(net_g.sdp_style_cond.fc2.weight.detach().norm().item()), 4),
                    "dp_cond_norm": round(float(net_g.dp_style_cond.fc2.weight.detach().norm().item()), 4),
                    "flow_cond_norm": round(float(net_g.flow_style_adapter.fc2.weight.detach().norm().item()), 4),
                    "ema_decay": round(ema_decay_eff, 5),
                    **{k: round(v, 4) for k, v in per_scale_mel.items()},
                }
                with metrics_log_path.open("a", encoding="utf-8") as log_f:
                    log_f.write(json.dumps(rec) + "\n")
                print(
                    f"[UNI-S{rec['stage']} E{epoch:03d} S{global_step:05d}] "
                    f"mel={rec['loss_mel_raw']:.4f} pmel={rec['loss_mel_prior']:.4f} "
                    f"klc={rec['loss_kl_contrast']:.4f} zp={rec['loss_z_prior']:.4f} zc={rec['loss_z_contrast']:.4f} "
                    f"kl={rec['loss_kl']:.3f} dur={rec['loss_dur']:.3f} "
                    f"sproj={rec['style_proj_norm']:.3f} film={rec['film_norm']:.3f} "
                    f"sdp_c={rec['sdp_cond_norm']:.3f} dp_c={rec['dp_cond_norm']:.3f} "
                    f"flow_c={rec['flow_cond_norm']:.3f} grad_g={rec['grad_g']:.1f}",
                    flush=True,
                )

        sched_g.step()
        if not stage1:
            sched_d.step()
            if sched_wd is not None:
                sched_wd.step()
        if sched_dur is not None:
            sched_dur.step()

        epoch_sec = time.time() - epoch_t0
        denom = max(1, epoch_batches)
        if epoch % 5 == 0 or epoch == 1 or epoch == config.freeze_text_epochs or epoch == config.epochs:
            print(
                f"=== Unified Epoch {epoch}/{config.epochs} (stage={'1-align' if stage1 else '2-joint'}) "
                f"done in {epoch_sec:.1f}s (mel={epoch_mel_sum/denom:.4f}, kl={epoch_kl_sum/denom:.3f}, "
                f"dur={epoch_dur_sum/denom:.3f}, step={global_step}) ===",
                flush=True,
            )

        is_eval_epoch = (
            epoch == config.freeze_text_epochs
            or epoch % config.eval_every_epochs == 0
            or epoch == config.epochs
        )
        if is_eval_epoch:
            raw_val = evaluate_unified_validation(
                net_g,
                val_loader,
                mel_loss_fn,
                device=device,
                hop_length=config.hop_length,
                segment_size=config.segment_size,
                eval_seed=config.val_eval_seed,
            )
            if ema is not None:
                with ema.apply_to(net_g):
                    ema_val = evaluate_unified_validation(
                        net_g,
                        val_loader,
                        mel_loss_fn,
                        device=device,
                        hop_length=config.hop_length,
                        segment_size=config.segment_size,
                        eval_seed=config.val_eval_seed,
                    )
                infer_name = f"{config.model_name}_e{epoch}_s{global_step}_ema.safetensors"
                infer_path = dirs["assets"] / infer_name
                ema.save_safetensors(infer_path, iteration=epoch, for_infer=True)
            else:
                ema_val = raw_val
                from safetensors.torch import save_file

                infer_name = f"{config.model_name}_e{epoch}_s{global_step}.safetensors"
                infer_path = dirs["assets"] / infer_name
                st = {
                    k: v.detach().cpu().contiguous()
                    for k, v in net_g.state_dict().items()
                    if not k.startswith("base.enc_q.")
                }
                st["iteration"] = torch.LongTensor([epoch])
                save_file(st, str(infer_path))

            if config.c_mel_prior > 0.0:
                cur_score = (
                    0.55 * ema_val["val_mel_ref"]
                    + 0.45 * ema_val["val_prior_mel_ref"]
                    + 0.015 * ema_val["val_kl_ref"]
                    - 0.25 * ema_val["prior_mel_gain"]
                )
            else:
                cur_score = (
                    ema_val["val_mel_ref"]
                    + 0.02 * ema_val["val_kl_ref"]
                    - 0.12 * ema_val["prosody_kl_gain"]
                    - 0.5 * ema_val["prosody_dur_gain"]
                )
            min_best_ep = max(config.freeze_text_epochs + 1, config.effective_min_best_epoch())
            best_eligible = (epoch >= min_best_ep) or (epoch == config.epochs and best_epoch == 0)
            is_best = best_eligible and (cur_score < best_score)
            if is_best:
                best_score = cur_score
                best_epoch = epoch
                shutil.copy2(infer_path, dirs["assets"] / f"{config.model_name}_best_ema.safetensors")

            eval_rec = {
                "epoch": epoch,
                "step": global_step,
                "raw": raw_val,
                "ema": ema_val,
                "score": round(cur_score, 5),
                "best_eligible": best_eligible,
                "is_best": is_best,
                "safetensors": infer_name,
            }
            eval_history.append(eval_rec)
            print(
                f"[UNI EVAL E{epoch:03d}] mel_ref={ema_val['val_mel_ref']:.5f} "
                f"pmel_ref={ema_val['val_prior_mel_ref']:.5f} "
                f"pmel_gain={ema_val['prior_mel_gain']:+.4f} "
                f"kl_gain={ema_val['prosody_kl_gain']:+.4f} "
                f"dur_gain={ema_val['prosody_dur_gain']:+.4f} "
                f"eligible={best_eligible} best={is_best} -> {infer_name}",
                flush=True,
            )

            torch.save(
                {
                    "epoch": epoch,
                    "global_step": global_step,
                    "best_score": best_score,
                    "best_epoch": best_epoch,
                    "net_g": net_g.state_dict(),
                    "net_d": net_d.state_dict(),
                    "net_mrd": net_mrd.state_dict() if net_mrd is not None else None,
                    "net_dur_disc": net_dur_disc.state_dict() if net_dur_disc is not None else None,
                    "net_wd": net_wd.state_dict() if net_wd is not None else None,
                    "optim_g": optim_g.state_dict(),
                    "optim_d": optim_d.state_dict(),
                    "optim_dur": optim_dur.state_dict() if optim_dur is not None else None,
                    "optim_wd": optim_wd.state_dict() if optim_wd is not None else None,
                    "sched_g": sched_g.state_dict(),
                    "sched_d": sched_d.state_dict(),
                    "sched_dur": sched_dur.state_dict() if sched_dur is not None else None,
                    "sched_wd": sched_wd.state_dict() if sched_wd is not None else None,
                    "ema": ema.state_dict() if ema is not None else None,
                },
                latest_ckpt,
            )

            if config.keep_ckpts > 0:
                periodic = sorted(
                    [
                        p
                        for p in dirs["assets"].glob(f"{config.model_name}_e*_s*.safetensors")
                        if p.is_file()
                    ],
                    key=lambda p: p.stat().st_mtime,
                )
                for old_p in periodic[: -config.keep_ckpts]:
                    old_p.unlink(missing_ok=True)

            gc.collect()
            if torch.cuda.is_available():
                torch.cuda.empty_cache()

    total_sec = time.time() - t_train_start
    summary: dict[str, Any] = {
        "model_name": config.model_name,
        "epochs_completed": config.epochs,
        "global_step": global_step,
        "elapsed_sec": round(total_sec, 1),
        "best_epoch": best_epoch,
        "best_score": round(best_score, 5),
        "eval_history": eval_history,
        "config": config.to_unified_meta_dict(),
    }
    (dirs["logs"] / "unified_training_summary.json").write_text(
        json.dumps(summary, ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    if upload_after:
        summary["hf_repo_url"] = upload_unified_artifacts_to_hf(config, hf_token=hf_token)
    return summary
