// Release gate: the single product version plus static guards for live
// runtime contracts. Phase-specific (V3/V4/V5) evidence markers and
// documentation-content checks were retired in 0.2.0; documentation links are
// checked by scripts/check-doc-links.mjs (npm run check:docs).
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const webRoot = fileURLToPath(new URL("..", import.meta.url));
const repoRoot = join(webRoot, "..");
const read = (...parts) => readFileSync(join(repoRoot, ...parts), "utf8");

const files = {
  cargoWorkspace: read("Cargo.toml"),
  coreCargo: read("crates", "core", "Cargo.toml"),
  tauriCargo: read("crates", "tauri", "Cargo.toml"),
  tauriConfig: read("crates", "tauri", "tauri.conf.json"),
  theaterAndroidCargo: read("crates", "theater-android", "Cargo.toml"),
  theaterAndroidConfig: read("crates", "theater-android", "tauri.conf.json"),
  ttsNativeCargo: read("crates", "tts-native", "Cargo.toml"),
  companionStageCargo: read("crates", "companion-stage", "Cargo.toml"),
  packageJson: read("Web", "package.json"),
  packageLock: read("Web", "package-lock.json"),
  commandBus: read("Web", "src", "Service", "commandBus.ts"),
  commandInterface: read("crates", "core", "src", "interface", "command.rs"),
  runtimeSettings: read("crates", "core", "src", "runtime", "settings", "read.rs"),
  runtimeMod: read("crates", "core", "src", "runtime", "mod.rs"),
  webSearch: read("crates", "core", "src", "service", "agent", "web_search.rs"),
  worldArtifacts: read("crates", "core", "src", "service", "agent", "world_artifacts.rs"),
  agentCapabilities: read("crates", "core", "src", "service", "agent", "capabilities.rs"),
  windowManager: read("crates", "tauri", "src", "window_manager.rs"),
  semanticEvents: read("crates", "core", "src", "interface", "semantic_events.rs"),
  scheduler: read("crates", "core", "src", "infra", "scheduler.rs"),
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
};
// The runtime settings surface is split across these modules.
files.runtime = files.runtimeSettings + files.lifeSettings + files.runtimeMod;

const violations = [];

// --- Product version: the Cargo workspace is the single source -------------

const tomlSection = (text, name) => {
  const lines = text.split(/\r?\n/);
  const start = lines.findIndex((line) => line.trim() === `[${name}]`);
  if (start < 0) return null;
  const body = [];
  for (const line of lines.slice(start + 1)) {
    if (/^\s*\[/.test(line)) break;
    body.push(line);
  }
  return body.join("\n");
};

const workspaceVersion = tomlSection(files.cargoWorkspace, "workspace.package")
  ?.match(/^version\s*=\s*"([^"]+)"\s*$/m)?.[1];
if (!workspaceVersion || !/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/.test(workspaceVersion)) {
  violations.push("Cargo.toml must define the product version as SemVer in [workspace.package]");
}

for (const [label, text] of [
  ["crates/core", files.coreCargo],
  ["crates/tauri", files.tauriCargo],
  ["crates/theater-android", files.theaterAndroidCargo],
  ["crates/tts-native", files.ttsNativeCargo],
  ["crates/companion-stage", files.companionStageCargo],
]) {
  const section = tomlSection(text, "package") ?? "";
  if (!/^version\.workspace\s*=\s*true\s*$/m.test(section) || /^version\s*=\s*"/m.test(section)) {
    violations.push(`${label}/Cargo.toml must inherit the workspace version (version.workspace = true)`);
  }
}

for (const [label, text] of [
  ["crates/tauri/tauri.conf.json", files.tauriConfig],
  ["crates/theater-android/tauri.conf.json", files.theaterAndroidConfig],
]) {
  if ("version" in JSON.parse(text)) {
    violations.push(`${label} must not set a version; Tauri inherits the Cargo package version`);
  }
}

const packageJson = JSON.parse(files.packageJson);
if (packageJson.version !== workspaceVersion) {
  violations.push(`Web/package.json version ${packageJson.version} must equal the workspace version ${workspaceVersion}`);
}

const packageLock = JSON.parse(files.packageLock);
if (packageLock.version !== workspaceVersion || packageLock.packages?.[""]?.version !== workspaceVersion) {
  violations.push("Web/package-lock.json root version entries must equal the workspace version");
}

if (!packageJson.scripts?.["check:release-gate"] || !packageJson.scripts?.build?.includes("npm run check:release-gate")) {
  violations.push("package.json must expose check:release-gate and run it in npm run build");
}

// --- Speech ------------------------------------------------------------------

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
    violations.push(`Speech: remove legacy ${legacySpeechModeKey} from operational file ${relative(repoRoot, path)}`);
  }
}

// --- Runtime, window and operations surfaces ---------------------------------

for (const command of ["window_open", "window_close"]) {
  if (!files.commandBus.includes(`"${command}"`) || !files.commandInterface.includes(`"${command}"`)) {
    violations.push(`Window protocol: ${command} must be present in frontend and runtime command surfaces`);
  }
}

for (const mode of ["focus", "quiet", "companion", "maintenance"]) {
  if (!files.runtimeMod.includes(mode)) {
    violations.push(`Proactive mode must define ${mode} mode`);
  }
}
if (!files.runtimeScheduler.includes("proactive_policy_allows_auto_execute")) {
  violations.push("Scheduler bridge must expose a scheduler auto-execute policy");
}

if (!files.scheduler.includes("preserve_corrupt_scheduler_state")) {
  violations.push("Scheduler state corruption must preserve a corrupt copy and recover defaults");
}

for (const marker of ["SEMANTIC_EVENT_SCHEMA_VERSION", "fn schema_ref", "every_semantic_event_type_has_a_known_schema_id"]) {
  if (!files.semanticEvents.includes(marker)) {
    violations.push(`Semantic event surface must include ${marker}`);
  }
}
for (const semanticEvent of ["MessageRawReceived", "ReplyParsed", "WorldInfoInjected", "ActionExtracted", "VoiceTextReady"]) {
  if (!files.semanticEvents.includes(semanticEvent)) {
    violations.push(`Semantic event surface must define ${semanticEvent}`);
  }
}

// --- Browser and World artifacts ---------------------------------------------

const hasAgentCapability = (marker) =>
  files.agentCapabilities.includes(`capability.${marker}`) ||
  files.agentCapabilities.includes(`"${marker}"`);

for (const marker of ["read_web_page", "extract_web_links", "open_elaina_browser", "clear_browser_page_cache"]) {
  if (!hasAgentCapability(marker) || !files.webSearch.includes(marker.replace("open_elaina_browser", "validate_browser_url"))) {
    violations.push(`Browser tools must include ${marker}`);
  }
}
for (const marker of ["write_world_artifact", "list_world_artifacts", "read_world_artifact"]) {
  if (!hasAgentCapability(marker) || !files.worldArtifacts.includes(marker)) {
    violations.push(`World artifact library must include ${marker}`);
  }
}
for (const marker of ["clip_web_page_to_world", "search_world_artifacts"]) {
  if (!hasAgentCapability(marker) || (!files.worldArtifacts.includes(marker) && !files.webSearch.includes(marker))) {
    violations.push(`World capture and retrieval tools must include ${marker}`);
  }
}
if (!files.runtimeSettings.includes('"world_artifacts"') || !files.worldArtifacts.includes("elaina.world.artifact-context.v1")) {
  violations.push("Runtime must expose structured World artifact context");
}
if (!files.windowManager.includes("browser.elaina") || !files.windowManager.includes("get_elaina_world_dir")) {
  violations.push("browser.elaina must use the World-owned profile directory");
}

// --- Lumos --------------------------------------------------------------------

if (!files.runtime.includes('"life_state"') || !files.runtime.includes("lumos")) {
  violations.push("Lumos: runtime must expose the life_state scope and lumos field");
}
if (!files.tauriLib.includes("tick_lumos")) {
  violations.push("Lumos: the Tauri scheduler loop must tick Lumos");
}
if (!files.dialogueService.includes("self.record_companion_turn(&turn_id, user_prompt)")
  || !files.lumosEngine.includes("record_dialogue_turn")
  || files.tauriProtocol.includes("record_life_dialogue_interaction")) {
  violations.push("Lumos: dialogue accounting must precede the reply and avoid transport double charging");
}
if (!files.lumosEngine.includes('"expression"') || !files.lumosEngine.includes('"last_event"')) {
  violations.push("Lumos: life_state must expose expression advice and the emotion event trace");
}

for (const marker of ["InternalMonologue", "MonologueKind", "DEFAULT_MONOLOGUE_CAPACITY", "recent"]) {
  if (!files.internalMonologue.includes(marker)) {
    violations.push(`Lumos: internal monologue module must include ${marker}`);
  }
}
if (!files.runtime.includes('"internal_monologue"') || !files.commandBus.includes("getInternalMonologue")) {
  violations.push("Lumos: settings_read internal_monologue must be exposed through backend and frontend");
}
if (!files.lumosEngine.includes("internal_monologue_snapshot") || !files.lumosEngine.includes("monologue_for_emotion_event")) {
  violations.push("Lumos: must generate and snapshot private monologue entries");
}
if (!files.settingsLumos.includes("Internal Monologue") || !files.settingsLumos.includes("Private Thought Stream")) {
  violations.push("Lumos: OS Console must display the read-only Internal Monologue viewer");
}

for (const marker of ["DailyRhythmProfile", "AbsenceLevel", "from_utc_local", "cultural_hint"]) {
  if (!files.timeAwareness.includes(marker)) {
    violations.push(`Lumos: time awareness must include ${marker}`);
  }
}
if (!files.lumosEngine.includes('"rhythm"') || !files.lumosEngine.includes("rhythm_weighted_dominant_need")) {
  violations.push("Lumos: must expose rhythm and use rhythm-weighted need priority");
}
if (!files.promptBuilder.includes("build_dialogue_prompt_with_time_context") || !files.promptBuilder.includes("当前时间感知")) {
  violations.push("Lumos: prompt builder must inject public time context");
}
if (!files.runtimeScheduler.includes("idle_greeting_context") || !files.runtimeScheduler.includes("时间节律")) {
  violations.push("Lumos: idle greeting must adapt to rhythm and absence context");
}
if (!files.commandBus.includes("days_since_last_interaction") || !files.settingsLumos.includes("Local Hour")) {
  violations.push("Lumos: frontend must expose rhythm and absence context in OS Console");
}

for (const marker of ["RelationshipModel", "RelationshipPhase", "RelationshipMilestoneKind", "SevenDayStreak", "FirstLongConversation"]) {
  if (!files.relationship.includes(marker)) {
    violations.push(`Lumos: relationship engine must include ${marker}`);
  }
}
if (!files.lumosEngine.includes("relationship_snapshot") || !files.lumosEngine.includes("push_relationship_milestones")) {
  violations.push("Lumos: must expose relationship snapshots and milestone monologues");
}
if (!files.commandBus.includes("RelationshipBehaviorProfile") || !files.settingsLumos.includes("Relationship OS")) {
  violations.push("Lumos: frontend must surface relationship state in OS Console");
}

for (const marker of ["LifeIntent", "LifeIntentKind", "LifeIntentState", "evaluate_life_intents", "LifeIntentStatus"]) {
  if (!files.lifeIntent.includes(marker)) {
    violations.push(`Lumos: LifeIntent engine must include ${marker}`);
  }
}
for (const marker of ["Greet", "AskQuestion", "ShareThought", "SuggestActivity", "CheckOnUser", "ExploreInterest", "Rest"]) {
  if (!files.lifeIntent.includes(marker)) {
    violations.push(`Lumos: intent kinds must include ${marker}`);
  }
}
if (!files.runtime.includes('"life_intents"')) {
  violations.push("Lumos: runtime must expose settings_read life_intents");
}
if (!files.runtimeScheduler.includes("enqueue_life_intents") || !files.runtimeScheduler.includes("runtime.life_intent")) {
  violations.push("Lumos: runtime must bridge LifeIntent into task and action queues");
}
if (!files.commandBus.includes("LifeIntentSnapshot") || !files.settingsLumos.includes("Life Intents")) {
  violations.push("Lumos: frontend must surface Life Intents in OS Console");
}

for (const marker of ["GrowthMarker", "LifeNarrativeState", "last_diary_date", "reflection_summary"]) {
  if (!files.narrativeDomain.includes(marker)) {
    violations.push(`Lumos: narrative types must include ${marker}`);
  }
}
if (!files.lifeSettings.includes('"life_narrative"') || !files.commandBus.includes("getLifeNarrative")) {
  violations.push("Lumos: settings_read life_narrative must be exposed through backend and frontend");
}
if (!files.settingsLumos.includes("Life Story") || !files.settingsLumos.includes("Diary Timeline")) {
  violations.push("Lumos: OS Console must display the Life Story timeline and Diary Timeline");
}

for (const marker of ["UserPresence", "ActivityPatterns", "EnvironmentState", "permission_granted"]) {
  if (!files.environmentDomain.includes(marker)) {
    violations.push(`Lumos: environment domain must define ${marker}`);
  }
}
if (!files.runtime.includes('"environment_awareness"') || !files.commandBus.includes("getEnvironmentAwareness")) {
  violations.push("Lumos: settings_read environment_awareness must be exposed through backend and frontend");
}
if (!files.settingsLumos.includes("Environmental OS") || !files.settingsLumos.includes("Hourly Active Routine")) {
  violations.push("Lumos: OS Console must display the Environmental OS and Hourly Active Routine");
}

if (!files.lifeSettings.includes("force_life_tick") || !files.lifeSettings.includes("reset_life_state")) {
  violations.push("Lumos: must support force_life_tick and reset_life_state write actions");
}
if (!files.settingsLumos.includes("onForceLifeTick") || !files.settingsLumos.includes("onResetLifeState")) {
  violations.push("Lumos: OS Console must include ForceTick and ResetState controls");
}
if (!files.commandBus.includes('confirmation: "RESET_LIFE_STATE"') || !files.lifeSettings.includes("RESET_LIFE_STATE")) {
  violations.push("Lumos: ResetState must require the backend confirmation token");
}

// --- UI typeface -------------------------------------------------------------

// The typeface ships with the app; no UI source may load fonts from the network.
const remoteFontHost = /fonts\.(?:googleapis|gstatic)\.com/;
const uiSources = [join(webRoot, "index.html")];
const collectUiSources = (directory) => {
  for (const entry of readdirSync(directory)) {
    const path = join(directory, entry);
    if (statSync(path).isDirectory()) collectUiSources(path);
    else if (/\.(css|ts|tsx|html)$/.test(entry)) uiSources.push(path);
  }
};
collectUiSources(join(webRoot, "src"));
for (const path of uiSources) {
  if (remoteFontHost.test(readFileSync(path, "utf8"))) {
    violations.push(`UI typeface: ${relative(repoRoot, path)} loads a font from the network`);
  }
}
const appSource = read("Web", "src", "App.tsx");
if (!appSource.includes("commandBus.getFontPath()") || !appSource.includes("LXGWWenKai-Regular.ttf")) {
  violations.push("UI typeface: App.tsx must load local open-source fonts from Data/Fonts/");
}
if (!existsSync(join(repoRoot, "..", "Data", "Fonts", "LXGWWenKai-Regular.ttf"))) {
  violations.push("UI typeface: Data/Fonts/LXGWWenKai-Regular.ttf must exist for offline typography");
}

if (violations.length > 0) {
  console.error("Release gate check failed:");
  for (const violation of violations) {
    console.error(`- ${violation}`);
  }
  process.exit(1);
}

console.log(`Release gate check passed (product version ${workspaceVersion}).`);
