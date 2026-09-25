import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import export_model
from model_catalog import refresh_catalog


class ExportTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.assets = self.root / "model_assets/Elaina"
        self.assets.mkdir(parents=True)
        for name in ("voice.safetensors", "config.json", "style_vectors.npy"):
            (self.assets / name).write_bytes(b"original")

    def tearDown(self):
        self.temp.cleanup()

    def test_source_identity_cannot_escape_installed_assets(self):
        self.assertEqual(export_model.model_source(self.root, "Elaina/voice"), (self.assets / "voice.safetensors").resolve())
        for value in ("../voice", "Elaina/../../voice", "Elaina\\voice", "C:/voice", "Elaina/missing"):
            with self.assertRaises(ValueError):
                export_model.model_source(self.root, value)

    def test_publication_is_complete_preserves_original_and_refuses_overwrite(self):
        graph = self.root / "stage/voice.onnx"
        graph.parent.mkdir()
        graph.write_bytes(b"graph")
        graph.with_suffix(".onnx.data").write_bytes(b"weights")
        destination = self.root / "onnx-runtime/models/Elaina/voice.onnx"
        export_model.publish(graph, destination, {"model": "Elaina/voice"})
        self.assertEqual(destination.read_bytes(), b"graph")
        self.assertEqual(destination.with_suffix(".onnx.data").read_bytes(), b"weights")
        self.assertEqual((self.assets / "voice.safetensors").read_bytes(), b"original")
        with self.assertRaises(FileExistsError):
            export_model.publish(graph, destination, {"model": "Elaina/voice"})

    def test_failed_graph_commit_rolls_back_and_owned_interruption_can_retry(self):
        graph = self.root / "stage.onnx"
        graph.write_bytes(b"graph")
        graph.with_suffix(".onnx.data").write_bytes(b"weights")
        destination = self.root / "onnx-runtime/models/Elaina/voice.onnx"
        replace = export_model.os.replace
        def failure(source, target):
            if target == destination:
                raise OSError("fixture publication failure")
            replace(source, target)
        with patch.object(export_model.os, "replace", side_effect=failure):
            with self.assertRaises(OSError):
                export_model.publish(graph, destination, {"model": "Elaina/voice"})
        self.assertFalse(destination.exists())
        self.assertFalse(destination.with_suffix(".onnx.data").exists())
        destination.with_suffix(".onnx.data").write_bytes(b"interrupted")
        destination.with_name(destination.name + ".exporting.json").write_text(json.dumps({"owner":"elaina.weight-export.v1","model":"Elaina/voice"}))
        graph.with_suffix(".onnx.data").write_bytes(b"retry")
        export_model.publish(graph, destination, {"model": "Elaina/voice"})
        self.assertEqual(destination.with_suffix(".onnx.data").read_bytes(), b"retry")

    def test_runtime_discovers_new_commits_without_renumbering(self):
        catalog = []
        root = self.root / "onnx-runtime/models/Elaina"
        root.mkdir(parents=True)
        def export(name, data=True):
            (root / (name + ".onnx")).write_bytes(b"graph")
            if data: (root / (name + ".onnx.data")).write_bytes(b"data")
        factory = lambda *args, **kwargs: args[0]
        export("z")
        refresh_catalog(catalog, self.root, [], factory)
        export("a")
        export("incomplete", False)
        refresh_catalog(catalog, self.root, [], factory)
        refresh_catalog(catalog, self.root, [], factory)
        self.assertEqual([key for key, _ in catalog], ["Elaina/z", "Elaina/a"])

if __name__ == "__main__":
    unittest.main()
