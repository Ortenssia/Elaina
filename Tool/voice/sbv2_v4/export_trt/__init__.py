"""Phase 5.2 RTX 4070 Laptop TensorRT / ONNX export utilities.

Provides:
  1. Zero-approximation algebraic fusion of a distilled DeBERTa linear projector
     (`d -> 1024`) with `TextEncoder.bert_proj` (`1024 -> 192`) into `d -> 192`.
  2. Latent-`z` split Engine 1 wrapper (`TextEncoder192 + SDP/DP + Flow`).
  3. Fixed-shape 64-frame (+ context) sliding-chunk Engine 2 vocoder with
     raised-cosine OLA stitching and full-utterance equivalence verification.
"""

from .chunk_vocoder import (
    ChunkVocoderReport,
    SlidingChunkVocoder,
    synthesize_chunked_ola,
    verify_chunked_vocoder_equivalence,
)
from .exporter import (
    Engine1LatentZ192,
    Phase5ExportReport,
    export_phase5_onnx_bundle,
)
from .fusion import (
    FusedDeberta192,
    FusionEquivalenceReport,
    fuse_linear_and_conv1x1,
    verify_fusion_equivalence,
)

__all__ = [
    "ChunkVocoderReport",
    "Engine1LatentZ192",
    "FusedDeberta192",
    "FusionEquivalenceReport",
    "Phase5ExportReport",
    "SlidingChunkVocoder",
    "export_phase5_onnx_bundle",
    "fuse_linear_and_conv1x1",
    "synthesize_chunked_ola",
    "verify_chunked_vocoder_equivalence",
    "verify_fusion_equivalence",
]
