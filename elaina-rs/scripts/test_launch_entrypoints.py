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
        result = self.run_launcher("--tts", "gpt-sovits-v5turbo", "--debug-log")
        self.assertEqual(result.returncode, 0, result.stderr)
        # The fixture interpreter exits without creating a server or loading weights.
        self.assertIn("ARG=<--debug-log>", result.stdout)
        invocation = (self.root / "voice-fixture.txt").read_text()
        self.assertIn(f"VOICE_PWD={engine}", invocation)
        self.assertIn("api_v2.py -p 9881", invocation)
        self.assertIn("tts_infer_v5turbo.yaml", invocation)
        self.assertNotIn("Conda Python env", result.stdout)
        self.assertNotIn("No such file", result.stderr)

    def test_missing_tts_argument_and_native_binary_are_actionable(self):
        self.assertEqual(self.run_launcher("--tts").returncode, 2)
        self.binary.unlink()
        result = self.run_launcher("--check")
        self.assertEqual(result.returncode, 2)
        self.assertIn("Native client missing", result.stderr)


PWSH = shutil.which("pwsh") or shutil.which("powershell")


@unittest.skipUnless(PWSH and os.name == "posix" and Path("/bin/sleep").exists(),
                     "PowerShell deploy fixtures (POSIX process model)")
class DeployDebugTests(unittest.TestCase):
    """deploy-debug.ps1 against fake cargo/npm; never builds or opens Elaina."""

    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="elaina-deploy-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name) / "project with spaces"
        self.workspace = self.root / "elaina-rs"
        (self.workspace / "scripts").mkdir(parents=True)
        shutil.copyfile(REPOSITORY / "elaina-rs/scripts/deploy-debug.ps1",
                        self.workspace / "scripts/deploy-debug.ps1")
        self.web = self.workspace / "Web"
        (self.web / "src").mkdir(parents=True)
        (self.web / "node_modules").mkdir()
        (self.web / "dist").mkdir()
        (self.web / "dist/index.html").write_text("old bundle")
        self.log = self.root / "tools.log"
        tools = self.root / "tools"
        tools.mkdir()
        self.npm = tools / "npm"
        self.npm.write_text('#!/bin/bash\necho "npm $*" >> "$TOOL_LOG"\n'
                            '[ "$NPM_FAIL" = 1 ] && exit 3\n'
                            'touch "$2/dist/index.html"\n')
        self.cargo = tools / "cargo"
        # A distinct runnable binary per build: /bin/sleep plus a unique tail.
        self.cargo.write_text('#!/bin/bash\necho "cargo $* in $PWD" >> "$TOOL_LOG"\n'
                              '[ "$CARGO_FAIL" = 1 ] && exit 4\n'
                              'mkdir -p target/debug && cp /bin/sleep target/debug/elaina-tauri\n'
                              'date +%s%N >> target/debug/elaina-tauri\n')
        for tool in (self.npm, self.cargo):
            tool.chmod(0o755)
        self.deployed = self.root / "Startup/elaina-tauri-debug"
        self.environment = {**{k: v for k, v in os.environ.items() if not k.startswith("ELAINA_")},
                            "ELAINA_CARGO": str(self.cargo), "ELAINA_NPM": str(self.npm),
                            "TOOL_LOG": str(self.log)}
        self.processes = []
        self.addCleanup(self.stop_processes)

    def stop_processes(self):
        subprocess.run(["pkill", "-f", str(self.deployed)], check=False)
        for process in self.processes:
            process.kill()
            process.wait()

    def touch_source(self, newer=True):
        """Make the sources older or newer than the bundle, both in the past."""
        import time
        source = self.web / "src/App.tsx"
        source.write_text("export {};\n")
        now = time.time()
        source_time, bundle_time = (now - 60, now - 120) if newer else (now - 120, now - 60)
        for path in (source, self.web / "src"):
            os.utime(path, (source_time, source_time))
        os.utime(self.web / "dist/index.html", (bundle_time, bundle_time))

    def deploy(self, *args, **extra):
        """Run the script; output goes to files so a relaunched client cannot hold pipes open."""
        self.log.write_text("")
        output = Path(self.temporary.name) / "deploy.out"
        with open(output, "w") as sink:
            code = subprocess.run([PWSH, "-NoProfile", "-File", str(self.workspace / "scripts/deploy-debug.ps1"),
                                   *(args if "-NoSync" in args else ("-Sync", *args))],
                                  cwd=self.temporary.name, env={**self.environment, **extra},
                                  stdout=sink, stderr=subprocess.STDOUT, timeout=90, check=False).returncode
        return subprocess.CompletedProcess(args, code, output.read_text(), "")

    def test_stale_frontend_is_built_then_binary_is_deployed_and_verified(self):
        self.touch_source(newer=True)
        result = self.deploy()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        calls = self.log.read_text()
        self.assertIn("npm --prefix", calls)
        self.assertIn("run build", calls)
        self.assertIn(f"cargo build -p elaina-tauri in {self.workspace}", calls)
        self.assertEqual(self.deployed.read_bytes(),
                         (self.workspace / "target/debug/elaina-tauri").read_bytes())
        self.assertIn("SHA-256 verified", result.stdout)
        self.assertFalse(Path(f"{self.deployed}.new").exists())

        # Unchanged sources: no npm build; the next build replaces and backs up.
        again = self.deploy()
        self.assertEqual(again.returncode, 0, again.stdout + again.stderr)
        self.assertNotIn("run build", self.log.read_text())
        self.assertTrue((self.root / "Startup/elaina-tauri-debug.previous").exists())

    def test_running_copy_is_stopped_replaced_and_relaunched_with_its_arguments(self):
        self.touch_source(newer=False)
        self.assertEqual(self.deploy().returncode, 0)
        old = subprocess.Popen([str(self.deployed), "300"], cwd=self.root)
        self.processes.append(old)
        result = self.deploy()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIsNotNone(old.poll(), "old client must be stopped before replacement")
        self.assertIn("Relaunched", result.stdout)
        relaunched = subprocess.run(["pgrep", "-f", f"^{self.deployed} 300$"],
                                    capture_output=True, text=True, check=False)
        self.assertEqual(relaunched.returncode, 0, "new build must run with the original arguments")

        no_restart = self.deploy("-NoRestart")
        self.assertEqual(no_restart.returncode, 0, no_restart.stdout + no_restart.stderr)
        self.assertIn("Not restarting", no_restart.stdout)
        self.assertNotEqual(subprocess.run(["pgrep", "-f", str(self.deployed)],
                                           check=False, capture_output=True).returncode, 0)

    def test_build_failure_and_stale_bundle_leave_startup_untouched(self):
        self.touch_source(newer=False)
        self.assertEqual(self.deploy().returncode, 0)
        before = self.deployed.read_bytes()
        failed = self.deploy(CARGO_FAIL="1")
        self.assertEqual(failed.returncode, 1)
        self.assertIn("cargo build failed", failed.stdout)
        self.assertEqual(self.deployed.read_bytes(), before)

        self.touch_source(newer=True)
        stale = self.deploy("-SkipWeb")
        self.assertEqual(stale.returncode, 1)
        self.assertIn("stale UI", stale.stdout)
        self.assertEqual(self.deployed.read_bytes(), before)

        broken = self.deploy(NPM_FAIL="1")
        self.assertEqual(broken.returncode, 1)
        self.assertIn("Frontend build failed", broken.stdout)
        self.assertNotIn("cargo", self.log.read_text())

    def test_non_windows_default_builds_without_touching_startup(self):
        self.touch_source(newer=False)
        result = subprocess.run([PWSH, "-NoProfile", "-File", str(self.workspace / "scripts/deploy-debug.ps1")],
                                env=self.environment, capture_output=True, text=True, timeout=90, check=False,
                                cwd=self.temporary.name)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("Startup sync skipped", result.stdout)
        self.assertFalse(self.deployed.exists())


if __name__ == "__main__":
    unittest.main()
