import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import ts from "typescript";

const load = (path, requireModule = () => { throw Error("Unexpected module dependency"); }) => {
  const source = readFileSync(new URL(path, import.meta.url), "utf8"), module = { exports: {} };
  new Function("require", "module", "exports", ts.transpileModule(source, { fileName: path, compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2020 } }).outputText)(requireModule, module, module.exports);
  return module.exports;
};
const types = load("../src/Service/stardustDrawingTypes.ts"), state = load("../src/Service/stardustDrawingState.ts", () => types);
const runtime = load("../src/Service/tts.ts");
assert.deepEqual(runtime.normalizeStardustConfig({ image_primary: { provider: "Lumos", model: "image" }, modelPrimary: { provider: "Chapter", model: "text" } }).workbench.drawing, { defaultModel: null });
const normalized = runtime.normalizeStardustConfig({ workbench: { drawing: { defaultModel: { provider: "Alpha", model: "image" }, future: "retain" }, future: true } });
assert.equal(normalized.workbench.drawing.future, "retain"); assert.equal(normalized.workbench.future, true);
const encoded = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==", bytes = Buffer.from(encoded, "base64");
const queued = { id: "drawing.1", workspaceId: "default", prompt: "  exact\n画面  ", route: { provider: "Alpha", model: "image" }, options: {}, status: "queued", seq: 0, revision: 1, error: null, artifact: null, createdAt: "2026-10-02", updatedAt: "2026-10-02" };
const completed = { ...queued, status: "completed", seq: 2, revision: 3, artifact: { mimeType: "image/png", width: 1, height: 1, byteLen: bytes.length, contentHash: createHash("sha256").update(bytes).digest("hex") } };
assert.equal(state.mergeStardustDrawingJob(completed, queued), completed, "Queued acknowledgement overwrote completed read");
assert.equal(state.mergeStardustDrawingJob(completed, { ...completed, status: "running", artifact: null, seq: 3, revision: 4 }), completed, "Late active result revived terminal job");
assert.equal(state.mergeStardustDrawingJob(queued, { ...completed, prompt: "different" }), queued, "Other identity was merged");
assert.equal(state.mergeStardustDrawingJob(queued, { ...completed, revision: 10 }), queued, "Broken revision/seq was merged");
for (const artifact of [{ ...completed.artifact, width: 8193 }, { ...completed.artifact, width: 8192, height: 8192 }, { ...completed.artifact, byteLen: 16 * 1024 * 1024 + 1 }, { ...completed.artifact, mimeType: "image/svg+xml" }]) assert.equal(state.isStardustDrawingJob({ ...completed, artifact }), false);
// The rendered suite exercises actual browser decoding; this protocol check
// supplies deterministic dimensions to cover byte/hash/identity rejection.
globalThis.Image = class { naturalWidth = 1; naturalHeight = 1; set src(value) { if (value) queueMicrotask(() => this.onload()); } };
assert.equal(await state.stardustDrawingImageUrl({ job: completed, originalBase64: encoded }, completed), "data:image/png;base64," + encoded);
for (const image of [{ job: { ...completed, id: "other" }, originalBase64: encoded }, { job: completed, originalBase64: "javascript:alert(1)" }, { job: completed, originalBase64: encoded.slice(0, -4) }, { job: { ...completed, artifact: { ...completed.artifact, contentHash: "0".repeat(64) } }, originalBase64: encoded }]) await assert.rejects(() => state.stardustDrawingImageUrl(image, image.job.id === "other" ? completed : image.job));
const wrongDimensions = { ...completed, artifact: { ...completed.artifact, width: 2 } };
await assert.rejects(() => state.stardustDrawingImageUrl({ job: wrongDimensions, originalBase64: encoded }, wrongDimensions), /尺寸/);
const calls = [];
const bus = load("../src/Service/commandBus.ts", (id) => { assert.equal(id, "@tauri-apps/api/core"); return { invoke: async (name, args) => { assert.equal(name, "dispatch_app_command"); calls.push(args.command); return { ok: true, payload: args.command.payload.action === "stardust_drawing_export_original" ? { status: "saved", filename: "original.png", path: "/chosen/original.png" } : args.command.payload.action === "stardust_choose_output_directory" ? { status: "selected", path: "/chosen" } : {} }; } }; }).commandBus;
await bus.getStardustDrawingJobs(); await bus.getStardustDrawingJob("drawing.1"); await bus.getStardustDrawingImage("drawing.1");
await bus.startStardustDrawing({ workspaceId: "default", workspaceRevision: 1, prompt: queued.prompt, route: queued.route, options: {} }); await bus.cancelStardustDrawing("drawing.1"); await bus.deleteStardustDrawing("drawing.1");
assert.ok(calls.every((c) => c.source === "ui.frontend" && c.target === "runtime.elaina"));
assert.deepEqual(calls.map((c) => c.payload), [{ scope: "stardust_drawing_jobs" }, { scope: "stardust_drawing_job", job_id: "drawing.1" }, { scope: "stardust_drawing_image", job_id: "drawing.1" }, { action: "stardust_drawing_start", prompt: queued.prompt, route: queued.route, options: {}, workspace_id: "default", workspace_revision: 1 }, { action: "stardust_drawing_cancel", job_id: "drawing.1" }, { action: "stardust_drawing_delete", job_id: "drawing.1" }]);
assert.ok(calls.every((c) => !Object.keys(c.payload).some((key) => ["path", "url", "thinking_mode", "image_primary"].includes(key))));
const catalog = { revision: 1, selectedId: "default", workspaces: [{ id: "default", name: "绘图", revision: 1, defaultModel: null, options: { size: null, quality: null }, outputDirectory: null }] };
assert.equal(state.isStardustDrawingWorkspaceCatalog(catalog), true);
for (const invalid of [{ ...catalog, selectedId: "missing" }, { ...catalog, revision: 0 }, { ...catalog, workspaces: [] }, { ...catalog, workspaces: [...catalog.workspaces, ...catalog.workspaces] }]) assert.equal(state.isStardustDrawingWorkspaceCatalog(invalid), false);
assert.equal(state.stardustDrawingWorkspaceId({ ...queued, workspaceId: "removed" }, catalog), "default");
assert.equal(state.mergeStardustDrawingJob(queued, { ...completed, workspaceId: "other" }), queued, "A drawing moved between workspaces during a status update");
await bus.getStardustDrawingWorkspaces(); await bus.saveStardustDrawingWorkspaces(catalog, 1);
assert.equal(await bus.pickStardustOutputDirectory("/chosen"), "/chosen");
assert.equal((await bus.exportStardustDrawingImage("drawing.1", "default", 3)).status, "saved");
assert.deepEqual(calls.slice(-4).map((c) => c.payload), [{ scope: "stardust_drawing_workspaces" }, { action: "stardust_drawing_workspaces_save", catalog, expected_revision: 1 }, { action: "stardust_choose_output_directory", initial_directory: "/chosen" }, { action: "stardust_drawing_export_original", job_id: "drawing.1", save_as: true, workspace_id: "default", expected_revision: 3 }]);
assert.ok(!Object.keys(calls.at(-1).payload).some((key) => ["base64", "preview", "imageUrl", "path"].includes(key)), "Image export used a frontend preview or path instead of the authoritative job");
console.log("Stardust drawing protocol passed: owned explicit routes, independent defaults, monotonic recovery, saved image hashes/format/dimension bounds and literal prompt transport");
