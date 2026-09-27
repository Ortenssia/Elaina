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
from convert_candidate import convert_pointwise, convert_spatial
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


class SpatialTests(unittest.TestCase):
    @staticmethod
    def model(kernel=3, dilation=1, pads=(1, 1), bias=True):
        rng = np.random.default_rng(20260924)
        weights = [onnx.numpy_helper.from_array(rng.normal(size=(6, 4, kernel)).astype(np.float32), "w")]
        if bias:
            weights.append(onnx.numpy_helper.from_array(rng.normal(size=6).astype(np.float32), "b"))
        graph = onnx.helper.make_graph([
            onnx.helper.make_node("Conv", ["x", "w"] + (["b"] if bias else []), ["y"],
                                  name="encoder/conv", kernel_shape=[kernel],
                                  dilations=[dilation], pads=list(pads)),
        ], "spatial-contract", [onnx.helper.make_tensor_value_info("x", onnx.TensorProto.FLOAT, [None, 4, None])],
            [onnx.helper.make_tensor_value_info("y", onnx.TensorProto.FLOAT, [None, 6, None])], weights)
        return onnx.helper.make_model(graph, opset_imports=[onnx.helper.make_opsetid("", 17)], ir_version=9)

    def test_dynamic_shapes_dilation_asymmetric_padding_and_bias(self):
        rng = np.random.default_rng(1234)
        options = ort.SessionOptions()
        options.intra_op_num_threads = 1
        for kernel, dilation, pads, bias in ((3, 1, (1, 1), True), (7, 3, (9, 9), False),
                                             (5, 2, (3, 5), True), (3, 1, (0, 0), False)):
            model = self.model(kernel, dilation, pads, bias)
            transformed = convert_spatial(copy.deepcopy(model))
            onnx.checker.check_model(transformed)
            sessions = [ort.InferenceSession(m.SerializeToString(), options, providers=["CPUExecutionProvider"])
                        for m in (model, transformed)]
            for batch in (1, 3):
                for length in (3, 9, 64):
                    inputs = {"x": rng.normal(size=(batch, 4, length)).astype(np.float32)}
                    np.testing.assert_allclose(sessions[0].run(None, inputs)[0], sessions[1].run(None, inputs)[0],
                                               rtol=1e-4, atol=1e-5)

    def test_exclusions_and_overridable_weights_are_not_rewritten(self):
        model = self.model()
        with self.assertRaises(ValueError):
            convert_spatial(copy.deepcopy(model), ("encoder/",))
        with self.assertRaises(ValueError):
            convert_spatial(copy.deepcopy(model), max_input_channels=3)
        converted = convert_spatial(copy.deepcopy(model), max_input_channels=4)
        onnx.checker.check_model(converted)
        self.assertFalse(any(node.op_type == "Conv" for node in converted.graph.node))
        model.graph.input.append(onnx.helper.make_tensor_value_info("w", onnx.TensorProto.FLOAT, [6, 4, 3]))
        with self.assertRaises(ValueError):
            convert_spatial(model)
        for attribute, value in (("group", 2), ("strides", [2])):
            model = self.model()
            model.graph.node[0].attribute.append(onnx.helper.make_attribute(attribute, value))
            with self.assertRaises(ValueError):
                convert_spatial(model)

    def test_shared_weights_survive_when_an_excluded_branch_still_uses_them(self):
        model = self.model()
        original = copy.deepcopy(model.graph.node[0])
        original.name = "decoder/conv"
        original.output[0] = "untouched"
        model.graph.node.append(original)
        model.graph.output.append(onnx.helper.make_tensor_value_info("untouched", onnx.TensorProto.FLOAT, [None, 6, None]))
        converted = convert_spatial(copy.deepcopy(model), ("decoder/",))
        onnx.checker.check_model(converted)
        options = ort.SessionOptions()
        options.intra_op_num_threads = 1
        session = ort.InferenceSession(converted.SerializeToString(), options, providers=["CPUExecutionProvider"])
        outputs = session.run(None, {"x": np.random.default_rng(1).normal(size=(2, 4, 32)).astype(np.float32)})
        np.testing.assert_allclose(outputs[0], outputs[1], rtol=1e-4, atol=1e-5)

    def test_auto_falls_back_without_spatial_evidence_and_keeps_both_rollbacks(self):
        with tempfile.TemporaryDirectory(prefix="elaina spatial ") as directory:
            root = Path(directory) / "onnx-runtime"
            identity = "Elaina/voice"
            graphs = {}
            for name, marker in (("pointwise", "latency-validated.json"), ("spatial", "spatial-validated.json")):
                graph = root / name / "models" / (identity + ".onnx")
                graph.parent.mkdir(parents=True)
                graph.write_bytes(b"graph")
                graph.with_name(graph.name + ".data").write_bytes(b"weights")
                graphs[name] = graph
                if name == "pointwise":
                    (root / marker).write_text(json.dumps({"schema": 1, "profile": "pointwise-fp32",
                        "latency_verified": True, "waveform_verified": True, "validated_model": identity}))
            self.assertEqual(acoustic_graph(directory, identity, "auto"), (graphs["pointwise"], "pointwise-fp32"))
            marker = root / "spatial-validated.json"
            record = {"schema": 1, "profile": "spatial-fp32", "latency_verified": True,
                      "waveform_verified": True, "validated_model": identity}
            marker.write_text(json.dumps(record))
            self.assertEqual(acoustic_graph(directory, identity, "auto"), (graphs["spatial"], "spatial-fp32"))
            self.assertEqual(acoustic_graph(directory, identity, "pointwise-fp32")[1], "pointwise-fp32")
            self.assertEqual(acoustic_graph(directory, identity, "baseline")[1], "baseline")
            for change in ({"waveform_verified": False}, {"validated_model": "Other/voice"}, {"schema": 99}):
                marker.write_text(json.dumps(dict(record, **change)))
                self.assertEqual(acoustic_graph(directory, identity, "auto")[1], "pointwise-fp32")
            marker.write_text(json.dumps(record))
            graphs["spatial"].with_name(graphs["spatial"].name + ".data").unlink()
            self.assertEqual(acoustic_graph(directory, identity, "auto")[1], "pointwise-fp32")
            with self.assertRaises(RuntimeError):
                acoustic_graph(directory, identity, "spatial-fp32")

    def test_acceptance_requires_short_gains_without_long_or_memory_regression(self):
        comparison = {"waveform_gate_passed": True,
                      "waveforms": [{"same_shape": True, "correlation": 1, "snr_db": 80}] * 15,
                      "before_warm_medians": {"0": 1, "1": 2, "2": 3},
                      "after_warm_medians": {"0": .8, "1": 1.7, "2": 3},
                      "before_peak_mib": 1100, "after_peak_mib": 1070,
                      "before_commit_mib": 4800, "after_commit_mib": 4700}
        smoke = {"invalid_requests_rejected": True, "after_synthesis": {
            "active_profile": "spatial-fp32", "torch_imported": False,
            "providers": ["CUDAExecutionProvider"], "active_model": "Elaina/voice"}}
        self.assertEqual(validate(comparison, smoke, "spatial-fp32"), "Elaina/voice")
        for medians in ({"0": .95, "1": 1.7, "2": 3}, {"0": .8, "1": 1.7, "2": 3.1},
                        {"0": float("nan"), "1": 1.7, "2": 3}):
            with self.assertRaises(ValueError):
                validate(dict(comparison, after_warm_medians=medians), smoke, "spatial-fp32")
        with self.assertRaises(ValueError):
            validate(dict(comparison, after_commit_mib=6000), smoke, "spatial-fp32")


if __name__ == "__main__":
    unittest.main()
