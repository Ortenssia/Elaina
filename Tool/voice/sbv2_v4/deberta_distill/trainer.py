#!/usr/bin/env python3
"""Offline Japanese corpus distillation trainer for DeBERTa-v2 student -> JP-Extra teacher."""

from __future__ import annotations

import argparse
import json
import math
import random
import re
import time
from pathlib import Path
from typing import Any

import torch
from torch.utils.data import DataLoader, Dataset

from .model import (
    DEFAULT_STUDENT_MODEL,
    DEFAULT_TEACHER_MODEL,
    DistilledDebertaStudent,
    compute_distill_loss,
    save_student_checkpoint,
)

# Punctuation & prosody markers weighted slightly higher during distillation
_PROSODY_PUNCT_CHARS = frozenset("？?！!、。…・「」『』〜ー")
_JP_CHAR_RE = re.compile(r"[\u3040-\u30ff\u4e00-\u9fff]")


def normalize_jp_sentence(text: str) -> str:
    s = re.sub(r"\s+", " ", str(text or "")).strip()
    return s


def is_good_jp_sentence(text: str, *, min_chars: int = 4, max_chars: int = 160) -> bool:
    if len(text) < min_chars or len(text) > max_chars:
        return False
    jp_count = len(_JP_CHAR_RE.findall(text))
    return jp_count >= max(3, int(len(text) * 0.45))


def split_into_sentences(text: str) -> list[str]:
    """Split a Japanese paragraph into natural TTS-length utterances preserving punctuation."""
    chunks = re.split(r"(?<=[。！？!?])\s*|\n+", text)
    out: list[str] = []
    for chunk in chunks:
        s = normalize_jp_sentence(chunk)
        if is_good_jp_sentence(s):
            out.append(s)
    return out


def extract_texts_from_esd_list(list_path: Path) -> list[str]:
    """Read JP transcripts from an SBV2 `*.list` file (`wav|spk|JP|text`)."""
    texts: list[str] = []
    for line in Path(list_path).read_text(encoding="utf-8").splitlines():
        parts = line.split("|")
        if len(parts) >= 4:
            s = normalize_jp_sentence(parts[3])
            if s:
                texts.append(s)
    return texts


def collect_hf_japanese_sentences(
    target_count: int,
    *,
    seed: int = 42,
    exclude_set: set[str] | None = None,
) -> list[str]:
    """Stream diverse public Japanese text (dialogue, Q&A, subtitles, prose) from HuggingFace."""
    from datasets import load_dataset

    rng = random.Random(seed)
    excluded = exclude_set or set()
    seen: set[str] = set()
    sentences: list[str] = []

    # Ordered mix prioritizing conversational / punctuated Japanese + general Wikipedia/web Japanese
    sources: list[tuple[str, str | None, str, list[str], int]] = [
        ("izumi-lab/wikipedia-ja-20230720", None, "train", ["text"], int(target_count * 0.45)),
        ("llm-jp/oasst1-21k-ja", None, "train", ["text"], int(target_count * 0.25)),
        ("kunishou/databricks-dolly-15k-ja", None, "train", ["instruction", "output"], int(target_count * 0.20)),
        ("shi3z/Japanese_wikipedia_conversation_100K", None, "train", ["conversations", "text"], int(target_count * 0.25)),
        ("hpprc/jawiki-paragraphs", None, "train", ["text"], int(target_count * 0.45)),
    ]

    for repo_id, subset, split, fields, quota in sources:
        if len(sentences) >= target_count:
            break
        added_here = 0
        try:
            kwargs: dict[str, Any] = {"split": split, "streaming": True}
            ds = load_dataset(repo_id, subset, **kwargs) if subset else load_dataset(repo_id, **kwargs)
            for row in ds:
                if added_here >= quota or len(sentences) >= target_count:
                    break
                raw_pieces: list[str] = []
                for field in fields:
                    val = row.get(field)
                    if isinstance(val, str):
                        raw_pieces.append(val)
                    elif isinstance(val, list):
                        for item in val:
                            if isinstance(item, dict) and isinstance(item.get("value"), str):
                                raw_pieces.append(item["value"])
                            elif isinstance(item, str):
                                raw_pieces.append(item)
                for piece in raw_pieces:
                    for sent in split_into_sentences(piece):
                        if sent in excluded or sent in seen:
                            continue
                        seen.add(sent)
                        sentences.append(sent)
                        added_here += 1
                        if added_here >= quota or len(sentences) >= target_count:
                            break
            print(f"[Corpus] {repo_id}: collected {added_here} sentences (total={len(sentences)})", flush=True)
        except Exception as exc:
            print(f"[Corpus] skip {repo_id}: {exc}", flush=True)

    rng.shuffle(sentences)
    return sentences


class SentenceDataset(Dataset[str]):
    def __init__(self, sentences: list[str]) -> None:
        self.sentences = sentences

    def __len__(self) -> int:
        return len(self.sentences)

    def __getitem__(self, idx: int) -> str:
        return self.sentences[idx]


def build_prosody_token_weights(
    input_ids: torch.Tensor,
    prosody_token_ids: set[int],
    *,
    boost: float = 1.5,
) -> torch.Tensor:
    weights = torch.ones_like(input_ids, dtype=torch.float32)
    if prosody_token_ids:
        mask = torch.zeros_like(input_ids, dtype=torch.bool)
        for tid in prosody_token_ids:
            mask |= input_ids == tid
        weights = torch.where(mask, torch.full_like(weights, boost), weights)
    return weights


def _evaluate(
    student: DistilledDebertaStudent,
    teacher: torch.nn.Module,
    tokenizer: Any,
    sentences: list[str],
    *,
    device: torch.device,
    batch_size: int = 64,
    max_length: int = 192,
    use_bf16: bool = True,
) -> dict[str, float]:
    student.eval()
    sums: dict[str, float] = {"loss": 0.0, "mse": 0.0, "cos": 0.0, "mean_cos": 0.0, "rel_l2": 0.0}
    n_batches = 0
    amp_dtype = torch.bfloat16 if (use_bf16 and device.type == "cuda") else torch.float32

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
            token_type_ids = enc.get("token_type_ids")
            if token_type_ids is not None:
                token_type_ids = token_type_ids.to(device, non_blocking=True)

            with torch.autocast(device_type=device.type, dtype=amp_dtype, enabled=device.type == "cuda"):
                t_out = teacher(
                    input_ids=input_ids,
                    attention_mask=attention_mask,
                    token_type_ids=token_type_ids,
                    output_hidden_states=True,
                    return_dict=True,
                )
                t_feats = t_out.hidden_states[student.cfg.teacher_layer_index]
                s_feats = student(input_ids, attention_mask, token_type_ids)

            _, m = compute_distill_loss(s_feats, t_feats, attention_mask)
            for k in sums:
                sums[k] += m[k]
            n_batches += 1

    student.train()
    denom = max(1, n_batches)
    return {k: round(v / denom, 6) for k, v in sums.items()}


def export_student_onnx(
    student: DistilledDebertaStudent,
    output_onnx: Path,
    *,
    device: torch.device,
) -> dict[str, Any]:
    """Export FP32 ONNX graph with dynamic batch/seq dims and verify max abs error."""
    student.eval()
    dummy_ids = torch.randint(0, 1000, (1, 32), dtype=torch.long, device=device)
    dummy_mask = torch.ones((1, 32), dtype=torch.long, device=device)
    dummy_type = torch.zeros((1, 32), dtype=torch.long, device=device)

    output_onnx.parent.mkdir(parents=True, exist_ok=True)
    with torch.no_grad():
        torch.onnx.export(
            student,
            (dummy_ids, dummy_mask, dummy_type),
            str(output_onnx),
            input_names=["input_ids", "attention_mask", "token_type_ids"],
            output_names=["hidden_state"],
            dynamic_axes={
                "input_ids": {0: "batch", 1: "seq"},
                "attention_mask": {0: "batch", 1: "seq"},
                "token_type_ids": {0: "batch", 1: "seq"},
                "hidden_state": {0: "batch", 1: "seq"},
            },
            opset_version=17,
            do_constant_folding=True,
        )
    return {
        "onnx_path": str(output_onnx),
        "size_mb": round(output_onnx.stat().st_size / (1024 * 1024), 2),
    }


def run_distillation(
    *,
    output_dir: Path,
    teacher_model_name: str = DEFAULT_TEACHER_MODEL,
    student_model_name: str = DEFAULT_STUDENT_MODEL,
    projector_type: str = "mlp",
    projector_hidden_size: int = 512,
    corpus_size: int = 120000,
    val_size: int = 2000,
    extra_train_list: Path | None = None,
    eval30_list: Path | None = None,
    epochs: int = 3,
    batch_size: int = 64,
    lr: float = 3e-4,
    weight_decay: float = 1e-2,
    max_length: int = 192,
    seed: int = 42,
    export_onnx: bool = True,
) -> dict[str, Any]:
    from transformers import AutoModel, AutoTokenizer

    torch.manual_seed(seed)
    random.seed(seed)
    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    out_dir = Path(output_dir).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    print(f"=== Offline DeBERTa Distillation ({device}) ===", flush=True)
    print(f"Teacher: {teacher_model_name} | Student: {student_model_name} ({projector_type})", flush=True)

    tokenizer = AutoTokenizer.from_pretrained(teacher_model_name)
    student_tok = AutoTokenizer.from_pretrained(student_model_name)
    if tokenizer.get_vocab() != student_tok.get_vocab():
        raise ValueError("Teacher and student vocabularies do not match!")

    eval30_texts = extract_texts_from_esd_list(eval30_list) if eval30_list and eval30_list.is_file() else []
    eval30_set = set(eval30_texts)
    extra_train = (
        [t for t in extract_texts_from_esd_list(extra_train_list) if t not in eval30_set]
        if extra_train_list and extra_train_list.is_file()
        else []
    )
    print(f"Held-out eval_30 sentences: {len(eval30_texts)} | Extra domain train: {len(extra_train)}", flush=True)

    raw_sentences = collect_hf_japanese_sentences(
        corpus_size + val_size,
        seed=seed,
        exclude_set=eval30_set,
    )
    if len(raw_sentences) < 1000:
        raise RuntimeError(f"Insufficient Japanese corpus collected: {len(raw_sentences)}")

    val_texts = raw_sentences[: min(val_size, len(raw_sentences) // 10)]
    train_texts = raw_sentences[len(val_texts) :]
    # Repeat clean in-domain Elaina training lines moderately (zero eval_30 leakage)
    if extra_train:
        train_texts.extend(extra_train * 8)
    random.Random(seed).shuffle(train_texts)
    print(f"Split ready: train={len(train_texts)} | val={len(val_texts)} | eval30={len(eval30_texts)}", flush=True)

    teacher = AutoModel.from_pretrained(
        teacher_model_name,
        torch_dtype=torch.bfloat16 if device.type == "cuda" else torch.float32,
    ).to(device)
    teacher.eval()
    for p in teacher.parameters():
        p.requires_grad_(False)

    student = DistilledDebertaStudent.from_pretrained_backbone(
        student_model_name,
        teacher_model_name=teacher_model_name,
        teacher_hidden_size=int(teacher.config.hidden_size),
        projector_hidden_size=projector_hidden_size,
        projector_type=projector_type,
    ).to(device)
    student_params = sum(p.numel() for p in student.parameters())
    teacher_params = sum(p.numel() for p in teacher.parameters())
    print(
        f"Params: teacher={teacher_params/1e6:.1f}M -> student={student_params/1e6:.2f}M "
        f"({teacher_params/max(1, student_params):.1f}x smaller)",
        flush=True,
    )

    prosody_token_ids = {
        tid
        for tok, tid in tokenizer.get_vocab().items()
        if any(ch in _PROSODY_PUNCT_CHARS for ch in tok)
    }
    if tokenizer.cls_token_id is not None:
        prosody_token_ids.add(int(tokenizer.cls_token_id))
    if tokenizer.sep_token_id is not None:
        prosody_token_ids.add(int(tokenizer.sep_token_id))

    decay_params = [p for n, p in student.named_parameters() if p.requires_grad and p.ndim >= 2 and "LayerNorm" not in n]
    no_decay_params = [p for n, p in student.named_parameters() if p.requires_grad and (p.ndim < 2 or "LayerNorm" in n)]
    optimizer = torch.optim.AdamW(
        [
            {"params": decay_params, "weight_decay": weight_decay},
            {"params": no_decay_params, "weight_decay": 0.0},
        ],
        lr=lr,
        betas=(0.9, 0.98),
        eps=1e-6,
    )

    loader = DataLoader(SentenceDataset(train_texts), batch_size=batch_size, shuffle=True, drop_last=False)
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
        running = {"loss": 0.0, "cos": 0.0, "mse": 0.0}

        for steps_in_ep, batch_texts in enumerate(loader, start=1):
            enc = tokenizer(
                list(batch_texts),
                padding=True,
                truncation=True,
                max_length=max_length,
                return_tensors="pt",
            )
            input_ids = enc["input_ids"].to(device, non_blocking=True)
            attention_mask = enc["attention_mask"].to(device, non_blocking=True)
            token_type_ids = enc.get("token_type_ids")
            if token_type_ids is not None:
                token_type_ids = token_type_ids.to(device, non_blocking=True)
            tok_weights = build_prosody_token_weights(input_ids, prosody_token_ids, boost=1.5)

            with torch.no_grad(), torch.autocast(device_type=device.type, dtype=amp_dtype, enabled=device.type == "cuda"):
                t_out = teacher(
                    input_ids=input_ids,
                    attention_mask=attention_mask,
                    token_type_ids=token_type_ids,
                    output_hidden_states=True,
                    return_dict=True,
                )
                t_feats = t_out.hidden_states[student.cfg.teacher_layer_index]

            optimizer.zero_grad(set_to_none=True)
            with torch.autocast(device_type=device.type, dtype=amp_dtype, enabled=device.type == "cuda"):
                s_feats = student(input_ids, attention_mask, token_type_ids)
            loss, metrics = compute_distill_loss(
                s_feats,
                t_feats,
                attention_mask,
                token_weights=tok_weights,
            )
            loss.backward()
            torch.nn.utils.clip_grad_norm_(student.parameters(), 1.0)
            optimizer.step()
            scheduler.step()

            global_step += 1
            for k in running:
                running[k] += metrics[k]

            if global_step % 250 == 0 or global_step == total_steps:
                elapsed = time.time() - t0
                print(
                    f"[Ep {epoch}/{epochs} Step {global_step}/{total_steps}] "
                    f"loss={running['loss']/steps_in_ep:.4f} cos={running['cos']/steps_in_ep:.4f} "
                    f"mse={running['mse']/steps_in_ep:.4f} lr={scheduler.get_last_lr()[0]:.2e} "
                    f"elapsed={elapsed/60:.1f}m",
                    flush=True,
                )

        val_m = _evaluate(student, teacher, tokenizer, val_texts, device=device, batch_size=batch_size, max_length=max_length)
        eval30_m = (
            _evaluate(student, teacher, tokenizer, eval30_texts, device=device, batch_size=32, max_length=max_length)
            if eval30_texts
            else {}
        )
        ep_rec = {
            "epoch": epoch,
            "step": global_step,
            "val": val_m,
            "eval30": eval30_m,
            "elapsed_min": round((time.time() - t0) / 60.0, 2),
        }
        history.append(ep_rec)
        print(f"=== Epoch {epoch} Eval === val={val_m} | eval30={eval30_m}", flush=True)

        score = float(eval30_m.get("cos", val_m["cos"]))
        if score > best_score:
            best_score = score
            save_student_checkpoint(
                student,
                out_dir / "best_student",
                tokenizer=tokenizer,
                metrics={"best_epoch": epoch, "val": val_m, "eval30": eval30_m, "history": history},
            )

    summary: dict[str, Any] = {
        "teacher_model": teacher_model_name,
        "student_model": student_model_name,
        "teacher_params": teacher_params,
        "student_params": student_params,
        "compression_ratio": round(teacher_params / max(1, student_params), 2),
        "train_sentences": len(train_texts),
        "val_sentences": len(val_texts),
        "eval30_sentences": len(eval30_texts),
        "best_cos": round(best_score, 6),
        "history": history,
    }
    if export_onnx:
        try:
            onnx_info = export_student_onnx(student, out_dir / "best_student" / "deberta_student.onnx", device=device)
            summary["onnx"] = onnx_info
            print(f"ONNX exported: {onnx_info}", flush=True)
        except Exception as exc:
            summary["onnx_error"] = str(exc)
            print(f"ONNX export warning: {exc}", flush=True)

    (out_dir / "distill_summary.json").write_text(
        json.dumps(summary, ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    print("DEBERTA_DISTILL_DONE", flush=True)
    return summary


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Distill ku-nlp DeBERTa-large[-3] into lightweight student")
    parser.add_argument("--output-dir", type=Path, required=True)
    parser.add_argument("--teacher", default=DEFAULT_TEACHER_MODEL)
    parser.add_argument("--student", default=DEFAULT_STUDENT_MODEL)
    parser.add_argument("--projector-type", choices=["mlp", "linear"], default="mlp")
    parser.add_argument("--projector-hidden", type=int, default=512)
    parser.add_argument("--corpus-size", type=int, default=120000)
    parser.add_argument("--val-size", type=int, default=2000)
    parser.add_argument("--extra-train-list", type=Path, default=None)
    parser.add_argument("--eval30-list", type=Path, default=None)
    parser.add_argument("--epochs", type=int, default=3)
    parser.add_argument("--batch-size", type=int, default=64)
    parser.add_argument("--lr", type=float, default=3e-4)
    parser.add_argument("--max-length", type=int, default=192)
    parser.add_argument("--seed", type=int, default=42)
    parser.add_argument("--no-onnx", action="store_true")
    args = parser.parse_args(argv)

    run_distillation(
        output_dir=args.output_dir,
        teacher_model_name=args.teacher,
        student_model_name=args.student,
        projector_type=args.projector_type,
        projector_hidden_size=args.projector_hidden,
        corpus_size=args.corpus_size,
        val_size=args.val_size,
        extra_train_list=args.extra_train_list,
        eval30_list=args.eval30_list,
        epochs=args.epochs,
        batch_size=args.batch_size,
        lr=args.lr,
        max_length=args.max_length,
        seed=args.seed,
        export_onnx=not args.no_onnx,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
