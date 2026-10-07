import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import ts from "typescript";

const load = (path, requireModule = () => { throw new Error("Unexpected module dependency"); }) => {
  const source = readFileSync(new URL(path, import.meta.url), "utf8");
  const module = { exports: {} };
  new Function("require", "module", "exports", ts.transpileModule(source, { fileName: path, compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020, jsx: ts.JsxEmit.ReactJSX } }).outputText)(requireModule, module, module.exports);
  return module.exports;
};
const files = load("../src/Service/stardustResourceFile.ts");
const buffer = (bytes) => Uint8Array.from(bytes).buffer;
for (const length of [1, 2, 3, 24575, 24576, 24577, 49155]) {
  const bytes = Uint8Array.from({ length }, (_, index) => index % 256);
  assert.equal(await files.stardustResourceFileBase64({ size: length, arrayBuffer: async () => buffer(bytes) }), Buffer.from(bytes).toString("base64"));
}
let read = false;
await assert.rejects(() => files.stardustResourceFileBase64({ size: 16 * 1024 * 1024 + 1, arrayBuffer: async () => { read = true; return new ArrayBuffer(1); } }), /16 MiB/);
assert.equal(read, false, "Advertised oversize file was read");
await assert.rejects(() => files.stardustResourceFileBase64({ size: 3, arrayBuffer: async () => new ArrayBuffer(2) }), /读取不完整/);
await assert.rejects(() => files.stardustResourceFileBase64({ size: 0, arrayBuffer: async () => new ArrayBuffer(0) }), /为空/);
await assert.rejects(() => files.stardustResourceFileBase64({ size: 1, arrayBuffer: async () => { throw Error("read failure"); } }), /read failure/);
for (const signature of [[137,80,78,71,13,10,26,10], [255,216,255], [82,73,70,70,0,0,0,0,87,69,66,80]]) {
  const bytes = new Uint8Array(8 * 1024 * 1024 + 1); bytes.set(signature);
  await assert.rejects(() => files.stardustResourceFileBase64({ size: bytes.length, arrayBuffer: async () => bytes.buffer }), /8 MiB/);
}
const preview = load("../src/UI/StardustResourcePreview.tsx", (id) => id === "react/jsx-runtime" ? {} : id.endsWith("stardustResourceFile") ? files : load("../src/Service/stardustResourceTypes.ts"));
const content = { resource: { kind: "image" }, revision: { mimeType: "image/png", byteLen: 3 }, originalBase64: "YWJj" };
assert.equal(preview.stardustResourceImageUrl(content), "data:image/png;base64,YWJj");
for (const malformed of [{ ...content, revision: { mimeType: "image/svg+xml", byteLen: 3 } }, { ...content, originalBase64: "javascript:alert(1)" }, { ...content, revision: { mimeType: "image/png", byteLen: 8 * 1024 * 1024 + 1 } }]) assert.equal(preview.stardustResourceImageUrl(malformed), null);

const calls = [];
const bus = load("../src/Service/commandBus.ts", (id) => {
  assert.equal(id, "@tauri-apps/api/core"); return { invoke: async (name, args) => { assert.equal(name, "dispatch_app_command"); calls.push(args.command); return { ok: true, payload: {} }; } };
}).commandBus;
await bus.getStardustResources(); await bus.getStardustResource("doc"); await bus.getStardustResourceContent("image", 1, true);
await bus.importStardustResource("../display only.txt", "YWJj", "text/plain");
await bus.createStardustNote("Title", "  exact\nbody  "); await bus.saveStardustNote("note", 2, "Title2", "  new body  "); await bus.deleteStardustResource("note", 3);
await bus.getStardustKnowledgeBases(); await bus.getStardustKnowledgeBase("kb"); await bus.createStardustKnowledgeBase("Sources", [{ id: "note", revision: 1 }]);
await bus.updateStardustKnowledgeBase("kb", 1, "Sources", [{ id: "note", revision: 2 }]); await bus.deleteStardustKnowledgeBase("kb", 2); await bus.searchStardustKnowledgeBase("kb", 2, " keyword ", 6);
await bus.getStardustKnowledgeIndex(); await bus.retryStardustKnowledgeIndex(); calls.splice(-2).forEach((command, index) => assert.deepEqual(command.payload, index ? { action: "stardust_knowledge_index_retry" } : { scope: "stardust_knowledge_index" }));
await bus.sendStardustChat({ topicId: "topic", input: "q", models: [{ provider: "Alpha", model: "a" }], attachmentRefs: [{ id: "image", revision: 1 }], noteRefs: [{ id: "note", revision: 2 }], knowledgeBaseRefs: [{ id: "kb", expectedRevision: 2 }] });
assert.ok(calls.every((command) => command.source === "ui.frontend" && command.target === "runtime.elaina"));
assert.deepEqual(calls[2].payload, { scope: "stardust_resource_content", resource_id: "image", revision: 1, include_original: true });
assert.deepEqual(calls[3].payload, { action: "stardust_resource_import", display_name: "../display only.txt", file_base64: "YWJj", mime_type: "text/plain" });
assert.equal(calls[4].payload.text, "  exact\nbody  "); assert.equal(calls[5].payload.expected_revision, 2);
assert.equal(calls[10].payload.knowledge_base_id, "kb"); assert.equal(calls[10].payload.expected_revision, 1);
assert.deepEqual(calls[13].payload.attachment_refs, [{ id: "image", revision: 1 }]); assert.deepEqual(calls[13].payload.note_refs, [{ id: "note", revision: 2 }]); assert.deepEqual(calls[13].payload.knowledge_base_refs, [{ id: "kb", expectedRevision: 2 }]);
assert.ok(calls.every((command) => !Object.keys(command.payload).some((key) => ["path", "file_path", "filename"].includes(key))), "Selected bytes became an arbitrary path request");
// The semantic index: strict parsing and the words the knowledge view shows.
const index = load("../src/Service/knowledgeIndex.ts");
const status = { embedder: "local-e5::m::prefix-v1", state: "indexing", error: null, knowledge: [{ knowledgeId: "kb", revision: 2, chunks: 8, embedded: 2 }] };
const event = (payload) => ({ id: "evt", source: "service.stardust.resources", target: "ui.frontend", payload: { owner: "stardust", workspace: "resources", event: "knowledge_index", status, ...payload } });
assert.deepEqual(index.parseKnowledgeIndexEvent(event({})), status);
for (const [name, bad] of [["source", { ...event({}), source: "service.stardust.hub" }], ["state", event({ status: { ...status, state: "done" } })],
  ["counts", event({ status: { ...status, knowledge: [{ knowledgeId: "kb", revision: 2, chunks: -1, embedded: 0 }] } })], ["event", event({ event: "hub_task" })]])
  assert.equal(index.parseKnowledgeIndexEvent(bad), null, `${name} was trusted`);
assert.deepEqual(index.knowledgeIndexView(status, "kb"), { tone: "busy", text: "正在建立语义索引：2/8 段；完成前检索结合已建好的部分。", share: 0.25 });
assert.equal(index.knowledgeIndexView({ ...status, state: "loading" }, "kb").text, "正在加载语义模型…已索引 2/8 段。");
assert.equal(index.knowledgeIndexView({ ...status, state: "idle", knowledge: [{ knowledgeId: "kb", revision: 2, chunks: 8, embedded: 8 }] }, "kb").tone, "done");
assert.equal(index.knowledgeIndexView({ ...status, state: "unavailable", error: "no python" }, "kb").text, "语义索引暂不可用：no python。检索暂时只用关键词。");
assert.equal(index.knowledgeIndexView(status, "other").tone, "empty");
// Citations: excerpts a topic knows, bracketed ids in answers, the cited lines.
const cite = load("../src/Service/stardustCitations.ts");
const quote = (citationId, lineStart = 2, lineEnd = 3, page = null) => ({ citationId, source: { id: "doc", revision: 4 }, displayName: "Doc", text: "t", contentHash: "h", page, collectionId: null, collectionRevision: null, lineStart, lineEnd });
const searchResult = (excerpts) => JSON.stringify({ status: "succeeded", result: { search: { excerpts }, trust: "untrusted_source_data" } });
const known = cite.topicExcerpts([
  { contextSnapshot: { excerpts: [quote("a")] }, responses: [{ toolCalls: [
    { name: "capability.stardust_search_knowledge", status: "completed", result: searchResult([quote("b"), quote("a", 9, 9), { citationId: "broken" }]) },
    { name: "capability.stardust_search_knowledge", status: "failed", result: searchResult([quote("failed")]) },
    { name: "capability.stardust_read_source", status: "completed", result: searchResult([quote("other tool")]) },
    { name: "capability.stardust_search_knowledge", status: "completed", result: "not json" },
  ] }] },
]);
assert.deepEqual([...known.keys()], ["a", "b"], "snapshot excerpts first, then completed search results, valid ones only");
assert.equal(known.get("a").lineStart, 2, "an earlier excerpt keeps its id");
assert.deepEqual(cite.splitCitations("见 [a]，[citationId: b, a] 与 [c] [a b]", known), ["见 ", { ids: ["a"] }, "，", { ids: ["b", "a"] }, " 与 [c] ", { ids: ["a", "b"] }]);
assert.deepEqual([...cite.citationNumbers("[b] then [a] and [b]", known)], [["b", 1], ["a", 2]]);
assert.deepEqual(cite.splitCitations("no citations", known), ["no citations"]);
const cited = { pages: [{ page: null, text: "1\n2\n3\n4\n5\n6\n7\n8\n9" }] };
assert.deepEqual(cite.citedLines(cited, quote("a", 5, 6)).map((line) => `${line.number}${line.cited ? "*" : ""}`), ["2", "3", "4", "5*", "6*", "7", "8", "9"]);
assert.equal(cite.citedLines(cited, quote("a", 9, 10)), null, "lines past the page");
assert.equal(cite.citedLines({ pages: [{ page: 1, text: "x" }, { page: 2, text: "y" }] }, quote("a", 1, 1, 3)), null, "an unknown page");
assert.equal(cite.citedLines({ pages: [{ page: 1, text: "x" }, { page: 2, text: "y\nz" }] }, quote("a", 2, 2, 2))[1].text, "z");
console.log("Stardust resources protocol passed: intact bounded bytes, safe image previews, owned CRUD/CAS, explicit pinned chat references, the semantic index status and citations");
