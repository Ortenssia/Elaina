"""Checks for incompatible blank mappings and additive model activation."""
import json
import tempfile
import unittest
from pathlib import Path

from rp_adapter import default_identity, is_rp
from runtime import acoustic_graph


class RPAdapterTests(unittest.TestCase):
    def test_incomplete_rp_configuration_cannot_fall_through_to_legacy(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "config.json"
            for tones, blank, result in [(None, None, False), (3, 2, True)]:
                path.write_text(json.dumps({"model": {"n_tones": tones},
                                            "data": {"blank_tone_id": blank}}))
                self.assertEqual(is_rp(path), result)
            path.write_text(json.dumps({"model": {"n_tones": 3}, "data": {}}))
            with self.assertRaises(ValueError):
                is_rp(path)

    def test_default_comes_from_settings_and_missing_selection_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "onnx-runtime").mkdir()
            catalog = [("Old/voice", None), ("Role/final", None)]
            self.assertEqual(default_identity(root, catalog), "Old/voice")
            (root / "onnx-runtime/runtime-settings.json").write_text(
                json.dumps({"default_model": "Role/final"}))
            self.assertEqual(default_identity(root, catalog), "Role/final")
            self.assertEqual(default_identity(root, catalog, "Old/voice"), "Old/voice")
            with self.assertRaises(ValueError):
                default_identity(root, catalog, "Missing/voice")

    def test_per_model_acceptance_preserves_legacy_profile_selection(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            runtime = root / "onnx-runtime"
            for identity in ("Old/voice", "Role/final"):
                graph = runtime / "pointwise/models" / (identity + ".onnx")
                graph.parent.mkdir(parents=True)
                graph.write_bytes(b"graph")
                graph.with_name(graph.name + ".data").write_bytes(b"weights")
                marker = runtime / "latency-validated.json" if identity.startswith("Old/") else runtime / "validation" / identity / "latency-validated.json"
                marker.parent.mkdir(parents=True, exist_ok=True)
                marker.write_text(json.dumps({"schema": 1, "profile": "pointwise-fp32",
                    "validated_model": identity, "latency_verified": True, "waveform_verified": True}))
                self.assertEqual(acoustic_graph(root, identity)[1], "pointwise-fp32")
            self.assertEqual(acoustic_graph(root, "Old/voice")[1], "pointwise-fp32")
            self.assertEqual(acoustic_graph(root, "Other/voice")[1], "baseline")


if __name__ == "__main__":
    unittest.main()
