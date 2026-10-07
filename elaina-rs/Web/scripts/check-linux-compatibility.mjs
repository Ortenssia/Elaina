import { readFileSync, existsSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const webRoot = fileURLToPath(new URL("..", import.meta.url));
const repoRoot = join(webRoot, "..");
const read = (...parts) => readFileSync(join(repoRoot, ...parts), "utf8");

const violations = [];

// 1. Verify existence of files
const ttsPreflightPath = join(repoRoot, "crates", "core", "src", "service", "speech", "tts_preflight.rs");
if (!existsSync(ttsPreflightPath)) {
  violations.push("tts_preflight.rs must exist in crates/core/src/service/speech/");
} else {
  const content = read("crates", "core", "src", "service", "speech", "tts_preflight.rs");
  if (!content.includes("pub fn check_tts_engines_preflight()")) {
    violations.push("tts_preflight.rs must implement check_tts_engines_preflight");
  }
}

// 2. Verify platform_compatibility.rs integration
const compatContent = read("crates", "core", "src", "runtime", "settings", "platform_compatibility.rs");
if (!compatContent.includes("check_tts_engines_preflight()")) {
  violations.push("platform_compatibility.rs must invoke check_tts_engines_preflight() on Linux/non-Windows targets");
}

// 3. Verify start_elaina.sh dynamic TTS options
const launchScriptPath = join(repoRoot, "start_elaina.sh");
if (!existsSync(launchScriptPath)) {
  violations.push("start_elaina.sh launch script must exist");
} else {
  const launchContent = read("start_elaina.sh");
  if (!launchContent.includes("ELAINA_DEFAULT_TTS") || !launchContent.includes("--tts")) {
    violations.push("start_elaina.sh must support dynamic default/custom TTS service booting");
  }
}

// 4. Verify coding workers and hub acceptance commands start in their own
// Unix process group, so a whole tree can be stopped.
for (const file of ["process.rs", "platform.rs"]) {
  const content = read("crates", "core", "src", "infra", "hub_worker", file);
  if (!content.includes("process_group(0)")) {
    violations.push(`infra/hub_worker/${file} must configure process_group(0) on Unix targets`);
  }
}

if (violations.length > 0) {
  console.error("Linux compatibility check failed:");
  for (const violation of violations) {
    console.error(`- ${violation}`);
  }
  process.exit(1);
}

console.log("Linux compatibility check passed.");
