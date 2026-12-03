"""Lightweight DeBERTa-v2 student matching JP-Extra teacher hidden_states[-3]."""

from __future__ import annotations

import json
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

import torch
import torch.nn as nn
import torch.nn.functional as F

DEFAULT_TEACHER_MODEL = "ku-nlp/deberta-v2-large-japanese-char-wwm"
DEFAULT_STUDENT_MODEL = "ku-nlp/deberta-v2-tiny-japanese-char-wwm"


@dataclass
class DistillStudentConfig:
    teacher_model_name: str = DEFAULT_TEACHER_MODEL
    student_model_name: str = DEFAULT_STUDENT_MODEL
    teacher_layer_index: int = -3
    teacher_hidden_size: int = 1024
    student_hidden_size: int = 192
    projector_hidden_size: int = 512
    projector_type: str = "mlp"  # "mlp" (192->512->1024) or "linear" (192->1024)
    student_layer_index: int = -1

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> DistillStudentConfig:
        valid = {k: v for k, v in data.items() if k in cls.__dataclass_fields__}
        return cls(**valid)


class FeatureProjector(nn.Module):
    """TensorRT-friendly projection from student hidden space to 1024-dim teacher space."""

    def __init__(
        self,
        in_dim: int,
        out_dim: int,
        hidden_dim: int = 512,
        projector_type: str = "mlp",
    ) -> None:
        super().__init__()
        if projector_type == "linear":
            self.net: nn.Module = nn.Linear(in_dim, out_dim)
        elif projector_type == "mlp":
            self.net = nn.Sequential(
                nn.Linear(in_dim, hidden_dim),
                nn.GELU(),
                nn.LayerNorm(hidden_dim),
                nn.Linear(hidden_dim, out_dim),
            )
        else:
            raise ValueError(f"Unsupported projector_type: {projector_type}")

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        return self.net(x)


class DistilledDebertaStudent(nn.Module):
    """Drop-in replacement for ku-nlp/deberta-v2-large hidden_states[-3] extractor."""

    def __init__(self, backbone: nn.Module, cfg: DistillStudentConfig) -> None:
        super().__init__()
        self.cfg = cfg
        self.backbone = backbone
        self.projector = FeatureProjector(
            in_dim=cfg.student_hidden_size,
            out_dim=cfg.teacher_hidden_size,
            hidden_dim=cfg.projector_hidden_size,
            projector_type=cfg.projector_type,
        )

    def forward(
        self,
        input_ids: torch.Tensor,
        attention_mask: torch.Tensor,
        token_type_ids: torch.Tensor | None = None,
    ) -> torch.Tensor:
        """Return projected features `[B, L, 1024]` matching teacher `hidden_states[-3]`."""
        kwargs: dict[str, Any] = {
            "input_ids": input_ids,
            "attention_mask": attention_mask,
            "output_hidden_states": self.cfg.student_layer_index != -1,
            "return_dict": True,
        }
        if token_type_ids is not None:
            kwargs["token_type_ids"] = token_type_ids
        outputs = self.backbone(**kwargs)
        if self.cfg.student_layer_index == -1:
            hidden = outputs.last_hidden_state
        else:
            hidden = outputs.hidden_states[self.cfg.student_layer_index]
        return self.projector(hidden)

    @classmethod
    def from_pretrained_backbone(
        cls,
        student_model_name: str = DEFAULT_STUDENT_MODEL,
        *,
        teacher_model_name: str = DEFAULT_TEACHER_MODEL,
        teacher_hidden_size: int = 1024,
        projector_hidden_size: int = 512,
        projector_type: str = "mlp",
    ) -> DistilledDebertaStudent:
        from transformers import AutoModel

        backbone = AutoModel.from_pretrained(student_model_name)
        student_hidden = int(getattr(backbone.config, "hidden_size", 192))
        cfg = DistillStudentConfig(
            teacher_model_name=teacher_model_name,
            student_model_name=student_model_name,
            teacher_hidden_size=teacher_hidden_size,
            student_hidden_size=student_hidden,
            projector_hidden_size=projector_hidden_size,
            projector_type=projector_type,
        )
        return cls(backbone=backbone, cfg=cfg)


def compute_distill_loss(
    student_feats: torch.Tensor,
    teacher_feats: torch.Tensor,
    attention_mask: torch.Tensor,
    *,
    token_weights: torch.Tensor | None = None,
    mse_weight: float = 1.0,
    cos_weight: float = 1.0,
    mean_cos_weight: float = 0.25,
) -> tuple[torch.Tensor, dict[str, float]]:
    """Compute masked FP32 MSE + Cosine + sentence-mean Cosine distillation loss."""
    s = student_feats.float()
    t = teacher_feats.float()
    mask = attention_mask.float()
    w = mask * token_weights.float() if token_weights is not None else mask
    w_denom = w.sum().clamp_min(1.0)
    m_denom = mask.sum().clamp_min(1.0)

    # Per-token MSE averaged across hidden dim
    per_tok_mse = (s - t).pow(2).mean(dim=-1)
    mse_loss = (per_tok_mse * w).sum() / w_denom

    # Per-token Cosine loss (1 - cos)
    per_tok_cos = F.cosine_similarity(s, t, dim=-1, eps=1e-6)
    cos_loss = ((1.0 - per_tok_cos) * w).sum() / w_denom

    # Sentence-level mean-pooled cosine (important for SBV2 assist_text pooling)
    m_exp = mask.unsqueeze(-1)
    s_mean = (s * m_exp).sum(dim=1) / mask.sum(dim=1, keepdim=True).clamp_min(1.0)
    t_mean = (t * m_exp).sum(dim=1) / mask.sum(dim=1, keepdim=True).clamp_min(1.0)
    mean_cos = F.cosine_similarity(s_mean, t_mean, dim=-1, eps=1e-6).mean()
    mean_cos_loss = 1.0 - mean_cos

    total = mse_weight * mse_loss + cos_weight * cos_loss + mean_cos_weight * mean_cos_loss

    # Unweighted diagnostic metrics on valid tokens
    with torch.no_grad():
        diag_mse = float(((per_tok_mse * mask).sum() / m_denom).item())
        diag_cos = float(((per_tok_cos * mask).sum() / m_denom).item())
        diff_norm = ((s - t).pow(2).sum(dim=-1).sqrt() * mask).sum()
        tgt_norm = (t.pow(2).sum(dim=-1).sqrt() * mask).sum().clamp_min(1e-6)
        rel_l2 = float((diff_norm / tgt_norm).item())

    return total, {
        "loss": float(total.item()),
        "mse": diag_mse,
        "cos": diag_cos,
        "mean_cos": float(mean_cos.item()),
        "rel_l2": rel_l2,
    }


def save_student_checkpoint(
    student: DistilledDebertaStudent,
    output_dir: Path,
    *,
    tokenizer: Any | None = None,
    metrics: dict[str, Any] | None = None,
) -> Path:
    """Save portable student weights + backbone config + projector metadata."""
    out = Path(output_dir).resolve()
    out.mkdir(parents=True, exist_ok=True)

    if hasattr(student.backbone, "config") and hasattr(student.backbone.config, "save_pretrained"):
        student.backbone.config.save_pretrained(out / "backbone_config")
    if tokenizer is not None and hasattr(tokenizer, "save_pretrained"):
        tokenizer.save_pretrained(out)

    (out / "distill_config.json").write_text(
        json.dumps(student.cfg.to_dict(), ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    if metrics is not None:
        (out / "eval_metrics.json").write_text(
            json.dumps(metrics, ensure_ascii=False, indent=2),
            encoding="utf-8",
        )

    state = {k: v.detach().cpu().contiguous() for k, v in student.state_dict().items()}
    try:
        from safetensors.torch import save_file

        weights_path = out / "student_model.safetensors"
        save_file(state, str(weights_path))
    except Exception:
        weights_path = out / "student_model.pt"
        torch.save(state, weights_path)
    return weights_path


def load_student_checkpoint(
    checkpoint_dir: Path,
    *,
    device: str | torch.device = "cpu",
) -> DistilledDebertaStudent:
    """Reload a saved DistilledDebertaStudent without downloading pretrained weights."""
    from transformers import AutoConfig, AutoModel

    ckpt = Path(checkpoint_dir).resolve()
    cfg = DistillStudentConfig.from_dict(
        json.loads((ckpt / "distill_config.json").read_text(encoding="utf-8"))
    )
    backbone_cfg = AutoConfig.from_pretrained(ckpt / "backbone_config")
    backbone = AutoModel.from_config(backbone_cfg)
    student = DistilledDebertaStudent(backbone=backbone, cfg=cfg)

    sf_path = ckpt / "student_model.safetensors"
    pt_path = ckpt / "student_model.pt"
    if sf_path.is_file():
        from safetensors.torch import load_file

        state = load_file(str(sf_path), device="cpu")
    elif pt_path.is_file():
        state = torch.load(pt_path, map_location="cpu", weights_only=True)
    else:
        raise FileNotFoundError(f"No student_model weights found under {ckpt}")

    student.load_state_dict(state, strict=True)
    student.to(device)
    student.eval()
    return student
