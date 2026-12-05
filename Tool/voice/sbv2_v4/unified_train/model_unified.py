"""Single-Stage Unified Style-Prosody Model (`SynthesizerTrnUnified`) & Cumulative Tempo Rounding.

Core architectural invariants:
  1. Speaker vs. Emotion Decoupling:
     `g_spk = base.emb_g(sid)` ONLY feeds `enc_q` and `dec` (plus base speaker offsets),
     eliminating VITS posterior shortcuts (`enc_q` never sees `s_vec`) and guaranteeing Elaina's
     vocal-tract speaker timbre never drifts at high emotion intensity.
  2. Non-Collapsible, Un-Detached Style-Prosody Bus (`s_vec [B, 256]`):
     Precomputed 256-D emotion+prosody vectors drive four bias-free zero-init sites:
       - `base.enc_p.style_proj` (input token conditioning)
       - `prior_film` (pre-projection FiLM on `enc_p` -> `m_p, logs_p`)
       - `sdp_style_cond` & `dp_style_cond` (un-detached duration conditioning bypassing VITS's
         hard-coded `torch.detach(g)` so `loss_dur` directly trains rhythm/tempo/anger bursts)
       - `flow_style_adapter` (coupling-flow conditioning sculpting pressed angry harmonics & breath)
  3. Bias-Free Zero-Init Symmetry Breaking:
     `BiasFreeZeroInitAdapter` has `bias=False` on both `fc1` and `fc2` with `fc2.weight=0`:
       - Exact `0` at Step 0 (100% lossless warm-start from `v6_L1` or `G_0`).
       - Exact `0` at `s_vec == 0` (`emotion_intensity == 0.0`) for ALL epochs (zero constant-bias shortcut).
       - Non-zero `fc2.weight.grad` on Step 0 because `s_vec` is fixed and full-rank across batches.
  4. Blank-Aware Cumulative Duration Rounding (`compute_durations_rounded`):
     Replaces `torch.ceil(w * length_scale)` with elastic punctuation pause compression +
     cumulative rounding (`>= 1` frame floor on real phonemes `x >= 1`, `>= 0` on blanks `x == 0`),
     eliminating `+0.5 frame/token` ceiling drag and vowel-only truncation at fast speeds (`0.70-0.85x`).
"""

from __future__ import annotations

import math
from typing import Any

import torch
from torch import nn
from torch.nn import functional as F

from .prosody_features import IDX_SPEAKING_RATE, PROSODY_DIM

# In SYMBOLS_V3 (len=53): 0 is PAD ("_"), 1..43 are JP phonemes, 44..52 are PUNCTUATION_SYMBOLS
PUNCT_TOKEN_START_ID_V3 = 44


class BiasFreeZeroInitAdapter(nn.Module):
    """Bias-free MLP initialized to exact zero output with zero constant-offset shortcut."""

    def __init__(self, in_dim: int = PROSODY_DIM, hidden_dim: int = 256, out_dim: int = 192) -> None:
        super().__init__()
        self.in_dim = int(in_dim)
        self.hidden_dim = int(hidden_dim)
        self.out_dim = int(out_dim)
        self.fc1 = nn.Linear(self.in_dim, self.hidden_dim, bias=False)
        self.act = nn.SiLU()
        self.fc2 = nn.Linear(self.hidden_dim, self.out_dim, bias=False)
        nn.init.kaiming_normal_(self.fc1.weight, nonlinearity="relu")
        nn.init.zeros_(self.fc2.weight)

    def forward(self, s_vec: torch.Tensor) -> torch.Tensor:
        return self.fc2(self.act(self.fc1(s_vec)))


def compute_durations_rounded(
    w_raw: torch.Tensor,
    x: torch.Tensor,
    x_mask: torch.Tensor,
    length_scale: float | torch.Tensor = 1.0,
    *,
    pause_compress_power: float = 1.35,
    punct_start_id: int = PUNCT_TOKEN_START_ID_V3,
) -> torch.Tensor:
    """Convert continuous phoneme durations `w_raw [B, 1, T_p]` into integer frame counts.

    - Elastic punctuation compression: when `length_scale < 1.0`, punctuation/pause tokens
      (`x >= punct_start_id`) compress by `length_scale ** pause_compress_power` while lexical
      phonemes scale by `length_scale`.
    - Blank-aware cumulative rounding: rounds cumulative boundaries `cumsum(w)` so fractional
      frames distribute smoothly across phrases without `+0.5 frame/token` `ceil` inflation;
      enforces `>= 1` frame on real tokens (`x != 0`) and `>= 0` on interspersed blanks (`x == 0`).
    """
    w_fp32 = w_raw.float()
    mask_fp32 = x_mask.float()
    if isinstance(length_scale, torch.Tensor):
        ls = length_scale.float().view(-1, 1, 1)
    else:
        ls = torch.full((w_fp32.size(0), 1, 1), float(length_scale), device=w_fp32.device, dtype=torch.float32)

    ls_clamped = torch.clamp_min(ls, 0.05)
    fast_pause_ls = torch.pow(ls_clamped, float(pause_compress_power))
    pause_ls = torch.where(ls_clamped < 1.0, fast_pause_ls, ls_clamped)

    is_punct = (x >= int(punct_start_id)).unsqueeze(1)  # [B, 1, T_p]
    token_scale = torch.where(is_punct, pause_ls, ls_clamped)
    w_scaled = w_fp32 * token_scale * mask_fp32

    cum = torch.cumsum(w_scaled, dim=-1)
    cum_round = torch.round(cum)
    cum_prev = torch.cat([torch.zeros_like(cum_round[..., :1]), cum_round[..., :-1]], dim=-1)
    w_int = cum_round - cum_prev

    is_real_token = (x != 0).unsqueeze(1) & (mask_fp32 > 0.5)
    min_floor = torch.where(is_real_token, torch.ones_like(w_int), torch.zeros_like(w_int))
    w_int = torch.maximum(w_int, min_floor) * mask_fp32
    return w_int


class SynthesizerTrnUnified(nn.Module):
    """Single-stage unified Style-Bert-VITS2-RP model with decoupled speaker & emotion/tempo buses."""

    def __init__(
        self,
        base_model: nn.Module,
        *,
        prosody_dim: int = PROSODY_DIM,
        adapter_hidden_dim: int = 256,
        pause_compress_power: float = 1.35,
        token_bert_dropout: float = 0.0,
    ) -> None:
        super().__init__()
        self.base = base_model
        self.prosody_dim = int(prosody_dim)
        self.pause_compress_power = float(pause_compress_power)
        self.token_bert_dropout = float(token_bert_dropout)

        gin_channels = int(getattr(base_model, "gin_channels", 512))
        hidden_channels = int(getattr(base_model, "hidden_channels", 192))
        sdp_channels = int(getattr(base_model.sdp, "filter_channels", hidden_channels))
        dp_channels = int(getattr(base_model.dp, "in_channels", hidden_channels))

        self.prior_film = BiasFreeZeroInitAdapter(
            in_dim=self.prosody_dim,
            hidden_dim=adapter_hidden_dim,
            out_dim=hidden_channels * 2,
        )
        self.sdp_style_cond = BiasFreeZeroInitAdapter(
            in_dim=self.prosody_dim,
            hidden_dim=adapter_hidden_dim,
            out_dim=sdp_channels,
        )
        self.dp_style_cond = BiasFreeZeroInitAdapter(
            in_dim=self.prosody_dim,
            hidden_dim=adapter_hidden_dim,
            out_dim=dp_channels,
        )
        self.flow_style_adapter = BiasFreeZeroInitAdapter(
            in_dim=self.prosody_dim,
            hidden_dim=adapter_hidden_dim,
            out_dim=gin_channels,
        )
        self.register_buffer(
            "s_neutral_mean",
            torch.zeros((1, self.prosody_dim), dtype=torch.float32),
            persistent=True,
        )

    def reset_base_style_proj_zero(self) -> None:
        """Zero-initialize `base.enc_p.style_proj` after warm-starting so Step 0 is exact L1."""
        sp = self.base.enc_p.style_proj
        nn.init.zeros_(sp.weight)
        if sp.bias is not None:
            nn.init.zeros_(sp.bias)

    @property
    def inter_channels(self) -> int:
        return int(self.base.inter_channels)

    @property
    def gin_channels(self) -> int:
        return int(self.base.gin_channels)

    @property
    def enc_p(self) -> nn.Module:
        return self.base.enc_p

    @property
    def dec(self) -> nn.Module:
        return self.base.dec

    @property
    def use_noise_scaled_mas(self) -> bool:
        return bool(getattr(self.base, "use_noise_scaled_mas", False))

    @property
    def mas_noise_scale_initial(self) -> float:
        return float(getattr(self.base, "mas_noise_scale_initial", 0.01))

    @property
    def noise_scale_delta(self) -> float:
        return float(getattr(self.base, "noise_scale_delta", 2e-6))

    @property
    def current_mas_noise_scale(self) -> float:
        return float(getattr(self.base, "current_mas_noise_scale", 0.01))

    @current_mas_noise_scale.setter
    def current_mas_noise_scale(self, value: float) -> None:
        self.base.current_mas_noise_scale = float(value)

    def prepare_s_eff(
        self,
        style_vec: torch.Tensor,
        *,
        emotion_intensity: float | torch.Tensor = 1.0,
        style_drop_mask: torch.Tensor | None = None,
        speaking_rate_z_offset: float = 0.0,
    ) -> torch.Tensor:
        """Apply CFG dropout (training) or intensity scaling + speaking-rate steering (inference)."""
        s0 = self.s_neutral_mean.to(device=style_vec.device, dtype=style_vec.dtype)
        if isinstance(emotion_intensity, torch.Tensor):
            inten = emotion_intensity.to(device=style_vec.device, dtype=style_vec.dtype).view(-1, 1)
        else:
            inten = float(emotion_intensity)
        s_eff = s0 + inten * (style_vec - s0)
        if style_drop_mask is not None:
            keep = (~style_drop_mask.bool()).to(s_eff.dtype).view(-1, 1)
            s_eff = s0 + keep * (s_eff - s0)
        if speaking_rate_z_offset != 0.0:
            s_eff = s_eff.clone()
            s_eff[:, IDX_SPEAKING_RATE] = s_eff[:, IDX_SPEAKING_RATE] + float(speaking_rate_z_offset)
        return s_eff

    def encode_text_styled(
        self,
        x: torch.Tensor,
        x_lengths: torch.Tensor,
        tone: torch.Tensor,
        language: torch.Tensor,
        bert_or_192: torch.Tensor,
        s_eff: torch.Tensor,
        g_spk: torch.Tensor,
        *,
        pre_fused_192: bool = False,
    ) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor]:
        """Run `TextEncoder` + `prior_film` producing `(h_mod, m_p, logs_p, x_mask)`."""
        enc_p = self.base.enc_p
        if pre_fused_192:
            bert_emb = bert_or_192.transpose(1, 2)
        else:
            bert_emb = enc_p.bert_proj(bert_or_192).transpose(1, 2)
            if self.training and self.token_bert_dropout > 0.0:
                keep_prob = max(0.1, 1.0 - float(self.token_bert_dropout))
                drop_mask = (
                    torch.rand(
                        bert_emb.size(0),
                        bert_emb.size(1),
                        1,
                        device=bert_emb.device,
                    )
                    < keep_prob
                ).to(bert_emb.dtype) / keep_prob
                bert_emb = bert_emb * drop_mask

        style_emb = enc_p.style_proj(s_eff.unsqueeze(1).to(enc_p.style_proj.weight.dtype))
        h = (
            enc_p.emb(x)
            + enc_p.tone_emb(tone)
            + enc_p.language_emb(language)
            + bert_emb
            + style_emb
        ) * math.sqrt(enc_p.hidden_channels)
        h = torch.transpose(h, 1, -1)

        max_len = x.size(1)
        seq = torch.arange(max_len, dtype=x_lengths.dtype, device=x_lengths.device)
        x_mask = (seq.unsqueeze(0) < x_lengths.unsqueeze(1)).unsqueeze(1).to(h.dtype)

        h = enc_p.encoder(h * x_mask, x_mask, g=g_spk)

        film_params = self.prior_film(s_eff.to(h.dtype))
        d_gamma, d_beta = torch.chunk(film_params, 2, dim=-1)
        h_mod = (h * (1.0 + d_gamma.unsqueeze(-1)) + d_beta.unsqueeze(-1)) * x_mask

        stats = enc_p.proj(h_mod) * x_mask
        m_p, logs_p = torch.split(stats, enc_p.out_channels, dim=1)
        return h_mod, m_p, logs_p, x_mask

    def forward_dp_styled(
        self,
        enc_x: torch.Tensor,
        x_mask: torch.Tensor,
        g_spk: torch.Tensor,
        s_eff: torch.Tensor,
    ) -> torch.Tensor:
        """Deterministic `DurationPredictor` with NON-detached `dp_style_cond(s_eff)`."""
        dp = self.base.dp
        h = torch.detach(enc_x)
        if g_spk is not None and dp.gin_channels != 0:
            h = h + dp.cond(torch.detach(g_spk))
        h = h + self.dp_style_cond(s_eff.to(h.dtype)).unsqueeze(-1)
        h = dp.conv_1(h * x_mask)
        h = torch.relu(h)
        h = dp.norm_1(h)
        h = dp.drop(h)
        h = dp.conv_2(h * x_mask)
        h = torch.relu(h)
        h = dp.norm_2(h)
        h = dp.drop(h)
        h = dp.proj(h * x_mask)
        return h * x_mask

    def forward_sdp_styled(
        self,
        enc_x: torch.Tensor,
        x_mask: torch.Tensor,
        w: torch.Tensor | None = None,
        *,
        g_spk: torch.Tensor,
        s_eff: torch.Tensor,
        reverse: bool = False,
        noise_scale: float | torch.Tensor = 1.0,
    ) -> torch.Tensor:
        """`StochasticDurationPredictor` with NON-detached `sdp_style_cond(s_eff)`."""
        sdp = self.base.sdp
        h = sdp.pre(torch.detach(enc_x))
        if g_spk is not None and sdp.gin_channels != 0:
            h = h + sdp.cond(torch.detach(g_spk))
        h = h + self.sdp_style_cond(s_eff.to(h.dtype)).unsqueeze(-1)
        h = sdp.convs(h, x_mask)
        h = sdp.proj(h) * x_mask

        if not reverse:
            assert w is not None
            flows = sdp.flows
            logdet_tot_q = 0.0
            h_w = sdp.post_pre(w)
            h_w = sdp.post_convs(h_w, x_mask)
            h_w = sdp.post_proj(h_w) * x_mask
            e_q = torch.randn(w.size(0), 2, w.size(2), device=h.device, dtype=h.dtype) * x_mask
            z_q = e_q
            for flow in sdp.post_flows:
                z_q, logdet_q = flow(z_q, x_mask, g=(h + h_w))
                logdet_tot_q = logdet_tot_q + logdet_q
            z_u, z1 = torch.split(z_q, [1, 1], 1)
            u = torch.sigmoid(z_u) * x_mask
            z0 = (w - u) * x_mask
            logdet_tot_q = logdet_tot_q + torch.sum(
                (F.logsigmoid(z_u) + F.logsigmoid(-z_u)) * x_mask, [1, 2]
            )
            logq = (
                torch.sum(-0.5 * (math.log(2 * math.pi) + (e_q**2)) * x_mask, [1, 2])
                - logdet_tot_q
            )

            logdet_tot = 0.0
            z0, logdet = sdp.log_flow(z0, x_mask)
            logdet_tot = logdet_tot + logdet
            z = torch.cat([z0, z1], 1)
            for flow in flows:
                z, logdet = flow(z, x_mask, g=h, reverse=False)
                logdet_tot = logdet_tot + logdet
            nll = (
                torch.sum(0.5 * (math.log(2 * math.pi) + (z**2)) * x_mask, [1, 2])
                - logdet_tot
            )
            return nll + logq

        flows_rev = list(reversed(sdp.flows))
        flows_rev = flows_rev[:-2] + [flows_rev[-1]]
        ns = noise_scale.to(h.dtype) if isinstance(noise_scale, torch.Tensor) else float(noise_scale)
        z = torch.randn(h.size(0), 2, h.size(2), device=h.device, dtype=h.dtype) * ns
        for flow in flows_rev:
            z = flow(z, x_mask, g=h, reverse=True)
        z0, _z1 = torch.split(z, [1, 1], 1)
        return z0

    def compute_g_flow(self, g_spk: torch.Tensor, s_eff: torch.Tensor) -> torch.Tensor:
        delta = self.flow_style_adapter(s_eff.to(g_spk.dtype)).unsqueeze(-1)
        return g_spk + delta

    def sample_prior_latent_aligned(
        self,
        m_p_exp: torch.Tensor,
        logs_p_exp: torch.Tensor,
        y_mask: torch.Tensor,
        g_spk: torch.Tensor,
        s_eff: torch.Tensor,
        *,
        noise_scale: float = 0.55,
    ) -> torch.Tensor:
        """Sample aligned prior latent and invert `Flow` under `g_flow(s_eff)` preserving gradients."""
        noise = torch.randn_like(m_p_exp)
        z_p_prior = (
            m_p_exp + noise * torch.exp(torch.clamp(logs_p_exp, -6.0, 4.0)) * float(noise_scale)
        ) * y_mask
        g_flow = self.compute_g_flow(g_spk, s_eff)
        flow_dtype = next(self.base.flow.parameters()).dtype
        z_prior = self.base.flow(
            z_p_prior.to(flow_dtype),
            y_mask.to(flow_dtype),
            g=g_flow.to(flow_dtype),
            reverse=True,
        )
        return z_prior * y_mask.to(z_prior.dtype)

    def forward(
        self,
        x: torch.Tensor,
        x_lengths: torch.Tensor,
        y: torch.Tensor,
        y_lengths: torch.Tensor,
        sid: torch.Tensor,
        tone: torch.Tensor,
        language: torch.Tensor,
        bert: torch.Tensor,
        style_vec: torch.Tensor,
        *,
        style_drop_mask: torch.Tensor | None = None,
        emotion_intensity: float = 1.0,
    ) -> tuple[Any, ...]:
        from style_bert_vits2_rp.models import commons, monotonic_alignment

        g_spk = self.base.emb_g(sid).unsqueeze(-1)
        s_eff = self.prepare_s_eff(
            style_vec,
            emotion_intensity=emotion_intensity,
            style_drop_mask=style_drop_mask,
        )

        enc_x, m_p, logs_p, x_mask = self.encode_text_styled(
            x, x_lengths, tone, language, bert, s_eff, g_spk, pre_fused_192=False
        )

        # Posterior encoder ONLY sees speaker `g_spk` (zero posterior shortcut for `s_eff`!)
        z, m_q, logs_q, y_mask = self.base.enc_q(y, y_lengths, g=g_spk)
        g_flow = self.compute_g_flow(g_spk, s_eff)
        z_p = self.base.flow(z, y_mask, g=g_flow)

        with torch.no_grad():
            s_p_sq_r = torch.exp(-2 * logs_p)
            neg_cent1 = torch.sum(-0.5 * math.log(2 * math.pi) - logs_p, [1], keepdim=True)
            neg_cent2 = torch.matmul(-0.5 * (z_p**2).transpose(1, 2), s_p_sq_r)
            neg_cent3 = torch.matmul(z_p.transpose(1, 2), (m_p * s_p_sq_r))
            neg_cent4 = torch.sum(-0.5 * (m_p**2) * s_p_sq_r, [1], keepdim=True)
            neg_cent = neg_cent1 + neg_cent2 + neg_cent3 + neg_cent4
            if self.base.use_noise_scaled_mas:
                epsilon = (
                    torch.std(neg_cent)
                    * torch.randn_like(neg_cent)
                    * self.base.current_mas_noise_scale
                )
                neg_cent = neg_cent + epsilon
            attn_mask = torch.unsqueeze(x_mask, 2) * torch.unsqueeze(y_mask, -1)
            attn = (
                monotonic_alignment.maximum_path(neg_cent, attn_mask.squeeze(1))
                .unsqueeze(1)
                .detach()
            )

        w = attn.sum(2)
        l_length_sdp = self.forward_sdp_styled(
            enc_x, x_mask, w, g_spk=g_spk, s_eff=s_eff, reverse=False
        ) / torch.sum(x_mask)
        logw_ = torch.log(w + 1e-6) * x_mask
        logw = self.forward_dp_styled(enc_x, x_mask, g_spk, s_eff)
        l_length_dp = torch.sum((logw - logw_) ** 2, [1, 2]) / torch.sum(x_mask)
        l_length = l_length_dp + l_length_sdp

        m_p_exp = torch.matmul(attn.squeeze(1), m_p.transpose(1, 2)).transpose(1, 2)
        logs_p_exp = torch.matmul(attn.squeeze(1), logs_p.transpose(1, 2)).transpose(1, 2)

        z_slice, ids_slice = commons.rand_slice_segments(z, y_lengths, self.base.segment_size)
        # HiFi-GAN vocoder ONLY sees pure `g_spk` so Elaina's vocal-tract timbre stays rock-solid
        o = self.base.dec(z_slice, g=g_spk)

        return (
            o,
            l_length,
            attn,
            ids_slice,
            x_mask,
            y_mask,
            (z, z_p, m_p_exp, logs_p_exp, m_q, logs_q),
            (enc_x, logw, logw_),
            g_spk,
        )

    @torch.inference_mode()
    def infer(
        self,
        x: torch.Tensor,
        x_lengths: torch.Tensor,
        sid: torch.Tensor,
        tone: torch.Tensor,
        language: torch.Tensor,
        bert: torch.Tensor,
        style_vec: torch.Tensor,
        *,
        emotion_intensity: float = 1.0,
        speaking_rate_z_offset: float = 0.0,
        noise_scale: float = 0.6,
        length_scale: float = 1.0,
        noise_scale_w: float = 0.8,
        max_len: int | None = None,
        sdp_ratio: float = 0.25,
        use_cumulative_rounding: bool = True,
    ) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor, tuple[torch.Tensor, ...]]:
        g_spk = self.base.emb_g(sid).unsqueeze(-1)
        s_eff = self.prepare_s_eff(
            style_vec,
            emotion_intensity=emotion_intensity,
            speaking_rate_z_offset=speaking_rate_z_offset,
        )
        enc_x, m_p, logs_p, x_mask = self.encode_text_styled(
            x, x_lengths, tone, language, bert, s_eff, g_spk, pre_fused_192=False
        )

        logw = self.forward_sdp_styled(
            enc_x, x_mask, g_spk=g_spk, s_eff=s_eff, reverse=True, noise_scale=noise_scale_w
        ) * float(sdp_ratio) + self.forward_dp_styled(enc_x, x_mask, g_spk, s_eff) * (
            1.0 - float(sdp_ratio)
        )

        orig_dtype = enc_x.dtype
        logw_fp32 = logw.float()
        x_mask_fp32 = x_mask.float()
        m_p_fp32 = m_p.float()
        logs_p_fp32 = logs_p.float()

        w_raw = torch.exp(logw_fp32) * x_mask_fp32
        if use_cumulative_rounding:
            w_int = compute_durations_rounded(
                w_raw,
                x,
                x_mask_fp32,
                length_scale=length_scale,
                pause_compress_power=self.pause_compress_power,
            )
        else:
            w_int = torch.ceil(w_raw * float(length_scale))

        y_lengths = torch.clamp_min(torch.sum(w_int, [1, 2]), 1).long()
        max_y = int(y_lengths.max().item())
        y_seq = torch.arange(max_y, dtype=y_lengths.dtype, device=y_lengths.device)
        y_mask = (y_seq.unsqueeze(0) < y_lengths.unsqueeze(1)).unsqueeze(1).to(torch.float32)

        # Monotonic path generation supporting w_int >= 0 on interspersed blank tokens
        cum_dur = torch.cumsum(w_int.squeeze(1), dim=1)
        cum_prev = torch.cat([torch.zeros_like(cum_dur[:, :1]), cum_dur[:, :-1]], dim=1)
        y_idx = y_seq.view(1, 1, -1).to(cum_dur.dtype)
        attn = ((y_idx >= cum_prev.unsqueeze(-1)) & (y_idx < cum_dur.unsqueeze(-1))).to(
            torch.float32
        )
        attn = (attn * x_mask_fp32.transpose(1, 2) * y_mask).unsqueeze(1)  # [B, 1, T_p, T_y]

        m_p_exp = torch.matmul(attn.squeeze(1).transpose(1, 2), m_p_fp32.transpose(1, 2)).transpose(
            1, 2
        )
        logs_p_exp = torch.matmul(
            attn.squeeze(1).transpose(1, 2), logs_p_fp32.transpose(1, 2)
        ).transpose(1, 2)
        z_p = m_p_exp + torch.randn_like(m_p_exp) * torch.exp(logs_p_exp) * float(noise_scale)

        g_flow = self.compute_g_flow(g_spk, s_eff)
        z = self.base.flow(
            z_p.to(orig_dtype), y_mask.to(orig_dtype), g=g_flow.to(orig_dtype), reverse=True
        )

        dec_dtype = next(self.base.dec.parameters()).dtype
        z_dec = (z * y_mask)[:, :, :max_len].to(dec_dtype)
        o = self.base.dec(z_dec, g=g_spk.to(dec_dtype))
        return o, attn, y_mask, (z, z_p, m_p, logs_p)
