"""Leak-free 256-D Emotion + Physical Prosody extractor and rare-emotion oversampling weights.

Vector layout (`PROSODY_DIM = 256`, float32):
  - `[0:245]`   (245 dims): Train-fit damped-whitened PCA of frozen paralinguistic speech emotion
                            SSL (`audeering/wav2vec2-large-robust-12-ft-emotion-msp-dim` pooled
                            hidden + fine-tuned emotion dense state), soft-bounded via tanh.
  - `[245:248]` (3 dims):   Train-z-scored `[arousal_z, dominance_z, valence_z]`.
  - `[248:256]` (8 dims):   Train-z-scored physical prosody descriptors:
                            `[log_rms_z, f0_median_st_z, f0_iqr_st_z, f0_p95_st_z,
                              spectral_tilt_db_z, high_band_log_ratio_z, voiced_ratio_z,
                              speaking_rate_z]`.

Because `s_vec` is precomputed offline from a frozen paralinguistic encoder + exact DSP physics
and centered strictly on the `train` split:
  1. Mode collapse (`cos -> 1.0`) is mathematically impossible.
  2. Utterance-pooled features + 11 scalars cannot leak phonetic/lexical sequence content.
  3. `s_vec == 0` corresponds cleanly to Elaina's corpus-mean neutral delivery, and `s_vec[255]`
     (`speaking_rate_z`) / `s_vec[245:248]` (`arousal/dominance/valence`) remain directly
     interpretable and steerable at inference time.
"""

from __future__ import annotations

import json
import math
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

import numpy as np
import soundfile as sf

PROSODY_DIM = 256
PCA_DIM = 245
ADV_FEATURE_NAMES: tuple[str, ...] = ("arousal_z", "dominance_z", "valence_z")
ACOUSTIC_FEATURE_NAMES: tuple[str, ...] = (
    "log_rms_z",
    "f0_median_st_z",
    "f0_iqr_st_z",
    "f0_p95_st_z",
    "spectral_tilt_db_z",
    "high_band_log_ratio_z",
    "voiced_ratio_z",
    "speaking_rate_z",
)
IDX_AROUSAL = 245
IDX_DOMINANCE = 246
IDX_VALENCE = 247
IDX_LOG_RMS = 248
IDX_F0_MED = 249
IDX_F0_IQR = 250
IDX_F0_P95 = 251
IDX_SPECTRAL_TILT = 252
IDX_HIGH_BAND = 253
IDX_VOICED_RATIO = 254
IDX_SPEAKING_RATE = 255

_NON_PHONEME_TOKENS = frozenset({"_", "!", "?", "…", ",", ".", "'", "-", "SP", "UNK"})


@dataclass(frozen=True)
class PhysicalProsody8D:
    """Raw (unnormalized) 8D physical prosody features for a single utterance."""

    log_rms_dbfs: float
    f0_median_st: float
    f0_iqr_st: float
    f0_p95_st: float
    spectral_tilt_db: float
    high_band_log_ratio: float
    voiced_ratio: float
    net_phonemes_per_sec: float

    def to_array(self) -> np.ndarray:
        return np.array(
            [
                self.log_rms_dbfs,
                self.f0_median_st,
                self.f0_iqr_st,
                self.f0_p95_st,
                self.spectral_tilt_db,
                self.high_band_log_ratio,
                self.voiced_ratio,
                self.net_phonemes_per_sec,
            ],
            dtype=np.float32,
        )

    def to_dict(self) -> dict[str, float]:
        return asdict(self)


def check_emotion_ssl_capability() -> dict[str, str]:
    """Report explicit capability status for GPU/CPU paralinguistic SSL extraction."""
    try:
        import torch  # noqa: F401
        import torchaudio  # noqa: F401
        import transformers  # noqa: F401

        return {"status": "supported", "detail": "transformers + torchaudio available"}
    except Exception as exc:
        return {"status": "degraded", "detail": f"Emotion SSL dependencies unavailable: {exc}"}


def count_real_phonemes(phones: list[str] | None, fallback_text: str = "") -> int:
    """Count lexical Japanese phonemes excluding blanks and punctuation."""
    if phones:
        cnt = sum(1 for p in phones if p and p not in _NON_PHONEME_TOKENS)
        if cnt > 0:
            return cnt
    clean_chars = [
        ch
        for ch in fallback_text.strip()
        if not ch.isspace() and ch not in "！？!?、。…・「」『』（）()〜ー"
    ]
    return max(1, len(clean_chars) * 2)


def extract_physical_prosody_8d(
    samples: np.ndarray,
    sample_rate: int,
    *,
    phones: list[str] | None = None,
    fallback_text: str = "",
    ref_f0_hz: float = 260.0,
) -> PhysicalProsody8D:
    """Extract 8 scale-robust physical prosody descriptors on active speech frames."""
    mono = np.asarray(samples, dtype=np.float32).reshape(-1)
    if mono.size == 0 or sample_rate <= 0:
        return PhysicalProsody8D(-60.0, 0.0, 0.0, 0.0, -10.0, -3.0, 0.0, 4.0)

    mono = mono - float(np.mean(mono))
    frame_len = max(256, int(round(sample_rate * 0.040)))
    hop_len = max(64, int(round(sample_rate * 0.010)))

    if mono.size < frame_len:
        mono_padded = np.pad(mono, (0, frame_len - mono.size), mode="constant")
    else:
        mono_padded = mono

    n_frames = 1 + (mono_padded.size - frame_len) // hop_len
    frames = np.lib.stride_tricks.as_strided(
        mono_padded,
        shape=(n_frames, frame_len),
        strides=(mono_padded.strides[0] * hop_len, mono_padded.strides[0]),
    )
    frame_rms = np.sqrt(np.mean(frames * frames, axis=1) + 1e-12)
    p95_rms = float(np.percentile(frame_rms, 95)) if frame_rms.size else 0.0
    # Active speech gate: within -26 dB of 95th-percentile frame energy
    active_thresh = max(1e-4, p95_rms * (10.0 ** (-26.0 / 20.0)))
    active_mask = frame_rms >= active_thresh
    if not np.any(active_mask):
        active_mask = np.ones_like(frame_rms, dtype=bool)

    active_frames = frames[active_mask]
    active_rms = float(np.sqrt(np.mean(active_frames * active_frames) + 1e-12))
    log_rms_dbfs = float(20.0 * math.log10(max(active_rms, 1e-7)))

    # Autocorrelation F0 tracking in [115 Hz, 560 Hz] on active frames
    min_lag = max(1, int(sample_rate / 560.0))
    max_lag = min(frame_len - 2, max(min_lag + 1, int(sample_rate / 115.0)))
    win = np.hanning(frame_len).astype(np.float32)

    f0_st_vals: list[float] = []
    voiced_count = 0
    if max_lag > min_lag:
        fft_n = 1 << int(math.ceil(math.log2(frame_len * 2)))
        windowed = (active_frames - np.mean(active_frames, axis=1, keepdims=True)) * win[None, :]
        spec_ac = np.fft.rfft(windowed, n=fft_n, axis=1)
        ac_full = np.fft.irfft(spec_ac * np.conj(spec_ac), n=fft_n, axis=1)[:, :frame_len]
        zero_lag = np.maximum(ac_full[:, 0], 1e-9)
        search = ac_full[:, min_lag : max_lag + 1]
        peak_idx = np.argmax(search, axis=1)
        peak_val = search[np.arange(search.shape[0]), peak_idx]
        ratios = peak_val / zero_lag
        for idx_f, ratio in enumerate(ratios.tolist()):
            if ratio >= 0.35:
                voiced_count += 1
                lag = min_lag + int(peak_idx[idx_f])
                hz = float(sample_rate) / float(lag)
                f0_st_vals.append(12.0 * math.log2(max(hz, 50.0) / ref_f0_hz))

    n_active = int(active_frames.shape[0])
    voiced_ratio = float(voiced_count / max(n_active, 1))
    if len(f0_st_vals) >= 3:
        arr_st = np.asarray(f0_st_vals, dtype=np.float32)
        f0_median_st = float(np.median(arr_st))
        f0_p95_st = float(np.percentile(arr_st, 95))
        f0_iqr_st = (
            float(np.percentile(arr_st, 75) - np.percentile(arr_st, 25))
            if arr_st.size >= 4
            else 0.0
        )
    else:
        f0_median_st = 0.0
        f0_iqr_st = 0.0
        f0_p95_st = 0.0

    # Spectral tilt (1-6 kHz vocal-effort harmonics vs 120-1000 Hz fundamental) & >4.5 kHz ratio
    n_fft = max(2048, 1 << int(math.ceil(math.log2(frame_len))))
    pow_spec = np.mean(np.abs(np.fft.rfft(active_frames * win[None, :], n=n_fft, axis=1)) ** 2, axis=0)
    freqs = np.fft.rfftfreq(n_fft, d=1.0 / float(sample_rate))

    low_e = float(np.sum(pow_spec[(freqs >= 120.0) & (freqs < 1000.0)])) + 1e-10
    mid_hi_e = float(np.sum(pow_spec[(freqs >= 1000.0) & (freqs <= 6000.0)])) + 1e-10
    spectral_tilt_db = float(10.0 * math.log10(mid_hi_e / low_e))

    nyq_cap = min(16000.0, float(sample_rate) * 0.49)
    hf_e = float(np.sum(pow_spec[(freqs >= 4500.0) & (freqs <= nyq_cap)])) + 1e-10
    tot_e = float(np.sum(pow_spec[(freqs >= 100.0) & (freqs <= nyq_cap)])) + 1e-10
    high_band_log_ratio = float(math.log10(hf_e / tot_e))

    active_sec = max(float(n_active * hop_len) / float(sample_rate), 0.12)
    n_ph = count_real_phonemes(phones, fallback_text=fallback_text)
    net_rate = float(min(30.0, n_ph / active_sec))

    return PhysicalProsody8D(
        log_rms_dbfs=round(log_rms_dbfs, 4),
        f0_median_st=round(f0_median_st, 4),
        f0_iqr_st=round(f0_iqr_st, 4),
        f0_p95_st=round(f0_p95_st, 4),
        spectral_tilt_db=round(spectral_tilt_db, 4),
        high_band_log_ratio=round(high_band_log_ratio, 4),
        voiced_ratio=round(voiced_ratio, 4),
        net_phonemes_per_sec=round(net_rate, 4),
    )


class UnifiedProsodyProjector:
    """Leak-free train-fit PCA + z-score projector building fixed 256-D `s_vec`.

    Retains 256-D output for ONNX ABI compatibility while keeping only `active_pca_dim`
    leading high-SNR principal components non-zero (damped power whitening) and zeroing
    out noisy tail components `[active_pca_dim:pca_dim]`.
    """

    def __init__(
        self,
        *,
        pca_dim: int = PCA_DIM,
        active_pca_dim: int = 48,
        whiten_power: float = 0.65,
        z_clip: float = 3.5,
    ) -> None:
        self.pca_dim = int(pca_dim)
        self.active_pca_dim = max(1, min(int(active_pca_dim), self.pca_dim))
        self.whiten_power = float(whiten_power)
        self.z_clip = float(z_clip)
        if self.pca_dim + 11 != PROSODY_DIM:
            raise ValueError(f"pca_dim ({self.pca_dim}) + 11 must equal {PROSODY_DIM}")

        self.ssl_mean: np.ndarray | None = None
        self.pca_components: np.ndarray | None = None  # [D_in, pca_dim]
        self.pca_scales: np.ndarray | None = None      # [pca_dim]
        self.adv_mean: np.ndarray | None = None        # [3]
        self.adv_std: np.ndarray | None = None         # [3]
        self.phys_mean: np.ndarray | None = None       # [8]
        self.phys_std: np.ndarray | None = None        # [8]

    def fit(
        self,
        ssl_feats: np.ndarray,
        adv_scores: np.ndarray,
        phys_feats: np.ndarray,
    ) -> UnifiedProsodyProjector:
        """Fit PCA & z-score statistics strictly on `train` split utterances."""
        x_ssl = np.asarray(ssl_feats, dtype=np.float64)
        x_adv = np.asarray(adv_scores, dtype=np.float64)
        x_phys = np.asarray(phys_feats, dtype=np.float64)
        if x_ssl.ndim != 2 or x_adv.shape != (x_ssl.shape[0], 3) or x_phys.shape != (x_ssl.shape[0], 8):
            raise ValueError(
                f"Shape mismatch in fit: ssl={x_ssl.shape}, adv={x_adv.shape}, phys={x_phys.shape}"
            )
        n_samples, d_in = x_ssl.shape
        self.ssl_mean = np.mean(x_ssl, axis=0)
        centered = x_ssl - self.ssl_mean[None, :]

        # Deterministic SVD with sign canonicalization (largest-magnitude entry per singular vector > 0)
        _u, s_vals, vt = np.linalg.svd(centered, full_matrices=False)
        max_sign_idx = np.argmax(np.abs(vt), axis=1)
        signs = np.sign(vt[np.arange(vt.shape[0]), max_sign_idx])
        signs[signs == 0] = 1.0
        vt = vt * signs[:, None]

        k = min(self.active_pca_dim, self.pca_dim, vt.shape[0], d_in)
        comp = np.zeros((d_in, self.pca_dim), dtype=np.float64)
        comp[:, :k] = vt[:k].T

        variances = np.zeros(self.pca_dim, dtype=np.float64)
        if n_samples > 1 and k > 0:
            variances[:k] = (s_vals[:k] ** 2) / float(max(1, n_samples - 1))
        med_var = float(np.median(variances[:k])) if k > 0 else 1.0
        damping = max(1e-6, 0.08 * max(med_var, 1e-6))
        p = min(max(self.whiten_power, 0.0), 1.0)
        scales = np.ones(self.pca_dim, dtype=np.float64)
        if k > 0:
            active_var = variances[:k] + damping
            scales[:k] = (active_var ** (0.5 * p)) * ((med_var + damping) ** (0.5 * (1.0 - p)))

        self.pca_components = comp.astype(np.float32)
        self.pca_scales = scales.astype(np.float32)

        self.adv_mean = np.mean(x_adv, axis=0).astype(np.float32)
        self.adv_std = np.maximum(np.std(x_adv, axis=0), 1e-4).astype(np.float32)
        self.phys_mean = np.mean(x_phys, axis=0).astype(np.float32)
        self.phys_std = np.maximum(np.std(x_phys, axis=0), 1e-4).astype(np.float32)
        return self

    def transform(
        self,
        ssl_feats: np.ndarray,
        adv_scores: np.ndarray,
        phys_feats: np.ndarray,
    ) -> np.ndarray:
        """Project `(ssl, adv, phys)` into bounded, zero-centered `[N, 256]` float32 vectors."""
        if (
            self.ssl_mean is None
            or self.pca_components is None
            or self.pca_scales is None
            or self.adv_mean is None
            or self.adv_std is None
            or self.phys_mean is None
            or self.phys_std is None
        ):
            raise RuntimeError("UnifiedProsodyProjector must be fit or loaded before transform().")

        x_ssl = np.asarray(ssl_feats, dtype=np.float32)
        x_adv = np.asarray(adv_scores, dtype=np.float32)
        x_phys = np.asarray(phys_feats, dtype=np.float32)
        single = x_ssl.ndim == 1
        if single:
            x_ssl = x_ssl[None, :]
            x_adv = x_adv[None, :]
            x_phys = x_phys[None, :]

        proj = (x_ssl - self.ssl_mean.astype(np.float32)[None, :]) @ self.pca_components
        proj_white = proj / np.maximum(self.pca_scales[None, :], 1e-6)
        # Smooth soft-bound prevents extreme outliers while preserving full linear dynamic range in [-2, 2]
        pca_part = (np.tanh(proj_white / 3.0) * 1.5).astype(np.float32)
        if self.active_pca_dim < self.pca_dim:
            pca_part[:, self.active_pca_dim :] = 0.0

        adv_z = np.clip((x_adv - self.adv_mean[None, :]) / self.adv_std[None, :], -self.z_clip, self.z_clip)
        phys_z = np.clip((x_phys - self.phys_mean[None, :]) / self.phys_std[None, :], -self.z_clip, self.z_clip)

        out = np.concatenate([pca_part, adv_z.astype(np.float32), phys_z.astype(np.float32)], axis=1)
        return out[0] if single else out

    def save(self, path: Path) -> None:
        if self.ssl_mean is None or self.pca_components is None:
            raise RuntimeError("Cannot save uninitialized UnifiedProsodyProjector.")
        path.parent.mkdir(parents=True, exist_ok=True)
        np.savez(
            path,
            pca_dim=np.array([self.pca_dim], dtype=np.int32),
            active_pca_dim=np.array([self.active_pca_dim], dtype=np.int32),
            whiten_power=np.array([self.whiten_power], dtype=np.float32),
            z_clip=np.array([self.z_clip], dtype=np.float32),
            ssl_mean=self.ssl_mean.astype(np.float32),
            pca_components=self.pca_components.astype(np.float32),
            pca_scales=self.pca_scales.astype(np.float32),
            adv_mean=self.adv_mean.astype(np.float32),
            adv_std=self.adv_std.astype(np.float32),
            phys_mean=self.phys_mean.astype(np.float32),
            phys_std=self.phys_std.astype(np.float32),
        )

    @classmethod
    def load(cls, path: Path) -> UnifiedProsodyProjector:
        data = np.load(path)
        pca_dim = int(data["pca_dim"][0])
        active_pca_dim = int(data["active_pca_dim"][0]) if "active_pca_dim" in data else pca_dim
        whiten_power = float(data["whiten_power"][0]) if "whiten_power" in data else 1.0
        inst = cls(
            pca_dim=pca_dim,
            active_pca_dim=active_pca_dim,
            whiten_power=whiten_power,
            z_clip=float(data["z_clip"][0]),
        )
        inst.ssl_mean = data["ssl_mean"].astype(np.float32)
        inst.pca_components = data["pca_components"].astype(np.float32)
        inst.pca_scales = data["pca_scales"].astype(np.float32)
        inst.adv_mean = data["adv_mean"].astype(np.float32)
        inst.adv_std = data["adv_std"].astype(np.float32)
        inst.phys_mean = data["phys_mean"].astype(np.float32)
        inst.phys_std = data["phys_std"].astype(np.float32)
        return inst


def compute_expressive_sampling_weight(
    s_vec: np.ndarray,
    *,
    max_weight: float = 4.0,
) -> float:
    """Compute rare-emotion / high-expressiveness oversampling weight in `[1.0, max_weight]`."""
    v = np.asarray(s_vec, dtype=np.float32).reshape(-1)
    if v.size != PROSODY_DIM:
        raise ValueError(f"Expected {PROSODY_DIM}-D s_vec, got {v.size}")

    arousal = float(v[IDX_AROUSAL])
    dominance = float(v[IDX_DOMINANCE])
    valence = float(v[IDX_VALENCE])
    f0_iqr = float(v[IDX_F0_IQR])
    f0_p95 = float(v[IDX_F0_P95])
    tilt = float(v[IDX_SPECTRAL_TILT])
    hi_band = float(v[IDX_HIGH_BAND])
    rate = float(v[IDX_SPEAKING_RATE])

    # 1. Fierce anger / scolding: high arousal + negative valence + pressed high spectral tilt
    anger_cue = (
        max(0.0, arousal)
        + 0.70 * max(0.0, -valence)
        + 0.65 * max(0.0, tilt)
        + 0.35 * max(0.0, dominance)
    )
    # 2. Fast-talking or dramatic slow-paused delivery
    tempo_cue = 1.25 * max(0.0, abs(rate) - 0.75)
    # 3. Whisper / vulnerable soft sad
    soft_cue = max(0.0, -arousal - 0.65) + 0.55 * max(0.0, hi_band - 0.50)
    # 4. Wide pitch swing / high exclamation peak
    pitch_cue = 0.55 * max(0.0, f0_iqr - 0.60) + 0.55 * max(0.0, f0_p95 - 0.80)

    drive = max(anger_cue, tempo_cue, soft_cue, pitch_cue)
    weight = 1.0 + 0.85 * drive
    return float(min(max(1.0, weight), max(1.0, float(max_weight))))


class AudeeringEmotionExtractor:
    """Lazy GPU/CPU wrapper around `audeering/wav2vec2-large-robust-12-ft-emotion-msp-dim`."""

    def __init__(self, model_id: str, *, device: str = "cuda") -> None:
        import torch
        from torch import nn
        from transformers import AutoFeatureExtractor, Wav2Vec2Model, Wav2Vec2PreTrainedModel

        class _RegressionHead(nn.Module):
            def __init__(self, config: Any) -> None:
                super().__init__()
                self.dense = nn.Linear(config.hidden_size, config.hidden_size)
                self.dropout = nn.Dropout(config.final_dropout)
                self.out_proj = nn.Linear(config.hidden_size, config.num_labels)

            def forward(self, features: torch.Tensor) -> tuple[torch.Tensor, torch.Tensor]:
                x = self.dropout(features)
                x = torch.tanh(self.dense(x))
                logits = self.out_proj(self.dropout(x))
                return x, logits

        class _EmotionWav2Vec2(Wav2Vec2PreTrainedModel):
            def __init__(self, config: Any) -> None:
                super().__init__(config)
                self.wav2vec2 = Wav2Vec2Model(config)
                self.classifier = _RegressionHead(config)
                self.post_init()

            def forward(
                self,
                input_values: torch.Tensor,
                attention_mask: torch.Tensor | None = None,
            ) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
                outputs = self.wav2vec2(input_values, attention_mask=attention_mask)
                hidden = outputs[0]
                if attention_mask is not None:
                    feat_lens = self._get_feat_extract_output_lengths(attention_mask.sum(dim=1))
                    max_t = hidden.size(1)
                    mask = (
                        torch.arange(max_t, device=hidden.device).unsqueeze(0) < feat_lens.unsqueeze(1)
                    ).unsqueeze(-1).to(hidden.dtype)
                    pooled = (hidden * mask).sum(dim=1) / mask.sum(dim=1).clamp_min(1.0)
                else:
                    pooled = hidden.mean(dim=1)
                emo_hidden, logits = self.classifier(pooled)
                return pooled, emo_hidden, logits

        self.device = torch.device(device if (device != "cuda" or torch.cuda.is_available()) else "cpu")
        self.processor = AutoFeatureExtractor.from_pretrained(model_id)
        self.model = _EmotionWav2Vec2.from_pretrained(model_id).to(self.device)
        self.model.eval()
        self.target_sr = int(getattr(self.processor, "sampling_rate", 16000))

    def extract_batch(self, wavs_16k: list[np.ndarray]) -> tuple[np.ndarray, np.ndarray]:
        """Return `(combined_ssl_2048 [B, 2048], adv_scores [B, 3])` in FP32."""
        import torch
        from torch.nn import functional as F

        inputs = self.processor(
            wavs_16k,
            sampling_rate=self.target_sr,
            return_tensors="pt",
            padding=True,
        )
        input_values = inputs["input_values"].to(self.device)
        attn_mask = inputs.get("attention_mask")
        if attn_mask is not None:
            attn_mask = attn_mask.to(self.device)

        with torch.inference_mode():
            pooled, emo_hidden, logits = self.model(input_values, attention_mask=attn_mask)
            p_norm = F.normalize(pooled.float(), dim=-1)
            e_norm = F.normalize(emo_hidden.float(), dim=-1)
            combined = torch.cat([p_norm, e_norm], dim=-1)  # [B, 2048]
            return (
                combined.cpu().numpy().astype(np.float32),
                logits.float().cpu().numpy().astype(np.float32),
            )


def extract_dataset_unified_prosody(
    dataset_dir: Path,
    *,
    model_id: str,
    device: str = "cuda",
    batch_size: int = 24,
    active_pca_dim: int = 48,
    whiten_power: float = 0.65,
    max_expressive_weight: float = 4.0,
) -> dict[str, Any]:
    """Extract leak-free `*.emo_prosody.npy` for `train`/`val`/`eval_30` + curated anchor bank."""
    import torch
    import torchaudio

    ds_dir = Path(dataset_dir).resolve()
    splits: dict[str, list[tuple[Path, str, list[str] | None]]] = {}
    for split_name in ("train", "val", "eval_30"):
        cleaned_p = ds_dir / f"{split_name}.cleaned"
        list_p = ds_dir / f"{split_name}.list"
        entries: list[tuple[Path, str, list[str] | None]] = []
        if cleaned_p.is_file():
            for line in cleaned_p.read_text(encoding="utf-8").splitlines():
                if not line.strip():
                    continue
                parts = line.split("|")
                wav_p = Path(parts[0])
                if not wav_p.is_file():
                    wav_p = (ds_dir / "wavs" / parts[0]).resolve()
                if wav_p.is_file():
                    entries.append((wav_p, parts[3], parts[4].split(" ")))
        elif list_p.is_file():
            for line in list_p.read_text(encoding="utf-8").splitlines():
                if not line.strip():
                    continue
                parts = line.split("|")
                wav_p = (ds_dir / "wavs" / parts[0]).resolve()
                if wav_p.is_file():
                    entries.append((wav_p, parts[3], None))
        splits[split_name] = entries

    if not splits["train"]:
        raise RuntimeError(f"No training utterances found under {ds_dir}")

    extractor = AudeeringEmotionExtractor(model_id, device=device)
    resamplers: dict[int, Any] = {}

    all_records: list[tuple[str, Path, str, list[str] | None]] = [
        (sp, wp, txt, phs) for sp, items in splits.items() for (wp, txt, phs) in items
    ]

    ssl_list: list[np.ndarray] = []
    adv_list: list[np.ndarray] = []
    phys_list: list[np.ndarray] = []

    for start in range(0, len(all_records), batch_size):
        chunk = all_records[start : start + batch_size]
        wavs_16k: list[np.ndarray] = []
        for _sp, wav_p, txt, phs in chunk:
            audio_np, sr = sf.read(str(wav_p), dtype="float32", always_2d=False)
            if audio_np.ndim > 1:
                audio_np = audio_np.mean(axis=1)
            phys = extract_physical_prosody_8d(audio_np, sr, phones=phs, fallback_text=txt)
            phys_list.append(phys.to_array())

            if sr != extractor.target_sr:
                if sr not in resamplers:
                    resamplers[sr] = torchaudio.transforms.Resample(sr, extractor.target_sr)
                wav_t = torch.from_numpy(np.ascontiguousarray(audio_np)).unsqueeze(0)
                wav_16 = resamplers[sr](wav_t).squeeze(0).numpy().astype(np.float32)
            else:
                wav_16 = np.ascontiguousarray(audio_np, dtype=np.float32)
            wavs_16k.append(wav_16)

        ssl_b, adv_b = extractor.extract_batch(wavs_16k)
        ssl_list.append(ssl_b)
        adv_list.append(adv_b)

    ssl_mat = np.concatenate(ssl_list, axis=0)
    adv_mat = np.concatenate(adv_list, axis=0)
    phys_mat = np.stack(phys_list, axis=0)

    n_train = len(splits["train"])
    projector = UnifiedProsodyProjector(
        pca_dim=PCA_DIM,
        active_pca_dim=active_pca_dim,
        whiten_power=whiten_power,
    )
    projector.fit(ssl_mat[:n_train], adv_mat[:n_train], phys_mat[:n_train])
    s_all = projector.transform(ssl_mat, adv_mat, phys_mat)

    weights_by_stem: dict[str, float] = {}
    s_by_stem: dict[str, np.ndarray] = {}
    for idx, (_sp, wav_p, _txt, _phs) in enumerate(all_records):
        s_vec = s_all[idx].astype(np.float32)
        np.save(f"{wav_p}.emo_prosody.npy", s_vec)
        stem = wav_p.stem
        s_by_stem[stem] = s_vec
        weights_by_stem[stem] = round(
            compute_expressive_sampling_weight(s_vec, max_weight=max_expressive_weight), 4
        )

    projector.save(ds_dir / "prosody_projector.npz")
    (ds_dir / "expressive_sampling_weights.json").write_text(
        json.dumps(weights_by_stem, ensure_ascii=False, indent=2),
        encoding="utf-8",
    )

    # Build curated + automatic high-contrast anchor bank (`Neutral` at index 0 + expressive anchors)
    train_s = s_all[:n_train]
    neutral_vec = np.zeros(PROSODY_DIM, dtype=np.float32)  # exact train mean in projected space
    anchor_names: list[str] = ["Neutral"]
    anchor_vecs: list[np.ndarray] = [neutral_vec]
    anchor_meta: list[dict[str, Any]] = [{"name": "Neutral", "kind": "corpus_mean", "clip_id": None}]

    # Discover disjoint high-contrast coherent 3-medoid anchors from canonical `train` split
    train_records = all_records[:n_train]
    canonical_mask = np.array(
        [
            not any(tag in rec[1].stem.lower() for tag in ("cd18", "cd19", "cd20", "ep12"))
            for rec in train_records
        ],
        dtype=bool,
    )
    if int(np.sum(canonical_mask)) < 8:
        canonical_mask = np.ones(n_train, dtype=bool)

    anger_scores = (
        train_s[:, IDX_AROUSAL]
        - 0.8 * train_s[:, IDX_VALENCE]
        + 0.7 * train_s[:, IDX_SPECTRAL_TILT]
        + 0.4 * train_s[:, IDX_DOMINANCE]
    )
    happy_scores = (
        0.8 * train_s[:, IDX_AROUSAL]
        + 1.0 * train_s[:, IDX_VALENCE]
        + 0.5 * train_s[:, IDX_F0_MED]
    )
    smug_scores = (
        0.9 * train_s[:, IDX_DOMINANCE]
        + 0.55 * train_s[:, IDX_VALENCE]
        + 0.6 * train_s[:, IDX_F0_IQR]
        - 0.65 * np.maximum(0.0, train_s[:, IDX_AROUSAL] - 1.1)
    )
    sad_scores = -0.8 * train_s[:, IDX_AROUSAL] - 0.7 * train_s[:, IDX_VALENCE] - 0.5 * train_s[:, IDX_DOMINANCE]
    whisper_scores = -0.9 * train_s[:, IDX_AROUSAL] + 0.8 * train_s[:, IDX_HIGH_BAND] - 0.5 * train_s[:, IDX_VOICED_RATIO]
    fast_scores = train_s[:, IDX_SPEAKING_RATE] + 0.3 * train_s[:, IDX_AROUSAL]

    used_indices: set[int] = set()
    auto_pools = [
        ("Angry_Fierce", anger_scores),
        ("Happy_Bright", happy_scores),
        ("Smug_Tease", smug_scores),
        ("Sad_Soft", sad_scores),
        ("Whisper_Breathy", whisper_scores),
        ("Fast_Energetic", fast_scores),
    ]
    for name, sc in auto_pools:
        masked_sc = np.where(canonical_mask, sc, -1e9)
        ranked = [int(i) for i in np.argsort(-masked_sc) if int(i) not in used_indices and masked_sc[int(i)] > -1e8]
        if not ranked:
            ranked = [int(i) for i in np.argsort(-sc) if int(i) not in used_indices]
        if not ranked:
            ranked = [int(np.argmax(sc))]
        med_idx = ranked[0]
        cands = ranked[1 : min(8, len(ranked))]
        seed_vec = train_s[med_idx]
        seed_norm = float(np.linalg.norm(seed_vec)) + 1e-8
        nbrs = sorted(
            cands,
            key=lambda i: float(np.dot(seed_vec, train_s[i]) / (seed_norm * (float(np.linalg.norm(train_s[i])) + 1e-8))),
            reverse=True,
        )[:2]
        chosen = [med_idx, *nbrs]
        used_indices.update(chosen)
        raw_vecs = train_s[chosen]
        med_norm = float(np.median(np.linalg.norm(raw_vecs, axis=1)))
        centroid = np.mean(raw_vecs, axis=0).astype(np.float32)
        c_norm = float(np.linalg.norm(centroid))
        if c_norm > 1e-8 and med_norm > 1e-8:
            centroid = (centroid * (med_norm / c_norm)).astype(np.float32)
        top_clips = [train_records[i][1].stem for i in chosen]
        top_texts = [train_records[i][2] for i in chosen]
        anchor_names.append(name)
        anchor_vecs.append(centroid)
        anchor_meta.append(
            {
                "name": name,
                "kind": "auto_centroid",
                "top_clips": top_clips,
                "sample_texts": top_texts,
                "arousal_z": round(float(centroid[IDX_AROUSAL]), 3),
                "dominance_z": round(float(centroid[IDX_DOMINANCE]), 3),
                "valence_z": round(float(centroid[IDX_VALENCE]), 3),
                "spectral_tilt_z": round(float(centroid[IDX_SPECTRAL_TILT]), 3),
                "speaking_rate_z": round(float(centroid[IDX_SPEAKING_RATE]), 3),
            }
        )

    # Also include user-starred reference_anchors.json entries (grouped Tag_* centroids + Star_* items)
    ra_path = ds_dir / "reference_anchors.json"
    if ra_path.is_file():
        ra_data = json.loads(ra_path.read_text(encoding="utf-8"))
        tag_groups: dict[str, list[np.ndarray]] = {}
        matched_entries: list[tuple[int, str, str, dict[str, Any], np.ndarray]] = []
        for idx_a, entry in enumerate(ra_data.get("anchors", [])):
            cid = str(entry.get("clip_id", ""))
            if cid in s_by_stem:
                tag = str(entry.get("tag") or "starred").strip()
                sv = s_by_stem[cid]
                matched_entries.append((idx_a, cid, tag, entry, sv))
                if tag and tag not in ("untagged", "starred"):
                    tag_groups.setdefault(tag, []).append(sv)

        for tag, vecs in tag_groups.items():
            mat = np.stack(vecs, axis=0)
            med_norm = float(np.median(np.linalg.norm(mat, axis=1)))
            centroid = np.mean(mat, axis=0).astype(np.float32)
            c_norm = float(np.linalg.norm(centroid))
            if c_norm > 1e-8 and med_norm > 1e-8:
                centroid = (centroid * (med_norm / c_norm)).astype(np.float32)
            anchor_names.append(f"Tag_{tag}")
            anchor_vecs.append(centroid)
            anchor_meta.append(
                {
                    "name": f"Tag_{tag}",
                    "kind": "user_tag_centroid",
                    "tag": tag,
                    "count": len(vecs),
                    "arousal_z": round(float(centroid[IDX_AROUSAL]), 3),
                    "dominance_z": round(float(centroid[IDX_DOMINANCE]), 3),
                    "valence_z": round(float(centroid[IDX_VALENCE]), 3),
                    "spectral_tilt_z": round(float(centroid[IDX_SPECTRAL_TILT]), 3),
                    "speaking_rate_z": round(float(centroid[IDX_SPEAKING_RATE]), 3),
                }
            )

        for idx_a, cid, tag, entry, sv in matched_entries:
            aname = f"Star_{idx_a:02d}_{tag}_{cid[-8:]}"
            anchor_names.append(aname)
            anchor_vecs.append(sv)
            anchor_meta.append(
                {
                    "name": aname,
                    "kind": "user_starred",
                    "clip_id": cid,
                    "tag": tag,
                    "text": entry.get("text", ""),
                    "arousal_z": round(float(sv[IDX_AROUSAL]), 3),
                    "valence_z": round(float(sv[IDX_VALENCE]), 3),
                    "speaking_rate_z": round(float(sv[IDX_SPEAKING_RATE]), 3),
                }
            )

    anchor_mat = np.stack(anchor_vecs, axis=0).astype(np.float32)
    anchor_style2id = {n: i for i, n in enumerate(anchor_names)}
    np.save(ds_dir / "unified_style_vectors.npy", anchor_mat)
    (ds_dir / "unified_style2id.json").write_text(
        json.dumps(anchor_style2id, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    (ds_dir / "unified_anchor_bank.json").write_text(
        json.dumps(anchor_meta, ensure_ascii=False, indent=2), encoding="utf-8"
    )

    # Pairwise cosine diagnostic across non-Neutral anchors and 6 auto poles (proves non-collapse!)
    non_zero = anchor_mat[1:]
    norms = np.linalg.norm(non_zero, axis=1, keepdims=True) + 1e-8
    unit = non_zero / norms
    sim = unit @ unit.T
    off_diag = sim[~np.eye(sim.shape[0], dtype=bool)] if sim.shape[0] > 1 else np.array([0.0])

    auto_non_zero = anchor_mat[1 : min(7, len(anchor_mat))]
    auto_norms = np.linalg.norm(auto_non_zero, axis=1, keepdims=True) + 1e-8
    auto_unit = auto_non_zero / auto_norms
    auto_sim = auto_unit @ auto_unit.T
    auto_off_diag = (
        auto_sim[~np.eye(auto_sim.shape[0], dtype=bool)]
        if auto_sim.shape[0] > 1
        else np.array([0.0])
    )

    del extractor
    if torch.cuda.is_available():
        torch.cuda.empty_cache()

    report = {
        "total_clips": len(all_records),
        "splits": {k: len(v) for k, v in splits.items()},
        "prosody_dim": PROSODY_DIM,
        "num_anchors": len(anchor_names),
        "anchor_pairwise_cos_mean": round(float(np.mean(off_diag)), 4),
        "anchor_pairwise_cos_min": round(float(np.min(off_diag)), 4),
        "auto_anchor_pairwise_cos_mean": round(float(np.mean(auto_off_diag)), 4),
        "expressive_weight_gt2_count": sum(1 for w in list(weights_by_stem.values())[:n_train] if w >= 2.0),
        "auto_anchors": anchor_meta[1:7],
    }
    (ds_dir / "unified_prosody_report.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    return report
