"""Behavioral coverage for persistent modes, validation fallback and arena reuse."""
import copy
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import numpy as np
import onnx
import onnxruntime as ort

from accept_performance import validate
from runtime import acoustic_session
from set_runtime_mode import mode_status
from runtime_mode import (PERFORMANCE_MARKER, PERFORMANCE_POLICY, SETTINGS_FILE,
                          digest, requested_mode, save_mode, select_mode)


class RuntimeModeTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory(prefix="elaina mode ")
        self.addCleanup(self.directory.cleanup)
        self.engine = Path(self.directory.name)
        self.root = self.engine / "onnx-runtime"
        self.root.mkdir()
        self.environment = patch.dict(os.environ)
        self.environment.start()
        self.addCleanup(self.environment.stop)
        os.environ.pop("ELAINA_ONNX_MODE", None)
        os.environ.pop("ELAINA_ONNX_PROFILE", None)

    def test_persistence_precedence_and_preserving_unrelated_settings(self):
        self.assertEqual(requested_mode(self.engine), "balanced")
        path = self.root / SETTINGS_FILE
        path.write_text(json.dumps({"future_setting": {"value": 42}}))
        save_mode(self.engine, "performance")
        self.assertEqual(requested_mode(self.engine), "performance")
        self.assertEqual(json.loads(path.read_text())["future_setting"], {"value": 42})
        os.environ["ELAINA_ONNX_MODE"] = "balanced"
        self.assertEqual(requested_mode(self.engine), "balanced")
        self.assertEqual(requested_mode(self.engine, "performance"), "performance")
        del os.environ["ELAINA_ONNX_MODE"]
        save_mode(self.engine, "balanced")
        self.assertEqual(requested_mode(self.engine), "balanced")
        self.assertFalse(path.with_suffix(".json.tmp").exists())
        for invalid in ('{"mode":"fast"}', "[]", "broken"):
            path.write_text(invalid)
            with self.assertRaises(ValueError):
                requested_mode(self.engine)
            with self.assertRaises(ValueError):
                save_mode(self.engine, "invalid")
            self.assertEqual(path.read_text(), invalid)

    def test_missing_or_incompatible_evidence_falls_back_and_hashes_detect_changes(self):
        graph = self.root / "voice.onnx"
        graph.write_bytes(b"graph")
        weights = graph.with_name(graph.name + ".data")
        weights.write_bytes(b"weights")
        marker = self.root / PERFORMANCE_MARKER
        record = {"schema": 1, "validated_model": "Elaina/voice", "policy": PERFORMANCE_POLICY,
                  "runtime_version": ort.__version__, "latency_verified": True, "waveform_verified": True,
                  "graph_sha256": digest(graph), "weights_sha256": digest(weights)}

        def select(mode="performance", profile="spatial-fp32", candidate=False):
            return select_mode(self.engine, mode, "Elaina/voice", profile, graph,
                               ort.__version__, candidate=candidate)

        self.assertEqual(select()[0], "balanced")
        self.assertEqual(select(candidate=True)[0], "performance")
        self.assertEqual(select(profile="baseline", candidate=True)[0], "balanced")
        for change in ({"schema": 2}, {"validated_model": "Other/voice"}, {"policy": {}},
                       {"runtime_version": "other"}, {"waveform_verified": False}, {"latency_verified": False}):
            marker.write_text(json.dumps(dict(record, **change)))
            self.assertEqual(select()[0], "balanced", change)
        marker.write_text(json.dumps(record))
        self.assertEqual(select(), ("performance", None))
        for asset in (graph, weights):
            original = asset.read_bytes()
            asset.write_bytes(b"changed")
            self.assertEqual(select()[0], "balanced")
            asset.write_bytes(original)
        weights.unlink()
        self.assertEqual(select()[0], "balanced")
        self.assertEqual(select(mode="balanced"), ("balanced", None))
        marker.write_text("broken")
        self.assertEqual(select()[0], "balanced")

    def test_cli_refuses_unvalidated_mode_then_saves_validated_mode_and_rollback(self):
        path = save_mode(self.engine, "balanced")
        command = [sys.executable, "-B", str(Path(__file__).with_name("set_runtime_mode.py")),
                   "performance", "--engine-root", str(self.engine), "--json"]
        result = subprocess.run(command, capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("has not passed local acceptance", result.stderr)
        self.assertEqual(json.loads(path.read_text())["mode"], "balanced")
        identity = "Elaina/voice"
        graph = self.root / "spatial" / "models" / (identity + ".onnx")
        graph.parent.mkdir(parents=True)
        graph.write_bytes(b"graph")
        weights = graph.with_name(graph.name + ".data")
        weights.write_bytes(b"weights")
        record = {"schema": 1, "validated_model": identity, "profile": "spatial-fp32",
                  "latency_verified": True, "waveform_verified": True}
        (self.root / "spatial-validated.json").write_text(json.dumps(record))
        record.update(policy=PERFORMANCE_POLICY, runtime_version=ort.__version__,
                      graph_sha256=digest(graph), weights_sha256=digest(weights))
        (self.root / PERFORMANCE_MARKER).write_text(json.dumps(record))
        for mode in ("performance", "balanced"):
            command[3] = mode
            result = subprocess.run(command, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(json.loads(path.read_text())["mode"], mode)
            status = json.loads(result.stdout)
            self.assertEqual(status["saved_mode"], mode)
            self.assertEqual(status["effective_mode"], mode)
            self.assertTrue(status["performance_available"])
        save_mode(self.engine, "performance")
        os.environ["ELAINA_ONNX_MODE"] = "balanced"
        before = path.read_bytes()
        status = mode_status(self.engine)
        self.assertEqual(status["saved_mode"], "performance")
        self.assertEqual(status["requested_mode"], "balanced")
        self.assertEqual(status["override_mode"], "balanced")
        self.assertEqual(path.read_bytes(), before)
        del os.environ["ELAINA_ONNX_MODE"]
        os.environ["ELAINA_ONNX_PROFILE"] = "baseline"
        self.assertFalse(mode_status(self.engine)["performance_available"])
        del os.environ["ELAINA_ONNX_PROFILE"]
        weights.write_bytes(b"changed")
        status = mode_status(self.engine)
        self.assertFalse(status["performance_available"])
        self.assertEqual(status["effective_mode"], "balanced")
        self.assertEqual(path.read_bytes(), before)

    def test_retained_session_preserves_run_options_and_dynamic_iobinding_output(self):
        graph = onnx.helper.make_graph([onnx.helper.make_node("Mul", ["x", "x"], ["y"])], "arena",
            [onnx.helper.make_tensor_value_info("x", onnx.TensorProto.FLOAT, [None])],
            [onnx.helper.make_tensor_value_info("y", onnx.TensorProto.FLOAT, [None])])
        model = onnx.helper.make_model(graph, opset_imports=[onnx.helper.make_opsetid("", 17)], ir_version=9)
        path = self.root / "arena.onnx"
        onnx.save(model, path)
        for retain in (False, True):
            options = ort.SessionOptions()
            options.intra_op_num_threads = 1
            session = acoustic_session(path, options, ["CPUExecutionProvider"], retain_arena=retain)
            for length in (1, 257, 8):
                inputs = np.arange(length, dtype=np.float32)
                binding = session.io_binding()
                binding.bind_cpu_input("x", inputs)
                binding.bind_output("y")
                run = ort.RunOptions()
                run.log_severity_level = 3
                run.add_run_config_entry("memory.enable_memory_arena_shrinkage", "cpu:0")
                session.run_with_iobinding(binding, run)
                np.testing.assert_array_equal(binding.copy_outputs_to_cpu()[0], inputs * inputs)
                self.assertEqual(run.log_severity_level, 3)
                self.assertEqual(run.get_run_config_entry("memory.enable_memory_arena_shrinkage"),
                                 "" if retain else "cpu:0")

    def test_acceptance_rejects_regression_mismatched_waves_and_duplicate_evidence(self):
        comparison = {"reference": "before", "candidate": "after", "waveform_gate_passed": True,
                      "waveforms": [{"same_shape": True, "correlation": 1, "snr_db": 80}] * 15,
                      "before_warm_medians": {"0": 1, "1": 2, "2": 3},
                      "after_warm_medians": {"0": .8, "1": 1.7, "2": 2.5},
                      "before_peak_mib": 1000, "after_peak_mib": 1100,
                      "before_commit_mib": 4000, "after_commit_mib": 4100}
        confirmation = dict(comparison, reference="before-reverse", candidate="after-reverse")
        smoke = {"invalid_requests_rejected": True, "after_synthesis": {
            "active_profile": "spatial-fp32", "mode": "performance", "torch_imported": False,
            "providers": ["CUDAExecutionProvider"], "active_model": "Elaina/voice"}}
        self.assertEqual(validate([comparison, confirmation], smoke), "Elaina/voice")
        for change in ({"after_warm_medians": {"0": .99, "1": 1.7, "2": 2.5}},
                       {"waveform_gate_passed": False}, {"after_peak_mib": float("nan")},
                       {"waveforms": [{"same_shape": False}] * 15}, {"candidate": "after-reverse"}):
            with self.assertRaises(ValueError):
                validate([dict(comparison, **change), confirmation], smoke)
        invalid = copy.deepcopy(smoke)
        invalid["after_synthesis"]["mode"] = "balanced"
        with self.assertRaises(ValueError):
            validate([comparison, confirmation], invalid)


if __name__ == "__main__":
    unittest.main()
