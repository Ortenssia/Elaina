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
  for (const scenario of ["success", "failure", "interaction", "unmount"]) {
    const clock = fakeClock();
    globalThis.window = { ...clock, location: { hash: "", search: "" } };
    const hooks = hookHarness();
    const load = loadSource({ react: hooks.api });
    const { useShellPanelsBinding } = load("src/Service/useShellPanelsBinding.ts");
    const calls = []; let completions = 0;
    const props = {
      closePlatform() {}, onQuit() {}, launchMode: "dev",
      loadingSteps: [{ id: "tts", label: "TTS", status: "loading" }],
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
    props.loadingSteps[0].status = scenario === "failure" ? "error" : "done";
    render(); clock.advance(1000);
    assert.equal(calls.length, 0, "opening must wait for companion geometry as well");
    props.windowReady = true; render();
    if (scenario === "unmount") hooks.unmount();
    clock.advance(1000);
    assert.deepEqual(calls, scenario === "success" ? [opening] : [], "readiness, cancellation and cleanup must gate the exact opening");
    if (scenario !== "unmount") { render(); clock.advance(1000); assert.equal(calls.length, scenario === "success" ? 1 : 0); hooks.unmount(); }
  }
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
    audio: {}, bubbles: { clearBubbleTimer: () => { clearCount++; } },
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

checkReadinessGate();
checkLoadingCompletion(false);
checkLoadingCompletion(true);
await checkWelcomeIdentityAndLifetime();
console.log("Startup opening identity and completion checks passed.");
