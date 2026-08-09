import { existsSync, readFileSync } from "node:fs";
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
const controller = read("src/Service/useSettingsController.ts");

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

console.log("settings/Lumos ownership checks passed");
