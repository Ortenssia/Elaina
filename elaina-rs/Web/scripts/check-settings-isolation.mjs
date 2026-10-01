import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const source = readFileSync(fileURLToPath(new URL("../src/Service/settings/refreshSettingsSlices.ts", import.meta.url)), "utf8");
const output = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020 },
}).outputText;
const module = { exports: {} };
new Function("module", "exports", output)(module, module.exports);
const { refreshSettingsSlices, requireSettingsSlices } = module.exports;

let resolveStardust;
const pendingStardust = new Promise((resolve) => { resolveStardust = resolve; });
const observed = [];
const first = refreshSettingsSlices([
  { name: "Stardust", refresh: async () => { await pendingStardust; throw new Error("offline"); } },
  { name: "Lumos", refresh: async () => { observed.push("lumos-ready"); } },
  { name: "memory", refresh: () => { throw new Error("connection unavailable"); } },
]);
await new Promise((resolve) => setTimeout(resolve, 0));
assert.deepEqual(observed, ["lumos-ready"], "a pending or failed owner must not defer a successful owner update");
resolveStardust();
const errors = await first;
assert.equal(errors.length, 2);
assert(errors[0].includes("Stardust: Error: offline"));
assert(errors[1].includes("memory: Error: connection unavailable"));
assert.deepEqual(await refreshSettingsSlices([
  { name: "Stardust", refresh: async () => { observed.push("stardust-recovered"); } },
]), []);
assert.deepEqual(observed, ["lumos-ready", "stardust-recovered"]);
await assert.rejects(requireSettingsSlices([
  { name: "environment", refresh: async () => { throw new Error("denied"); } },
  { name: "life", refresh: async () => { observed.push("life-ready"); } },
]), /environment: Error: denied/);
assert.equal(observed.at(-1), "life-ready");
console.log("Independent settings reads, errors, synchronous failures and recovery passed.");

const deferred = () => {
  let resolve;
  let reject;
  const promise = new Promise((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
};
const { createSettingsReadRegistry } = module.exports;
const registry = createSettingsReadRegistry();
const applied = [];
const oldRead = deferred();
const newRead = deferred();
const oldLoad = registry.read("Lumos", () => oldRead.promise, (value) => applied.push(value));
const newLoad = registry.read("Lumos", () => newRead.promise, (value) => applied.push(value));
newRead.resolve("current-lumos");
await newLoad;
oldRead.reject(new Error("stale failure"));
await oldLoad;
assert.deepEqual(applied, ["current-lumos"], "older failures must not replace current owner health");
const staleSuccess = deferred();
const newestSuccess = deferred();
const firstLoad = registry.read("Lumos", () => staleSuccess.promise, (value) => applied.push(value));
const secondLoad = registry.read("Lumos", () => newestSuccess.promise, (value) => applied.push(value));
await registry.read("Stardust", async () => "current-stardust", (value) => applied.push(value));
newestSuccess.resolve("newest-lumos");
await secondLoad;
staleSuccess.resolve("stale-lumos");
await firstLoad;
assert.deepEqual(applied, ["current-lumos", "current-stardust", "newest-lumos"]);

// Exercise the production hook's own status and snapshot updates.
let cursor = 0;
const slots = [];
const react = {
  useState(initial) {
    const index = cursor++;
    if (!(index in slots)) slots[index] = initial;
    return [slots[index], (value) => { slots[index] = typeof value === "function" ? value(slots[index]) : value; }];
  },
  useRef(initial) {
    const index = cursor++;
    return slots[index] ??= { current: initial };
  },
};
const codingRequests = [];
const hookModule = { exports: {} };
const hookSource = readFileSync(fileURLToPath(new URL("../src/Service/settings/codingAgentSettings.ts", import.meta.url)), "utf8");
const hookOutput = ts.transpileModule(hookSource, {
  compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020 },
}).outputText;
new Function("require", "module", "exports", hookOutput)((id) => {
  if (id === "react") return react;
  assert.equal(id, "../commandBus");
  return { commandBus: { readCodingAgentSessions: () => {
    const request = deferred();
    codingRequests.push(request);
    return request.promise;
  } } };
}, hookModule, hookModule.exports);
const renderHook = () => {
  cursor = 0;
  return hookModule.exports.useCodingAgentSettings({ platformCompatibility: null, showSystemNotice: () => {}, confirmAction: async () => true });
};
let hook = renderHook();
const earlier = hook.loadCodingAgentSessions();
const later = hook.loadCodingAgentSessions();
codingRequests[1].resolve({ enabled: true, total: 1, sessions: [{ session_id: "current" }] });
await later;
codingRequests[0].reject(new Error("older unavailable"));
await earlier;
hook = renderHook();
assert.equal(hook.codingAgentSessionsStatus, "ready");
assert.equal(hook.codingAgentSessions.sessions[0].session_id, "current");
assert.equal(hook.codingAgentSessionsError, "");
const oldSuccess = hook.loadCodingAgentSessions();
const latestFailure = hook.loadCodingAgentSessions();
codingRequests[3].reject(new Error("current read unavailable"));
await assert.rejects(latestFailure, /current read unavailable/);
codingRequests[2].resolve({ enabled: false, total: 0, sessions: [] });
await oldSuccess;
hook = renderHook();
assert.equal(hook.codingAgentSessionsStatus, "error");
assert.equal(hook.codingAgentSessions.sessions[0].session_id, "current", "a stale empty snapshot must not erase the last successful state");
assert.match(hook.codingAgentSessionsError, /current read unavailable/);
console.log("Overlapping per-owner snapshots and production coding health preserve the latest request result.");

const beforeMutation = deferred();
const lateRead = registry.read("environment", () => beforeMutation.promise, (value) => applied.push(value));
registry.publish("environment", "new-permission", (value) => applied.push(value));
beforeMutation.resolve("old-permission");
await lateRead;
assert.equal(applied.at(-1), "new-permission", "a read started before a user mutation cannot undo its state projection");
console.log("User mutation invalidates earlier settings reads without changing other slices.");
