import { existsSync, readFileSync, readdirSync } from "node:fs";
import { resolve, join } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
const workspace = resolve(fileURLToPath(new URL("../..", import.meta.url)));
const removed = [
  "crates/core/src/domain/rp.rs", "crates/core/src/infra/database/json_rp.rs",
  "crates/core/src/runtime/settings/rp.rs", "crates/core/src/service/dialogue/rp.rs",
  "crates/core/src/service/dialogue/rp_prompt_builder.rs", "crates/core/src/service/dialogue/rp_prompt_contract.rs",
  "Web/src/Service/rpBeatEvents.ts", "Web/src/Service/roleplayAudioEvents.ts", "Web/src/Service/roleplaySession.ts",
  "Web/src/UI/RoleplayConversation.tsx", "Web/src/UI/RoleplayChapterSettings.tsx",
  "Web/scripts/check-rp-presentation-routing.mjs",
  // The Agent workspace, merged into chat in Workbench 0.5.
  "crates/core/src/service/stardust/agent", "crates/core/src/infra/database/json_stardust_agent.rs",
  "crates/core/src/interface/stardust_agent.rs", "crates/core/src/runtime/settings/agent.rs",
  "crates/core/src/ops/stardust_agent.rs", "Web/src/UI/StardustAgentWorkspace.tsx",
  "Web/src/UI/StardustAgentReceipt.tsx", "Web/src/Service/useStardustAgent.ts",
  "Web/src/Service/stardustAgentTypes.ts", "Web/src/Service/stardustAgentState.ts",
  "Web/scripts/check-stardust-agent.mjs", "Web/scripts/check-stardust-agent-protocol.mjs",
  // The Code workspace and DeepSeek Harness, replaced by the Coding Hub in Workbench 0.6.
  "crates/core/src/service/stardust/code", "crates/core/src/infra/stardust_code",
  "crates/core/src/interface/stardust_code.rs", "crates/core/src/infra/database/json_stardust_code.rs",
  "crates/core/src/runtime/settings/code.rs", "crates/core/src/runtime/stardust_code_host.rs",
  "crates/core/src/ops/stardust_code.rs", "Web/src/UI/StardustCodeWorkspace.tsx",
  "Web/src/UI/StardustCodePluginSettings.tsx", "Web/src/UI/StardustCodeDefaultPlugin.tsx",
  "Web/src/Service/useStardustCode.ts", "Web/src/Service/stardustCodeTypes.ts",
  "Web/src/Service/stardustCodeState.ts", "Web/scripts/check-stardust-code.mjs",
  "Web/scripts/check-stardust-code-protocol.mjs",
];
for (const file of removed) assert.ok(!existsSync(join(workspace, file)), `Retired implementation remains: ${file}`);
const retiredSymbols = /\b(?:StardustAgentService|JsonStardustAgentStore|AgentToolInvocation|StardustAgentWorkspace|useStardustAgent|RpMode|RpTurnContext|RpBeatEvent|JsonRpSessionStore|RpConfig|StardustRpService|RoleplayConversation|RoleplayPromptContract|is_roleplay_surface|RP_BEAT_SCHEMA_ID|RP_CONTEXT_SCHEMA_ID)\b/;
const retiredCode = /\b(?:StardustCode\w*|CodeHarness\w*|CodeGovernance\w*|JsonStardustCodeStore|useStardustCode|stardust_code_\w+|ELAINA_CODE_HARNESS_FIXTURE_ROOT)\b/;
const roots = ["crates/core/src", "crates/tauri/src", "Web/src"];
function scan(path) {
  for (const entry of readdirSync(path, { withFileTypes: true })) {
    const file = join(path, entry.name);
    if (entry.isDirectory()) scan(file);
    else if (/\.(?:rs|ts|tsx)$/.test(file)) {
      const source = readFileSync(file, "utf8");
      assert.ok(!retiredSymbols.test(source), `Retired business symbol remains: ${file}`);
      assert.ok(!retiredCode.test(source), `Retired Code workspace symbol remains: ${file}`);
      assert.ok(!/code:\s*["']rp\./.test(source), `Retired business error contract remains: ${file}`);
    }
  }
}
roots.forEach(root => scan(join(workspace, root)));
const defaults = readFileSync(join(workspace, "crates/core/src/infra/loader/defaults/setting.yaml"), "utf8");
assert.ok(!/^\s*(?:roleplay|rp):/m.test(defaults), "Retired settings namespace remains in defaults");
const policy = readFileSync(join(workspace, "crates/core/src/service/stardust/conversation/service.rs"), "utf8");
assert.ok(!/\b(?:MemoryService|AgentRuntimePort|AgentProfileStore|LumosEngine|LifeState)\b/.test(policy), "Stardust execution has a Lumos business dependency");
const daily = readFileSync(join(workspace, "crates/core/src/service/dialogue/service.rs"), "utf8");
assert.ok(!/\b(?:ConversationStore|JsonConversationStore|ConversationBeatStreamParser|prepare_conversation_context)\b/.test(daily), "Lumos execution owns platform content");
assert.ok(!readFileSync(join(workspace, "Web/package.json"), "utf8").includes('"check:rp-presentation"'), "Retired gate remains active");
assert.ok(!/stardust_agent_(?:start|tasks|assistants)/.test(readFileSync(join(workspace, "Web/src/Service/commandBus.ts"), "utf8")), "Retired Agent commands remain");
assert.ok(!/check:stardust-code\b/.test(readFileSync(join(workspace, "Web/package.json"), "utf8")), "Retired Code gate remains active");
console.log("Stardust retirement inventory passed: removed modules/contracts and isolated owner dependencies.");
