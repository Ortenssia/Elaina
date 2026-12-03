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

const sourcePath = fileURLToPath(
  new URL("../src/Service/mouthSignal.ts", import.meta.url),
);

const loadMouthSignal = async (tempRoot) => {
  const result = ts.transpileModule(readFileSync(sourcePath, "utf8"), {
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
  const outputPath = join(tempRoot, "mouthSignal.mjs");
  writeFileSync(outputPath, result.outputText, "utf8");
  return import(`${pathToFileURL(outputPath).href}?run=${Date.now()}`);
};

const tempRoot = mkdtempSync(join(tmpdir(), "elaina-mouth-signal-"));
let createMouthSignal;
try {
  ({ createMouthSignal } = await loadMouthSignal(tempRoot));
} finally {
  rmSync(tempRoot, { recursive: true, force: true });
}

const signal = createMouthSignal();
const signalIdentity = signal;
const readIdentity = signal.read;
assert.equal(signal.read(), 0);
assert.deepEqual(signal.readShape?.(), { open: 0, form: 0, vowel: "closed" });

signal.publish(0.625);
assert.equal(signal.read(), 0.625);
assert.deepEqual(signal.readShape?.(), { open: 0.625, form: 0, vowel: "a" });
assert.equal(signal, signalIdentity);
assert.equal(signal.read, readIdentity);

signal.publish(0.6, -0.7);
assert.deepEqual(signal.readShape?.(), { open: 0.6, form: -0.7, vowel: "o" });

signal.publish(0.3, -0.7);
assert.deepEqual(signal.readShape?.(), { open: 0.3, form: -0.7, vowel: "u" });

signal.publish(0.65, 0.75);
assert.deepEqual(signal.readShape?.(), { open: 0.65, form: 0.75, vowel: "e" });

signal.publish(0.28, 0.75);
assert.deepEqual(signal.readShape?.(), { open: 0.28, form: 0.75, vowel: "i" });

signal.publish(0.5, 99);
assert.equal(signal.readShape?.().form, 1);

signal.publish(0.5, -99);
assert.equal(signal.readShape?.().form, -1);

signal.publish(-1);
assert.equal(signal.read(), 0);
assert.deepEqual(signal.readShape?.(), { open: 0, form: 0, vowel: "closed" });

signal.publish(2);
assert.equal(signal.read(), 1);

signal.publish(Number.NaN);
assert.equal(signal.read(), 0);

signal.publish(Number.POSITIVE_INFINITY);
assert.equal(signal.read(), 0);

signal.publish(0.4);
signal.reset();
assert.equal(signal.read(), 0);

const initializedSignal = createMouthSignal(0.75);
assert.equal(initializedSignal.read(), 0.75);
assert.notEqual(initializedSignal, signal);

console.log("mouth signal performance checks passed");
