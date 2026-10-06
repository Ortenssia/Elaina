import { existsSync, readFileSync, readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const read = (path) => readFileSync(join(root, path), "utf8");
const fail = (message) => {
  throw new Error(`settings/Lumos boundary check failed: ${message}`);
};

const settingsTypes = read("src/Service/settingsTypes.ts");
const navigation = read("src/UI/Settings/settingsNavigation.ts");
const navigationState = read("src/UI/Settings/useNavigationConfig.ts");
const panel = read("src/UI/SettingsPanel.tsx");
const general = read("src/UI/Settings/SettingsTabGeneral.tsx");
const hub = read("src/UI/Settings/SettingsTabLumosHub.tsx");
const companion = read("src/UI/Settings/SettingsTabCompanion.tsx");
const stardust = read("src/UI/ConversationSettings.tsx");
const controller = read("src/Service/useSettingsController.ts");
const autosave = read("src/Service/settings/settingsAutosave.ts");
const runtimeTypes = read("src/Service/tts.ts");
const commandBus = read("src/Service/commandBus.ts");

if (/\|\s*"(?:companion|status)"/.test(settingsTypes)) {
  fail("retired companion/status tabs remain public SettingsTab values");
}
if (/case\s+"(?:companion|status)"/.test(panel)) {
  fail("SettingsPanel still owns retired companion/status routes");
}
if (!navigation.includes('label: "Lumos"') || !navigation.includes('label: "星仪调律"')) {
  fail("the two public ownership surfaces are missing");
}
for (const forbidden of ["runtimeConfig.traveler", "emotion_decoration_style", "voice_thoughts"]) {
  if (general.includes(forbidden)) fail(`星仪调律 still edits character-owned field ${forbidden}`);
  if (!hub.includes(forbidden)) fail(`Lumos does not own character field ${forbidden}`);
}
if (!navigationState.includes("sanitizeCustomNavigationConfig") || !navigationState.includes("isSettingsTab")) {
  fail("custom navigation cannot remove retired tab IDs");
}
if (controller.includes("useSocialSettings") || panel.includes("SettingsSocialSection")) {
  fail("the obsolete social/companion settings ownership remains wired");
}
if (existsSync(join(root, "src/Service/settings/socialSettings.ts"))) {
  fail("obsolete socialSettings.ts still exists");
}
if (!hub.includes('label: "日常交谈"') || !companion.includes("expansionBias")) {
  fail("Lumos is missing the semantic daily-dialogue control");
}
if (/runtimeConfig\.stardust|StardustConfig|director/.test(companion)) {
  fail("Lumos daily dialogue still owns dedicated Stardust state");
}
if (!general.includes("Lumos 对话 · 主推理核心") || general.includes("角色扮演")) {
  fail("Lumos model-role descriptions still claim Stardust ownership");
}
if (!stardust.includes("config.stardust") || !stardust.includes("篇章设置")) {
  fail("Stardust settings are not owned by the dedicated chapter surface");
}
if (
  !stardust.includes("commandBus.saveStardustConfig(draft, runtimeConfig.stardust)")
  || /commandBus\.saveRuntimeConfig\(/.test(stardust)
  || !commandBus.includes('action: "save_stardust_config"')
  || !commandBus.includes("expected_stardust: expectedStardust")
) {
  fail("Stardust settings still use an unsafe whole-runtime write");
}
if (
  !autosave.includes("const latest = await this.io.read()")
  || !autosave.includes("mergeMainSettingsDraft(changed, latest)")
  || !runtimeTypes.includes("stardust: normalizeStardustConfig(latest.stardust)")
) {
  fail("main Settings can overwrite a newer Stardust-owned config snapshot");
}
if (
  !runtimeTypes.includes("maxBeats: boundedInteger(config.maxBeats, 1, 8, 4)")
  || !runtimeTypes.includes("speechLookahead: boundedInteger(config.speechLookahead, 1, 3, 2)")
) {
  fail("Stardust numeric settings are not normalized before the draft is saved");
}
// An open native <select> list is drawn by the system and ignores the theme.
for (const name of [...readdirSync(join(root, "src/UI/Settings")).filter((file) => file.endsWith(".tsx")).map((file) => `src/UI/Settings/${file}`), "src/UI/SettingsPanel.tsx"]) {
  if (/<select\b/.test(read(name))) fail(`${name} uses a native <select>; use the Select primitive`);
}

console.log("settings/Lumos ownership checks passed");
