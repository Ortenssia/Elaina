import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const webRoot = fileURLToPath(new URL("..", import.meta.url));
const repoRoot = fileURLToPath(new URL("../..", import.meta.url));

const run = (command, args, cwd) => {
  console.log(`\n> ${command} ${args.join(" ")}`);
  const rustTest = command === "cargo" && args[0] === "test";
  const result = spawnSync(command, args, {
    cwd,
    encoding: "utf8",
    stdio: rustTest ? ["ignore", "pipe", "pipe"] : "inherit",
  });
  if (rustTest) {
    process.stdout.write(result.stdout ?? "");
    process.stderr.write(result.stderr ?? "");
  }
  if (result.status !== 0) {
    process.exit(result.status ?? 1);
  }
  if (rustTest && !/test result: ok\. [1-9]\d* passed;/.test(result.stdout ?? "")) {
    throw new Error(`Rust regression filter executed no passing case: ${args.at(-1)}`);
  }
};

const rustBehaviorTests = [
  "ambiguous_gpt_sovits_default_is_rejected_before_dispatch",
  "cancelled_speech_emits_exactly_one_terminal_event",
  "dialogue_interrupt_records_relationship_once_and_creates_one_cue",
  "non_social_interruptions_have_zero_relationship_impact",
  "target_language_validation_table",
  "japanese_dominant_text_allows_bounded_latin_terms",
  "latin_heavy_japanese_candidate_still_requires_rewrite",
  "rewritten_text_is_skipped_after_second_validation_failure",
  "standalone_synthesis_preflight_uses_shared_language_validator",
  "concurrent_weight_pairs_are_serialized_per_endpoint",
  "cancelled_cache_publication_never_exposes_final_or_temporary_file",
  "successful_cache_publication_atomically_exposes_complete_file",
  "legacy_tts_mode_is_ignored_and_not_written_back",
  "style_bert_maps_product_voice_details_to_request_values",
  "style_bert_request_values_use_safe_defaults_and_clamps",
  "legacy_emotion_decoration_false_resolves_to_restrained",
  "explicit_emotion_decoration_style_overrides_legacy_boolean",
  "prompt_injects_restrained_emotion_decoration_contract",
  "prompt_injects_natural_emotion_decoration_contract",
  "prompt_injects_lively_emotion_decoration_contract",
  "test_round_trip_preserves_fields",
];

for (const testName of rustBehaviorTests) {
  run("cargo", ["test", "-p", "elaina-core", "--lib", testName], repoRoot);
}
run("node", ["scripts/check-speech-playback-lifecycle.mjs"], webRoot);

const appearanceSettings = readFileSync(
  fileURLToPath(new URL("../src/UI/Settings/SettingsTabAppearance.tsx", import.meta.url)),
  "utf8",
);
for (const label of ["节奏灵动度", "声线变化度", "停顿变化度"]) {
  if (!appearanceSettings.includes(label)) {
    throw new Error(`Missing productized Style-Bert voice-detail label: ${label}`);
  }
}
for (const internalName of ["SDP Ratio", "Noise_W"]) {
  if (appearanceSettings.includes(internalName)) {
    throw new Error(`Settings UI exposes model-internal parameter name: ${internalName}`);
  }
}

const generalSettings = readFileSync(
  fileURLToPath(new URL("../src/UI/Settings/SettingsTabGeneral.tsx", import.meta.url)),
  "utf8",
);
const emotionSettings = readFileSync(
  fileURLToPath(new URL("../src/UI/Settings/SettingsTabLumosHub.tsx", import.meta.url)),
  "utf8",
);
const emotionOptions = readFileSync(
  fileURLToPath(new URL("../src/Service/tts.ts", import.meta.url)),
  "utf8",
);
if (!emotionSettings.includes("EMOTION_DECORATION_STYLE_OPTIONS.map")) {
  throw new Error("Emotion style options are not connected to the settings selector");
}
for (const label of ["情绪表达风格", "克制", "自然", "活泼"]) {
  if (!(emotionSettings + emotionOptions).includes(label)) {
    throw new Error(`Missing emotion-decoration product label: ${label}`);
  }
}
if ((generalSettings + emotionSettings).includes("允许颜文字/Emoji/情绪词显示")) {
  throw new Error("Legacy display-only emotion-decoration toggle is still exposed");
}

const dialogueDisplay = readFileSync(
  fileURLToPath(new URL("../src/Service/dialogue.ts", import.meta.url)),
  "utf8",
);
if (!dialogueDisplay.includes('normalizeEmotionDecorationStyle(emotionDecorationStyle) === "restrained"')) {
  throw new Error("Restrained emotion style is not connected to display sanitization");
}
if (dialogueDisplay.includes("if (!emotionDecoration)")) {
  throw new Error("Legacy boolean-only emotion display branch is still active");
}

console.log("\nTTS behavioral regression matrix passed.");
