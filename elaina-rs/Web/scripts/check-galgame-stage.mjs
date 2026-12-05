import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const root = fileURLToPath(new URL("..", import.meta.url));
const require = createRequire(import.meta.url);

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
      compilerOptions: {
        module: ts.ModuleKind.CommonJS,
        target: ts.ScriptTarget.ES2020,
        jsx: ts.JsxEmit.ReactJSX,
        esModuleInterop: true,
      },
    }).outputText;
    new Function("require", "module", "exports", output)((id) => {
      if (id in overrides) return overrides[id];
      return id.startsWith(".") ? load(resolve(dirname(path), id)) : require(id);
    }, module, module.exports);
    return module.exports;
  }
  return (path) => load(resolve(root, path));
}

const load = loader();
const {
  createInitialMoodInertiaState,
  moodHoldDurationSec,
  resolveCameraTargetZoom,
  resolveEyeVariantForMood,
  resolveManpuForMoodAndMotion,
  stepMoodInertia,
} = load("src/components/MascotCanvas/MotionController.ts");
const { parseCompanionBeatEvent } = load("src/Service/companionBeatEvents.ts");

// 1. Eye variants & manpu mappings
assert.equal(resolveEyeVariantForMood("Deadpan"), "jitome");
assert.equal(resolveEyeVariantForMood("Curious"), "starry");
assert.equal(resolveEyeVariantForMood("Embarrassed"), "avert");
assert.equal(resolveEyeVariantForMood("Smug"), "closed_smug");
assert.equal(resolveEyeVariantForMood("Normal"), "normal");

assert.equal(resolveManpuForMoodAndMotion("Smug", "action_puff_proud"), "sparkle");
assert.equal(resolveManpuForMoodAndMotion("Sigh", "action_sigh_sink"), "sweat_drop");
assert.equal(resolveManpuForMoodAndMotion("Deadpan", "action_head_tilt"), "dark_lines");
assert.equal(resolveManpuForMoodAndMotion("Angry", "none"), "anger_vein");

assert.equal(resolveCameraTargetZoom("close_up", "Normal"), 1.16);
assert.equal(resolveCameraTargetZoom("focus_speaker", "Normal"), 1.06);
assert.equal(resolveCameraTargetZoom("wide", "Normal"), 0.94);
assert.equal(resolveCameraTargetZoom(undefined, "Excited"), 1.08);

// 2. Mood inertia hold + exponential blush decay + immediate override
assert.equal(moodHoldDurationSec("Embarrassed"), 35);
assert.equal(moodHoldDurationSec("Deadpan"), 30);
assert.equal(moodHoldDurationSec("Smug"), 25);

let state = createInitialMoodInertiaState("Normal");
state = stepMoodInertia(state, "Embarrassed", "close_up", "action_flinch", 10.0, 0.5);
assert.equal(state.activeMood, "Embarrassed");
assert.equal(state.activeManpu, "sweat_drop");
assert(state.residualBlush > 0.5, "embarrassed should surge blush");

// Incoming Normal within the 35s hold window preserves activeMood and warm blush
const after10s = stepMoodInertia(state, "Normal", "close_up", "Idle", 20.0, 1.0);
assert.equal(after10s.activeMood, "Embarrassed");
assert(after10s.residualBlush >= state.residualBlush && after10s.residualBlush > 0.64);

// Elapsed past 35s window drops back to Normal and decays residual blush exponentially
const expired = stepMoodInertia(after10s, "Normal", "center", "Idle", 46.0, 1.0);
assert.equal(expired.activeMood, "Normal");
assert(expired.residualBlush < after10s.residualBlush && expired.residualBlush > 0.65);

// New expressive mood overrides immediately
const overridden = stepMoodInertia(after10s, "Smug", "center", "action_puff_proud", 21.0, 0.2);
assert.equal(overridden.activeMood, "Smug");
assert.equal(overridden.activeManpu, "sparkle");

// 3. CompanionBeat optional Galgame & prosody fields + strict unknown rejection
const validEvent = {
  id: "evt-galgame-1",
  source: "engine.dialogue",
  kind: "output_delta",
  status: "delta",
  correlation_id: "turn-galgame-1",
  payload: {
    domain: "dialogue",
    event: "companion_beat",
    session_id: "default",
    surface_mode: "companion",
    beat: {
      schemaId: "elaina.companion-beat.v1",
      sequence: 1,
      sessionId: "default",
      turnId: "turn-galgame-1",
      spokenZh: "当然是我啦。",
      speech: "もちろん、私ですよ。",
      speechLanguage: "ja",
      emotion: "Smug",
      motion: "action_puff_proud",
      pauseAfterMs: 0,
      assistText: "得意げに胸を張って",
      prosodyAnchor: "smug_tease",
      styleWeight: 0.85,
      camera: "close_up",
      finalBeat: true,
    },
  },
};
const parsed = parseCompanionBeatEvent(validEvent);
assert(parsed, "expected extended CompanionBeat to parse cleanly");
assert.equal(parsed.beat.emotion, "Smug");
assert.equal(parsed.beat.assistText, "得意げに胸を張って");
assert.equal(parsed.beat.prosodyAnchor, "smug_tease");
assert.equal(parsed.beat.styleWeight, 0.85);
assert.equal(parsed.beat.camera, "close_up");

const badUnknown = structuredClone(validEvent);
badUnknown.payload.beat.bogusField = 123;
assert.equal(parseCompanionBeatEvent(badUnknown), null, "unknown beat field must be rejected");

console.log("Galgame stage inertia, manpu, eye variant, camera, and beat event checks passed.");
