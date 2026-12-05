"""Dataset download, leak-free JP-Extra G2P/BERT prep, and v2->v3-RP weight conversion."""

from __future__ import annotations

import contextlib
import json
import os
import shutil
import sys
from pathlib import Path
from typing import Any

import numpy as np
import torch

from .config import Phase2L1Config, build_rp_v3_config_dict


def ensure_sbv2_rp_on_path(sbv2_rp_root: Path) -> Path:
    """Ensure `style_bert_vits2_rp` package is importable without altering engine files."""
    candidates = [
        sbv2_rp_root,
        sbv2_rp_root.parent,
    ]
    for cand in candidates:
        if (cand / "style_bert_vits2_rp").is_dir():
            resolved = cand.resolve()
            if str(resolved) not in sys.path:
                sys.path.insert(0, str(resolved))
            return resolved
    raise FileNotFoundError(
        f"Could not find `style_bert_vits2_rp/` under {sbv2_rp_root}. "
        "Pass --sbv2-rp-root pointing to Voice/Engines/Style-Bert-VITS2 or packaged copy."
    )


def convert_v2_g0_to_rp_v3(
    g_state: dict[str, torch.Tensor],
    *,
    n_speakers: int = 1,
    sbv2_rp_root: Path | None = None,
) -> dict[str, torch.Tensor]:
    """Convert v2 JP-Extra G_0 weights to 3.0.0-RP-JP-Extra (53 vocab, 3 tones, 1 lang).

    Preserves exact blank-tone conditioning via `style_bert_vits2_rp.models.migration.convert_state`
    and initializes single-speaker `emb_g.weight` on the pretrained speaker manifold.
    """
    if sbv2_rp_root is not None:
        ensure_sbv2_rp_on_path(sbv2_rp_root)

    from style_bert_vits2_rp.models.migration import convert_state

    clean_state = {k: v for k, v in g_state.items() if k != "iteration"}
    # If already converted to v3-RP (vocab=53, n_tones=3, n_languages=1), skip migration
    emb_shape = tuple(clean_state["enc_p.emb.weight"].shape)
    tone_shape = tuple(clean_state["enc_p.tone_emb.weight"].shape)
    if emb_shape[0] == 53 and tone_shape[0] == 3:
        converted = dict(clean_state)
    else:
        converted = convert_state(clean_state)

    if "emb_g.weight" in converted and converted["emb_g.weight"].shape[0] != n_speakers:
        src_emb = converted["emb_g.weight"].float()
        if n_speakers == 1:
            row_norms = torch.linalg.norm(src_emb, dim=-1)
            active = row_norms > 1e-6
            active_rows = src_emb[active] if active.any() else src_emb
            mean_vec = active_rows.mean(dim=0, keepdim=True)
            target_norm = float(torch.median(torch.linalg.norm(active_rows, dim=-1)).item())
            cur_norm = float(torch.linalg.norm(mean_vec).item())
            if cur_norm > 1e-8 and target_norm > 1e-8:
                mean_vec = mean_vec * (target_norm / cur_norm)
            converted["emb_g.weight"] = mean_vec.to(dtype=converted["emb_g.weight"].dtype).contiguous()
        elif src_emb.shape[0] > n_speakers:
            converted["emb_g.weight"] = converted["emb_g.weight"][:n_speakers].clone().contiguous()
        else:
            raise ValueError(
                f"Cannot expand emb_g.weight from {src_emb.shape[0]} to {n_speakers} speakers."
            )

    return converted


def download_clean_dataset(config: Phase2L1Config, hf_token: str | None = None) -> Path:
    """Pull private cleaned dataset bundle from Hugging Face."""
    from huggingface_hub import snapshot_download

    dirs = config.ensure_dirs()
    token = hf_token or os.environ.get("HF_TOKEN") or os.environ.get("HUGGINGFACE_HUB_TOKEN")
    snapshot_download(
        repo_id=config.dataset_hf_repo,
        repo_type="dataset",
        local_dir=str(dirs["dataset"]),
        token=token,
    )
    return dirs["dataset"]


def download_pretrained_weights(
    config: Phase2L1Config,
    hf_token: str | None = None,
) -> dict[str, Path | None]:
    """Download pretrained JP-Extra base weights (G_0, D_0, WD_0) and optional DUR_0."""
    from huggingface_hub import hf_hub_download

    dirs = config.ensure_dirs()
    pre_dir = dirs["pretrained"]
    token = hf_token or os.environ.get("HF_TOKEN") or os.environ.get("HUGGINGFACE_HUB_TOKEN")

    paths: dict[str, Path | None] = {}
    for fname in ("G_0.safetensors", "D_0.safetensors", "WD_0.safetensors"):
        dst = pre_dir / fname
        if not dst.is_file():
            hf_hub_download(
                repo_id=config.base_pretrained_hf_repo,
                filename=fname,
                local_dir=str(pre_dir),
                token=token,
            )
        paths[fname.split("_")[0]] = dst

    dur_dst = pre_dir / "DUR_0.safetensors"
    if not dur_dst.is_file():
        try:
            hf_hub_download(
                repo_id=config.dur_pretrained_hf_repo,
                filename="DUR_0.safetensors",
                local_dir=str(pre_dir),
                token=token,
            )
        except Exception:
            dur_dst = None
    paths["DUR"] = dur_dst if (dur_dst is not None and dur_dst.is_file()) else None
    return paths


def _init_openjtalk_and_bert(config: Phase2L1Config, device: str) -> None:
    from style_bert_vits2_rp.constants import Languages
    from style_bert_vits2_rp.nlp import bert_models
    from style_bert_vits2_rp.nlp.japanese import pyopenjtalk_worker

    with contextlib.suppress(Exception):
        pyopenjtalk_worker.initialize_worker()

    bert_models.load_tokenizer(Languages.JP, config.bert_model_id)
    bert_models.load_model(Languages.JP, config.bert_model_id)
    bert_models.transfer_model(Languages.JP, device)


def _clean_single_split(
    *,
    list_path: Path,
    cleaned_out_path: Path,
    wavs_root: Path,
    blank_tone_id: int,
    device: str,
    compute_bert: bool = True,
    sim_by_clip_id: dict[str, float] | None = None,
    min_wespeaker_sim: float = 0.0,
    exclude_clip_ids: set[str] | None = None,
    sanitize_ellipsis: bool = True,
) -> dict[str, Any]:
    """Run 3.0.0-RP-JP-Extra G2P and DeBERTa feature extraction preserving exact split membership."""
    from style_bert_vits2_rp.constants import Languages
    from style_bert_vits2_rp.models import commons
    from style_bert_vits2_rp.nlp import (
        clean_text_with_given_phone_tone,
        cleaned_text_to_sequence,
        extract_bert_feature,
    )

    from ..text_hygiene import sanitize_training_transcript

    lines = [
        line.strip()
        for line in list_path.read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]
    out_lines: list[str] = []
    skipped: list[dict[str, str]] = []
    excluded_set = set(exclude_clip_ids or ())
    sim_lookup = sim_by_clip_id or {}
    bert_generated = 0
    bert_cached = 0

    for line in lines:
        parts = line.split("|")
        if len(parts) != 4:
            skipped.append({"line": line, "reason": "malformed_esd_line"})
            continue
        rel_wav, spk, lang_str, raw_text = parts
        wav_path = (wavs_root / rel_wav).resolve()
        clip_id = wav_path.stem
        if clip_id in excluded_set:
            skipped.append({"line": clip_id, "reason": "excluded_clip_id"})
            continue
        if min_wespeaker_sim > 0.0 and clip_id in sim_lookup and sim_lookup[clip_id] < min_wespeaker_sim:
            skipped.append({"line": clip_id, "reason": f"below_min_wespeaker_sim:{sim_lookup[clip_id]:.3f}"})
            continue
        if not wav_path.is_file():
            skipped.append({"line": line, "reason": f"missing_wav:{wav_path}"})
            continue
        style_npy = Path(f"{wav_path}.npy")
        if not style_npy.is_file():
            skipped.append({"line": line, "reason": f"missing_style_npy:{style_npy}"})
            continue

        try:
            effective_raw_text = sanitize_training_transcript(raw_text) if sanitize_ellipsis else raw_text
            if not effective_raw_text:
                skipped.append({"line": line, "reason": "empty_after_ellipsis_sanitize"})
                continue
            norm_text, phones, tones, word2ph, sep_text, _, _ = clean_text_with_given_phone_tone(
                effective_raw_text,
                Languages.JP,
                raise_yomi_error=False,
            )
            if not phones or len(phones) != len(tones):
                skipped.append({"line": line, "reason": "empty_or_mismatched_g2p"})
                continue

            if compute_bert:
                phone_ids, tone_ids, lang_ids = cleaned_text_to_sequence(
                    phones,
                    tones,
                    Languages.JP,
                )
                phone_ids_blank = commons.intersperse(phone_ids, 0)
                _ = commons.intersperse(tone_ids, blank_tone_id)
                _ = commons.intersperse(lang_ids, 0)
                word2ph_blank = [w * 2 for w in word2ph]
                word2ph_blank[0] += 1

                bert_path = Path(str(wav_path).replace(".WAV", ".wav").replace(".wav", ".bert.pt"))
                need_extract = True
                if bert_path.is_file():
                    try:
                        existing = torch.load(bert_path, map_location="cpu", weights_only=True)
                        if tuple(existing.shape) == (1024, len(phone_ids_blank)):
                            need_extract = False
                            bert_cached += 1
                    except Exception:
                        need_extract = True

                if need_extract:
                    ja_bert = extract_bert_feature(
                        norm_text,
                        word2ph_blank,
                        Languages.JP,
                        device,
                        sep_text=sep_text,
                    )
                    if tuple(ja_bert.shape) != (1024, len(phone_ids_blank)):
                        raise RuntimeError(
                            f"BERT shape mismatch {tuple(ja_bert.shape)} vs (1024, {len(phone_ids_blank)})"
                        )
                    torch.save(ja_bert.detach().cpu().float(), bert_path)
                    bert_generated += 1

            out_lines.append(
                "|".join(
                    [
                        str(wav_path),
                        spk,
                        lang_str,
                        norm_text,
                        " ".join(phones),
                        " ".join(str(t) for t in tones),
                        " ".join(str(w) for w in word2ph),
                    ]
                )
            )
        except Exception as exc:
            skipped.append({"line": line, "reason": str(exc)})

    cleaned_out_path.parent.mkdir(parents=True, exist_ok=True)
    cleaned_out_path.write_text("\n".join(out_lines) + ("\n" if out_lines else ""), encoding="utf-8")
    return {
        "input_count": len(lines),
        "cleaned_count": len(out_lines),
        "skipped_count": len(skipped),
        "skipped_samples": skipped[:10],
        "bert_generated": bert_generated,
        "bert_cached": bert_cached,
    }


def prepare_l1_dataset(
    config: Phase2L1Config,
    *,
    dataset_dir: Path | None = None,
    device: str | None = None,
    hf_token: str | None = None,
    skip_download: bool = False,
) -> dict[str, Any]:
    """Download dataset + pretrained weights, run leak-free G2P/DeBERTa, write v3-RP config.json."""
    ensure_sbv2_rp_on_path(config.sbv2_rp_root)
    dirs = config.ensure_dirs()

    ds_dir = dataset_dir or dirs["dataset"]
    if not skip_download and not (ds_dir / "train.list").is_file():
        ds_dir = download_clean_dataset(config, hf_token=hf_token)

    wavs_root = ds_dir / "wavs"
    if not wavs_root.is_dir():
        raise FileNotFoundError(f"Expected wavs/ directory under {ds_dir}")

    style2id_path = ds_dir / "style2id.json"
    style_vec_path = ds_dir / "style_vectors.npy"
    if not style2id_path.is_file() or not style_vec_path.is_file():
        raise FileNotFoundError(f"Missing style2id.json or style_vectors.npy in {ds_dir}")

    style2id = json.loads(style2id_path.read_text(encoding="utf-8"))
    style_vecs = np.load(style_vec_path)
    if style_vecs.shape[0] != len(style2id):
        raise ValueError(
            f"style_vectors.npy rows ({style_vecs.shape[0]}) != style2id entries ({len(style2id)})"
        )

    dev = device or ("cuda" if torch.cuda.is_available() else "cpu")
    _init_openjtalk_and_bert(config, dev)

    sim_by_clip_id: dict[str, float] = {}
    meta_jsonl = ds_dir / "metadata.jsonl"
    if meta_jsonl.is_file():
        for raw_line in meta_jsonl.read_text(encoding="utf-8").splitlines():
            if not raw_line.strip():
                continue
            row = json.loads(raw_line)
            if "clip_id" in row and row.get("wespeaker_sim") is not None:
                sim_by_clip_id[str(row["clip_id"])] = float(row["wespeaker_sim"])

    exclude_ids = set(config.exclude_clip_ids)
    split_reports: dict[str, Any] = {}
    cleaned_paths: dict[str, Path] = {}
    for split_name in ("train", "val", "eval_30"):
        src_list = ds_dir / f"{split_name}.list"
        if not src_list.is_file():
            raise FileNotFoundError(f"Missing split list: {src_list}")
        dst_cleaned = ds_dir / f"{split_name}.cleaned"
        split_reports[split_name] = _clean_single_split(
            list_path=src_list,
            cleaned_out_path=dst_cleaned,
            wavs_root=wavs_root,
            blank_tone_id=config.blank_tone_id,
            device=dev,
            compute_bert=True,
            sim_by_clip_id=sim_by_clip_id,
            min_wespeaker_sim=config.min_wespeaker_sim if split_name != "eval_30" else 0.0,
            exclude_clip_ids=exclude_ids,
            sanitize_ellipsis=bool(getattr(config, "sanitize_ellipsis", True)),
        )
        cleaned_paths[split_name] = dst_cleaned

    # Free DeBERTa VRAM after feature extraction
    from style_bert_vits2_rp.nlp import bert_models

    bert_models.unload_all_models()
    if torch.cuda.is_available():
        torch.cuda.empty_cache()

    # Copy style_vectors.npy and write 3.0.0-RP-JP-Extra config.json to both work & model_assets
    shutil.copy2(style_vec_path, dirs["assets"] / "style_vectors.npy")
    rp_cfg = build_rp_v3_config_dict(
        config,
        train_list_path=str(cleaned_paths["train"]),
        val_list_path=str(cleaned_paths["val"]),
        style2id=style2id,
        slm_model_path=config.slm_model_id,
    )
    cfg_json_text = json.dumps(rp_cfg, ensure_ascii=False, indent=2)
    (dirs["work"] / "config.json").write_text(cfg_json_text, encoding="utf-8")
    (dirs["assets"] / "config.json").write_text(cfg_json_text, encoding="utf-8")

    pretrained = download_pretrained_weights(config, hf_token=hf_token)

    summary = {
        "dataset_dir": str(ds_dir),
        "assets_dir": str(dirs["assets"]),
        "style2id": style2id,
        "style_vectors_shape": list(style_vecs.shape),
        "splits": split_reports,
        "pretrained": {k: (str(v) if v else None) for k, v in pretrained.items()},
    }
    (dirs["work"] / "prepare_summary.json").write_text(
        json.dumps(summary, ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    return summary
