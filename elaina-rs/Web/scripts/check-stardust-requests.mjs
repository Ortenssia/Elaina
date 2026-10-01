import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const source = readFileSync(fileURLToPath(new URL("../src/Service/commandBus.ts", import.meta.url)), "utf8");
const output = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020 },
}).outputText;
const requests = [];
const module = { exports: {} };
new Function("require", "module", "exports", output)((id) => {
  assert.equal(id, "@tauri-apps/api/core");
  return { invoke: async (name, { command }) => {
    assert.equal(name, "dispatch_app_command");
    requests.push(command);
    return { ok: true, payload: {}, command_id: command.id };
  } };
}, module, module.exports);
const { commandBus } = module.exports;

await commandBus.sendDialogueText("Lumos", { sessionId: "shared.session", turnContext: { origin: "direct" } });
await commandBus.sendDialogueText("Stardust", { sessionId: "shared.session", turnContext: {
  origin: "direct", conversation: { sessionId: "shared.session" },
} });
assert.equal(requests[0].target, "engine.dialogue");
assert.equal(requests[1].target, "engine.stardust.conversation");
assert.equal(requests[1].payload.owner, "stardust");
assert.equal(requests[1].payload.subsystem, "conversation");
assert.deepEqual(requests[1].payload.turn_context.conversation, { sessionId: "shared.session" });
assert.notEqual(requests[0].correlation_id, requests[1].correlation_id);
assert.notEqual(requests[0].id, requests[1].id);
await commandBus.interruptConversation("shared.session", { kind: "turn_timeout", turn_id: requests[1].correlation_id });
assert.equal(requests[2].target, "engine.stardust.conversation");
assert.equal(requests[2].payload.session_id, "shared.session");
assert.equal(requests[2].payload.turn_id, requests[1].correlation_id);
assert.equal(requests[2].payload.owner, "stardust");
assert.equal(requests[2].payload.subsystem, "conversation");
await commandBus.getConversationSession("shared.session");
await commandBus.selectConversationAlternative("shared.session", "alternative-a");
assert.equal(requests[3].payload.scope, "conversation_session");
assert.equal(requests[4].payload.action, "conversation_select_alternative");
assert.throws(() => commandBus.startDialogueTextTracked("bad", { sessionId: " shared.session " }), /canonical explicit sessionId/);

const customRequest = {
  provider: "fixture", model: "fixture", system_prompt: "fixture",
  messages: [{ role: "user", content: "room fixture" }],
};
await commandBus.sendCustomAgentMessage(customRequest);
await commandBus.sendCustomAgentMessage({ ...customRequest,
  conversation_id: "shared.session", participant_id: "participant.a",
});
const [unscopedCustom, roomCustom] = requests.slice(-2);
assert.equal(unscopedCustom.target, "engine.dialogue");
assert.equal(unscopedCustom.payload.session_id, undefined);
assert.equal(unscopedCustom.payload.turn_context, undefined);
assert.equal(roomCustom.target, "engine.stardust.conversation");
assert.equal(roomCustom.kind, "dialogue_custom_agent");
assert.equal(roomCustom.payload.session_id, "shared.session");
assert.equal(roomCustom.payload.conversation_id, "shared.session");
assert.equal(roomCustom.payload.participant_id, "participant.a");
assert.equal(roomCustom.payload.owner, "stardust");
assert.equal(roomCustom.payload.subsystem, "conversation");
assert.deepEqual(roomCustom.payload.turn_context, {
  origin: "direct", conversation: { sessionId: "shared.session" },
});
assert.deepEqual(roomCustom.payload.messages, customRequest.messages);
assert.notEqual(unscopedCustom.correlation_id, roomCustom.correlation_id);
const dispatchedBeforeInvalidScopes = requests.length;
for (const scope of [
  { conversation_id: "shared.session" },
  { participant_id: "participant.a" },
  { conversation_id: "", participant_id: "participant.a" },
  { conversation_id: " shared.session ", participant_id: "participant.a" },
  { conversation_id: "shared.session", participant_id: "" },
  { conversation_id: "shared.session", participant_id: " participant.a " },
  { conversation_id: "shared/session", participant_id: "participant.a" },
]) {
  assert.throws(() => commandBus.sendCustomAgentMessage({ ...customRequest, ...scope }),
    /Custom agent room scope requires/);
}
assert.equal(requests.length, dispatchedBeforeInvalidScopes, "Invalid room scopes must fail before dispatch");
console.log("Lumos/Stardust request identity, room ownership, targeted interruption, persistence dispatch and invalid IDs passed.");
