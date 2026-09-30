import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const webRoot = fileURLToPath(new URL("..", import.meta.url));
const repoRoot = join(webRoot, "..");
const read = (...parts) => readFileSync(join(repoRoot, ...parts), "utf8");

const files = {
  packageJson: read("Web", "package.json"),
  frameworkDoc: read("Docs", "archive", "V3_TRANSITION_FRAMEWORK.md"),
  evidenceDoc: read("Docs", "archive", "V3_RELEASE_EVIDENCE.md"),
  statusDoc: read("Docs", "OBJECT_ARCHITECTURE_STATUS.md"),
  commandBus: read("Web", "src", "Service", "commandBus.ts"),
  runtimeSettings: read("crates", "core", "src", "runtime", "settings", "read.rs"),
  runtimeRelease: read("crates", "core", "src", "runtime", "settings", "release.rs"),
  runtimeGate: read("crates", "core", "src", "runtime", "readiness_gate.rs"),
  releaseGate: read("crates", "core", "src", "ops", "release_gate.rs"),
  proactiveOs: read("crates", "core", "src", "service", "proactive_os.rs"),
  diagnostics: read("crates", "core", "src", "ops", "diagnostics.rs"),
  browserDesign: read("Docs", "reference", "ELAINA_BROWSER_DESIGN.md"),
  webSearch: read("crates", "core", "src", "service", "agent", "web_search.rs"),
  worldArtifacts: read("crates", "core", "src", "service", "agent", "world_artifacts.rs"),
  agentCapabilities: read("crates", "core", "src", "service", "agent", "capabilities.rs"),
  taskService: read("crates", "core", "src", "domain", "task.rs"),
  windowManager: read("crates", "tauri", "src", "window_manager.rs"),
  readme: read("README.md"),
  roadmapDoc: read("Docs", "archive", "V4_ROADMAP.md"),
  v5RoadmapDoc: read("Docs", "archive", "V5_ROADMAP.md"),
  v6RoadmapDoc: read("Docs", "programs", "V6_ROADMAP.md"),
  v3Release: read("crates", "core", "src", "ops", "v3_release.rs"),
  v4Release: read("crates", "core", "src", "ops", "v4_release.rs"),
  v4Smoke: read("crates", "core", "src", "bin", "v4_release_smoke.rs"),
  lumosRelease: read("crates", "core", "src", "ops", "lumos_release.rs"),
  lumosSmoke: read("crates", "core", "src", "bin", "lumos_release_smoke.rs"),
  lumosAcceptance: read("crates", "core", "src", "ops", "lumos_acceptance.rs"),
  lumosAcceptanceSmoke: read("crates", "core", "src", "bin", "lumos_acceptance_smoke.rs"),
  semanticEvents: read("crates", "core", "src", "interface", "semantic_events.rs"),
  scheduler: read("crates", "core", "src", "infra", "scheduler.rs"),
  supervisor: read("crates", "core", "src", "infra", "supervisor", "mod.rs"),
  tauriLib: read("crates", "tauri", "src", "lib.rs"),
  tauriProtocol: read("crates", "tauri", "src", "commands", "protocol.rs"),
  dialogueService: read("crates", "core", "src", "service", "dialogue", "service.rs"),
  lumosEngine: read("crates", "core", "src", "engine", "life", "mod.rs"),
  lifeIntent: read("crates", "core", "src", "domain", "life", "intent.rs"),
  relationship: read("crates", "core", "src", "domain", "life", "relationship.rs"),
  timeAwareness: read("crates", "core", "src", "domain", "life", "time_awareness.rs"),
  internalMonologue: read("crates", "core", "src", "domain", "life", "internal_monologue.rs"),
  promptBuilder: read("crates", "core", "src", "service", "dialogue", "prompt_builder.rs"),
  runtimeScheduler: read("crates", "core", "src", "runtime", "scheduler_bridge.rs"),
  settingsLumos: read("Web", "src", "UI", "Settings", "SettingsTabLumos.tsx"),
  lifeSettings: read("crates", "core", "src", "runtime", "settings", "life.rs"),
  narrativeDomain: read("crates", "core", "src", "domain", "life", "narrative.rs"),
  environmentDomain: read("crates", "core", "src", "domain", "life", "environment.rs"),
  ttsRegressionMatrix: read("Web", "scripts", "check-tts-regression-matrix.mjs"),
  ttsProviderSmoke: read("crates", "core", "src", "bin", "tts_provider_smoke.rs"),
};
// Combined runtime surface �?was runtime.rs before v3.2 modularization
files.runtime = files.runtimeSettings + files.runtimeRelease + files.runtimeGate;

const violations = [];
const legacySpeechModeKey = ["tts_speech_", "mode"].join("");

const operationalFiles = [];
const collectOperationalFiles = (directory) => {
  for (const entry of readdirSync(directory)) {
    const path = join(directory, entry);
    if (statSync(path).isDirectory()) {
      collectOperationalFiles(path);
    } else if (/\.(rs|ts|tsx|js|mjs|py|yaml|yml|json)$/.test(entry)) {
      operationalFiles.push(path);
    }
  }
};
for (const directory of ["Web/src", "Web/scripts", "crates", "scripts"]) {
  collectOperationalFiles(join(repoRoot, directory));
}
for (const entry of readdirSync(repoRoot)) {
  const path = join(repoRoot, entry);
  if (statSync(path).isFile() && /\.(js|mjs|py|yaml|yml|json)$/.test(entry)) {
    operationalFiles.push(path);
  }
}

for (const path of operationalFiles) {
  if (readFileSync(path, "utf8").includes(legacySpeechModeKey)) {
    violations.push(
      `TTS pipeline: remove legacy ${legacySpeechModeKey} from operational file ${relative(repoRoot, path)}`,
    );
  }
}

const hasAgentCapability = (marker) =>
  files.agentCapabilities.includes(`capability.${marker}`) ||
  files.agentCapabilities.includes(`"${marker}"`);

for (const stage of ["turn_1", "turn_2", "turn_3", "turn_4"]) {
  if (!files.frameworkDoc.includes(stage) || !files.releaseGate.includes(stage)) {
    violations.push(`v3 transition framework must define ${stage} in docs and runtime gate`);
  }
}

for (const command of ["window_open", "window_close"]) {
  if (!files.commandBus.includes(`"${command}"`) || !files.runtime.includes(`"${command}"`)) {
    violations.push(`${command} must be present in frontend and runtime protocol surfaces`);
  }
}

for (const scope of ["readiness_gate", "v3_transition_framework", "proactive_os", "diagnostics_bundle", "v3_release_gate"]) {
  if (!files.releaseGate.includes(scope) || !files.runtime.includes(scope)) {
    violations.push(`${scope} must be exposed by the runtime and v3 release gate`);
  }
}

for (const scope of ["v4_release_gate", "write_v4_release_evidence"]) {
  if (!files.runtime.includes(scope)) {
    violations.push(`${scope} must be exposed by the runtime as the v4 platform gate surface`);
  }
}

for (const mode of ["focus", "quiet", "companion", "maintenance"]) {
  if (!files.proactiveOs.includes(mode)) {
    violations.push(`proactive OS must define ${mode} mode`);
  }
}

if (!files.proactiveOs.includes("proactive_policy_allows_auto_execute")) {
  violations.push("proactive OS must expose a scheduler auto-execute policy");
}

for (const marker of ["DiagnosticsBundle", "BackupRestorePlan", "write_diagnostics_bundle"]) {
  if (!files.diagnostics.includes(marker) && !files.runtime.includes(marker)) {
    violations.push(`diagnostics gate must include ${marker}`);
  }
}

if (!files.scheduler.includes("preserve_corrupt_scheduler_state")) {
  violations.push("scheduler state corruption must preserve a corrupt copy and recover defaults");
}

if (!files.supervisor.includes("max_restart_attempts") || !files.supervisor.includes("restart_limited")) {
  violations.push("supervisor status must report restart limits");
}

for (const marker of ["V3ReleaseGateSnapshot", "InstallerUpdateManifest", "StableBackupRestoreFlow", "write_v3_release_evidence"]) {
  if (!files.v3Release.includes(marker) && !files.runtime.includes(marker)) {
    violations.push(`v3 release gate must include ${marker}`);
  }
}

for (const marker of ["V4ReleaseGateSnapshot", "V4BackendProtocolGate", "write_v4_release_evidence", "object-architecture-v5.8.0"]) {
  if (!files.v4Release.includes(marker) && !files.runtime.includes(marker)) {
    violations.push(`v4 release gate must include ${marker}`);
  }
}

for (const marker of ["memory_os_explainability", "autonomous_approval_center", "distribution_backup_restore_loop", "world_artifact_library"]) {
  if (!files.v4Release.includes(marker)) {
    violations.push(`v4 release gate must close ${marker}`);
  }
}

if (!files.v4Smoke.includes("write_v4_release_evidence") || !files.packageJson.includes('"smoke:v4-release"')) {
  violations.push("v4 release smoke must write v4 release evidence");
}

for (const marker of ["read_web_page", "extract_web_links", "open_elaina_browser", "clear_browser_page_cache"]) {
  if (!hasAgentCapability(marker) || !files.webSearch.includes(marker.replace("open_elaina_browser", "validate_browser_url"))) {
    violations.push(`v4.1 browser foundation must include ${marker}`);
  }
}

for (const marker of ["write_world_artifact", "list_world_artifacts", "read_world_artifact"]) {
  if (!hasAgentCapability(marker) || !files.worldArtifacts.includes(marker)) {
    violations.push(`v4.2 World artifact library must include ${marker}`);
  }
}

for (const marker of ["clip_web_page_to_world", "search_world_artifacts"]) {
  if (!hasAgentCapability(marker) || (!files.worldArtifacts.includes(marker) && !files.webSearch.includes(marker))) {
    violations.push(`v4.3 World capture/retrieval tools must include ${marker}`);
  }
}

for (const marker of ["world_artifact_context", "WorldArtifactReference", "world_artifacts"]) {
  if (!files.taskService.includes(marker) && !files.runtime.includes(marker)) {
    violations.push(`v4.4 action plans must carry World artifact context marker ${marker}`);
  }
}

if (!files.runtime.includes('"world_artifacts"') || !files.worldArtifacts.includes("elaina.world.artifact-context.v1")) {
  violations.push("v4.4 runtime must expose structured World artifact context");
}

for (const marker of ["Characters/Elaina/World/Artifacts", "web_clip", "drawing", "observation", "Memora remains the memory home"]) {
  if (!files.worldArtifacts.includes(marker) && !files.browserDesign.includes(marker) && !files.statusDoc.includes(marker)) {
    violations.push(`v4.2 World artifact boundary must include ${marker}`);
  }
}

for (const marker of [
  "Characters/Elaina/World/Browser/page_cache",
  "Characters/Elaina/World/Browser/elaina_profile",
  "Characters/Elaina/World/TODO.md",
  "Characters/Elaina/World/Runtime/scheduler_state.json",
  "Memora",
]) {
  if (!files.browserDesign.includes(marker)) {
    violations.push(`v4.1 browser/World design doc must include ${marker}`);
  }
}

if (!files.windowManager.includes("browser.elaina") || !files.windowManager.includes("get_elaina_world_dir")) {
  violations.push("browser.elaina must use the World-owned profile directory");
}

for (const marker of ["SemanticEventSchema", "SEMANTIC_EVENT_SCHEMA_VERSION", "semantic_event_surface_is_v4_ready"]) {
  if (!files.semanticEvents.includes(marker)) {
    violations.push(`semantic event surface must include ${marker}`);
  }
}

for (const semanticEvent of ["MessageRawReceived", "ReplyParsed", "WorldInfoInjected", "ActionExtracted", "VoiceTextReady"]) {
  if (!files.semanticEvents.includes(semanticEvent) || !files.v4Release.includes("v4_required_semantic_event_types")) {
    violations.push(`v4 semantic event gate must cover ${semanticEvent}`);
  }
}

if (!files.runtime.includes('"object-architecture-v5.8.0"')) {
  violations.push("readiness gate must report object-architecture-v5.8.0");
}

for (const [label, contents] of [
  ["README", files.readme],
  ["architecture status", files.statusDoc],
  ["V5 release record", files.v5RoadmapDoc],
]) {
  if (!contents.includes("object-architecture-v5.8.0")) {
    violations.push(`${label} must track object-architecture-v5.8.0`);
  }
}

// V4 roadmap is a historical document �?must still record its own version
if (!files.roadmapDoc.includes("object-architecture-v4.4.0")) {
  violations.push("v4 roadmap must track object-architecture-v4.4.0");
}

if (
  !files.readme.includes("cargo test -p elaina-core") ||
  !files.readme.includes("Docs/OBJECT_ARCHITECTURE_STATUS.md#verification-records") ||
  !files.statusDoc.includes("## Verification Records")
) {
  violations.push("release docs must link the maintained test command to dated verification records");
}

if (!files.readme.includes("linux_compatibility") || !files.statusDoc.includes("linux_compatibility")) {
  violations.push("README.md and Docs/OBJECT_ARCHITECTURE_STATUS.md must mention the linux_compatibility phase");
}


if (!files.evidenceDoc.includes("object-architecture-v3.3.0") || !files.evidenceDoc.includes("v3_release_gate")) {
  violations.push("v3 release evidence doc must record the v3 runtime gate");
}

if (!files.packageJson.includes('"check:release-gate"')) {
  violations.push("package.json must expose npm run check:release-gate");
}

if (!files.packageJson.includes("npm run check:release-gate")) {
  violations.push("npm run build must include the release gate check");
}

if (!files.statusDoc.includes("V3_TRANSITION_FRAMEWORK.md")) {
  violations.push("architecture status must link to the v3 transition framework");
}

// V5 Lumos gate
if (!files.runtime.includes('"life_state"') || !files.runtime.includes("lumos")) {
  violations.push("v5.0 runtime must expose life_state scope and lumos field");
}

if (!files.tauriLib.includes("tick_lumos")) {
  violations.push("v5.0 Tauri scheduler loop must tick Lumos");
}

if (!files.dialogueService.includes("self.record_companion_turn(&turn_id, user_prompt)")
  || !files.lumosEngine.includes("record_dialogue_turn")
  || files.tauriProtocol.includes("record_life_dialogue_interaction")) {
  violations.push("Lumos dialogue accounting must precede the reply and avoid transport double charging");
}

if (!files.lumosEngine.includes('"expression"') || !files.lumosEngine.includes('"last_event"')) {
  violations.push("v5.1 life_state must expose expression advice and emotion event trace");
}

if (!files.statusDoc.includes("v5.1.0") || !files.statusDoc.includes("Expression Advice")) {
  violations.push("architecture status must document v5.1 expression and drive maturity");
}

for (const marker of ["InternalMonologue", "MonologueKind", "DEFAULT_MONOLOGUE_CAPACITY", "recent"]) {
  if (!files.internalMonologue.includes(marker)) {
    violations.push(`v5.2 internal monologue module must include ${marker}`);
  }
}

if (!files.runtime.includes('"internal_monologue"') || !files.commandBus.includes("getInternalMonologue")) {
  violations.push("v5.2 must expose settings_read internal_monologue through backend and frontend");
}

if (!files.lumosEngine.includes("internal_monologue_snapshot") || !files.lumosEngine.includes("monologue_for_emotion_event")) {
  violations.push("v5.2 Lumos must generate and snapshot private monologue entries");
}

if (!files.settingsLumos.includes("Internal Monologue") || !files.settingsLumos.includes("Private Thought Stream")) {
  violations.push("v5.2 OS Console must display the read-only Internal Monologue viewer");
}

for (const marker of ["DailyRhythmProfile", "AbsenceLevel", "from_utc_local", "cultural_hint"]) {
  if (!files.timeAwareness.includes(marker)) {
    violations.push(`v5.3 time awareness must include ${marker}`);
  }
}

if (!files.lumosEngine.includes('"rhythm"') || !files.lumosEngine.includes("rhythm_weighted_dominant_need")) {
  violations.push("v5.3 Lumos must expose rhythm and use rhythm-weighted need priority");
}

if (!files.promptBuilder.includes("build_dialogue_prompt_with_time_context") || !files.promptBuilder.includes("当前时间感知")) {
  violations.push("v5.3 prompt builder must inject public time context");
}

if (!files.runtimeScheduler.includes("idle_greeting_context") || !files.runtimeScheduler.includes("时间节律")) {
  violations.push("v5.3 idle greeting must adapt to rhythm and absence context");
}

if (!files.commandBus.includes("days_since_last_interaction") || !files.settingsLumos.includes("Local Hour")) {
  violations.push("v5.3 frontend must expose rhythm and absence context in OS Console");
}

for (const marker of ["RelationshipModel", "RelationshipPhase", "RelationshipMilestoneKind", "SevenDayStreak", "FirstLongConversation"]) {
  if (!files.relationship.includes(marker)) {
    violations.push(`v5.4 relationship engine must include ${marker}`);
  }
}

if (!files.lumosEngine.includes("relationship_snapshot") || !files.lumosEngine.includes("push_relationship_milestones")) {
  violations.push("v5.4 Lumos must expose relationship snapshots and milestone monologues");
}

if (!files.runtime.includes("relationship_model") || !files.runtime.includes("life_state.relationship")) {
  violations.push("v5.4 readiness gate must include relationship_model check");
}

if (!files.commandBus.includes("RelationshipBehaviorProfile") || !files.settingsLumos.includes("Relationship OS")) {
  violations.push("v5.4 frontend must surface relationship state in OS Console");
}

if (!files.statusDoc.includes("v5.4 Relationship Evolution Engine") || !files.statusDoc.includes("close_friend")) {
  violations.push("architecture status must document v5.4 relationship phases and thresholds");
}

for (const marker of ["LifeIntent", "LifeIntentKind", "LifeIntentState", "evaluate_life_intents", "LifeIntentStatus"]) {
  if (!files.lifeIntent.includes(marker)) {
    violations.push(`v5.5 LifeIntent engine must include ${marker}`);
  }
}

for (const marker of ["Greet", "AskQuestion", "ShareThought", "SuggestActivity", "CheckOnUser", "ExploreInterest", "Rest"]) {
  if (!files.lifeIntent.includes(marker)) {
    violations.push(`v5.5 intent kinds must include ${marker}`);
  }
}

if (!files.runtime.includes('"life_intents"') || !files.runtime.includes("life_intents")) {
  violations.push("v5.5 runtime must expose settings_read life_intents and readiness gate check");
}

if (!files.runtimeScheduler.includes("enqueue_life_intents") || !files.runtimeScheduler.includes("runtime.life_intent")) {
  violations.push("v5.5 runtime must bridge LifeIntent into task/action queues");
}

if (!files.commandBus.includes("LifeIntentSnapshot") || !files.settingsLumos.includes("Life Intents")) {
  violations.push("v5.5 frontend must surface Life Intents in OS Console");
}

if (!files.statusDoc.includes("v5.5 Autonomous Intention Engine") || !files.statusDoc.includes("Focus/Quiet")) {
  violations.push("architecture status must document v5.5 autonomous intent policy");
}

// V5.6 Life Narrative & Self-Reflection gate
for (const marker of ["GrowthMarker", "LifeNarrativeState", "last_diary_date", "reflection_summary"]) {
  if (!files.narrativeDomain.includes(marker) && !files.v5RoadmapDoc.includes(marker)) {
    violations.push(`v5.6 narrative types must include ${marker}`);
  }
}

if (!files.lifeSettings.includes('"life_narrative"') || !files.commandBus.includes("getLifeNarrative")) {
  violations.push("v5.6 must expose settings_read life_narrative through backend and frontend");
}

if (!files.settingsLumos.includes("Life Story") || !files.settingsLumos.includes("Diary Timeline")) {
  violations.push("v5.6 OS Console must display the Life Story timeline and Diary Timeline");
}

const V5_ROADMAP = read("Docs", "archive", "V5_ROADMAP.md");
if (!V5_ROADMAP.includes("Lumos") || !V5_ROADMAP.includes("object-architecture-v5.8.0")) {
  violations.push("archived V5 release record must define Lumos and the v5.8.0 target");
}

if (!files.readme.includes("Docs/archive/V5_ROADMAP.md")) {
  violations.push("README must link to the archived V5 release record");
}

for (const marker of [
  "V6 Stardust",
  "V6.0 Activity Runtime Foundation",
  "V6.1 Authoritative Werewolf Cartridge",
  "V6.2 Authoritative TRPG And Content Runtime",
  "V6.3 Durable Conversation And Multi-Participant Rooms",
  "V6.4 Agent-Capable Conversation And Activity Ecosystem",
  "V6.5 Stardust Release Candidate",
  "dialogue_history",
  "roomMessages",
  "elaina_saved_game_session",
  "RevisionId",
  "ActivityInstanceId",
]) {
  if (!files.v6RoadmapDoc.includes(marker)) {
    violations.push(`V6 Stardust roadmap must include ${marker}`);
  }
}

if (!files.readme.includes("Docs/programs/V6_ROADMAP.md") || !files.statusDoc.includes("V6_ROADMAP.md")) {
  violations.push("README and architecture status must identify V6 Stardust as the active product route");
}

// V5.7 Environmental Awareness checks
for (const marker of ["UserPresence", "ActivityPatterns", "EnvironmentState", "permission_granted"]) {
  if (!files.environmentDomain.includes(marker)) {
    violations.push(`v5.7 environment domain must define ${marker}`);
  }
}

if (!files.runtime.includes('"environment_awareness"') || !files.commandBus.includes("getEnvironmentAwareness")) {
  violations.push("v5.7 must expose settings_read environment_awareness through backend and frontend");
}

if (!files.settingsLumos.includes("Environmental OS") || !files.settingsLumos.includes("Hourly Active Routine")) {
  violations.push("v5.7 OS Console must display the Environmental OS and Hourly Active Routine");
}

// V5.8 Life OS Release Candidate checks
if (!files.lifeSettings.includes("force_life_tick") || !files.lifeSettings.includes("reset_life_state")) {
  violations.push("v5.8 must support force_life_tick and reset_life_state write actions");
}
if (!files.settingsLumos.includes("onForceLifeTick") || !files.settingsLumos.includes("onResetLifeState")) {
  violations.push("v5.8 OS Console must include ForceTick and ResetState UI buttons");
}
for (const marker of [
  "lumos-v5.8-30day-release-evidence",
  "lumos-simulation-v1",
  "build_lumos_release_evidence",
  "migration_recovery_restore",
]) {
  if (!files.lumosRelease.includes(marker)) {
    violations.push(`v5.8 release evidence must include ${marker}`);
  }
}
if (!files.runtime.includes('"lumos_release_manifest"') || !files.runtime.includes("lumos_v5_release_evidence_surface")) {
  violations.push("v5.8 readiness must expose the Lumos release evidence manifest");
}
if (!files.lumosSmoke.includes("write_lumos_release_evidence") || !files.packageJson.includes('"smoke:lumos-release"')) {
  violations.push("v5.8 Lumos smoke must write deterministic release evidence");
}
for (const marker of [
  "lumos-v5.8-protocol-acceptance",
  "force_tick_truthful_and_idempotent",
  "reset_requires_confirmation",
  "restart_persistence",
]) {
  if (!files.lumosAcceptance.includes(marker)) {
    violations.push(`v5.8 protocol acceptance must include ${marker}`);
  }
}
if (!files.lumosAcceptanceSmoke.includes("write_lumos_acceptance_evidence") || !files.packageJson.includes('"smoke:lumos-acceptance"')) {
  violations.push("v5.8 protocol acceptance smoke must write isolated evidence");
}
if (!files.commandBus.includes('confirmation: "RESET_LIFE_STATE"') || !files.lifeSettings.includes("RESET_LIFE_STATE")) {
  violations.push("v5.8 ResetState must require the backend confirmation token");
}

if (!files.packageJson.includes('"check:tts-regression"')) {
  violations.push("TTS pipeline: package.json must expose the behavioral regression matrix");
}
if (!files.packageJson.includes('"smoke:tts-provider"')) {
  violations.push("TTS pipeline: package.json must expose the selected-provider live smoke");
}
for (const behavior of [
  "cancelled_speech_emits_exactly_one_terminal_event",
  "concurrent_weight_pairs_are_serialized_per_endpoint",
  "cancelled_cache_publication_never_exposes_final_or_temporary_file",
  "legacy_tts_mode_is_ignored_and_not_written_back",
]) {
  if (!files.ttsRegressionMatrix.includes(behavior)) {
    violations.push(`TTS pipeline: behavioral regression matrix must execute ${behavior}`);
  }
}
if (!files.ttsProviderSmoke.includes(".tts_service") || !files.ttsProviderSmoke.includes("fallback_used: false")) {
  violations.push("TTS pipeline: selected-provider smoke must dispatch through TtsService without fallback");
}

if (violations.length > 0) {
  console.error("Release gate check failed:");
  for (const violation of violations) {
    console.error(`- ${violation}`);
  }
  process.exit(1);
}

console.log("Release gate check passed.");
