"""Behavioral gates for exact graph rewrites and validated profile selection."""
import copy
import json
import tempfile
import unittest
from pathlib import Path

import numpy as np
import onnx
import onnxruntime as ort

from accept_latency import validate
from convert_candidate import convert_pointwise
from runtime import acoustic_graph


class PointwiseTests(unittest.TestCase):
    def test_dynamic_batch_and_length_preserve_biased_conv_and_grouped_stride(self):
        rng = np.random.default_rng(20260921)
        weights = [onnx.numpy_helper.from_array(rng.normal(size=shape).astype(np.float32), name)
                   for name, shape in (("weight", (6, 4, 1)), ("bias", (6,)), ("grouped", (6, 3, 3)))]
        graph = onnx.helper.make_graph([
            onnx.helper.make_node("Conv", ["x", "weight", "bias"], ["intermediate"], kernel_shape=[1]),
            onnx.helper.make_node("Conv", ["intermediate", "grouped"], ["y"],
                                  group=2, strides=[2], pads=[1, 1], kernel_shape=[3]),
        ], "pointwise-contract", [onnx.helper.make_tensor_value_info("x", onnx.TensorProto.FLOAT, [None, 4, None])],
            [onnx.helper.make_tensor_value_info("y", onnx.TensorProto.FLOAT, [None, 6, None])], weights)
        model = onnx.helper.make_model(graph, opset_imports=[onnx.helper.make_opsetid("", 17)], ir_version=9)
        transformed = convert_pointwise(copy.deepcopy(model))
        onnx.checker.check_model(transformed)
        self.assertEqual(sum(node.op_type == "Conv" for node in transformed.graph.node), 1)
        self.assertEqual(sum(node.op_type == "MatMul" for node in transformed.graph.node), 1)
        options = ort.SessionOptions()
        options.intra_op_num_threads = 1
        original = ort.InferenceSession(model.SerializeToString(), options, providers=["CPUExecutionProvider"])
        candidate = ort.InferenceSession(transformed.SerializeToString(), options, providers=["CPUExecutionProvider"])
        for batch in (1, 3):
            for length in (1, 7, 64):
                inputs = {"x": rng.normal(size=(batch, 4, length)).astype(np.float32)}
                np.testing.assert_allclose(original.run(None, inputs)[0], candidate.run(None, inputs)[0],
                                           rtol=1e-5, atol=1e-5)

    def test_auto_requires_marker_and_complete_weights_and_supports_rollback(self):
        with tempfile.TemporaryDirectory(prefix="elaina latency ") as directory:
            engine = Path(directory)
            identity = "Elaina/voice"
            baseline, profile = acoustic_graph(engine, identity, "auto")
            self.assertEqual(profile, "baseline")
            optimized = engine / "onnx-runtime/pointwise/models/Elaina/voice.onnx"
            optimized.parent.mkdir(parents=True)
            optimized.write_bytes(b"graph")
            data = optimized.with_name(optimized.name + ".data")
            data.write_bytes(b"weights")
            marker = engine / "onnx-runtime/latency-validated.json"
            marker.write_text(json.dumps({"schema": 1, "profile": "pointwise-fp32",
                                          "latency_verified": True, "waveform_verified": True,
                                          "validated_model": identity}))
            self.assertEqual(acoustic_graph(engine, identity, "auto"), (optimized, "pointwise-fp32"))
            self.assertEqual(acoustic_graph(engine, identity, "baseline"), (baseline, "baseline"))
            self.assertEqual(acoustic_graph(engine, "Other/voice", "auto")[1], "baseline")
            data.unlink()
            self.assertEqual(acoustic_graph(engine, identity, "auto")[1], "baseline")
            with self.assertRaises(RuntimeError):
                acoustic_graph(engine, identity, "pointwise-fp32")
            marker.write_text("invalid json")
            self.assertEqual(acoustic_graph(engine, identity, "auto")[1], "baseline")
            with self.assertRaises(ValueError):
                acoustic_graph(engine, "../escape", "auto")

    def test_acceptance_rejects_slower_memory_heavier_and_changed_waveforms(self):
        comparison = {"waveform_gate_passed": True,
                      "waveforms": [{"same_shape": True, "correlation": 1, "snr_db": 80}] * 15,
                      "before_warm_medians": {"0": 1, "1": 2, "2": 3},
                      "after_warm_medians": {"0": .8, "1": 1.5, "2": 2.4},
                      "before_peak_mib": 1100, "after_peak_mib": 1070,
                      "before_commit_mib": 4800, "after_commit_mib": 4700}
        smoke = {"invalid_requests_rejected": True, "after_synthesis": {
            "active_profile": "pointwise-fp32", "torch_imported": False,
            "providers": ["CUDAExecutionProvider"], "active_model": "Elaina/voice"}}
        self.assertEqual(validate(comparison, smoke), "Elaina/voice")
        for key, value in (("after_warm_medians", {"0": 2, "1": 2, "2": 3}),
                           ("after_peak_mib", 1400), ("after_commit_mib", float("nan")),
                           ("waveforms", [{"same_shape": True, "correlation": .98, "snr_db": 20}] * 15)):
            invalid = dict(comparison, **{key: value})
            with self.assertRaises(ValueError):
                validate(invalid, smoke)


if __name__ == "__main__":
    unittest.main()
