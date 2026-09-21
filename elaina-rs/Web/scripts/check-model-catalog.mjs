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
// Await source hashing as well as command promises.
for (let i = 0; i < 20 && !render().catalogEntryFor("MultimodelAPI"); i++) await tick();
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
  onRouteProviderOptions: () => ["Unsaved"], onRouteModelOptions: () => ["brand-new-model"], onRouteModelWarnings: () => ({}),
}));
assert.match(html, /接口地址/);
assert.match(html, /主推理核心/);
assert.match(html, /https:\/\/api.deepseek.com\/models/);
assert.match(html, /type="password"/);
console.log("Magic Circuit executable regressions passed: draft refresh, source isolation, inventory, races, batch, navigation migration, unified rendering.");
