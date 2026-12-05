#!/usr/bin/env python3
"""Phase 2 (L1) Trainer for Style-Bert-VITS2-RP v4 (100% 3.0.0-RP-JP-Extra compatible).

Upgrades over upstream train_ms_jp_extra.py:
  1. 44.1 kHz Multi-Resolution STFT Discriminator (MRD) alongside MPD + 16 kHz WavLM.
  2. FP32 Multi-Scale Log-Mel Reconstruction Loss across n_fft in {512, 1024, 2048}.
  3. Masked DurationDiscriminator + fixed unconditional WavLM generator supervision.
  4. Native bf16 autocast without GradScaler + FP32 Generator EMA export.
  5. Periodic held-out eval_30 synthesis & validation multi-scale Mel L1 tracking.
"""

from __future__ import annotations

import argparse
import gc
import inspect
import json
import math
import os
import random
import time
from pathlib import Path
from typing import Any

import numpy as np
import soundfile as sf
import torch
from safetensors import safe_open
from torch import nn
from torch.nn import functional as F
from torch.utils.data import BatchSampler, DataLoader, Dataset

from .config import Phase2L1Config
from .discriminators import MultiResolutionDiscriminator
from .ema import GeneratorEMA
from .eval_l1 import evaluate_validation_mel, synthesize_eval30
from .losses_l1 import (
    MultiScaleMelLoss,
    discriminator_loss,
    feature_matching_loss,
    generator_loss,
    kl_loss,
    masked_duration_disc_loss,
    masked_duration_gen_loss,
    warmup_weight,
)
from .prepare_dataset import (
    convert_v2_g0_to_rp_v3,
    download_pretrained_weights,
    ensure_sbv2_rp_on_path,
    prepare_l1_dataset,
)


def compute_linear_spectrogram(
    wav_mono: torch.Tensor,
    *,
    n_fft: int = 2048,
    hop_length: int = 512,
    win_length: int = 2048,
) -> torch.Tensor:
    """Compute SBV2-compatible linear magnitude spectrogram [F, T] in FP32."""
    x = wav_mono.float()
    if x.dim() == 1:
        x = x.unsqueeze(0)
    pad_len = (n_fft - hop_length) // 2
    x = F.pad(x.unsqueeze(1), (pad_len, pad_len), mode="reflect").squeeze(1)
    window = torch.hann_window(win_length, device=x.device, dtype=torch.float32)
    spec = torch.stft(
        x,
        n_fft=n_fft,
        hop_length=hop_length,
        win_length=win_length,
        window=window,
        center=False,
        normalized=False,
        onesided=True,
        return_complex=True,
    )
    mag = torch.sqrt(spec.real.pow(2) + spec.imag.pow(2) + 1e-6)
    return mag.squeeze(0)


class L1TextAudioDataset(Dataset):
    """Leak-free JP-Extra dataset with blank_tone_id=2 and cached linear spectrograms."""

    def __init__(
        self,
        cleaned_list_path: Path,
        *,
        config: Phase2L1Config,
        spk2id: dict[str, int],
        cache_spec: bool = True,
    ) -> None:
        self.config = config
        self.spk2id = spk2id
        self.cache_spec = cache_spec
        self.items: list[tuple[Path, str, str, list[str], list[int]]] = []
        self.approx_frames: list[int] = []

        for line in cleaned_list_path.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line:
                continue
            wav_s, spk, lang, _norm_text, phones_s, tones_s, _w2p_s = line.split("|")
            wav_p = Path(wav_s)
            if not wav_p.is_file():
                continue
            try:
                frames = int(sf.info(str(wav_p)).frames) // max(1, config.hop_length)
            except Exception:
                frames = max(1, len(phones_s.split(" ")) * 4)
            self.items.append(
                (
                    wav_p,
                    spk,
                    lang,
                    phones_s.split(" "),
                    [int(t) for t in tones_s.split(" ")],
                )
            )
            self.approx_frames.append(frames)

        if not self.items:
            raise RuntimeError(f"No valid items loaded from {cleaned_list_path}")

    def __len__(self) -> int:
        return len(self.items)

    def _load_audio_and_spec(self, wav_path: Path) -> tuple[torch.Tensor, torch.Tensor]:
        audio_np, sr = sf.read(str(wav_path), dtype="float32", always_2d=False)
        if sr != self.config.sample_rate:
            raise ValueError(f"{wav_path}: sr={sr} != {self.config.sample_rate}")
        if audio_np.ndim > 1:
            audio_np = audio_np.mean(axis=1)
        wav = torch.from_numpy(np.ascontiguousarray(audio_np, dtype=np.float32)).unsqueeze(0)

        # Ensure minimum length >= segment_size + hop_length so rand_slice_segments never underflows
        min_frames = self.config.segment_size // self.config.hop_length + 1
        min_samples = min_frames * self.config.hop_length
        if wav.size(1) < min_samples:
            wav = F.pad(wav, (0, min_samples - wav.size(1)), mode="constant", value=0.0)

        spec_path = Path(str(wav_path).replace(".WAV", ".wav").replace(".wav", ".spec.pt"))
        spec: torch.Tensor | None = None
        if self.cache_spec and spec_path.is_file():
            try:
                loaded = torch.load(spec_path, map_location="cpu", weights_only=True)
                if (
                    loaded.dim() == 2
                    and loaded.size(0) == self.config.filter_length // 2 + 1
                    and loaded.size(1) >= min_frames
                ):
                    spec = loaded.float()
            except Exception:
                spec = None

        if spec is None:
            spec = compute_linear_spectrogram(
                wav,
                n_fft=self.config.filter_length,
                hop_length=self.config.hop_length,
                win_length=self.config.win_length,
            )
            if self.cache_spec:
                # Break any source hardlink before writing updated spectrogram cache
                spec_path.unlink(missing_ok=True)
                torch.save(spec, spec_path)

        # Align wav & spec length to exact integer multiple of hop_length (>= min_frames)
        max_frames = min(spec.size(1), wav.size(1) // self.config.hop_length)
        if max_frames < min_frames:
            pad_f = min_frames - spec.size(1)
            if pad_f > 0:
                spec = F.pad(spec, (0, pad_f), mode="constant", value=0.0)
            target_s = min_frames * self.config.hop_length
            if wav.size(1) < target_s:
                wav = F.pad(wav, (0, target_s - wav.size(1)), mode="constant", value=0.0)
            max_frames = min(spec.size(1), wav.size(1) // self.config.hop_length)
        spec = spec[:, :max_frames]
        wav = wav[:, : max_frames * self.config.hop_length]
        return spec, wav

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
        style_vec = torch.from_numpy(np.load(f"{wav_path}.npy").astype(np.float32).reshape(-1))

        return (
            torch.LongTensor(phone_ids),
            spec,
            wav,
            sid,
            torch.LongTensor(tone_ids),
            torch.LongTensor(lang_ids),
            bert,
            style_vec,
        )


class L1Collate:
    """Zero-pad variable-length JP-Extra training batches."""

    def __call__(self, batch: list[tuple[torch.Tensor, ...]]) -> tuple[torch.Tensor, ...]:
        _, ids_sorted = torch.sort(
            torch.LongTensor([item[1].size(1) for item in batch]),
            dim=0,
            descending=True,
        )
        bsz = len(batch)
        max_text = max(item[0].size(0) for item in batch)
        max_spec = max(item[1].size(1) for item in batch)
        max_wav = max(item[2].size(1) for item in batch)
        spec_bins = batch[0][1].size(0)

        x_pad = torch.zeros(bsz, max_text, dtype=torch.long)
        tone_pad = torch.zeros(bsz, max_text, dtype=torch.long)
        lang_pad = torch.zeros(bsz, max_text, dtype=torch.long)
        bert_pad = torch.zeros(bsz, 1024, max_text, dtype=torch.float32)
        spec_pad = torch.zeros(bsz, spec_bins, max_spec, dtype=torch.float32)
        wav_pad = torch.zeros(bsz, 1, max_wav, dtype=torch.float32)
        style_pad = torch.zeros(bsz, 256, dtype=torch.float32)

        x_lens = torch.zeros(bsz, dtype=torch.long)
        spec_lens = torch.zeros(bsz, dtype=torch.long)
        wav_lens = torch.zeros(bsz, dtype=torch.long)
        sids = torch.zeros(bsz, dtype=torch.long)

        for i, idx in enumerate(ids_sorted.tolist()):
            phone, spec, wav, sid, tone, lang, bert, style_vec = batch[idx]
            t_len = phone.size(0)
            s_len = spec.size(1)
            w_len = wav.size(1)
            x_pad[i, :t_len] = phone
            tone_pad[i, :t_len] = tone
            lang_pad[i, :t_len] = lang
            bert_pad[i, :, :t_len] = bert
            spec_pad[i, :, :s_len] = spec
            wav_pad[i, :, :w_len] = wav
            style_pad[i] = style_vec
            x_lens[i] = t_len
            spec_lens[i] = s_len
            wav_lens[i] = w_len
            sids[i] = sid.squeeze()

        return (
            x_pad,
            x_lens,
            spec_pad,
            spec_lens,
            wav_pad,
            wav_lens,
            sids,
            tone_pad,
            lang_pad,
            bert_pad,
            style_pad,
        )


class L1WavLMLoss(nn.Module):
    """FP32 WavLM perceptual feature matching + adversarial discriminator wrapper."""

    def __init__(
        self,
        model_id: str,
        wd: nn.Module,
        model_sr: int = 44100,
        slm_sr: int = 16000,
    ) -> None:
        super().__init__()
        import torchaudio
        from transformers import AutoModel

        self.wavlm = AutoModel.from_pretrained(model_id)
        self.wavlm.eval()
        for param in self.wavlm.parameters():
            param.requires_grad = False
        self.wd = wd
        self.resample = torchaudio.transforms.Resample(model_sr, slm_sr)

    def _hidden_states(self, wav_fp32: torch.Tensor) -> tuple[torch.Tensor, ...]:
        wav_16 = self.resample(wav_fp32)
        return self.wavlm(input_values=wav_16, output_hidden_states=True).hidden_states

    @staticmethod
    def _stack_states(states: tuple[torch.Tensor, ...]) -> torch.Tensor:
        return torch.stack(states, dim=1).transpose(-1, -2).flatten(start_dim=1, end_dim=2)

    def discriminator(self, y: torch.Tensor, y_hat: torch.Tensor) -> torch.Tensor:
        with torch.amp.autocast(device_type=y.device.type, enabled=False):
            with torch.no_grad():
                r_emb = self._stack_states(self._hidden_states(y.detach().float()))
                g_emb = self._stack_states(self._hidden_states(y_hat.detach().float()))
            y_d_r = self.wd(r_emb)
            y_d_g = self.wd(g_emb)
            r_loss = torch.mean((1.0 - y_d_r.float()) ** 2)
            g_loss = torch.mean(y_d_g.float() ** 2)
            return r_loss + g_loss

    def generator_and_fm(self, y: torch.Tensor, y_hat: torch.Tensor) -> tuple[torch.Tensor, torch.Tensor]:
        with torch.amp.autocast(device_type=y.device.type, enabled=False):
            with torch.no_grad():
                r_states = self._hidden_states(y.detach().float())
            g_states = self._hidden_states(y_hat.float())

            fm_loss = torch.zeros((), device=y.device, dtype=torch.float32)
            for er, eg in zip(r_states, g_states, strict=True):
                fm_loss = fm_loss + torch.mean(torch.abs(er.detach() - eg))

            g_emb = self._stack_states(g_states)
            y_d_g = self.wd(g_emb)
            adv_loss = torch.mean((1.0 - y_d_g.float()) ** 2)
            return fm_loss, adv_loss

    def feature_matching_only(self, y: torch.Tensor, y_hat: torch.Tensor) -> torch.Tensor:
        """Compute perceptual multi-layer WavLM L1 feature matching loss without discriminator pass."""
        with torch.amp.autocast(device_type=y.device.type, enabled=False):
            with torch.no_grad():
                r_states = self._hidden_states(y.detach().float())
            g_states = self._hidden_states(y_hat.float())
            fm_loss = torch.zeros((), device=y.device, dtype=torch.float32)
            for er, eg in zip(r_states, g_states, strict=True):
                fm_loss = fm_loss + torch.mean(torch.abs(er.detach() - eg))
            return fm_loss


def _load_safetensors_dict(path: Path) -> dict[str, torch.Tensor]:
    tensors: dict[str, torch.Tensor] = {}
    with safe_open(str(path), framework="pt", device="cpu") as handle:
        for key in handle.keys():  # noqa: SIM118
            if key == "iteration":
                continue
            tensors[key] = handle.get_tensor(key)
    return tensors


def _load_matching_state(module: nn.Module, state: dict[str, torch.Tensor], label: str) -> tuple[int, int]:
    """Load tensors whose key and exact shape match `module`."""
    cur = module.state_dict()
    matched = {
        k: v for k, v in state.items() if k in cur and tuple(v.shape) == tuple(cur[k].shape)
    }
    res = module.load_state_dict(matched, strict=False)
    print(
        f"[INIT] {label}: loaded {len(matched)}/{len(cur)} tensors "
        f"(missing={len(res.missing_keys)}, skipped_src={len(state) - len(matched)})",
        flush=True,
    )
    return len(matched), len(cur)


class LengthBucketBatchSampler(BatchSampler):
    """Group similar-length utterances with per-epoch jitter to minimize padding waste."""

    def __init__(
        self,
        lengths: list[int],
        *,
        batch_size: int,
        drop_last: bool = True,
        jitter: float = 0.15,
        seed: int = 42,
    ) -> None:
        if batch_size <= 0:
            raise ValueError(f"batch_size must be positive, got {batch_size}")
        self.lengths = [max(1, int(v)) for v in lengths]
        self.batch_size = int(batch_size)
        self.drop_last = bool(drop_last) and len(self.lengths) >= self.batch_size
        self.jitter = float(max(0.0, jitter))
        self.seed = int(seed)
        self._epoch = 0

    def set_epoch(self, epoch: int) -> None:
        self._epoch = int(epoch)

    def __len__(self) -> int:
        n = len(self.lengths)
        if self.drop_last:
            return n // self.batch_size
        return (n + self.batch_size - 1) // self.batch_size

    def __iter__(self):
        rng = random.Random(self.seed + self._epoch)
        self._epoch += 1
        scored = [
            (length * rng.uniform(1.0 - self.jitter, 1.0 + self.jitter), idx)
            for idx, length in enumerate(self.lengths)
        ]
        scored.sort(key=lambda pair: pair[0])
        ordered = [idx for _, idx in scored]
        batches = [
            ordered[i : i + self.batch_size]
            for i in range(0, len(ordered), self.batch_size)
            if (len(ordered) - i >= self.batch_size) or (not self.drop_last)
        ]
        rng.shuffle(batches)
        yield from batches


def _is_no_decay_param(name: str, param: torch.Tensor) -> bool:
    if param.ndim <= 1:
        return True
    lname = name.lower()
    if lname.endswith(".bias") or lname == "bias" or lname.endswith(".weight_g"):
        return True
    for seg in lname.split("."):
        # Exempt embedding lookup tables and normalization parameters, but keep Linear weights
        # in style/prosody adapters subject to AdamW weight decay to avoid noise memorization.
        if "emb" in seg or seg.startswith(("norm", "ln", "layer_norm", "group_norm")):
            return True
    return False


def build_adamw_param_groups(
    modules: nn.Module | list[tuple[str, nn.Module]],
    *,
    base_lr: float,
    weight_decay: float,
    prefix_lr_scales: dict[str, float] | None = None,
) -> list[dict[str, Any]]:
    """Build decoupled AdamW param groups with no-decay exclusion and optional differential LR."""
    prefix_scales = prefix_lr_scales or {}
    buckets: dict[tuple[float, float], list[torch.Tensor]] = {}

    if isinstance(modules, nn.Module):
        named_iter = list(modules.named_parameters())
    else:
        named_iter = []
        for prefix, mod in modules:
            for pname, p in mod.named_parameters():
                full_name = f"{prefix}.{pname}" if prefix else pname
                named_iter.append((full_name, p))

    for name, param in named_iter:
        if not param.requires_grad:
            continue
        lr_scale = 1.0
        for pref, scale in prefix_scales.items():
            if name.startswith(pref):
                lr_scale = float(scale)
                break
        wd = 0.0 if _is_no_decay_param(name, param) else float(weight_decay)
        key = (float(base_lr) * lr_scale, wd)
        buckets.setdefault(key, []).append(param)

    return [
        {"params": params, "lr": lr, "weight_decay": wd}
        for (lr, wd), params in buckets.items()
        if params
    ]


def _make_adamw(
    param_groups: list[dict[str, Any]],
    *,
    betas: tuple[float, float],
    eps: float,
    device: torch.device,
    use_fused: bool,
) -> torch.optim.AdamW:
    kwargs: dict[str, Any] = {"betas": betas, "eps": eps}
    if use_fused and device.type == "cuda":
        sig = inspect.signature(torch.optim.AdamW)
        if "fused" in sig.parameters:
            all_cuda_fp = all(
                p.is_cuda and p.is_floating_point()
                for g in param_groups
                for p in g["params"]
            )
            if all_cuda_fp:
                kwargs["fused"] = True
    return torch.optim.AdamW(param_groups, **kwargs)


def _make_lr_lambda(
    warmup_epochs: int,
    lr_decay: float,
    *,
    total_epochs: int = 160,
    lr_schedule: str = "cosine",
    min_lr_ratio: float = 0.1,
):
    min_ratio = float(min(1.0, max(0.0, min_lr_ratio)))

    def _fn(epoch_idx: int) -> float:
        if warmup_epochs > 0 and epoch_idx < warmup_epochs:
            return float(epoch_idx + 1) / float(warmup_epochs)
        if lr_schedule == "cosine":
            decay_epochs = max(1, int(total_epochs) - max(0, int(warmup_epochs)))
            step_after = max(0, epoch_idx - max(0, int(warmup_epochs)) + 1)
            progress = min(1.0, float(step_after) / float(decay_epochs))
            cosine = 0.5 * (1.0 + math.cos(math.pi * progress))
            return float(min_ratio + (1.0 - min_ratio) * cosine)
        return float(lr_decay ** max(0, epoch_idx - warmup_epochs))

    return _fn


def upload_l1_artifacts_to_hf(
    config: Phase2L1Config,
    *,
    hf_token: str | None = None,
    commit_message: str = "Upload Elaina SBV2-RP v4 Phase 2 (L1) model & eval artifacts",
) -> str:
    """Upload trained model_assets, logs, and eval_30 comparisons to private HF model repo."""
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
            commit_message=f"{commit_message} (eval_30)",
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


def run_l1_training(
    config: Phase2L1Config,
    *,
    hf_token: str | None = None,
    resume: bool = True,
    upload_after: bool = False,
) -> dict[str, Any]:
    """Run full Phase 2 (L1) training loop on GPU (or CPU for tiny smoke runs)."""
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
    ds_dir = dirs["dataset"]
    cfg_json = dirs["work"] / "config.json"
    if not (ds_dir / "train.cleaned").is_file() or not cfg_json.is_file():
        prepare_l1_dataset(config, hf_token=hf_token)

    rp_cfg = json.loads(cfg_json.read_text(encoding="utf-8"))
    style2id: dict[str, int] = rp_cfg["data"]["style2id"]
    spk2id: dict[str, int] = rp_cfg["data"]["spk2id"]
    style_vectors = np.load(dirs["assets"] / "style_vectors.npy")

    random.seed(config.seed)
    np.random.seed(config.seed)
    torch.manual_seed(config.seed)
    if torch.cuda.is_available():
        torch.cuda.manual_seed_all(config.seed)
        torch.backends.cuda.matmul.allow_tf32 = True
        torch.backends.cudnn.allow_tf32 = True

    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    use_bf16 = bool(config.bf16_run and device.type == "cuda" and torch.cuda.is_bf16_supported())
    print(
        f"[L1] Device={device}, bf16={use_bf16}, epochs={config.epochs}, "
        f"batch_size={config.batch_size}, seg={config.segment_size}, "
        f"lr={config.learning_rate} ({config.lr_schedule}, text_enc={config.text_encoder_lr_scale}x, "
        f"wd={config.weight_decay}), bucket={config.use_bucket_sampler}, "
        f"MRD={config.use_mrd}, DurDisc={config.use_duration_discriminator}, "
        f"WavLM={config.use_wavlm_discriminator}, EMA={config.use_ema}",
        flush=True,
    )

    train_ds = L1TextAudioDataset(ds_dir / "train.cleaned", config=config, spk2id=spk2id)
    val_ds = L1TextAudioDataset(ds_dir / "val.cleaned", config=config, spk2id=spk2id)
    collate_fn = L1Collate()

    bucket_sampler: LengthBucketBatchSampler | None = None
    if config.use_bucket_sampler:
        bucket_sampler = LengthBucketBatchSampler(
            train_ds.approx_frames,
            batch_size=config.batch_size,
            drop_last=len(train_ds) >= config.batch_size,
            seed=config.seed,
        )
        train_loader = DataLoader(
            train_ds,
            batch_sampler=bucket_sampler,
            num_workers=config.num_workers,
            pin_memory=(device.type == "cuda"),
            collate_fn=collate_fn,
            persistent_workers=(config.num_workers > 0),
        )
    else:
        train_loader = DataLoader(
            train_ds,
            batch_size=config.batch_size,
            shuffle=True,
            num_workers=config.num_workers,
            pin_memory=(device.type == "cuda"),
            drop_last=len(train_ds) >= config.batch_size,
            collate_fn=collate_fn,
            persistent_workers=(config.num_workers > 0),
        )
    val_loader = DataLoader(
        val_ds,
        batch_size=min(4, len(val_ds)),
        shuffle=False,
        num_workers=0,
        pin_memory=(device.type == "cuda"),
        drop_last=False,
        collate_fn=collate_fn,
    )

    m_cfg = rp_cfg["model"]
    net_g = SynthesizerTrn(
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
    mel_loss_fn = MultiScaleMelLoss(
        sample_rate=config.sample_rate,
        scales=config.mel_scales,
    ).to(device)

    # Optimizers (decoupled weight decay + differential LR + CUDA fused AdamW)
    g_prefix_scales = {
        "enc_p.": config.text_encoder_lr_scale,
        "dp.": config.text_encoder_lr_scale,
        "sdp.": config.text_encoder_lr_scale,
    }
    g_groups = build_adamw_param_groups(
        net_g,
        base_lr=config.learning_rate,
        weight_decay=config.weight_decay,
        prefix_lr_scales=g_prefix_scales,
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
    d_groups = build_adamw_param_groups(
        d_modules,
        base_lr=config.learning_rate,
        weight_decay=config.weight_decay,
        prefix_lr_scales={
            "mpd.": config.disc_lr_scale,
            "mrd.": config.mrd_lr_scale,
        },
    )
    optim_d = _make_adamw(
        d_groups,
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

    ema = (
        GeneratorEMA(net_g, decay=config.ema_decay, start_step=config.ema_start_step)
        if config.use_ema
        else None
    )

    start_epoch = 1
    global_step = 0
    best_val_mel = float("inf")
    best_epoch = 0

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

    latest_ckpt = dirs["checkpoints"] / "l1_latest.pt"
    if resume and latest_ckpt.is_file():
        print(f"[RESUME] Loading checkpoint {latest_ckpt}", flush=True)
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
        best_val_mel = float(ckpt.get("best_val_mel", float("inf")))
        best_epoch = int(ckpt.get("best_epoch", 0))
    else:
        pre = download_pretrained_weights(config, hf_token=hf_token)
        if pre.get("G"):
            g0_state = convert_v2_g0_to_rp_v3(
                _load_safetensors_dict(pre["G"]),
                n_speakers=len(spk2id),
                sbv2_rp_root=config.sbv2_rp_root,
            )
            _load_matching_state(net_g, g0_state, "G_0->v3-RP")
        if pre.get("D"):
            _load_matching_state(net_d, _load_safetensors_dict(pre["D"]), "D_0(MPD)")
        if net_wd is not None and pre.get("WD"):
            _load_matching_state(net_wd, _load_safetensors_dict(pre["WD"]), "WD_0(WavLM)")
        if net_dur_disc is not None and pre.get("DUR"):
            _load_matching_state(net_dur_disc, _load_safetensors_dict(pre["DUR"]), "DUR_0")
        if ema is not None:
            ema = GeneratorEMA(net_g, decay=config.ema_decay, start_step=config.ema_start_step)

    metrics_log_path = dirs["logs"] / "train_metrics.jsonl"
    eval_history: list[dict[str, Any]] = []
    t_train_start = time.time()

    for epoch in range(start_epoch, config.epochs + 1):
        if bucket_sampler is not None:
            bucket_sampler.set_epoch(epoch)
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
                    g,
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
                )
                y_slice = commons.slice_segments(
                    y, ids_slice * config.hop_length, config.segment_size
                )

                # --- 1. Discriminators (MPD + 44.1 kHz MRD) ---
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

            # --- 2. Duration Discriminator (masked) ---
            loss_dur_d_val = 0.0
            if net_dur_disc is not None and optim_dur is not None:
                with torch.amp.autocast(device_type=device.type, dtype=torch.bfloat16, enabled=use_bf16):
                    y_dur_r, y_dur_g = net_dur_disc(
                        hidden_x.detach(),
                        x_mask.detach(),
                        logw_.detach(),
                        logw.detach(),
                        g.detach(),
                    )
                    loss_dur_d = masked_duration_disc_loss(y_dur_r, y_dur_g, x_mask.detach())
                optim_dur.zero_grad(set_to_none=True)
                loss_dur_d.backward()
                torch.nn.utils.clip_grad_norm_(net_dur_disc.parameters(), config.grad_clip_d)
                optim_dur.step()
                loss_dur_d_val = float(loss_dur_d.detach().item())

            # --- 3. WavLM Discriminator ---
            loss_wd_val = 0.0
            if wavlm_loss is not None and optim_wd is not None:
                loss_slm_d = wavlm_loss.discriminator(y_slice.squeeze(1), y_hat.squeeze(1))
                optim_wd.zero_grad(set_to_none=True)
                loss_slm_d.backward()
                torch.nn.utils.clip_grad_norm_(net_wd.parameters(), config.grad_clip_d)
                optim_wd.step()
                loss_wd_val = float(loss_slm_d.detach().item())

            # --- 4. Generator Update ---
            mrd_w = warmup_weight(global_step, config.mrd_warmup_steps)
            dur_w = warmup_weight(global_step, config.dur_warmup_steps)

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

                loss_dur_gen = torch.zeros((), device=device, dtype=torch.float32)
                if net_dur_disc is not None:
                    _, y_dur_g = net_dur_disc(hidden_x, x_mask, logw_, logw, g)
                    loss_dur_gen = masked_duration_gen_loss(y_dur_g, x_mask)

            # FP32 perceptual & acoustic losses (outside bf16 autocast)
            loss_mel_raw, per_scale_mel = mel_loss_fn(y_slice, y_hat)
            loss_mel = loss_mel_raw * config.c_mel
            loss_kl = kl_loss(z_p, logs_q, m_p, logs_p, z_mask) * config.c_kl
            loss_dur = torch.sum(l_length.float())

            loss_lm_fm = torch.zeros((), device=device, dtype=torch.float32)
            loss_lm_gen = torch.zeros((), device=device, dtype=torch.float32)
            if wavlm_loss is not None:
                loss_lm_fm, loss_lm_gen = wavlm_loss.generator_and_fm(
                    y_slice.squeeze(1), y_hat.squeeze(1)
                )

            loss_gen_all = (
                loss_mpd_gen
                + loss_mpd_fm
                + loss_mel
                + loss_dur
                + loss_kl
                + mrd_w * (config.c_mrd_adv * loss_mrd_gen + config.c_mrd_fm * loss_mrd_fm)
                + dur_w * config.c_dur_adv * loss_dur_gen
                + config.c_wavlm_fm * loss_lm_fm
                + config.c_wavlm_adv * loss_lm_gen
            )

            optim_g.zero_grad(set_to_none=True)
            loss_gen_all.backward()
            grad_norm_g = float(torch.nn.utils.clip_grad_norm_(net_g.parameters(), config.grad_clip_g).item())
            optim_g.step()

            global_step += 1
            ema_decay_eff = ema.update(net_g, global_step) if ema is not None else 0.0
            epoch_mel_sum += float(loss_mel_raw.detach().item())
            epoch_batches += 1

            if global_step % config.log_interval == 0 or global_step == 1:
                cur_lr_max = max(float(pg["lr"]) for pg in optim_g.param_groups)
                cur_lr_min = min(float(pg["lr"]) for pg in optim_g.param_groups)
                rec = {
                    "epoch": epoch,
                    "step": global_step,
                    "lr": round(cur_lr_max, 7),
                    "lr_text": round(cur_lr_min, 7),
                    "loss_g": round(float(loss_gen_all.detach().item()), 4),
                    "loss_mel_raw": round(float(loss_mel_raw.detach().item()), 4),
                    "loss_kl": round(float(loss_kl.detach().item()), 4),
                    "loss_dur": round(float(loss_dur.detach().item()), 4),
                    "loss_mpd_d": round(float(loss_mpd_d.detach().item()), 4),
                    "loss_mrd_d": round(float(loss_mrd_d.detach().item()), 4),
                    "loss_mrd_gen": round(float(loss_mrd_gen.detach().item()), 4),
                    "loss_mrd_fm": round(float(loss_mrd_fm.detach().item()), 4),
                    "loss_dur_d": round(loss_dur_d_val, 4),
                    "loss_dur_gen": round(float(loss_dur_gen.detach().item()), 4),
                    "loss_wd_d": round(loss_wd_val, 4),
                    "loss_lm_fm": round(float(loss_lm_fm.detach().item()), 4),
                    "loss_lm_gen": round(float(loss_lm_gen.detach().item()), 4),
                    "grad_g": round(grad_norm_g, 2),
                    "grad_d": round(grad_norm_d, 2),
                    "ema_decay": round(ema_decay_eff, 5),
                    **{k: round(v, 4) for k, v in per_scale_mel.items()},
                }
                with metrics_log_path.open("a", encoding="utf-8") as log_f:
                    log_f.write(json.dumps(rec) + "\n")
                print(
                    f"[E{epoch:03d} S{global_step:05d}] mel={rec['loss_mel_raw']:.4f} "
                    f"kl={rec['loss_kl']:.3f} dur={rec['loss_dur']:.3f} "
                    f"mpd_d={rec['loss_mpd_d']:.2f} mrd_d={rec['loss_mrd_d']:.2f} "
                    f"wd_d={rec['loss_wd_d']:.2f} lm_fm={rec['loss_lm_fm']:.3f} "
                    f"grad_g={rec['grad_g']:.1f}",
                    flush=True,
                )

        sched_g.step()
        sched_d.step()
        if sched_dur is not None:
            sched_dur.step()
        if sched_wd is not None:
            sched_wd.step()

        epoch_sec = time.time() - epoch_t0
        if epoch % 10 == 0 or epoch == 1 or epoch == config.epochs:
            print(
                f"=== Epoch {epoch}/{config.epochs} done in {epoch_sec:.1f}s "
                f"(mean_train_mel={epoch_mel_sum / max(1, epoch_batches):.4f}, step={global_step}) ===",
                flush=True,
            )

        should_eval = (epoch % config.eval_every_epochs == 0) or (epoch == config.epochs)
        if should_eval:
            raw_val = evaluate_validation_mel(
                net_g=net_g,
                val_loader=val_loader,
                mel_loss_fn=mel_loss_fn,
                segment_size=config.segment_size,
                hop_length=config.hop_length,
                device=device,
                eval_seed=config.val_eval_seed,
            )

            eval_out_dir = dirs["eval"] / f"epoch_{epoch:04d}_s{global_step}"
            if ema is not None:
                with ema.apply_to(net_g):
                    ema_val = evaluate_validation_mel(
                        net_g=net_g,
                        val_loader=val_loader,
                        mel_loss_fn=mel_loss_fn,
                        segment_size=config.segment_size,
                        hop_length=config.hop_length,
                        device=device,
                        eval_seed=config.val_eval_seed,
                    )
                    eval30_rep = synthesize_eval30(
                        net_g=net_g,
                        eval_cleaned_path=ds_dir / "eval_30.cleaned",
                        style_vectors=style_vectors,
                        style2id=style2id,
                        output_dir=eval_out_dir,
                        config=config,
                        epoch=epoch,
                        step=global_step,
                        device=device,
                    )
                primary_val_mel = ema_val["val_ms_mel_l1"]
                st_path = dirs["assets"] / f"{config.model_name}_e{epoch}_s{global_step}_ema.safetensors"
                ema.save_safetensors(st_path, iteration=epoch, for_infer=True)
            else:
                ema_val = raw_val
                eval30_rep = synthesize_eval30(
                    net_g=net_g,
                    eval_cleaned_path=ds_dir / "eval_30.cleaned",
                    style_vectors=style_vectors,
                    style2id=style2id,
                    output_dir=eval_out_dir,
                    config=config,
                    epoch=epoch,
                    step=global_step,
                    device=device,
                )
                primary_val_mel = raw_val["val_ms_mel_l1"]
                from style_bert_vits2_rp.models.utils.safetensors import save_safetensors

                st_path = dirs["assets"] / f"{config.model_name}_e{epoch}_s{global_step}.safetensors"
                save_safetensors(net_g, epoch, st_path, for_infer=True)

            min_best_ep = config.effective_min_best_epoch()
            best_eligible = (epoch >= min_best_ep) or (epoch == config.epochs and best_epoch == 0)
            is_best = best_eligible and (primary_val_mel < best_val_mel)
            if is_best:
                best_val_mel = primary_val_mel
                best_epoch = epoch
                best_dst = dirs["assets"] / f"{config.model_name}_best_ema.safetensors"
                best_dst.write_bytes(st_path.read_bytes())

            # Save resumable training checkpoint
            torch.save(
                {
                    "epoch": epoch,
                    "global_step": global_step,
                    "best_val_mel": best_val_mel,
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

            eval_entry = {
                "epoch": epoch,
                "step": global_step,
                "raw_val": raw_val,
                "ema_val": ema_val,
                "eval30": eval30_rep,
                "best_eligible": best_eligible,
                "min_best_epoch": min_best_ep,
                "is_best": is_best,
                "safetensors": str(st_path),
            }
            eval_history.append(eval_entry)
            print(
                f"[EVAL E{epoch:03d}] raw_val_mel={raw_val['val_ms_mel_l1']:.5f} "
                f"ema_val_mel={ema_val['val_ms_mel_l1']:.5f} "
                f"eval30_dur_ratio={eval30_rep['median_dur_ratio']:.3f} "
                f"eligible={best_eligible} best={is_best} -> {st_path.name}",
                flush=True,
            )

            # Prune older non-best safetensors to keep disk tidy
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
        if device.type == "cuda":
            torch.cuda.empty_cache()

    summary = {
        "model_name": config.model_name,
        "epochs_completed": config.epochs,
        "global_step": global_step,
        "elapsed_minutes": round((time.time() - t_train_start) / 60.0, 2),
        "best_val_ms_mel_l1": best_val_mel,
        "best_epoch": best_epoch,
        "assets_dir": str(dirs["assets"]),
        "eval_history": eval_history,
    }
    (dirs["logs"] / "training_summary.json").write_text(
        json.dumps(summary, ensure_ascii=False, indent=2),
        encoding="utf-8",
    )

    if upload_after:
        url = upload_l1_artifacts_to_hf(config, hf_token=hf_token)
        summary["hf_url"] = url
        print(f"[HF] Uploaded Phase 2 (L1) model & eval to {url}", flush=True)

    return summary


def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="SBV2-RP v4 Phase 2 (L1) Training CLI")
    parser.add_argument("--work-root", type=Path, default=None)
    parser.add_argument("--sbv2-rp-root", type=Path, default=None)
    parser.add_argument("--model-name", type=str, default=None)
    parser.add_argument("--dataset-hf-repo", type=str, default=None)
    parser.add_argument("--output-hf-repo", type=str, default=None)
    parser.add_argument("--min-wespeaker-sim", type=float, default=0.65)
    parser.add_argument("--exclude-clip-ids", type=str, default="")

    sub = parser.add_subparsers(dest="command", required=True)
    prep = sub.add_parser("prepare", help="Download dataset/base weights and precompute G2P + DeBERTa")
    prep.add_argument("--dataset-dir", type=Path, default=None)
    prep.add_argument("--skip-download", action="store_true")

    tr = sub.add_parser("train", help="Run Phase 2 (L1) training")
    tr.add_argument("--epochs", type=int, default=160)
    tr.add_argument("--batch-size", type=int, default=16)
    tr.add_argument("--eval-every-epochs", type=int, default=20)
    tr.add_argument("--lr", type=float, default=1e-4)
    tr.add_argument("--no-bf16", action="store_true")
    tr.add_argument("--no-mrd", action="store_true")
    tr.add_argument("--no-dur-disc", action="store_true")
    tr.add_argument("--no-wavlm", action="store_true")
    tr.add_argument("--no-resume", action="store_true")
    tr.add_argument("--upload-after", action="store_true")

    sub.add_parser("upload", help="Upload trained model_assets & eval artifacts to private HF repo")
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = _build_parser()
    args = parser.parse_args(argv)

    cfg = Phase2L1Config()
    if args.work_root:
        cfg.work_root = args.work_root
    if args.sbv2_rp_root:
        cfg.sbv2_rp_root = args.sbv2_rp_root
    if args.model_name:
        cfg.model_name = args.model_name
    if args.dataset_hf_repo:
        cfg.dataset_hf_repo = args.dataset_hf_repo
    if args.output_hf_repo:
        cfg.output_hf_repo = args.output_hf_repo
    cfg.min_wespeaker_sim = float(args.min_wespeaker_sim)
    if args.exclude_clip_ids:
        cfg.exclude_clip_ids = tuple(
            cid.strip() for cid in str(args.exclude_clip_ids).split(",") if cid.strip()
        )

    if args.command == "prepare":
        rep = prepare_l1_dataset(
            cfg,
            dataset_dir=args.dataset_dir,
            skip_download=bool(args.skip_download),
        )
        print(json.dumps(rep, ensure_ascii=False, indent=2))
        return 0

    if args.command == "train":
        cfg.epochs = int(args.epochs)
        cfg.batch_size = int(args.batch_size)
        cfg.eval_every_epochs = int(args.eval_every_epochs)
        cfg.learning_rate = float(args.lr)
        cfg.bf16_run = not bool(args.no_bf16)
        cfg.use_mrd = not bool(args.no_mrd)
        cfg.use_duration_discriminator = not bool(args.no_dur_disc)
        cfg.use_wavlm_discriminator = not bool(args.no_wavlm)
        summary = run_l1_training(
            cfg,
            resume=not bool(args.no_resume),
            upload_after=bool(args.upload_after),
        )
        print(json.dumps(summary, ensure_ascii=False, indent=2))
        return 0

    if args.command == "upload":
        url = upload_l1_artifacts_to_hf(cfg)
        print(f"Uploaded L1 artifacts to {url}")
        return 0

    return 1


if __name__ == "__main__":
    raise SystemExit(main())
