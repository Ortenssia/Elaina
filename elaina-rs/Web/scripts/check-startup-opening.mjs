import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const root = fileURLToPath(new URL("..", import.meta.url));
const require = createRequire(import.meta.url);
const opening = {
  zh: "动态开场白：完整的中文句子。",
  ja: "動的なオープニングを最後まで読みます。",
  en: "A complete dynamic opening.",
  mood: "Proud",
  source: "dynamic",
};

function loadSource(overrides) {
  const cache = new Map();
  const load = (file) => {
    file = resolve(file);
    if (!existsSync(file)) file += existsSync(`${file}.ts`) ? ".ts" : ".tsx";
    if (cache.has(file)) return cache.get(file).exports;
    const module = { exports: {} };
    cache.set(file, module);
    const source = ts.transpileModule(readFileSync(file, "utf8"), {
      fileName: file,
      compilerOptions: {
        module: ts.ModuleKind.CommonJS,
        target: ts.ScriptTarget.ES2020,
        jsx: ts.JsxEmit.ReactJSX,
        esModuleInterop: true,
      },
    }).outputText;
    new Function("require", "module", "exports", source)((id) => {
      if (id in overrides) return overrides[id];
      return id.startsWith(".") ? load(resolve(dirname(file), id)) : require(id);
    }, module, module.exports);
    return module.exports;
  };
  return (relative) => load(resolve(root, relative));
}

function fakeClock() {
  let now = 0;
  let serial = 0;
  const timers = new Map();
  return {
    now: () => now,
    setTimeout(fn, delay) {
      const id = ++serial;
      timers.set(id, { fn, due: now + delay });
      return id;
    },
    clearTimeout(id) { timers.delete(id); },
    advance(ms) {
      const end = now + ms;
      while (true) {
        const next = [...timers].filter(([, value]) => value.due <= end)
          .sort((a, b) => a[1].due - b[1].due)[0];
        if (!next) break;
        now = next[1].due;
        timers.delete(next[0]);
        next[1].fn();
      }
      now = end;
    },
  };
}

function hookHarness() {
  const slots = [];
  let cursor = 0;
  let pending = [];
  const api = {
    useState(initial) {
      const index = cursor++;
      if (!(index in slots)) slots[index] = typeof initial === "function" ? initial() : initial;
      return [slots[index], (next) => {
        slots[index] = typeof next === "function" ? next(slots[index]) : next;
      }];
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
        pending.push(() => { slots[index].cleanup = fn(); });
      }
    },
    useCallback(fn, deps) {
      const index = cursor++;
      const previous = slots[index];
      if (!previous || deps.some((dep, i) => !Object.is(dep, previous.deps[i]))) {
        slots[index] = { deps, value: fn };
      }
      return slots[index].value;
    },
  };
  return {
    api,
    unmount() { slots.forEach(slot => slot?.cleanup?.()); },
    render(fn) {
      cursor = 0;
      const tree = fn();
      const effects = pending;
      pending = [];
      effects.forEach((effect) => effect());
      return tree;
    },
  };
}

function descendants(node) {
  if (Array.isArray(node)) return node.flatMap(descendants);
  if (!node || typeof node !== "object") return [];
  return [node, ...descendants(node.props?.children)];
}

function checkLoadingCompletion(skip) {
  const clock = fakeClock();
  globalThis.window = clock;
  globalThis.window.location = { hash: "", search: "" };
  const hooks = hookHarness();
  const load = loadSource({
    react: hooks.api,
    "react/jsx-runtime": {
      jsx: (type, props) => ({ type, props }),
      jsxs: (type, props) => ({ type, props }),
      Fragment: "fragment",
    },
    "@tauri-apps/api/window": { getCurrentWindow: () => ({ startDragging: async () => {} }) },
    "@tauri-apps/api/core": { convertFileSrc: (path) => path },
    "../Service/commandBus": { commandBus: { getAvatarPath: async () => "avatar.png" } },
    "../Service/openingGenerator": { warmupOpeningPool: () => {}, getRandomOpening: () => opening },
    "./Loading/LoadingAnimation": { LoadingStyles: () => null },
    "./Loading/LoadingSteps": { LoadingSteps: () => null },
  });
  const LoadingScreen = load("src/UI/LoadingScreen.tsx").default;
  const calls = [];
  const props = {
    actions: { onAnimationEnd: (selected) => calls.push(selected) },
    model: { steps: [{ id: "boot", label: "boot", status: "done" }], visible: true, launchMode: "dev" },
  };
  hooks.render(() => LoadingScreen(props));
  const tree = hooks.render(() => LoadingScreen(props));
  if (skip) {
    const button = descendants(tree).find((node) => node.type === "button");
    assert(button, "developer skip button should be present");
    button.props.onClick();
    button.props.onClick();
  }
  clock.advance(2000);
  assert.deepEqual(calls, [opening], "loading must finish once with the exact selected opening");
}

function checkReadinessGate() {
  for (const scenario of ["success", "failure", "core_failure", "interaction", "unmount"]) {
    const clock = fakeClock();
    globalThis.window = { ...clock, location: { hash: "", search: "" } };
    const hooks = hookHarness();
    const load = loadSource({ react: hooks.api });
    const { useShellPanelsBinding } = load("src/Service/useShellPanelsBinding.ts");
    const calls = []; let completions = 0;
    const props = {
      closePlatform() {}, onQuit() {}, launchMode: "dev",
      loadingSteps: [{ id: "backend", label: "Core", status: "loading" },
        { id: "tts", label: "TTS", status: "loading", background: true },
        { id: "journey", label: "Journey", status: "loading", background: true }],
      loadingVisible: true, windowReady: false,
      setLoadingVisible(value) { props.loadingVisible = value; },
      showPlatform: false, showWelcomeBubble(value) { calls.push(value); },
      suppressWelcomeBubble: false, onLoadingComplete() { completions++; },
    };
    const render = () => hooks.render(() => useShellPanelsBinding(props));
    let panels = render();
    panels.loading.actions.onAnimationEnd(opening);
    panels.loading.actions.onAnimationEnd(opening);
    render(); clock.advance(60_000);
    assert.equal(completions, 1, "duplicate animation completion must be ignored");
    assert.equal(calls.length, 0, "skip must not bypass pending engine readiness");
    if (scenario === "interaction") { props.suppressWelcomeBubble = true; render(); props.suppressWelcomeBubble = false; }
    props.loadingSteps[0].status = scenario === "core_failure" ? "error" : "done";
    props.loadingSteps[1].status = scenario === "failure" ? "error" : "loading";
    render(); clock.advance(1000);
    assert.equal(calls.length, 0, "opening must wait for companion geometry as well");
    props.windowReady = true; render();
    if (scenario === "unmount") hooks.unmount();
    clock.advance(1000);
    const plays = scenario === "success" || scenario === "failure";
    assert.deepEqual(calls, plays ? [opening] : [], "optional work must not block text; core readiness, cancellation and cleanup still gate it");
    if (scenario !== "unmount") { render(); clock.advance(1000); assert.equal(calls.length, plays ? 1 : 0); hooks.unmount(); }
  }
}

function checkOpeningCache() {
  const stored = new Map();
  globalThis.window = { localStorage: {
    getItem: key => stored.get(key) ?? null,
    setItem: (key, value) => stored.set(key, value),
  } };
  const first = loadSource({})("src/Service/openingGenerator.ts");
  first.warmupOpeningPool();
  const serialized = [...stored.values()][0];
  const pool = JSON.parse(serialized);
  assert.equal(pool.length, 30);
  // A fresh module models another launch with the same WebView storage.
  const reloaded = loadSource({})("src/Service/openingGenerator.ts");
  reloaded.warmupOpeningPool();
  assert.equal([...stored.values()][0], serialized);
  for (let i = 0; i < 50; i++) {
    const selected = JSON.stringify(reloaded.getRandomOpening());
    assert(pool.some(item => JSON.stringify(item) === selected));
  }
  for (const corrupt of ["{", "[]", '[{"zh":"incomplete"}]', JSON.stringify(Array(31).fill(pool[0]))]) {
    stored.set("elaina.opening-pool.v1", corrupt);
    loadSource({})("src/Service/openingGenerator.ts").warmupOpeningPool();
    assert.equal(JSON.parse(stored.get("elaina.opening-pool.v1")).length, 30);
  }
  globalThis.window = { get localStorage() { throw Error("storage disabled"); } };
  assert(loadSource({})("src/Service/openingGenerator.ts").getRandomOpening().zh);
}

async function checkBootstrapBudget() {
  const realNow = Date.now;
  try {
    for (const scenario of ["pending", "hung", "terminal", "background"]) {
      const clock = fakeClock();
      Date.now = clock.now;
      globalThis.window = { ...clock, location: { hash: "", search: "" } };
      const hooks = hookHarness();
      let statusCalls = 0;
      const never = () => new Promise(() => {});
      const load = loadSource({ react: hooks.api,
        "./commandBus": { commandBus: {
          getLaunchMode: async () => "prod",
          getStatus: () => {
            statusCalls++;
            if (scenario === "background") return Promise.resolve({ mood: "Normal", level_description: "fixture" });
            if (scenario === "hung") return never();
            return Promise.reject(Error(scenario === "terminal" ? "Backend bootstrap failed: fixture database unavailable" : "App not bootstrapped"));
          },
          getLifeState: never,
          getRuntimeConfig: async () => ({ tts_primary: { provider: "fixture", model: "fixture" }, companion: { tts_speech_language: "ja" } }),
          lookupCachedSpeech: async () => ({ cached: [] }),
          getTtsServiceStatus: async () => [],
          prepareTtsService: never,
        } },
        "./offlineJourney": { selectStartupJourney: () => null },
        "./tts": { normalizeRuntimeConfig: value => value, ttsServiceIdForProvider: value => value },
      });
      const { useRuntimeBootstrap } = load("src/Service/useRuntimeBootstrap.ts");
      let notices = 0;
      const noop = () => {};
      const actions = { setCharacterState: noop, setLevelDesc: noop, setMascotMood: noop,
        setRuntimeConfig: noop, setStatusText: noop, setTtsServices: noop, showSystemNotice: () => notices++ };
      const render = () => hooks.render(() => useRuntimeBootstrap(actions));
      render();
      for (let elapsed = 0; elapsed <= 30_000; elapsed += 100) {
        for (let turn = 0; turn < 12; turn++) await Promise.resolve();
        if (elapsed < 30_000) clock.advance(100);
      }
      const result = render();
      if (scenario === "background") {
        assert(result.loadingSteps.filter(step => !step.background).every(step => step.status === "done"));
        assert.equal(result.loadingSteps.find(step => step.id === "tts").status, "loading");
        assert.equal(notices, 0);
      } else {
        assert(result.loadingSteps.every(step => step.status === "error"), "backend discovery must terminate by its 30-second budget");
        assert.equal(notices, 1);
        if (scenario === "terminal" || scenario === "hung") assert.equal(statusCalls, 1);
        else assert(statusCalls <= 60);
      }
      hooks.unmount();
    }
  } finally { Date.now = realNow; }
}

async function checkCachedSpeechDispatch() {
  let dispatched = 0;
  const { useCompanionVoice } = loadSource({
    "./audioSurfaceLease": { readAudioSurfaceOwner: () => "companion" },
    "./commandBus": { commandBus: { startSpeechSynthesisTracked: (_text, _mood, _route, _language, prepared) => {
      dispatched++; prepared("cached-speech"); return { completion: Promise.resolve() };
    } } },
  })("src/Service/useCompanionVoice.ts");
  const voice = useCompanionVoice({
    audio: { beginPlaybackIntent: () => 1, isPlaybackIntentCurrent: () => true,
      expectSpeech: () => true, clearExpectedSpeech() {}, transitionSpeechPlayback() {} },
    voiceEnabled: true, sessionId: "fixture", setStatusText() {}, showSystemNotice() {},
  });
  assert.equal(await voice.speakText(opening.ja, opening.mood), true);
  assert.equal(dispatched, 1, "cached speech must reach Rust without a frontend engine-start barrier");
}

async function checkWelcomeIdentityAndLifetime() {
  const clock = fakeClock();
  globalThis.window = clock;
  globalThis.window.location = { hash: "", search: "" };
  const load = loadSource({
    react: { useRef: (value) => ({ current: value }), useEffect: () => {} },
    "./audioSurfaceLease": { readAudioSurfaceOwner: () => "companion" },
    "../dialogues": {
      getRandomDialogue: () => ({}),
      getRandomHoverGreeting: () => ({}),
      getRandomLongHoverGreeting: () => ({}),
    },
    "./openingAudio": { lookupOpeningAudio: async () => [], openingVoiceText: item => item.ja },
  });
  const selected = opening;

  const { useCompanionInteractions } = load("src/Service/useCompanionInteractions.ts");
  let shown;
  let spoken;
  let hideCount = 0;
  let clearCount = 0;
  let completeSpeech;
  const speechCompletion = new Promise((resolve) => { completeSpeech = resolve; });
  const interactions = useCompanionInteractions({
    audio: { beginPlaybackIntent: () => 1, isPlaybackIntentCurrent: () => true }, bubbles: { clearBubbleTimer: () => { clearCount++; } },
    dialogueStream: {
      replaceText: (...values) => { shown = values; },
      currentText: () => shown?.[0] ?? "",
    },
    submissionLocked: false, intimacy: 0,
    runtimeConfig: { companion: { tts_speech_language: "ja" } },
    showPlatform: false, statusText: "ready", voiceEnabled: true, windowHovered: false,
    scheduleBubbleHide: () => { hideCount++; },
    setCurrentMood: () => {}, setIntimacy: () => {}, setMascotMood: () => {},
    setMotionGroup: () => {}, setStatusText: () => {},
    speakText: (text, mood) => { spoken = { text, mood }; return speechCompletion; },
    settingsOpen: false, mediaBusy: false, visualRoastGrant: null,
    showNotice: () => {}, setCaptureSuppressed: () => {}, submitUserPrompt: async () => true,
  });
  interactions.showWelcomeBubble(selected);
  for (let i = 0; i < 5; i++) await Promise.resolve();
  assert.deepEqual(shown, [opening.zh, opening.ja, opening.en]);
  assert.deepEqual(spoken, { text: opening.ja, mood: opening.mood });
  assert.equal(clearCount, 1);
  clock.advance(60_000);
  assert.equal(hideCount, 0, "cold synthesis must not hide the opening before playback completes");
  completeSpeech(true);
  await speechCompletion;
  await Promise.resolve();
  assert.equal(hideCount, 0, "command dispatch is not playback completion");
}

async function checkPreparedOpeningAudio() {
  const clock = fakeClock();
  globalThis.window = clock;
  let rows = [];
  const candidates = [opening, { ...opening, ja: "キャッシュされた開場白です。", zh: "有缓存的开场白。" }];
  const prepared = [];
  const load = loadSource({
    "./commandBus": { commandBus: {
      lookupCachedSpeech: async (texts, language) => {
        assert.equal(language, "ja"); assert.deepEqual(texts.map(item => item.text), candidates.map(item => item.ja));
        return { cached: rows };
      },
      prepareCachedSpeech: async (...args) => { prepared.push(args); },
    } },
    "./openingGenerator": { getOpeningPool: () => candidates, getRandomOpening: () => opening },
  });
  const audio = load("src/Service/openingAudio.ts");
  assert.equal(await audio.selectCachedOpening("ja"), opening, "empty cache retains text fallback");
  rows = [{ index: 1, wav_path: "prepared.wav" }, { index: 100, wav_path: "wrong.wav" }];
  assert.equal(await audio.selectCachedOpening("ja"), candidates[1], "startup must choose only a validated cached candidate");
  await audio.prepareOpeningReserve("ja", candidates[1], () => false);
  assert.deepEqual(prepared, [[candidates[1].ja, candidates[1].mood, "ja"]]);
  await audio.prepareOpeningReserve("ja", opening, () => true);
  assert.equal(prepared.length, 1, "unmount must stop reserve preparation");
  const hung = loadSource({ "./commandBus": { commandBus: { lookupCachedSpeech: () => new Promise(() => {}) } } })("src/Service/openingAudio.ts");
  const deadline = assert.rejects(hung.lookupOpeningAudio([opening], "ja"), /timed out/);
  clock.advance(1000);
  await deadline;

  for (const scenario of ["cached", "superseded", "different_surface", "muted"]) {
    let played = 0, synthesized = 0, finish, status;
    const hides = [];
    const { useCompanionInteractions } = loadSource({
      react: { useRef: value => ({ current: value }), useEffect() {} },
      "./audioSurfaceLease": { readAudioSurfaceOwner: () => scenario === "different_surface" ? "stardust" : "companion" },
      "./openingAudio": { lookupOpeningAudio: async () => [{ index: 0, wav_path: "prepared.wav" }], openingVoiceText: item => item.ja },
      "../dialogues": {},
    })("src/Service/useCompanionInteractions.ts");
    const interactions = useCompanionInteractions({
      audio: { beginPlaybackIntent: () => 7, isPlaybackIntentCurrent: () => scenario !== "superseded",
        playWav: (path, callbacks) => { assert.equal(path, "prepared.wav"); assert.equal(callbacks.intentEpoch, 7); played++; finish = callbacks.onCompleted; } },
      bubbles: { clearBubbleTimer() {} }, dialogueStream: { replaceText() {}, currentText: () => opening.zh },
      runtimeConfig: { companion: { tts_speech_language: "ja" } }, voiceEnabled: scenario !== "muted",
      scheduleBubbleHide: ms => hides.push(ms), setStatusText: next => { status = next; },
      speakText: async () => { synthesized++; return true; },
    });
    interactions.showWelcomeBubble(opening);
    for (let i = 0; i < 5; i++) await Promise.resolve();
    assert.equal(synthesized, 0, "prepared audio must not enter incremental inference");
    assert.equal(played, scenario === "cached" ? 1 : 0);
    if (finish) { assert.equal(status, "speaking"); finish(); assert.equal(status, "ready"); assert.deepEqual(hides, [1500]); }
    if (scenario === "muted") assert.deepEqual(hides, [12000]);
  }
}

async function checkHandbookCloseCoordination() {
  for (const cancelled of [false, true]) {
    const steps = [];
    const { useSettingsPanelBinding } = loadSource({
      react: { useCallback: fn => fn },
      "./useSettingsController": { MODEL_PRESETS: {} },
      "./lumosHandbook": { requestMainHandbook: async request => { assert.deepEqual(request, { page: "journey" }); steps.push("navigate-main"); } },
    })("src/Service/useSettingsPanelBinding.ts");
    const binding = useSettingsPanelBinding({
      onClose: async beforeClose => { steps.push("save"); if (cancelled) return; await beforeClose?.(); steps.push("destroy-settings"); },
      settings: { autoSave: { state: {} } }, snapshot: {},
    });
    binding.actions.onOpenLumosHandbook();
    for (let i = 0; i < 5; i++) await Promise.resolve();
    assert.deepEqual(steps, cancelled ? ["save"] : ["save", "navigate-main", "destroy-settings"]);
  }
}

checkReadinessGate();
checkOpeningCache();
await checkBootstrapBudget();
await checkCachedSpeechDispatch();
checkLoadingCompletion(false);
checkLoadingCompletion(true);
await checkWelcomeIdentityAndLifetime();
await checkPreparedOpeningAudio();
await checkHandbookCloseCoordination();
console.log("Startup opening identity and completion checks passed.");
