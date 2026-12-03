"""Multi-scale 44.1 kHz Mel reconstruction, GAN, KL, and masked duration losses."""

from __future__ import annotations

import numpy as np
import torch
from torch import nn
from torch.nn import functional as F


def _hz_to_mel_slaney(freq_hz: np.ndarray) -> np.ndarray:
    f_min = 0.0
    f_sp = 200.0 / 3.0
    mels = (freq_hz - f_min) / f_sp
    min_log_hz = 1000.0
    min_log_mel = (min_log_hz - f_min) / f_sp
    logstep = np.log(6.4) / 27.0
    if np.ndim(freq_hz) == 0:
        if freq_hz >= min_log_hz:
            return min_log_mel + np.log(freq_hz / min_log_hz) / logstep
        return mels
    out = np.array(mels, dtype=np.float64)
    mask = freq_hz >= min_log_hz
    out[mask] = min_log_mel + np.log(freq_hz[mask] / min_log_hz) / logstep
    return out


def _mel_to_hz_slaney(mels: np.ndarray) -> np.ndarray:
    f_min = 0.0
    f_sp = 200.0 / 3.0
    freqs = f_min + f_sp * mels
    min_log_hz = 1000.0
    min_log_mel = (min_log_hz - f_min) / f_sp
    logstep = np.log(6.4) / 27.0
    out = np.array(freqs, dtype=np.float64)
    mask = mels >= min_log_mel
    out[mask] = min_log_hz * np.exp(logstep * (mels[mask] - min_log_mel))
    return out


def build_slaney_mel_basis(
    *,
    sample_rate: int,
    n_fft: int,
    n_mels: int,
    fmin: float = 0.0,
    fmax: float | None = None,
) -> torch.Tensor:
    """Exact Slaney-normalized Mel filterbank matching librosa.filters.mel without librosa dependency."""
    fmax_val = float(sample_rate) / 2.0 if fmax is None else float(fmax)
    fftfreqs = np.linspace(0.0, float(sample_rate) / 2.0, n_fft // 2 + 1, dtype=np.float64)

    min_mel = float(_hz_to_mel_slaney(np.array(fmin, dtype=np.float64)))
    max_mel = float(_hz_to_mel_slaney(np.array(fmax_val, dtype=np.float64)))
    mel_f = _mel_to_hz_slaney(np.linspace(min_mel, max_mel, n_mels + 2, dtype=np.float64))

    fdiff = np.diff(mel_f)
    ramps = mel_f[:, None] - fftfreqs[None, :]
    weights = np.zeros((n_mels, n_fft // 2 + 1), dtype=np.float64)

    for i in range(n_mels):
        lower = -ramps[i] / max(fdiff[i], 1e-12)
        upper = ramps[i + 2] / max(fdiff[i + 1], 1e-12)
        weights[i] = np.maximum(0.0, np.minimum(lower, upper))

    enorm = 2.0 / np.maximum(mel_f[2 : n_mels + 2] - mel_f[:n_mels], 1e-12)
    weights *= enorm[:, None]
    return torch.from_numpy(weights.astype(np.float32))


class MultiScaleMelLoss(nn.Module):
    """FP32 Multi-Scale Log-Mel L1 reconstruction loss covering up to 22.05 kHz Nyquist."""

    def __init__(
        self,
        *,
        sample_rate: int = 44100,
        scales: tuple[tuple[int, int, int, int], ...] = (
            (512, 128, 512, 64),
            (1024, 256, 1024, 80),
            (2048, 512, 2048, 128),
        ),
        fmin: float = 0.0,
        fmax: float | None = None,
        clip_val: float = 1e-5,
    ) -> None:
        super().__init__()
        self.sample_rate = sample_rate
        self.scales = tuple(scales)
        self.clip_val = float(clip_val)

        for idx, (n_fft, _hop, win_length, n_mels) in enumerate(self.scales):
            basis = build_slaney_mel_basis(
                sample_rate=sample_rate,
                n_fft=n_fft,
                n_mels=n_mels,
                fmin=fmin,
                fmax=fmax,
            )
            self.register_buffer(f"mel_basis_{idx}", basis, persistent=False)
            self.register_buffer(f"window_{idx}", torch.hann_window(win_length), persistent=False)

    def _log_mel(self, wav_fp32: torch.Tensor, scale_idx: int) -> torch.Tensor:
        n_fft, hop_length, win_length, _ = self.scales[scale_idx]
        pad_len = max(0, (n_fft - hop_length) // 2)
        if pad_len > 0 and wav_fp32.size(-1) > pad_len:
            x = F.pad(wav_fp32.unsqueeze(1), (pad_len, pad_len), mode="reflect").squeeze(1)
        else:
            x = wav_fp32

        window = getattr(self, f"window_{scale_idx}").to(device=x.device, dtype=torch.float32)
        mel_basis = getattr(self, f"mel_basis_{scale_idx}").to(device=x.device, dtype=torch.float32)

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
        mel = torch.matmul(mel_basis, mag)
        return torch.log(torch.clamp(mel, min=self.clip_val))

    def forward(
        self,
        y: torch.Tensor,
        y_hat: torch.Tensor,
    ) -> tuple[torch.Tensor, dict[str, float]]:
        if y.dim() == 3:
            y = y.squeeze(1)
        if y_hat.dim() == 3:
            y_hat = y_hat.squeeze(1)
        min_len = min(y.size(-1), y_hat.size(-1))
        y_fp32 = y[..., :min_len].float()
        y_hat_fp32 = y_hat[..., :min_len].float()

        losses: list[torch.Tensor] = []
        per_scale: dict[str, float] = {}
        with torch.amp.autocast(device_type=y_fp32.device.type, enabled=False):
            for idx, (n_fft, _hop, _win, n_mels) in enumerate(self.scales):
                mel_r = self._log_mel(y_fp32, idx)
                mel_g = self._log_mel(y_hat_fp32, idx)
                l1 = F.l1_loss(mel_g, mel_r)
                losses.append(l1)
                per_scale[f"mel_{n_fft}_{n_mels}"] = float(l1.detach().item())

        mean_loss = torch.stack(losses).mean()
        return mean_loss, per_scale


def warmup_weight(step: int, warmup_steps: int) -> float:
    """Linear ramp from 0.0 to 1.0 over warmup_steps (returns 1.0 if warmup_steps <= 0)."""
    if warmup_steps <= 0:
        return 1.0
    return float(min(1.0, max(0.0, float(step) / float(warmup_steps))))


def feature_matching_loss(
    fmap_r: list[list[torch.Tensor]],
    fmap_g: list[list[torch.Tensor]],
) -> torch.Tensor:
    loss = torch.zeros((), device=fmap_g[0][0].device, dtype=torch.float32)
    for dr, dg in zip(fmap_r, fmap_g, strict=True):
        for rl, gl in zip(dr, dg, strict=True):
            loss = loss + torch.mean(torch.abs(rl.float().detach() - gl.float()))
    return loss * 2.0


def discriminator_loss(
    disc_real_outputs: list[torch.Tensor],
    disc_generated_outputs: list[torch.Tensor],
) -> tuple[torch.Tensor, list[float], list[float]]:
    loss = torch.zeros((), device=disc_real_outputs[0].device, dtype=torch.float32)
    r_losses: list[float] = []
    g_losses: list[float] = []
    for dr, dg in zip(disc_real_outputs, disc_generated_outputs, strict=True):
        r_loss = torch.mean((1.0 - dr.float()) ** 2)
        g_loss = torch.mean(dg.float() ** 2)
        loss = loss + r_loss + g_loss
        r_losses.append(float(r_loss.detach().item()))
        g_losses.append(float(g_loss.detach().item()))
    return loss, r_losses, g_losses


def generator_loss(
    disc_outputs: list[torch.Tensor],
) -> tuple[torch.Tensor, list[torch.Tensor]]:
    loss = torch.zeros((), device=disc_outputs[0].device, dtype=torch.float32)
    gen_losses: list[torch.Tensor] = []
    for dg in disc_outputs:
        item = torch.mean((1.0 - dg.float()) ** 2)
        gen_losses.append(item)
        loss = loss + item
    return loss, gen_losses


def masked_duration_disc_loss(
    y_dur_hat_r: list[torch.Tensor] | torch.Tensor,
    y_dur_hat_g: list[torch.Tensor] | torch.Tensor,
    x_mask: torch.Tensor,
) -> torch.Tensor:
    """Masked LSGAN loss for DurationDiscriminator outputs shaped [B, T_text, 1]."""
    dr = y_dur_hat_r[0] if isinstance(y_dur_hat_r, (list, tuple)) else y_dur_hat_r
    dg = y_dur_hat_g[0] if isinstance(y_dur_hat_g, (list, tuple)) else y_dur_hat_g
    # x_mask is [B, 1, T_text] -> align to [B, T_text, 1]
    mask = x_mask.transpose(1, 2).float()
    denom = torch.clamp(mask.sum(), min=1.0)
    r_loss = torch.sum(((1.0 - dr.float()) ** 2) * mask) / denom
    g_loss = torch.sum((dg.float() ** 2) * mask) / denom
    return r_loss + g_loss


def masked_duration_gen_loss(
    y_dur_hat_g: list[torch.Tensor] | torch.Tensor,
    x_mask: torch.Tensor,
) -> torch.Tensor:
    dg = y_dur_hat_g[0] if isinstance(y_dur_hat_g, (list, tuple)) else y_dur_hat_g
    mask = x_mask.transpose(1, 2).float()
    denom = torch.clamp(mask.sum(), min=1.0)
    return torch.sum(((1.0 - dg.float()) ** 2) * mask) / denom


def kl_loss(
    z_p: torch.Tensor,
    logs_q: torch.Tensor,
    m_p: torch.Tensor,
    logs_p: torch.Tensor,
    z_mask: torch.Tensor,
) -> torch.Tensor:
    z_p_f = z_p.float()
    logs_q_f = logs_q.float()
    m_p_f = m_p.float()
    logs_p_f = logs_p.float()
    z_mask_f = z_mask.float()

    kl = logs_p_f - logs_q_f - 0.5
    kl = kl + 0.5 * ((z_p_f - m_p_f) ** 2) * torch.exp(-2.0 * logs_p_f)
    kl = torch.sum(kl * z_mask_f)
    return kl / torch.clamp(torch.sum(z_mask_f), min=1.0)
