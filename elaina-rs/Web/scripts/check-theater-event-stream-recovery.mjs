import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import ts from "typescript";

const webRoot = fileURLToPath(new URL("..", import.meta.url));
const eventStreamPath = join(webRoot, "src", "UI", "Theater", "hooks", "useTheaterEventStream.ts");
const formatErrorPath = join(
  webRoot,
  "src",
  "UI",
  "Theater",
  "persona",
  "formatPersonaAnalyzerError.ts",
);

function createFakeTimerHost() {
  let now = 0;
  let nextId = 1;
  const tasks = new Map();

  const timers = {
    setTimeout(fn, ms) {
      const id = nextId++;
      tasks.set(id, { id, dueAt: now + Math.max(0, ms), fn });
      return id;
    },
    clearTimeout(handle) {
      tasks.delete(handle);
    },
  };

  async function flushMicrotasks(rounds = 8) {
    for (let i = 0; i < rounds; i += 1) {
      await Promise.resolve();
    }
  }

  async function advanceBy(ms) {
    const target = now + Math.max(0, ms);
    while (true) {
      let earliest = null;
      for (const task of tasks.values()) {
        if (task.dueAt <= target) {
          if (!earliest || task.dueAt < earliest.dueAt || (task.dueAt === earliest.dueAt && task.id < earliest.id)) {
            earliest = task;
          }
        }
      }
      if (!earliest) break;
      tasks.delete(earliest.id);
      now = earliest.dueAt;
      earliest.fn();
      await flushMicrotasks();
    }
    now = target;
    await flushMicrotasks();
  }

  return {
    timers,
    advanceBy,
    flushMicrotasks,
    pendingCount: () => tasks.size,
  };
}

function createDeferred() {
  let resolve;
  let reject;
  const promise = new Promise((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function loadProductionEventStreamModule(tempDir) {
  writeFileSync(
    join(tempDir, "react.mjs"),
    "export const useEffect = () => {}; export const useRef = (v) => ({ current: v });\n",
    "utf8",
  );
  writeFileSync(
    join(tempDir, "eventBus.mjs"),
    "export const listenObjectEvents = async () => () => {}; export const safeListen = async () => () => {};\n",
    "utf8",
  );
  writeFileSync(
    join(tempDir, "theaterApi.mjs"),
    "export const isSPresetOutputActive = () => false; export const theaterApi = { getSession: async () => null };\n",
    "utf8",
  );
  writeFileSync(
    join(tempDir, "theaterPresetRuntimeHost.mjs"),
    "export const theaterPresetRuntimeHost = { formatOutput: async () => ({ output: '' }) };\n",
    "utf8",
  );
  writeFileSync(
    join(tempDir, "theaterRichText.mjs"),
    "export const extractTheaterThinkingBlocks = () => ({ prose: '', thinkingText: null });\n",
    "utf8",
  );
  const formatErrorSrc = readFileSync(formatErrorPath, "utf8");
  const formatErrorCode = ts.transpileModule(formatErrorSrc, {
    compilerOptions: {
      module: ts.ModuleKind.ES2022,
      target: ts.ScriptTarget.ES2022,
    },
  }).outputText;
  const formatErrorOutPath = join(tempDir, "formatPersonaAnalyzerError.mjs");
  writeFileSync(formatErrorOutPath, formatErrorCode, "utf8");
  writeFileSync(
    join(tempDir, "theaterSessionStore.mjs"),
    "export const theaterSessionStore = { getState: () => ({ activeSession: null }), subscribe: () => () => {} };\n",
    "utf8",
  );
  writeFileSync(
    join(tempDir, "theaterStreamStore.mjs"),
    "export const theaterStreamStore = { updateProse: () => {}, start: () => {}, getSnapshot: () => ({ displayText: '', thinkingText: '' }), upsertBeat: () => {}, setSuggestedActions: () => {} };\n",
    "utf8",
  );

  const src = readFileSync(eventStreamPath, "utf8");
  let code = ts.transpileModule(src, {
    compilerOptions: {
      module: ts.ModuleKind.ES2022,
      target: ts.ScriptTarget.ES2022,
    },
  }).outputText;

  const rewrites = [
    ['from "react"', 'from "./react.mjs"'],
    ['from "../../../Service/eventBus"', 'from "./eventBus.mjs"'],
    ['from "../../../Service/theaterApi"', 'from "./theaterApi.mjs"'],
    ['from "../../../Service/theaterPresetRuntimeHost"', 'from "./theaterPresetRuntimeHost.mjs"'],
    ['from "../theaterRichText"', 'from "./theaterRichText.mjs"'],
    ['from "../persona/formatPersonaAnalyzerError"', 'from "./formatPersonaAnalyzerError.mjs"'],
    ['from "../stores/theaterSessionStore"', 'from "./theaterSessionStore.mjs"'],
    ['from "./theaterStreamStore"', 'from "./theaterStreamStore.mjs"'],
  ];
  for (const [from, to] of rewrites) {
    code = code.replaceAll(from, to);
  }

  const outPath = join(tempDir, "useTheaterEventStream.mjs");
  writeFileSync(outPath, code, "utf8");
  return { src, outPath, formatErrorOutPath };
}

async function main() {
  const tempDir = mkdtempSync(join(tmpdir(), "elaina-event-stream-recovery-"));
  try {
    const { src, outPath, formatErrorOutPath } = loadProductionEventStreamModule(tempDir);
    const mod = await import(`${pathToFileURL(outPath).href}?t=${Date.now()}`);
    const { formatPersonaAnalyzerError } = await import(
      `${pathToFileURL(formatErrorOutPath).href}?t=${Date.now()}`
    );

    const {
      createTheaterBackgroundRefreshController,
      THEATER_REFRESH_COALESCE_MS,
      THEATER_REFRESH_RETRY_DELAY_MS,
      THEATER_REFRESH_MANUAL_RETRY_NOTICE,
    } = mod;

    assert.equal(typeof createTheaterBackgroundRefreshController, "function");
    assert.equal(THEATER_REFRESH_COALESCE_MS, 120);
    assert.ok(
      THEATER_REFRESH_RETRY_DELAY_MS >= 800 && THEATER_REFRESH_RETRY_DELAY_MS <= 1200,
      `Default retryDelayMs must be 800-1200ms, got ${THEATER_REFRESH_RETRY_DELAY_MS}`,
    );
    assert.match(THEATER_REFRESH_MANUAL_RETRY_NOTICE, /失败/);

    // Verify production hook wires the exported controller & session-store staleness subscription
    assert.match(
      src,
      /createTheaterBackgroundRefreshController<TheaterSession>\(/,
      "useTheaterEventStream must delegate refresh lifecycle to createTheaterBackgroundRefreshController",
    );
    assert.match(
      src,
      /theaterSessionStore\.subscribe\(/,
      "useTheaterEventStream must subscribe to theaterSessionStore for session/branch staleness cancellation",
    );
    assert.match(
      src,
      /refreshController\.dispose\(\)/,
      "useTheaterEventStream cleanup must dispose refreshController on unmount",
    );

    // -------------------------------------------------------------------------
    // Case 1: Coalescing baseline — 4 adjacent background events -> 1 read,
    //         all distinct attached notices preserved in FIFO order
    // -------------------------------------------------------------------------
    {
      const clock = createFakeTimerHost();
      const ctx = { sessionId: "sess_1", branchKey: "leaf_1", loadSeq: 1 };
      const fetchCalls = [];
      const applied = [];
      const notices = [];

      const ctrl = createTheaterBackgroundRefreshController({
        getContext: () => ({ ...ctx }),
        fetchSession: async (sid) => {
          fetchCalls.push(sid);
          return { id: sid, rev: 101 };
        },
        applySession: (s) => applied.push(s),
        enqueueNotice: (msg, sid) => notices.push({ msg, sid }),
        coalesceMs: 120,
        retryDelayMs: 1000,
        timers: clock.timers,
      });

      ctrl.requestRefresh("sess_1", "后台已自动归档「第一章」并隐藏旧幕原文");
      ctrl.requestRefresh("sess_1", "后台已自动同步记忆表格");
      ctrl.requestRefresh("sess_1", "后台已自动绘就本幕插画并镶入书页");
      ctrl.requestRefresh("sess_1"); // e.g. persona_analyzer_updated done without toast

      await clock.advanceBy(119);
      assert.equal(fetchCalls.length, 0, "Case 1: should still be within coalesce window at 119ms");

      await clock.advanceBy(1);
      assert.equal(fetchCalls.length, 1, "Case 1: 4 adjacent events must coalesce into 1 getSession read");
      assert.deepEqual(applied, [{ id: "sess_1", rev: 101 }], "Case 1: session must be applied once");
      assert.deepEqual(
        notices,
        [
          { msg: "后台已自动归档「第一章」并隐藏旧幕原文", sid: "sess_1" },
          { msg: "后台已自动同步记忆表格", sid: "sess_1" },
          { msg: "后台已自动绘就本幕插画并镶入书页", sid: "sess_1" },
        ],
        "Case 1: all coalesced notices (archive + memory + cg) must be preserved in order",
      );
      assert.equal(clock.pendingCount(), 0, "Case 1: no stray timers left after success");
      ctrl.dispose();
    }

    // -------------------------------------------------------------------------
    // Case 2: First read fails -> single delayed retry succeeds -> session is
    //         applied and retained notices from failed batch are delivered
    //         (also verifies default real-timer path)
    // -------------------------------------------------------------------------
    {
      const clock = createFakeTimerHost();
      const ctx = { sessionId: "sess_2", branchKey: "leaf_2", loadSeq: 1 };
      let attempts = 0;
      const applied = [];
      const notices = [];

      const ctrl = createTheaterBackgroundRefreshController({
        getContext: () => ({ ...ctx }),
        fetchSession: async (sid) => {
          attempts += 1;
          if (attempts === 1) {
            throw new Error("transient IPC failure");
          }
          return { id: sid, rev: 202 };
        },
        applySession: (s) => applied.push(s),
        enqueueNotice: (msg, sid) => notices.push({ msg, sid }),
        coalesceMs: 120,
        retryDelayMs: 1000,
        timers: clock.timers,
      });

      ctrl.requestRefresh("sess_2", "后台已自动归档「第二章」并隐藏旧幕原文");
      ctrl.requestRefresh("sess_2", "后台已自动绘就本幕插画并镶入书页");

      await clock.advanceBy(120);
      assert.equal(attempts, 1, "Case 2: initial read must run after coalesce window");
      assert.equal(applied.length, 0, "Case 2: failed read must not apply session");
      assert.equal(notices.length, 0, "Case 2: failed read must retain notices for retry, not emit error yet");
      assert.equal(clock.pendingCount(), 1, "Case 2: exactly 1 delayed retry timer must be scheduled");

      await clock.advanceBy(999);
      assert.equal(attempts, 1, "Case 2: retry must not fire before retryDelayMs");

      await clock.advanceBy(1);
      assert.equal(attempts, 2, "Case 2: single delayed retry must fire at retryDelayMs");
      assert.deepEqual(applied, [{ id: "sess_2", rev: 202 }], "Case 2: retry success must apply fresh session");
      assert.deepEqual(
        notices,
        [
          { msg: "后台已自动归档「第二章」并隐藏旧幕原文", sid: "sess_2" },
          { msg: "后台已自动绘就本幕插画并镶入书页", sid: "sess_2" },
        ],
        "Case 2: retained notices from failed batch must be delivered on retry success",
      );
      assert.equal(clock.pendingCount(), 0, "Case 2: no extra retry timer after recovery");
      ctrl.dispose();
    }

    // Real-timer sanity check (default globalThis.setTimeout path with short 10ms / 25ms delays)
    {
      const ctx = { sessionId: "sess_real_timer", branchKey: "leaf_rt", loadSeq: 1 };
      let attempts = 0;
      const applied = [];
      const notices = [];

      const ctrl = createTheaterBackgroundRefreshController({
        getContext: () => ({ ...ctx }),
        fetchSession: async (sid) => {
          attempts += 1;
          if (attempts === 1) {
            throw new Error("transient real-timer failure");
          }
          return { id: sid, rev: 299 };
        },
        applySession: (s) => applied.push(s),
        enqueueNotice: (msg, sid) => notices.push({ msg, sid }),
        coalesceMs: 10,
        retryDelayMs: 25,
      });

      ctrl.requestRefresh("sess_real_timer", "真实定时器重试恢复通知");
      await new Promise((resolve) => setTimeout(resolve, 90));
      assert.equal(attempts, 2, "Case 2 (real timers): expected 1 initial read + 1 delayed retry");
      assert.deepEqual(applied, [{ id: "sess_real_timer", rev: 299 }]);
      assert.deepEqual(notices, [{ msg: "真实定时器重试恢复通知", sid: "sess_real_timer" }]);
      ctrl.dispose();
    }

    // -------------------------------------------------------------------------
    // Case 3: Persistent failure (first read fails + retry fails) -> stops
    //         after exactly 1 retry (total 2 reads), never loops, surfaces
    //         manual-retry notice, and resets retry budget after recovery
    // -------------------------------------------------------------------------
    {
      const clock = createFakeTimerHost();
      const ctx = { sessionId: "sess_3", branchKey: "leaf_3", loadSeq: 1 };
      let attempts = 0;
      let shouldFail = true;
      const applied = [];
      const notices = [];

      const ctrl = createTheaterBackgroundRefreshController({
        getContext: () => ({ ...ctx }),
        fetchSession: async (sid) => {
          attempts += 1;
          if (shouldFail) {
            throw new Error(`persistent failure #${attempts}`);
          }
          return { id: sid, rev: 300 + attempts };
        },
        applySession: (s) => applied.push(s),
        enqueueNotice: (msg, sid) => notices.push({ msg, sid }),
        coalesceMs: 120,
        retryDelayMs: 1000,
        timers: clock.timers,
      });

      ctrl.requestRefresh("sess_3", "后台已自动归档「第三章」并隐藏旧幕原文");

      await clock.advanceBy(120);
      assert.equal(attempts, 1, "Case 3: first read must run");
      assert.equal(notices.length, 0, "Case 3: no manual-retry notice before retry attempt");

      await clock.advanceBy(1000);
      assert.equal(attempts, 2, "Case 3: single delayed retry must run");
      assert.equal(applied.length, 0, "Case 3: failed retry must not apply session");
      assert.deepEqual(
        notices,
        [{ msg: THEATER_REFRESH_MANUAL_RETRY_NOTICE, sid: "sess_3" }],
        "Case 3: persistent failure must clear unsynced notices and surface manual-retry notice",
      );
      assert.equal(clock.pendingCount(), 0, "Case 3: no further retry timer after retry fails");

      // Advance 10x retry delay to prove strictly bounded retry (0 extra reads)
      await clock.advanceBy(10_000);
      assert.equal(attempts, 2, "Case 3: must NOT retry infinitely (strictly total 2 reads)");
      assert.equal(notices.length, 1, "Case 3: must NOT emit duplicate manual-retry notices");

      // Subsequent manual refresh succeeds -> retry budget resets -> next failing event gets 1 retry again
      ctrl.notifyManualRefreshSucceeded();
      let cycle2Attempts = 0;
      shouldFail = false;
      ctrl.requestRefresh("sess_3", "手动刷新后的新归档通知");
      await clock.advanceBy(120);
      assert.equal(attempts, 3, "Case 3: subsequent event refresh must succeed cleanly");
      assert.equal(applied.length, 1);
      assert.equal(notices[notices.length - 1].msg, "手动刷新后的新归档通知");

      // Verify retry budget is fresh after recovery: fail once, succeed on single retry
      const failOnceCtrl = createTheaterBackgroundRefreshController({
        getContext: () => ({ ...ctx }),
        fetchSession: async (sid) => {
          cycle2Attempts += 1;
          if (cycle2Attempts <= 2) throw new Error("cycle 1 fail");
          if (cycle2Attempts === 3) throw new Error("cycle 2 first fail");
          return { id: sid, rev: 399 };
        },
        applySession: (s) => applied.push(s),
        enqueueNotice: (msg, sid) => notices.push({ msg, sid }),
        coalesceMs: 120,
        retryDelayMs: 1000,
        timers: clock.timers,
      });
      failOnceCtrl.requestRefresh("sess_3", "第一轮失败通知");
      await clock.advanceBy(120 + 1000);
      assert.equal(cycle2Attempts, 2, "Case 3b: cycle 1 stops at 2 reads");
      failOnceCtrl.notifyManualRefreshSucceeded();
      failOnceCtrl.requestRefresh("sess_3", "重置后第二轮重试成功通知");
      await clock.advanceBy(120);
      assert.equal(cycle2Attempts, 3, "Case 3b: cycle 2 initial read fails");
      await clock.advanceBy(1000);
      assert.equal(cycle2Attempts, 4, "Case 3b: cycle 2 delayed retry runs and succeeds after budget reset");
      assert.equal(notices[notices.length - 1].msg, "重置后第二轮重试成功通知");

      ctrl.dispose();
      failOnceCtrl.dispose();
    }

    // -------------------------------------------------------------------------
    // Case 4: Strict staleness isolation — session switch, branch switch, and
    //         unmount during pending retry cancel timer immediately with 0
    //         extra reads and 0 stale notices
    // -------------------------------------------------------------------------
    // 4a. Session switch during pending retry
    {
      const clock = createFakeTimerHost();
      const ctx = { sessionId: "sess_A", branchKey: "leaf_A", loadSeq: 1 };
      const fetchCalls = [];
      const applied = [];
      const notices = [];

      const ctrl = createTheaterBackgroundRefreshController({
        getContext: () => ({ ...ctx }),
        fetchSession: async (sid) => {
          fetchCalls.push(sid);
          throw new Error("initial fail on sess_A");
        },
        applySession: (s) => applied.push(s),
        enqueueNotice: (msg, sid) => notices.push({ msg, sid }),
        coalesceMs: 120,
        retryDelayMs: 1000,
        timers: clock.timers,
      });

      ctrl.requestRefresh("sess_A", "旧会话归档通知");
      await clock.advanceBy(120);
      assert.equal(fetchCalls.length, 1);
      assert.equal(clock.pendingCount(), 1, "Case 4a: retry timer should be pending before session switch");

      // Switch session while retry is pending
      ctx.sessionId = "sess_B";
      ctx.branchKey = "leaf_B";
      ctx.loadSeq = 2;
      ctrl.syncContext();
      assert.equal(clock.pendingCount(), 0, "Case 4a: session switch must cancel retry timer immediately");

      await clock.advanceBy(3000);
      assert.equal(fetchCalls.length, 1, "Case 4a: 0 extra reads after session switch");
      assert.equal(applied.length, 0, "Case 4a: 0 stale session applies");
      assert.equal(notices.length, 0, "Case 4a: 0 stale notices from old session");
      ctrl.dispose();
    }

    // 4b. Branch switch on the SAME session during pending retry
    {
      const clock = createFakeTimerHost();
      const ctx = { sessionId: "sess_same", branchKey: "branch_1", loadSeq: 5 };
      const fetchCalls = [];
      const applied = [];
      const notices = [];

      const ctrl = createTheaterBackgroundRefreshController({
        getContext: () => ({ ...ctx }),
        fetchSession: async (sid) => {
          fetchCalls.push(`${sid}:${ctx.branchKey}`);
          throw new Error("initial fail on branch_1");
        },
        applySession: (s) => applied.push(s),
        enqueueNotice: (msg, sid) => notices.push({ msg, sid }),
        coalesceMs: 120,
        retryDelayMs: 1000,
        timers: clock.timers,
      });

      ctrl.requestRefresh("sess_same", "旧分支归档通知");
      await clock.advanceBy(120);
      assert.equal(fetchCalls.length, 1);
      assert.equal(clock.pendingCount(), 1, "Case 4b: retry timer should be pending before branch switch");

      // Switch branch on the SAME session
      ctx.branchKey = "branch_2";
      ctrl.syncContext();
      assert.equal(clock.pendingCount(), 0, "Case 4b: branch switch must cancel retry timer immediately");

      await clock.advanceBy(3000);
      assert.equal(fetchCalls.length, 1, "Case 4b: 0 extra reads after branch switch");
      assert.equal(applied.length, 0, "Case 4b: 0 stale applies after branch switch");
      assert.equal(notices.length, 0, "Case 4b: 0 stale notices from old branch");
      ctrl.dispose();
    }

    // 4c. Unmount (dispose) during pending retry AND during in-flight read
    {
      const clock = createFakeTimerHost();
      const ctx = { sessionId: "sess_unmount", branchKey: "leaf_u", loadSeq: 1 };
      let calls = 0;
      const applied = [];
      const notices = [];

      const ctrl = createTheaterBackgroundRefreshController({
        getContext: () => ({ ...ctx }),
        fetchSession: async () => {
          calls += 1;
          throw new Error("fail before unmount");
        },
        applySession: (s) => applied.push(s),
        enqueueNotice: (msg, sid) => notices.push({ msg, sid }),
        coalesceMs: 120,
        retryDelayMs: 1000,
        timers: clock.timers,
      });

      ctrl.requestRefresh("sess_unmount", "卸载前通知");
      await clock.advanceBy(120);
      assert.equal(calls, 1);
      assert.equal(clock.pendingCount(), 1);

      ctrl.dispose();
      assert.equal(clock.pendingCount(), 0, "Case 4c: dispose must cancel pending retry timer immediately");

      await clock.advanceBy(3000);
      assert.equal(calls, 1, "Case 4c: 0 extra reads after unmount");
      assert.equal(applied.length, 0, "Case 4c: 0 applies after unmount");
      assert.equal(notices.length, 0, "Case 4c: 0 notices after unmount");
    }

    // -------------------------------------------------------------------------
    // Case 5: Out-of-order late read resolution — stale read resolves AFTER a
    //         newer read has applied or after session/branch change and is
    //         strictly ignored (both late resolve and late reject)
    // -------------------------------------------------------------------------
    // 5a. Switch away & back (s1/branch_A -> s2 -> s1/branch_A): old hung read
    //     resolves AFTER newer read already applied on s1/branch_A
    {
      const clock = createFakeTimerHost();
      const ctx = { sessionId: "sess_ooo", branchKey: "branch_A", loadSeq: 1 };
      const deferreds = [];
      const applied = [];
      const notices = [];

      const ctrl = createTheaterBackgroundRefreshController({
        getContext: () => ({ ...ctx }),
        fetchSession: () => {
          const d = createDeferred();
          deferreds.push(d);
          return d.promise;
        },
        applySession: (s) => applied.push(s),
        enqueueNotice: (msg, sid) => notices.push({ msg, sid }),
        coalesceMs: 120,
        retryDelayMs: 1000,
        timers: clock.timers,
      });

      ctrl.requestRefresh("sess_ooo", "过期旧读通知");
      await clock.advanceBy(120);
      assert.equal(deferreds.length, 1, "Case 5a: read #1 started and pending");

      // Switch away to sess_other, then switch back to sess_ooo
      ctx.sessionId = "sess_other";
      ctx.loadSeq = 2;
      ctrl.syncContext();

      ctx.sessionId = "sess_ooo";
      ctx.loadSeq = 3;
      ctrl.syncContext();

      // Newer event triggers read #2 and resolves FIRST
      ctrl.requestRefresh("sess_ooo", "最新读通知");
      await clock.advanceBy(120);
      assert.equal(deferreds.length, 2, "Case 5a: read #2 started cleanly without being blocked by hung read #1");

      deferreds[1].resolve({ id: "sess_ooo", rev: 2 });
      await clock.flushMicrotasks();
      assert.deepEqual(applied, [{ id: "sess_ooo", rev: 2 }], "Case 5a: newer read #2 must apply");
      assert.deepEqual(notices, [{ msg: "最新读通知", sid: "sess_ooo" }]);

      // Now stale read #1 resolves LATE with older payload
      deferreds[0].resolve({ id: "sess_ooo", rev: 1 });
      await clock.flushMicrotasks();
      assert.deepEqual(
        applied,
        [{ id: "sess_ooo", rev: 2 }],
        "Case 5a: stale late read #1 must be strictly ignored after newer read #2 applied",
      );
      assert.deepEqual(
        notices,
        [{ msg: "最新读通知", sid: "sess_ooo" }],
        "Case 5a: stale late read #1 notices must be strictly ignored",
      );
      ctrl.dispose();
    }

    // 5b. Same session & branch with loadSeq bump + out-of-order late resolve
    {
      const clock = createFakeTimerHost();
      const ctx = { sessionId: "sess_seq", branchKey: "branch_1", loadSeq: 10 };
      const deferreds = [];
      const applied = [];
      const notices = [];

      const ctrl = createTheaterBackgroundRefreshController({
        getContext: () => ({ ...ctx }),
        fetchSession: () => {
          const d = createDeferred();
          deferreds.push(d);
          return d.promise;
        },
        applySession: (s) => applied.push(s),
        enqueueNotice: (msg, sid) => notices.push({ msg, sid }),
        coalesceMs: 120,
        retryDelayMs: 1000,
        timers: clock.timers,
      });

      ctrl.requestRefresh("sess_seq", "loadSeq=10 旧通知");
      await clock.advanceBy(120);
      assert.equal(deferreds.length, 1);

      // Manual loadSeq bump starts a fresh generation
      ctx.loadSeq = 11;
      ctrl.requestRefresh("sess_seq", "loadSeq=11 新通知");
      await clock.advanceBy(120);
      assert.equal(deferreds.length, 2);

      // Read #2 resolves first, then Read #1 resolves late
      deferreds[1].resolve({ id: "sess_seq", rev: 11 });
      await clock.flushMicrotasks();
      deferreds[0].resolve({ id: "sess_seq", rev: 10 });
      await clock.flushMicrotasks();

      assert.deepEqual(applied, [{ id: "sess_seq", rev: 11 }], "Case 5b: older loadSeq read must be ignored");
      assert.deepEqual(notices, [{ msg: "loadSeq=11 新通知", sid: "sess_seq" }]);
      ctrl.dispose();
    }

    // 5c. Stale read resolves OR rejects late after branch switch / session switch
    {
      const clock = createFakeTimerHost();
      const ctx = { sessionId: "sess_late", branchKey: "branch_old", loadSeq: 1 };
      const dResolve = createDeferred();
      const dReject = createDeferred();
      let idx = 0;
      const applied = [];
      const notices = [];

      const ctrl = createTheaterBackgroundRefreshController({
        getContext: () => ({ ...ctx }),
        fetchSession: () => {
          idx += 1;
          return idx === 1 ? dResolve.promise : dReject.promise;
        },
        applySession: (s) => applied.push(s),
        enqueueNotice: (msg, sid) => notices.push({ msg, sid }),
        coalesceMs: 120,
        retryDelayMs: 1000,
        timers: clock.timers,
      });

      // Start read #1 on branch_old, switch to branch_new, then resolve #1 late
      ctrl.requestRefresh("sess_late", "旧分支迟到成功通知");
      await clock.advanceBy(120);
      ctx.branchKey = "branch_new";
      ctrl.syncContext();
      dResolve.resolve({ id: "sess_late", rev: 1 });
      await clock.flushMicrotasks();
      assert.equal(applied.length, 0, "Case 5c: late resolve after branch switch must be ignored");
      assert.equal(notices.length, 0, "Case 5c: late resolve notices after branch switch must be ignored");

      // Start read #2 on sess_late/branch_new, switch to sess_other, then reject #2 late
      ctrl.requestRefresh("sess_late", "旧会话迟到失败通知");
      await clock.advanceBy(120);
      ctx.sessionId = "sess_other";
      ctx.branchKey = "branch_other";
      ctrl.syncContext();
      dReject.reject(new Error("late network reset on old session"));
      await clock.flushMicrotasks();
      await clock.advanceBy(3000);
      assert.equal(applied.length, 0, "Case 5c: late reject after session switch must not apply");
      assert.equal(notices.length, 0, "Case 5c: late reject after session switch must not emit retry or error notice");
      assert.equal(clock.pendingCount(), 0, "Case 5c: late reject after session switch must not arm retry timer");
      ctrl.dispose();
    }

    // -------------------------------------------------------------------------
    // Case 6: Friendly Chinese persona-analyzer JSON parse error formatting
    // -------------------------------------------------------------------------
    {
      assert.match(
        src,
        /formatPersonaAnalyzerError\(/,
        "useTheaterEventStream must format background persona analyzer errors via formatPersonaAnalyzerError",
      );

      const jsonParseCases = [
        "invalid living_mind_four JSON: key must be a string at line 1 column 2565",
        "key must be a string at line 1 column 42",
        "trailing comma at line 4 column 1",
        "EOF while parsing a value at line 1 column 99",
        "expected value at line 2 column 5",
        "control character (\\u0000-\\u001F) found while parsing a string at line 1 column 88",
      ];
      for (const raw of jsonParseCases) {
        const res = formatPersonaAnalyzerError(raw);
        assert.equal(
          res.message,
          "模型返回的意识 JSON 格式不规范，本次已跳过（重试即可恢复）",
          `Unexpected friendly message for: ${raw}`,
        );
        assert.equal(res.rawDetail, raw, "rawDetail must preserve original parser error");
      }

      const actorPrefixed = formatPersonaAnalyzerError(
        "Error: actor_elaina: invalid living_mind_four JSON: trailing comma at line 3 column 2",
      );
      assert.equal(
        actorPrefixed.message,
        "角色「elaina」：模型返回的意识 JSON 格式不规范，本次已跳过（重试即可恢复）",
      );
      assert.ok(actorPrefixed.rawDetail?.includes("trailing comma"));

      const passthrough = formatPersonaAnalyzerError("请求超时，请检查网络连接");
      assert.equal(passthrough.message, "请求超时，请检查网络连接");
      assert.equal(passthrough.rawDetail, undefined);
    }

    console.log(
      "Theater event stream background refresh recovery checks passed (5/5 deterministic cases + real-timer sanity check + persona error formatting).",
    );
  } finally {
    rmSync(tempDir, { recursive: true, force: true });
  }
}

await main();
