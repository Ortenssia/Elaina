"""Optional CUDA regressions against the installed upstream decoder, not a copy."""
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

import torch

from graph_decoder import GraphTransformer, GraphDecoder


@unittest.skipUnless(os.environ.get("ELAINA_GPT_ENGINE_ROOT") and torch.cuda.is_available(),
                     "Set ELAINA_GPT_ENGINE_ROOT to exercise the installed CUDA engine")
class GraphTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        root = Path(os.environ["ELAINA_GPT_ENGINE_ROOT"]).resolve()
        sys.path[:0] = [str(root), str(root / "GPT_SoVITS")]
        from AR.models.t2s_model import Text2SemanticDecoder
        cls.decoder_type = Text2SemanticDecoder

    def setUp(self):
        config = {"model": {"hidden_dim": 64, "embedding_dim": 64, "head": 4,
                            "n_layer": 2, "vocab_size": 1025, "phoneme_vocab_size": 512,
                            "dropout": 0.0, "EOS": 1024}}
        self.model = self.decoder_type(config).eval().cuda().half()
        self.original = self.model.t2s_transformer
        self.graph = GraphTransformer(self.original, capacity=16)

    def prompt(self, length, batch=1):
        x = torch.randn(batch, length, 64, device="cuda", dtype=torch.float16)
        mask = torch.zeros(batch, 4, length, length, device="cuda", dtype=torch.bool)
        return self.graph.process_prompt(x, mask, None)

    @torch.no_grad()
    def test_exact_decode_reset_dynamic_length_and_capacity_fallback(self):
        for length in (3, 7, 14, 18):
            _, keys, values = self.prompt(length)
            original_keys, original_values = list(keys), list(values)
            for _ in range(5):
                x = torch.randn(1, 1, 64, device="cuda", dtype=torch.float16)
                expected, original_keys, original_values = self.original.decode_next_token(x, original_keys, original_values)
                actual, keys, values = self.graph.decode_next_token(x, keys, values)
                self.assertTrue(torch.equal(actual, expected))
                self.assertTrue(all(torch.equal(a, b) for a, b in zip(keys + values, original_keys + original_values)))
        self.assertFalse(self.graph.active)

    @torch.no_grad()
    def test_batch_falls_back_without_corrupting_original_cache(self):
        _, keys, values = self.prompt(5, batch=2)
        self.assertFalse(self.graph.active)
        x = torch.randn(2, 1, 64, device="cuda", dtype=torch.float16)
        expected = self.original.decode_next_token(x, list(keys), list(values))
        actual = self.graph.decode_next_token(x, list(keys), list(values))
        self.assertTrue(torch.equal(expected[0], actual[0]))

    @torch.no_grad()
    def test_capture_failure_releases_graph_and_preserves_output(self):
        _, keys, values = self.prompt(5)
        x = torch.randn(1, 1, 64, device="cuda", dtype=torch.float16)
        expected = self.original.decode_next_token(x, list(keys), list(values))
        with patch.object(GraphDecoder, "__call__", side_effect=RuntimeError("capture unavailable")):
            actual = self.graph.decode_next_token(x, list(keys), list(values))
        self.assertTrue(torch.equal(expected[0], actual[0]))
        self.assertIsNone(self.graph.decoder)
        self.assertIn("capture unavailable", self.graph.failure)
        self.prompt(5)
        self.assertFalse(self.graph.active)


if __name__ == "__main__":
    unittest.main()
