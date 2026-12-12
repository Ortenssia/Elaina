"""Offline DeBERTa-v2 hidden-state distillation for RTX 4070 Laptop SBV2-RP v4."""

from .model import (
    DistilledDebertaStudent,
    DistillStudentConfig,
    compute_distill_loss,
    load_student_checkpoint,
    save_student_checkpoint,
)
from .subspace_fp16_pipeline import (
    ACOUSTIC_FP16_OP_BLOCKLIST,
    DEBERTA_FP16_OP_BLOCKLIST,
    TwoInputDebertaWrapper,
    compute_subspace_distill_loss,
    convert_onnx_safe_fp16,
    export_two_input_onnx,
    extract_frozen_ja_bert_proj,
    verify_onnx_fp16_parity,
)

__all__ = [
    "ACOUSTIC_FP16_OP_BLOCKLIST",
    "DEBERTA_FP16_OP_BLOCKLIST",
    "DistillStudentConfig",
    "DistilledDebertaStudent",
    "TwoInputDebertaWrapper",
    "compute_distill_loss",
    "compute_subspace_distill_loss",
    "convert_onnx_safe_fp16",
    "export_two_input_onnx",
    "extract_frozen_ja_bert_proj",
    "load_student_checkpoint",
    "save_student_checkpoint",
    "verify_onnx_fp16_parity",
]
