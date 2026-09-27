// Render actual settings controls against saved/running/error states without a desktop.
import assert from "node:assert/strict";
import { build } from "esbuild";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";

const require = createRequire(import.meta.url);
const output = await build({
  entryPoints: [fileURLToPath(new URL("../src/UI/Settings/VoiceRuntimeModeSettings.tsx", import.meta.url))],
  bundle: true, write: false, platform: "node", format: "cjs", jsx: "automatic",
  external: ["react", "react/jsx-runtime"],
});
const component = { exports: {} };
new Function("require", "module", "exports", output.outputFiles[0].text)(require, component, component.exports);
const { VoiceRuntimeModeSettings } = component.exports;
const base = {
  service: "style-bert-vits2-jpextra",
  available: true, unavailable_reason: null,
  policy: { saved_mode: "balanced", requested_mode: "balanced", effective_mode: "balanced",
    performance_available: true, reason: null, override_mode: null },
  running_mode: "balanced", running_reason: null, online: true,
  restart_required: false, restart_available: true,
};
const render = (status = base, extra = {}) => renderToStaticMarkup(React.createElement(VoiceRuntimeModeSettings, {
  settings: { status, busy: false, error: null, refresh: async () => {}, save: async () => {}, restart: async () => {}, ...extra },
  serviceBusy: false,
}));
assert.match(render(), /checked="" value="balanced"|value="balanced" checked=""/);
assert.doesNotMatch(render(), /重启语音服务并应用/);
const pending = { ...base, policy: { ...base.policy, saved_mode: "performance", effective_mode: "performance" }, restart_required: true };
assert.match(render(pending), /重启语音服务并应用/);
assert.match(render(pending), /已保存：性能 · 当前运行：均衡/);
assert.doesNotMatch(render({ ...pending, restart_available: false }), /重启语音服务并应用/);
assert.match(render({ ...pending, restart_available: false }), /原来的启动方式重启/);
const unavailable = render({ ...base, policy: { ...base.policy, performance_available: false } });
assert.match(unavailable, /<input[^>]*disabled=""[^>]*value="performance"|<input[^>]*value="performance"[^>]*disabled=""/);
assert.match(render({ ...base, policy: { ...base.policy, override_mode: "performance" } }), /fieldset disabled=""/);
assert.match(render(null, { busy: true }), /正在读取运行模式/);
assert.match(render(base, { error: "磁盘不可写" }), /role="alert"[^>]*>运行模式操作失败：磁盘不可写/);
assert.match(render({ ...base, available: false, policy: null, unavailable_reason: "尚未准备" }), /尚未准备/);
console.log("Voice runtime mode settings: 9 rendered state checks passed.");
