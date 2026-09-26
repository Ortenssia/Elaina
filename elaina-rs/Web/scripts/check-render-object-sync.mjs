import assert from "node:assert/strict";
import {
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import ts from "typescript";
import "./check-alpha-hit-test.mjs";
import "./check-mascot-residency.mjs";
import "./check-camera-placement.mjs";

const sourcePath = fileURLToPath(
  new URL("../src/Renderer/RenderObjectSyncCoordinator.ts", import.meta.url),
);

const loadCoordinator = async (tempRoot) => {
  const source = readFileSync(sourcePath, "utf8");
  const result = ts.transpileModule(source, {
    fileName: sourcePath,
    reportDiagnostics: true,
    compilerOptions: {
      module: ts.ModuleKind.ES2022,
      target: ts.ScriptTarget.ES2022,
    },
  });
  const errors = (result.diagnostics ?? []).filter(
    (diagnostic) => diagnostic.category === ts.DiagnosticCategory.Error,
  );
  assert.equal(
    errors.length,
    0,
    ts.formatDiagnostics(errors, {
      getCanonicalFileName: (name) => name,
      getCurrentDirectory: () => process.cwd(),
      getNewLine: () => "\n",
    }),
  );
  const outputPath = join(tempRoot, "RenderObjectSyncCoordinator.mjs");
  writeFileSync(outputPath, result.outputText, "utf8");
  return import(`${pathToFileURL(outputPath).href}?run=${Date.now()}`);
};

const deferred = () => {
  let resolve;
  let reject;
  const promise = new Promise((resolvePromise, rejectPromise) => {
    resolve = resolvePromise;
    reject = rejectPromise;
  });
  return { promise, resolve, reject };
};

const flushTasks = () => new Promise((resolve) => setImmediate(resolve));

const tempRoot = mkdtempSync(join(tmpdir(), "elaina-render-sync-"));
try {
  const { LatestOnlySync } = await loadCoordinator(tempRoot);

  let now = 0;
  const heartbeatCalls = [];
  const heartbeatSync = new LatestOnlySync({
    keyOf: (value) => value,
    heartbeatMs: 5_000,
    now: () => now,
    dispatch: async (value) => {
      heartbeatCalls.push(value);
    },
  });
  for (let index = 0; index < 20; index += 1) {
    await heartbeatSync.submit("same");
    now += 250;
  }
  assert.deepEqual(heartbeatCalls, ["same"]);
  now = 5_000;
  await heartbeatSync.submit("same");
  assert.deepEqual(heartbeatCalls, ["same", "same"]);

  const latestCalls = [];
  const latestGates = [];
  let activeDispatches = 0;
  let maxActiveDispatches = 0;
  const latestSync = new LatestOnlySync({
    keyOf: (value) => value,
    heartbeatMs: 5_000,
    now: () => 0,
    dispatch: (value) => {
      latestCalls.push(value);
      activeDispatches += 1;
      maxActiveDispatches = Math.max(maxActiveDispatches, activeDispatches);
      const gate = deferred();
      latestGates.push(gate);
      return gate.promise.finally(() => {
        activeDispatches -= 1;
      });
    },
  });
  const first = latestSync.submit("A");
  await flushTasks();
  assert.deepEqual(latestCalls, ["A"]);
  const second = latestSync.submit("B");
  const third = latestSync.submit("C");
  latestGates[0].resolve();
  await flushTasks();
  assert.deepEqual(latestCalls, ["A", "C"]);
  latestGates[1].resolve();
  await Promise.all([first, second, third]);
  assert.equal(maxActiveDispatches, 1);

  const revertCalls = [];
  const revertGate = deferred();
  const revertSync = new LatestOnlySync({
    keyOf: (value) => value,
    heartbeatMs: 5_000,
    now: () => 0,
    dispatch: (value) => {
      revertCalls.push(value);
      return revertGate.promise;
    },
  });
  const revertFirst = revertSync.submit("A");
  await flushTasks();
  const revertSecond = revertSync.submit("B");
  const revertThird = revertSync.submit("A");
  revertGate.resolve();
  await Promise.all([revertFirst, revertSecond, revertThird]);
  assert.deepEqual(revertCalls, ["A"]);

  const gapCalls = [];
  const gapGates = [];
  const gapSync = new LatestOnlySync({
    keyOf: (value) => value,
    heartbeatMs: 5_000,
    now: () => 0,
    dispatch: (value) => {
      gapCalls.push(value);
      const gate = deferred();
      gapGates.push(gate);
      return gate.promise;
    },
  });
  const gapFirst = gapSync.submit("A");
  await flushTasks();
  gapGates[0].resolve();
  let gapSecond;
  queueMicrotask(() => {
    gapSecond = gapSync.submit("B");
  });
  await flushTasks();
  assert.deepEqual(gapCalls, ["A", "B"]);
  gapGates[1].resolve();
  await Promise.all([gapFirst, gapSecond]);

  let retryAttempts = 0;
  const retryErrors = [];
  const retrySleeps = [];
  const retrySync = new LatestOnlySync({
    keyOf: (value) => value,
    heartbeatMs: 5_000,
    now: () => 0,
    retryDelaysMs: [100, 500],
    sleep: async (delayMs) => {
      retrySleeps.push(delayMs);
    },
    dispatch: async () => {
      retryAttempts += 1;
      if (retryAttempts < 3) throw new Error("transient");
    },
    onError: (error) => retryErrors.push(error),
  });
  await retrySync.submit("hidden");
  await retrySync.submit("hidden");
  assert.equal(retryAttempts, 3);
  assert.deepEqual(retrySleeps, [100, 500]);
  assert.equal(retryErrors.length, 2);

  const payloadCalls = [];
  const payloadSync = new LatestOnlySync({
    keyOf: (value) => JSON.stringify(value),
    heartbeatMs: 5_000,
    now: () => 0,
    dispatch: async (value) => {
      payloadCalls.push(value);
    },
  });
  const basePayload = {
    visible: true,
    zIndex: 10,
    bounds: { x: 1, y: 2, width: 300, height: 400 },
    hitRegions: [
      {
        id: "body",
        bounds: { x: 4, y: 5, width: 60, height: 70 },
        behavior: "interactive",
      },
    ],
  };
  await payloadSync.submit(basePayload);
  await payloadSync.submit(structuredClone(basePayload));
  await payloadSync.submit({
    ...structuredClone(basePayload),
    bounds: { ...basePayload.bounds, width: 301 },
  });
  assert.equal(payloadCalls.length, 2);

  console.log(
    "Render object sync checks passed: dedupe, heartbeat, latest-only, race, retry, payload.",
  );
} finally {
  rmSync(tempRoot, { recursive: true, force: true });
}
