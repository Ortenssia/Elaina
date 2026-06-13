import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const webRoot = fileURLToPath(new URL("..", import.meta.url));
const repoRoot = fileURLToPath(new URL("../..", import.meta.url));

const run = (command, args, cwd) => {
  console.log(`\n> ${command} ${args.join(" ")}`);
  const result = spawnSync(command, args, {
    cwd,
    stdio: "inherit",
  });
  if (result.status !== 0) {
    process.exit(result.status ?? 1);
  }
};

const rustBehaviorTests = [
  "ambiguous_gpt_sovits_default_is_rejected_before_dispatch",
  "cancelled_speech_emits_exactly_one_terminal_event",
  "dialogue_interrupt_records_relationship_once_and_creates_one_cue",
  "polite_stop_and_synthesis_replacement_have_zero_relationship_impact",
  "target_language_validation_table",
  "rewritten_text_is_skipped_after_second_validation_failure",
  "standalone_synthesis_preflight_uses_shared_language_validator",
  "concurrent_weight_pairs_are_serialized_per_provider",
  "cancelled_cache_publication_never_exposes_final_or_temporary_file",
  "successful_cache_publication_atomically_exposes_complete_file",
  "legacy_tts_mode_is_ignored_and_not_written_back",
  "style_bert_maps_product_voice_details_to_request_values",
  "style_bert_request_values_use_safe_defaults_and_clamps",
  "test_round_trip_preserves_fields",
];

for (const testName of rustBehaviorTests) {
  run("cargo", ["test", "-p", "elaina-core", testName], repoRoot);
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

console.log("\nTTS behavioral regression matrix passed.");
