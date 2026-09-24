"""Exercise cache correctness with real tensors without loading voice weights."""
import gc
import unittest
import weakref

import torch

from runtime import install_speaker_cache


class Speaker:
    def __init__(self):
        self.embedding_model = torch.nn.Linear(3, 2).eval()
        self.embedding_model.register_buffer("offset", torch.zeros(2))
        self.is_half = False
        self.calls = 0

    def compute_embedding3(self, wav):
        self.calls += 1
        return self.embedding_model(wav) + self.embedding_model.offset


class SpeakerCacheTests(unittest.TestCase):
    def setUp(self):
        self.speaker = Speaker()
        install_speaker_cache(self.speaker, max_entries=2)
        self.wav = torch.ones(1, 3)

    @torch.no_grad()
    def test_reuse_is_exact_and_results_cannot_corrupt_cache(self):
        expected = self.speaker.compute_embedding3(self.wav).clone()
        self.speaker.compute_embedding3(self.wav).zero_()
        self.assertTrue(torch.equal(expected, self.speaker.compute_embedding3(self.wav)))
        self.assertEqual(self.speaker.calls, 1)
        install_speaker_cache(self.speaker)
        self.speaker.compute_embedding3(self.wav)
        self.assertEqual(self.speaker.calls, 1)

    @torch.no_grad()
    def test_input_weight_buffer_precision_and_model_changes_invalidate(self):
        self.speaker.compute_embedding3(self.wav)
        mutations = [
            lambda: self.wav.add_(1),
            lambda: self.speaker.embedding_model.weight.add_(1),
            lambda: self.speaker.embedding_model.offset.add_(1),
            lambda: setattr(self.speaker, "is_half", True),
            lambda: setattr(self.speaker, "embedding_model", self.new_model()),
        ]
        for count, mutate in enumerate(mutations, 2):
            mutate()
            self.speaker.compute_embedding3(self.wav)
            self.assertEqual(self.speaker.calls, count)

    @staticmethod
    def new_model():
        return Speaker().embedding_model

    @torch.no_grad()
    def test_lru_bound_and_reference_lifetime(self):
        self.speaker.compute_embedding3(self.wav)
        others = [torch.full((1, 3), float(n)) for n in range(2)]
        for wav in others:
            self.speaker.compute_embedding3(wav)
        self.speaker.compute_embedding3(self.wav)
        self.assertEqual(self.speaker.calls, 4)
        ref = weakref.ref(self.wav)
        del self.wav
        gc.collect()
        self.assertIsNone(ref())

    def test_training_and_grad_calls_bypass(self):
        self.speaker.compute_embedding3(self.wav)
        self.speaker.compute_embedding3(self.wav)
        self.assertEqual(self.speaker.calls, 2)
        with torch.no_grad():
            self.speaker.embedding_model.train()
            self.speaker.compute_embedding3(self.wav)
            self.speaker.compute_embedding3(self.wav)
        self.assertEqual(self.speaker.calls, 4)

    def test_inference_tensors_without_versions_bypass(self):
        with torch.inference_mode():
            wav = torch.ones(1, 3)
            self.speaker.compute_embedding3(wav)
            self.speaker.compute_embedding3(wav)
        self.assertEqual(self.speaker.calls, 2)


if __name__ == "__main__":
    unittest.main()
