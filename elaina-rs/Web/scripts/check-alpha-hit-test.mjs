import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { performance } from "node:perf_hooks";
import ts from "typescript";

const source = readFileSync(new URL("../src/components/MascotCanvas/AlphaHitTest.ts", import.meta.url), "utf8");
const compiled = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2022 },
});
const { alphaRuns } = await import(`data:text/javascript;base64,${Buffer.from(compiled.outputText).toString("base64")}`);

// Frozen pre-optimization implementation, used only as a behavioral/timing reference.
function previousAlphaRuns(data, width, height) {
  const runs = [];
  let previous = new Map();
  for (let y = 0; y < height; y++) {
    const next = new Map();
    for (let x = 0; x < width;) {
      if (data[(y * width + x) * 4 + 3] <= 30) { x++; continue; }
      const start = x++;
      while (x < width && data[(y * width + x) * 4 + 3] > 30) x++;
      const key = `${start}:${x}`;
      const run = previous.get(key) ?? { x: start, y, width: x - start, height: 0 };
      if (!previous.has(key)) runs.push(run);
      run.height++;
      next.set(key, run);
    }
    previous = next;
  }
  return runs;
}

function mask(width, height, alpha) {
  const data = new Uint8ClampedArray(width * height * 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) data[(y * width + x) * 4 + 3] = alpha(x, y);
  }
  return data;
}

function checkMask(width, height, alpha) {
  const data = mask(width, height, alpha);
  const runs = alphaRuns(data, width, height);
  assert.deepEqual(runs, previousAlphaRuns(data, width, height), "rectangle order and merges must be unchanged");
  const coverage = new Uint8Array(width * height);
  for (const run of runs) {
    assert.ok(run.width > 0 && run.height > 0);
    assert.ok(run.x >= 0 && run.y >= 0 && run.x + run.width <= width && run.y + run.height <= height);
    for (let y = run.y; y < run.y + run.height; y++) {
      for (let x = run.x; x < run.x + run.width; x++) coverage[y * width + x]++;
    }
  }
  for (let i = 0; i < coverage.length; i++) {
    assert.equal(coverage[i], Number(data[i * 4 + 3] > 30), "cover each opaque pixel exactly once; preserve holes");
  }
}

checkMask(0, 0, () => 0);
checkMask(7, 0, () => 0);
checkMask(0, 7, () => 0);
for (const alpha of [0, 29, 30, 31, 255]) checkMask(7, 5, () => alpha);
checkMask(9, 9, (x, y) => x >= 3 && x <= 5 && y >= 3 && y <= 5 ? 0 : 255);
checkMask(7, 8, (x, y) => y % 3 === 1 ? 0 : (x >= y % 3 ? 255 : 0));
checkMask(9, 8, (x, y) => (x + y) % 2 ? 255 : 0);
// Exhaust all small masks, then varied deterministic patterns across row boundaries.
for (let bits = 0; bits < 512; bits++) checkMask(3, 3, (x, y) => bits & (1 << (y * 3 + x)) ? 255 : 0);
let seed = 0x12345678;
for (let i = 0; i < 400; i++) {
  checkMask(1 + i % 19, 1 + i % 17, () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return [0, 30, 31, 255][seed >>> 30];
  });
}
console.log("Alpha hit tests passed: exact region order, threshold, holes, empty masks, all 3x3 masks and 400 varied masks.");

if (process.argv.includes("--benchmark")) {
  const report = [];
  for (const [width, height] of [[200, 300], [400, 600], [800, 1200]]) {
    for (const shape of ["ellipse", "holes", "checker"]) {
      const data = mask(width, height, (x, y) => {
        const inside = ((x - width / 2) / (width * .45)) ** 2 + ((y - height / 2) / (height * .45)) ** 2 < 1;
        if (shape === "checker") return (x + y) % 2 ? 255 : 0;
        return inside && (shape !== "holes" || x % 17 > 2 || y % 17 > 2) ? 255 : 0;
      });
      assert.deepEqual(alphaRuns(data, width, height), previousAlphaRuns(data, width, height));
      const samples = [[], []];
      const functions = [previousAlphaRuns, alphaRuns];
      for (let round = -4; round < 15; round++) {
        for (const index of round % 2 === 0 ? [0, 1] : [1, 0]) {
          const started = performance.now();
          const result = functions[index](data, width, height);
          const elapsed = performance.now() - started;
          assert.ok(result.length > 0);
          if (round >= 0) samples[index].push(elapsed);
        }
      }
      const summarize = (values) => {
        values.sort((a, b) => a - b);
        return { p50_ms: values[7], p95_ms: values[14] };
      };
      report.push({ width, height, shape, regions: alphaRuns(data, width, height).length,
        baseline: summarize(samples[0]), current: summarize(samples[1]) });
    }
  }
  console.log(JSON.stringify({ node: process.version, platform: process.platform, samples: 15, alpha_benchmark: report }, null, 2));
}
