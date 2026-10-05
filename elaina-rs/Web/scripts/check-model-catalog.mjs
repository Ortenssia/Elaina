import assert from "node:assert/strict";
import { readFileSync, existsSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import ts from "typescript";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";

const root = fileURLToPath(new URL("..", import.meta.url));
const require = createRequire(import.meta.url);
// Execute the production TS modules without adding a second test framework.
function loader(overrides = {}) {
  const cache = new Map();
  function load(path) {
    path = resolve(path);
    if (!existsSync(path)) path += existsSync(`${path}.ts`) ? ".ts" : ".tsx";
    if (cache.has(path)) return cache.get(path).exports;
    const module = { exports: {} };
    cache.set(path, module);
    const output = ts.transpileModule(readFileSync(path, "utf8"), {
      fileName: path,
      compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020, jsx: ts.JsxEmit.ReactJSX, esModuleInterop: true },
    }).outputText;
    new Function("require", "module", "exports", output)((id) => {
      if (id in overrides) return overrides[id];
      return id.startsWith(".") ? load(resolve(dirname(path), id)) : require(id);
    }, module, module.exports);
    return module.exports;
  }
  return (path) => load(resolve(root, path));
}

// Parameters follow provider + model identity, not the number of bound routes.
{
  const { activeRequestModels, modelParameters } = loader()("src/Service/settings/modelParameters.ts");
  const p = { max_tokens: 2048, temperature: 0.7, timeout_seconds: 30, model_parameters: { same: { max_tokens: 500 }, dormant: { max_tokens: 999 } } };
  const c = { providers: { cloud: p, unused: p }, reason_primary: { provider: "cloud", model: "same" }, reason_backup: { provider: "cloud", model: "same" },
    vision_primary: { provider: "cloud", model: "vision" }, asr_primary: { provider: "cloud", model: "asr" }, memory: { embeddingProvider: "cloud", embeddingModel: "embed" } };
  const active = activeRequestModels(c);
  assert.equal(active.length, 4);
  assert.deepEqual(active[0].uses, ["主推理", "备用推理"]);
  assert.equal(active[2].generation, false);
  assert.equal(active[3].generation, false);
  assert.deepEqual(modelParameters(p, "same"), { max_tokens: 500, temperature: 0.7, timeout_seconds: 30 });
  assert.equal(modelParameters(p, "vision").max_tokens, 2048);
  c.reason_primary.model = "dormant";
  assert.equal(modelParameters(p, activeRequestModels(c)[0].model).max_tokens, 999);
}

// A deterministic hook scheduler lets us control command completion order.
function hookHarness() {
  let cursor = 0;
  const slots = [];
  let effects = [];
  const api = {
    useState(initial) {
      const index = cursor++;
      if (!(index in slots)) slots[index] = typeof initial === "function" ? initial() : initial;
      return [slots[index], (next) => { slots[index] = typeof next === "function" ? next(slots[index]) : next; }];
    },
    useRef(initial) {
      const index = cursor++;
      return slots[index] ??= { current: initial };
    },
    useEffect(fn, deps) {
      const index = cursor++;
      const previous = slots[index];
      if (!previous || deps.some((dep, i) => !Object.is(dep, previous.deps[i]))) {
        previous?.cleanup?.();
        slots[index] = { deps };
        effects.push(() => { slots[index].cleanup = fn(); });
      }
    },
    useCallback(fn, deps) { return api.useMemo(() => fn, deps); },
    useMemo(fn, deps) {
      const index = cursor++;
      const previous = slots[index];
      if (!previous || deps.some((dep, i) => !Object.is(dep, previous.deps[i]))) slots[index] = { deps, value: fn() };
      return slots[index].value;
    },
  };
  return { api, render(fn) { cursor = 0; const result = fn(); const pending = effects; effects = []; pending.forEach((effect) => effect()); return result; } };
}
const deferred = () => { let resolve; const promise = new Promise((r) => { resolve = r; }); return { promise, resolve }; };
const tick = () => new Promise((resolve) => setImmediate(resolve));
const pure = loader();
const { connectionKey, matchingCatalog, modelCatalogSourceId, normalizeModelEndpoint } = pure("src/Service/settings/modelCatalogState.ts");
const config = (base_url, api_key = "test-key") => ({ base_url, api_key, timeout_seconds: 30, max_tokens: 1000, temperature: 0.7 });
const oldConnection = config("https://old.example/v1");
const newConnection = config("https://api.deepseek.com/");
const makeEntry = async (connection, id) => ({
  endpoint: normalizeModelEndpoint(connection.base_url), source_id: await modelCatalogSourceId(connection),
  host: new URL(connection.base_url).hostname, status: "ok", models: [{ id, source: "live", capabilities: [], confidence: "unknown" }],
});
const oldEntry = await makeEntry(oldConnection, "qwen-old");
const newEntry = await makeEntry(newConnection, "brand-new-model");
assert.equal(normalizeModelEndpoint(" HTTPS://API.DEEPSEEK.COM:443/ "), "https://api.deepseek.com");
assert.equal(normalizeModelEndpoint("https://user:secret@example.com"), "");
assert.equal(normalizeModelEndpoint("https://example.com?key=secret"), "");
assert.equal(matchingCatalog(oldEntry, newConnection, { key: connectionKey(newConnection), id: newEntry.source_id }), undefined);
assert.notEqual(await modelCatalogSourceId(newConnection), await modelCatalogSourceId({ ...newConnection, api_key: "other" }));

// API format participates in identity without invalidating legacy OpenAI catalogs.
assert.equal(await modelCatalogSourceId(newConnection), await modelCatalogSourceId({ ...newConnection, api_type: "openai_chat" }));
const { PROVIDER_API_TYPES, changeProviderApi } = pure("src/Service/settings/providerApiTypes.ts");
const identities = await Promise.all(PROVIDER_API_TYPES.map(({ value }) => modelCatalogSourceId({ ...newConnection, api_type: value })));
assert.equal(new Set(identities).size, 6);
const nativeConnection = { ...newConnection, api_type: "anthropic" };
assert.equal(matchingCatalog(newEntry, nativeConnection, { key: connectionKey(nativeConnection), id: await modelCatalogSourceId(nativeConnection) }), undefined);
const custom = changeProviderApi(newConnection, "gemini");
assert.equal(custom.base_url, newConnection.base_url);
assert.equal(custom.api_key, newConnection.api_key);
const official = changeProviderApi(config("https://api.openai.com/v1"), "anthropic");
assert.equal(official.base_url, "https://api.anthropic.com/v1");
assert.equal(official.api_key, "");

const harness = hookHarness();
const initialLoad = deferred();
const calls = [];
const pending = [];
const notices = [];
const commandBus = {
  getModelCatalog: () => initialLoad.promise,
  refreshProviderModels(name, connection) { calls.push({ name, connection }); const request = deferred(); pending.push(request); return request.promise; },
  upsertManualModel: async () => newEntry,
};
const load = loader({ react: harness.api, "../commandBus": { commandBus } });
const { useModelSettings } = load("src/Service/settings/modelSettings.ts");
let runtimeConfig = {
  providers: { MultimodelAPI: oldConnection }, companion: {},
  ...Object.fromEntries(["reason_primary", "reason_backup", "vision_primary", "asr_primary", "tts_primary"].map((route) => [route, { provider: "MultimodelAPI", model: "qwen-old" }])),
};
const notice = (text) => notices.push(text);
const render = () => harness.render(() => useModelSettings({ runtimeConfig, registeredProviders: [], setRuntimeConfig: (update) => { runtimeConfig = typeof update === "function" ? update(runtimeConfig) : update; }, showSystemNotice: notice }));
render();
runtimeConfig = { ...runtimeConfig, providers: { MultimodelAPI: newConnection } };
let model = render();
assert.deepEqual(model.routeModelOptions("reason_primary"), [], "old selections must not be advertised as discovered models");
const refresh = model.syncProvider("MultimodelAPI");
assert.equal(calls[0].connection.base_url, newConnection.base_url, "refresh must send the unsaved address");
assert.equal(calls[0].connection.api_key, newConnection.api_key);
pending[0].resolve(newEntry);
await refresh;
initialLoad.resolve({ version: 1, providers: { MultimodelAPI: oldEntry } });
await tick();
// Source hashing uses crypto.subtle on the thread pool, so wait by time,
// not by a fixed number of event-loop turns.
for (const deadline = Date.now() + 3000; Date.now() < deadline && !render().catalogEntryFor("MultimodelAPI");) await new Promise((resolve) => setTimeout(resolve, 5));
model = render();
assert.deepEqual(model.routeModelOptions("reason_primary"), ["brand-new-model"]);
assert.match(model.routeModelWarnings("reason_primary")["qwen-old"], /未返回/);
assert.equal(model.catalogEntryFor("MultimodelAPI").endpoint, "https://api.deepseek.com");

const slow = model.syncProvider("MultimodelAPI");
const fast = model.syncProvider("MultimodelAPI");
pending[2].resolve({ ...newEntry, models: [{ ...newEntry.models[0], id: "latest" }] });
await fast;
pending[1].resolve(newEntry);
await slow;
assert.equal(render().routeModelOptions("reason_primary")[0], "latest", "late response must not overwrite the newest request");

const beforeEdit = render().syncProvider("MultimodelAPI");
runtimeConfig = { ...runtimeConfig, providers: { MultimodelAPI: { ...newConnection, api_key: "other-key" } } };
assert.equal(render().catalogEntryFor("MultimodelAPI"), undefined, "key edits must invalidate displayed data immediately");
pending[3].resolve(newEntry);
await beforeEdit;
assert.equal(render().catalogEntryFor("MultimodelAPI"), undefined);
assert.equal(render().syncingState.MultimodelAPI, false);

// The all-refresh path must also include newly added unsaved providers.
runtimeConfig = { ...runtimeConfig, providers: { Unsaved: newConnection } };
model = render();
const batch = model.syncAllProviders();
assert.equal(calls[4].name, "Unsaved");
assert.equal(calls[4].connection.base_url, newConnection.base_url);
pending[4].resolve(newEntry);
await batch;

// Model choices span providers and retain the provider identity even for equal IDs.
runtimeConfig = { ...runtimeConfig, providers: { Unsaved: newConnection, 'Second:"[]"': newConnection } };
render();
await tick();
const secondRefresh = render().syncProvider('Second:"[]"');
pending[5].resolve(newEntry);
await secondRefresh;
for (const deadline = Date.now() + 3000; Date.now() < deadline && !render().catalogEntryFor('Second:"[]"');) await new Promise((resolve) => setTimeout(resolve, 5));
let groups = render().routeModelGroups("vision_primary");
assert.deepEqual(groups.filter((group) => group.models.length).map((group) => group.provider), ["Unsaved", 'Second:"[]"']);
const { ModelRouteSelect, modelChoiceValue } = pure("src/UI/Settings/ModelRouteSelect.tsx");
const selectFor = (props) => React.Children.toArray(ModelRouteSelect(props).props.children).find((child) => child.type?.name === "Select");
const chooser = (key, optional = true) => ({
  name: `${key}_model`, route: runtimeConfig[key], groups: render().routeModelGroups(key), optional,
  onChange: (patch) => render().updateRoute(key, patch),
});
runtimeConfig.vision_primary = { provider: "Unsaved", model: "brand-new-model", thinking_mode: "enabled", streaming_tools: true };
selectFor(chooser("vision_primary")).props.onChange(modelChoiceValue('Second:"[]"', "brand-new-model"));
assert.deepEqual(runtimeConfig.vision_primary, { provider: 'Second:"[]"', model: "brand-new-model" });
selectFor(chooser("vision_primary")).props.onChange("");
assert.deepEqual(runtimeConfig.vision_primary, { provider: "", model: "" });
assert.equal(selectFor(chooser("vision_primary")).props.value, "");
selectFor(chooser("vision_primary")).props.onChange(modelChoiceValue("Unsaved", "brand-new-model"));
assert.equal(runtimeConfig.vision_primary.provider, "Unsaved", "disabled features can be re-enabled from any provider");
runtimeConfig.asr_primary = { provider: "", model: "" };
const previousPrimary = runtimeConfig.reason_primary;
selectFor(chooser("reason_primary", false)).props.onChange("");
assert.equal(runtimeConfig.reason_primary, previousPrimary, "required reasoning route cannot be disabled accidentally");
runtimeConfig = { ...runtimeConfig, providers: { ...runtimeConfig.providers, Unsaved: oldConnection } };
assert.deepEqual(render().routeModelGroups("vision_primary").find((group) => group.provider === "Unsaved").models, [], "grouped choices must drop old-source models immediately");
// Local engine categories never expose individual weights in the top-level select.
let voiceSelection;
const voiceProps = { name: "tts_primary_model", route: { provider: "style-bert-vits2-jpextra", model: "Elaina/stale" },
  groups: [{ provider: "Style-Bert-VITS2-JPEXTRA", models: [{ id: "Elaina/ready" }, { id: "Elaina/other" }] },
    { provider: "GPT-SoVITS-V2ProPlus", models: [{ id: "voice.ckpt | voice.pth" }] }],
  localWeights: true, onChange: (route) => { voiceSelection = route; } };
const voiceHtml = renderToStaticMarkup(React.createElement(ModelRouteSelect, voiceProps));
assert.match(voiceHtml, /模型大类/);
assert(!voiceHtml.includes("Elaina/ready") && !voiceHtml.includes("voice.ckpt"));
assert.equal(selectFor(voiceProps).props.value, "Style-Bert-VITS2-JPEXTRA");
selectFor(voiceProps).props.onChange("GPT-SoVITS-V2ProPlus");
assert.deepEqual(voiceSelection, { provider: "GPT-SoVITS-V2ProPlus", model: "voice.ckpt | voice.pth" });
selectFor(voiceProps).props.onChange("Style-Bert-VITS2-JPEXTRA");
assert.equal(voiceSelection.model, "Elaina/stale", "rendering/reselecting must not silently replace saved weights");

const unavailable = renderToStaticMarkup(React.createElement(ModelRouteSelect, chooser("vision_primary")));
assert.match(unavailable, /当前绑定，未在列表中/);
assert(unavailable.includes(`data-value="${modelChoiceValue("Unsaved", "brand-new-model").replaceAll('"', "&quot;")}"`), "the unavailable bound route stays the selected value");
runtimeConfig = { ...runtimeConfig, providers: { ...runtimeConfig.providers, Unsaved: newConnection } };
render();
await tick();

const { sanitizeCustomNavigationConfig } = load("src/UI/Settings/useNavigationConfig.ts");
const migrated = sanitizeCustomNavigationConfig({
  chapters: [{ tabs: ["providers", "models", "preferences"] }, { tabs: ["models", "memory"] }],
  tabs: { models: { customLabel: "思考回路" } },
});
assert.deepEqual(migrated.chapters.flatMap((chapter) => chapter.tabs), ["models", "preferences", "memory"]);
assert.equal(migrated.tabs.models.customLabel, "魔力回路");
const { DEFAULT_CHAPTERS, TAB_DEFINITIONS } = load("src/UI/Settings/settingsNavigation.ts");
assert.equal(DEFAULT_CHAPTERS.flatMap((chapter) => chapter.tabs).filter((tab) => tab === "models").length, 1);
assert.equal(TAB_DEFINITIONS.models.label, "魔力回路");

const { SettingsTabGeneral } = pure("src/UI/Settings/SettingsTabGeneral.tsx");
const html = renderToStaticMarkup(React.createElement(SettingsTabGeneral, {
  tab: "models", runtimeConfig, registeredProviders: [], registeredCapabilities: [], catalogLoading: false,
  syncingAll: false, syncingState: {}, ttsProviderMatrix: [], ttsActivationState: null,
  catalogEntryFor: () => newEntry, getTtsCatalogEntry: () => undefined,
  onRouteModelGroups: (key) => render().routeModelGroups(key), onRouteModelOptions: () => ["brand-new-model"],
}));
assert.match(html, /接口地址/);
assert.match(html, /主推理核心/);
assert.match(html, /绘图模型/);
assert.match(html, /data-name="image_primary_model"/);
render().updateRoute("image_primary", { provider: "Unsaved", model: "drawing-model" });
assert.deepEqual(runtimeConfig.image_primary, { provider: "Unsaved", model: "drawing-model" });
render().updateRoute("image_primary", { provider: "", model: "" });
assert.deepEqual(runtimeConfig.image_primary, { provider: "", model: "" });
assert.match(html, /https:\/\/api.deepseek.com\/models/);
assert.match(html, /type="password"/);
assert.match(html, /data-name="vision_primary_model"/);
assert(render().routeModelGroups("vision_primary").some((group) => group.provider === "Unsaved"), "the route select offers the unsaved connection");
assert.match(html, />不启用</, "a disabled optional route shows its empty choice");
assert.doesNotMatch(html, /name="(?:vision_primary|asr_primary|tts_primary)_provider"|<datalist/);

// Lumos roles: unassigned roles follow the chat model and say so.
assert.match(html, /Lumos 模型分工/);
for (const key of ["agent_primary", "memory_primary", "narrative_primary"]) {
  assert.match(html, new RegExp(`data-name="${key}_model"`), `${key} is editable`);
}
assert.equal((html.match(/>跟随主推理核心</g) ?? []).length, 3, "each unassigned role shows that it follows the chat model");
assert.equal((html.match(/>跟随主模型</g) ?? []).length, 3, "unassigned roles are labelled, not 未启用");
assert.match(html, /在线 · 影响回复速度/);
assert.match(html, /后台 · 可选经济模型/);
assert.doesNotMatch(html, /1 · |2 · /, "section headings are unnumbered");
render().updateRoute("memory_primary", { provider: "MultimodelAPI", model: "cheap-memory" });
assert.deepEqual(runtimeConfig.memory_primary, { provider: "MultimodelAPI", model: "cheap-memory" });
render().updateRoute("memory_primary", { provider: "", model: "" });
assert.deepEqual(runtimeConfig.memory_primary, { provider: "", model: "" }, "a role can return to following");
{
  const { rebindProviderRoutes } = pure("src/Service/settings/modelRoutePolicy.ts");
  const rebound = rebindProviderRoutes({ ...runtimeConfig, narrative_primary: { provider: "Old", model: "story" } }, "Old", "New");
  assert.equal(rebound.narrative_primary.provider, "New", "provider rename carries role routes");
}

// Local speech synthesis keeps both real Style-Bert models and explicit GPT pairs.
render().mergeTtsCatalog([
  { type: "style-bert", provider: "Style-Bert-VITS2-JPEXTRA", models: ["voice-a", "voice-b"], supported_languages: ["ja"], is_ready: true },
  { type: "gpt-sovits", provider: "GPT-SoVITS-V2ProPlus", gpt_weights: ["voice.ckpt"], sovits_weights: ["voice.pth"],
    default_or_recommended_pair: ["voice.ckpt", "voice.pth"], supported_languages: ["ja"], is_ready: true, missing_folders: [] },
]);
const speechGroups = render().routeModelGroups("tts_primary");
assert.deepEqual(speechGroups.find((group) => group.provider === "Style-Bert-VITS2-JPEXTRA").models.map((model) => model.id), ["voice-a", "voice-b"]);
assert.equal(speechGroups.find((group) => group.provider === "GPT-SoVITS-V2ProPlus").models[0].id, "voice.ckpt | voice.pth");
render().updateRoute("tts_primary", { provider: "Style-Bert-VITS2-JPEXTRA", model: "voice-b" });
assert.equal(runtimeConfig.tts_primary.model, "voice-b", "an explicit selection must not be replaced with the recommended model");

// Execute actual input callbacks. Disabled routes must never request hardware or commands.
const mediaHarness = hookHarness();
const mediaCalls = [];
const deviceRequests = [];
Object.defineProperty(globalThis, "navigator", { configurable: true, value: { mediaDevices: {
  getUserMedia: (constraints) => { mediaCalls.push(constraints); const pending = deferred(); deviceRequests.push(pending); return pending.promise; },
} } });
const mediaLoad = loader({ react: mediaHarness.api, "./audio": { blobTo16kPcm: async () => new Uint8Array(3200) },
  "./commandBus": { commandBus: new Proxy({}, { get: (_, name) => () => { mediaCalls.push(name); throw new Error("unexpected command"); } }) },
});
const { useCompanionInputMedia } = mediaLoad("src/Service/useCompanionInputMedia.ts");
let mediaConfig = { vision_primary: { provider: "", model: "" }, asr_primary: { provider: "", model: "" } };
const renderMedia = () => mediaHarness.render(() => useCompanionInputMedia({ runtimeConfig: mediaConfig,
  onStopAudio: () => {}, setStatusText: () => {}, showSystemNotice: notice,
}));
let media = renderMedia();
await media.handleDesktopVision(false);
await media.toggleCamera();
await media.captureCameraFrame();
await media.toggleMicRecording();
assert.deepEqual(mediaCalls, [], "disabled perception must not capture, request devices, or invoke commands");
mediaConfig = { vision_primary: { provider: "p", model: "v" }, asr_primary: { provider: "p", model: "a" } };
media = renderMedia();
const cameraPending = media.toggleCamera();
const microphonePending = media.toggleMicRecording();
assert.deepEqual(mediaCalls, [{ video: true, audio: false }, { audio: true }]);
mediaConfig = { vision_primary: { provider: "", model: "" }, asr_primary: { provider: "", model: "" } };
renderMedia();
// Even a quick re-enable cannot resurrect an old permission request.
mediaConfig = { vision_primary: { provider: "p", model: "v" }, asr_primary: { provider: "p", model: "a" } };
renderMedia();
let stopped = 0;
deviceRequests.forEach((request) => request.resolve({ getTracks: () => [{ stop: () => stopped++ }] }));
await Promise.all([cameraPending, microphonePending]);
assert.equal(stopped, 2);
assert.equal(renderMedia().cameraOpen, false);
assert.equal(renderMedia().micActive, false);
assert.equal(mediaCalls.length, 2, "late permissions must not start a recorder or call a provider");

// Disabling active devices stops their tracks and discards any recorded content.
globalThis.window = { setTimeout };
globalThis.MediaRecorder = class {
  static isTypeSupported() { return true; }
  state = "inactive";
  mimeType = "audio/webm";
  start() { this.state = "recording"; }
  stop() { this.state = "inactive"; queueMicrotask(() => this.onstop?.()); }
};
media = renderMedia();
const openCamera = media.toggleCamera();
const startMic = media.toggleMicRecording();
let activeStops = 0;
deviceRequests.slice(2).forEach((request) => request.resolve({ getTracks: () => [{ stop: () => activeStops++ }] }));
await Promise.all([openCamera, startMic]);
assert.equal(renderMedia().micActive, true);
assert.equal(renderMedia().cameraOpen, true);
mediaConfig = { vision_primary: { provider: "", model: "" }, asr_primary: { provider: "", model: "" } };
renderMedia();
await tick();
assert.ok(activeStops >= 2);
assert.equal(renderMedia().micActive, false);
assert.equal(renderMedia().cameraOpen, false);
assert.ok(mediaCalls.every((call) => typeof call !== "string"), "disabling active media must not send it to any model");
console.log("Magic Circuit executable regressions passed: source isolation, grouped selection, optional routes, Lumos role routes, media guards/races, refresh, persistence payloads and rendering.");


// Provider mutations must keep every persisted route, including optional backup
// speech, consistent without mutating the previous settings snapshot.
const providerEvents = [];
const providerLoad = loader({ "./useProviderSetup": { useProviderSetup: () => async () => {} }, "../commandBus": { commandBus: {
  renameProviderModels: async (from, to) => providerEvents.push(["rename", from, to]),
  removeProviderModels: async (name) => providerEvents.push(["remove", name]),
} } });
const { useProviderSettings } = providerLoad("src/Service/settings/providerSettings.ts");
for (const backup of [undefined, null, { provider: "Old", model: "voice", thinking_mode: "disabled" }]) {
  const original = {
    providers: { Old: oldConnection, Other: newConnection },
    reason_primary: { provider: "Old", model: "reason" },
    reason_backup: { provider: "Other", model: "backup" },
    vision_primary: { provider: "", model: "" },
    asr_primary: { provider: "Old", model: "listen" },
    tts_primary: { provider: "Old", model: "speak" },
    ...(backup === undefined ? {} : { tts_backup: backup }),
  };
  let settings = original;
  const providerModel = () => useProviderSettings({
    runtimeConfig: settings,
    setRuntimeConfig: (update) => { settings = update(settings); },
    showSystemNotice: (message) => assert.fail(message),
    onCatalogChanged: async () => {}, confirmAction: async () => true,
  });
  providerModel().renameProvider("Old", "New");
  assert.equal(settings.providers.New, oldConnection);
  assert.equal(settings.providers.Old, undefined);
  for (const key of ["reason_primary", "asr_primary", "tts_primary"]) {
    assert.equal(settings[key].provider, "New");
    assert.equal(original[key].provider, "Old");
  }
  assert.equal(settings.reason_backup, original.reason_backup);
  assert.deepEqual(settings.tts_backup, backup ? { ...backup, provider: "New" } : backup);
  await providerModel().deleteProvider("New");
  for (const key of ["reason_primary", "asr_primary", "tts_primary"]) {
    assert.equal(settings[key].provider, "");
    assert.equal(settings[key].model, original[key].model);
  }
  assert.deepEqual(settings.tts_backup, backup ? { ...backup, provider: "" } : backup);
  assert.equal(original.tts_backup, backup);
  assert.equal(settings.reason_backup, original.reason_backup);
}
await tick();
assert.deepEqual(providerEvents, Array.from({ length: 3 }, () => [["rename", "Old", "New"], ["remove", "New"]]).flat());

// Arbitrary model names are classified solely by the backend capability list.
const capabilityHarness = hookHarness();
const capabilityEntry = {
  ...newEntry,
  models: [
    { id: "arbitrary-a", capabilities: ["capability.text_generation"] },
    { id: "arbitrary-b", capabilities: ["capability.vision_analysis"] },
    { id: "arbitrary-c", capabilities: ["capability.speech_recognition"] },
  ],
};
const capabilityLoad = loader({ react: capabilityHarness.api, "../commandBus": { commandBus: {
  getModelCatalog: async () => ({ version: 1, providers: { Test: capabilityEntry } }),
} } });
const capabilitySettings = capabilityLoad("src/Service/settings/modelSettings.ts").useModelSettings;
const capabilityConfig = {
  providers: { Test: newConnection }, companion: {},
  ...Object.fromEntries(["reason_primary", "reason_backup", "vision_primary", "asr_primary", "tts_primary"].map((key) => [key, { provider: "Test", model: "" }])),
};
const capabilityRender = () => capabilityHarness.render(() => capabilitySettings({
  runtimeConfig: capabilityConfig, registeredProviders: [], setRuntimeConfig: () => {}, showSystemNotice: (message) => assert.fail(message),
}));
for (const deadline = Date.now() + 3000; Date.now() < deadline && !capabilityRender().catalogEntryFor("Test");) await new Promise((resolve) => setTimeout(resolve, 5));
assert.ok(capabilityRender().catalogEntryFor("Test"));
for (const [route, matching, label] of [
  ["reason_primary", "arbitrary-a", "文本生成"], ["reason_backup", "arbitrary-a", "文本生成"],
  ["vision_primary", "arbitrary-b", "视觉理解"], ["asr_primary", "arbitrary-c", "语音听写"],
]) {
  const current = capabilityRender();
  const group = current.routeModelGroups(route).find((entry) => entry.provider === "Test");
  assert.equal(group.models[0].id, matching);
  assert.equal(group.models[0].warning, undefined);
  assert.equal(current.routeModelOptions(route)[0], matching);
  const warnings = current.routeModelWarnings(route);
  assert.equal(warnings[matching], undefined);
  for (const candidate of capabilityEntry.models.filter((entry) => entry.id !== matching)) {
    assert.equal(warnings[candidate.id], `可能不支持${label}`);
  }
}
console.log("provider rebinding and shared capability policy checks passed");

// Voice runtime settings must follow the selected engine, including A/B/A races.
const modeHarness = hookHarness();
const styleService = "style-bert-vits2-jpextra";
const gptService = "gpt-sovits-v2proplus";
const modeReads = { [styleService]: deferred(), [gptService]: deferred() };
const modeCalls = [];
const modeStatus = (service, mode = "balanced") => ({
  service, available: true, unavailable_reason: null, online: true,
  policy: { saved_mode: mode, requested_mode: mode, effective_mode: mode,
    performance_available: true, reason: null, override_mode: null },
  running_mode: mode, running_reason: null, restart_required: false, restart_available: true,
});
const modeBus = {
  getVoiceRuntimeMode(service) { modeCalls.push(["read", service]); return modeReads[service].promise; },
  async setVoiceRuntimeMode(mode, service) { modeCalls.push(["save", service, mode]); return modeStatus(service, mode); },
  async restartTtsService(service) { modeCalls.push(["restart", service]); },
};
const { useVoiceRuntimeModeSettings } = loader({ react: modeHarness.api, "../commandBus": { commandBus: modeBus } })(
  "src/Service/settings/voiceRuntimeModeSettings.ts",
);
const renderModeHook = () => modeHarness.render(() => useVoiceRuntimeModeSettings(() => {}));
const modeActions = renderModeHook();
const readStyle = modeActions.refresh(styleService);
const readGpt = modeActions.refresh(gptService);
const readStyleAgain = modeActions.refresh(styleService);
await tick();
assert.deepEqual(modeCalls, [["read", styleService], ["read", gptService]]);
modeReads[styleService].resolve(modeStatus(styleService));
await Promise.all([readStyle, readStyleAgain]);
modeReads[gptService].resolve(modeStatus(gptService));
await readGpt;
assert.equal(renderModeHook().status.service, styleService);
assert.equal(renderModeHook().busy, false);
await modeActions.save("performance", gptService);
assert.deepEqual(modeCalls.at(-1), ["save", gptService, "performance"]);
modeBus.getVoiceRuntimeMode = async (service) => modeStatus(service, "performance");
await modeActions.restart(gptService);
assert.deepEqual(modeCalls.at(-1), ["restart", gptService]);
const { VoiceRuntimeModeSettings } = pure("src/UI/Settings/VoiceRuntimeModeSettings.tsx");
const renderMode = (service, status) => renderToStaticMarkup(React.createElement(VoiceRuntimeModeSettings, {
  service, serviceBusy: false, settings: { ...renderModeHook(), status },
}));
assert.match(renderMode(gptService, modeStatus(gptService, "performance")), /已保存：性能/);
assert.doesNotMatch(renderMode(gptService, modeStatus(styleService, "performance")), /已保存：性能/);
console.log("Voice runtime modes passed: per-engine save/restart, A/B/A completion order, stale status isolation.");
