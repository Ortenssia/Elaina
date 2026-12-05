"""Latent-`z` Engine 1 wrapper and Phase 5 ONNX bundle exporter."""

from __future__ import annotations

import json
import math
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

import torch
import torch.nn as nn

from ..unified_train.model_unified import compute_durations_rounded
from .chunk_vocoder import (
    ChunkVocoderReport,
    SlidingChunkVocoder,
    verify_chunked_vocoder_equivalence,
)
from .fusion import FusedDeberta192, FusionEquivalenceReport, verify_fusion_equivalence


@dataclass(frozen=True)
class Phase5ExportReport:
    """Summary of exported Phase 5 ONNX artifacts and numerical verification gates."""

    output_dir: str
    deberta_onnx: str | None
    engine1_onnx: str
    engine2_onnx: str
    core_frames: int
    context_frames: int
    hop_length: int
    fusion_report: dict[str, Any] | None
    vocoder_report: dict[str, Any]

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


class Engine1LatentZ192(nn.Module):
    """Engine 1 (`TextEncoder192 + SDP/DP + Flow`) emitting exact-length latent `z`.

    Supports BOTH legacy L1 `SynthesizerTrn` and unified `SynthesizerTrnUnified`
    (`prior_film`, un-detached `sdp_style_cond`/`dp_style_cond`, `flow_style_adapter`,
    and blank-aware cumulative duration rounding) with an identical 11-input ONNX ABI.
    """

    def __init__(self, net_g: nn.Module, *, use_cumulative_rounding: bool = True) -> None:
        super().__init__()
        self.net_g = net_g
        self.use_cumulative_rounding = bool(use_cumulative_rounding)

    @property
    def is_unified(self) -> bool:
        return hasattr(self.net_g, "encode_text_styled") and hasattr(
            self.net_g, "flow_style_adapter"
        )

    def _encode_text_fused192_l1(
        self,
        x: torch.Tensor,
        x_lengths: torch.Tensor,
        tone: torch.Tensor,
        language: torch.Tensor,
        ja_bert_192: torch.Tensor,
        style_vec: torch.Tensor,
        g: torch.Tensor,
    ) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor]:
        enc_p = self.net_g.enc_p
        bert_emb = ja_bert_192.transpose(1, 2)  # [B, T_p, 192]
        style_emb = enc_p.style_proj(style_vec.unsqueeze(1).to(enc_p.style_proj.weight.dtype))
        h = (
            enc_p.emb(x)
            + enc_p.tone_emb(tone)
            + enc_p.language_emb(language)
            + bert_emb
            + style_emb
        ) * math.sqrt(enc_p.hidden_channels)
        h = torch.transpose(h, 1, -1)  # [B, 192, T_p]

        max_len = x.size(1)
        seq = torch.arange(max_len, dtype=x_lengths.dtype, device=x_lengths.device)
        x_mask = (seq.unsqueeze(0) < x_lengths.unsqueeze(1)).unsqueeze(1).to(h.dtype)

        h = enc_p.encoder(h * x_mask, x_mask, g=g)
        stats = enc_p.proj(h) * x_mask
        m, logs = torch.split(stats, enc_p.out_channels, dim=1)
        return h, m, logs, x_mask

    def forward(
        self,
        x: torch.Tensor,
        x_lengths: torch.Tensor,
        sid: torch.Tensor,
        tone: torch.Tensor,
        language: torch.Tensor,
        ja_bert_192: torch.Tensor,
        style_vec: torch.Tensor,
        sdp_ratio: torch.Tensor,
        noise_scale: torch.Tensor,
        noise_scale_w: torch.Tensor,
        length_scale: torch.Tensor,
    ) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
        """Emit `(z [B, 192, T_frame], g_spk [B, gin, 1], y_lengths [B])`."""
        if self.is_unified:
            g_spk = self.net_g.base.emb_g(sid).unsqueeze(-1)
            h, m_p, logs_p, x_mask = self.net_g.encode_text_styled(
                x,
                x_lengths,
                tone,
                language,
                ja_bert_192,
                style_vec,
                g_spk,
                pre_fused_192=True,
            )
            logw = self.net_g.forward_sdp_styled(
                h,
                x_mask,
                g_spk=g_spk,
                s_eff=style_vec,
                reverse=True,
                noise_scale=noise_scale_w,
            ) * sdp_ratio + self.net_g.forward_dp_styled(h, x_mask, g_spk, style_vec) * (
                1.0 - sdp_ratio
            )
            pause_pow = float(getattr(self.net_g, "pause_compress_power", 1.35))
        else:
            g_spk = self.net_g.emb_g(sid).unsqueeze(-1)
            h, m_p, logs_p, x_mask = self._encode_text_fused192_l1(
                x, x_lengths, tone, language, ja_bert_192, style_vec, g=g_spk
            )
            logw = self.net_g.sdp(
                h, x_mask, g=g_spk, reverse=True, noise_scale=noise_scale_w
            ) * sdp_ratio + self.net_g.dp(h, x_mask, g=g_spk) * (1.0 - sdp_ratio)
            pause_pow = 1.35

        orig_dtype = h.dtype
        logw_fp32 = logw.float()
        x_mask_fp32 = x_mask.float()
        m_p_fp32 = m_p.float()
        logs_p_fp32 = logs_p.float()

        w_raw = torch.exp(logw_fp32) * x_mask_fp32
        if self.use_cumulative_rounding:
            w_int = compute_durations_rounded(
                w_raw,
                x,
                x_mask_fp32,
                length_scale=length_scale.float(),
                pause_compress_power=pause_pow,
            )
        else:
            w_int = torch.ceil(w_raw * length_scale.float())

        y_lengths = torch.clamp_min(torch.sum(w_int, [1, 2]), 1).long()

        max_y = y_lengths.max()
        y_seq = torch.arange(max_y, dtype=y_lengths.dtype, device=y_lengths.device)
        y_mask = (y_seq.unsqueeze(0) < y_lengths.unsqueeze(1)).unsqueeze(1).to(torch.float32)

        # ONNX-friendly monotonic alignment path generation (supports 0-frame blank tokens)
        cum_dur = torch.cumsum(w_int.squeeze(1), dim=1)  # [B, T_p]
        y_idx = y_seq.view(1, 1, -1).to(cum_dur.dtype)  # [1, 1, T_y]
        cum_prev = torch.cat(
            [torch.zeros_like(cum_dur[:, :1]), cum_dur[:, :-1]], dim=1
        )
        attn = (
            (y_idx >= cum_prev.unsqueeze(-1)) & (y_idx < cum_dur.unsqueeze(-1))
        ).to(torch.float32)  # [B, T_p, T_y]
        attn = attn * x_mask_fp32.transpose(1, 2) * y_mask

        m_p_exp = torch.matmul(attn.transpose(1, 2), m_p_fp32.transpose(1, 2)).transpose(1, 2)
        logs_p_exp = torch.matmul(attn.transpose(1, 2), logs_p_fp32.transpose(1, 2)).transpose(1, 2)
        z_p = m_p_exp + torch.randn_like(m_p_exp) * torch.exp(logs_p_exp) * noise_scale.float()

        if self.is_unified:
            g_flow = self.net_g.compute_g_flow(g_spk, style_vec)
            z = self.net_g.base.flow(
                z_p.to(orig_dtype), y_mask.to(orig_dtype), g=g_flow.to(orig_dtype), reverse=True
            )
        else:
            z = self.net_g.flow(z_p.to(orig_dtype), y_mask.to(orig_dtype), g=g_spk, reverse=True)
        z = (z * y_mask.to(orig_dtype)).to(orig_dtype)
        return z, g_spk, y_lengths


def export_phase5_onnx_bundle(
    *,
    net_g: nn.Module,
    output_dir: Path,
    deberta_student: nn.Module | None = None,
    core_frames: int = 64,
    context_frames: int = 16,
    hop_length: int = 512,
    fade_samples: int = 256,
    opset_version: int = 17,
) -> Phase5ExportReport:
    """Export fused DeBERTa (optional), Engine 1 (latent-z), and Engine 2 (64-frame vocoder)."""
    out_dir = Path(output_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    net_g.eval()
    device = next(net_g.parameters()).device

    # 1. Optional Fused DeBERTa 192-dim ONNX + exact algebraic verification
    deberta_onnx_str: str | None = None
    fusion_rep: FusionEquivalenceReport | None = None
    if deberta_student is not None:
        deberta_student.eval()
        fusion_rep = verify_fusion_equivalence(deberta_student.projector, net_g.enc_p.bert_proj)
        fused_deberta = FusedDeberta192.from_student_and_bert_proj(
            deberta_student, net_g.enc_p.bert_proj
        ).to(device).eval()
        deb_onnx = out_dir / "deberta_fused_192.onnx"
        dummy_ids = torch.ones((1, 24), dtype=torch.long, device=device)
        dummy_mask = torch.ones((1, 24), dtype=torch.long, device=device)
        torch.onnx.export(
            fused_deberta.float(),
            (dummy_ids, dummy_mask),
            str(deb_onnx),
            input_names=["input_ids", "attention_mask"],
            output_names=["bert_192"],
            dynamic_axes={
                "input_ids": {0: "batch", 1: "seq"},
                "attention_mask": {0: "batch", 1: "seq"},
                "bert_192": {0: "batch", 1: "seq"},
            },
            opset_version=opset_version,
            dynamo=False,
        )
        deberta_onnx_str = str(deb_onnx)

    # 2. Engine 1: Latent-z Front-End ONNX
    engine1 = Engine1LatentZ192(net_g).to(device).eval()
    engine1_onnx = out_dir / "engine1_latent_z.onnx"
    t_p = 32
    d_bert = int(net_g.enc_p.hidden_channels)
    dummy_e1 = (
        torch.ones((1, t_p), dtype=torch.long, device=device),
        torch.tensor([t_p], dtype=torch.long, device=device),
        torch.tensor([0], dtype=torch.long, device=device),
        torch.zeros((1, t_p), dtype=torch.long, device=device),
        torch.zeros((1, t_p), dtype=torch.long, device=device),
        torch.randn((1, d_bert, t_p), dtype=torch.float32, device=device),
        torch.randn((1, 256), dtype=torch.float32, device=device),
        torch.tensor([0.2], dtype=torch.float32, device=device),
        torch.tensor([0.6], dtype=torch.float32, device=device),
        torch.tensor([0.8], dtype=torch.float32, device=device),
        torch.tensor([1.0], dtype=torch.float32, device=device),
    )
    torch.onnx.export(
        engine1.float(),
        dummy_e1,
        str(engine1_onnx),
        input_names=[
            "x",
            "x_lengths",
            "sid",
            "tone",
            "language",
            "ja_bert_192",
            "style_vec",
            "sdp_ratio",
            "noise_scale",
            "noise_scale_w",
            "length_scale",
        ],
        output_names=["z", "g", "y_lengths"],
        dynamic_axes={
            "x": {0: "batch", 1: "phonemes"},
            "tone": {0: "batch", 1: "phonemes"},
            "language": {0: "batch", 1: "phonemes"},
            "ja_bert_192": {0: "batch", 2: "phonemes"},
            "z": {0: "batch", 2: "frames"},
        },
        opset_version=opset_version,
        dynamo=False,
    )

    # 3. Engine 2: Fixed-Shape 64-Frame (+ Context) Sliding-Chunk Vocoder ONNX + OLA Equivalence Proof
    engine2 = SlidingChunkVocoder(
        net_g.dec,
        core_frames=core_frames,
        context_frames=context_frames,
        hop_length=hop_length,
    ).to(device).eval()
    engine2_onnx = out_dir / "engine2_vocoder_64f.onnx"
    win_frames = core_frames + 2 * context_frames
    z_channels = int(net_g.inter_channels)
    g_channels = int(net_g.gin_channels)
    dummy_z_win = torch.randn((1, z_channels, win_frames), dtype=torch.float32, device=device)
    dummy_g = torch.randn((1, g_channels, 1), dtype=torch.float32, device=device)
    torch.onnx.export(
        engine2.float(),
        (dummy_z_win, dummy_g),
        str(engine2_onnx),
        input_names=["z_chunk", "g"],
        output_names=["audio_core"],
        opset_version=opset_version,
        dynamo=False,
    )

    # Verify sliding-chunk OLA equivalence on a realistic 200-frame (~2.3s) utterance
    gen = torch.Generator(device="cpu").manual_seed(123)
    test_z = torch.randn((1, z_channels, 200), generator=gen).to(device=device, dtype=torch.float32)
    test_g = torch.randn((1, g_channels, 1), generator=gen).to(device=device, dtype=torch.float32)
    vocoder_rep: ChunkVocoderReport = verify_chunked_vocoder_equivalence(
        net_g.dec.float(),
        test_z,
        test_g,
        core_frames=core_frames,
        context_frames=context_frames,
        hop_length=hop_length,
        fade_samples=fade_samples,
    )

    report = Phase5ExportReport(
        output_dir=str(out_dir),
        deberta_onnx=deberta_onnx_str,
        engine1_onnx=str(engine1_onnx),
        engine2_onnx=str(engine2_onnx),
        core_frames=core_frames,
        context_frames=context_frames,
        hop_length=hop_length,
        fusion_report=fusion_rep.to_dict() if fusion_rep is not None else None,
        vocoder_report=vocoder_rep.to_dict(),
    )
    (out_dir / "phase5_export_manifest.json").write_text(
        json.dumps(report.to_dict(), ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    return report
