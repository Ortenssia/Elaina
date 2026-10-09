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
const defaultCapability = JSON.parse(
  readFileSync(
    join(webRoot, "..", "crates", "tauri", "capabilities", "default.json"),
    "utf8",
  ),
);
const mainControlsCapability = JSON.parse(
  readFileSync(
    join(webRoot, "..", "crates", "tauri", "capabilities", "main-window-controls.json"),
    "utf8",
  ),
);
const platformControlsCapability = JSON.parse(
  readFileSync(
    join(webRoot, "..", "crates", "tauri", "capabilities", "platform-window-controls.json"),
    "utf8",
  ),
);

const files = {
  app: src("App.tsx"),
  controller: src("Service", "useManagedWindowController.ts"),
  commandBus: src("Service", "commandBus.ts"),
  chatPanel: src("UI", "ChatPanel.tsx"),
  managedWindows: src("Service", "managedWindows.ts"),
  settingsGeneral: src("UI", "Settings", "SettingsTabGeneral.tsx"),
  settingsPanel: src("UI", "SettingsPanel.tsx"),
  settingsPanelBinding: src("Service", "useSettingsPanelBinding.ts"),
  stageBinding: src("Service", "useCompanionStageBinding.ts"),
  presentation: src("Service", "useCompanionPresentation.ts"),
  windowShell: src("Service", "useWindowShell.ts"),
  windowControls: src("UI", "WindowControls.tsx"),
  controlBar: src("UI", "ControlBar.tsx"),
  stage: src("UI", "CompanionStage.tsx"),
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
if (!managedWindowIds.includes("quick_ask") || !defaultCapability.windows?.includes("quick_ask")) {
  violations.push("Quick Ask must have a registered managed route and default window capability");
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

if (!/(?:safe)?[Ll]isten<ManagedWindowClosedPayload>\([\s\S]*managed-window-closed/.test(files.controller)) {
  violations.push("managed window controller must listen for managed-window-closed");
}

if (!/if\s*\(disposed\)\s*\{\s*cleanup\(\)/.test(files.controller)) {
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

const settingsRuntimeConfigGuard = files.settingsPanel.indexOf("if (!runtimeConfig) return null");
const settingsNavigationHook = files.settingsPanel.indexOf(
  "const navigationProps = useNavigationConfig(developerMode)",
);
if (
  settingsRuntimeConfigGuard < 0 ||
  settingsNavigationHook < 0 ||
  settingsNavigationHook > settingsRuntimeConfigGuard
) {
  violations.push(
    "Settings navigation hooks must run before the asynchronous runtimeConfig early return",
  );
}

if (!/id="companion-chat-input"/.test(files.chatPanel) || !/name="companion_chat_input"/.test(files.chatPanel)) {
  violations.push("main companion chat input must have stable form identity");
}

for (const fieldName of [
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

if (/windowSizePref|companion\.window_size/.test(files.windowShell + files.settingsGeneral + files.app)) {
  violations.push("free companion window sizing must not enforce legacy resolution presets");
}
if (!mainControlsCapability.permissions.includes("core:window:allow-start-resize-dragging")) {
  violations.push("main window requires scoped native resize permission");
}

if (/<WindowControls/.test(files.app)
  || !/<WindowControls onQuit=\{onQuit\}/.test(files.controlBar)
  || /InteractiveSurface|className="fixed/.test(files.windowControls)
  || !/inert=\{!isControlsVisible\}/.test(files.controlBar)
  || !/const draggableProps = \(id: string, label: string\) => \(\{\s*id,/.test(files.stage)
  || !/<DraggableWrapper\s+\{\.\.\.draggableProps\("controlBar", "控制栏"\)\}\s+activeInteraction=\{isControlsVisible\}/.test(files.stage)) {
  violations.push("window controls must share ControlBar visibility and native hit-region ownership");
}

if (!/appWindow\.minimize\(\)/.test(files.windowControls)
  || !/appWindow\.toggleMaximize\(\)/.test(files.windowControls)
  || !/appWindow\.isMaximized\(\)/.test(files.windowControls)
  || !/appWindow\.onResized\(/.test(files.windowControls)
  || !/disabled=\{closeDisabled\s*\|\|\s*busy\}/.test(files.windowControls)
  || !/if\s*\(!closeDisabled\)\s*void operate\("关闭窗口",\s*onQuit\)/.test(files.windowControls)
  || /appWindow\.(?:close|destroy)\(/.test(files.windowControls)) {
  violations.push("main window minimize, maximize/restore, and quit buttons must be wired");
}

if (JSON.stringify(mainControlsCapability.windows) !== JSON.stringify(["main"])
  || !["core:window:allow-minimize", "core:window:allow-maximize", "core:window:allow-toggle-maximize", "core:window:allow-is-maximized"]
    .every((permission) => mainControlsCapability.permissions.includes(permission))) {
  violations.push("main window controls require scoped Tauri minimize/maximize permissions");
}
if (JSON.stringify(platformControlsCapability.windows) !== JSON.stringify(["platform", "quick_ask"])
  || JSON.stringify(platformControlsCapability.permissions) !== JSON.stringify([
    "core:window:allow-minimize", "core:window:allow-toggle-maximize", "core:window:allow-is-maximized",
  ])) {
  violations.push("Stardust and Quick Ask native controls require exactly their scoped minimize/maximize permissions");
}

if (
  !/settings:\s*\{[\s\S]*?width:\s*1120,[\s\S]*?height:\s*780,[\s\S]*?min_width:\s*960,[\s\S]*?min_height:\s*680/.test(
    files.managedWindows,
  )
) {
  violations.push("settings window must use the wide 1120x780 viewport with a 960x680 minimum");
}

if (
  !/grid-cols-\[230px_minmax\(0,1fr\)\]/.test(files.settingsPanel) ||
  /max-lg:grid-cols-1/.test(files.settingsPanel)
) {
  violations.push("Settings window must keep chapter navigation and active page in two columns");
}

if (!/noticeText=\{settingsNotice\}/.test(files.app) || /showSystemNotice:\s*\(\)\s*=>\s*\{\}/.test(files.app)) {
  violations.push("Settings window must expose operation success and failure notices instead of using a no-op notice channel");
}

if (!/platform:\s*\{[\s\S]*?always_on_top:\s*true/.test(files.managedWindows)) {
  violations.push("dialogue platform topmost behavior changed unexpectedly");
}

// ── Settings close lifecycle guards (Step 1 of close lifecycle repair) ─

// 1. The onCloseRequested handler must not use close() (which emits another
//    close request), but destroy() (which terminally closes the window).
if (/onCloseRequested[\s\S]{0,500}\.finally\([\s\S]{0,100}\.close\(\)/.test(files.app)) {
  violations.push("Settings onCloseRequested must call destroy(), not close(), to avoid recursive close cycles");
}

if (!defaultCapability.permissions?.includes("core:window:allow-destroy")) {
  violations.push("Settings terminal close uses destroy(), so the default Tauri capability must grant core:window:allow-destroy");
}

if (!/await\s+getCurrentWebviewWindow\(\)\.destroy\(\)/.test(files.app)) {
  violations.push("Settings close coordinator must await terminal window destruction and expose failures");
}

// 2. cancelWardrobePreview must appear only once across all close entry
//    points.  The current code calls it from the binding handleClose (for
//    header/footer buttons), from the Escape handler, and from the
//    onCloseRequested handler — causing duplicate cancellation for
//    button-initiated closes.
const cancelInApp = (files.app.match(/cancelWardrobePreview/g) || []).length;
const cancelInBinding = (files.settingsPanelBinding.match(/cancelWardrobePreview/g) || []).length;
const cancelInPanel = (files.settingsPanel.match(/cancelWardrobePreview/g) || []).length;
if (cancelInApp + cancelInBinding + cancelInPanel > 1) {
  violations.push("cancelWardrobePreview must be called exactly once in the unified close lifecycle, not duplicated across close entry points");
}

// 3. The onCloseRequested async listener registration must guard against
//    post-disposal resolution with a disposed flag, matching the pattern
//    established in the skin-change listener and useManagedWindowController.
//    The current effect omits this guard, creating a race where the then()
//    callback writes to unlisten after the component has unmounted.
//    Search for the actual method call, not a comment reference.
const onCloseReqMethodIdx = files.app.indexOf("getCurrentWebviewWindow().onCloseRequested");
if (onCloseReqMethodIdx >= 0) {
  // Walk backward from the method call to find the enclosing useEffect's
  // 'disposed' declaration in the effect preamble.
  const contextAround = files.app.substring(Math.max(0, onCloseReqMethodIdx - 300), onCloseReqMethodIdx + 500);
  if (!contextAround.includes("disposed")) {
    violations.push("Settings onCloseRequested listener must use a disposal-safe async registration pattern with a disposed flag");
  }
}

// 4. A window layer coordination mechanism must prevent the companion main
//    window (always-on-top by default) from obscuring Settings while it is
//    open.  Relying on settings.always_on_top: false alone is insufficient
//    when the companion window has always-on-top enabled.
const layerCoordinatorPattern =
  /demoteCompanionOnSettings|coordinateWindowLayers|settingsLayerPolicy|useWindowLayerCoordinator|temporarilyDemoteCompanion/;
const layerSearchSpace = files.windowShell + files.app + files.presentation + files.controller;
if (!layerCoordinatorPattern.test(layerSearchSpace)) {
  violations.push("A window layer coordination mechanism must prevent the companion main window from obscuring Settings while Settings is open (current always_on_top: false check is insufficient)");
}

// ── Result ────────────────────────────────────────────────────────────

if (violations.length > 0) {
  console.error("Window shell check failed:");
  for (const violation of violations) {
    console.error(`- ${violation}`);
  }
  process.exit(1);
}

console.log("Window shell check passed.");
