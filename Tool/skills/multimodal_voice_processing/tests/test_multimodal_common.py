"""Helper and loopback contracts; dependency shims do not exercise audio/GPU work."""

import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from unittest.mock import patch


SCRIPTS = Path(__file__).resolve().parents[1] / "scripts"
ENTRIES = (
    "context_llm_filter", "multimodal_vlm_verify",
    "precision_diarization_pipeline", "run_multimodal_pipeline",
)
# Only import-time dependencies are shimmed. Any model/audio operation would fail.
SHIMS = """
import sys, types
for name in ('cv2', 'numpy', 'soundfile', 'noisereduce', 'torch'):
    sys.modules[name] = types.ModuleType(name)
sys.modules['numpy'].ndarray = object
sys.modules['torch'].cuda = types.SimpleNamespace(is_available=lambda: False)
"""


def load_module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class MultimodalContracts(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(cls.temp.cleanup)
        cls.root = Path(cls.temp.name)
        cls.scripts = cls.root / "Tool/skills/multimodal_voice_processing/scripts"
        cls.scripts.mkdir(parents=True)
        for name in (*ENTRIES, "_multimodal_common"):
            shutil.copyfile(SCRIPTS / f"{name}.py", cls.scripts / f"{name}.py")
        (cls.scripts / ".env").write_text(
            "MULTIMODELAPI_BASE_URL=http://fixture.invalid/v1\n"
            "MULTIMODELAPI_API_KEY=fixture-key\n", encoding="utf-8",
        )
        cls.common = load_module("_multimodal_common", cls.scripts / "_multimodal_common.py")
        cls.shims = cls.root / "shims"
        cls.shims.mkdir()
        (cls.shims / "sitecustomize.py").write_text(SHIMS, encoding="utf-8")
        with patch.dict(sys.modules), patch("sys.stdout"), patch("sys.stderr"):
            exec(SHIMS)
            sys.modules["_multimodal_common"] = cls.common
            cls.modules, cls.loaded_config = {}, {}
            for name in ENTRIES:
                with patch.dict(os.environ, {}, clear=True):
                    cls.modules[name] = load_module(name, cls.scripts / f"{name}.py")
                    cls.loaded_config[name] = os.environ.get("MULTIMODELAPI_BASE_URL")

    def test_common_import_does_not_probe_environment(self):
        with patch.object(Path, "exists", side_effect=AssertionError("unexpected env probe")):
            load_module("isolated_common", self.scripts / "_multimodal_common.py")

    def test_environment_precedence_quotes_and_overwrite(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {"VALUE": "old"}, clear=True):
            root = Path(temp)
            child = root / "child"
            child.mkdir()
            (root / ".env").write_text("FARTHER=ignored\n", encoding="utf-8")
            (child / ".env").write_text(
                "# comment\n\nnot an assignment\n VALUE = 'first'\n"
                "VALUE=\"last=part\"\nEMPTY=\nUNICODE=イレイナ\n", encoding="utf-8",
            )
            with patch.object(self.common, "__file__", str(child / "helper.py")):
                self.common.load_env_file()
                self.assertEqual(dict(os.environ), {"VALUE": "last=part", "EMPTY": "", "UNICODE": "イレイナ"})
                (child / ".env").write_text("", encoding="utf-8")
                os.environ.clear()
                self.common.load_env_file()
                self.assertEqual(dict(os.environ), {})

    def test_environment_search_stops_after_five_parents(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, {}, clear=True):
            root = Path(temp)
            start = root / "one/two/three/four/five/six"
            start.mkdir(parents=True)
            (root / ".env").write_text("TOO_FAR=yes\n", encoding="utf-8")
            with patch.object(self.common, "__file__", str(start / "helper.py")):
                self.common.load_env_file()
                self.assertEqual(dict(os.environ), {})
                (root / "one/.env").write_text("IN_RANGE=yes\n", encoding="utf-8")
                self.common.load_env_file()
                self.assertEqual(dict(os.environ), {"IN_RANGE": "yes"})

    def test_json_recovery_and_non_object_values(self):
        for content, expected in (
            ('  {"ok": true}  ', {"ok": True}),
            ('```json\n{"ok": true}\n```', {"ok": True}),
            ('prefix {"text": "イレイナ"} suffix', {"text": "イレイナ"}),
            ('[1, "two"]', [1, "two"]), ('null', None), ('false', False),
            ('42', 42), ('"plain"', "plain"),
        ):
            with self.subTest(content=content):
                self.assertEqual(self.common.extract_json_payload(content), expected)
        for content in ('{"a":1} and {"b":2}', ' {broken} ', 'x' * 130, ''):
            with self.subTest(content=content), self.assertRaises(ValueError) as raised:
                self.common.extract_json_payload(content)
            self.assertEqual(str(raised.exception), f"Failed to find valid JSON block in content: {content.strip()[:100]}...")

    def test_image_encoding_preserves_extension_rules_and_errors(self):
        for suffix, mime in ((".JPG", "jpeg"), (".jpeg", "jpeg"), (".PNG", "png"), (".odd", "odd"), ("", "")):
            path = self.root / ("image" + suffix)
            path.write_bytes(b"\x00\xfffixture")
            self.assertEqual(self.common.encode_image_base64(path), f"data:image/{mime};base64,AP9maXh0dXJl")
        with self.assertRaises(FileNotFoundError):
            self.common.encode_image_base64(self.root / "missing.jpg")

    def test_prompt_bytes_match_pre_extraction_baseline(self):
        lines = [{"text": "私です！"}, {"text": 'line "two"\n次の行'}, {"text": "🌙"}]
        # Fixed UTF-8 hashes captured from all three original prompt functions.
        for index, expected in (
            (0, "383cb2d632318e269d3f488a9235536742d47034b211a0ad95865e0bd0530d0b"),
            (1, "25fdf95e54a0e190b80623c757d290cd760bdfe6affc5cf6392f62915ab8fe7e"),
            (-1, "26c39ce95c3b29b470cf8e8bf62cbcda77434df60687cd1ba9d9c1dd9a38ff52"),
        ):
            prompt = self.common.construct_text_prompt(lines, index)
            self.assertEqual(hashlib.sha256(prompt.encode("utf-8")).hexdigest(), expected)
        with self.assertRaises(IndexError):
            self.common.construct_text_prompt(lines, 3)
        with self.assertRaises(KeyError):
            self.common.construct_text_prompt([{}], 0)

    def test_original_exports_and_configuration_load_order(self):
        for name, module in self.modules.items():
            self.assertEqual(self.loaded_config[name], "http://fixture.invalid/v1")
            self.assertIs(module.load_env_file, self.common.load_env_file)
            if name != "context_llm_filter":
                self.assertIs(module.extract_json_payload, self.common.extract_json_payload)
                self.assertIs(module.encode_image_base64, self.common.encode_image_base64)
            if name == "context_llm_filter":
                self.assertIs(module.construct_prompt, self.common.construct_text_prompt)
            elif name != "multimodal_vlm_verify":
                self.assertIs(module.construct_text_prompt, self.common.construct_text_prompt)
        vlm = self.modules["multimodal_vlm_verify"]
        self.assertEqual(vlm.DEFAULT_BASE_URL, "http://fixture.invalid/v1")
        self.assertEqual(vlm.DEFAULT_API_KEY, "fixture-key")

    def test_direct_and_package_cli_help(self):
        env = {**os.environ, "PYTHONPATH": os.pathsep.join((str(self.shims), str(self.root)))}
        for name in ENTRIES:
            for entry in ([str(self.scripts / f"{name}.py")], ["-m", f"Tool.skills.multimodal_voice_processing.scripts.{name}"]):
                with self.subTest(name=name, entry=entry):
                    result = subprocess.run(
                        [sys.executable, *entry, "--help"], cwd=self.root, env=env,
                        capture_output=True, text=True, encoding="utf-8", timeout=30,
                    )
                    self.assertEqual(result.returncode, 0, result.stderr)
                    self.assertIn("usage:", result.stdout)
                    self.assertIn("--help", result.stdout)

    def test_loopback_text_and_vision_response_contracts(self):
        proxy_env = patch.dict(os.environ, {"NO_PROXY": "127.0.0.1"})
        proxy_env.start()
        self.addCleanup(proxy_env.stop)
        requests_seen = []
        responses = []

        class Handler(BaseHTTPRequestHandler):
            def do_POST(self):
                requests_seen.append((self.path, self.headers.get("Authorization"), json.loads(self.rfile.read(int(self.headers["Content-Length"])))))
                body = json.dumps({"choices": [{"message": {"content": responses.pop(0)}}]}).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *args):
                pass

        server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        self.addCleanup(server.server_close)
        self.addCleanup(thread.join)
        self.addCleanup(server.shutdown)
        url = f"http://127.0.0.1:{server.server_port}/v1/chat/completions"
        context = self.modules["context_llm_filter"]
        for name in ("context_llm_filter", "precision_diarization_pipeline", "run_multimodal_pipeline"):
            query = self.modules[name].query_llm if name == "context_llm_filter" else self.modules[name].query_text_llm
            responses.append('```json\n{"is_elaina":true,"reason":"fixture"}\n```')
            self.assertEqual(query("prompt", url, "fixture-key", "fixture-model"), {"is_elaina": True, "reason": "fixture"})
            path, authorization, body = requests_seen[-1]
            self.assertEqual((path, authorization), ("/v1/chat/completions", "Bearer fixture-key"))
            self.assertEqual(body, {
                "model": "fixture-model", "messages": [
                    {"role": "system", "content": "You are a precise script analysis assistant. You output strict JSON only."},
                    {"role": "user", "content": "prompt"},
                ], "temperature": 0.1, "response_format": {"type": "json_object"},
            })
        for fail_open in (False, True):
            responses.append("invalid")
            result = context.query_llm("prompt", url, "fixture-key", "fixture-model", fail_open=fail_open)
            self.assertEqual(result, {"is_elaina": fail_open, "error": "Expecting value: line 1 column 1 (char 0)", "reason": f"Failed to query LLM; fallback is {'KEEP' if fail_open else 'DROP'}."})
        for name in ("precision_diarization_pipeline", "run_multimodal_pipeline"):
            responses.append("invalid")
            result = self.modules[name].query_text_llm("prompt", url, "fixture-key", "fixture-model")
            error = "Failed to find valid JSON block in content: invalid..."
            reason = f"Failed to query LLM (fixture-model); fallback to DROP: {error}" if name.startswith("precision") else "Failed to query text LLM, fallback to DROP."
            self.assertEqual(result, {"is_elaina": False, "error": error, "reason": reason})
        target, reference = self.root / "target.JPG", self.root / "reference.png"
        target.write_bytes(b"target")
        reference.write_bytes(b"reference")
        for name in ENTRIES[1:]:
            query = self.modules[name].query_vision_compare if name == "run_multimodal_pipeline" else self.modules[name].query_vlm_compare
            responses.append('prefix {"is_same_character":true,"confidence":0.9} suffix')
            self.assertEqual(query(target, reference, url, "fixture-key", "vision-model"), {"is_same_character": True, "confidence": 0.9})
            path, authorization, body = requests_seen[-1]
            self.assertEqual((path, authorization), ("/v1/chat/completions", "Bearer fixture-key"))
            self.assertEqual(body["model"], "vision-model")
            self.assertEqual(body["messages"][0]["content"][1:], [
                {"type": "image_url", "image_url": {"url": "data:image/jpeg;base64,dGFyZ2V0"}},
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,cmVmZXJlbmNl"}},
            ])
        self.assertEqual(responses, [])
        self.assertEqual(len(requests_seen), 10)


if __name__ == "__main__":
    unittest.main()
