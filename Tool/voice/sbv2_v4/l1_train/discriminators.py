"""44.1 kHz Multi-Resolution STFT Discriminator (MRD) for SBV2-RP v4 L1 training."""

from __future__ import annotations

import torch
from torch import nn
from torch.nn import functional as F
from torch.nn.utils.parametrizations import spectral_norm, weight_norm

LRELU_SLOPE = 0.1


class SpectrogramDiscriminator(nn.Module):
    """Single-resolution 2D-Conv STFT magnitude discriminator (UnivNet / BigVGAN style)."""

    def __init__(
        self,
        resolution: tuple[int, int, int],
        *,
        use_spectral_norm: bool = False,
        channels: int = 32,
    ) -> None:
        super().__init__()
        self.n_fft, self.hop_length, self.win_length = resolution
        self.register_buffer("window", torch.hann_window(self.win_length), persistent=False)

        norm_f = spectral_norm if use_spectral_norm else weight_norm
        self.convs = nn.ModuleList(
            [
                norm_f(nn.Conv2d(1, channels, (3, 9), stride=(1, 1), padding=(1, 4))),
                norm_f(nn.Conv2d(channels, channels, (3, 9), stride=(1, 2), padding=(1, 4))),
                norm_f(nn.Conv2d(channels, channels, (3, 9), stride=(1, 2), padding=(1, 4))),
                norm_f(nn.Conv2d(channels, channels, (3, 9), stride=(1, 2), padding=(1, 4))),
                norm_f(nn.Conv2d(channels, channels, (3, 3), stride=(1, 1), padding=(1, 1))),
            ]
        )
        self.conv_post = norm_f(nn.Conv2d(channels, 1, (3, 3), stride=(1, 1), padding=(1, 1)))

    def _spectrogram(self, wav: torch.Tensor) -> torch.Tensor:
        """Compute FP32 STFT magnitude with shape [B, 1, T_frames, F_bins]."""
        if wav.dim() == 3:
            wav = wav.squeeze(1)
        wav_fp32 = wav.float()
        pad_len = max(0, (self.n_fft - self.hop_length) // 2)
        if pad_len > 0 and wav_fp32.size(-1) > pad_len:
            wav_fp32 = F.pad(wav_fp32.unsqueeze(1), (pad_len, pad_len), mode="reflect").squeeze(1)

        with torch.amp.autocast(device_type=wav_fp32.device.type, enabled=False):
            spec = torch.stft(
                wav_fp32,
                n_fft=self.n_fft,
                hop_length=self.hop_length,
                win_length=self.win_length,
                window=self.window.to(device=wav_fp32.device, dtype=torch.float32),
                center=False,
                normalized=False,
                onesided=True,
                return_complex=True,
            )
            mag = torch.sqrt(spec.real.pow(2) + spec.imag.pow(2) + 1e-6)
        # [B, F, T] -> [B, 1, T, F] so stride=(1, 2) downsamples along frequency axis
        return mag.transpose(1, 2).unsqueeze(1)

    def forward(self, wav: torch.Tensor) -> tuple[torch.Tensor, list[torch.Tensor]]:
        x = self._spectrogram(wav)
        # Match conv weight dtype (e.g. bf16 under autocast or fp32 outside)
        target_dtype = self.convs[0].weight.dtype
        if x.dtype != target_dtype:
            x = x.to(dtype=target_dtype)

        fmap: list[torch.Tensor] = []
        for conv in self.convs:
            x = conv(x)
            x = F.leaky_relu(x, LRELU_SLOPE)
            fmap.append(x)
        x = self.conv_post(x)
        fmap.append(x)
        logits = torch.flatten(x, 1, -1)
        return logits, fmap


class MultiResolutionDiscriminator(nn.Module):
    """Multi-resolution 44.1 kHz STFT discriminator complementing MPD + 16 kHz WavLM."""

    def __init__(
        self,
        resolutions: tuple[tuple[int, int, int], ...] = (
            (1024, 120, 600),
            (2048, 240, 1200),
            (512, 50, 240),
        ),
        *,
        use_spectral_norm: bool = False,
        channels: int = 32,
    ) -> None:
        super().__init__()
        self.resolutions = tuple(resolutions)
        self.discriminators = nn.ModuleList(
            [
                SpectrogramDiscriminator(
                    res,
                    use_spectral_norm=use_spectral_norm,
                    channels=channels,
                )
                for res in self.resolutions
            ]
        )

    def forward(
        self,
        y: torch.Tensor,
        y_hat: torch.Tensor,
    ) -> tuple[
        list[torch.Tensor],
        list[torch.Tensor],
        list[list[torch.Tensor]],
        list[list[torch.Tensor]],
    ]:
        y_d_rs: list[torch.Tensor] = []
        y_d_gs: list[torch.Tensor] = []
        fmap_rs: list[list[torch.Tensor]] = []
        fmap_gs: list[list[torch.Tensor]] = []

        for disc in self.discriminators:
            y_d_r, fmap_r = disc(y)
            y_d_g, fmap_g = disc(y_hat)
            y_d_rs.append(y_d_r)
            y_d_gs.append(y_d_g)
            fmap_rs.append(fmap_r)
            fmap_gs.append(fmap_g)

        return y_d_rs, y_d_gs, fmap_rs, fmap_gs
