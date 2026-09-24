"""Background-only launcher fixtures; never start a real app or voice model."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

REPOSITORY = Path(__file__).resolve().parents[2]


class RetiredBuildTests(unittest.TestCase):
    def test_retired_workshop_reports_actionable_failure(self):
        result = subprocess.run([sys.executable, str(REPOSITORY / "build.py")],
                                capture_output=True, text=True, check=False)
        self.assertEqual(result.returncode, 2)
        self.assertIn("cargo build -p elaina-tauri", result.stderr)
        self.assertIn("npm --prefix elaina-rs/Web run build", result.stderr)


@unittest.skipUnless(os.name == "posix" and shutil.which("bash"), "Unix launcher fixtures")
class ShellLauncherTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="elaina-launch-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name) / "project with spaces"
        self.workspace = self.root / "elaina-rs"
        self.workspace.mkdir(parents=True)
        (self.root / "Characters/Elaina").mkdir(parents=True)
        (self.root / "Config").mkdir()
        (self.root / ".env").write_text("ELAINA_DATABASE_URL=postgresql://fixture\n")
        self.script = self.workspace / "start_elaina.sh"
        shutil.copyfile(REPOSITORY / "elaina-rs/start_elaina.sh", self.script)
        self.binary = self.workspace / "target/debug/elaina-tauri"
        self.binary.parent.mkdir(parents=True)
        self.binary.write_text('#!/bin/bash\nprintf "ROOT=%s\\nPWD=%s\\nPORT=%s\\n" "$ELAINA_ROOT" "$PWD" "$ELAINA_MOBILE_HTTP_PORT"\nprintf "ARG=<%s>\\n" "$@"\n')
        self.binary.chmod(0o755)
        self.environment = {key: value for key, value in os.environ.items() if not key.startswith("ELAINA_")}

    def run_launcher(self, *args):
        return subprocess.run(["bash", str(self.script), *args], cwd=self.temporary.name,
                              env=self.environment, capture_output=True, text=True,
                              timeout=10, check=False)

    def test_foreign_cwd_spaces_default_port_and_argument_forwarding(self):
        result = self.run_launcher("--debug-log", "argument with spaces")
        self.assertEqual(result.returncode, 0, result.stderr)
        for expected in [f"ROOT={self.root}", f"PWD={self.root}", "PORT=11451", "ARG=<argument with spaces>"]:
            self.assertIn(expected, result.stdout)

    def test_social_environment_is_loaded_from_workspace_and_port_exported(self):
        directory = self.workspace / "social-connector"
        directory.mkdir()
        (directory / ".env").write_bytes(b'ELAINA_RUNTIME_URL="http://127.0.0.1:12451/api"\r\nELAINA_MOBILE_AUTH_TOKEN=fixture\r\n')
        result = self.run_launcher()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("PORT=12451", result.stdout)

    def test_check_mode_is_non_mutating_and_reports_missing_configuration(self):
        self.assertEqual(self.run_launcher("--check").returncode, 0)
        (self.root / ".env").unlink()
        result = self.run_launcher("--check")
        self.assertEqual(result.returncode, 2)
        self.assertIn("ELAINA_DATABASE_URL", result.stderr)
        self.assertFalse((self.root / "Config/setting.yaml").exists())

    def test_gpt_sovits_interpreter_uses_the_project_root(self):
        engine = self.root / "Voice/Engines/GPT-SoVITS"
        engine.mkdir(parents=True)
        interpreter = self.root / ".conda/envs/GPTSoVITS/bin/python"
        interpreter.parent.mkdir(parents=True)
        interpreter.write_text('#!/bin/bash\nprintf "VOICE_PWD=%s\\nVOICE_ARG=<%s>\\n" "$PWD" "$*" > "$ELAINA_ROOT/voice-fixture.txt"\n')
        interpreter.chmod(0o755)
        result = self.run_launcher("--tts", "gpt-sovits-v4", "--debug-log")
        self.assertEqual(result.returncode, 0, result.stderr)
        # The fixture interpreter exits without creating a server or loading weights.
        self.assertIn("ARG=<--debug-log>", result.stdout)
        invocation = (self.root / "voice-fixture.txt").read_text()
        self.assertIn(f"VOICE_PWD={engine}", invocation)
        self.assertIn("api_v2.py -p 9881", invocation)
        self.assertNotIn("Conda Python env", result.stdout)
        self.assertNotIn("No such file", result.stderr)

    def test_missing_tts_argument_and_native_binary_are_actionable(self):
        self.assertEqual(self.run_launcher("--tts").returncode, 2)
        self.binary.unlink()
        result = self.run_launcher("--check")
        self.assertEqual(result.returncode, 2)
        self.assertIn("Native client missing", result.stderr)


if __name__ == "__main__":
    unittest.main()
