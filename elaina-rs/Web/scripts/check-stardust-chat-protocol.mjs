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
const events = load("../src/Service/stardustChatEvents.ts");
const types = load("../src/Service/stardustChatTypes.ts");
const runtime = load("../src/Service/tts.ts");
assert.deepEqual(runtime.normalizeStardustConfig({}).workbench, {
  chat: { defaultModels: [], systemPrompt: "", maxContextMessages: 40 },
  translation: { defaultModels: [], sourceLanguage: "auto", targetLanguage: "zh" },
  drawing: { defaultModel: null },
  agent: { defaultModel: null },
  code: { defaultPluginId: "", defaultModel: null, defaultReasoning: null },
}, "Legacy configs must not inherit chapter/Lumos models or prompts");
const additive = runtime.normalizeStardustConfig({ workbench: { future: "keep", chat: { future: "keep-chat" }, translation: { future: "keep-translation" } } });
assert.equal(additive.workbench.future, "keep");
assert.equal(additive.workbench.chat.future, "keep-chat");
assert.equal(additive.workbench.translation.future, "keep-translation");
assert.deepEqual(types.stardustChatModelRoute({ provider: "Alpha", model: "a", thinking_mode: "disabled", streaming_tools: true }),
  { provider: "Alpha", model: "a", thinking_mode: "disabled" }, "Generic chat must not send chapter tools routing");

const queued = { id: "thread", purpose: "chat", revision: 1, exchanges: [{ id: "exchange", responses: [
  { id: "a", route: { provider: "Alpha", model: "a" }, status: "queued", text: "", seq: 0 },
  { id: "b", route: { provider: "Beta", model: "b" }, status: "queued", text: "", seq: 0 },
] }] };
const envelope = (response = "a", seq = 1, revision = 2) => ({ source: "service.stardust.chat", target: "ui.frontend", correlation_id: "exchange", status: "delta", payload: {
  owner: "stardust", workspace: "chat", event: "chat_response_delta", thread_id: "thread", exchange_id: "exchange", response_id: response,
  provider: response === "a" ? "Alpha" : "Beta", model: response, text: response + seq, status: "running", seq, revision,
} });
for (const [name, mutate] of [
  ["source", (e) => e.source = "engine.dialogue"], ["target", (e) => e.target = "ui.other"],
  ["owner", (e) => e.payload.owner = "lumos"], ["workspace", (e) => e.payload.workspace = "chapter"],
  ["correlation", (e) => e.correlation_id = "other"], ["phase", (e) => e.status = "finished"],
  ["event", (e) => e.payload.event = "constructor"], ["status", (e) => e.payload.status = "completed"],
  ["empty ID", (e) => e.payload.response_id = ""], ["noncanonical ID", (e) => e.payload.thread_id = " thread"],
  ["sequence", (e) => e.payload.seq = 0], ["unsafe sequence", (e) => e.payload.seq = Number.MAX_SAFE_INTEGER + 1],
  ["revision", (e) => e.payload.revision = 1.5], ["text", (e) => e.payload.text = null],
]) { const bad = envelope(); mutate(bad); assert.equal(events.parseStardustChatEvent(bad), null, name + " was trusted"); }
let current = events.applyStardustChatEvent(queued, events.parseStardustChatEvent(envelope("b", 1, 20)));
current = events.applyStardustChatEvent(current, events.parseStardustChatEvent(envelope("a", 2, 19)));
assert.equal(current.exchanges[0].responses[0].text, "a2", "Another model's revision suppressed unseen text");
assert.equal(current.revision, 20);
assert.equal(queued.exchanges[0].responses[0].text, "", "Reducer mutated persisted snapshot");
for (const mutate of [
  (e) => e.threadId = "other", (e) => e.workspace = "translation", (e) => e.exchangeId = "other",
  (e) => e.responseId = "other", (e) => e.provider = "Other", (e) => e.model = "other", (e) => e.seq = 1,
]) { const bad = events.parseStardustChatEvent(envelope("a", 3, 21)); mutate(bad); assert.equal(events.applyStardustChatEvent(current, bad), current); }
const terminal = { ...events.parseStardustChatEvent(envelope("a", 3, 21)), status: "cancelled", text: "partial" };
current = events.applyStardustChatEvent(current, terminal);
assert.equal(events.applyStardustChatEvent(current, events.parseStardustChatEvent(envelope("a", 99, 99))), current, "Late event revived terminal response");

const writes = [];
const bus = load("../src/Service/commandBus.ts", (id) => {
  assert.equal(id, "@tauri-apps/api/core");
  return { invoke: async (name, args) => { assert.equal(name, "dispatch_app_command"); writes.push(args.command); return { ok: true, payload: {} }; } };
}).commandBus;
await bus.getStardustChatThreads("translation");
await bus.getStardustChatThread("thread");
await bus.createStardustChatThread("chat", "Title");
await bus.renameStardustChatThread("thread", "New title");
await bus.deleteStardustChatThread("thread");
await bus.sendStardustChat({ threadId: "thread", input: "  raw\ntext  ", models: [{ provider: "Alpha", model: "a" }], parentResponseId: "a", languages: { sourceLanguage: "auto", targetLanguage: "zh" } });
await bus.selectStardustChatResponse("thread", "exchange", "a");
await bus.cancelStardustChat("thread", "exchange", "a");
await bus.cancelStardustChat("thread", "exchange");
assert.ok(writes.every((c) => c.source === "ui.frontend" && c.target === "runtime.elaina" && ["settings_read", "settings_write"].includes(c.kind)));
assert.deepEqual(writes.map((c) => c.payload.scope ?? c.payload.action), ["stardust_chat_threads", "stardust_chat_thread", "stardust_chat_create", "stardust_chat_rename", "stardust_chat_delete", "stardust_chat_send", "stardust_chat_select_response", "stardust_chat_cancel", "stardust_chat_cancel"]);
assert.deepEqual(writes[5].payload, { action: "stardust_chat_send", thread_id: "thread", input: "  raw\ntext  ", models: [{ provider: "Alpha", model: "a" }], parent_response_id: "a", languages: { sourceLanguage: "auto", targetLanguage: "zh" } });
assert.equal(writes[7].payload.response_id, "a");
assert.ok(!Object.hasOwn(writes[8].payload, "response_id"));
console.log("Stardust chat protocol passed: independent defaults, owned flat commands, raw text, strict event identity, independent sequences and terminal fencing");
