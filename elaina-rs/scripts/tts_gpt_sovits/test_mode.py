import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from mode import save, status


class ModeTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.identity = patch("mode.identity", return_value={"schema": 1, "model": "fixture"})
        self.identity.start()
        self.addCleanup(self.identity.stop)
        self.env = patch.dict(os.environ)
        self.env.start()
        self.addCleanup(self.env.stop)
        os.environ.pop("ELAINA_GPT_SOVITS_MODE", None)

    def accept(self):
        directory = self.root / "gpt-runtime"
        directory.mkdir(exist_ok=True)
        (directory / "graph-validated.json").write_text(json.dumps({
            "accepted": True, "identity": {"schema": 1, "model": "fixture"}
        }))

    def test_default_does_not_write_and_unvalidated_performance_is_rejected(self):
        self.assertEqual(status(self.root)["effective_mode"], "balanced")
        self.assertFalse((self.root / "gpt-runtime").exists())
        with self.assertRaises(ValueError):
            save(self.root, "performance")

    def test_validated_save_preserves_other_settings_and_stale_validation_falls_back(self):
        self.accept()
        path = self.root / "gpt-runtime/runtime-settings.json"
        path.write_text('{"other": 42}')
        self.assertEqual(save(self.root, "performance")["effective_mode"], "performance")
        self.assertEqual(json.loads(path.read_text())["other"], 42)
        with patch("mode.identity", return_value={"model": "changed"}):
            policy = status(self.root)
            self.assertEqual(policy["saved_mode"], "performance")
            self.assertEqual(policy["effective_mode"], "balanced")
        self.assertEqual(save(self.root, "balanced")["saved_mode"], "balanced")
        self.assertFalse(list(path.parent.glob("*.tmp")))

    def test_environment_override_and_invalid_document(self):
        self.accept()
        os.environ["ELAINA_GPT_SOVITS_MODE"] = "performance"
        self.assertEqual(status(self.root)["override_mode"], "performance")
        with self.assertRaises(ValueError):
            save(self.root, "balanced")
        os.environ.pop("ELAINA_GPT_SOVITS_MODE")
        (self.root / "gpt-runtime/runtime-settings.json").write_text("[]")
        with self.assertRaises(ValueError):
            status(self.root)

    def test_invalid_marker_degrades_without_blocking_balanced_save(self):
        self.accept()
        (self.root / "gpt-runtime/graph-validated.json").write_text("[]")
        self.assertFalse(status(self.root)["performance_available"])
        self.assertEqual(save(self.root, "balanced")["saved_mode"], "balanced")


if __name__ == "__main__":
    unittest.main()
