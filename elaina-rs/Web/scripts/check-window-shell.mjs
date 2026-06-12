import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const webRoot = fileURLToPath(new URL("..", import.meta.url));
const src = (...parts) => readFileSync(join(webRoot, "src", ...parts), "utf8");
const tauri = (...parts) =>
  readFileSync(join(webRoot, "..", "crates", "tauri", "src", ...parts), "utf8");
const tauriConfig = JSON.parse(
  readFileSync(join(webRoot, "..", "crates", "tauri", "tauri.conf.json"), "utf8"),
);

const files = {
  app: src("App.tsx"),
  controller: src("Service", "useManagedWindowController.ts"),
  commandBus: src("Service", "commandBus.ts"),
  chatPanel: src("UI", "ChatPanel.tsx"),
  managedWindows: src("Service", "managedWindows.ts"),
  settingsGeneral: src("UI", "Settings", "SettingsTabGeneral.tsx"),
  settingsPanel: src("UI", "SettingsPanel.tsx"),
  stageBinding: src("Service", "useCompanionStageBinding.ts"),
  presentation: src("Service", "useCompanionPresentation.ts"),
  windowShell: src("Service", "useWindowShell.ts"),
  windowManager: tauri("window_manager.rs"),
};

const violations = [];
const idsMatch = files.managedWindows.match(/MANAGED_WINDOW_IDS\s*=\s*\[([^\]]+)\]/);
const managedWindowIds = idsMatch
  ? Array.from(idsMatch[1].matchAll(/"([^"]+)"/g), (match) => match[1])
  : [];

if (managedWindowIds.length === 0) {
  violations.push("managed window ids must be declared in MANAGED_WINDOW_IDS");
}

for (const [name, text] of Object.entries(files)) {
  if (/index\.html#(?:settings|platform)/.test(text)) {
    violations.push(`${name} uses hash routing for managed windows; use ?window=...`);
  }
}

for (const id of managedWindowIds) {
  const descriptorPattern = new RegExp(
    `${id}:\\s*\\{[\\s\\S]*id:\\s*"${id}"[\\s\\S]*url:\\s*"index\\.html\\?window=${id}"`,
  );
  if (!descriptorPattern.test(files.managedWindows)) {
    violations.push(`managed windows registry must define ${id} as index.html?window=${id}`);
  }

  if (!new RegExp(`case\\s+"${id}"`).test(files.app)) {
    violations.push(`App router must render registered managed window '${id}'`);
  }
}

if (!/isManagedWindowId\(rawTarget\)/.test(files.app)) {
  violations.push("App router must validate window targets with isManagedWindowId");
}

if (!/case\s+"unknown"/.test(files.app) || !/Unknown managed window target/.test(files.app)) {
  violations.push("App router must render a visible error for unknown managed window targets");
}

if (/openWindow\(\s*\{/.test(files.presentation) || /openWindow\(\s*\{/.test(files.windowShell)) {
  violations.push("managed windows must be opened from MANAGED_WINDOWS descriptors, not inline objects");
}

if (/openWindow\(/.test(files.presentation) || /closeWindow\(/.test(files.presentation)) {
  violations.push("presentation must use useManagedWindowController instead of direct window commands");
}

if (/openWindow\(/.test(files.windowShell) || /closeWindow\(/.test(files.windowShell)) {
  violations.push("window shell must use useManagedWindowController instead of direct window commands");
}

if (!/useManagedWindowController\("settings"\)/.test(files.presentation)) {
  violations.push("settings window must use useManagedWindowController(\"settings\")");
}

if (!/useManagedWindowController\("platform"\)/.test(files.windowShell)) {
  violations.push("platform window must use useManagedWindowController(\"platform\")");
}

if (!/listen<ManagedWindowClosedPayload>\("managed-window-closed"/.test(files.controller)) {
  violations.push("managed window controller must listen for managed-window-closed");
}

if (!/if\s*\(disposed\)\s*\{\s*fn\(\)/.test(files.controller)) {
  violations.push("managed window controller must immediately unlisten if registration resolves after disposal");
}

if (!/return\s*\(\)\s*=>\s*\{\s*disposed\s*=\s*true;\s*unlisten\?\.\(\)/.test(files.controller)) {
  violations.push("managed window controller cleanup must mark disposal before unlistening");
}

if (!/commandBus\.openWindow\(MANAGED_WINDOWS\[id\]\)/.test(files.controller)) {
  violations.push("managed window controller must open registered MANAGED_WINDOWS descriptors");
}

if (!/catch\s*\(error\)\s*\{[\s\S]*setIsOpen\(false\)[\s\S]*throw error/.test(files.controller)) {
  violations.push("managed window controller must roll back open state and rethrow on open failure");
}

if (!/commandBus\.closeWindow\(id\)/.test(files.controller)) {
  violations.push("managed window controller must close by managed window id");
}

if (/invoke\(\s*"open_window_cmd"/.test(files.commandBus)) {
  violations.push("commandBus.openWindow must dispatch window_open through the object protocol");
}

if (/invoke\(\s*"close_window_cmd"/.test(files.commandBus)) {
  violations.push("commandBus.closeWindow must dispatch window_close through the object protocol");
}

if (!/openWindow:\s*\(descriptor:[\s\S]*dispatchProtocolCommand\("window\.main",\s*"window_open",\s*\{\s*descriptor\s*\}/.test(files.commandBus)) {
  violations.push("commandBus.openWindow must use window.main/window_open protocol dispatch");
}

if (!/closeWindow:\s*\(id:[\s\S]*dispatchProtocolCommand\("window\.main",\s*"window_close",\s*\{\s*id\s*\}/.test(files.commandBus)) {
  violations.push("commandBus.closeWindow must use window.main/window_close protocol dispatch");
}

if (!/emit_to\(\s*"main",\s*"managed-window-closed"/s.test(files.windowManager)) {
  violations.push("WindowManager must emit managed-window-closed on child window destruction");
}

if (/profile_\{\}/.test(files.windowManager) || /format!\("profile_/.test(files.windowManager)) {
  violations.push("ordinary managed windows must share the already-isolated main WebView profile");
}

const mainWindow = tauriConfig.app?.windows?.find((window) => window.label === "main");
const mainBrowserArgs = mainWindow?.additionalBrowserArgs;
if (typeof mainBrowserArgs !== "string" || mainBrowserArgs.length === 0) {
  violations.push("main window must declare its WebView browser arguments");
} else {
  const escapedArgs = mainBrowserArgs.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  if (!new RegExp(`APP_WEBVIEW_BROWSER_ARGS:\\s*&str\\s*=\\s*"${escapedArgs}"`).test(files.windowManager)) {
    violations.push("managed app WebView browser arguments must match the main window configuration");
  }
}

if (!/shares_main_webview_environment\(\)[\s\S]*additional_browser_args\(APP_WEBVIEW_BROWSER_ARGS\)/.test(files.windowManager)) {
  violations.push("ordinary managed windows must apply the shared main WebView browser arguments");
}

if (!/name="settings_developer_mode"/.test(files.settingsPanel)) {
  violations.push("Settings developer-mode control must have a stable form name");
}

if (!/id="companion-chat-input"/.test(files.chatPanel) || !/name="companion_chat_input"/.test(files.chatPanel)) {
  violations.push("main companion chat input must have stable form identity");
}

for (const fieldName of [
  "`${routeKey}_provider`",
  "`${routeKey}_model`",
  "`${routeKey}_gpt_weight`",
  "`${routeKey}_sovits_weight`",
  "`${routeKey}_voice_language`",
]) {
  if (!files.settingsGeneral.includes(`name={${fieldName}}`)) {
    violations.push(`Settings model route control must declare name={${fieldName}}`);
  }
}

if (!/showSettings:\s*settingsWindowOpen/.test(files.app)) {
  violations.push("ControlBar settings active state must use settingsWindowOpen, not overlay state");
}

if (/showSettings:\s*isFullScreenOverlay/.test(files.stageBinding)) {
  violations.push("useCompanionStageBinding must not wire settings icon active state to isFullScreenOverlay");
}

if (!/isFullScreenOverlay:\s*showSettings\s*\|\|\s*showPlatform\s*\|\|\s*loadingVisible/.test(files.app)) {
  violations.push("Main overlay hit-region expression changed; review window state separation");
}

if (!/settings:\s*\{[\s\S]*?width:\s*700,[\s\S]*?height:\s*580,[\s\S]*?always_on_top:\s*false/.test(files.managedWindows)) {
  violations.push("settings window must remain compact and non-topmost");
}

if (!/platform:\s*\{[\s\S]*?always_on_top:\s*true/.test(files.managedWindows)) {
  violations.push("dialogue platform topmost behavior changed unexpectedly");
}

if (violations.length > 0) {
  console.error("Window shell check failed:");
  for (const violation of violations) {
    console.error(`- ${violation}`);
  }
  process.exit(1);
}

console.log("Window shell check passed.");
