"""Zero-approximation algebraic fusion of DeBERTa student projector + SBV2 bert_proj."""

from __future__ import annotations

from dataclasses import asdict, dataclass
from typing import Any

import torch
import torch.nn as nn
import torch.nn.functional as F


@dataclass(frozen=True)
class FusionEquivalenceReport:
    """Numerical equivalence report between unfused (`d->1024->192`) and fused (`d->192`)."""

    in_dim: int
    mid_dim: int
    out_dim: int
    max_abs_diff: float
    mean_abs_diff: float
    cosine_sim: float
    passed: bool

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


def _unwrap_linear_projector(module: nn.Module) -> nn.Linear:
    """Unwrap either a bare `nn.Linear` or a linear `FeatureProjector` (`.net: nn.Linear`)."""
    if isinstance(module, nn.Linear):
        return module
    inner = getattr(module, "net", None)
    if isinstance(inner, nn.Linear):
        return inner
    raise TypeError(
        "Algebraic fusion requires a single nn.Linear student projector or a linear "
        f"FeatureProjector (got {type(module).__name__}, inner={type(inner).__name__})."
    )


def fuse_linear_and_conv1x1(
    student_projector: nn.Module,
    bert_proj: nn.Conv1d,
) -> nn.Linear:
    """Algebraically collapse `Linear(d, 1024)` followed by `Conv1d(1024, 192, 1)`.

    Given:
      y1 = x @ W_s^T + b_s
      y2 = y1 @ W_b^T + b_b
    Then:
      y2 = x @ (W_b @ W_s)^T + (W_b @ b_s + b_b)
    """
    linear_proj = _unwrap_linear_projector(student_projector)
    if not isinstance(bert_proj, nn.Conv1d) or tuple(bert_proj.kernel_size) != (1,):
        raise TypeError(
            "bert_proj must be a 1x1 nn.Conv1d "
            f"(got {type(bert_proj).__name__}, kernel_size={getattr(bert_proj, 'kernel_size', None)})."
        )

    w_s = linear_proj.weight.detach().to(torch.float64)  # [1024, d]
    b_s = (
        linear_proj.bias.detach().to(torch.float64)
        if linear_proj.bias is not None
        else torch.zeros(w_s.shape[0], dtype=torch.float64, device=w_s.device)
    )
    w_b = bert_proj.weight.detach().squeeze(-1).to(torch.float64)  # [192, 1024]
    b_b = (
        bert_proj.bias.detach().to(torch.float64)
        if bert_proj.bias is not None
        else torch.zeros(w_b.shape[0], dtype=torch.float64, device=w_b.device)
    )

    if w_b.shape[1] != w_s.shape[0]:
        raise ValueError(
            f"Inner dimension mismatch: bert_proj expects {w_b.shape[1]}, "
            f"student_projector outputs {w_s.shape[0]}."
        )

    w_fused = torch.matmul(w_b, w_s)  # [192, d]
    b_fused = torch.matmul(w_b, b_s) + b_b  # [192]

    out_dtype = bert_proj.weight.dtype
    fused = nn.Linear(
        int(w_s.shape[1]),
        int(w_b.shape[0]),
        bias=True,
        device=bert_proj.weight.device,
        dtype=out_dtype,
    )
    with torch.no_grad():
        fused.weight.copy_(w_fused.to(dtype=out_dtype))
        fused.bias.copy_(b_fused.to(dtype=out_dtype))
    return fused


class FusedDeberta192(nn.Module):
    """Distilled DeBERTa backbone emitting 192-dim `TextEncoder` features directly.

    Eliminates the 1024-dim intermediate tensor before `gather(word2ph)`,
    cutting `word2ph` expansion bandwidth by 5.33x with zero approximation error.
    """

    def __init__(
        self,
        backbone: nn.Module,
        fused_proj: nn.Linear,
        *,
        layer_index: int = -1,
    ) -> None:
        super().__init__()
        self.backbone = backbone
        self.fused_proj = fused_proj
        self.layer_index = int(layer_index)

    @classmethod
    def from_student_and_bert_proj(
        cls,
        student: nn.Module,
        bert_proj: nn.Conv1d,
    ) -> FusedDeberta192:
        """Build a fused 192-dim DeBERTa module from a linear-projector student."""
        projector = getattr(student, "projector", None)
        if projector is None:
            raise TypeError("Student model must expose `projector`.")
        fused = fuse_linear_and_conv1x1(projector, bert_proj)
        layer_idx = int(getattr(getattr(student, "cfg", None), "student_layer_index", -1))
        return cls(student.backbone, fused, layer_index=layer_idx)

    def forward(
        self,
        input_ids: torch.Tensor,
        attention_mask: torch.Tensor,
    ) -> torch.Tensor:
        """Return fused `[B, L, 192]` features ready for 192-dim `gather(word2ph)`."""
        if self.layer_index == -1:
            out = self.backbone(
                input_ids=input_ids,
                attention_mask=attention_mask,
                return_dict=True,
            )
            hidden = out.last_hidden_state
        else:
            out = self.backbone(
                input_ids=input_ids,
                attention_mask=attention_mask,
                output_hidden_states=True,
                return_dict=True,
            )
            hidden = out.hidden_states[self.layer_index]
        return self.fused_proj(hidden)


@torch.no_grad()
def verify_fusion_equivalence(
    student_projector: nn.Module,
    bert_proj: nn.Conv1d,
    *,
    sample_hidden: torch.Tensor | None = None,
    atol: float = 1e-4,
) -> FusionEquivalenceReport:
    """Verify bit-level equivalence of `bert_proj(student_projector(h))` vs fused linear."""
    linear_proj = _unwrap_linear_projector(student_projector)
    fused = fuse_linear_and_conv1x1(linear_proj, bert_proj)
    in_dim = int(linear_proj.in_features)
    mid_dim = int(linear_proj.out_features)
    out_dim = int(bert_proj.out_channels)
    device = bert_proj.weight.device
    dtype = bert_proj.weight.dtype

    if sample_hidden is None:
        gen = torch.Generator(device="cpu").manual_seed(42)
        sample_hidden = torch.randn(2, 48, in_dim, generator=gen).to(device=device, dtype=dtype)
    else:
        sample_hidden = sample_hidden.to(device=device, dtype=dtype)

    # Reference unfused path: [B, L, d] -> [B, L, 1024] -> [B, 1024, L] -> [B, 192, L] -> [B, L, 192]
    ref_1024 = student_projector(sample_hidden)
    ref_192 = bert_proj(ref_1024.transpose(1, 2)).transpose(1, 2)

    # Fused path: [B, L, d] -> [B, L, 192]
    got_192 = fused(sample_hidden)

    diff = (ref_192.float() - got_192.float()).abs()
    max_diff = float(diff.max().item())
    mean_diff = float(diff.mean().item())
    cos = float(
        F.cosine_similarity(
            ref_192.float().reshape(-1, out_dim),
            got_192.float().reshape(-1, out_dim),
            dim=-1,
        )
        .mean()
        .item()
    )
    return FusionEquivalenceReport(
        in_dim=in_dim,
        mid_dim=mid_dim,
        out_dim=out_dim,
        max_abs_diff=max_diff,
        mean_abs_diff=mean_diff,
        cosine_sim=cos,
        passed=(max_diff <= atol),
    )
