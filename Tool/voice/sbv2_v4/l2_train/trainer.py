#!/usr/bin/env python3
"""Phase 3 (L2) Two-Stage Trainer: Route-A Acoustic Prosody + Zero-Init Global Conditioning.

Warm-starts losslessly from Phase 2 (L1) best EMA weights + L1 full checkpoint (`enc_q` + D),
trains Stage 1 with frozen L1 base so `ProsodyReferenceEncoder` + `ZeroInitGlobalGMod` +
`ZeroInitFiLM` align cleanly to the L1 manifold, then jointly fine-tunes with differential LR.
"""

from __future__ import annotations

import gc
import html
import json
import os
import random
import shutil
import time
from pathlib import Path
from typing import Any

import numpy as np
import soundfile as sf
import torch
from torch import nn
from torch.utils.data import DataLoader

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
    LengthBucketBatchSampler,
    _load_matching_state,
    _load_safetensors_dict,
    _make_adamw,
    _make_lr_lambda,
    build_adamw_param_groups,
    compute_linear_spectrogram,
)
from .config import Phase3L2Config
from .prosody_modules import SynthesizerTrnL2, random_ref_mel_crop

DEFAULT_L2_PREVIEW_LINES: list[tuple[str, str, str]] = [
    ("01_intro", "Dialogue_RP_Calm", "そう、私です。灰の魔女、イレイナと申します。"),
    ("02_smug", "Smug_Tease", "ふふっ、私の美貌と才能の前では、この程度の魔法なんて朝飯前ですよ。"),
    ("03_greeting", "Dialogue_RP_Calm", "あら、こんなところでお会いするなんて奇遇ですね。どこかへ旅の途中ですか？"),
    ("04_stern", "Stern_Firm", "ちょっと待ってください！それ、私の財布から勝手に出しましたよね！？今すぐ返しなさい！"),
    ("05_sad", "Soft_Sad", "……そうですか。もう、ここには誰も戻ってこないんですね。"),
    ("06_bread", "Dialogue_RP_Happy", "わあ、このパンすごく美味しいです！やっぱり旅の醍醐味は、その土地の美味しい食べ物ですよね。"),
    ("07_mirror", "Smug_Tease", "一体誰でしょう、こんなに美しい魔女は……そう、私です。"),
    ("08_tease", "Smug_Tease", "そんなに見つめないでくださいよ。見惚れてしまう気持ちはわかりますけど。"),
]


def _set_base_requires_grad(net_l2: SynthesizerTrnL2, enabled: bool) -> None:
    for param in net_l2.base.parameters():
        param.requires_grad = enabled


@torch.no_grad()
def evaluate_l2_validation(
    net_l2: SynthesizerTrnL2,
    val_loader: DataLoader,
    mel_loss_fn: MultiScaleMelLoss,
    *,
    device: torch.device,
    hop_length: int,
    segment_size: int,
) -> dict[str, float]:
    """Compare validation multi-scale Mel L1 WITH reference prosody vs WITHOUT (intensity=0)."""
    from style_bert_vits2_rp.models import commons

    was_training = net_l2.training
    net_l2.eval()
    ref_losses: list[float] = []
    null_losses: list[float] = []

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

        ref_mel = net_l2.mel_extractor(spec)

        # 1. With prosody conditioning (intensity=1.0)
        torch.manual_seed(1234)
        out_ref = net_l2(
            x, x_lengths, spec, spec_lengths, speakers, tone, language, bert, style_vec,
            ref_mel=ref_mel, ref_mel_lengths=spec_lengths, emotion_intensity=1.0,
        )
        y_hat_ref, ids_slice_ref = out_ref[0], out_ref[3]
        y_slice_ref = commons.slice_segments(y, ids_slice_ref * hop_length, segment_size)
        l_ref, _ = mel_loss_fn(y_slice_ref, y_hat_ref)
        ref_losses.append(float(l_ref.detach().item()))

        # 2. Null prosody baseline (intensity=0.0 -> pure L1)
        torch.manual_seed(1234)
        out_null = net_l2(
            x, x_lengths, spec, spec_lengths, speakers, tone, language, bert, style_vec,
            ref_mel=ref_mel, ref_mel_lengths=spec_lengths, emotion_intensity=0.0,
        )
        y_hat_null, ids_slice_null = out_null[0], out_null[3]
        y_slice_null = commons.slice_segments(y, ids_slice_null * hop_length, segment_size)
        l_null, _ = mel_loss_fn(y_slice_null, y_hat_null)
        null_losses.append(float(l_null.detach().item()))

    if was_training:
        net_l2.train()

    val_ref = float(np.mean(ref_losses)) if ref_losses else 0.0
    val_null = float(np.mean(null_losses)) if null_losses else 0.0
    return {
        "val_mel_ref": round(val_ref, 5),
        "val_mel_null": round(val_null, 5),
        "prosody_gain": round(val_null - val_ref, 5),
    }


@torch.inference_mode()
def build_route_a_anchor_prosody_bank(
    net_l2: SynthesizerTrnL2,
    dataset_dir: Path,
    *,
    config: Phase3L2Config,
    device: torch.device,
) -> tuple[dict[str, int], np.ndarray, np.ndarray, dict[str, list[str]]]:
    """Extract purified Route-A anchor prosody vectors & matching style_vec centroids from train+val."""
    meta_path = dataset_dir / "metadata.jsonl"
    rows = [
        json.loads(line)
        for line in meta_path.read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]
    tv = [r for r in rows if r.get("split") in ("train", "val")]

    def _is_dialogue(txt: str) -> bool:
        t = txt.strip()
        return any(
            k in t for k in ("ですか", "ですよ", "ですね", "ますよ", "ください", "でしょう", "私", "あなた", "？", "?", "！", "!")
        ) and not t.endswith(("ました", "ました。", "でした", "でした。", "のです", "のです。"))

    pools: dict[str, list[dict[str, Any]]] = {
        "Dialogue_RP_Calm": [
            r for r in tv
            if r.get("original_curated_style") in ("Neutral", "Smug")
            and _is_dialogue(str(r.get("text", "")))
            and 255 <= float((r.get("prosody") or {}).get("pitch_median_hz", 280)) <= 330
        ],
        "Narration": [
            r for r in tv
            if r.get("original_curated_style") == "Neutral"
            and float((r.get("prosody") or {}).get("pitch_median_hz", 280)) <= 268
            and float((r.get("prosody") or {}).get("pitch_iqr_hz", 80)) <= 90
        ],
        "Smug_Tease": [r for r in tv if r.get("original_curated_style") == "Smug"],
        "Dialogue_RP_Happy": [
            r for r in tv
            if r.get("original_curated_style") in ("Happy", "Smug")
            and _is_dialogue(str(r.get("text", "")))
            and float((r.get("prosody") or {}).get("pitch_median_hz", 280)) >= 285
        ],
        "Stern_Firm": [r for r in tv if r.get("original_curated_style") == "Angry"],
        "Soft_Sad": [r for r in tv if r.get("original_curated_style") == "Sad"],
        "Whisper": [r for r in tv if r.get("original_curated_style") == "Whisper"],
    }

    was_training = net_l2.training
    net_l2.eval()

    # Pre-extract L2 prosody embedding for every candidate clip in any pool
    needed_ids = {r["clip_id"] for sub in pools.values() for r in sub}
    p_vecs: dict[str, np.ndarray] = {}
    s_vecs: dict[str, np.ndarray] = {}
    for r in tv:
        cid = str(r["clip_id"])
        if cid not in needed_ids:
            continue
        wav_p = dataset_dir / str(r["bundle_wav"])
        npy_p = Path(f"{wav_p}.npy")
        if not wav_p.is_file() or not npy_p.is_file():
            continue
        audio_np, sr = sf.read(str(wav_p), dtype="float32", always_2d=False)
        if audio_np.ndim > 1:
            audio_np = audio_np.mean(axis=1)
        wav_t = torch.from_numpy(np.ascontiguousarray(audio_np)).unsqueeze(0).to(device)
        spec = compute_linear_spectrogram(
            wav_t,
            n_fft=config.filter_length,
            hop_length=config.hop_length,
            win_length=config.win_length,
        ).unsqueeze(0)
        p_vec = net_l2.extract_prosody_from_spec(spec).squeeze(0).detach().cpu().numpy().astype(np.float32)
        p_vecs[cid] = p_vec
        s_vecs[cid] = np.load(npy_p).astype(np.float32).reshape(-1)

    if was_training:
        net_l2.train()

    anchor_names: list[str] = []
    anchor_prosody_list: list[np.ndarray] = []
    anchor_style_list: list[np.ndarray] = []
    anchor_members: dict[str, list[str]] = {}

    for name, sub in pools.items():
        valid = [r for r in sub if str(r["clip_id"]) in p_vecs]
        if not valid:
            continue
        # Medoid-anchored top-K selection in L2 prosody space
        mat = np.stack([p_vecs[str(r["clip_id"])] for r in valid])
        norms = np.linalg.norm(mat, axis=1, keepdims=True) + 1e-9
        unit = mat / norms
        sim_mat = unit @ unit.T
        medoid_idx = int(np.argmax(sim_mat.mean(axis=1)))
        k = min(10, len(valid))
        top_idx = np.argsort(-sim_mat[medoid_idx])[:k]
        chosen_ids = [str(valid[int(i)]["clip_id"]) for i in top_idx]

        anchor_names.append(name)
        anchor_prosody_list.append(np.mean([p_vecs[cid] for cid in chosen_ids], axis=0).astype(np.float32))
        anchor_style_list.append(np.mean([s_vecs[cid] for cid in chosen_ids], axis=0).astype(np.float32))
        anchor_members[name] = chosen_ids

    style2id = {name: i for i, name in enumerate(anchor_names)}
    prosody_mat = np.stack(anchor_prosody_list).astype(np.float32)
    style_mat = np.stack(anchor_style_list).astype(np.float32)
    return style2id, prosody_mat, style_mat, anchor_members


@torch.inference_mode()
def synthesize_l2_intensity_sweep(
    net_l2: SynthesizerTrnL2,
    *,
    anchor_style2id: dict[str, int],
    anchor_prosody_mat: np.ndarray,
    anchor_style_mat: np.ndarray,
    out_dir: Path,
    config: Phase3L2Config,
    device: torch.device,
    tag: str,
) -> Path:
    """Synthesize signature Elaina lines across emotion intensities (e.g. 0.0 / 1.0 / 1.3) + HTML."""
    ensure_sbv2_rp_on_path(config.sbv2_rp_root)
    from style_bert_vits2_rp.constants import Languages
    from style_bert_vits2_rp.models import commons
    from style_bert_vits2_rp.nlp import (
        bert_models,
        clean_text_with_given_phone_tone,
        cleaned_text_to_sequence,
        extract_bert_feature,
    )

    out_dir.mkdir(parents=True, exist_ok=True)
    was_training = net_l2.training
    net_l2.eval()

    bert_models.load_model(Languages.JP, config.bert_model_id)
    bert_models.load_tokenizer(Languages.JP, config.bert_model_id)

    intensities = tuple(float(v) for v in config.eval_intensities)
    records: list[dict[str, Any]] = []

    try:
        for cid, anchor_name, text in DEFAULT_L2_PREVIEW_LINES:
            aid = int(anchor_style2id.get(anchor_name, 0))
            p_vec = torch.from_numpy(anchor_prosody_mat[aid]).unsqueeze(0).to(device)
            s_vec = torch.from_numpy(anchor_style_mat[aid]).unsqueeze(0).to(device)

            norm_txt, phones, tones, word2ph, sep_text, _, _ = clean_text_with_given_phone_tone(
                text,
                Languages.JP,
                raise_yomi_error=False,
            )
            phone_ids, tone_ids, lang_ids = cleaned_text_to_sequence(phones, tones, Languages.JP)
            phone_ids = commons.intersperse(phone_ids, 0)
            tone_ids = commons.intersperse(tone_ids, config.blank_tone_id)
            lang_ids = commons.intersperse(lang_ids, 0)
            word2ph_blank = [int(w) * 2 for w in word2ph]
            word2ph_blank[0] += 1

            bert = extract_bert_feature(
                norm_txt,
                word2ph_blank,
                Languages.JP,
                str(device),
                sep_text=sep_text,
            ).unsqueeze(0).to(device)

            x_t = torch.LongTensor(phone_ids).unsqueeze(0).to(device)
            x_l = torch.LongTensor([len(phone_ids)]).to(device)
            tone_t = torch.LongTensor(tone_ids).unsqueeze(0).to(device)
            lang_t = torch.LongTensor(lang_ids).unsqueeze(0).to(device)
            sid_t = torch.LongTensor([0]).to(device)

            variants: list[dict[str, Any]] = []
            for inten in intensities:
                torch.manual_seed(42)
                audio_t, _, _, _ = net_l2.infer(
                    x_t, x_l, sid_t, tone_t, lang_t, bert, s_vec,
                    prosody_vec=p_vec,
                    emotion_intensity=inten,
                    noise_scale=config.eval_noise_scale,
                    length_scale=config.eval_length_scale,
                    noise_scale_w=config.eval_noise_scale_w,
                    sdp_ratio=config.eval_sdp_ratio,
                )
                audio_np = audio_t.squeeze().detach().cpu().float().numpy()
                fname = f"{cid}_{anchor_name}_i{inten:.1f}.wav"
                sf.write(str(out_dir / fname), audio_np, config.sample_rate)
                variants.append(
                    {
                        "intensity": inten,
                        "wav": fname,
                        "dur": round(len(audio_np) / float(config.sample_rate), 2),
                    }
                )
            records.append(
                {"id": cid, "anchor": anchor_name, "text": text, "variants": variants}
            )
    finally:
        bert_models.unload_model(Languages.JP)
        if torch.cuda.is_available():
            torch.cuda.empty_cache()
        if was_training:
            net_l2.train()

    (out_dir / "l2_sweep_manifest.json").write_text(
        json.dumps(records, ensure_ascii=False, indent=2), encoding="utf-8"
    )

    cards = []
    for rec in records:
        cols = "".join(
            f'<div class="col"><div class="lbl">intensity={v["intensity"]:.1f} ({v["dur"]}s)</div>'
            f'<audio controls preload="auto" src="{html.escape(v["wav"])}"></audio></div>'
            for v in rec["variants"]
        )
        cards.append(
            f'<div class="card"><div class="hdr"><b>{html.escape(rec["id"])}</b> '
            f'<span class="badge">{html.escape(rec["anchor"])}</span></div>'
            f'<div class="txt">{html.escape(rec["text"])}</div>'
            f'<div class="grid">{cols}</div></div>'
        )
    html_path = out_dir / "l2_intensity_sweep.html"
    html_path.write_text(
        f"""<!doctype html>
<html lang="ja"><head><meta charset="utf-8"><title>Elaina L2 {html.escape(tag)}</title>
<style>
  body {{ font-family: system-ui, sans-serif; max-width: 1120px; margin: 24px auto; padding: 0 16px; background: #0f1117; color: #e6edf3; }}
  .card {{ background: #161b22; border: 1px solid #30363d; border-radius: 10px; padding: 14px 16px; margin-bottom: 14px; }}
  .hdr {{ font-size: 12px; color: #8b949e; margin-bottom: 4px; }}
  .badge {{ background: #238636; color: #fff; padding: 2px 8px; border-radius: 999px; margin-left: 8px; }}
  .txt {{ font-size: 16px; margin-bottom: 10px; }}
  .grid {{ display: grid; grid-template-columns: repeat({len(intensities)}, 1fr); gap: 10px; }}
  .col {{ background: #0d1117; border: 1px solid #30363d; border-radius: 8px; padding: 10px; }}
  .lbl {{ font-size: 12px; font-weight: 600; margin-bottom: 6px; color: #c9d1d9; }}
  audio {{ width: 100%; height: 34px; }}
</style></head><body>
  <h1>Elaina Phase 3 (L2) Route-A Prosody Intensity Sweep — {html.escape(tag)}</h1>
  {''.join(cards)}
</body></html>""",
        encoding="utf-8",
    )
    return html_path


def upload_l2_artifacts_to_hf(
    config: Phase3L2Config,
    *,
    hf_token: str | None = None,
    commit_message: str = "Upload Elaina SBV2-RP v4 Phase 3 (L2) ProsodyFiLM model & eval",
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


def run_l2_training(
    config: Phase3L2Config,
    *,
    l1_full_ckpt_path: Path | None = None,
    dataset_dir_override: Path | None = None,
    hf_token: str | None = None,
    resume: bool = True,
    upload_after: bool = False,
) -> dict[str, Any]:
    """Run two-stage Phase 3 (L2) warm-started training on GPU (or CPU for smoke tests)."""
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
    ds_dir = dataset_dir_override if dataset_dir_override is not None else dirs["dataset"]
    cfg_json = dirs["work"] / "config.json"
    if not (ds_dir / "train.cleaned").is_file() or not cfg_json.is_file():
        prepare_l1_dataset(
            config,
            dataset_dir=ds_dir,
            hf_token=hf_token,
            skip_download=(ds_dir / "metadata.jsonl").is_file(),
        )

    rp_cfg = json.loads(cfg_json.read_text(encoding="utf-8"))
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
    print(
        f"[L2] Device={device}, bf16={use_bf16}, epochs={config.epochs} "
        f"(stage1_freeze={config.freeze_base_epochs}), bs={config.batch_size}, "
        f"seg={config.segment_size}, bottleneck={config.prosody_bottleneck_dim}, "
        f"g_mod={config.use_global_g_mod}, film={config.use_film_enc_p}",
        flush=True,
    )

    train_ds = L1TextAudioDataset(ds_dir / "train.cleaned", config=config, spk2id=spk2id)
    val_ds = L1TextAudioDataset(ds_dir / "val.cleaned", config=config, spk2id=spk2id)
    collate_fn = L1Collate()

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
    net_g = SynthesizerTrnL2(
        base_g,
        sample_rate=config.sample_rate,
        n_fft=config.filter_length,
        n_ref_mels=config.n_ref_mels,
        prosody_bottleneck_dim=config.prosody_bottleneck_dim,
        prosody_embed_dim=config.prosody_embed_dim,
        use_global_g_mod=config.use_global_g_mod,
        use_film_enc_p=config.use_film_enc_p,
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

    # Build differential-LR param groups BEFORE Stage-1 freezing so all params remain registered
    g_groups = build_adamw_param_groups(
        net_g,
        base_lr=config.learning_rate,
        weight_decay=config.weight_decay,
        prefix_lr_scales={
            "prosody_enc.": config.l2_adapter_lr_scale,
            "g_mod.": config.l2_adapter_lr_scale,
            "enc_p_film.": config.l2_adapter_lr_scale,
            "base.enc_p.": config.text_encoder_lr_scale,
            "base.dp.": config.text_encoder_lr_scale,
            "base.sdp.": config.text_encoder_lr_scale,
            "base.": config.base_acoustic_lr_scale,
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
    best_val_mel = float("inf")
    best_epoch = 0

    latest_ckpt = dirs["checkpoints"] / "l2_latest.pt"
    if resume and latest_ckpt.is_file():
        print(f"[L2 RESUME] Loading {latest_ckpt}", flush=True)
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
        # Step 1: Initialize base & discriminators from pretrained G_0/D_0/WD_0/DUR_0 (guarantees enc_q)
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

        # Step 2: Overlay full L1 checkpoint (gives L1-trained enc_q + converged MRD/MPD/DurDisc/WD)
        if l1_full_ckpt_path is not None and l1_full_ckpt_path.is_file():
            l1_ckpt = torch.load(l1_full_ckpt_path, map_location="cpu", weights_only=False)
            if l1_ckpt.get("net_g"):
                _load_matching_state(net_g.base, l1_ckpt["net_g"], "L1_full->base(incl enc_q)")
            if l1_ckpt.get("net_d"):
                _load_matching_state(net_d, l1_ckpt["net_d"], "L1_full->MPD")
            if net_mrd is not None and l1_ckpt.get("net_mrd"):
                _load_matching_state(net_mrd, l1_ckpt["net_mrd"], "L1_full->MRD")
            if net_dur_disc is not None and l1_ckpt.get("net_dur_disc"):
                _load_matching_state(net_dur_disc, l1_ckpt["net_dur_disc"], "L1_full->DurDisc")
            if net_wd is not None and l1_ckpt.get("net_wd"):
                _load_matching_state(net_wd, l1_ckpt["net_wd"], "L1_full->WD")

        # Step 3: Overlay best EMA L1 inference weights onto net_g.base (exact best Elaina L1 timbre)
        warm_path = config.l1_warmstart_path
        if warm_path is None and config.l1_warmstart_hf_repo and config.l1_warmstart_hf_filename:
            from huggingface_hub import hf_hub_download

            token = hf_token or os.environ.get("HF_TOKEN") or os.environ.get("HUGGINGFACE_HUB_TOKEN")
            warm_path = Path(
                hf_hub_download(
                    repo_id=config.l1_warmstart_hf_repo,
                    filename=config.l1_warmstart_hf_filename,
                    repo_type="model",
                    token=token,
                )
            )
        if warm_path is not None and warm_path.is_file():
            _load_matching_state(net_g.base, _load_safetensors_dict(warm_path), f"L1_EMA({warm_path.name})->base")

        if ema is not None:
            ema = GeneratorEMA(net_g, decay=config.ema_decay, start_step=config.ema_start_step)

    # Persist L2 metadata alongside assets
    (dirs["assets"] / "l2_config.json").write_text(
        json.dumps(config.to_l2_meta_dict(), ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    shutil.copy2(cfg_json, dirs["assets"] / "config.json")

    metrics_log_path = dirs["logs"] / "l2_train_metrics.jsonl"
    eval_history: list[dict[str, Any]] = []
    t_train_start = time.time()

    for epoch in range(start_epoch, config.epochs + 1):
        bucket_sampler.set_epoch(epoch)
        stage1 = epoch <= config.freeze_base_epochs
        _set_base_requires_grad(net_g, enabled=not stage1)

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

            # Anti-content-leakage random Mel sub-crop + light SpecAugment
            full_mel = net_g.mel_extractor(spec)
            ref_mel, ref_mel_lens = random_ref_mel_crop(
                full_mel,
                spec_lengths,
                min_frames=config.ref_crop_min_frames,
                max_frames=config.ref_crop_max_frames,
                ratio_range=config.ref_crop_ratio_range,
                spec_mask_prob=config.ref_spec_mask_prob,
                training=True,
            )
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
                    g_eff,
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
                    ref_mel=ref_mel,
                    ref_mel_lengths=ref_mel_lens,
                    style_drop_mask=style_drop_mask,
                )
                y_slice = commons.slice_segments(
                    y, ids_slice * config.hop_length, config.segment_size
                )

            # Update discriminators ONLY in Stage 2 (freeze discriminators during Stage-1 adapter warmup)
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

                if net_dur_disc is not None and optim_dur is not None:
                    with torch.amp.autocast(device_type=device.type, dtype=torch.bfloat16, enabled=use_bf16):
                        y_dur_r, y_dur_g = net_dur_disc(
                            hidden_x.detach(),
                            x_mask.detach(),
                            logw_.detach(),
                            logw.detach(),
                            g_eff.detach(),
                        )
                        loss_dur_d = masked_duration_disc_loss(y_dur_r, y_dur_g, x_mask.detach())
                    optim_dur.zero_grad(set_to_none=True)
                    loss_dur_d.backward()
                    torch.nn.utils.clip_grad_norm_(net_dur_disc.parameters(), config.grad_clip_d)
                    optim_dur.step()
                    loss_dur_d_val = float(loss_dur_d.detach().item())

                if wavlm_loss is not None and optim_wd is not None:
                    loss_slm_d = wavlm_loss.discriminator(y_slice.squeeze(1), y_hat.squeeze(1))
                    optim_wd.zero_grad(set_to_none=True)
                    loss_slm_d.backward()
                    torch.nn.utils.clip_grad_norm_(net_wd.parameters(), config.grad_clip_d)
                    optim_wd.step()
                    loss_wd_val = float(loss_slm_d.detach().item())

            # Generator / Adapter Update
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
                    _, y_dur_g = net_dur_disc(hidden_x, x_mask, logw_, logw, g_eff)
                    loss_dur_gen = masked_duration_gen_loss(y_dur_g, x_mask)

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
            trainable_g = [p for p in net_g.parameters() if p.requires_grad]
            grad_norm_g = float(torch.nn.utils.clip_grad_norm_(trainable_g, config.grad_clip_g).item())
            optim_g.step()

            global_step += 1
            ema_decay_eff = ema.update(net_g, global_step) if ema is not None else 0.0
            epoch_mel_sum += float(loss_mel_raw.detach().item())
            epoch_batches += 1

            if global_step % config.log_interval == 0 or global_step == 1:
                g_mod_norm = (
                    float(net_g.g_mod.fc2.weight.detach().norm().item())
                    if net_g.g_mod is not None
                    else 0.0
                )
                film_norm = (
                    float(net_g.enc_p_film.fc2.weight.detach().norm().item())
                    if net_g.enc_p_film is not None
                    else 0.0
                )
                rec = {
                    "epoch": epoch,
                    "stage": 1 if stage1 else 2,
                    "step": global_step,
                    "lr_adapter": round(max(float(pg["lr"]) for pg in optim_g.param_groups), 7),
                    "loss_mel_raw": round(float(loss_mel_raw.detach().item()), 4),
                    "loss_kl": round(float(loss_kl.detach().item()), 4),
                    "loss_dur": round(float(loss_dur.detach().item()), 4),
                    "loss_mpd_d": round(loss_mpd_d_val, 4),
                    "loss_mrd_d": round(loss_mrd_d_val, 4),
                    "loss_dur_d": round(loss_dur_d_val, 4),
                    "loss_wd_d": round(loss_wd_val, 4),
                    "loss_lm_fm": round(float(loss_lm_fm.detach().item()), 4),
                    "grad_g": round(grad_norm_g, 2),
                    "grad_d": round(grad_norm_d, 2),
                    "g_mod_w_norm": round(g_mod_norm, 4),
                    "film_w_norm": round(film_norm, 4),
                    "ema_decay": round(ema_decay_eff, 5),
                    **{k: round(v, 4) for k, v in per_scale_mel.items()},
                }
                with metrics_log_path.open("a", encoding="utf-8") as log_f:
                    log_f.write(json.dumps(rec) + "\n")
                print(
                    f"[L2-S{rec['stage']} E{epoch:03d} S{global_step:05d}] mel={rec['loss_mel_raw']:.4f} "
                    f"kl={rec['loss_kl']:.3f} dur={rec['loss_dur']:.3f} lm_fm={rec['loss_lm_fm']:.3f} "
                    f"g_mod={rec['g_mod_w_norm']:.3f} film={rec['film_w_norm']:.3f} grad_g={rec['grad_g']:.1f}",
                    flush=True,
                )

        sched_g.step()
        if not stage1:
            sched_d.step()
            if sched_dur is not None:
                sched_dur.step()
            if sched_wd is not None:
                sched_wd.step()

        epoch_sec = time.time() - epoch_t0
        if epoch % 10 == 0 or epoch == 1 or epoch == config.freeze_base_epochs or epoch == config.epochs:
            print(
                f"=== L2 Epoch {epoch}/{config.epochs} (stage={'1-freeze' if stage1 else '2-joint'}) "
                f"done in {epoch_sec:.1f}s (mean_train_mel={epoch_mel_sum / max(1, epoch_batches):.4f}, step={global_step}) ===",
                flush=True,
            )

        is_eval_epoch = (
            epoch == config.freeze_base_epochs
            or epoch % config.eval_every_epochs == 0
            or epoch == config.epochs
        )
        if is_eval_epoch:
            raw_metrics = evaluate_l2_validation(
                net_g,
                val_loader,
                mel_loss_fn,
                device=device,
                hop_length=config.hop_length,
                segment_size=config.segment_size,
            )
            if ema is not None:
                with ema.apply_to(net_g):
                    ema_metrics = evaluate_l2_validation(
                        net_g,
                        val_loader,
                        mel_loss_fn,
                        device=device,
                        hop_length=config.hop_length,
                        segment_size=config.segment_size,
                    )
                    anchor_s2i, anchor_pmat, anchor_smat, anchor_members = build_route_a_anchor_prosody_bank(
                        net_g, ds_dir, config=config, device=device
                    )
                    sweep_dir = dirs["eval"] / f"epoch_{epoch:04d}_step_{global_step:06d}"
                    synthesize_l2_intensity_sweep(
                        net_g,
                        anchor_style2id=anchor_s2i,
                        anchor_prosody_mat=anchor_pmat,
                        anchor_style_mat=anchor_smat,
                        out_dir=sweep_dir,
                        config=config,
                        device=device,
                        tag=f"E{epoch:03d}_S{global_step}",
                    )
            else:
                ema_metrics = raw_metrics
                anchor_s2i, anchor_pmat, anchor_smat, anchor_members = build_route_a_anchor_prosody_bank(
                    net_g, ds_dir, config=config, device=device
                )

            score = ema_metrics["val_mel_ref"]
            is_best = score < best_val_mel
            if is_best:
                best_val_mel = score
                best_epoch = epoch

            infer_name = f"{config.model_name}_e{epoch}_s{global_step}_ema.safetensors"
            infer_path = dirs["assets"] / infer_name
            if ema is not None:
                ema.save_safetensors(infer_path, iteration=epoch, for_infer=True)
            else:
                from safetensors.torch import save_file

                st = {
                    k: v.detach().cpu().contiguous()
                    for k, v in net_g.state_dict().items()
                    if not k.startswith("base.enc_q.")
                }
                st["iteration"] = torch.LongTensor([epoch])
                save_file(st, str(infer_path))

            # Always save matching Route-A anchor bank for latest / best
            np.save(dirs["assets"] / "anchor_prosody_vectors.npy", anchor_pmat)
            np.save(dirs["assets"] / "anchor_style_vectors.npy", anchor_smat)
            (dirs["assets"] / "anchor_style2id.json").write_text(
                json.dumps(anchor_s2i, ensure_ascii=False, indent=2), encoding="utf-8"
            )
            (dirs["assets"] / "anchor_members.json").write_text(
                json.dumps(anchor_members, ensure_ascii=False, indent=2), encoding="utf-8"
            )

            if is_best:
                shutil.copy2(infer_path, dirs["assets"] / f"{config.model_name}_best_ema.safetensors")
                np.save(dirs["assets"] / "best_anchor_prosody_vectors.npy", anchor_pmat)
                np.save(dirs["assets"] / "best_anchor_style_vectors.npy", anchor_smat)

            eval_rec = {
                "epoch": epoch,
                "step": global_step,
                "raw_val_mel_ref": raw_metrics["val_mel_ref"],
                "ema_val_mel_ref": ema_metrics["val_mel_ref"],
                "ema_val_mel_null": ema_metrics["val_mel_null"],
                "ema_prosody_gain": ema_metrics["prosody_gain"],
                "is_best": is_best,
                "ema_safetensors": infer_name,
            }
            eval_history.append(eval_rec)
            print(
                f"[L2 EVAL E{epoch:03d}] ref_mel={ema_metrics['val_mel_ref']:.5f} "
                f"null_mel={ema_metrics['val_mel_null']:.5f} "
                f"prosody_gain={ema_metrics['prosody_gain']:+.5f} best={is_best} -> {infer_name}",
                flush=True,
            )

            # Save resumable checkpoint
            ckpt_payload = {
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
            }
            torch.save(ckpt_payload, latest_ckpt)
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
        "best_val_mel_ref": round(best_val_mel, 5),
        "eval_history": eval_history,
        "config": config.to_l2_meta_dict(),
    }
    (dirs["logs"] / "l2_training_summary.json").write_text(
        json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    if upload_after:
        summary["hf_repo_url"] = upload_l2_artifacts_to_hf(config, hf_token=hf_token)
    return summary
