import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const workspaceRoot = fileURLToPath(new URL("../../..", import.meta.url));
const rustRoot = join(workspaceRoot, "elaina-rs");
const read = (...parts) => readFileSync(join(workspaceRoot, ...parts), "utf8");

const activeFiles = [
  ["elaina-rs", "crates", "core", "src", "infra", "loader", "config.rs"],
  ["elaina-rs", "crates", "core", "src", "infra", "loader", "defaults", "setting.yaml"],
  ["elaina-rs", "crates", "core", "src", "service", "speech", "asr.rs"],
  ["elaina-rs", "crates", "core", "src", "service", "speech", "tts.rs"],
  ["elaina-rs", "crates", "core", "src", "infra", "providers", "local_tts", "assets.rs"],
  ["elaina-rs", "crates", "core", "src", "infra", "providers", "local_tts", "identity.rs"],
  ["elaina-rs", "crates", "core", "src", "infra", "providers", "local_tts", "text.rs"],
  ["elaina-rs", "crates", "core", "src", "infra", "providers", "local_tts", "style_bert.rs"],
  ["elaina-rs", "crates", "core", "src", "infra", "providers", "local_tts", "gpt_sovits.rs"],
  ["elaina-rs", "crates", "core", "src", "infra", "providers", "local_tts", "connection.rs"],
  ["elaina-rs", "crates", "core", "src", "infra", "providers", "local_tts", "service.rs"],
  ["elaina-rs", "Web", "src", "Service", "settings", "modelSettings.ts"],
  ["elaina-rs", "Web", "src", "Service", "tts.ts"],
  [".env.example"],
  ["README.md"],
  ["MANUAL.zh-CN.md"],
];

for (const parts of activeFiles) {
  const contents = read(...parts);
  if (/speechapi/i.test(contents)) {
    throw new Error(`obsolete SpeechAPI reference remains in ${parts.join("/")}`);
  }
}

if (existsSync(join(workspaceRoot, "Tool", "character"))) {
  throw new Error("retired Python character runtime must not be restored");
}

const modelSettings = read(
  "elaina-rs",
  "Web",
  "src",
  "Service",
  "settings",
  "modelSettings.ts",
);
if (modelSettings.includes("MODEL_PRESET_ALIASES") || modelSettings.includes("seedProviderPresets(")) {
  throw new Error("Settings must discover cloud models from the configured endpoint, never from provider-name presets");
}
if (!modelSettings.includes("isVisionCapableModel") || !modelSettings.includes("isAsrCapableModel")) {
  throw new Error("vision and ASR model routes must use capability-specific predicates");
}
if (
  !modelSettings.includes("capability.vision_analysis") ||
  !modelSettings.includes("capability.speech_recognition")
) {
  throw new Error("vision and ASR routes must bind to canonical capability ids");
}
if (!modelSettings.includes("CAPABILITY_BY_ROUTE")) {
  throw new Error("vision and ASR routes must declare the capability required per route");
}

// Capability classification is backend-owned: the UI must not re-derive it from
// hard-coded model-name prefixes, and the catalog must keep the rule table.
const modelCatalog = read(
  "elaina-rs",
  "crates",
  "core",
  "src",
  "infra",
  "providers",
  "model_catalog.rs",
);
for (const marker of ["CAPABILITY_RULES", "capability.vision_analysis", "capability.speech_recognition"]) {
  if (!modelCatalog.includes(marker)) {
    throw new Error(`model catalog must own capability classification (missing ${marker})`);
  }
}
if (/isVisionCapableModel\s*=\s*\(model: string\)/.test(modelSettings)) {
  throw new Error("vision capability must not be inferred from raw model-name prefixes in the UI");
}

const configLoader = read("elaina-rs", "crates", "core", "src", "infra", "loader", "config.rs");
if (!configLoader.includes('include_str!("defaults/setting.yaml")')) {
  throw new Error("settings loader must use the reviewed default settings document");
}
const embeddedConfig = read("elaina-rs", "crates", "core", "src", "infra", "loader", "defaults", "setting.yaml");
if (
  !/vision_primary:[\s\S]*?provider:\s*MultimodelAPI[\s\S]*?model:\s*qwen3\.7-max-2026-06-08/.test(
    embeddedConfig,
  ) ||
  !/asr_primary:[\s\S]*?provider:\s*MultimodelAPI[\s\S]*?model:\s*qwen3-asr-flash/.test(
    embeddedConfig,
  )
) {
  throw new Error("embedded routes must use the unified MultimodelAPI vision/ASR configuration");
}

const activeConfigPath = join(workspaceRoot, "Config", "setting.yaml");
if (existsSync(activeConfigPath)) {
  const activeConfig = readFileSync(activeConfigPath, "utf8");
  if (/speechapi/i.test(activeConfig)) {
    throw new Error("active Config/setting.yaml still contains SpeechAPI");
  }
}

if (!existsSync(join(rustRoot, "Web", "src", "Service", "managedWindows.ts"))) {
  throw new Error("managed window registry is missing");
}

console.log("media provider routing checks passed");
