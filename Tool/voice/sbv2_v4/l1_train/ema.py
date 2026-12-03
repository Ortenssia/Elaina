"""Exponential Moving Average (EMA) generator tracking and safetensors export."""

from __future__ import annotations

from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import Any

import torch
from torch import nn


def _unwrap(model: nn.Module) -> nn.Module:
    return model.module if hasattr(model, "module") else model


class GeneratorEMA:
    """Tracks FP32 EMA shadow weights for SynthesizerTrn with step warmup."""

    def __init__(
        self,
        model: nn.Module,
        *,
        decay: float = 0.999,
        start_step: int = 200,
    ) -> None:
        self.decay = float(decay)
        self.start_step = int(start_step)
        self.num_updates = 0
        raw = _unwrap(model)
        self.shadow: dict[str, torch.Tensor] = {
            k: v.detach().float().clone()
            for k, v in raw.state_dict().items()
            if torch.is_floating_point(v)
        }
        self.non_float_buffers: dict[str, torch.Tensor] = {
            k: v.detach().clone()
            for k, v in raw.state_dict().items()
            if not torch.is_floating_point(v)
        }

    def effective_decay(self, step: int) -> float:
        if step <= self.start_step:
            return 0.0
        k = max(1, step - self.start_step)
        return float(min(self.decay, (1.0 + k) / (10.0 + k)))

    @torch.no_grad()
    def update(self, model: nn.Module, step: int) -> float:
        raw = _unwrap(model)
        eff_decay = self.effective_decay(step)
        state = raw.state_dict()
        for key, value in state.items():
            if key in self.shadow:
                src = value.detach().to(device=self.shadow[key].device, dtype=torch.float32)
                if eff_decay <= 0.0:
                    self.shadow[key].copy_(src)
                else:
                    self.shadow[key].mul_(eff_decay).add_(src, alpha=1.0 - eff_decay)
            elif key in self.non_float_buffers:
                self.non_float_buffers[key].copy_(
                    value.detach().to(device=self.non_float_buffers[key].device)
                )
        self.num_updates += 1
        return eff_decay

    def export_state_dict(self, *, for_infer: bool = True) -> dict[str, torch.Tensor]:
        out: dict[str, torch.Tensor] = {}
        for key, tensor in self.shadow.items():
            if for_infer and (key.startswith("enc_q.") or key.startswith("base.enc_q.")):
                continue
            out[key] = tensor.detach().cpu().contiguous()
        for key, tensor in self.non_float_buffers.items():
            if for_infer and (key.startswith("enc_q.") or key.startswith("base.enc_q.")):
                continue
            out[key] = tensor.detach().cpu().contiguous()
        return out

    def save_safetensors(
        self,
        checkpoint_path: Path,
        *,
        iteration: int,
        for_infer: bool = True,
        is_half: bool = False,
    ) -> Path:
        from safetensors.torch import save_file

        tensors = self.export_state_dict(for_infer=for_infer)
        if is_half:
            tensors = {
                k: (v.half() if torch.is_floating_point(v) else v)
                for k, v in tensors.items()
            }
        tensors["iteration"] = torch.LongTensor([iteration])
        checkpoint_path.parent.mkdir(parents=True, exist_ok=True)
        save_file(tensors, str(checkpoint_path))
        return checkpoint_path

    @contextmanager
    def apply_to(self, model: nn.Module) -> Iterator[nn.Module]:
        """Temporarily load EMA weights into `model` for evaluation, then restore."""
        raw = _unwrap(model)
        backup = {k: v.detach().clone() for k, v in raw.state_dict().items()}
        try:
            merged: dict[str, torch.Tensor] = {}
            for k, orig in backup.items():
                if k in self.shadow:
                    merged[k] = self.shadow[k].to(device=orig.device, dtype=orig.dtype)
                elif k in self.non_float_buffers:
                    merged[k] = self.non_float_buffers[k].to(device=orig.device, dtype=orig.dtype)
                else:
                    merged[k] = orig
            raw.load_state_dict(merged, strict=True)
            yield raw
        finally:
            raw.load_state_dict(backup, strict=True)

    def state_dict(self) -> dict[str, Any]:
        return {
            "decay": self.decay,
            "start_step": self.start_step,
            "num_updates": self.num_updates,
            "shadow": {k: v.cpu() for k, v in self.shadow.items()},
            "non_float_buffers": {k: v.cpu() for k, v in self.non_float_buffers.items()},
        }

    def load_state_dict(self, state: dict[str, Any]) -> None:
        self.decay = float(state.get("decay", self.decay))
        self.start_step = int(state.get("start_step", self.start_step))
        self.num_updates = int(state.get("num_updates", 0))
        for k, v in state.get("shadow", {}).items():
            if k in self.shadow:
                self.shadow[k].copy_(v.to(device=self.shadow[k].device, dtype=torch.float32))
        for k, v in state.get("non_float_buffers", {}).items():
            if k in self.non_float_buffers:
                self.non_float_buffers[k].copy_(v.to(device=self.non_float_buffers[k].device))
