import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import ts from 'typescript';

const source = readFileSync(new URL('../src/Renderer/PsdSample/AnimationRuntime.ts', import.meta.url), 'utf8');
const compiled = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS } });
const exports = {};
new Function('exports', compiled.outputText)(exports);
const { AnimationRuntime } = exports;
const input = { state: 'idle', mood: 'Normal', mouth: 0 };
const advance = (runtime, seconds, value = input, fps = 120) => {
  for (let t = 0; t < seconds - 1e-8; t += 1 / fps) runtime.step(Math.min(1 / fps, seconds - t), value);
  return runtime.pose;
};

const runtime = new AnimationRuntime();
assert.equal(runtime.playAction(1, 'action_wink'), true);
advance(runtime, 0.3);
assert.ok(runtime.pose.eyeLeft < 0.1, 'Wink closes the selected eye');
assert.ok(runtime.pose.eyeRight > 0.9, 'Wink preserves the other eye');
assert.equal(runtime.playAction(1, 'action_wink'), false, 'Duplicate delivery is idempotent');
advance(runtime, 1);
assert.ok(runtime.pose.eyeLeft > 0.98, 'Eye reopens after a completed action');
assert.equal(runtime.playAction(2, 'action_wink'), true, 'Same action with a new identity replays');
advance(runtime, 0.3);
assert.ok(runtime.pose.eyeLeft < 0.1);
assert.equal(runtime.actionCount, 2);

const interrupted = new AnimationRuntime();
interrupted.playAction('tilt', 'tilt_head'); advance(interrupted, 0.4);
const before = interrupted.pose.headRoll;
assert.ok(before > 0.045);
interrupted.playAction('shake', 'shake_head');
assert.equal(interrupted.pose.headRoll, before, 'Receiving a new gesture cannot reset the current pose');
interrupted.step(1 / 144, input);
assert.ok(Math.abs(interrupted.pose.headRoll - before) < 0.006, 'Interruption remains continuous');
advance(interrupted, 2);
assert.ok(Math.abs(interrupted.pose.headRoll) < 0.001);
assert.equal(interrupted.activeAction, null);
assert.equal(interrupted.playAction('unknown', 'action_unsupported'), false);
assert.equal(interrupted.unsupportedAction, 'action_unsupported', 'Unsupported gestures are explicit, not generic bobs');

for (const fps of [30, 60, 144]) {
  const a = new AnimationRuntime();
  a.playAction('test', 'tilt_head');
  advance(a, 0.5, { ...input, mouth: 0.8, gaze: { x: 0.8, y: 0.4 } }, fps);
  const b = new AnimationRuntime(); b.playAction('test', 'tilt_head');
  advance(b, 0.5, { ...input, mouth: 0.8, gaze: { x: 0.8, y: 0.4 } }, 240);
  for (const key of Object.keys(a.pose)) assert.ok(Math.abs(a.pose[key] - b.pose[key]) < 0.012, `${key} differs at ${fps} Hz`);
  advance(a, 1, input, fps);
  assert.ok(a.pose.mouth < 0.001, 'Stopped speech settles to a closed mouth');
}
const bounded = new AnimationRuntime();
advance(bounded, 1, { ...input, mouth: Infinity, gaze: { x: NaN, y: 1e9 }, overrides: { headRoll: 100, eyeLeft: -100 } });
assert.ok(Object.values(bounded.pose).every(Number.isFinite));
assert.ok(bounded.pose.headRoll <= 0.09 && bounded.pose.eyeLeft >= 0);
const frozen = JSON.stringify(bounded.pose); bounded.step(0, input);
assert.equal(JSON.stringify(bounded.pose), frozen, 'Paused clocks do not progress');
const resumed = bounded.time; bounded.step(1000, input);
assert.ok(bounded.time - resumed <= 0.100001, 'Resume gaps are bounded');
console.log('PSD animation checks passed: replay, idempotency, interruption, eye independence, speech stop, 30/60/144 Hz, bounds, pause/resume.');
