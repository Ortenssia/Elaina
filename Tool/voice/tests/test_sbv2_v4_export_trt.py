"""Deterministic CPU unit tests for Phase 5.2 export_trt (fusion + chunked vocoder OLA)."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import torch
import torch.nn as nn
from Tool.voice.sbv2_v4.export_trt import (
    FusedDeberta192,
    SlidingChunkVocoder,
    fuse_linear_and_conv1x1,
    synthesize_chunked_ola,
    verify_chunked_vocoder_equivalence,
    verify_fusion_equivalence,
)


class _DummyBackboneOut:
    def __init__(self, last_hidden_state: torch.Tensor) -> None:
        self.last_hidden_state = last_hidden_state
        self.hidden_states = (last_hidden_state,)


class _DummyBackbone(nn.Module):
    def __init__(self, vocab: int = 128, hidden: int = 32) -> None:
        super().__init__()
        self.emb = nn.Embedding(vocab, hidden)

    def forward(
        self,
        input_ids: torch.Tensor,
        attention_mask: torch.Tensor,
        return_dict: bool = True,
        output_hidden_states: bool = False,
    ) -> _DummyBackboneOut:
        _ = (attention_mask, return_dict, output_hidden_states)
        return _DummyBackboneOut(self.emb(input_ids))


class _DummyStudent(nn.Module):
    def __init__(self, hidden: int = 32, teacher_dim: int = 64) -> None:
        super().__init__()
        self.backbone = _DummyBackbone(hidden=hidden)
        self.projector = nn.Linear(hidden, teacher_dim)

    def forward(self, input_ids: torch.Tensor, attention_mask: torch.Tensor) -> torch.Tensor:
        return self.projector(self.backbone(input_ids, attention_mask).last_hidden_state)


class _DummyConvolutionalVocoder(nn.Module):
    """Finite-receptive-field upsampling conv vocoder mimicking HiFi-GAN geometry."""

    def __init__(self, c_in: int = 16, c_g: int = 8, hop: int = 8) -> None:
        super().__init__()
        self.hop = hop
        self.pre = nn.Conv1d(c_in, 16, kernel_size=5, padding=2)
        self.cond = nn.Conv1d(c_g, 16, kernel_size=1)
        self.up = nn.ConvTranspose1d(16, 8, kernel_size=hop * 2, stride=hop, padding=hop // 2)
        self.post = nn.Conv1d(8, 1, kernel_size=5, padding=2)

    def forward(self, z: torch.Tensor, g: torch.Tensor) -> torch.Tensor:
        h = torch.tanh(self.pre(z) + self.cond(g))
        h = torch.tanh(self.up(h))
        return torch.tanh(self.post(h))


class TestExportTrtPhase5(unittest.TestCase):
    def test_algebraic_fusion_exact_equivalence(self) -> None:
        torch.manual_seed(7)
        stu_proj = nn.Linear(768, 1024, bias=True)
        bert_proj = nn.Conv1d(1024, 192, kernel_size=1, bias=True)

        rep = verify_fusion_equivalence(stu_proj, bert_proj, atol=1e-4)
        self.assertTrue(rep.passed, f"Fusion equivalence failed: {rep}")
        self.assertLess(rep.max_abs_diff, 1e-4)
        self.assertGreater(rep.cosine_sim, 0.999999)

        fused = fuse_linear_and_conv1x1(stu_proj, bert_proj)
        self.assertEqual((fused.in_features, fused.out_features), (768, 192))

        # Also verify unwrapping real deberta_distill.model.FeatureProjector(projector_type="linear")
        from Tool.voice.sbv2_v4.deberta_distill.model import FeatureProjector

        fp = FeatureProjector(in_dim=768, out_dim=1024, projector_type="linear")
        rep_fp = verify_fusion_equivalence(fp, bert_proj, atol=1e-4)
        self.assertTrue(rep_fp.passed)
        self.assertLess(rep_fp.max_abs_diff, 1e-4)

    def test_fused_deberta_module_matches_unfused_end_to_end(self) -> None:
        torch.manual_seed(11)
        student = _DummyStudent(hidden=32, teacher_dim=64).eval()
        bert_proj = nn.Conv1d(64, 16, kernel_size=1, bias=True).eval()
        fused_mod = FusedDeberta192.from_student_and_bert_proj(student, bert_proj).eval()

        ids = torch.randint(0, 128, (2, 20), dtype=torch.long)
        mask = torch.ones_like(ids)

        with torch.no_grad():
            ref = bert_proj(student(ids, mask).transpose(1, 2)).transpose(1, 2)
            got = fused_mod(ids, mask)
        max_diff = float((ref - got).abs().max().item())
        self.assertLess(max_diff, 1e-5)

        # Also verify assist_text linear mean-pooling equivalence directly in fused 192-dim space
        assist_ids = torch.randint(0, 128, (2, 10), dtype=torch.long)
        assist_mask = torch.ones_like(assist_ids)
        with torch.no_grad():
            ref_assist = bert_proj(
                student(assist_ids, assist_mask).mean(dim=1, keepdim=True).transpose(1, 2)
            ).transpose(1, 2)
            got_assist = fused_mod(assist_ids, assist_mask).mean(dim=1, keepdim=True)
        self.assertLess(float((ref_assist - got_assist).abs().max().item()), 1e-5)

    def test_sliding_chunk_vocoder_ola_matches_full_utterance(self) -> None:
        torch.manual_seed(19)
        dec = _DummyConvolutionalVocoder(c_in=16, c_g=8, hop=8).eval()
        z = torch.randn(1, 16, 150)
        g = torch.randn(1, 8, 1)

        rep = verify_chunked_vocoder_equivalence(
            dec,
            z,
            g,
            core_frames=32,
            context_frames=8,
            hop_length=8,
            fade_samples=16,
            min_snr_db=70.0,
        )
        self.assertTrue(rep.passed, f"Chunk OLA equivalence failed: {rep}")
        self.assertGreater(rep.interior_snr_db, 90.0)
        self.assertLess(rep.interior_max_abs_diff, 1e-5)

        # Also verify short utterance (< 1 chunk) returns exact target sample length
        z_short = torch.randn(1, 16, 17)
        audio_short, n_chunks = synthesize_chunked_ola(
            dec,
            z_short,
            g,
            core_frames=32,
            context_frames=8,
            hop_length=8,
            fade_samples=16,
        )
        self.assertEqual(n_chunks, 1)
        self.assertEqual(tuple(audio_short.shape), (1, 1, 17 * 8))

    def test_sliding_chunk_vocoder_onnx_export_static_shape(self) -> None:
        torch.manual_seed(23)
        dec = _DummyConvolutionalVocoder(c_in=16, c_g=8, hop=8).eval()
        chunk_mod = SlidingChunkVocoder(dec, core_frames=32, context_frames=8, hop_length=8).eval()
        z_win = torch.randn(1, 16, 48)
        g = torch.randn(1, 8, 1)

        with tempfile.TemporaryDirectory() as tmp:
            onnx_p = Path(tmp) / "vocoder_chunk.onnx"
            try:
                torch.onnx.export(
                    chunk_mod,
                    (z_win, g),
                    str(onnx_p),
                    input_names=["z_chunk", "g"],
                    output_names=["audio_core"],
                    opset_version=17,
                    dynamo=False,
                )
            except ModuleNotFoundError as exc:
                self.skipTest(f"onnx package unavailable in local test env: {exc}")
            self.assertTrue(onnx_p.is_file())
            self.assertGreater(onnx_p.stat().st_size, 1024)


if __name__ == "__main__":
    unittest.main()
