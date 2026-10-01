import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const load = (path, requireModule = () => { throw new Error("Unexpected module dependency"); }) => {
  const source = readFileSync(fileURLToPath(new URL(path, import.meta.url)), "utf8");
  const output = ts.transpileModule(source, {
    fileName: path,
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020, jsx: ts.JsxEmit.ReactJSX },
  }).outputText;
  const module = { exports: {} };
  new Function("require", "module", "exports", output)(requireModule, module, module.exports);
  return module.exports;
};
const runtime = load("../src/Service/tts.ts");
assert.deepEqual(runtime.normalizeStardustConfig({}).promptPresets, {
  enabled: false, selectedPresetId: "", presets: [], preferCharacterPrompts: false,
}, "Old configuration must retain disabled prompt defaults");

// Execute the production component's controls and asynchronous save/review flow.
// This harness verifies state and protocol behavior; it does not claim pixel layout.
const element = (type, props) => ({ type, props });
const jsx = { jsx: element, jsxs: element };
const PromptSettings = load("../src/UI/ConversationPromptSettings.tsx", (id) => {
  assert.equal(id, "react/jsx-runtime");
  return jsx;
}).default;
let cursor = 0;
const slots = [];
let effectHasRun = false;
const react = {
  useState(initial) {
    const index = cursor++;
    if (!(index in slots)) slots[index] = initial;
    return [slots[index], (value) => { slots[index] = typeof value === "function" ? value(slots[index]) : value; }];
  },
  useEffect(effect) {
    if (!effectHasRun) { effectHasRun = true; effect(); }
  },
  useRef(initial) {
    const index = cursor++;
    return slots[index] ??= { current: initial };
  },
};
let saved = {
  companion: { session_id: "lumos.fixture" },
  stardust: runtime.normalizeStardustConfig({ director: {}, cardImportEnabled: true }),
};
const originalLumos = structuredClone(saved.companion);
let session = { id: "stardust.fixture", activeCharacterId: "elaina", importedCards: [{
  id: "card.fixture", name: "测试角色", reviewed: false, quarantinedFields: ["extensions"],
  systemPrompt: "角色主提示 {{original}}", postHistoryInstructions: "角色后置提示", promptInstructionsReviewed: false,
}] };
const reviews = [];
const imports = [];
const writes = [];
const configChanges = [];
let reviewFailure = false;
let reviewGate = null;
const commandBus = {
  getRuntimeConfig: async () => structuredClone(saved),
  saveStardustConfig: async (config) => {
    writes.push(structuredClone(config));
    saved.stardust = structuredClone(config);
  },
  importConversationCharacterCard: async (sessionId, card) => {
    imports.push([sessionId, card]);
    assert.equal(sessionId, session.id);
    return { ...session, importedCards: session.importedCards.map((candidate) => ({
      ...candidate, systemPrompt: card.data.system_prompt,
      postHistoryInstructions: card.data.post_history_instructions,
      reviewed: false, promptInstructionsReviewed: false,
    })) };
  },
  reviewConversationCharacterCard: async (sessionId, cardId, approved, prompts, expectedPrompts) => {
    reviews.push([sessionId, cardId, approved, prompts, expectedPrompts]);
    if (reviewFailure) throw new Error("fixture review denied");
    if (reviewGate) await reviewGate.promise;
    assert.equal(sessionId, session.id);
    const card = session.importedCards.find((candidate) => candidate.id === cardId);
    if (prompts === true) assert.deepEqual(expectedPrompts, {
      systemPrompt: card.systemPrompt, postHistoryInstructions: card.postHistoryInstructions,
    }, "Approval must include the exact currently previewed content");
    return { ...session,
      activeCharacterId: approved && prompts === undefined ? cardId
        : !approved && session.activeCharacterId === cardId ? "elaina" : session.activeCharacterId,
      importedCards: session.importedCards.map((candidate) => candidate.id === cardId
        ? { ...card, reviewed: approved,
          promptInstructionsReviewed: approved ? prompts ?? card.promptInstructionsReviewed : false,
        } : candidate),
    };
  },
};
const Settings = load("../src/UI/ConversationSettings.tsx", (id) => {
  if (id === "react/jsx-runtime") return jsx;
  if (id === "react") return react;
  if (id === "../Service/tts") return runtime;
  if (id === "../Service/commandBus") return { commandBus };
  if (id === "./ConversationPromptSettings") return { default: PromptSettings };
  throw new Error(`Unexpected dependency ${id}`);
}).default;
const render = () => {
  cursor = 0;
  return Settings({ sessionId: session.id, session,
    onSessionChange: (updated) => { session = updated; },
    onConfigChange: (updated) => configChanges.push(structuredClone(updated)), onClose: () => {},
  });
};
const allNodes = (node) => {
  if (Array.isArray(node)) return node.flatMap(allNodes);
  if (!node || typeof node !== "object") return [];
  if (typeof node.type === "function") return allNodes(node.type(node.props));
  return [node, ...allNodes(node.props?.children)];
};
const text = (node) => {
  if (node == null || typeof node === "boolean") return "";
  if (Array.isArray(node)) return node.map(text).join("");
  if (typeof node !== "object") return String(node);
  if (typeof node.type === "function") return text(node.type(node.props));
  return text(node.props?.children);
};
const button = (label) => {
  const result = allNodes(render()).find((node) => node.type === "button" && text(node) === label);
  assert(result, `Missing button ${label}`);
  return result;
};
const control = (label, type) => {
  const result = allNodes(render()).find((node) => node.type === "label" && text(node).startsWith(label));
  assert(result, `Missing label ${label}`);
  const field = allNodes(result).find((node) => node.type === type);
  assert(field, `Missing ${type} for ${label}`);
  return field;
};
const tick = async () => { await new Promise((resolve) => setTimeout(resolve, 0)); };
const deferred = () => {
  let resolve;
  const promise = new Promise((yes) => { resolve = yes; });
  return { promise, resolve };
};
const click = async (label) => {
  const target = button(label);
  assert(!target.props.disabled, `Disabled ${label}`);
  target.props.onClick();
  await tick();
};
const change = (label, type, value) => {
  const target = control(label, type);
  assert(!target.props.disabled, `Disabled ${label}`);
  target.props.onChange({ target: type === "input" && target.props.type === "checkbox"
    ? { checked: value } : { value } });
};
render();
await tick();
assert.equal(control("启用高级提示词", "input").props.checked, false);
assert.equal(control("启用高级提示词", "input").props.disabled, true);
assert.equal(reviews.length, 0, "Reading a card preview must not approve anything");
assert.equal(button("单独确认卡内提示词").props.disabled, true);

await click("新建预设");
const firstId = control("提示词预设", "select").props.value;
assert(firstId && firstId.length <= 64);
assert.equal(control("启用高级提示词", "input").props.checked, false, "Creating a preset must not enable it");
change("预设名称", "input", "自定义演绎");
change("主提示词／前置指令", "textarea", "创作主提示 {{char}}");
change("历史后指令", "textarea", "创作后置提示 {{user}}");
change("启用高级提示词", "input", true);
await click("保存篇章设置");
assert.equal(writes.length, 1);
assert.equal(writes[0].promptPresets.presets[0].mainPrompt, "创作主提示 {{char}}");
assert.equal(writes[0].promptPresets.presets[0].postHistoryInstructions, "创作后置提示 {{user}}");
assert.equal(configChanges[0].promptPresets.enabled, true);
assert.deepEqual(saved.companion, originalLumos, "Stardust save must leave Lumos unchanged");

change("主提示词／前置指令", "textarea", "😀".repeat(6001));
assert.equal(Array.from(control("主提示词／前置指令", "textarea").props.value).length, 6000,
  "UI must use the backend's Unicode character bound");
change("主提示词／前置指令", "textarea", "创作主提示 {{char}}");
await click("新建预设");
assert.notEqual(control("提示词预设", "select").props.value, firstId);
await click("删除所选预设");
assert.equal(control("提示词预设", "select").props.value, "", "Deleting must not silently choose another preset");
assert.equal(control("启用高级提示词", "input").props.checked, false);
change("提示词预设", "select", firstId);
assert.equal(control("预设名称", "input").props.value, "自定义演绎", "Existing preset edits must survive selection changes");

await click("确认角色");
assert.deepEqual(reviews.at(-1), [session.id, "card.fixture", true, undefined, undefined]);
assert.equal(session.importedCards[0].promptInstructionsReviewed, false,
  "Character confirmation must not approve card prompts");
// Start the real file input before stale preview handlers can review it.
const stalePromptApproval = button("单独确认卡内提示词");
const staleImportInput = control("导入 JSON", "input");
const read = deferred();
let duplicateFileReads = 0;
staleImportInput.props.onChange({ target: { files: [{ size: 128, text: () => read.promise }], value: "fixture.json" } });
const reviewsBeforeImport = reviews.length;
stalePromptApproval.props.onClick();
staleImportInput.props.onChange({ target: { files: [{ size: 128, text: () => { duplicateFileReads++; return Promise.resolve("{}"); } }], value: "duplicate.json" } });
assert.equal(reviews.length, reviewsBeforeImport, "Import lock must fence even stale review handlers before React rerenders");
assert.equal(duplicateFileReads, 0, "Import lock must be acquired before reading another file");
assert.equal(control("导入 JSON", "input").props.disabled, true);
assert.equal(button("单独确认卡内提示词").props.disabled, true);
assert.equal(button("停用角色").props.disabled, true);
read.resolve(JSON.stringify({ spec: "chara_card_v2", data: {
  system_prompt: "角色主提示 {{original}}", post_history_instructions: "替换后的后置提示",
} }));
await tick();
assert.equal(imports.length, 1);
assert.equal(session.importedCards[0].promptInstructionsReviewed, false, "Reimport must not opt into prompts");
assert.equal(session.activeCharacterId, "card.fixture");
const currentCharacterBadges = () => allNodes(render()).filter((node) => node.type === "span" && text(node) === "当前角色");
assert.equal(currentCharacterBadges().length, 0, "Unreviewed replacement must not show current-character status");
assert.equal(button("确认角色").props.disabled, false);
await click("确认角色");
assert.deepEqual(reviews.at(-1), [session.id, "card.fixture", true, undefined, undefined]);
assert.equal(currentCharacterBadges().length, 1);
reviewGate = deferred();
const importsBeforeReview = imports.length;
const approvalBeforeReview = button("单独确认卡内提示词");
const importBeforeReview = control("导入 JSON", "input");
approvalBeforeReview.props.onClick();
const reviewsAfterFirstApproval = reviews.length;
approvalBeforeReview.props.onClick();
importBeforeReview.props.onChange({ target: { files: [{ size: 128, text: () => {
  duplicateFileReads++; return Promise.resolve("{}");
} }], value: "blocked.json" } });
assert.equal(control("导入 JSON", "input").props.disabled, true);
assert.equal(button("单独确认卡内提示词").props.disabled, true);
assert.equal(reviews.length, reviewsAfterFirstApproval, "Review lock must fence stale duplicate handlers");
assert.equal(imports.length, importsBeforeReview);
assert.equal(duplicateFileReads, 0, "Review lock must fence imports before file.text");
reviewGate.resolve();
await tick();
reviewGate = null;
assert.deepEqual(reviews.at(-1), [session.id, "card.fixture", true, true, {
  systemPrompt: "角色主提示 {{original}}", postHistoryInstructions: "替换后的后置提示",
}]);
assert.equal(control("启用高级提示词", "input").props.checked, false,
  "Card prompt approval must not turn on master prompt settings");
await click("撤销提示词确认");
assert.deepEqual(reviews.at(-1), [session.id, "card.fixture", true, false, undefined]);
reviewFailure = true;
await click("单独确认卡内提示词");
assert(text(render()).includes("fixture review denied"), "Review rejection must be visible instead of an unhandled promise");
assert.equal(session.importedCards[0].promptInstructionsReviewed, false);
reviewFailure = false;

session.importedCards.push({ ...session.importedCards[0], id: "card.other", name: "另一角色",
  reviewed: true, systemPrompt: "", postHistoryInstructions: "", promptInstructionsReviewed: false,
});
await click("使用此角色");
assert.equal(session.activeCharacterId, "card.other");
assert.deepEqual(reviews.at(-1), [session.id, "card.other", true, undefined, undefined]);
await click("单独确认卡内提示词");
assert.equal(session.activeCharacterId, "card.other", "Prompt review of an inactive card must not select it");
assert.deepEqual(reviews.at(-1).slice(0, 4), [session.id, "card.fixture", true, true]);
await click("使用此角色");
assert.equal(session.activeCharacterId, "card.fixture", "Reviewed inactive cards must be selectable directly");
await click("停用角色");
assert.equal(session.activeCharacterId, "elaina");
assert.equal(session.importedCards[0].promptInstructionsReviewed, false);
await click("确认角色");

await click("复制到可编辑预设");
assert.equal(control("主提示词／前置指令", "textarea").props.value, "角色主提示 {{original}}");
assert.equal(control("启用高级提示词", "input").props.checked, false, "Copying card text must only create a draft");
change("优先使用已单独确认的角色卡提示词", "input", true);
change("提示词预设", "select", "");
change("启用高级提示词", "input", true);
await click("保存篇章设置");
assert.equal(saved.stardust.promptPresets.selectedPresetId, "");
assert.equal(saved.stardust.promptPresets.enabled, true, "Explicit card-only configuration is valid");
const latest = structuredClone(saved);
const staleMain = { ...saved, stardust: { ...saved.stardust,
  promptPresets: { enabled: false, selectedPresetId: "", presets: [], preferCharacterPrompts: false },
}, companion: { dialogue: { expansionBias: "balanced" }, interaction_language: "zh" }, tts_primary: { provider: "fixture", model: "fixture" } };
assert.deepEqual(runtime.mergeMainSettingsDraft(staleMain, latest).stardust.promptPresets,
  saved.stardust.promptPresets, "Stale main settings must preserve the newer Stardust prompt snapshot");

const requests = [];
const actualCommands = load("../src/Service/commandBus.ts", (id) => {
  assert.equal(id, "@tauri-apps/api/core");
  return { invoke: async (_name, { command }) => { requests.push(command); return { ok: true, payload: {} }; } };
}).commandBus;
await actualCommands.reviewConversationCharacterCard(session.id, "card.fixture", true);
const expectedPrompts = { systemPrompt: "  exact main\n", postHistoryInstructions: "\nexact post  " };
await actualCommands.reviewConversationCharacterCard(session.id, "card.fixture", true, true, expectedPrompts);
await actualCommands.reviewConversationCharacterCard(session.id, "card.fixture", true, false, expectedPrompts);
assert(!("prompt_instructions_reviewed" in requests[0].payload));
assert.equal(requests[1].payload.prompt_instructions_reviewed, true);
assert.equal(requests[2].payload.prompt_instructions_reviewed, false);
assert.equal(requests[1].payload.expected_system_prompt, expectedPrompts.systemPrompt);
assert.equal(requests[1].payload.expected_post_history_instructions, expectedPrompts.postHistoryInstructions);
assert(!("expected_system_prompt" in requests[0].payload));
assert(!("expected_post_history_instructions" in requests[0].payload));
assert(!("expected_system_prompt" in requests[2].payload));
assert(!("expected_post_history_instructions" in requests[2].payload));
assert.throws(() => actualCommands.reviewConversationCharacterCard(session.id, "card.fixture", true, true),
  /previewed prompt snapshot/);
assert.equal(requests.length, 3, "Incomplete approval must fail before dispatch");
assert(requests.every((request) => request.target === "runtime.elaina" && request.payload.session_id === session.id));
console.log("Stardust production prompt settings controls, Unicode bounds, save/readback, preview-bound approval, import/review locks, same-ID reimport, card-only selection, owner isolation and optional protocol flags passed.");
