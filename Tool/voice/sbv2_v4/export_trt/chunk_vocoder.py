"""Fixed-shape 64-frame (+ context) sliding-chunk Engine 2 vocoder with cosine OLA."""

from __future__ import annotations

import math
from dataclasses import asdict, dataclass
from typing import Any

import torch
import torch.nn as nn
import torch.nn.functional as F


@dataclass(frozen=True)
class ChunkVocoderReport:
    """Numerical accuracy report comparing sliding-chunk OLA vs full-utterance vocoder."""

    total_frames: int
    core_frames: int
    context_frames: int
    fade_samples: int
    num_chunks: int
    max_abs_diff: float
    interior_max_abs_diff: float
    rms_diff: float
    snr_db: float
    interior_snr_db: float
    passed: bool

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


class SlidingChunkVocoder(nn.Module):
    """Static-shape Engine 2 vocoder wrapper for single-CUDA-Graph streaming.

    Accepts a fixed-length latent window:
      `z_chunk`: `[B, C_latent, core_frames + 2 * context_frames]`
      `g`:       `[B, C_gin, 1]`
    and emits only the uncorrupted center audio:
      `audio_core`: `[B, 1, core_frames * hop_length]`
    """

    def __init__(
        self,
        decoder: nn.Module,
        *,
        core_frames: int = 64,
        context_frames: int = 16,
        hop_length: int = 512,
    ) -> None:
        super().__init__()
        if core_frames <= 0 or context_frames < 0 or hop_length <= 0:
            raise ValueError(
                f"Invalid chunk geometry: core={core_frames}, ctx={context_frames}, hop={hop_length}"
            )
        self.decoder = decoder
        self.core_frames = int(core_frames)
        self.context_frames = int(context_frames)
        self.hop_length = int(hop_length)
        self.window_frames = self.core_frames + 2 * self.context_frames

    def forward(self, z_chunk: torch.Tensor, g: torch.Tensor) -> torch.Tensor:
        audio_full = self.decoder(z_chunk, g=g)
        start = self.context_frames * self.hop_length
        end = start + self.core_frames * self.hop_length
        return audio_full[:, :, start:end]


@torch.no_grad()
def synthesize_chunked_ola(
    decoder: nn.Module,
    z: torch.Tensor,
    g: torch.Tensor,
    *,
    core_frames: int = 64,
    context_frames: int = 16,
    hop_length: int = 512,
    fade_samples: int = 256,
) -> tuple[torch.Tensor, int]:
    """Run fixed-shape sliding chunks over arbitrary-length latent `z` with raised-cosine OLA.

    Every single invocation to `decoder` receives the exact static shape
    `[B, C, core_frames + 2 * context_frames]`, matching a single static TRT CUDA Graph.
    """
    if z.dim() != 3:
        raise ValueError(f"Expected z with shape [B, C, T], got {tuple(z.shape)}")
    batch_size, channels, total_frames = z.shape
    total_samples = total_frames * hop_length
    if total_frames == 0:
        return torch.zeros((batch_size, 1, 0), device=z.device, dtype=z.dtype), 0

    if fade_samples < 0 or fade_samples > (core_frames * hop_length) // 2:
        raise ValueError(
            f"fade_samples ({fade_samples}) must be in [0, {(core_frames * hop_length) // 2}]"
        )

    # Extra overlap frames needed when fade_samples > 0 so chunk boundaries crossfade smoothly
    fade_frames = int(math.ceil(fade_samples / float(hop_length))) if fade_samples > 0 else 0
    step_frames = core_frames - fade_frames
    if step_frames <= 0:
        raise ValueError(f"step_frames must be positive (core={core_frames}, fade_frames={fade_frames})")

    chunk_engine = SlidingChunkVocoder(
        decoder,
        core_frames=core_frames,
        context_frames=context_frames,
        hop_length=hop_length,
    )

    # Pad left by context_frames and right generously so all fixed-shape windows fit in bounds
    window_frames = core_frames + 2 * context_frames
    pad_right = context_frames + core_frames
    z_padded = F.pad(z, (context_frames, pad_right), mode="constant", value=0.0)

    out_len = total_samples + core_frames * hop_length
    out_acc = torch.zeros((batch_size, 1, out_len), device=z.device, dtype=torch.float32)

    fade_n = fade_frames * hop_length
    if fade_n > 0:
        t = torch.linspace(0.0, math.pi, steps=fade_n, device=z.device, dtype=torch.float32)
        fade_in = 0.5 * (1.0 - torch.cos(t)).view(1, 1, -1)
        fade_out = 1.0 - fade_in
    else:
        fade_in = None
        fade_out = None

    num_chunks = 0
    pos_frame = 0
    while pos_frame < total_frames:
        # In z_padded, logical frame `pos_frame` starts at index `pos_frame + context_frames`
        # So the window `[pos_frame - context_frames, pos_frame + core_frames + context_frames)`
        # maps to `[pos_frame, pos_frame + window_frames)` in z_padded.
        z_win = z_padded[:, :, pos_frame : pos_frame + window_frames]
        assert z_win.shape[-1] == window_frames, f"Expected static window {window_frames}, got {z_win.shape[-1]}"

        audio_core = chunk_engine(z_win, g).float()  # [B, 1, core_frames * hop_length]
        sample_start = pos_frame * hop_length
        sample_end = sample_start + audio_core.shape[-1]

        if num_chunks == 0 or fade_n == 0:
            out_acc[:, :, sample_start:sample_end] = audio_core
        else:
            # Raised-cosine crossfade over the first `fade_n` samples overlapping previous chunk
            prev = out_acc[:, :, sample_start : sample_start + fade_n]
            cur_head = audio_core[:, :, :fade_n]
            out_acc[:, :, sample_start : sample_start + fade_n] = prev * fade_out + cur_head * fade_in
            out_acc[:, :, sample_start + fade_n : sample_end] = audio_core[:, :, fade_n:]

        num_chunks += 1
        if pos_frame + core_frames >= total_frames:
            break
        pos_frame += step_frames

    return out_acc[:, :, :total_samples].to(dtype=z.dtype), num_chunks


@torch.no_grad()
def verify_chunked_vocoder_equivalence(
    decoder: nn.Module,
    z: torch.Tensor,
    g: torch.Tensor,
    *,
    core_frames: int = 64,
    context_frames: int = 16,
    hop_length: int = 512,
    fade_samples: int = 256,
    min_snr_db: float = 55.0,
) -> ChunkVocoderReport:
    """Compare static-shape sliding-chunk OLA audio against full-utterance `decoder(z, g)`."""
    ref_audio = decoder(z, g=g).float()
    chunk_audio, num_chunks = synthesize_chunked_ola(
        decoder,
        z,
        g,
        core_frames=core_frames,
        context_frames=context_frames,
        hop_length=hop_length,
        fade_samples=fade_samples,
    )
    chunk_audio = chunk_audio.float()

    min_len = min(ref_audio.shape[-1], chunk_audio.shape[-1])
    diff = ref_audio[:, :, :min_len] - chunk_audio[:, :, :min_len]
    max_abs = float(diff.abs().max().item()) if min_len > 0 else 0.0
    rms_diff = float(torch.sqrt(torch.mean(diff * diff) + 1e-18).item())
    sig_pow = float(torch.mean(ref_audio[:, :, :min_len] ** 2).item())
    err_pow = float(torch.mean(diff * diff).item())
    snr_db = 10.0 * math.log10(max(sig_pow, 1e-12) / max(err_pow, 1e-12))

    # Measure interior seam accuracy (excluding only outer utterance start/end padding margin
    # where constant zero-padded latent sees conv_pre bias + cond(g) vs unpadded utterance edge).
    edge_margin = min(context_frames * hop_length, min_len // 4)
    if min_len > 2 * edge_margin:
        int_ref = ref_audio[:, :, edge_margin : min_len - edge_margin]
        int_diff = diff[:, :, edge_margin : min_len - edge_margin]
    else:
        int_ref = ref_audio[:, :, :min_len]
        int_diff = diff
    int_max_abs = float(int_diff.abs().max().item()) if int_diff.numel() else 0.0
    int_sig_pow = float(torch.mean(int_ref ** 2).item())
    int_err_pow = float(torch.mean(int_diff * int_diff).item())
    int_snr_db = 10.0 * math.log10(max(int_sig_pow, 1e-12) / max(int_err_pow, 1e-12))

    return ChunkVocoderReport(
        total_frames=int(z.shape[-1]),
        core_frames=int(core_frames),
        context_frames=int(context_frames),
        fade_samples=int(fade_samples),
        num_chunks=num_chunks,
        max_abs_diff=max_abs,
        interior_max_abs_diff=int_max_abs,
        rms_diff=rms_diff,
        snr_db=round(snr_db, 2),
        interior_snr_db=round(int_snr_db, 2),
        passed=(int_snr_db >= min_snr_db),
    )
