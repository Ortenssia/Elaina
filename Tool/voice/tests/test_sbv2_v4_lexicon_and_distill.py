"""Deterministic CPU unit tests for Majo no Tabitabi OpenJTalk lexicon & DeBERTa distillation."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

import numpy as np
import torch
import torch.nn as nn
from Tool.voice.sbv2_v4.deberta_distill.model import (
    DistilledDebertaStudent,
    DistillStudentConfig,
    compute_distill_loss,
)
from Tool.voice.sbv2_v4.deberta_distill.subspace_fp16_pipeline import (
    compute_subspace_distill_loss,
    convert_onnx_safe_fp16,
    export_two_input_onnx,
    extract_frozen_ja_bert_proj,
    verify_onnx_fp16_parity,
)
from Tool.voice.sbv2_v4.deberta_distill.trainer import (
    build_prosody_token_weights,
    is_good_jp_sentence,
    split_into_sentences,
)
from Tool.voice.sbv2_v4.g2p_lexicon import (
    DEFAULT_LEXICON_CSV,
    compile_user_dict,
    count_katakana_mora,
    load_and_validate_lexicon,
)


class _DummyBackbone(nn.Module):
    def __init__(self, vocab_size: int = 256, hidden_size: int = 64) -> None:
        super().__init__()
        self.emb = nn.Embedding(vocab_size, hidden_size)
        self.proj = nn.Linear(hidden_size, hidden_size)

    def forward(
        self,
        input_ids: torch.Tensor,
        attention_mask: torch.Tensor,
        token_type_ids: torch.Tensor | None = None,
        output_hidden_states: bool = False,
        return_dict: bool = True,
    ) -> SimpleNamespace:
        h = self.proj(self.emb(input_ids))
        return SimpleNamespace(last_hidden_state=h, hidden_states=(h,))


class LexiconTests(unittest.TestCase):
    def test_count_katakana_mora(self) -> None:
        self.assertEqual(count_katakana_mora("イレイナ"), 4)
        self.assertEqual(count_katakana_mora("マジョノタビタビ"), 7)
        self.assertEqual(count_katakana_mora("アヴィリア"), 4)
        self.assertEqual(count_katakana_mora("マホートーカツキョーカイ"), 11)
        self.assertEqual(count_katakana_mora("ロベッタ"), 4)

    def test_default_elaina_lexicon_is_valid(self) -> None:
        entries = load_and_validate_lexicon(DEFAULT_LEXICON_CSV)
        self.assertGreaterEqual(len(entries), 20)
        surfaces = {e.surface for e in entries}
        for key in ("イレイナ", "フラン", "サヤ", "灰の魔女", "魔女の旅々", "魔法統括協会"):
            self.assertIn(key, surfaces)

    def test_compile_user_dict_reports_explicit_status(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            res = compile_user_dict(DEFAULT_LEXICON_CSV, Path(tmp) / "elaina.dic")
            self.assertIn(res["status"], {"supported", "degraded", "unsupported"})
            self.assertGreaterEqual(int(res["entry_count"]), 20)


class DebertaDistillTests(unittest.TestCase):
    def test_student_forward_backward_and_loss_identity(self) -> None:
        torch.manual_seed(7)
        for proj_type in ("mlp", "linear"):
            cfg = DistillStudentConfig(
                teacher_hidden_size=1024,
                student_hidden_size=64,
                projector_hidden_size=128,
                projector_type=proj_type,
            )
            student = DistilledDebertaStudent(_DummyBackbone(256, 64), cfg)
            input_ids = torch.randint(0, 256, (2, 12), dtype=torch.long)
            attention_mask = torch.tensor(
                [[1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0], [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1]],
                dtype=torch.long,
            )
            out = student(input_ids, attention_mask)
            self.assertEqual(tuple(out.shape), (2, 12, 1024))

            # Identity check: zero loss and cos==1 when matching teacher exactly
            zero_loss, m_id = compute_distill_loss(out.detach(), out.detach(), attention_mask)
            self.assertAlmostEqual(float(zero_loss.item()), 0.0, places=5)
            self.assertAlmostEqual(m_id["cos"], 1.0, places=5)

            # Non-zero target + prosody token weighting + finite gradients
            target = torch.randn(2, 12, 1024)
            weights = build_prosody_token_weights(input_ids, {int(input_ids[0, 3].item())}, boost=1.5)
            self.assertAlmostEqual(float(weights[0, 3].item()), 1.5, places=5)
            loss, m = compute_distill_loss(out, target, attention_mask, token_weights=weights)
            self.assertTrue(torch.isfinite(loss))
            self.assertGreater(m["mse"], 0.0)
            loss.backward()
            grad_norm = sum(
                float(p.grad.abs().sum().item())
                for p in student.parameters()
                if p.grad is not None
            )
            self.assertGreater(grad_norm, 0.0)

    def test_sentence_splitter_preserves_punctuation(self) -> None:
        raw = "そう、私です。灰の魔女イレイナです！旅は好きですか？ええ、もちろんです。"
        sents = split_into_sentences(raw)
        self.assertEqual(len(sents), 4)
        self.assertTrue(sents[1].endswith("！"))
        self.assertTrue(sents[2].endswith("？"))
        self.assertTrue(all(is_good_jp_sentence(s) for s in sents))

    def test_extract_frozen_ja_bert_proj_and_subspace_loss(self) -> None:
        from safetensors.torch import save_file

        torch.manual_seed(11)
        with tempfile.TemporaryDirectory() as tmp:
            ckpt = Path(tmp) / "dummy_sbv2.safetensors"
            w_conv = torch.randn(192, 1024, 1)
            b_conv = torch.randn(192)
            save_file(
                {"enc_p.ja_bert_proj.weight": w_conv, "enc_p.ja_bert_proj.bias": b_conv},
                str(ckpt),
            )
            w, b = extract_frozen_ja_bert_proj(ckpt)
            self.assertEqual(tuple(w.shape), (192, 1024))
            self.assertIsNotNone(b)
            assert b is not None
            self.assertEqual(tuple(b.shape), (192,))

            mask = torch.ones((2, 8), dtype=torch.long)
            teacher = torch.randn(2, 8, 1024)
            zero_loss, m_id = compute_subspace_distill_loss(
                teacher, teacher, mask, w, b
            )
            self.assertAlmostEqual(float(zero_loss.item()), 0.0, places=5)
            self.assertAlmostEqual(m_id["cos192"], 1.0, places=5)
            self.assertAlmostEqual(m_id["cos1024"], 1.0, places=5)

            student = torch.randn(2, 8, 1024, requires_grad=True)
            loss, m = compute_subspace_distill_loss(student, teacher, mask, w, b)
            self.assertTrue(torch.isfinite(loss))
            self.assertGreater(m["mse192"], 0.0)
            loss.backward()
            self.assertIsNotNone(student.grad)

    def test_two_input_onnx_export_and_safe_fp16_parity(self) -> None:
        try:
            import onnx  # noqa: F401
            import onnxconverter_common  # noqa: F401
            import onnxruntime  # noqa: F401
        except ImportError:
            self.skipTest("onnx / onnxconverter_common / onnxruntime not installed in this python")

        torch.manual_seed(19)
        cfg = DistillStudentConfig(
            teacher_hidden_size=1024,
            student_hidden_size=64,
            projector_hidden_size=128,
            projector_type="linear",
        )
        student = DistilledDebertaStudent(_DummyBackbone(256, 64), cfg)
        with tempfile.TemporaryDirectory() as tmp:
            fp32_path = Path(tmp) / "student_fp32.onnx"
            fp16_path = Path(tmp) / "student_fp16.onnx"
            exp = export_two_input_onnx(student, fp32_path, device="cpu")
            self.assertEqual(exp["inputs"], ["input_ids", "attention_mask"])

            conv = convert_onnx_safe_fp16(fp32_path, fp16_path, mode="deberta")
            self.assertGreater(conv["fp16_initializers"], 0)

            sample = {
                "input_ids": np.array([[1, 5, 12, 42, 7, 2]], dtype=np.int64),
                "attention_mask": np.ones((1, 6), dtype=np.int64),
            }
            parity = verify_onnx_fp16_parity(fp32_path, fp16_path, sample, min_cosine=0.999)
            self.assertTrue(parity["passed"], f"FP16 parity failed: {parity}")
            self.assertTrue(parity["finite"])
            self.assertEqual(parity["shape"], [1, 6, 1024])


if __name__ == "__main__":
    unittest.main()
