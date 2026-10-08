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
  hub: { maxParallelRuns: 2, turnTimeoutMinutes: 60 },
  backup: { schedule: "off", directory: "", keep: 7 },
  quickAsk: { shortcut: "Ctrl+Shift+Space", assistantId: "" },
}, "Legacy configs must not inherit chapter/Lumos models or prompts");
const additive = runtime.normalizeStardustConfig({ workbench: { future: "keep", chat: { future: "keep-chat" }, translation: { future: "keep-translation" } } });
assert.equal(additive.workbench.future, "keep");
assert.equal(additive.workbench.chat.future, "keep-chat");
assert.equal(additive.workbench.translation.future, "keep-translation");
const listed = [
  { id: "old", updatedAt: "2026-10-01", pinnedPosition: null, openedAt: "2026-10-05T00:00:00+00:00" },
  { id: "new", updatedAt: "2026-10-03" },
  { id: "p1", assistantId: "default", updatedAt: "2026-10-02", pinnedPosition: 1 },
  { id: "p0", updatedAt: "2026-09-01", pinnedPosition: 0 },
  { id: "orphan", assistantId: "removed", updatedAt: "2026-09-02", pinnedPosition: 0 },
];
assert.deepEqual(types.orderStardustChatTopics(listed).map((t) => t.id), ["orphan", "p0", "p1", "new", "old"], "Pinned topics must lead by position, then activity");
assert.equal(types.reopenStardustChatTopic(listed).id, "old", "Reopen must prefer the last opened topic");
assert.equal(types.reopenStardustChatTopic(listed.map(({ openedAt, ...t }) => t)).id, "new", "Without openings, reopen the latest update");
assert.equal(types.reopenStardustChatTopic([]), undefined);
assert.deepEqual(types.movePinnedStardustChatTopic(listed, "default", "p1", -1), ["p1", "p0"], "Moves reorder only the assistant's own pinned set");
for (const [id, offset] of [["p0", -1], ["p1", 1], ["orphan", 1], ["new", 1], ["missing", -1]]) {
  assert.equal(types.movePinnedStardustChatTopic(listed, "default", id, offset), null, `${id} moved ${offset}`);
}
// Branch helpers mirror the server: a pointer chase, siblings by parent and the continuation rule.
const answer = (id, status = "completed", selectedExchangeId = null) => ({ id, route: { provider: "P", model: id }, status, text: id, seq: 1, selectedExchangeId });
const step = (id, parentResponseId, responses, selectedResponseId = null) => ({ id, input: id, parentResponseId, contextSnapshot: {}, responses, selectedResponseId, createdAt: "t" });
const tree = { id: "tree", selectedRootId: "e1", exchanges: [
  step("e1", null, [answer("r1", "completed", "e3"), answer("r1b")], "r1"),
  step("e2", "r1", [answer("r2")], "r2"),
  step("e3", "r1", [answer("r3", "failed")], "r3"),
  step("e4", null, []),
] };
const pathOf = (topic) => types.activeStardustChatPath(topic).map((exchange) => exchange.id);
assert.deepEqual(pathOf(tree), ["e1", "e3"], "The path follows the selected answer's selected continuation");
assert.deepEqual(types.stardustChatSiblings(tree, tree.exchanges[1]).map((e) => e.id), ["e2", "e3"]);
assert.deepEqual(types.stardustChatSiblings(tree, tree.exchanges[0]).map((e) => e.id), ["e1", "e4"]);
assert.deepEqual(types.stardustChatContinuation(types.activeStardustChatPath(tree)), { parentResponseId: "r1", choiceRequired: false }, "A failed last step is retried beside itself");
const switched = structuredClone(tree);
switched.exchanges[0].responses[0].selectedExchangeId = "e2";
assert.deepEqual(pathOf(switched), ["e1", "e2"]);
assert.deepEqual(types.stardustChatContinuation(types.activeStardustChatPath(switched)), { parentResponseId: "r2", choiceRequired: false });
const comparing = { selectedRootId: "c1", exchanges: [step("c1", null, [answer("a"), answer("b")])] };
assert.deepEqual(types.stardustChatContinuation(types.activeStardustChatPath(comparing)), { choiceRequired: true }, "Completed answers wait for a choice");
const failedRoot = { selectedRootId: "f1", exchanges: [step("f1", null, [answer("x", "failed")], "x")] };
assert.deepEqual(types.stardustChatContinuation(types.activeStardustChatPath(failedRoot)), { parentResponseId: undefined, choiceRequired: false });
assert.equal(types.activeStardustChatPath({ selectedRootId: "c", exchanges: [step("c", "cr", [answer("cr", "completed", "c")], "cr")] }).length, 1, "A corrupt cycle must not loop");
assert.deepEqual(types.stardustChatContinuation([]), { choiceRequired: false });
// `@` starts a model mention only at the start of the input or after whitespace.
const mention = load("../src/Service/stardustMention.ts");
assert.deepEqual(mention.findStardustMention("@gp", 3), { start: 0, query: "gp" });
assert.deepEqual(mention.findStardustMention("hi @", 4), { start: 3, query: "" });
assert.deepEqual(mention.findStardustMention("line\n@模型", 8), { start: 5, query: "模型" });
assert.equal(mention.findStardustMention("mail me@host", 12), null, "An @ inside a word is text");
assert.equal(mention.findStardustMention("@a b", 4), null, "Whitespace ends a mention");
assert.equal(mention.findStardustMention("@@", 2), null);
assert.deepEqual(mention.findStardustMention("@abc tail", 3), { start: 0, query: "ab" }, "The caret bounds the query");
assert.deepEqual(mention.removeStardustMention("ask @be now", { start: 4, query: "be" }, 7), { text: "ask  now", caret: 4 });
assert.deepEqual(mention.insertStardustMention("word", 4), { text: "word @", caret: 6 });
assert.deepEqual(mention.insertStardustMention("a ", 2), { text: "a @", caret: 3 });
assert.deepEqual(mention.insertStardustMention("", 0), { text: "@", caret: 1 });
assert.deepEqual(types.stardustChatModelRoute({ provider: "Alpha", model: "a", thinking_mode: "disabled", streaming_tools: true }),
  { provider: "Alpha", model: "a", thinking_mode: "disabled" }, "Generic chat must not send chapter tools routing");

const queued = { id: "topic", purpose: "chat", revision: 1, exchanges: [{ id: "exchange", responses: [
  { id: "a", route: { provider: "Alpha", model: "a" }, status: "queued", text: "", seq: 0 },
  { id: "b", route: { provider: "Beta", model: "b" }, status: "queued", text: "", seq: 0 },
] }] };
const envelope = (response = "a", seq = 1, revision = 2) => ({ source: "service.stardust.chat", target: "ui.frontend", correlation_id: "exchange", status: "delta", payload: {
  owner: "stardust", workspace: "chat", event: "chat_response_delta", topic_id: "topic", exchange_id: "exchange", response_id: response,
  provider: response === "a" ? "Alpha" : "Beta", model: response, text: response + seq, status: "running", seq, revision,
} });
for (const [name, mutate] of [
  ["source", (e) => e.source = "engine.dialogue"], ["target", (e) => e.target = "ui.other"],
  ["owner", (e) => e.payload.owner = "lumos"], ["workspace", (e) => e.payload.workspace = "chapter"],
  ["correlation", (e) => e.correlation_id = "other"], ["phase", (e) => e.status = "finished"],
  ["event", (e) => e.payload.event = "constructor"], ["status", (e) => e.payload.status = "completed"],
  ["empty ID", (e) => e.payload.response_id = ""], ["noncanonical ID", (e) => e.payload.topic_id = " topic"],
  ["sequence", (e) => e.payload.seq = 0], ["unsafe sequence", (e) => e.payload.seq = Number.MAX_SAFE_INTEGER + 1],
  ["revision", (e) => e.payload.revision = 1.5], ["text", (e) => e.payload.text = null],
]) { const bad = envelope(); mutate(bad); assert.equal(events.parseStardustChatEvent(bad), null, name + " was trusted"); }
let current = events.applyStardustChatEvent(queued, events.parseStardustChatEvent(envelope("b", 1, 20)));
current = events.applyStardustChatEvent(current, events.parseStardustChatEvent(envelope("a", 2, 19)));
assert.equal(current.exchanges[0].responses[0].text, "a2", "Another model's revision suppressed unseen text");
assert.equal(current.revision, 20);
assert.equal(queued.exchanges[0].responses[0].text, "", "Reducer mutated persisted snapshot");
for (const mutate of [
  (e) => e.topicId = "other", (e) => e.workspace = "translation", (e) => e.exchangeId = "other",
  (e) => e.responseId = "other", (e) => e.provider = "Other", (e) => e.model = "other", (e) => e.seq = 1,
]) { const bad = events.parseStardustChatEvent(envelope("a", 3, 21)); mutate(bad); assert.equal(events.applyStardustChatEvent(current, bad), current); }
const terminal = { ...events.parseStardustChatEvent(envelope("a", 3, 21)), status: "cancelled", text: "partial" };
current = events.applyStardustChatEvent(current, terminal);
assert.equal(events.applyStardustChatEvent(current, events.parseStardustChatEvent(envelope("a", 99, 99))), current, "Late event revived terminal response");

// A tool event carries one call; a later version of a call replaces an earlier one.
const toolEnvelope = (status = "running", seq = 0, revision = 22) => ({ source: "service.stardust.chat", target: "ui.frontend", correlation_id: "exchange", status: "delta", payload: {
  owner: "stardust", workspace: "chat", event: "chat_tool_call", topic_id: "topic", exchange_id: "exchange", response_id: "a", revision,
  tool_call: { id: "tool.1", callId: "c1", name: "capability.stardust_time", arguments: "{}", status, result: status === "completed" ? "noon" : "", error: null, seq, createdAt: "t" },
} });
for (const [name, mutate] of [
  ["source", (e) => e.source = "engine.dialogue"], ["workspace", (e) => e.payload.workspace = "translation"],
  ["phase", (e) => e.status = "finished"], ["event", (e) => e.payload.event = "chat_response_delta"],
  ["correlation", (e) => e.correlation_id = "other"], ["status", (e) => e.payload.tool_call.status = "approved"],
  ["sequence", (e) => e.payload.tool_call.seq = -1], ["name", (e) => e.payload.tool_call.name = ""],
  ["call", (e) => e.payload.tool_call = []], ["revision", (e) => e.payload.revision = 0],
]) { const bad = toolEnvelope(); mutate(bad); assert.equal(events.parseStardustChatToolEvent(bad), null, name + " tool event was trusted"); }
assert.equal(events.parseStardustChatEvent(toolEnvelope()), null, "A tool event passed as a response event");
let withTool = events.applyStardustChatToolEvent(current, events.parseStardustChatToolEvent(toolEnvelope()));
withTool = events.applyStardustChatToolEvent(withTool, events.parseStardustChatToolEvent(toolEnvelope("completed", 1, 23)));
assert.deepEqual(withTool.exchanges[0].responses[0].toolCalls.map((call) => [call.status, call.result]), [["completed", "noon"]]);
assert.equal(withTool.revision, 23);
assert.equal(events.applyStardustChatToolEvent(withTool, events.parseStardustChatToolEvent(toolEnvelope("running", 0, 24))), withTool, "An older call version replaced a newer one");
assert.ok(!current.exchanges[0].responses[0].toolCalls, "The tool reducer mutated its input");

const writes = [];
const bus = load("../src/Service/commandBus.ts", (id) => {
  assert.equal(id, "@tauri-apps/api/core");
  return { invoke: async (name, args) => { assert.equal(name, "dispatch_app_command"); writes.push(args.command); return { ok: true, payload: {} }; } };
}).commandBus;
await bus.getStardustChatTopics("translation");
await bus.getStardustChatTopic("topic");
await bus.createStardustChatTopic("chat", "Title");
await bus.renameStardustChatTopic("topic", "New title");
await bus.deleteStardustChatTopic("topic");
await bus.sendStardustChat({ topicId: "topic", input: "  raw\ntext  ", models: [{ provider: "Alpha", model: "a" }], parentResponseId: "a", languages: { sourceLanguage: "auto", targetLanguage: "zh" } });
await bus.selectStardustChatResponse("topic", "exchange", "a");
await bus.cancelStardustChat("topic", "exchange", "a");
await bus.cancelStardustChat("topic", "exchange");
await bus.pinStardustChatTopic("topic", true);
await bus.reorderStardustChatTopics("default", "chat", ["b", "a"]);
await bus.openStardustChatTopic("topic");
await bus.saveStardustChatDraft("topic", "  draft\n");
await bus.regenerateStardustChat("topic", "exchange", { provider: "Alpha", model: "a", thinking_mode: "disabled" });
await bus.selectStardustChatBranch("topic", "exchange");
await bus.deleteStardustChatMessage("topic", "response");
await bus.sendStardustChat({ topicId: "topic", input: "edited", models: [{ provider: "Alpha", model: "a" }], editExchangeId: "exchange", tools: [] });
await bus.searchStardustChat("  raw  query ");
await bus.getStardustChatToolCatalog();
await bus.decideStardustChatTool("topic", "response", "tool", "always");
await bus.getStardustAssistantToolGrants("default");
await bus.revokeStardustAssistantTool("default", "capability.plugin.echo.run");
await bus.getStardustAssistantPresets();
const mcpDraft = { name: "Files", enabled: true, timeoutSeconds: 60, transport: { kind: "stdio", command: "npx", args: ["-y", "server"], cwd: null, env: [{ name: "TOKEN", from: "ELAINA_TOKEN" }] } };
await bus.getStardustMcpServers();
await bus.createStardustMcpServer("files", mcpDraft);
await bus.saveStardustMcpServer("files", 2, mcpDraft);
await bus.refreshStardustMcpServer("files");
await bus.deleteStardustMcpServer("files", 3);
assert.ok(writes.every((c) => c.source === "ui.frontend" && c.target === "runtime.elaina" && ["settings_read", "settings_write"].includes(c.kind)));
assert.deepEqual(writes.map((c) => c.payload.scope ?? c.payload.action), ["stardust_chat_topics", "stardust_chat_topic", "stardust_chat_create", "stardust_chat_rename", "stardust_chat_delete", "stardust_chat_send", "stardust_chat_select_response", "stardust_chat_cancel", "stardust_chat_cancel", "stardust_chat_pin", "stardust_chat_reorder", "stardust_chat_open", "stardust_chat_draft", "stardust_chat_regenerate", "stardust_chat_select_branch", "stardust_chat_delete_message", "stardust_chat_send", "stardust_chat_search", "stardust_chat_tool_catalog", "stardust_chat_tool_decision", "stardust_assistant_tool_grants", "stardust_assistant_tool_revoke", "stardust_assistant_presets", "stardust_mcp_servers", "stardust_mcp_server_create", "stardust_mcp_server_save", "stardust_mcp_server_refresh", "stardust_mcp_server_delete"]);
assert.deepEqual(writes[5].payload, { action: "stardust_chat_send", topic_id: "topic", input: "  raw\ntext  ", models: [{ provider: "Alpha", model: "a" }], parent_response_id: "a", languages: { sourceLanguage: "auto", targetLanguage: "zh" } });
assert.equal(writes[7].payload.response_id, "a");
assert.ok(!Object.hasOwn(writes[8].payload, "response_id"));
assert.deepEqual(writes.slice(9, 13).map((c) => c.payload), [
  { action: "stardust_chat_pin", topic_id: "topic", pinned: true },
  { action: "stardust_chat_reorder", assistant_id: "default", purpose: "chat", topic_ids: ["b", "a"] },
  { action: "stardust_chat_open", topic_id: "topic" },
  { action: "stardust_chat_draft", topic_id: "topic", draft: "  draft\n" },
], "Topic state commands must carry exact flat payloads and the raw draft");
assert.deepEqual(writes.slice(13, 17).map((c) => c.payload), [
  { action: "stardust_chat_regenerate", topic_id: "topic", exchange_id: "exchange", route: { provider: "Alpha", model: "a", thinking_mode: "disabled" } },
  { action: "stardust_chat_select_branch", topic_id: "topic", exchange_id: "exchange" },
  { action: "stardust_chat_delete_message", topic_id: "topic", message_id: "response" },
  { action: "stardust_chat_send", topic_id: "topic", input: "edited", models: [{ provider: "Alpha", model: "a" }], edit_exchange_id: "exchange", tools: [] },
], "Tree commands must name their node exactly");
assert.deepEqual(writes[17].payload, { scope: "stardust_chat_search", query: "  raw  query " }, "Search sends the query as typed");
assert.deepEqual(writes[22].payload, { scope: "stardust_assistant_presets" }, "Presets are a plain read");
assert.deepEqual(writes.slice(23).map((c) => c.payload), [
  { scope: "stardust_mcp_servers" },
  { action: "stardust_mcp_server_create", id: "files", server: mcpDraft },
  { action: "stardust_mcp_server_save", id: "files", expected_revision: 2, server: mcpDraft },
  { action: "stardust_mcp_server_refresh", id: "files" },
  { action: "stardust_mcp_server_delete", id: "files", expected_revision: 3 },
], "MCP commands must name the server, its revision and its definition exactly");
assert.deepEqual(writes.slice(18, 22).map((c) => c.payload), [
  { scope: "stardust_chat_tool_catalog" },
  { action: "stardust_chat_tool_decision", topic_id: "topic", response_id: "response", tool_id: "tool", decision: "always" },
  { scope: "stardust_assistant_tool_grants", assistant_id: "default" },
  { action: "stardust_assistant_tool_revoke", assistant_id: "default", tool: "capability.plugin.echo.run" },
], "Tool commands must name the call or the assistant's grant exactly");
console.log("Stardust chat protocol passed: independent defaults, owned flat commands, raw text, strict event identity, independent sequences, terminal fencing, tool call events and decisions, MCP server commands, pinned order, reopen, raw drafts, tree commands, @ mentions and search");
