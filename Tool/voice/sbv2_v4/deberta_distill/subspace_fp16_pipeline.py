#!/usr/bin/env python3
"""Colab subspace-aligned DeBERTa distillation & overflow-safe mixed-FP16 ONNX pipeline.

Designed for resident low-RAM / low-VRAM GPU TTS inference (DirectML or CUDA)
with stock official Style-Bert-VITS2 2.7.0-JP-Extra acoustic models:
1. Extract frozen `enc_p.ja_bert_proj` (1024 -> 192) from any target `.safetensors`
   or `.pth` SBV2 checkpoint.
2. Train or warm-start fine-tune a pruned 4/6/8-layer DeBERTa-v2 student using
   65% frozen 192-dim prosodic subspace loss + 35% full 1024-dim teacher loss
   with 3x punctuation / final-particle weighting.
3. Export a drop-in 2-input (`input_ids`, `attention_mask`) -> FP32 `[B, L, 1024]`
   ONNX graph and convert it to overflow-safe mixed-precision FP16 (`model_distill_fp16.onnx`).
4. Convert stock acoustic ONNX models (`<stem>.onnx`) to overflow-safe mixed-precision
   FP16 (`<stem>_fp16.onnx`) with automated finite/cosine/SNR parity verification.
"""

from __future__ import annotations

import argparse
import json
import math
import random
import time
from pathlib import Path
from typing import Any

import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F
from torch.utils.data import DataLoader

from .model import (
    DEFAULT_TEACHER_MODEL,
    DistilledDebertaStudent,
    DistillStudentConfig,
    compute_distill_loss,
    load_student_checkpoint,
    save_student_checkpoint,
)
from .trainer import (
    _PROSODY_PUNCT_CHARS,
    SentenceDataset,
    build_prosody_token_weights,
    collect_hf_japanese_sentences,
    extract_texts_from_esd_list,
)

# Conservative FP32 op blocklists for overflow-safe mixed-precision FP16 ONNX.
# Keeps MatMul / Gemm / Conv / ConvTranspose / Gather weights in FP16 while
# protecting normalization, softmax, exponentials, and phase/duration math in FP32.
DEBERTA_FP16_OP_BLOCKLIST: tuple[str, ...] = (
    "LayerNormalization",
    "SimplifiedLayerNormalization",
    "SkipLayerNormalization",
    "Softmax",
    "ReduceMean",
    "ReduceSum",
    "Pow",
    "Sqrt",
    "Div",
    "Erf",
    "Erfc",
    "Gelu",
    "Exp",
    "Log",
    "Range",
    "Where",
    "Cast",
    "TopK",
    "ArgMax",
)

ACOUSTIC_FP16_OP_BLOCKLIST: tuple[str, ...] = (
    "LayerNormalization",
    "Softmax",
    "ReduceMean",
    "ReduceSum",
    "Pow",
    "Sqrt",
    "Div",
    "Exp",
    "Log",
    "Sin",
    "Cos",
    "Atan",
    "STFT",
    "DFT",
    "Resize",
    "GridSample",
    "RandomNormalLike",
    "CumSum",
    "TopK",
    "Cast",
    "Where",
    "Range",
)

_JA_BERT_PROJ_WEIGHT_CANDIDATES: tuple[str, ...] = (
    "enc_p.ja_bert_proj.weight",
    "base.enc_p.ja_bert_proj.weight",
    "enc_p.bert_proj.weight",
    "base.enc_p.bert_proj.weight",
)

_JA_BERT_PROJ_BIAS_CANDIDATES: tuple[str, ...] = (
    "enc_p.ja_bert_proj.bias",
    "base.enc_p.ja_bert_proj.bias",
    "enc_p.bert_proj.bias",
    "base.enc_p.bert_proj.bias",
)


def extract_frozen_ja_bert_proj(
    checkpoint_path: Path,
) -> tuple[torch.Tensor, torch.Tensor | None]:
    """Extract `(weight[out, in], bias[out] | None)` from an SBV2 checkpoint.

    Handles both `nn.Conv1d(1024, 192, 1)` weights (`[192, 1024, 1]`) and
    `nn.Linear(1024, 192)` weights (`[192, 1024]`).
    """
    ckpt = Path(checkpoint_path).resolve()
    if not ckpt.is_file():
        raise FileNotFoundError(f"Acoustic checkpoint not found: {ckpt}")

    if ckpt.suffix.lower() == ".safetensors":
        from safetensors.torch import load_file

        state: dict[str, torch.Tensor] = load_file(str(ckpt), device="cpu")
    else:
        raw = torch.load(ckpt, map_location="cpu", weights_only=False)
        state = raw.get("model", raw) if isinstance(raw, dict) else raw

    weight: torch.Tensor | None = None
    bias: torch.Tensor | None = None
    for key in _JA_BERT_PROJ_WEIGHT_CANDIDATES:
        if key in state:
            weight = state[key].detach().float().contiguous()
            break
    for key in _JA_BERT_PROJ_BIAS_CANDIDATES:
        if key in state:
            bias = state[key].detach().float().contiguous()
            break

    if weight is None:
        raise KeyError(
            f"None of {_JA_BERT_PROJ_WEIGHT_CANDIDATES} found in {ckpt.name}"
        )
    if weight.ndim == 3 and weight.shape[-1] == 1:
        weight = weight.squeeze(-1).contiguous()
    if weight.ndim != 2:
        raise ValueError(
            f"Expected 2D/Conv1d-1x1 ja_bert_proj weight, got shape {tuple(weight.shape)}"
        )
    if bias is not None and bias.ndim != 1:
        bias = bias.reshape(-1).contiguous()
    return weight, bias


def compute_subspace_distill_loss(
    student_feats: torch.Tensor,
    teacher_feats: torch.Tensor,
    attention_mask: torch.Tensor,
    proj_weight: torch.Tensor,
    proj_bias: torch.Tensor | None = None,
    *,
    token_weights: torch.Tensor | None = None,
    subspace_weight: float = 0.65,
    full_weight: float = 0.35,
) -> tuple[torch.Tensor, dict[str, float]]:
    """Compute weighted frozen-subspace (192-D) + full-space (1024-D) distillation loss."""
    w = proj_weight.to(device=student_feats.device, dtype=torch.float32)
    b = (
        proj_bias.to(device=student_feats.device, dtype=torch.float32)
        if proj_bias is not None
        else None
    )

    s_1024 = student_feats.float()
    t_1024 = teacher_feats.float()
    s_sub = F.linear(s_1024, w, b)
    t_sub = F.linear(t_1024, w, b)

    sub_loss, sub_m = compute_distill_loss(
        s_sub, t_sub, attention_mask, token_weights=token_weights
    )
    full_loss, full_m = compute_distill_loss(
        s_1024, t_1024, attention_mask, token_weights=token_weights
    )
    total = subspace_weight * sub_loss + full_weight * full_loss
    return total, {
        "loss": float(total.item()),
        "cos192": sub_m["cos"],
        "scos192": sub_m["mean_cos"],
        "mse192": sub_m["mse"],
        "cos1024": full_m["cos"],
        "mse1024": full_m["mse"],
    }


class TwoInputDebertaWrapper(nn.Module):
    """Drop-in 2-input wrapper (`input_ids`, `attention_mask` -> FP32 `[B, L, 1024]`)."""

    def __init__(self, student: DistilledDebertaStudent) -> None:
        super().__init__()
        self.student = student

    def forward(
        self,
        input_ids: torch.Tensor,
        attention_mask: torch.Tensor,
    ) -> torch.Tensor:
        return self.student(input_ids, attention_mask, token_type_ids=None).float()


class SafeFp16LayerNorm(nn.Module):
    """Execute LayerNorm in FP32 while surrounding MatMul/Embedding run in FP16."""

    def __init__(self, ln: nn.LayerNorm) -> None:
        super().__init__()
        self.ln = ln.float()

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        return self.ln(x.float()).to(x.dtype)


def _wrap_layernorms_fp32(module: nn.Module) -> None:
    for name, child in list(module.named_children()):
        if isinstance(child, nn.LayerNorm):
            setattr(module, name, SafeFp16LayerNorm(child))
        else:
            _wrap_layernorms_fp32(child)


def export_safe_fp16_deberta_onnx(
    student: DistilledDebertaStudent,
    output_onnx: Path,
    *,
    opset: int = 17,
) -> dict[str, Any]:
    """Export an overflow-safe, DirectML-compatible single-file mixed-FP16 DeBERTa ONNX.

    Runs Embedding/Linear/Attention weights in FP16 while wrapping every LayerNorm in FP32
    and keeping graph output in FP32 (`[B, L, 1024]`). Uses opset 17 legacy tracer for
    DirectML `Reshape` compatibility and avoids `onnxconverter-common` graph-walk stalls.
    """
    import copy
    import inspect

    import onnx

    fp16_student = copy.deepcopy(student).cpu().eval().half()
    _wrap_layernorms_fp32(fp16_student)
    wrapper = TwoInputDebertaWrapper(fp16_student).eval()

    vocab_size = int(getattr(getattr(fp16_student.backbone, "config", None), "vocab_size", 128))
    if hasattr(fp16_student.backbone, "emb") and hasattr(
        fp16_student.backbone.emb, "num_embeddings"
    ):
        vocab_size = min(vocab_size, int(fp16_student.backbone.emb.num_embeddings))
    max_tok = max(8, min(vocab_size, 1000))
    dummy_ids = torch.randint(0, max_tok, (1, 32), dtype=torch.long)
    dummy_mask = torch.ones((1, 32), dtype=torch.long)

    out_path = Path(output_onnx).resolve()
    out_path.parent.mkdir(parents=True, exist_ok=True)
    export_kwargs: dict[str, Any] = {
        "input_names": ["input_ids", "attention_mask"],
        "output_names": ["hidden_state"],
        "dynamic_axes": {
            "input_ids": {0: "batch", 1: "seq"},
            "attention_mask": {0: "batch", 1: "seq"},
            "hidden_state": {0: "batch", 1: "seq"},
        },
        "opset_version": opset,
        "do_constant_folding": True,
    }
    if "dynamo" in inspect.signature(torch.onnx.export).parameters:
        export_kwargs["dynamo"] = False

    with torch.no_grad():
        torch.onnx.export(wrapper, (dummy_ids, dummy_mask), str(out_path), **export_kwargs)

    m = onnx.load(str(out_path))
    data_sidecar = out_path.with_name(f"{out_path.name}.data")
    onnx.save_model(m, str(out_path))
    if data_sidecar.is_file():
        data_sidecar.unlink()

    fp16_cnt = sum(1 for i in m.graph.initializer if i.data_type == onnx.TensorProto.FLOAT16)
    fp32_cnt = sum(1 for i in m.graph.initializer if i.data_type == onnx.TensorProto.FLOAT)
    return {
        "output_onnx": str(out_path),
        "size_mb": round(out_path.stat().st_size / (1024 * 1024), 2),
        "fp16_initializers": fp16_cnt,
        "fp32_initializers": fp32_cnt,
        "inputs": ["input_ids", "attention_mask"],
        "outputs": ["hidden_state"],
        "opset": opset,
    }


def export_two_input_onnx(
    student: DistilledDebertaStudent,
    output_onnx: Path,
    *,
    device: torch.device | str = "cpu",
    opset: int = 17,
) -> dict[str, Any]:
    """Export a 2-input FP32 ONNX graph compatible with `OrtStockSbv2Backend`."""
    dev = torch.device(device)
    student.eval()
    wrapper = TwoInputDebertaWrapper(student).to(dev)
    wrapper.eval()

    vocab_size = int(getattr(getattr(student.backbone, "config", None), "vocab_size", 128))
    if hasattr(student.backbone, "emb") and hasattr(student.backbone.emb, "num_embeddings"):
        vocab_size = min(vocab_size, int(student.backbone.emb.num_embeddings))
    max_tok = max(8, min(vocab_size, 1000))
    dummy_ids = torch.randint(0, max_tok, (1, 32), dtype=torch.long, device=dev)
    dummy_mask = torch.ones((1, 32), dtype=torch.long, device=dev)

    out_path = Path(output_onnx).resolve()
    out_path.parent.mkdir(parents=True, exist_ok=True)
    export_kwargs: dict[str, Any] = {
        "input_names": ["input_ids", "attention_mask"],
        "output_names": ["hidden_state"],
        "dynamic_axes": {
            "input_ids": {0: "batch", 1: "seq"},
            "attention_mask": {0: "batch", 1: "seq"},
            "hidden_state": {0: "batch", 1: "seq"},
        },
        "opset_version": opset,
        "do_constant_folding": True,
    }
    import inspect

    with torch.no_grad():
        try:
            torch.onnx.export(
                wrapper,
                (dummy_ids, dummy_mask),
                str(out_path),
                **export_kwargs,
            )
        except Exception:
            if "dynamo" in inspect.signature(torch.onnx.export).parameters:
                torch.onnx.export(
                    wrapper,
                    (dummy_ids, dummy_mask),
                    str(out_path),
                    dynamo=False,
                    **export_kwargs,
                )
            else:
                raise
    return {
        "onnx_path": str(out_path),
        "size_mb": round(out_path.stat().st_size / (1024 * 1024), 2),
        "inputs": ["input_ids", "attention_mask"],
        "outputs": ["hidden_state"],
    }


def convert_onnx_safe_fp16(
    input_onnx: Path,
    output_onnx: Path,
    *,
    mode: str = "deberta",
    op_block_list: list[str] | tuple[str, ...] | None = None,
    external_data: bool = False,
) -> dict[str, Any]:
    """Convert an FP32 ONNX model to overflow-safe mixed-precision FP16.

    Preserves graph input/output types as FP32 (`keep_io_types=True`) and keeps
    numerically sensitive ops in FP32 via `op_block_list`.
    """
    import onnx
    from onnxconverter_common import float16 as onnx_fp16

    src = Path(input_onnx).resolve()
    dst = Path(output_onnx).resolve()
    if not src.is_file():
        raise FileNotFoundError(f"Input ONNX not found: {src}")
    dst.parent.mkdir(parents=True, exist_ok=True)

    if op_block_list is None:
        if mode == "deberta":
            blocklist = list(DEBERTA_FP16_OP_BLOCKLIST)
        elif mode == "acoustic":
            blocklist = list(ACOUSTIC_FP16_OP_BLOCKLIST)
        else:
            raise ValueError(f"Unsupported FP16 conversion mode: {mode}")
    else:
        blocklist = list(op_block_list)

    model = onnx.load(str(src))
    # Large external-data ONNX graphs (>50 MB, e.g. VITS2 acoustic) can stall
    # inside onnxconverter_common's in-memory shape inference pass; disable it
    # for large graphs while keeping keep_io_types=True and op_block_list intact.
    src_data = src.with_name(f"{src.name}.data")
    total_src_bytes = src.stat().st_size + (
        src_data.stat().st_size if src_data.is_file() else 0
    )
    fp16_model = onnx_fp16.convert_float_to_float16(
        model,
        keep_io_types=True,
        op_block_list=blocklist,
        disable_shape_infer=total_src_bytes > 50 * 1024 * 1024,
    )

    if external_data:
        data_name = f"{dst.name}.data"
        data_path = dst.parent / data_name
        if data_path.exists():
            data_path.unlink()
        onnx.save_model(
            fp16_model,
            str(dst),
            save_as_external_data=True,
            all_tensors_to_one_file=True,
            location=data_name,
            size_threshold=1024,
        )
        total_bytes = dst.stat().st_size + (
            data_path.stat().st_size if data_path.is_file() else 0
        )
    else:
        onnx.save_model(fp16_model, str(dst))
        total_bytes = dst.stat().st_size

    fp16_count = sum(
        1 for init in fp16_model.graph.initializer if init.data_type == onnx.TensorProto.FLOAT16
    )
    fp32_count = sum(
        1 for init in fp16_model.graph.initializer if init.data_type == onnx.TensorProto.FLOAT
    )
    return {
        "input_onnx": str(src),
        "output_onnx": str(dst),
        "mode": mode,
        "size_mb": round(total_bytes / (1024 * 1024), 2),
        "fp16_initializers": fp16_count,
        "fp32_initializers": fp32_count,
        "op_block_list": blocklist,
    }


def verify_onnx_fp16_parity(
    fp32_onnx: Path,
    fp16_onnx: Path,
    sample_inputs: dict[str, np.ndarray],
    *,
    min_cosine: float = 0.999,
    providers: list[str] | None = None,
) -> dict[str, Any]:
    """Run FP32 vs mixed-FP16 ONNX parity check (finite + cosine + max abs diff)."""
    import onnxruntime as ort

    eps = providers or ["CPUExecutionProvider"]
    sess32 = ort.InferenceSession(str(fp32_onnx), providers=eps)
    sess16 = ort.InferenceSession(str(fp16_onnx), providers=eps)

    out32 = np.asarray(sess32.run(None, sample_inputs)[0], dtype=np.float32)
    out16 = np.asarray(sess16.run(None, sample_inputs)[0], dtype=np.float32)

    finite = bool(np.all(np.isfinite(out32)) and np.all(np.isfinite(out16)))
    flat32 = out32.reshape(-1)
    flat16 = out16.reshape(-1)
    denom = float(np.linalg.norm(flat32) * np.linalg.norm(flat16))
    cos = float(np.dot(flat32, flat16) / max(denom, 1e-12)) if finite else 0.0
    diff = np.abs(flat32 - flat16) if finite else np.array([float("inf")])
    max_abs = float(np.max(diff))
    mean_abs = float(np.mean(diff))
    rms_err = float(np.sqrt(np.mean((flat32 - flat16) ** 2))) if finite else float("inf")
    rms_ref = float(np.sqrt(np.mean(flat32**2))) if finite else 0.0
    snr_db = (
        float(20.0 * math.log10(max(rms_ref, 1e-12) / max(rms_err, 1e-12)))
        if finite
        else float("-inf")
    )

    passed = bool(finite and cos >= min_cosine)
    return {
        "passed": passed,
        "finite": finite,
        "cosine_sim": round(cos, 6),
        "max_abs_diff": round(max_abs, 6),
        "mean_abs_diff": round(mean_abs, 6),
        "snr_db": round(snr_db, 2),
        "shape": list(out16.shape),
    }


def prune_deberta_layers(
    model_name: str,
    keep_layers: list[int],
    *,
    teacher_model_name: str = DEFAULT_TEACHER_MODEL,
    teacher_hidden_size: int = 1024,
    projector_type: str = "linear",
    projector_hidden_size: int = 768,
) -> DistilledDebertaStudent:
    """Create a pruned-layer DeBERTa-v2 student keeping selected transformer layer indices."""
    from transformers import AutoModel

    backbone = AutoModel.from_pretrained(model_name)
    encoder_layers = backbone.encoder.layer
    if max(keep_layers) >= len(encoder_layers) or min(keep_layers) < 0:
        raise ValueError(
            f"keep_layers {keep_layers} out of range for {len(encoder_layers)} layers"
        )
    backbone.encoder.layer = nn.ModuleList([encoder_layers[i] for i in keep_layers])
    backbone.config.num_hidden_layers = len(keep_layers)

    student_hidden = int(backbone.config.hidden_size)
    cfg = DistillStudentConfig(
        teacher_model_name=teacher_model_name,
        student_model_name=f"{model_name}#pruned{len(keep_layers)}_subspace",
        teacher_hidden_size=teacher_hidden_size,
        student_hidden_size=student_hidden,
        projector_hidden_size=projector_hidden_size,
        projector_type=projector_type,
    )
    return DistilledDebertaStudent(backbone=backbone, cfg=cfg)


def _evaluate_subspace(
    student: DistilledDebertaStudent,
    teacher: nn.Module,
    tokenizer: Any,
    sentences: list[str],
    proj_weight: torch.Tensor,
    proj_bias: torch.Tensor | None,
    *,
    device: torch.device,
    batch_size: int = 64,
    max_length: int = 192,
) -> dict[str, float]:
    student.eval()
    sums = {
        "loss": 0.0,
        "cos192": 0.0,
        "scos192": 0.0,
        "mse192": 0.0,
        "cos1024": 0.0,
        "mse1024": 0.0,
    }
    n_batches = 0
    amp_dtype = torch.bfloat16 if device.type == "cuda" else torch.float32

    with torch.no_grad():
        for i in range(0, len(sentences), batch_size):
            batch_texts = sentences[i : i + batch_size]
            enc = tokenizer(
                batch_texts,
                padding=True,
                truncation=True,
                max_length=max_length,
                return_tensors="pt",
            )
            input_ids = enc["input_ids"].to(device, non_blocking=True)
            attention_mask = enc["attention_mask"].to(device, non_blocking=True)
            with torch.autocast(
                device_type=device.type, dtype=amp_dtype, enabled=device.type == "cuda"
            ):
                t_out = teacher(
                    input_ids=input_ids,
                    attention_mask=attention_mask,
                    output_hidden_states=True,
                    return_dict=True,
                )
                t_feats = t_out.hidden_states[student.cfg.teacher_layer_index]
                s_feats = student(input_ids, attention_mask, token_type_ids=None)
            _, metrics = compute_subspace_distill_loss(
                s_feats, t_feats, attention_mask, proj_weight, proj_bias
            )
            for k in sums:
                sums[k] += metrics[k]
            n_batches += 1

    student.train()
    denom = max(1, n_batches)
    return {k: round(v / denom, 6) for k, v in sums.items()}


def run_subspace_distillation(
    *,
    output_dir: Path,
    acoustic_ckpt: Path,
    teacher_model_name: str = DEFAULT_TEACHER_MODEL,
    student_model_name: str = "ku-nlp/deberta-v2-base-japanese-char-wwm",
    warmstart_ckpt: Path | None = None,
    keep_layers: list[int] | None = None,
    projector_type: str = "linear",
    corpus_size: int = 120000,
    val_size: int = 2000,
    extra_train_list: Path | None = None,
    eval30_list: Path | None = None,
    epochs: int = 5,
    batch_size: int = 64,
    lr: float = 2e-4,
    weight_decay: float = 1e-2,
    max_length: int = 192,
    prosody_boost: float = 3.0,
    seed: int = 42,
    export_fp16: bool = True,
) -> dict[str, Any]:
    """Run Colab GPU subspace-aligned distillation and export safe FP16 ONNX."""
    from transformers import AutoModel, AutoTokenizer

    torch.manual_seed(seed)
    random.seed(seed)
    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    out_dir = Path(output_dir).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    proj_w, proj_b = extract_frozen_ja_bert_proj(acoustic_ckpt)
    print(
        f"=== Subspace-Aligned DeBERTa Distillation ({device}) ===\n"
        f"Acoustic ja_bert_proj: weight={tuple(proj_w.shape)} "
        f"bias={tuple(proj_b.shape) if proj_b is not None else None}",
        flush=True,
    )

    tokenizer = AutoTokenizer.from_pretrained(teacher_model_name)
    eval30_texts = (
        extract_texts_from_esd_list(eval30_list)
        if eval30_list and eval30_list.is_file()
        else []
    )
    eval30_set = set(eval30_texts)
    extra_train = (
        [t for t in extract_texts_from_esd_list(extra_train_list) if t not in eval30_set]
        if extra_train_list and extra_train_list.is_file()
        else []
    )

    raw_sentences = collect_hf_japanese_sentences(
        corpus_size + val_size, seed=seed, exclude_set=eval30_set
    )
    val_texts = raw_sentences[: min(val_size, len(raw_sentences) // 10)]
    train_texts = raw_sentences[len(val_texts) :]
    if extra_train:
        train_texts.extend(extra_train * 8)
    random.Random(seed).shuffle(train_texts)

    teacher = AutoModel.from_pretrained(
        teacher_model_name,
        torch_dtype=torch.bfloat16 if device.type == "cuda" else torch.float32,
    ).to(device)
    teacher.eval()
    for p in teacher.parameters():
        p.requires_grad_(False)

    if warmstart_ckpt is not None:
        student = load_student_checkpoint(warmstart_ckpt, device=device)
        student.train()
    else:
        layers = keep_layers or [0, 2, 4, 6, 8, 10]
        student = prune_deberta_layers(
            student_model_name,
            layers,
            teacher_model_name=teacher_model_name,
            teacher_hidden_size=int(teacher.config.hidden_size),
            projector_type=projector_type,
        ).to(device)

    student_params = sum(p.numel() for p in student.parameters())
    print(f"Student params: {student_params / 1e6:.2f}M", flush=True)

    prosody_token_ids = {
        tid
        for tok, tid in tokenizer.get_vocab().items()
        if any(ch in _PROSODY_PUNCT_CHARS for ch in tok)
    }
    if tokenizer.cls_token_id is not None:
        prosody_token_ids.add(int(tokenizer.cls_token_id))
    if tokenizer.sep_token_id is not None:
        prosody_token_ids.add(int(tokenizer.sep_token_id))

    decay_params = [
        p
        for n, p in student.named_parameters()
        if p.requires_grad and p.ndim >= 2 and "LayerNorm" not in n
    ]
    no_decay_params = [
        p
        for n, p in student.named_parameters()
        if p.requires_grad and (p.ndim < 2 or "LayerNorm" in n)
    ]
    optimizer = torch.optim.AdamW(
        [
            {"params": decay_params, "weight_decay": weight_decay},
            {"params": no_decay_params, "weight_decay": 0.0},
        ],
        lr=lr,
        betas=(0.9, 0.98),
        eps=1e-6,
    )

    loader = DataLoader(
        SentenceDataset(train_texts), batch_size=batch_size, shuffle=True, drop_last=False
    )
    total_steps = max(1, len(loader) * epochs)
    warmup_steps = max(100, int(total_steps * 0.05))

    def lr_lambda(step: int) -> float:
        if step < warmup_steps:
            return float(step + 1) / float(warmup_steps)
        prog = float(step - warmup_steps) / float(max(1, total_steps - warmup_steps))
        return 0.05 + 0.95 * 0.5 * (1.0 + math.cos(math.pi * min(1.0, prog)))

    scheduler = torch.optim.lr_scheduler.LambdaLR(optimizer, lr_lambda)
    amp_dtype = torch.bfloat16 if device.type == "cuda" else torch.float32

    best_score = -1.0
    history: list[dict[str, Any]] = []
    global_step = 0
    t0 = time.time()

    for epoch in range(1, epochs + 1):
        student.train()
        running_loss = 0.0
        running_cos192 = 0.0

        for step_in_ep, batch_texts in enumerate(loader, start=1):
            enc = tokenizer(
                list(batch_texts),
                padding=True,
                truncation=True,
                max_length=max_length,
                return_tensors="pt",
            )
            input_ids = enc["input_ids"].to(device, non_blocking=True)
            attention_mask = enc["attention_mask"].to(device, non_blocking=True)
            tok_weights = build_prosody_token_weights(
                input_ids, prosody_token_ids, boost=prosody_boost
            )

            with (
                torch.no_grad(),
                torch.autocast(
                    device_type=device.type, dtype=amp_dtype, enabled=device.type == "cuda"
                ),
            ):
                t_out = teacher(
                    input_ids=input_ids,
                    attention_mask=attention_mask,
                    output_hidden_states=True,
                    return_dict=True,
                )
                t_feats = t_out.hidden_states[student.cfg.teacher_layer_index]

            optimizer.zero_grad(set_to_none=True)
            with torch.autocast(
                device_type=device.type, dtype=amp_dtype, enabled=device.type == "cuda"
            ):
                s_feats = student(input_ids, attention_mask, token_type_ids=None)
            loss, metrics = compute_subspace_distill_loss(
                s_feats,
                t_feats,
                attention_mask,
                proj_w,
                proj_b,
                token_weights=tok_weights,
            )
            loss.backward()
            torch.nn.utils.clip_grad_norm_(student.parameters(), 1.0)
            optimizer.step()
            scheduler.step()

            global_step += 1
            running_loss += metrics["loss"]
            running_cos192 += metrics["cos192"]

            if global_step % 250 == 0 or global_step == total_steps:
                elapsed = (time.time() - t0) / 60.0
                print(
                    f"[Ep {epoch}/{epochs} Step {global_step}/{total_steps}] "
                    f"loss={running_loss / step_in_ep:.4f} "
                    f"cos192={running_cos192 / step_in_ep:.4f} "
                    f"lr={scheduler.get_last_lr()[0]:.2e} elapsed={elapsed:.1f}m",
                    flush=True,
                )

        val_m = _evaluate_subspace(
            student,
            teacher,
            tokenizer,
            val_texts,
            proj_w,
            proj_b,
            device=device,
            batch_size=batch_size,
            max_length=max_length,
        )
        eval30_m = (
            _evaluate_subspace(
                student,
                teacher,
                tokenizer,
                eval30_texts,
                proj_w,
                proj_b,
                device=device,
                batch_size=32,
                max_length=max_length,
            )
            if eval30_texts
            else {}
        )
        rec = {
            "epoch": epoch,
            "step": global_step,
            "val": val_m,
            "eval30": eval30_m,
            "elapsed_min": round((time.time() - t0) / 60.0, 2),
        }
        history.append(rec)
        print(f"=== Epoch {epoch} Eval === val={val_m} | eval30={eval30_m}", flush=True)

        score = float(eval30_m.get("cos192", val_m["cos192"]))
        if score > best_score:
            best_score = score
            save_student_checkpoint(
                student,
                out_dir / "best_student",
                tokenizer=tokenizer,
                metrics={"best_epoch": epoch, "val": val_m, "eval30": eval30_m, "history": history},
            )

    summary: dict[str, Any] = {
        "acoustic_ckpt": str(acoustic_ckpt),
        "student_params": student_params,
        "best_cos192": round(best_score, 6),
        "history": history,
    }

    if export_fp16:
        best = load_student_checkpoint(out_dir / "best_student", device="cpu")
        fp32_onnx = out_dir / "best_student" / "model_distill_fp32.onnx"
        fp16_onnx = out_dir / "best_student" / "model_distill_fp16.onnx"
        export_info = export_two_input_onnx(best, fp32_onnx, device="cpu")
        fp16_info = export_safe_fp16_deberta_onnx(best, fp16_onnx, opset=17)
        sample_enc = tokenizer(
            ["旅を続けながら、この美しい世界を気ままに巡る才色兼備の魔女は、一体誰でしょう？"],
            return_tensors="np",
        )
        parity = verify_onnx_fp16_parity(
            fp32_onnx,
            fp16_onnx,
            {
                "input_ids": sample_enc["input_ids"].astype(np.int64),
                "attention_mask": sample_enc["attention_mask"].astype(np.int64),
            },
            min_cosine=0.999,
        )
        summary["onnx_fp32"] = export_info
        summary["onnx_fp16"] = fp16_info
        summary["fp16_parity"] = parity
        print(f"FP16 export & parity: {parity}", flush=True)

    (out_dir / "subspace_distill_summary.json").write_text(
        json.dumps(summary, ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    print("SUBSPACE_FP16_DISTILL_DONE", flush=True)
    return summary


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Colab subspace-aligned DeBERTa distillation & safe mixed-FP16 ONNX pipeline"
    )
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_distill = sub.add_parser("distill", help="Train/fine-tune subspace-aligned DeBERTa + export FP16")
    p_distill.add_argument("--output-dir", type=Path, required=True)
    p_distill.add_argument("--acoustic-ckpt", type=Path, required=True)
    p_distill.add_argument("--warmstart-ckpt", type=Path, default=None)
    p_distill.add_argument("--student", default="ku-nlp/deberta-v2-base-japanese-char-wwm")
    p_distill.add_argument("--keep-layers", default="0,2,4,6,8,10")
    p_distill.add_argument("--projector-type", choices=["linear", "mlp"], default="linear")
    p_distill.add_argument("--corpus-size", type=int, default=120000)
    p_distill.add_argument("--val-size", type=int, default=2000)
    p_distill.add_argument("--extra-train-list", type=Path, default=None)
    p_distill.add_argument("--eval30-list", type=Path, default=None)
    p_distill.add_argument("--epochs", type=int, default=5)
    p_distill.add_argument("--batch-size", type=int, default=64)
    p_distill.add_argument("--lr", type=float, default=2e-4)
    p_distill.add_argument("--prosody-boost", type=float, default=3.0)
    p_distill.add_argument("--no-fp16", action="store_true")

    p_bert = sub.add_parser("convert-bert-fp16", help="Export/convert distilled BERT checkpoint or ONNX to safe FP16")
    p_bert.add_argument("--checkpoint-dir", type=Path, default=None)
    p_bert.add_argument("--input-onnx", type=Path, default=None)
    p_bert.add_argument("--output-onnx", type=Path, required=True)
    p_bert.add_argument("--min-cosine", type=float, default=0.999)

    p_ac = sub.add_parser("convert-acoustic-fp16", help="Convert stock SBV2 acoustic ONNX to safe mixed-FP16")
    p_ac.add_argument("--input-onnx", type=Path, required=True)
    p_ac.add_argument("--output-onnx", type=Path, required=True)
    p_ac.add_argument("--external-data", action="store_true")

    args = parser.parse_args(argv)

    if args.cmd == "distill":
        layers = [int(x.strip()) for x in args.keep_layers.split(",") if x.strip()]
        run_subspace_distillation(
            output_dir=args.output_dir,
            acoustic_ckpt=args.acoustic_ckpt,
            student_model_name=args.student,
            warmstart_ckpt=args.warmstart_ckpt,
            keep_layers=layers,
            projector_type=args.projector_type,
            corpus_size=args.corpus_size,
            val_size=args.val_size,
            extra_train_list=args.extra_train_list,
            eval30_list=args.eval30_list,
            epochs=args.epochs,
            batch_size=args.batch_size,
            lr=args.lr,
            prosody_boost=args.prosody_boost,
            export_fp16=not args.no_fp16,
        )
        return 0

    if args.cmd == "convert-bert-fp16":
        if args.checkpoint_dir is not None:
            student = load_student_checkpoint(args.checkpoint_dir, device="cpu")
            tmp_fp32 = args.output_onnx.with_name(f"{args.output_onnx.stem}_tmp_fp32.onnx")
            export_two_input_onnx(student, tmp_fp32, device="cpu")
            info = export_safe_fp16_deberta_onnx(student, args.output_onnx, opset=17)
            src_onnx = tmp_fp32
        elif args.input_onnx is not None:
            src_onnx = args.input_onnx
            tmp_fp32 = None
            info = convert_onnx_safe_fp16(src_onnx, args.output_onnx, mode="deberta")
        else:
            raise SystemExit("Provide either --checkpoint-dir or --input-onnx")

        rng = np.random.default_rng(42)
        sample = {
            "input_ids": rng.integers(5, 500, size=(1, 24), dtype=np.int64),
            "attention_mask": np.ones((1, 24), dtype=np.int64),
        }
        parity = verify_onnx_fp16_parity(
            src_onnx, args.output_onnx, sample, min_cosine=args.min_cosine
        )
        if tmp_fp32 is not None and tmp_fp32.exists():
            tmp_fp32.unlink()
            sidecar = tmp_fp32.with_name(f"{tmp_fp32.name}.data")
            if sidecar.exists():
                sidecar.unlink()
        print(json.dumps({"conversion": info, "parity": parity}, ensure_ascii=False, indent=2))
        return 0 if parity["passed"] else 1

    if args.cmd == "convert-acoustic-fp16":
        info = convert_onnx_safe_fp16(
            args.input_onnx,
            args.output_onnx,
            mode="acoustic",
            external_data=bool(args.external_data),
        )
        print(json.dumps(info, ensure_ascii=False, indent=2))
        return 0

    return 1


if __name__ == "__main__":
    raise SystemExit(main())
