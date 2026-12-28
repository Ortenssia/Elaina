#!/usr/bin/env node
/**
 * Isolated automated verification suite for P1-03 (`tavern_events.WORLDINFO_ENTRIES_LOADED`).
 *
 * Transpiles and executes Elaina Theater's real `tavernBridge.ts` and `theaterBridgeHost.ts`
 * modules (zero-eval via `ts.transpileModule` into a temporary directory) to verify:
 *   1. `WORLDINFO_ENTRIES_LOADED === "worldinfo_entries_loaded"` is exposed on `tavern_events`
 *      and `SillyTavern.event_types` / `SillyTavern.getContext().event_types`.
 *   2. A synthetic campus-story card receives per-turn cloned worldinfo buckets
 *      (`globalLore`, `characterLore`, `chatLore`, `personaLore`), strips `<plot_meta>` in its
 *      listener with exact trigger count === 1 per turn (both non-SPreset single-phase and
 *      SPreset two-phase pipelines), removes `<plot_meta>` from the final prompt messages,
 *      keeps raw persisted worldbook entries (`getWorldbook()`) intact with `<plot_meta>`, and
 *      preserves `stat_data` / variable state consistency.
 *   3. Async listeners, bounded timeout safety, `disable: true` / array filtering, and immutable
 *      `.map()` bucket replacement all work without leaking timers or crashing the turn.
 *   4. No hardcoded global `<plot_meta>` stripping occurs when a card does NOT register a
 *      `WORLDINFO_ENTRIES_LOADED` listener.
 *   5. Scriptless sessions incur zero interceptor roundtrips and produce byte-for-byte identical
 *      prompts.
 *   6. Optional local card smoke check via `ELAINA_THEATER_SMOKE_CARD=/path/to/card.json`
 *      (read-only; gracefully skipped when unset or absent).
 */
import assert from "node:assert/strict";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import ts from "typescript";

const webRoot = fileURLToPath(new URL("..", import.meta.url));
const smokeCardEnv = (process.env.ELAINA_THEATER_SMOKE_CARD || "").trim();
const realCardPath = smokeCardEnv ? resolve(smokeCardEnv) : "";

function createTsLoader() {
  const tempDir = mkdtempSync(join(tmpdir(), "elaina-worldinfo-event-test-"));
  const compiled = new Map();

  const stubCommandBus = join(tempDir, "__stub_command_bus.mjs");
  writeFileSync(
    stubCommandBus,
    `export const commandBus = { purgeSandboxProxyCache: async () => 0 };\n` +
      `export async function dispatchProtocolPayload() { return null; }\n`,
    "utf8",
  );

  const stubAmbientAudio = join(tempDir, "__stub_ambient_audio.mjs");
  writeFileSync(
    stubAmbientAudio,
    `export const theaterAmbientAudio = { applySlashBgmDirective: async () => {} };\n`,
    "utf8",
  );

  const stubTauriCore = join(tempDir, "__stub_tauri_core.mjs");
  writeFileSync(
    stubTauriCore,
    `export function convertFileSrc(p) { return "asset://" + String(p ?? ""); }\n` +
      `export async function invoke() { return null; }\n`,
    "utf8",
  );

  function resolveLocalTs(fromDir, spec) {
    const base = resolve(fromDir, spec);
    const candidates = [
      base,
      `${base}.ts`,
      `${base}.tsx`,
      `${base}.mjs`,
      join(base, "index.ts"),
      join(base, "index.tsx"),
    ];
    for (const c of candidates) {
      if (existsSync(c) && statSync(c).isFile()) return c;
    }
    return null;
  }

  function compileFile(absPath) {
    const norm = resolve(absPath);
    if (compiled.has(norm)) return compiled.get(norm);

    const rel = relative(join(webRoot, "src"), norm).replace(/\\/g, "/");
    const outPath = join(tempDir, rel.replace(/\.(?:tsx?|mts)$/i, ".mjs"));
    compiled.set(norm, outPath);

    const rawSrc = readFileSync(norm, "utf8");
    const transpiled = ts.transpileModule(rawSrc, {
      fileName: norm,
      compilerOptions: {
        module: ts.ModuleKind.ES2022,
        target: ts.ScriptTarget.ES2022,
        jsx: ts.JsxEmit.React,
        importsNotUsedAsValues: ts.ImportsNotUsedAsValues.Remove,
      },
    }).outputText;

    const fromDir = dirname(norm);
    const outDir = dirname(outPath);
    mkdirSync(outDir, { recursive: true });

    const rewritten = transpiled.replace(
      /(\bfrom\s+|\bimport\s*\(\s*)(['"])([^'"]+)\2/g,
      (full, prefix, quote, spec) => {
        if (spec === "@tauri-apps/api/core") {
          const relStub = relative(outDir, stubTauriCore).replace(/\\/g, "/");
          return `${prefix}${quote}${relStub.startsWith(".") ? relStub : `./${relStub}`}${quote}`;
        }
        if (spec.endsWith("/commandBus") || spec === "./commandBus") {
          const relStub = relative(outDir, stubCommandBus).replace(/\\/g, "/");
          return `${prefix}${quote}${relStub.startsWith(".") ? relStub : `./${relStub}`}${quote}`;
        }
        if (spec.endsWith("/theaterAmbientAudio")) {
          const relStub = relative(outDir, stubAmbientAudio).replace(/\\/g, "/");
          return `${prefix}${quote}${relStub.startsWith(".") ? relStub : `./${relStub}`}${quote}`;
        }
        if (!spec.startsWith(".")) return full;
        const targetTs = resolveLocalTs(fromDir, spec);
        if (!targetTs) return full;
        const targetMjs = compileFile(targetTs);
        let relMjs = relative(outDir, targetMjs).replace(/\\/g, "/");
        if (!relMjs.startsWith(".")) relMjs = `./${relMjs}`;
        return `${prefix}${quote}${relMjs}${quote}`;
      },
    );

    writeFileSync(outPath, rewritten, "utf8");
    return outPath;
  }

  return {
    async load(relFromSrc) {
      const absTs = join(webRoot, "src", relFromSrc);
      const mjsPath = compileFile(absTs);
      return import(`${pathToFileURL(mjsPath).href}?t=${Date.now()}`);
    },
    cleanup() {
      rmSync(tempDir, { recursive: true, force: true });
    },
  };
}

function setupMinimalWindowShim() {
  const listeners = new Map();
  const win = {
    location: { protocol: "http:", hostname: "tauri.localhost", origin: "http://tauri.localhost" },
    innerWidth: 1280,
    setTimeout,
    clearTimeout,
    setInterval,
    clearInterval,
    addEventListener(type, fn) {
      const list = listeners.get(type) ?? [];
      list.push(fn);
      listeners.set(type, list);
    },
    removeEventListener(type, fn) {
      const list = listeners.get(type);
      if (list) listeners.set(type, list.filter((cb) => cb !== fn));
    },
    dispatchEvent() {
      return true;
    },
    CustomEvent: class CustomEvent {
      constructor(type, init = {}) {
        this.type = type;
        this.detail = init.detail;
      }
    },
    postMessage() {},
  };
  win.window = win;
  win.self = win;
  win.top = win;
  win.parent = win;
  globalThis.window = win;
  globalThis.document = {
    readyState: "complete",
    addEventListener() {},
    removeEventListener() {},
    querySelector: () => null,
    querySelectorAll: () => [],
    getElementById: () => null,
    createElement: () => ({ style: {}, setAttribute() {}, appendChild() {} }),
    head: { appendChild() {} },
    body: { appendChild() {} },
  };
  return win;
}

function createFakeRpcAndDiagnostics() {
  const posted = [];
  const rpcCalls = [];
  const scriptErrors = [];
  const rpc = {
    post(msg) {
      posted.push(msg);
    },
    async request(method, params) {
      rpcCalls.push({ method, params });
      return { ok: true };
    },
  };
  const diagnostics = {
    recordScriptError(msg) {
      scriptErrors.push(String(msg));
    },
    reportError(scope, err) {
      scriptErrors.push(`${scope}: ${err instanceof Error ? err.message : String(err)}`);
    },
    recordWarning() {},
    recordExternalBlocked() {},
    recordRpcError() {},
    snapshot() {
      return { scriptErrors: [...scriptErrors] };
    },
  };
  return { rpc, diagnostics, posted, rpcCalls, scriptErrors };
}

const PLOT_META_RE = /<plot_meta>([\s\S]*?)<\/plot_meta>/g;
function stripPlotMeta(content) {
  return String(content || "").replace(PLOT_META_RE, "").replace(/^\s*\n/, "");
}

const loader = createTsLoader();
const results = [];

async function runCase(name, fn) {
  try {
    await fn();
    results.push({ name, pass: true });
  } catch (err) {
    results.push({
      name,
      pass: false,
      error: err instanceof Error ? err.stack || err.message : String(err),
    });
  }
}

try {
  const [tavernBridgeMod, bridgeHostMod] = await Promise.all([
    loader.load("Sandbox/tavernBridge.ts"),
    loader.load("Service/theaterBridgeHost.ts"),
  ]);

  const { installTavernBridge } = tavernBridgeMod;
  const {
    registerSessionPromptReadyInterceptor,
    dispatchSessionWorldInfoLoaded,
    dispatchSessionPromptReady,
  } = bridgeHostMod;

  const RAW_PLOT_ENTRY =
    `<plot_meta>\n` +
    `{\n  "id": "玲奈_档案室隔门的审批",\n  "group": "白石玲奈",\n  "date": "04月08日",\n  "priority": 10\n}\n` +
    `</plot_meta>\n` +
    `<Plot_Event>\n# 玲奈 Stage1：档案室隔门的审批\n- 简介：{{user}}在学生会外间核对预算。\n</Plot_Event>`;

  const RENDERED_PLOT_ENTRY = RAW_PLOT_ENTRY.replace("{{user}}", "旅人");
  const EXPECTED_STRIPPED_ENTRY = stripPlotMeta(RENDERED_PLOT_ENTRY);

  // ── Case 1: Canonical constant exposure ──
  await runCase("constant:tavern_events_and_event_types_expose_WORLDINFO_ENTRIES_LOADED", async () => {
    const win = setupMinimalWindowShim();
    const { rpc, diagnostics } = createFakeRpcAndDiagnostics();
    const bridge = installTavernBridge(
      {
        charName: "星穹学院",
        userName: "旅人",
        statData: { 世界: { 日期: "2025年4月8日" } },
        lorebookEntries: [],
        charWorldbookNames: { primary: "星穹学院", additional: [] },
      },
      rpc,
      diagnostics,
    );
    try {
      assert.equal(win.tavern_events.WORLDINFO_ENTRIES_LOADED, "worldinfo_entries_loaded");
      assert.equal(
        win.SillyTavern.event_types.WORLDINFO_ENTRIES_LOADED,
        "worldinfo_entries_loaded",
      );
      assert.equal(
        win.SillyTavern.getContext().event_types.WORLDINFO_ENTRIES_LOADED,
        "worldinfo_entries_loaded",
      );
    } finally {
      bridge.dispose?.();
    }
  });

  // ── Case 2: Synthetic single-phase turn (exact count=1, <plot_meta> stripped, raw intact, state consistent) ──
  await runCase("synthetic:academy_single_phase_strips_plot_meta_and_preserves_raw_worldbook", async () => {
    const win = setupMinimalWindowShim();
    const { rpc, diagnostics, scriptErrors } = createFakeRpcAndDiagnostics();
    const initialStat = {
      世界: { 日期: "2025年4月8日", 时间: "下午" },
      剧情推进: { 待推进: ["玲奈_档案室隔门的审批|04月08日|主楼学生会室"], 进行中: [], 已结束: [] },
    };
    const bridge = installTavernBridge(
      {
        charName: "星穹学院",
        userName: "旅人",
        statData: initialStat,
        variables: { mood: "calm" },
        charWorldbookNames: { primary: "星穹学院", additional: [] },
        worldbookNames: ["星穹学院"],
        lorebookEntries: [
          {
            uid: 27,
            id: "lore_27",
            book: "星穹学院",
            name: "【剧情事件】玲奈_档案室隔门的审批",
            keys: ["玲奈_档案室隔门的审批"],
            content: RAW_PLOT_ENTRY,
            enabled: true,
          },
        ],
      },
      rpc,
      diagnostics,
    );

    const sessionId = "sess_synthetic_academy_1";
    const unregister = registerSessionPromptReadyInterceptor(
      (payload) => bridge.runPromptReadyHook(payload),
      sessionId,
      "widget_session_host_1",
    );

    try {
      const callLog = [];
      let triggerCount = 0;

      // Listener pattern that strips <plot_meta> from per-turn worldinfo entries
      win.eventOn(win.tavern_events.WORLDINFO_ENTRIES_LOADED, (payload) => {
        triggerCount += 1;
        callLog.push("worldinfo_entries_loaded");
        assert.ok(Array.isArray(payload.globalLore), "globalLore must be array");
        assert.ok(Array.isArray(payload.characterLore), "characterLore must be array");
        assert.ok(Array.isArray(payload.chatLore), "chatLore must be array");
        assert.ok(Array.isArray(payload.personaLore), "personaLore must be array");
        for (const bucket of ["globalLore", "characterLore", "chatLore", "personaLore"]) {
          for (const entry of payload?.[bucket] || []) {
            if (String(entry?.content || "").includes("<plot_meta>")) {
              entry.content = stripPlotMeta(entry.content);
            }
          }
        }
      });

      // Downstream prompt-ready listener must observe already-stripped messages
      let sawPlotMetaInPromptReady = false;
      win.eventOn(win.tavern_events.CHAT_COMPLETION_PROMPT_READY, (data) => {
        callLog.push("chat_completion_prompt_ready");
        const joined = data.chat.map((m) => String(m.content || "")).join("\n");
        if (joined.includes("<plot_meta>")) sawPlotMetaInPromptReady = true;
      });

      const assembledMessages = [
        { role: "system", content: "你是星穹学院校园物语的叙述者。" },
        {
          role: "system",
          content: `# 本轮命中世界书\n${RENDERED_PLOT_ENTRY}\n\n普通设定条目内容。`,
        },
        { role: "user", content: "前往主楼学生会室核对预算。" },
      ];

      const worldInfoEntries = {
        globalLore: [],
        characterLore: [
          {
            uid: 27,
            id: "lore_27",
            world: "星穹学院",
            book: "星穹学院",
            comment: "【剧情事件】玲奈_档案室隔门的审批",
            name: "【剧情事件】玲奈_档案室隔门的审批",
            key: ["玲奈_档案室隔门的审批"],
            keys: ["玲奈_档案室隔门的审批"],
            keysecondary: [],
            content: RENDERED_PLOT_ENTRY,
            constant: false,
            selective: true,
            order: 100,
            position: 1,
            depth: 4,
            role: 0,
            disable: false,
            enabled: true,
          },
        ],
        chatLore: [],
        personaLore: [],
      };

      const finalMessages = await dispatchSessionPromptReady(
        assembledMessages,
        2500,
        sessionId,
        { worldInfoEntries, phase: "all" },
      );

      // 1. Exact trigger count === 1 per turn & ordering
      assert.equal(triggerCount, 1, `expected WORLDINFO_ENTRIES_LOADED triggerCount=1, got ${triggerCount}`);
      assert.deepEqual(callLog, ["worldinfo_entries_loaded", "chat_completion_prompt_ready"]);
      assert.equal(sawPlotMetaInPromptReady, false, "CHAT_COMPLETION_PROMPT_READY must see stripped prompt");

      // 2. Final assembled prompt has NO <plot_meta> while keeping <Plot_Event> and sibling entries
      const finalPromptText = finalMessages.map((m) => String(m.content || "")).join("\n");
      assert.ok(!finalPromptText.includes("<plot_meta>"), "final prompt must NOT contain <plot_meta>");
      assert.ok(!finalPromptText.includes("</plot_meta>"), "final prompt must NOT contain </plot_meta>");
      assert.ok(finalPromptText.includes(EXPECTED_STRIPPED_ENTRY), "final prompt must retain stripped <Plot_Event> body");
      assert.ok(finalPromptText.includes("普通设定条目内容。"), "sibling lorebook entries must remain intact");

      // 3. Raw stored lorebook entry returned via getWorldbook MUST still retain <plot_meta>
      const rawEntries = await win.getWorldbook("星穹学院");
      assert.ok(Array.isArray(rawEntries) && rawEntries.length === 1, "raw worldbook must still have 1 entry");
      assert.equal(rawEntries[0].content, RAW_PLOT_ENTRY, "raw getWorldbook entry must retain <plot_meta> intact");

      // 4. Caller's worldInfoEntries template was NOT mutated in-place (per-turn deep clone)
      assert.ok(
        worldInfoEntries.characterLore[0].content.includes("<plot_meta>"),
        "caller worldInfoEntries copy must not be mutated in-place",
      );

      // 5. Card variables / MVU stat_data remain consistent
      const mvuAfter = win.Mvu.getMvuData();
      assert.deepEqual(mvuAfter.stat_data, initialStat, "stat_data must remain consistent");
      const varsAfter = win.getVariables();
      assert.equal(varsAfter.mood, "calm", "local variables must remain consistent");
      assert.equal(scriptErrors.length, 0, `unexpected script errors: ${scriptErrors.join("; ")}`);
    } finally {
      unregister();
      bridge.dispose?.();
    }
  });

  // ── Case 3: SPreset two-phase flow (pre-SPreset worldinfo_only + post-SPreset prompt_ready -> triggerCount === 1) ──
  await runCase("synthetic:spreset_two_phase_triggers_worldinfo_once_before_spreset", async () => {
    const win = setupMinimalWindowShim();
    const { rpc, diagnostics } = createFakeRpcAndDiagnostics();
    const bridge = installTavernBridge(
      {
        charName: "星穹学院",
        userName: "旅人",
        statData: {},
        lorebookEntries: [{ id: "lore_27", book: "星穹学院", name: "事件", content: RAW_PLOT_ENTRY }],
      },
      rpc,
      diagnostics,
    );

    const sessionId = "sess_spreset_2phase";
    const unregister = registerSessionPromptReadyInterceptor(
      (payload) => bridge.runPromptReadyHook(payload),
      sessionId,
      "widget_spreset_host",
    );

    try {
      let wiCount = 0;
      let prCount = 0;
      win.eventOn(win.tavern_events.WORLDINFO_ENTRIES_LOADED, (payload) => {
        wiCount += 1;
        for (const entry of payload.characterLore) {
          if (String(entry.content || "").includes("<plot_meta>")) {
            entry.content = stripPlotMeta(entry.content);
          }
        }
      });
      win.eventOn(win.tavern_events.CHAT_COMPLETION_PROMPT_READY, () => {
        prCount += 1;
      });

      const initialMessages = [
        { role: "system", content: RENDERED_PLOT_ENTRY },
        { role: "user", content: "继续推进剧情" },
      ];
      const worldInfoEntries = {
        globalLore: [],
        characterLore: [{ uid: 27, id: "lore_27", world: "星穹学院", content: RENDERED_PLOT_ENTRY }],
        chatLore: [],
        personaLore: [],
      };

      // Phase A: before SPreset
      const beforeSPreset = await dispatchSessionWorldInfoLoaded(
        initialMessages,
        worldInfoEntries,
        2500,
        sessionId,
      );
      assert.equal(wiCount, 1, "Phase A must fire WORLDINFO_ENTRIES_LOADED once");
      assert.equal(prCount, 0, "Phase A must NOT fire CHAT_COMPLETION_PROMPT_READY");
      assert.ok(!String(beforeSPreset[0].content).includes("<plot_meta>"), "SPreset must see stripped prompt");

      // Simulated SPreset wrapping
      const afterSPreset = beforeSPreset.map((m) => ({ ...m }));

      // Phase B: after SPreset (`phase: "prompt_ready"`)
      const finalMessages = await dispatchSessionPromptReady(afterSPreset, 2500, sessionId, {
        phase: "prompt_ready",
      });
      assert.equal(wiCount, 1, "Phase B must NOT double-fire WORLDINFO_ENTRIES_LOADED");
      assert.equal(prCount, 1, "Phase B must fire CHAT_COMPLETION_PROMPT_READY once");
      assert.ok(!String(finalMessages[0].content).includes("<plot_meta>"));
    } finally {
      unregister();
      bridge.dispose?.();
    }
  });

  // ── Case 4: Async listener, bounded timeout, disable/remove, and immutable .map() replacement ──
  await runCase("synthetic:async_listener_bounded_timeout_disable_and_map_replacement", async () => {
    const win = setupMinimalWindowShim();
    const { rpc, diagnostics } = createFakeRpcAndDiagnostics();
    const bridge = installTavernBridge(
      { charName: "测试卡", userName: "旅人", statData: {}, lorebookEntries: [] },
      rpc,
      diagnostics,
    );

    try {
      let asyncDone = false;
      win.eventOn(win.tavern_events.WORLDINFO_ENTRIES_LOADED, async (payload) => {
        await new Promise((r) => setTimeout(r, 15));
        asyncDone = true;
        // Disable global entry
        if (payload.globalLore[0]) {
          payload.globalLore[0].disable = true;
        }
        // Immutable .map() replacement on chatLore
        payload.chatLore = payload.chatLore.map((e) => ({
          ...e,
          content: String(e.content || "").replace("[SECRET]", "[REDACTED]"),
        }));
      });

      // Second listener hangs forever — must be bounded cleanly by timeoutMs
      win.eventOn(win.tavern_events.WORLDINFO_ENTRIES_LOADED, () => new Promise(() => {}));

      const messages = [
        { role: "system", content: "GLOBAL_ENTRY_TO_DISABLE" },
        { role: "system", content: "CHAT_ENTRY_[SECRET]_END" },
        { role: "user", content: "你好" },
      ];

      const t0 = Date.now();
      const out = await bridge.runPromptReadyHook({
        chat: messages,
        dryRun: false,
        phase: "all",
        timeoutMs: 100,
        worldInfoEntries: {
          globalLore: [{ uid: 1, id: "g1", world: "全局书", content: "GLOBAL_ENTRY_TO_DISABLE", disable: false, enabled: true }],
          characterLore: [],
          chatLore: [{ uid: 2, id: "c1", world: "聊天书", content: "CHAT_ENTRY_[SECRET]_END", disable: false, enabled: true }],
          personaLore: [],
        },
      });
      const elapsed = Date.now() - t0;

      assert.equal(asyncDone, true, "fast async listener must complete before timeout");
      assert.ok(elapsed < 1500, `hanging listener must time out cleanly, elapsed=${elapsed}ms`);
      assert.equal(out.length, 2, "disabled standalone lorebook message must be removed cleanly");
      assert.equal(out[0].content, "CHAT_ENTRY_[REDACTED]_END");
      assert.equal(out[1].content, "你好");
    } finally {
      bridge.dispose?.();
    }
  });

  // ── Case 5: No hardcoded global <plot_meta> stripping when card has NO listener ──
  await runCase("invariant:no_hardcoded_global_plot_meta_stripping_without_listener", async () => {
    const win = setupMinimalWindowShim();
    const { rpc, diagnostics } = createFakeRpcAndDiagnostics();
    const bridge = installTavernBridge(
      { charName: "普通卡", userName: "旅人", statData: {}, lorebookEntries: [] },
      rpc,
      diagnostics,
    );

    try {
      const messages = [
        { role: "system", content: RENDERED_PLOT_ENTRY },
        { role: "user", content: "测试无监听器" },
      ];
      const snapshotBefore = JSON.stringify(messages);
      const out = await bridge.runPromptReadyHook({
        chat: messages,
        dryRun: false,
        phase: "all",
        worldInfoEntries: {
          globalLore: [],
          characterLore: [{ uid: 27, id: "lore_27", world: "普通卡", content: RENDERED_PLOT_ENTRY }],
          chatLore: [],
          personaLore: [],
        },
      });
      assert.equal(
        JSON.stringify(out),
        snapshotBefore,
        "without a WORLDINFO_ENTRIES_LOADED listener, <plot_meta> must NOT be globally stripped",
      );
    } finally {
      bridge.dispose?.();
    }
  });

  // ── Case 6: Scriptless card zero-overhead & byte-for-byte identical prompt ──
  await runCase("invariant:scriptless_session_zero_roundtrip_and_byte_identical_prompt", async () => {
    setupMinimalWindowShim();
    const scriptlessSessionId = "sess_scriptless_zero_overhead";
    const messages = [
      { role: "system", content: "You are a helpful narrator." },
      { role: "user", content: "Hello world" },
    ];
    const before = JSON.stringify(messages);

    const afterWi = await dispatchSessionWorldInfoLoaded(
      messages,
      { globalLore: [], characterLore: [], chatLore: [], personaLore: [] },
      2500,
      scriptlessSessionId,
    );
    assert.strictEqual(afterWi, messages, "scriptless dispatchSessionWorldInfoLoaded must return exact reference with zero work");

    const afterPr = await dispatchSessionPromptReady(messages, 2500, scriptlessSessionId, {
      worldInfoEntries: { globalLore: [], characterLore: [], chatLore: [], personaLore: [] },
      phase: "all",
    });
    assert.equal(JSON.stringify(afterPr), before, "scriptless prompt must be byte-for-byte identical");
  });

  // ── Case 7: Optional local card smoke verification via ELAINA_THEATER_SMOKE_CARD ──
  if (realCardPath && existsSync(realCardPath)) {
    await runCase("opt_in_card:worldinfo_entry_and_listener_semantics", async () => {
      const card = JSON.parse(readFileSync(realCardPath, "utf8"));
      const plotScript = (card.tavernHelperScripts || []).find(
        (s) => s?.enabled && String(s.content || "").includes("WORLDINFO_ENTRIES_LOADED"),
      );
      assert.ok(plotScript, "real card must have enabled script referencing WORLDINFO_ENTRIES_LOADED");
      const realEntry = (card.lorebook || []).find((e) =>
        String(e?.content || "").includes("<plot_meta>"),
      );
      assert.ok(realEntry, "real card must have at least one <plot_meta> lorebook entry");

      const win = setupMinimalWindowShim();
      const { rpc, diagnostics } = createFakeRpcAndDiagnostics();
      const bridge = installTavernBridge(
        {
          charName: card.name,
          userName: "旅人",
          statData: {},
          charWorldbookNames: { primary: card.name, additional: [] },
          worldbookNames: [card.name],
          lorebookEntries: [
            {
              uid: 27,
              id: realEntry.id,
              book: card.name,
              name: realEntry.name,
              keys: realEntry.keys || [],
              content: realEntry.content,
              enabled: true,
            },
          ],
        },
        rpc,
        diagnostics,
      );

      try {
        let count = 0;
        win.eventOn(win.tavern_events.WORLDINFO_ENTRIES_LOADED, (payload) => {
          count += 1;
          for (const bucket of ["globalLore", "characterLore", "chatLore", "personaLore"]) {
            for (const entry of payload?.[bucket] || []) {
              if (String(entry?.content || "").includes("<plot_meta>")) {
                entry.content = stripPlotMeta(entry.content);
              }
            }
          }
        });

        const expandedEntry = String(realEntry.content).replace(/\{\{user\}\}/g, "旅人");
        const out = await bridge.runPromptReadyHook({
          chat: [
            { role: "system", content: `# 世界观设定\n${expandedEntry}` },
            { role: "user", content: "去学生会室" },
          ],
          dryRun: false,
          phase: "all",
          worldInfoEntries: {
            globalLore: [],
            characterLore: [
              {
                uid: 27,
                id: realEntry.id,
                world: card.name,
                book: card.name,
                comment: realEntry.name,
                name: realEntry.name,
                content: expandedEntry,
                disable: false,
                enabled: true,
              },
            ],
            chatLore: [],
            personaLore: [],
          },
        });

        assert.equal(count, 1, "real card listener must fire exactly once");
        assert.ok(!String(out[0].content).includes("<plot_meta>"), "real card prompt must strip <plot_meta>");
        assert.ok(String(out[0].content).includes("<Plot_Event>"), "real card prompt must keep <Plot_Event>");
        const raw = await win.getWorldbook(card.name);
        assert.ok(
          String(raw[0]?.content || "").includes("<plot_meta>"),
          "real card raw worldbook must retain <plot_meta> intact",
        );
      } finally {
        bridge.dispose?.();
      }
    });
  }

  console.log("=== Elaina Theater WORLDINFO_ENTRIES_LOADED Verification ===");
  let passed = 0;
  for (const r of results) {
    if (r.pass) passed += 1;
    console.log(`  ${r.pass ? "PASS" : "FAIL"}  ${r.name}${r.error ? `\n        ${r.error}` : ""}`);
  }
  console.log(`\nSummary: ${passed}/${results.length} passed`);
  if (passed !== results.length) {
    process.exitCode = 1;
  }
} finally {
  loader.cleanup();
}
