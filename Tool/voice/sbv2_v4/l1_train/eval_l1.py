"""Periodic eval_30 synthesis, validation Mel L1, and HTML listening sheet generator."""

from __future__ import annotations

import contextlib
import html
import json
import os
from pathlib import Path
from typing import Any

import numpy as np
import soundfile as sf
import torch

from .config import Phase2L1Config
from .losses_l1 import MultiScaleMelLoss


def _infer_style_from_wav_path(wav_path: str, style2id: dict[str, int]) -> tuple[str, int]:
    parent_name = Path(wav_path).parent.name
    if parent_name in style2id:
        return parent_name, int(style2id[parent_name])
    return "Neutral", int(style2id.get("Neutral", 0))


@torch.no_grad()
def evaluate_validation_mel(
    *,
    net_g: torch.nn.Module,
    val_loader: torch.utils.data.DataLoader,
    mel_loss_fn: MultiScaleMelLoss,
    segment_size: int,
    hop_length: int,
    device: torch.device,
    eval_seed: int | None = 12345,
) -> dict[str, float]:
    """Compute FP32 multi-scale validation Mel L1 using deterministic posterior reconstruction."""
    from style_bert_vits2_rp.models import commons

    raw_g = net_g.module if hasattr(net_g, "module") else net_g
    was_training = raw_g.training
    raw_g.eval()

    total_mel = 0.0
    per_scale_acc: dict[str, float] = {}
    n_batches = 0

    rng_ctx = (
        torch.random.fork_rng(devices=[device] if device.type == "cuda" else [])
        if eval_seed is not None
        else contextlib.nullcontext()
    )
    with rng_ctx:
        if eval_seed is not None:
            torch.manual_seed(int(eval_seed))
            if device.type == "cuda":
                torch.cuda.manual_seed_all(int(eval_seed))

        for batch in val_loader:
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

            outputs = raw_g(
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
            y_hat = outputs[0]
            ids_slice = outputs[3]
            y_slice = commons.slice_segments(y, ids_slice * hop_length, segment_size)

            mel_val, scale_dict = mel_loss_fn(y_slice, y_hat)
            total_mel += float(mel_val.item())
            for k, v in scale_dict.items():
                per_scale_acc[k] = per_scale_acc.get(k, 0.0) + float(v)
            n_batches += 1

    if was_training:
        raw_g.train()

    denom = max(1, n_batches)
    out = {"val_ms_mel_l1": round(total_mel / denom, 5)}
    for k, v in sorted(per_scale_acc.items()):
        out[f"val_{k}"] = round(v / denom, 5)
    return out


def _render_eval_html(
    rows: list[dict[str, Any]],
    output_html: Path,
    *,
    title: str,
) -> Path:
    cards: list[str] = []
    for row in rows:
        gen_rel = os.path.relpath(row["gen_wav"], output_html.parent).replace("\\", "/")
        ref_html = ""
        if row.get("ref_wav") and Path(row["ref_wav"]).is_file():
            ref_rel = os.path.relpath(row["ref_wav"], output_html.parent).replace("\\", "/")
            ref_html = (
                f"<div><small>Reference ({row['ref_dur_sec']:.2f}s)</small><br>"
                f"<audio controls preload='none' src='{html.escape(ref_rel)}'></audio></div>"
            )
        cards.append(
            "<div class='card'>"
            f"<div class='meta'><b>{html.escape(row['clip_id'])}</b> | "
            f"style=<b>{html.escape(row['style'])}</b> | "
            f"gen={row['gen_dur_sec']:.2f}s | ratio={row['dur_ratio']:.2f} | "
            f"peak={row['peak_dbfs']:.1f} dBFS</div>"
            f"<div class='txt'>{html.escape(row['text'])}</div>"
            "<div class='audio-row'>"
            f"<div><small>Generated (EMA)</small><br>"
            f"<audio controls preload='none' src='{html.escape(gen_rel)}'></audio></div>"
            f"{ref_html}"
            "</div></div>"
        )

    doc = f"""<!doctype html>
<html lang="ja"><head><meta charset="utf-8"><title>{html.escape(title)}</title>
<style>
body {{ font-family: system-ui, sans-serif; max-width: 1120px; margin: 24px auto; padding: 0 16px; background: #0f1117; color: #e6e8ef; }}
.card {{ background: #181c26; border: 1px solid #2b3244; border-radius: 10px; padding: 12px 16px; margin-bottom: 12px; }}
.meta {{ font-size: 13px; color: #9db0d1; margin-bottom: 6px; }}
.txt {{ font-size: 15px; margin-bottom: 10px; }}
.audio-row {{ display: flex; gap: 20px; flex-wrap: wrap; align-items: center; }}
audio {{ width: 320px; height: 34px; }}
</style></head><body>
<h1>{html.escape(title)}</h1>
<p>Total synthesized: {len(rows)} utterances.</p>
{''.join(cards)}
</body></html>
"""
    output_html.parent.mkdir(parents=True, exist_ok=True)
    output_html.write_text(doc, encoding="utf-8")
    return output_html


@torch.no_grad()
def synthesize_eval30(
    *,
    net_g: torch.nn.Module,
    eval_cleaned_path: Path,
    style_vectors: np.ndarray,
    style2id: dict[str, int],
    output_dir: Path,
    config: Phase2L1Config,
    epoch: int,
    step: int,
    device: torch.device,
    copy_references: bool = True,
) -> dict[str, Any]:
    """Synthesize all fixed eval_30 utterances using style centroids and write HTML review."""
    from style_bert_vits2_rp.constants import Languages
    from style_bert_vits2_rp.models import commons
    from style_bert_vits2_rp.nlp import cleaned_text_to_sequence

    raw_g = net_g.module if hasattr(net_g, "module") else net_g
    was_training = raw_g.training
    raw_g.eval()

    output_dir.mkdir(parents=True, exist_ok=True)
    ref_dir = output_dir / "ref"
    if copy_references:
        ref_dir.mkdir(parents=True, exist_ok=True)

    lines = [
        line.strip()
        for line in eval_cleaned_path.read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]

    rows: list[dict[str, Any]] = []
    nonfinite_count = 0
    dur_ratios: list[float] = []

    for idx, line in enumerate(lines, start=1):
        wav_path_str, _spk, _lang, norm_text, phones_s, tones_s, _w2p_s = line.split("|")
        wav_path = Path(wav_path_str)
        clip_id = wav_path.stem
        style_name, style_id = _infer_style_from_wav_path(wav_path_str, style2id)

        phones = phones_s.split(" ")
        tones = [int(t) for t in tones_s.split(" ")]
        phone_ids, tone_ids, lang_ids = cleaned_text_to_sequence(phones, tones, Languages.JP)
        phone_ids = commons.intersperse(phone_ids, 0)
        tone_ids = commons.intersperse(tone_ids, config.blank_tone_id)
        lang_ids = commons.intersperse(lang_ids, 0)

        bert_path = Path(str(wav_path).replace(".WAV", ".wav").replace(".wav", ".bert.pt"))
        ja_bert = torch.load(bert_path, map_location="cpu", weights_only=True).float()

        x = torch.LongTensor(phone_ids).unsqueeze(0).to(device)
        x_len = torch.LongTensor([len(phone_ids)]).to(device)
        tone_t = torch.LongTensor(tone_ids).unsqueeze(0).to(device)
        lang_t = torch.LongTensor(lang_ids).unsqueeze(0).to(device)
        bert_t = ja_bert.unsqueeze(0).to(device)
        sid_t = torch.LongTensor([0]).to(device)
        style_t = torch.from_numpy(style_vectors[style_id].astype(np.float32)).unsqueeze(0).to(device)

        torch.manual_seed(config.seed + idx)
        o, _attn, y_mask, *_ = raw_g.infer(
            x,
            x_len,
            sid_t,
            tone_t,
            lang_t,
            bert_t,
            style_t,
            noise_scale=config.eval_noise_scale,
            length_scale=config.eval_length_scale,
            noise_scale_w=config.eval_noise_scale_w,
            sdp_ratio=config.eval_sdp_ratio,
        )
        y_len = int(y_mask.sum([1, 2]).long().item()) * config.hop_length
        audio = o[0, 0, :y_len].detach().cpu().float().numpy()

        if not np.isfinite(audio).all():
            nonfinite_count += 1
            audio = np.nan_to_num(audio, nan=0.0, posinf=0.0, neginf=0.0)
        audio = np.clip(audio, -1.0, 1.0)

        gen_wav = output_dir / f"{idx:02d}_{style_name}_{clip_id}.wav"
        sf.write(str(gen_wav), audio, config.sample_rate, subtype="PCM_16")

        gen_dur = float(audio.size) / float(config.sample_rate)
        peak = float(np.max(np.abs(audio))) if audio.size else 0.0
        peak_dbfs = float(20.0 * np.log10(max(peak, 1e-6)))

        ref_dur = 0.0
        ref_out: Path | None = None
        if wav_path.is_file():
            ref_info = sf.info(str(wav_path))
            ref_dur = float(ref_info.duration)
            if copy_references:
                ref_out = ref_dir / wav_path.name
                if not ref_out.is_file():
                    ref_audio, ref_sr = sf.read(str(wav_path), dtype="float32")
                    sf.write(str(ref_out), ref_audio, ref_sr, subtype="PCM_16")
            else:
                ref_out = wav_path

        ratio = gen_dur / ref_dur if ref_dur > 1e-3 else 1.0
        dur_ratios.append(ratio)
        rows.append(
            {
                "clip_id": clip_id,
                "style": style_name,
                "text": norm_text,
                "gen_wav": str(gen_wav),
                "ref_wav": str(ref_out) if ref_out else None,
                "gen_dur_sec": round(gen_dur, 3),
                "ref_dur_sec": round(ref_dur, 3),
                "dur_ratio": round(ratio, 3),
                "peak_dbfs": round(peak_dbfs, 2),
            }
        )

    if was_training:
        raw_g.train()

    html_path = _render_eval_html(
        rows,
        output_dir / "eval_review.html",
        title=f"{config.model_name} — Epoch {epoch} (step {step}) Fixed Eval-30",
    )
    summary = {
        "epoch": epoch,
        "step": step,
        "count": len(rows),
        "nonfinite_count": nonfinite_count,
        "median_dur_ratio": round(float(np.median(dur_ratios)), 3) if dur_ratios else 0.0,
        "mean_dur_ratio": round(float(np.mean(dur_ratios)), 3) if dur_ratios else 0.0,
        "review_html": str(html_path),
    }
    (output_dir / "eval_summary.json").write_text(
        json.dumps(summary, ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    return summary
