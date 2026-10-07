import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import ts from "typescript";

const load = (path, requireModule = () => { throw new Error("Unexpected module dependency"); }) => {
  const source = readFileSync(new URL(path, import.meta.url), "utf8");
  const output = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020 } }).outputText;
  const module = { exports: {} };
  new Function("require", "module", "exports", output)(requireModule, module, module.exports);
  return module.exports;
};
const hub = load("../src/Service/stardustHubTypes.ts");

// Events: only the hub's own envelopes, each with the fields it needs.
const envelope = (payload) => ({ id: "evt", source: "service.stardust.hub", target: "ui.frontend", payload: { owner: "stardust", workspace: "hub", ...payload } });
const run = { id: "run", taskId: "task", attempt: 1, revision: 3 };
assert.deepEqual(hub.parseHubEvent(envelope({ event: "hub_run", run })), { type: "run", run });
assert.deepEqual(hub.parseHubEvent(envelope({ event: "hub_run_text", runId: "run", seq: 4, turnId: "turn", delta: "lo", length: 5 })),
  { type: "text", runId: "run", seq: 4, turnId: "turn", delta: "lo", length: 5 });
for (const [name, bad] of [
  ["source", { ...envelope({ event: "hub_run", run }), source: "service.stardust.chat" }],
  ["workspace", envelope({ event: "hub_run", run, workspace: "chat" })],
  ["run id", envelope({ event: "hub_run", run: { ...run, id: "" } })],
  ["text length", envelope({ event: "hub_run_text", runId: "run", seq: 4, turnId: null, delta: "x" })],
  ["events", envelope({ event: "hub_run_event", runId: "run", events: [{ seq: "1", event: {} }] })],
  ["unknown", envelope({ event: "hub_other" })],
]) assert.equal(hub.parseHubEvent(bad), null, `${name} was trusted`);

// Transcript rows merge by sequence; deltas apply only when they line up.
const row = (seq, text) => ({ seq, turnId: "turn", event: { kind: "text", text }, createdAt: "t" });
const prompt = { seq: 1, turnId: "turn", event: { kind: "prompt", text: "go" }, createdAt: "t" };
const merged = hub.mergeHubEvents([prompt, row(2, "Hel")], [row(2, "Hello"), row(3, "!")]);
assert.deepEqual(merged.map((e) => [e.seq, e.event.text]), [[1, "go"], [2, "Hello"], [3, "!"]]);
const shown = [prompt, row(2, "Hel")];
assert.equal(hub.appendHubText(shown, 2, "turn", "lo", 5)[1].event.text, "Hello");
assert.equal(hub.appendHubText(shown, 2, "turn", "l", 3), shown, "A delta already shown is skipped");
assert.equal(hub.appendHubText(shown, 2, "turn", "lo", 9), null, "A gap asks for a fresh read");
assert.equal(hub.appendHubText(shown, 5, "turn", "new", 3)[2].event.text, "new");
assert.equal(hub.appendHubText(shown, 5, "turn", "tail", 9), null, "A partial first delta asks for a fresh read");
assert.equal(hub.appendHubText(shown, 1, "turn", "x", 3), null, "Text never extends a prompt");
assert.equal(shown[1].event.text, "Hel", "The reducer mutated its input");
assert.equal(hub.newerRun({ revision: 4 }, { revision: 3 }).revision, 4, "An older run copy replaced a newer one");
assert.equal(hub.isHubRunActive({ status: "waiting" }), true);
assert.equal(hub.isHubRunActive({ status: "settled" }), false);

// The client names every task, run, item and plugin exactly.
const writes = [];
const bus = load("../src/Service/commandBus.ts", (id) => {
  assert.equal(id, "@tauri-apps/api/core");
  return { invoke: async (name, args) => { assert.equal(name, "dispatch_app_command"); writes.push(args.command); return { ok: true, payload: {} }; } };
}).commandBus;
const draft = { title: "Fix", goal: "  exact\ngoal ", repository: "E:/repo", baseRef: "main", acceptance: ["cargo test"] };
const choice = { enabled: true, login: "provider", route: { provider: "Alpha", model: "a" }, settings: { reasoning: "high" } };
const custom = { name: "Mine", manifest: { protocol: "acp", args: ["acp"], install: null, detect: null, executable: "E:/agent.exe", login: { preferred: "own", own: true, provider: null }, settings: [] } };
await bus.getStardustHubTasks();
await bus.getStardustHubTask("task");
await bus.getStardustHubRunEvents("run", 7, 50);
await bus.getStardustHubInbox();
await bus.getStardustHubWorkers();
await bus.createStardustHubTask(draft);
await bus.startStardustHubRun("task", "pi", null);
await bus.startStardustHubRun("task", "pi", "run");
await bus.cancelStardustHubRun("run", 4);
await bus.promptStardustHubRun("run", 5, "  more\n");
await bus.checkStardustHubRun("run");
await bus.answerStardustHubInbox("item", 1, "allow");
await bus.mergeStardustHubTask("task", 6, "run");
await bus.discardStardustHubTask("task", 7);
await bus.deleteStardustHubTask("task", 8);
await bus.saveStardustHubWorker("pi", null, choice);
await bus.saveStardustHubCustomWorker("mine", 2, custom, { ...choice, login: "own", route: null });
await bus.deleteStardustHubWorker("mine", 3);
await bus.installStardustHubWorker("codex");
await bus.uninstallStardustHubWorker("codex");
await bus.probeStardustHubWorker("codex");
assert.ok(writes.every((c) => c.source === "ui.frontend" && c.target === "runtime.elaina" && ["settings_read", "settings_write"].includes(c.kind)));
assert.deepEqual(writes.map((c) => c.payload), [
  { scope: "stardust_hub_tasks" },
  { scope: "stardust_hub_task", task_id: "task" },
  { scope: "stardust_hub_run_events", run_id: "run", after_seq: 7, limit: 50 },
  { scope: "stardust_hub_inbox" },
  { scope: "stardust_hub_workers" },
  { action: "stardust_hub_task_create", task: draft },
  { action: "stardust_hub_run_start", task_id: "task", plugin_id: "pi", resume_of: null },
  { action: "stardust_hub_run_start", task_id: "task", plugin_id: "pi", resume_of: "run" },
  { action: "stardust_hub_run_cancel", run_id: "run", expected_revision: 4 },
  { action: "stardust_hub_run_prompt", run_id: "run", expected_revision: 5, text: "  more\n" },
  { action: "stardust_hub_run_check", run_id: "run" },
  { action: "stardust_hub_inbox_answer", item_id: "item", expected_revision: 1, answer: { optionId: "allow", text: null } },
  { action: "stardust_hub_task_merge", task_id: "task", expected_revision: 6, run_id: "run" },
  { action: "stardust_hub_task_discard", task_id: "task", expected_revision: 7 },
  { action: "stardust_hub_task_delete", task_id: "task", expected_revision: 8 },
  { action: "stardust_hub_worker_save", plugin_id: "pi", expected_revision: null, choice },
  { action: "stardust_hub_worker_custom_save", plugin_id: "mine", expected_revision: 2, custom, choice: { ...choice, login: "own", route: null } },
  { action: "stardust_hub_worker_delete", plugin_id: "mine", expected_revision: 3 },
  { action: "stardust_hub_worker_install", plugin_id: "codex" },
  { action: "stardust_hub_worker_uninstall", plugin_id: "codex" },
  { action: "stardust_hub_worker_probe", plugin_id: "codex" },
], "Hub commands must carry exact flat payloads, the raw goal and follow-up text");
console.log("Stardust hub protocol passed: owned events, transcript merging, delta reconciliation and exact hub commands");
