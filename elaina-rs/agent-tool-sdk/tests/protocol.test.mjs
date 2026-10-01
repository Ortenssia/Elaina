import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { invokePlugin } from "../dist/src/index.js";

const envelope = (changes = {}) => JSON.stringify({
  schema_id: "elaina.plugin.sidecar.invoke", schema_version: "0.1",
  plugin_id: "test", source_id: "plugin.test", capability_id: "capability.echo",
  input: { payload: { text: "你好" }, context: {} }, ...changes,
});

test("mismatched identities, versions, and inherited handler names never execute", async () => {
  let calls = 0;
  const plugin = { id: "test", tools: { "capability.echo": () => { calls++; return { payload: {} }; } } };
  for (const change of [
    { plugin_id: "other" }, { source_id: "agent.test" }, { schema_version: "2" },
    { capability_id: "toString" }, { capability_id: "capability.missing" },
    { input: { payload: "bad" } },
  ]) {
    assert.equal((await invokePlugin(plugin, envelope(change))).ok, false);
  }
  assert.equal(calls, 0);
  assert.deepEqual(await invokePlugin(plugin, envelope()), { ok: true, payload: {}, artifacts: [] });
  assert.equal(calls, 1);
});

test("handler exceptions, malformed output, and oversized responses become protocol errors", async () => {
  for (const handler of [
    () => { throw new Error("provider failed"); },
    () => ({ payload: undefined }),
    () => ({ payload: {}, artifacts: [123] }),
    () => ({ payload: "x".repeat(51201) }),
    () => ({ payload: 1n }),
  ]) {
    assert.equal((await invokePlugin({ id: "test", tools: { "capability.echo": handler } }, envelope())).ok, false);
  }
});

test("compiled TypeScript example completes the actual stdin/stdout contract", () => {
  const entrypoint = fileURLToPath(new URL("../dist/examples/text-stats.js", import.meta.url));
  const result = spawnSync(process.execPath, [entrypoint], {
    input: envelope({ plugin_id: "text_stats", source_id: "plugin.text_stats",
      capability_id: "capability.ts_text_stats", input: { payload: { text: "你好 🌟\r\n旅行" }, context: {} } }),
    encoding: "utf8", timeout: 5000,
  });
  assert.equal(result.error, undefined);
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(JSON.parse(result.stdout), {
    ok: true, payload: { status: "succeeded", characters: 8, non_whitespace_characters: 5, lines: 2 }, artifacts: [],
  });
});
