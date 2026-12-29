import { useEffect, useRef, useState } from "react";
import {
  THEATER_LOREBOOK_POSITION_LABELS,
  theaterApi,
  type PromptPrefixDiffComparisonKind,
  type TheaterCardWorldLawsCache,
  type TheaterPromptAssemblyTrace,
  type TheaterPromptTraceMessage,
  type TheaterResourceLedgerSummary,
  type TheaterSession,
  type WorldInferenceReasonCode,
} from "../../../Service/theaterApi";
import {
  theaterPresetRuntimeHost,
  type SPresetPrepareResult,
} from "../../../Service/theaterPresetRuntimeHost";
import { theaterSessionStore, useTheaterSessionStore } from "../stores";
import type { CodexSharedTabProps } from "./codexTypes";

export interface InspectorTabProps extends CodexSharedTabProps {
  activeSession: TheaterSession;
}

export function formatFloorRanges(floors: number[] | null | undefined): string {
  if (!Array.isArray(floors) || floors.length === 0) return "无";
  const sorted = Array.from(
    new Set(
      floors.filter((n): n is number => typeof n === "number" && Number.isFinite(n) && n >= 0),
    ),
  ).sort((a, b) => a - b);
  if (sorted.length === 0) return "无";

  const ranges: string[] = [];
  let start = sorted[0];
  let end = sorted[0];
  for (let i = 1; i < sorted.length; i++) {
    const cur = sorted[i];
    if (cur === end + 1) {
      end = cur;
    } else {
      ranges.push(start === end ? `${start}` : `${start}–${end}`);
      start = cur;
      end = cur;
    }
  }
  ranges.push(start === end ? `${start}` : `${start}–${end}`);
  return `第 ${ranges.join("、")} 幕`;
}

const PREFIX_DIFF_KIND_LABELS: Record<PromptPrefixDiffComparisonKind, string> = {
  append: "顺序追加",
  continue: "续写",
  regenerate: "重演",
  branch_switch: "切换分支",
  initial: "首轮",
};

const WORLD_INFERENCE_REASON_LABELS: Record<WorldInferenceReasonCode, string> = {
  disabled: "已关闭",
  no_data: "无可用公开数据",
  unsupported_clock: "时钟不支持",
  not_relevant: "与当前场景无关",
  resolved: "已解决/过期",
  not_visible: "当前视角不可见",
  duplicate: "近期已提示（去重）",
  over_budget: "超出字数/Token预算",
  unsafe_position: "上下文位置不安全",
  conflict: "存在冲突（已挂起）",
  adopted: "已采用",
};

const WORLD_INFERENCE_REASON_DETAIL_FALLBACKS: Record<WorldInferenceReasonCode, string> = {
  disabled: "当前会话未开启世界细节推演，本轮未执行推演。",
  no_data: "未从当前上下文或词条中提取到可用于推演的公开事实。",
  unsupported_clock: "未检测到可解析的结构化故事时钟，或仅有模糊时间标签。",
  not_relevant: "已检查当前公开事实，但当日无两条独立且满足条件的公共前提相交。",
  resolved: "相关公共前提已在剧情中解决或过期，本轮无需再次提示。",
  not_visible: "相关候选事实属于当前视角不可见范围，已按知情边界过滤。",
  duplicate: "相同公共提示近期已投递，本轮已自动去重跳过。",
  over_budget: "候选提示超出单条字数或 Token 预算上限，已整条跳过。",
  unsafe_position: "当前上下文位置不安全或历史过短，已跳过以保护上下文。",
  conflict: "候选前提存在冲突，已自动挂起避免强行推断。",
  adopted: "已命中满足条件的公开前提或导演规则，并生成轻量只读世界提示。",
};

function formatWorldClockStatus(
  clockStatus: string | undefined,
): { label: string; tone: "structured" | "vague_only" | "missing" | "neutral" } {
  const normalized = (clockStatus ?? "").trim().toLowerCase();
  if (normalized === "structured") {
    return { label: "结构化时钟", tone: "structured" };
  }
  if (normalized === "vague_only") {
    return { label: "仅模糊时间", tone: "vague_only" };
  }
  if (normalized === "missing") {
    return { label: "未检测到时钟", tone: "missing" };
  }
  if (normalized) {
    return { label: clockStatus!.trim(), tone: "neutral" };
  }
  return { label: "未报告", tone: "neutral" };
}

interface TraceListRenderOptions {
  viewKey: "raw" | "spreset" | "dispatched";
  isDarkCodex: boolean;
  diffSlotIdx: number | null;
  copiedKey: string | null;
  onCopy: (key: string, text: string) => void;
  registerSlotEl: (key: string, el: HTMLDivElement | null) => void;
}

function renderTraceMessageList(
  messages: TheaterPromptTraceMessage[],
  expandedIdx: number | null,
  setExpandedIdx: (idx: number | null) => void,
  opts: TraceListRenderOptions,
) {
  return messages.map((msg, idx) => {
    const open = expandedIdx === idx;
    const slotKey = `${opts.viewKey}:${idx}`;
    const isDiffSlot = opts.diffSlotIdx === idx;
    const isCopied = opts.copiedKey === slotKey;
    return (
      <div
        key={idx}
        ref={(el) => opts.registerSlotEl(slotKey, el)}
        className={`rounded-[8px] border border-[#E4D5B8] bg-[#FFFDF8] ${
          isDiffSlot
            ? opts.isDarkCodex
              ? "border-l-[3px] border-l-amber-400"
              : "border-l-[3px] border-l-[#B84A39]"
            : ""
        }`}
      >
        <button
          type="button"
          onClick={() => setExpandedIdx(open ? null : idx)}
          className="flex w-full items-center justify-between gap-2 px-3 py-2 text-left text-[12.5px] cursor-pointer"
        >
          <div className="flex min-w-0 items-center gap-2">
            <span className="shrink-0 font-mono text-[11px] text-[#8E7757]">
              #{idx}
            </span>
            <span className="shrink-0 rounded bg-[#EAE0CE] px-2 py-0.5 font-mono text-[11.5px] uppercase text-[#4B3926]">
              {msg.role}
            </span>
            <span className="truncate font-medium text-[#2F2418]">
              {msg.source || "unknown"}
            </span>
            {isDiffSlot && (
              <span
                className={`shrink-0 rounded border px-1.5 py-0.5 text-[10.5px] font-medium ${
                  opts.isDarkCodex
                    ? "border-amber-400/45 bg-amber-500/20 text-amber-200"
                    : "border-[#D99B8C] bg-[#FBEAE6] text-[#8E3535]"
                }`}
              >
                首个分歧
              </span>
            )}
          </div>
          <span className="shrink-0 text-[12px] text-[#8A7557]">
            {msg.content.length} 字 {open ? "▲" : "▼"}
          </span>
        </button>
        {open && (
          <div className="border-t border-[#ECE0C8] bg-[#FAF5EA]">
            <div className="flex items-center justify-between gap-2 border-b border-[#ECE0C8]/75 px-3 py-1.5 text-[11px]">
              <span
                className={
                  opts.isDarkCodex ? "font-mono text-slate-400" : "font-mono text-[#8A7557]"
                }
              >
                #{idx} · {msg.role} · {msg.content.length} 字
              </span>
              <button
                type="button"
                onClick={() => opts.onCopy(slotKey, msg.content)}
                className={`rounded border px-2 py-0.5 text-[11px] font-medium transition-colors cursor-pointer ${
                  isCopied
                    ? opts.isDarkCodex
                      ? "border-emerald-400/50 bg-emerald-500/25 text-emerald-100"
                      : "border-[#8FB89D] bg-[#E7F4EC] text-[#215137]"
                    : opts.isDarkCodex
                      ? "border-slate-600/80 bg-slate-800/80 text-slate-200 hover:bg-slate-700/80"
                      : "border-[#D6C3A0] bg-[#FFFDF8] text-[#5A452E] hover:bg-[#F3E7D2]"
                }`}
              >
                {isCopied ? "已复制 ✓" : "复制"}
              </button>
            </div>
            <pre className="max-h-72 overflow-auto whitespace-pre-wrap p-3 font-mono text-[12px] leading-relaxed text-[#3A2D1F]">
              {msg.content}
            </pre>
          </div>
        )}
      </div>
    );
  });
}

export default function InspectorTab({
  ui,
  isDarkCodex,
  busy,
  setBusy,
  showFlash,
  activeSession,
}: InspectorTabProps) {
  const { cardBg, inputCls, btnPrimary } = ui;
  const [previewInput, setPreviewInput] = useState("");
  const [previewMode, setPreviewMode] = useState<"last_turn" | "live_preview">("last_turn");
  const [livePreviewTrace, setLivePreviewTrace] = useState<TheaterPromptAssemblyTrace | null>(
    null,
  );
  const [livePreviewSPresetResult, setLivePreviewSPresetResult] =
    useState<SPresetPrepareResult | null>(null);
  const [livePreviewPreparedMeta, setLivePreviewPreparedMeta] = useState<{
    source: string;
    model: string;
  } | null>(null);
  const [inspectorView, setInspectorView] = useState<"raw" | "spreset" | "dispatched">("raw");
  const [expandedTraceMsgIdx, setExpandedTraceMsgIdx] = useState<number | null>(null);
  const [expandedSpresetMsgIdx, setExpandedSpresetMsgIdx] = useState<number | null>(null);
  const [expandedDispatchedMsgIdx, setExpandedDispatchedMsgIdx] = useState<number | null>(null);
  const [expandedSpresetTools, setExpandedSpresetTools] = useState(false);
  const [worldDiagDetailsOpen, setWorldDiagDetailsOpen] = useState(true);
  const [enablingWorldInference, setEnablingWorldInference] = useState(false);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [pendingScrollTarget, setPendingScrollTarget] = useState<{
    key: string;
    nonce: number;
  } | null>(null);
  const theaterSnapshot = useTheaterSessionStore((s) => s.theaterSnapshot);
  const [fetchedWorldLaws, setFetchedWorldLaws] = useState<{
    cardId: string;
    cache: TheaterCardWorldLawsCache | null;
    isStale: boolean;
  } | null>(null);
  const [fetchedLedgerSummary, setFetchedLedgerSummary] = useState<{
    sessionId: string;
    leafId: string;
    summary: TheaterResourceLedgerSummary | null;
  } | null>(null);

  const slotRefsMapRef = useRef<Map<string, HTMLDivElement>>(new Map());
  const copyTimerRef = useRef<number | null>(null);

  const registerSlotEl = (key: string, el: HTMLDivElement | null) => {
    if (el) {
      slotRefsMapRef.current.set(key, el);
    } else {
      slotRefsMapRef.current.delete(key);
    }
  };

  useEffect(() => {
    return () => {
      if (copyTimerRef.current != null) {
        window.clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  useEffect(() => {
    if (!pendingScrollTarget) return;
    const rafId = window.requestAnimationFrame(() => {
      const el = slotRefsMapRef.current.get(pendingScrollTarget.key);
      el?.scrollIntoView({ behavior: "smooth", block: "center" });
    });
    return () => window.cancelAnimationFrame(rafId);
  }, [pendingScrollTarget]);

  const handleCopyTraceText = async (key: string, text: string) => {
    try {
      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(text);
      } else {
        const ta = document.createElement("textarea");
        ta.value = text;
        ta.style.position = "fixed";
        ta.style.opacity = "0";
        document.body.appendChild(ta);
        ta.select();
        document.execCommand("copy");
        document.body.removeChild(ta);
      }
      setCopiedKey(key);
      if (copyTimerRef.current != null) {
        window.clearTimeout(copyTimerRef.current);
      }
      copyTimerRef.current = window.setTimeout(() => {
        setCopiedKey((prev) => (prev === key ? null : prev));
        copyTimerRef.current = null;
      }, 1600);
    } catch (err) {
      showFlash(`复制失败：${String(err)}`);
    }
  };

  const prevSessionIdRef = useRef<string | null>(activeSession?.id ?? null);
  const prevLastTraceRef = useRef<TheaterPromptAssemblyTrace | null>(
    activeSession?.lastPromptTrace ?? null,
  );

  // Load per-card cached World Laws count & stale flag for the active card
  const activeCardId = activeSession?.cardId ?? "";
  const activeSessionId = activeSession?.id ?? "";
  const activeLeafId = activeSession?.activeLeafId ?? "";
  const snapshotCardWorldLaws = activeCardId
    ? theaterSnapshot?.cardWorldLaws?.[activeCardId] ?? null
    : null;

  useEffect(() => {
    if (!activeCardId) {
      setFetchedWorldLaws(null);
      return;
    }
    let cancelled = false;
    void theaterApi
      .getCardWorldLaws(activeCardId)
      .then((res) => {
        if (cancelled) return;
        setFetchedWorldLaws({
          cardId: activeCardId,
          cache: res?.cache ?? null,
          isStale: Boolean(res?.isStale),
        });
      })
      .catch(() => {
        // Silently ignore when backend world laws cache is unavailable
      });
    return () => {
      cancelled = true;
    };
  }, [activeCardId, snapshotCardWorldLaws?.generatedAt]);

  useEffect(() => {
    if (!activeSessionId) {
      setFetchedLedgerSummary(null);
      return;
    }
    if (activeSession?.resourceLedgerSummary) {
      setFetchedLedgerSummary(null);
      return;
    }
    let cancelled = false;
    void theaterApi
      .getResourceLedger(activeSessionId)
      .then((res) => {
        if (cancelled) return;
        setFetchedLedgerSummary({
          sessionId: activeSessionId,
          leafId: activeLeafId,
          summary: res?.summary ?? null,
        });
      })
      .catch(() => {
        // Silently ignore when ledger summary is unavailable
      });
    return () => {
      cancelled = true;
    };
  }, [activeSessionId, activeLeafId, activeSession?.resourceLedgerSummary]);

  // Sync automatically on session switch or when a new real turn trace arrives
  // (send, continue, regenerate), while preserving manual live preview for the current turn.
  useEffect(() => {
    const sessionId = activeSession?.id ?? null;
    const latestTrace = activeSession?.lastPromptTrace ?? null;
    const sessionChanged = sessionId !== prevSessionIdRef.current;
    const traceChanged = latestTrace !== prevLastTraceRef.current;

    if (sessionChanged) {
      prevSessionIdRef.current = sessionId;
      prevLastTraceRef.current = latestTrace;
      setPreviewMode("last_turn");
      setLivePreviewTrace(null);
      setLivePreviewSPresetResult(null);
      setLivePreviewPreparedMeta(null);
      setExpandedTraceMsgIdx(null);
      setExpandedSpresetMsgIdx(null);
      setExpandedDispatchedMsgIdx(null);
      setExpandedSpresetTools(false);
      setInspectorView(
        latestTrace?.dispatchedMessages && latestTrace.dispatchedMessages.length > 0
          ? "dispatched"
          : "raw",
      );
      return;
    }

    if (traceChanged) {
      prevLastTraceRef.current = latestTrace;
      if (latestTrace) {
        setPreviewMode("last_turn");
        setExpandedTraceMsgIdx(null);
        setExpandedSpresetMsgIdx(null);
        setExpandedDispatchedMsgIdx(null);
      }
    }
  }, [activeSession?.id, activeSession?.lastPromptTrace]);

  const activeTrace: TheaterPromptAssemblyTrace | null =
    previewMode === "live_preview"
      ? livePreviewTrace
      : (activeSession?.lastPromptTrace ?? null);

  const handleReturnToLastTurn = () => {
    setPreviewMode("last_turn");
    setExpandedTraceMsgIdx(null);
    setExpandedSpresetMsgIdx(null);
    setExpandedDispatchedMsgIdx(null);
    const latest = activeSession?.lastPromptTrace;
    if (
      inspectorView === "spreset" &&
      !(latest?.spresetMessages && latest.spresetMessages.length > 0)
    ) {
      setInspectorView(
        latest?.dispatchedMessages && latest.dispatchedMessages.length > 0
          ? "dispatched"
          : "raw",
      );
    }
  };

  const handleRunPromptPreview = async () => {
    setBusy(true);
    try {
      const sampleText = previewInput.trim() || "（预览当前上下文拼装）";
      const prep = await theaterApi.prepareTurn({
        sessionId: activeSession.id,
        mode: "normal",
        text: sampleText,
      });
      setLivePreviewTrace(prep.trace);
      setLivePreviewPreparedMeta({
        source: String(prep.request?.chat_completion_source ?? ""),
        model: String(prep.request?.model ?? ""),
      });
      setPreviewMode("live_preview");
      setExpandedTraceMsgIdx(null);
      setExpandedSpresetMsgIdx(null);
      setExpandedDispatchedMsgIdx(null);
      setExpandedSpresetTools(false);

      const sp = prep.spreset;
      const shouldRunSPreset = Boolean(
        prep.spresetEnabled &&
          sp &&
          ((sp.finalRequestProcessing?.enabled && sp.finalRequestProcessing.script?.trim()) ||
            sp.chatSquash?.enabled ||
            Object.values(sp.toolBindings ?? {}).some((t) => t.enabled)),
      );
      if (shouldRunSPreset && sp) {
        try {
          const spRes = await theaterPresetRuntimeHost.prepareRequest({
            spreset: sp,
            request: prep.request,
            storage: prep.storage ?? {},
            context: prep.context,
          });
          setLivePreviewSPresetResult(spRes);
          setInspectorView("spreset");
        } catch (err) {
          setLivePreviewSPresetResult(null);
          setInspectorView("raw");
          showFlash(`SPreset 沙盒预览失败（已回退原始视图）：${String(err)}`);
        }
      } else {
        setLivePreviewSPresetResult(null);
        setInspectorView("raw");
      }
    } catch (err) {
      showFlash(`拼装预览失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleEnableWorldInferenceFromInspector = async () => {
    if (enablingWorldInference || busy) return;
    const capturedSessionId = activeSession.id;
    setEnablingWorldInference(true);
    try {
      const res = await theaterApi.updateWorldInference({
        sessionId: capturedSessionId,
        enabled: true,
      });
      const resolved = Boolean(res.worldInferenceEnabled);
      const handlers = theaterSessionStore.getHandlers();
      if (res.session) {
        handlers.onSessionUpdated(res.session);
      } else {
        handlers.setActiveSession((prev) =>
          prev && prev.id === capturedSessionId
            ? { ...prev, worldInferenceEnabled: resolved }
            : prev,
        );
      }
      if (resolved) {
        showFlash("已开启「世界细节」（本地推演 · 0 额外调用）");
        await handleRunPromptPreview();
      }
    } catch (err) {
      showFlash(`开启世界细节失败：${String(err)}`);
    } finally {
      setEnablingWorldInference(false);
    }
  };

  const spReq =
    previewMode === "live_preview"
      ? (livePreviewSPresetResult?.request as Record<string, unknown> | undefined)
      : undefined;
  const liveSpMessages = Array.isArray(spReq?.messages)
    ? (spReq.messages as Array<Record<string, unknown>>)
    : [];
  const liveSpTools = Array.isArray(spReq?.tools)
    ? (spReq.tools as Array<Record<string, unknown>>)
    : [];
  const recordedSpresetMessages =
    previewMode === "last_turn" ? (activeTrace?.spresetMessages ?? []) : [];
  const dispatchedMessages =
    previewMode === "last_turn" ? (activeTrace?.dispatchedMessages ?? []) : [];
  const dispatchedMeta =
    previewMode === "last_turn" ? activeTrace?.dispatchedMeta : undefined;
  const prefixDiff =
    previewMode === "last_turn" ? activeTrace?.prefixDiff : undefined;

  const spresetCountLabel =
    previewMode === "live_preview"
      ? livePreviewSPresetResult
        ? `${liveSpMessages.length} 条${liveSpTools.length > 0 ? ` · 工具 ${liveSpTools.length}` : ""}`
        : "—"
      : recordedSpresetMessages.length > 0
        ? `${recordedSpresetMessages.length} 条`
        : "—";

  const dispatchedCountLabel =
    dispatchedMessages.length > 0 ? `${dispatchedMessages.length} 条` : "—";

  const resolveDiffTargetView = (): "raw" | "spreset" | "dispatched" => {
    if (!prefixDiff || prefixDiff.firstDiffIndex == null) return inspectorView;
    const idx = prefixDiff.firstDiffIndex;
    const lengths: Record<"raw" | "spreset" | "dispatched", number> = {
      dispatched: dispatchedMessages.length,
      spreset: recordedSpresetMessages.length,
      raw: activeTrace?.messages.length ?? 0,
    };
    if (lengths[inspectorView] === prefixDiff.currMessageCount && idx < lengths[inspectorView]) {
      return inspectorView;
    }
    for (const v of ["dispatched", "spreset", "raw"] as const) {
      if (lengths[v] === prefixDiff.currMessageCount && idx < lengths[v]) {
        return v;
      }
    }
    if (idx < lengths[inspectorView]) return inspectorView;
    for (const v of ["dispatched", "spreset", "raw"] as const) {
      if (idx < lengths[v]) return v;
    }
    if (lengths.dispatched > 0) return "dispatched";
    if (lengths.spreset > 0) return "spreset";
    return "raw";
  };

  const diffTargetView = resolveDiffTargetView();

  const handleJumpToFirstDiff = () => {
    if (!prefixDiff || prefixDiff.firstDiffIndex == null) return;
    const targetView = diffTargetView;
    const listLen =
      targetView === "dispatched"
        ? dispatchedMessages.length
        : targetView === "spreset"
          ? recordedSpresetMessages.length
          : (activeTrace?.messages.length ?? 0);
    if (listLen === 0) return;
    const targetIdx = Math.min(prefixDiff.firstDiffIndex, listLen - 1);
    setInspectorView(targetView);
    if (targetView === "raw") {
      setExpandedTraceMsgIdx(targetIdx);
    } else if (targetView === "spreset") {
      setExpandedSpresetMsgIdx(targetIdx);
    } else {
      setExpandedDispatchedMsgIdx(targetIdx);
    }
    setPendingScrollTarget({
      key: `${targetView}:${targetIdx}`,
      nonce: Date.now(),
    });
  };

  const getDiffSlotIdxForView = (
    view: "raw" | "spreset" | "dispatched",
    listLen: number,
  ): number | null => {
    if (previewMode !== "last_turn" || prefixDiff?.firstDiffIndex == null) return null;
    if (prefixDiff.firstDiffIndex >= listLen) return null;
    if (view === diffTargetView || listLen === prefixDiff.currMessageCount) {
      return prefixDiff.firstDiffIndex;
    }
    return null;
  };

  // Read-only consciousness & visibility diagnostics (spoiler-safe: never dumps
  // hidden offstage counts, secret titles, or unconfirmed proposals).
  const consciousnessEnabled = Boolean(activeSession?.personaAnalyzerEnabled);
  const consciousnessCfg = activeSession?.personaAnalyzerConfig ?? null;
  const consciousnessTemplateRaw = (consciousnessCfg?.templateId ?? "").trim().toLowerCase();
  const consciousnessSourceRaw = (consciousnessCfg?.sourceLabel ?? "").trim().toUpperCase();
  const consciousnessTemplateLabel = !consciousnessEnabled
    ? "未启用"
    : consciousnessTemplateRaw === "living_mind_four"
      ? "四元意识 · 试用 (living_mind_four)"
      : consciousnessTemplateRaw === "living_mind_deep"
        ? "深度博弈 (living_mind_deep)"
        : consciousnessTemplateRaw === "living_mind_lite"
          ? "日常松弛 (living_mind_lite)"
          : consciousnessTemplateRaw === "ruby" || consciousnessSourceRaw.includes("RUBY")
            ? "RUBY 模板"
            : "通用模板 (universal)";

  const perspectiveMode = activeSession?.universalStatusConfig?.perspectiveMode ?? "omniscient";
  const isRestrictedPerspective = perspectiveMode === "restricted_present";

  const traceLoreHits = activeTrace?.lorebookHits ?? [];
  const constantHitCount = traceLoreHits.filter((h) =>
    (h.reason ?? "").toLowerCase().includes("constant") || (h.reason ?? "").includes("常驻"),
  ).length;
  const consciousnessHitCount = traceLoreHits.filter((h) => {
    const joined = `${h.worldbookName} ${h.entryId} ${h.entryName} ${h.reason}`.toLowerCase();
    return (
      joined.includes("意识") ||
      joined.includes("persona") ||
      joined.includes("dossier") ||
      joined.includes("living_mind") ||
      joined.includes("mind_journal")
    );
  }).length;
  const standardTriggeredHitCount = Math.max(
    0,
    traceLoreHits.length - constantHitCount - consciousnessHitCount,
  );
  const hasConsciousnessMsgSlot = (activeTrace?.messages ?? []).some((m) => {
    const src = (m.source ?? "").toLowerCase();
    return (
      src.includes("consciousness") ||
      src.includes("persona") ||
      src.includes("living_mind") ||
      src.includes("意识")
    );
  });
  const mindSummary = activeSession?.mindJournalSummary;
  const worldTrace = activeTrace?.worldInferenceTrace ?? null;
  const worldInferenceSessionEnabled = Boolean(activeSession?.worldInferenceEnabled);
  const worldReasonLabel = worldTrace
    ? WORLD_INFERENCE_REASON_LABELS[worldTrace.reasonCode] ?? worldTrace.reasonCode
    : null;
  const worldReasonDetail = worldTrace
    ? worldTrace.reasonDetail?.trim() ||
      WORLD_INFERENCE_REASON_DETAIL_FALLBACKS[worldTrace.reasonCode] ||
      worldReasonLabel ||
      worldTrace.reasonCode
    : null;
  const worldClockInfo = worldTrace ? formatWorldClockStatus(worldTrace.clockStatus) : null;
  const worldExtractedLoreFacts = worldTrace?.extractedLoreFacts ?? 0;
  const worldCuratedRulesChecked = worldTrace?.curatedRulesChecked ?? 0;
  const worldFilteredPrivateCount = worldTrace?.filteredPrivateCount ?? 0;
  const worldPremises = worldTrace?.premises ?? [];

  const effectiveWorldLawsCache =
    snapshotCardWorldLaws ??
    (fetchedWorldLaws && fetchedWorldLaws.cardId === activeCardId
      ? fetchedWorldLaws.cache
      : null);
  const worldLawsList = effectiveWorldLawsCache?.laws ?? [];
  const worldLawsTotalCount = worldLawsList.length;
  const worldLawsEnabledCount = worldLawsList.filter((l) => l.enabled).length;
  const worldLawsIsStale =
    fetchedWorldLaws && fetchedWorldLaws.cardId === activeCardId
      ? fetchedWorldLaws.isStale
      : false;

  const effectiveLedgerSummary =
    activeSession?.resourceLedgerSummary ??
    (fetchedLedgerSummary &&
    fetchedLedgerSummary.sessionId === activeSessionId &&
    fetchedLedgerSummary.leafId === activeLeafId
      ? fetchedLedgerSummary.summary
      : null);
  const openObligationsCount = effectiveLedgerSummary?.openObligations?.length ?? 0;
  const closedObligationsCount = effectiveLedgerSummary?.closedObligations?.length ?? 0;
  const hasPhase5BranchSummary =
    worldLawsTotalCount > 0 || openObligationsCount > 0 || closedObligationsCount > 0;

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-hidden p-3.5">
      <div className="flex flex-wrap items-center gap-2">
        <input
          className={`${inputCls} min-w-[220px] flex-1`}
          placeholder="输入模拟的下一句玩家台词，预览当前上下文拼装与命中的世界书……"
          value={previewInput}
          onChange={(e) => setPreviewInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void handleRunPromptPreview();
          }}
        />
        <button
          type="button"
          onClick={() => void handleRunPromptPreview()}
          disabled={busy}
          className={`${btnPrimary} shrink-0`}
        >
          实时拼装预览
        </button>
        {previewMode === "live_preview" && activeSession?.lastPromptTrace && (
          <button
            type="button"
            onClick={handleReturnToLastTurn}
            className="shrink-0 rounded-[7px] border border-[#C7B089] bg-[#FBF4E5] px-3 py-1.5 text-[12.5px] font-medium text-[#5A4228] hover:bg-[#F3E6CD] cursor-pointer"
          >
            返回最近一轮实录
          </button>
        )}
      </div>

      {activeTrace ? (
        <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-y-auto lg:overflow-hidden lg:grid-cols-[300px_minmax(0,1fr)]">
          {/* Left: summary + consciousness & visibility diagnostics + lorebook hits */}
          <div className={`${cardBg} flex min-h-0 flex-col gap-3 overflow-y-auto p-3.5`}>
            <div className="space-y-1.5 text-[12.5px]">
              <div className="flex items-center justify-between gap-2">
                <span className="truncate font-medium text-[#2E2317]">
                  预设：{activeTrace.presetName}
                </span>
                <span
                  className={`shrink-0 rounded-full px-2 py-0.5 text-[11px] font-medium ${
                    previewMode === "live_preview"
                      ? isDarkCodex
                        ? "border border-indigo-400/40 bg-indigo-500/25 text-indigo-200"
                        : "bg-[#EEF1FA] text-[#38487E]"
                      : isDarkCodex
                        ? "border border-emerald-400/40 bg-emerald-500/25 text-emerald-200"
                        : "bg-[#E9F3EC] text-[#26593C]"
                  }`}
                >
                  {previewMode === "live_preview" ? "实时预览" : "最近一轮实录"}
                </span>
              </div>
              <div className="text-[#6F5C43]">
                模式：{activeTrace.outputMode === "direct_narrative" ? "叙事直出" : "导演 NDJSON"} ·
                {typeof activeTrace.estimatedTokens === "number" && activeTrace.estimatedTokens > 0
                  ? ` ${activeTrace.estimatedTokens}${activeTrace.contextBudgetTokens ? ` / ${activeTrace.contextBudgetTokens}` : ""} tok ·`
                  : ""}{" "}
                总字符 {activeTrace.totalChars} · 历史 {activeTrace.historyTurnsIncluded} 轮
              </div>
              {activeTrace.appliedRegexNames.length > 0 && (
                <div className="text-[12px] text-[#5B4631]">
                  生效正则：{activeTrace.appliedRegexNames.join("、")}
                </div>
              )}
              {activeTrace.warnings.map((w, i) => (
                <div
                  key={i}
                  className="rounded border border-[#DFB5AE] bg-[#FAF0EE] px-2.5 py-1 text-[12px] text-[#9A3535]"
                >
                  {w}
                </div>
              ))}
            </div>

            {/* Phase 5.1C Concise Runtime Status Overview */}
            {activeTrace.runtimeStatus && (() => {
              const rs = activeTrace.runtimeStatus;
              const playModeLabel =
                rs.playMode === "immersive"
                  ? "沉浸模式"
                  : rs.playMode === "deep_sim"
                    ? "深度模拟"
                    : "原卡模式";
              const tierLabel =
                rs.budgetTier === "light"
                  ? "轻量 64K"
                  : rs.budgetTier === "deep"
                    ? "深度 512K–1M"
                    : "标准 256K";
              const rowCls = "flex items-center justify-between gap-2 text-[11.5px]";
              const lblCls = isDarkCodex ? "text-slate-400" : "text-[#7A6548]";
              const valCls = "font-mono font-medium";
              return (
                <div
                  data-testid="inspector-runtime-status-overview"
                  className={`rounded-[8px] border p-2.5 text-[12px] space-y-2 ${
                    isDarkCodex
                      ? "border-indigo-400/35 bg-[#191D2A] text-slate-200"
                      : "border-[#C9B38B] bg-[#FBF5E6] text-[#3B2E20]"
                  }`}
                >
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <span
                      className={
                        isDarkCodex
                          ? "font-semibold text-slate-100"
                          : "font-semibold text-[#2E2317]"
                      }
                    >
                      运行态势总览
                    </span>
                    <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
                      <span
                        className={`rounded-full px-2 py-0.5 font-medium ${
                          isDarkCodex
                            ? "border border-indigo-400/40 bg-indigo-500/20 text-indigo-200"
                            : "border border-[#B7C2DC] bg-[#EEF1F8] text-[#38487E]"
                        }`}
                      >
                        {playModeLabel}
                      </span>
                      <span
                        className={`rounded-full px-2 py-0.5 font-mono ${
                          isDarkCodex
                            ? "border border-slate-600 bg-slate-800 text-slate-200"
                            : "border border-[#D6C3A0] bg-[#FFFDF8] text-[#5A452E]"
                        }`}
                      >
                        {tierLabel}
                      </span>
                    </div>
                  </div>

                  <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
                    <div
                      className={`rounded-md border p-2 space-y-1 ${
                        isDarkCodex
                          ? "border-slate-700/75 bg-slate-900/50"
                          : "border-[#E3D3B3] bg-[#FFFDF8]"
                      }`}
                    >
                      <div className={rowCls}>
                        <span className={lblCls}>世界系统</span>
                        <span className={valCls}>{rs.worldEnabled ? "已启用" : "未启用"}</span>
                      </div>
                      <div className={rowCls}>
                        <span className={lblCls}>世界规律</span>
                        <span className={valCls}>{rs.worldLawsCount} 条</span>
                      </div>
                      <div className={rowCls}>
                        <span className={lblCls}>世界书取材</span>
                        <span className={valCls}>
                          {rs.worldLoreIncluded} / {rs.worldLoreEligible} 条
                        </span>
                      </div>
                      <div className={rowCls}>
                        <span className={lblCls}>本轮触发 · 提示</span>
                        <span className={valCls}>
                          {rs.worldTriggeredCount} 条 · {rs.worldCueTokens} tok
                        </span>
                      </div>
                    </div>

                    <div
                      className={`rounded-md border p-2 space-y-1 ${
                        isDarkCodex
                          ? "border-slate-700/75 bg-slate-900/50"
                          : "border-[#E3D3B3] bg-[#FFFDF8]"
                      }`}
                    >
                      <div className={rowCls}>
                        <span className={lblCls}>意识引擎</span>
                        <span className={valCls}>
                          {!rs.consciousnessEnabled
                            ? "未启用"
                            : rs.consciousnessManualOnly
                              ? "仅手动"
                              : `每 ${rs.consciousnessCycle} 轮`}
                        </span>
                      </div>
                      <div className={rowCls}>
                        <span className={lblCls}>上次分析</span>
                        <span className={valCls}>
                          {rs.consciousnessLastFloor != null
                            ? `第 ${rs.consciousnessLastFloor} 幕`
                            : "尚未分析"}
                        </span>
                      </div>
                      <div className={rowCls}>
                        <span className={lblCls}>待分析剧情</span>
                        <span className={valCls}>{rs.consciousnessPendingTurns} 幕</span>
                      </div>
                      <div className={rowCls}>
                        <span className={lblCls}>未覆盖剧情</span>
                        <span
                          className={`${valCls} ${
                            rs.consciousnessUncoveredTurns > 0
                              ? isDarkCodex
                                ? "text-amber-300"
                                : "text-[#9A3535]"
                              : ""
                          }`}
                        >
                          {rs.consciousnessUncoveredTurns} 幕
                        </span>
                      </div>
                    </div>

                    <div
                      className={`rounded-md border p-2 space-y-1 ${
                        isDarkCodex
                          ? "border-slate-700/75 bg-slate-900/50"
                          : "border-[#E3D3B3] bg-[#FFFDF8]"
                      }`}
                    >
                      <div className={rowCls}>
                        <span className={lblCls}>上下文</span>
                        <span className={valCls}>
                          {rs.contextUsedTokens.toLocaleString()} /{" "}
                          {rs.contextBudgetTokens.toLocaleString()}
                        </span>
                      </div>
                      <div className={rowCls}>
                        <span className={lblCls}>输出预留</span>
                        <span className={valCls}>
                          {rs.outputReserveTokens.toLocaleString()} tok
                        </span>
                      </div>
                      <div className={rowCls}>
                        <span className={lblCls}>额外模型请求</span>
                        <span className={valCls}>{rs.extraModelCalls}</span>
                      </div>
                    </div>
                  </div>
                </div>
              );
            })()}

            {/* Phase 5.2 Episodic Continuity & Perspective Guard Visibility */}
            {(() => {
              const ec =
                activeTrace.episodicContinuity ?? activeTrace.episodicContinuityTrace;
              if (!ec) return null;
              const kindLabels: Record<string, string> = {
                invitation: "邀约",
                promise: "承诺",
                commission: "委托",
                debt_or_contract: "契约",
                confrontation: "冲突",
                directive: "指令",
              };
              const statusLabels: Record<string, string> = {
                pending: "未决",
                in_progress: "进行中",
                resolved: "已结清",
              };
              const events = Array.isArray(ec.events) ? ec.events : [];
              const blocked = Array.isArray(ec.blockedPerspectiveDossiers)
                ? ec.blockedPerspectiveDossiers
                : [];
              return (
                <div
                  data-testid="inspector-episodic-continuity"
                  className={`rounded-[8px] border p-2.5 text-[12px] space-y-2 ${
                    isDarkCodex
                      ? "border-emerald-400/30 bg-[#172122] text-slate-200"
                      : "border-[#C7B38E] bg-[#FBF6EA] text-[#3B2E20]"
                  }`}
                >
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <span
                      className={
                        isDarkCodex
                          ? "font-semibold text-slate-100"
                          : "font-semibold text-[#2E2317]"
                      }
                    >
                      Phase 5.2 情节连续性与视角防线
                    </span>
                    <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
                      <span
                        className={`rounded-full border px-2 py-0.5 font-mono ${
                          ec.injected
                            ? isDarkCodex
                              ? "border-emerald-400/45 bg-emerald-500/15 text-emerald-200"
                              : "border-[#4F6D52]/55 bg-[#EAF4EC] text-[#2F5334]"
                            : isDarkCodex
                              ? "border-slate-600 bg-slate-800 text-slate-300"
                              : "border-[#D6C3A0] bg-[#FFFDF8] text-[#7A6548]"
                        }`}
                      >
                        {ec.injected
                          ? `已注入 ~${ec.estimatedTokens} / ${ec.maxTokens} tok`
                          : "无活跃事件 · 0 增量"}
                      </span>
                      <span
                        className={`rounded-full border px-2 py-0.5 font-mono ${
                          isDarkCodex
                            ? "border-slate-600 bg-slate-800 text-slate-200"
                            : "border-[#D6C3A0] bg-[#FFFDF8] text-[#5A452E]"
                        }`}
                      >
                        活跃 {ec.activeEventCount} · 已结清 {ec.resolvedEventCount}
                      </span>
                      {(ec.pinnedConstraintCount ?? 0) > 0 && (
                        <span
                          data-testid="inspector-pinned-constraints-badge"
                          className={`rounded-full border px-2 py-0.5 font-medium ${
                            isDarkCodex
                              ? "border-[#D8B986]/50 bg-[#D8B986]/18 text-[#F4E3BC]"
                              : "border-[#C5A265]/75 bg-[#FBF1DA] text-[#6E4D1F]"
                          }`}
                        >
                          硬约束 {ec.pinnedConstraintCount} 条
                        </span>
                      )}
                      {(ec.activeDirectiveCount ?? 0) > 0 && (
                        <span
                          data-testid="inspector-active-directives-badge"
                          className={`rounded-full border px-2 py-0.5 font-medium ${
                            isDarkCodex
                              ? "border-rose-400/45 bg-rose-500/18 text-rose-200"
                              : "border-[#C97B84]/70 bg-[#FAF0EE] text-[#8A2E3A]"
                          }`}
                        >
                          玩家指令 {ec.activeDirectiveCount} 条
                        </span>
                      )}
                      {ec.staleDossierCount > 0 && (
                        <span
                          className={`rounded-full border px-2 py-0.5 font-medium ${
                            isDarkCodex
                              ? "border-amber-400/45 bg-amber-500/15 text-amber-200"
                              : "border-[#C99A4E] bg-[#FDF3E0] text-[#7A541C]"
                          }`}
                        >
                          滞后档案 {ec.staleDossierCount} 份 · 最大落后 {ec.maxDossierLagFloors} 幕
                        </span>
                      )}
                      {blocked.length > 0 && (
                        <span
                          className={`rounded-full border px-2 py-0.5 font-medium ${
                            isDarkCodex
                              ? "border-rose-400/50 bg-rose-500/20 text-rose-200"
                              : "border-[#C97B84] bg-[#FAF0EE] text-[#8A2E3A]"
                          }`}
                        >
                          已拦截视角污染 {blocked.length} 份
                        </span>
                      )}
                    </div>
                  </div>

                  {events.length > 0 && (
                    <details open={events.length <= 4} className="group">
                      <summary
                        className={`cursor-pointer select-none text-[11.5px] font-medium ${
                          isDarkCodex ? "text-slate-300" : "text-[#5D4A35]"
                        }`}
                      >
                        已注入情节弧线（{events.length} 项）
                      </summary>
                      <div className="mt-1.5 space-y-1.5">
                        {events.map((ev) => {
                          const kindLabel = kindLabels[ev.kind] ?? ev.kind;
                          const statusLabel = statusLabels[ev.status] ?? ev.status;
                          const targetsText =
                            ev.targets.length > 0 ? ev.targets.join("、") : "";
                          const companionsText =
                            ev.companions.length > 0
                              ? `（同行：${ev.companions.join("、")}）`
                              : "";
                          const actorArc =
                            ev.initiator || targetsText
                              ? `${ev.initiator || "未知"} → ${targetsText || "未指定"}${companionsText}`
                              : "";
                          const placeTime = [ev.location, ev.scheduledTime]
                            .filter(Boolean)
                            .join(" · ");
                          return (
                            <div
                              key={ev.id}
                              data-testid="inspector-episodic-event-item"
                              className={`rounded-md border p-2 text-[11.5px] space-y-1 ${
                                isDarkCodex
                                  ? "border-slate-700/80 bg-slate-900/55"
                                  : "border-[#E3D3B3] bg-[#FFFDF8]"
                              }`}
                            >
                              <div className="flex flex-wrap items-center justify-between gap-1.5">
                                <div className="flex flex-wrap items-center gap-1.5 min-w-0">
                                  <span
                                    className={`rounded px-1.5 py-0.5 text-[10.5px] font-medium ${
                                      ev.kind === "directive"
                                        ? isDarkCodex
                                          ? "bg-rose-500/22 text-rose-200"
                                          : "bg-[#FAF0EE] text-[#8A2E3A]"
                                        : isDarkCodex
                                          ? "bg-indigo-500/20 text-indigo-200"
                                          : "bg-[#EEF1F8] text-[#38487E]"
                                    }`}
                                  >
                                    {kindLabel}
                                  </span>
                                  <span
                                    className={`rounded px-1.5 py-0.5 text-[10.5px] font-medium ${
                                      ev.status === "in_progress"
                                        ? isDarkCodex
                                          ? "bg-emerald-500/20 text-emerald-200"
                                          : "bg-[#EAF4EC] text-[#2F5334]"
                                        : ev.status === "resolved"
                                          ? isDarkCodex
                                            ? "bg-slate-700 text-slate-300"
                                            : "bg-[#EFE7D7] text-[#7A6548]"
                                          : isDarkCodex
                                            ? "bg-amber-500/20 text-amber-200"
                                            : "bg-[#FDF3E0] text-[#7A541C]"
                                    }`}
                                  >
                                    {statusLabel}
                                  </span>
                                  <span className="font-semibold break-words">{ev.title}</span>
                                </div>
                                {ev.evidenceFloors.length > 0 && (
                                  <span
                                    className={`shrink-0 font-mono text-[10.5px] ${
                                      isDarkCodex ? "text-slate-400" : "text-[#7A6548]"
                                    }`}
                                  >
                                    证据：第 {ev.evidenceFloors.join("/")} 幕
                                  </span>
                                )}
                              </div>
                              {(actorArc || placeTime) && (
                                <div
                                  className={`flex flex-wrap items-center gap-x-3 gap-y-0.5 text-[11px] ${
                                    isDarkCodex ? "text-slate-300" : "text-[#5D4A35]"
                                  }`}
                                >
                                  {actorArc && <span>{actorArc}</span>}
                                  {placeTime && <span>地点/时间：{placeTime}</span>}
                                </div>
                              )}
                              {ev.latestUpdate && (
                                <div
                                  className={`text-[11px] leading-snug ${
                                    isDarkCodex ? "text-slate-400" : "text-[#6E5C48]"
                                  }`}
                                >
                                  最近进展：{ev.latestUpdate}
                                </div>
                              )}
                            </div>
                          );
                        })}
                      </div>
                    </details>
                  )}

                  {blocked.length > 0 && (
                    <div
                      data-testid="inspector-blocked-perspective-dossiers"
                      className={`rounded-md border p-2 text-[11.5px] space-y-1 ${
                        isDarkCodex
                          ? "border-rose-400/45 bg-rose-950/35 text-rose-200"
                          : "border-[#DFB5AE] bg-[#FAF0EE] text-[#8A2E3A]"
                      }`}
                    >
                      <div className="font-semibold">
                        视角防线已自动拦截 {blocked.length} 份污染档案（未注入主提示词）：
                      </div>
                      <ul className="space-y-1">
                        {blocked.map((item, idx) => (
                          <li
                            key={`${item.taskId}-${idx}`}
                            className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5 text-[11px]"
                          >
                            <span className="font-semibold">{item.subjectActor}</span>
                            <span className="font-mono opacity-80">[{item.taskId}]</span>
                            {typeof item.sourceFloor === "number" && (
                              <span className="font-mono opacity-80">第 {item.sourceFloor} 幕</span>
                            )}
                            <span className="opacity-90">原因：{item.reason}</span>
                          </li>
                        ))}
                      </ul>
                    </div>
                  )}
                </div>
              );
            })()}

            {/* Phase 5.2B Per-Turn Memory Audit Panel */}
            {(() => {
              const audit = activeTrace?.memoryAudit ?? null;
              if (!audit) return null;
              const hasUnbackedEviction =
                audit.evictedRawFloors.length > 0 &&
                audit.chronicleCoveredFloors.length === 0 &&
                audit.ragRecalledFloors.length === 0;
              const budgetPct =
                audit.historyBudgetTokens > 0
                  ? Math.min(
                      100,
                      Math.round((audit.historyUsedTokens / audit.historyBudgetTokens) * 100),
                    )
                  : null;
              const rows: Array<{
                key: string;
                label: string;
                value: string;
                tone: "neutral" | "good" | "warn" | "accent";
                hint?: string;
              }> = [
                {
                  key: "retained",
                  label: "保留原文",
                  value: `${formatFloorRanges(audit.retainedRawFloors)}（共 ${audit.retainedRawFloors.length} 幕）`,
                  tone: audit.retainedRawFloors.length > 0 ? "good" : "neutral",
                },
                {
                  key: "evicted",
                  label: "已淘汰原文",
                  value: `${formatFloorRanges(audit.evictedRawFloors)}（共 ${audit.evictedRawFloors.length} 幕）`,
                  tone: hasUnbackedEviction ? "warn" : "neutral",
                  hint: hasUnbackedEviction ? "无编年史/RAG支撑" : undefined,
                },
                {
                  key: "compressed",
                  label: "深层压缩（正则）",
                  value: `${formatFloorRanges(audit.compressedFloors)}（共 ${audit.compressedFloors.length} 幕）`,
                  tone: audit.compressedFloors.length > 0 ? "accent" : "neutral",
                },
                {
                  key: "chronicle",
                  label: "编年史归档覆盖",
                  value: formatFloorRanges(audit.chronicleCoveredFloors),
                  tone: audit.chronicleCoveredFloors.length > 0 ? "good" : "neutral",
                },
                {
                  key: "rag",
                  label: "RAG 淘汰召回",
                  value: `${formatFloorRanges(audit.ragRecalledFloors)}（${audit.ragInjectedChars.toLocaleString()} 字）`,
                  tone: audit.ragRecalledFloors.length > 0 ? "accent" : "neutral",
                },
                {
                  key: "episodic",
                  label: "情节线索溯源",
                  value: formatFloorRanges(audit.episodicSourceFloors),
                  tone: audit.episodicSourceFloors.length > 0 ? "good" : "neutral",
                },
              ];
              return (
                <div
                  data-testid="inspector-memory-audit"
                  className={`rounded-[8px] border p-2.5 text-[12px] space-y-2 ${
                    isDarkCodex
                      ? "border-slate-700/80 bg-[#1B1E26] text-slate-200"
                      : "border-[#DECBA8] bg-[#FAF4E7] text-[#3E2F20]"
                  }`}
                >
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <span
                      className={
                        isDarkCodex
                          ? "font-semibold text-slate-100"
                          : "font-semibold text-[#2E2317]"
                      }
                    >
                      逐轮记忆审计 (Memory Audit)
                    </span>
                    <span
                      className={`shrink-0 rounded-full px-2 py-0.5 text-[11px] font-medium ${
                        hasUnbackedEviction
                          ? isDarkCodex
                            ? "border border-amber-400/45 bg-amber-500/20 text-amber-200"
                            : "border border-[#D9B675] bg-[#FDF3E0] text-[#7A541C]"
                          : isDarkCodex
                            ? "border border-emerald-400/40 bg-emerald-500/18 text-emerald-200"
                            : "border border-[#8FB89D] bg-[#E9F3EC] text-[#26593C]"
                      }`}
                    >
                      {hasUnbackedEviction ? "淘汰待归档 · 失忆风险" : "记忆链路完整"}
                    </span>
                  </div>

                  {/* Summary Metrics Bar */}
                  <div
                    className={`flex flex-wrap items-center gap-x-4 gap-y-1 rounded-md border px-2.5 py-1.5 text-[11.5px] ${
                      isDarkCodex
                        ? "border-slate-700/70 bg-[#14171E] text-slate-300"
                        : "border-[#E5D7BC] bg-[#FFFDF8] text-[#5B4834]"
                    }`}
                  >
                    <span>
                      总幕数：<strong className="font-mono">{audit.totalBranchFloors}</strong>
                    </span>
                    <span>
                      历史占用：
                      <strong className="font-mono">
                        {audit.historyUsedTokens.toLocaleString()} /{" "}
                        {audit.historyBudgetTokens.toLocaleString()} tok
                      </strong>
                      {budgetPct !== null ? ` (${budgetPct}%)` : ""}
                    </span>
                    <span>
                      生效人物档案数：
                      <strong className="font-mono">{audit.activeDossierCount}</strong>
                    </span>
                  </div>

                  {/* 6-Row Semantic Breakdown */}
                  <div className="space-y-1 text-[11.5px] leading-relaxed">
                    {rows.map((row) => {
                      const rowCls =
                        row.tone === "warn"
                          ? isDarkCodex
                            ? "rounded border border-amber-400/40 bg-amber-500/12 px-2 py-1 text-amber-200"
                            : "rounded border border-[#DFC087] bg-[#FDF3E0] px-2 py-1 text-[#7A541C]"
                          : "flex items-baseline justify-between gap-2 px-0.5";
                      const valCls =
                        row.tone === "warn"
                          ? "font-mono font-medium"
                          : row.tone === "good"
                            ? isDarkCodex
                              ? "font-mono text-emerald-200"
                              : "font-mono text-[#26593C]"
                            : row.tone === "accent"
                              ? isDarkCodex
                                ? "font-mono text-sky-200"
                                : "font-mono text-[#32547A]"
                              : isDarkCodex
                                ? "font-mono text-slate-300"
                                : "font-mono text-[#5B4834]";
                      return (
                        <div
                          key={row.key}
                          data-testid={`inspector-memory-audit-${row.key}`}
                          className={
                            row.tone === "warn"
                              ? `flex flex-wrap items-baseline justify-between gap-2 ${rowCls}`
                              : rowCls
                          }
                        >
                          <span
                            className={
                              row.tone === "warn"
                                ? "font-medium"
                                : isDarkCodex
                                  ? "shrink-0 text-slate-400"
                                  : "shrink-0 text-[#7A6548]"
                            }
                          >
                            {row.label}
                          </span>
                          <span className={`text-right break-words ${valCls}`}>
                            {row.value}
                            {row.hint ? ` · ${row.hint}` : ""}
                          </span>
                        </div>
                      );
                    })}
                  </div>
                </div>
              );
            })()}

            {/* Read-only Consciousness & Visibility Diagnostic Block */}
            <div
              data-testid="inspector-consciousness-diagnostics"
              className={`rounded-[8px] border p-2.5 text-[12px] space-y-1.5 ${
                isDarkCodex
                  ? "border-slate-700/80 bg-[#1B1E26] text-slate-200"
                  : "border-[#DECBA8] bg-[#FAF4E7] text-[#3E2F20]"
              }`}
            >
              <div className="flex items-center justify-between gap-2">
                <span
                  className={
                    isDarkCodex
                      ? "font-semibold text-slate-100"
                      : "font-semibold text-[#2E2317]"
                  }
                >
                  意识与可见性诊断
                </span>
                <span
                  className={`shrink-0 rounded-full px-2 py-0.5 text-[11px] font-medium ${
                    isRestrictedPerspective
                      ? isDarkCodex
                        ? "border border-amber-400/40 bg-amber-500/20 text-amber-200"
                        : "border border-[#D9A79B] bg-[#FBF0EC] text-[#8A3030]"
                      : isDarkCodex
                        ? "border border-slate-600/80 bg-slate-800/80 text-slate-200"
                        : "border border-[#D6C3A0] bg-[#FFFDF8] text-[#5A452E]"
                  }`}
                >
                  {isRestrictedPerspective ? "受限在场视角" : "全知视角"}
                </span>
              </div>

              <div className="space-y-1 text-[11.5px] leading-relaxed">
                <div className="flex items-center justify-between gap-2">
                  <span className={isDarkCodex ? "text-slate-400" : "text-[#7A6548]"}>
                    意识模板
                  </span>
                  <span className="truncate font-medium">{consciousnessTemplateLabel}</span>
                </div>
                <div className="flex items-center justify-between gap-2">
                  <span className={isDarkCodex ? "text-slate-400" : "text-[#7A6548]"}>
                    注入深度
                  </span>
                  <span className="font-mono">
                    {!consciousnessEnabled
                      ? "关闭（零注入）"
                      : consciousnessCfg?.useKvSafeDepth !== false
                        ? `@D${consciousnessCfg?.kvSafeDepth ?? 2} · KV 保护`
                        : "按任务配置"}
                  </span>
                </div>
                <div className="flex items-center justify-between gap-2">
                  <span className={isDarkCodex ? "text-slate-400" : "text-[#7A6548]"}>
                    可见性过滤
                  </span>
                  <span className="text-right">
                    {isRestrictedPerspective
                      ? "已启用离场/盲区隔离（隐藏信息不显示）"
                      : "未限制（全知上下文）"}
                  </span>
                </div>
                <div className="flex items-center justify-between gap-2">
                  <span className={isDarkCodex ? "text-slate-400" : "text-[#7A6548]"}>
                    本轮接地摘要
                  </span>
                  <span className="font-mono">
                    常驻 {constantHitCount} · 触发 {standardTriggeredHitCount}
                    {consciousnessHitCount > 0 || hasConsciousnessMsgSlot
                      ? ` · 意识 ${Math.max(consciousnessHitCount, hasConsciousnessMsgSlot ? 1 : 0)}`
                      : ""}
                  </span>
                </div>
                {consciousnessEnabled &&
                  consciousnessTemplateRaw === "living_mind_four" &&
                  mindSummary && (
                    <div className="flex items-center justify-between gap-2">
                      <span className={isDarkCodex ? "text-slate-400" : "text-[#7A6548]"}>
                        四元履历状态
                      </span>
                      <span className="font-mono">
                        v{mindSummary.schemaVersion} · r{mindSummary.journalRevision}
                        {mindSummary.lastError ? " · 上次异常(已保底)" : ""}
                      </span>
                    </div>
                  )}
              </div>
            </div>

            {/* Read-only Lazy World Inference Diagnostic Block (spoiler-safe: public metadata only) */}
            <div
              data-testid="inspector-world-inference-diagnostics"
              className={`rounded-[8px] border p-2.5 text-[12px] space-y-2 ${
                isDarkCodex
                  ? "border-slate-700/80 bg-[#1B1E26] text-slate-200"
                  : "border-[#DECBA8] bg-[#FAF4E7] text-[#3E2F20]"
              }`}
            >
              <div className="flex items-center justify-between gap-2">
                <span
                  className={
                    isDarkCodex
                      ? "font-semibold text-slate-100"
                      : "font-semibold text-[#2E2317]"
                  }
                >
                  世界细节诊断
                </span>
                <div className="flex shrink-0 items-center gap-1.5">
                  <span
                    className={`rounded-full px-2 py-0.5 text-[11px] font-medium ${
                      worldTrace?.adopted
                        ? isDarkCodex
                          ? "border border-emerald-400/40 bg-emerald-500/20 text-emerald-200"
                          : "border border-[#8FB89D] bg-[#E9F3EC] text-[#26593C]"
                        : worldTrace && worldTrace.enabled && worldTrace.reasonCode !== "disabled"
                          ? isDarkCodex
                            ? "border border-amber-400/40 bg-amber-500/20 text-amber-200"
                            : "border border-[#D9A79B] bg-[#FBF0EC] text-[#8A3030]"
                          : isDarkCodex
                            ? "border border-slate-600/80 bg-slate-800/80 text-slate-300"
                            : "border border-[#D6C3A0] bg-[#FFFDF8] text-[#5A452E]"
                    }`}
                  >
                    {!worldTrace
                      ? worldInferenceSessionEnabled
                        ? "无世界提示"
                        : "已关闭 / 无世界提示"
                      : !worldTrace.enabled || worldTrace.reasonCode === "disabled"
                        ? "已关闭"
                        : worldTrace.adopted
                          ? "已采用"
                          : `跳过（${worldReasonLabel}）`}
                  </span>
                  {!worldInferenceSessionEnabled && (
                    <button
                      type="button"
                      data-testid="inspector-world-inference-enable-btn"
                      disabled={enablingWorldInference || busy}
                      onClick={() => void handleEnableWorldInferenceFromInspector()}
                      title="立即开启世界细节（本地推演 · 0 额外调用）并刷新预览"
                      className={`rounded border px-2 py-0.5 text-[10.5px] font-medium transition-colors cursor-pointer disabled:opacity-50 ${
                        isDarkCodex
                          ? "border-amber-400/50 bg-amber-500/20 text-amber-100 hover:bg-amber-500/30"
                          : "border-[#9E3B49] bg-[#9E3B49] text-[#FDF8EE] hover:bg-[#862D3A]"
                      }`}
                    >
                      {enablingWorldInference ? "开启中…" : "立即开启"}
                    </button>
                  )}
                  {worldTrace && (
                    <button
                      type="button"
                      onClick={() => setWorldDiagDetailsOpen((v) => !v)}
                      className={`rounded border px-1.5 py-0.5 text-[10.5px] transition-colors cursor-pointer ${
                        isDarkCodex
                          ? "border-slate-600/80 bg-slate-800/70 text-slate-300 hover:bg-slate-700/70"
                          : "border-[#D6C3A0] bg-[#FFFDF8] text-[#6B5439] hover:bg-[#F3E7D2]"
                      }`}
                    >
                      {worldDiagDetailsOpen ? "收起 ▲" : "明细 ▼"}
                    </button>
                  )}
                </div>
              </div>

              {!worldTrace ? (
                <div
                  className={`text-[11.5px] leading-relaxed ${
                    isDarkCodex ? "text-slate-400" : "text-[#7A6548]"
                  }`}
                >
                  {worldInferenceSessionEnabled
                    ? "当前轮次无世界提示 · 额外模型请求: 0"
                    : "已关闭 / 无世界提示 · 额外模型请求: 0"}
                </div>
              ) : (
                <div className="space-y-2 text-[11.5px] leading-relaxed">
                  {/* Concise reason / adoption explanation */}
                  <div
                    data-testid="inspector-world-inference-reason"
                    className={`rounded-[6px] border px-2 py-1.5 text-[11.5px] leading-snug ${
                      worldTrace.adopted
                        ? isDarkCodex
                          ? "border-emerald-500/35 bg-emerald-950/25 text-emerald-100"
                          : "border-[#BDD8C6] bg-[#EFF8F2] text-[#215137]"
                        : isDarkCodex
                          ? "border-slate-700/80 bg-slate-900/50 text-slate-200"
                          : "border-[#E3D3B5] bg-[#FFFDF8] text-[#4B3926]"
                    }`}
                  >
                    <span
                      className={`mr-1.5 font-semibold ${
                        worldTrace.adopted
                          ? isDarkCodex
                            ? "text-emerald-300"
                            : "text-[#26593C]"
                          : isDarkCodex
                            ? "text-amber-300"
                            : "text-[#8A3030]"
                      }`}
                    >
                      {worldTrace.adopted ? "命中说明" : "未推演原因"}
                    </span>
                    <span className="break-words">{worldReasonDetail}</span>
                  </div>

                  {/* Compact diagnostic chips */}
                  <div
                    data-testid="inspector-world-inference-chips"
                    className="flex flex-wrap items-center gap-1.5 text-[11px]"
                  >
                    {worldClockInfo && (
                      <span
                        title="故事时钟状态"
                        className={`rounded border px-1.5 py-0.5 font-medium ${
                          worldClockInfo.tone === "structured"
                            ? isDarkCodex
                              ? "border-emerald-400/35 bg-emerald-500/15 text-emerald-200"
                              : "border-[#9EC4AB] bg-[#EAF5EE] text-[#235439]"
                            : worldClockInfo.tone === "vague_only"
                              ? isDarkCodex
                                ? "border-amber-400/35 bg-amber-500/15 text-amber-200"
                                : "border-[#DFC28C] bg-[#FBF3E0] text-[#7A531B]"
                              : worldClockInfo.tone === "missing"
                                ? isDarkCodex
                                  ? "border-rose-400/35 bg-rose-500/15 text-rose-200"
                                  : "border-[#D9A79B] bg-[#FBF0EC] text-[#8A3030]"
                                : isDarkCodex
                                  ? "border-slate-600/80 bg-slate-800/80 text-slate-300"
                                  : "border-[#D6C3A0] bg-[#FFFDF8] text-[#5A452E]"
                        }`}
                      >
                        时钟: {worldClockInfo.label}
                      </span>
                    )}
                    <span
                      title="提取词条事实数量"
                      className={`rounded border px-1.5 py-0.5 font-mono ${
                        isDarkCodex
                          ? "border-slate-600/80 bg-slate-800/80 text-slate-200"
                          : "border-[#D9C7A7] bg-[#FFFDF8] text-[#4E3C29]"
                      }`}
                    >
                      词条事实: {worldExtractedLoreFacts}
                    </span>
                    <span
                      title="自动配对检查 / 导演规则检查"
                      className={`rounded border px-1.5 py-0.5 font-mono ${
                        isDarkCodex
                          ? "border-slate-600/80 bg-slate-800/80 text-slate-200"
                          : "border-[#D9C7A7] bg-[#FFFDF8] text-[#4E3C29]"
                      }`}
                    >
                      配对/规则: {worldTrace.checkedPairs}/{worldCuratedRulesChecked}
                    </span>
                    {worldFilteredPrivateCount > 0 && (
                      <span
                        data-testid="inspector-world-inference-private-filtered"
                        title="仅展示聚合计数，不披露任何私密或未公开内容"
                        className={`rounded border px-1.5 py-0.5 font-mono ${
                          isDarkCodex
                            ? "border-amber-400/35 bg-amber-500/15 text-amber-200"
                            : "border-[#DFC28C] bg-[#FBF3E0] text-[#7A531B]"
                        }`}
                      >
                        隐私拦截: {worldFilteredPrivateCount}
                      </span>
                    )}
                  </div>

                  {worldDiagDetailsOpen && (
                    <div
                      className={`space-y-1 border-t pt-1.5 ${
                        isDarkCodex ? "border-slate-700/75" : "border-[#E5D5B8]"
                      }`}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className={isDarkCodex ? "text-slate-400" : "text-[#7A6548]"}>
                          采纳状态
                        </span>
                        <span className="truncate font-medium">
                          {worldTrace.adopted
                            ? `已采用${worldTrace.kind ? ` · ${worldTrace.kind}` : ""}`
                            : `跳过（${worldReasonLabel} · ${worldTrace.reasonCode}）`}
                        </span>
                      </div>
                      <div className="flex items-center justify-between gap-2">
                        <span className={isDarkCodex ? "text-slate-400" : "text-[#7A6548]"}>
                          故事时钟状态
                        </span>
                        <span className="font-medium">{worldClockInfo?.label ?? "未报告"}</span>
                      </div>
                      <div className="flex items-center justify-between gap-2">
                        <span className={isDarkCodex ? "text-slate-400" : "text-[#7A6548]"}>
                          提取词条事实
                        </span>
                        <span className="font-mono">{worldExtractedLoreFacts} 条</span>
                      </div>
                      <div className="flex items-center justify-between gap-2">
                        <span className={isDarkCodex ? "text-slate-400" : "text-[#7A6548]"}>
                          自动配对 / 导演规则
                        </span>
                        <span className="font-mono">
                          {worldTrace.checkedPairs} / {worldCuratedRulesChecked}
                        </span>
                      </div>
                      {worldFilteredPrivateCount > 0 && (
                        <div className="flex items-center justify-between gap-2">
                          <span className={isDarkCodex ? "text-slate-400" : "text-[#7A6548]"}>
                            隐私过滤拦截
                          </span>
                          <span className="font-mono">{worldFilteredPrivateCount} 项（已隐藏详情）</span>
                        </div>
                      )}
                      <div className="flex items-start justify-between gap-2">
                        <span className={`shrink-0 ${isDarkCodex ? "text-slate-400" : "text-[#7A6548]"}`}>
                          公开前提 ID
                        </span>
                        <span className="min-w-0 break-all text-right font-mono">
                          {worldPremises.length} 项
                          {worldPremises.length > 0 ? ` · ${worldPremises.join(", ")}` : ""}
                        </span>
                      </div>
                      <div className="flex items-center justify-between gap-2">
                        <span className={isDarkCodex ? "text-slate-400" : "text-[#7A6548]"}>
                          注入深度
                        </span>
                        <span className="font-mono">
                          {worldTrace.adopted ? `@D${worldTrace.depth ?? 2}` : "未注入"}
                        </span>
                      </div>
                      <div className="flex items-center justify-between gap-2">
                        <span className={isDarkCodex ? "text-slate-400" : "text-[#7A6548]"}>
                          长度 / Token
                        </span>
                        <span className="font-mono">
                          {worldTrace.cueChars ?? 0} 字
                          {typeof worldTrace.cueEstimatedTokens === "number"
                            ? ` · ~${worldTrace.cueEstimatedTokens} tok`
                            : ""}
                        </span>
                      </div>
                      <div className="flex items-center justify-between gap-2">
                        <span className={isDarkCodex ? "text-slate-400" : "text-[#7A6548]"}>
                          本地开销
                        </span>
                        <span className="font-mono">
                          记录 {worldTrace.inspectedRecords} · 候选{" "}
                          {worldTrace.retainedCandidates} · {worldTrace.elapsedMicros} μs
                        </span>
                      </div>
                      <div className="flex items-center justify-between gap-2">
                        <span className={isDarkCodex ? "text-slate-400" : "text-[#7A6548]"}>
                          额外模型请求
                        </span>
                        <span className="font-mono">
                          额外模型请求: {worldTrace.extraModelRequests}
                        </span>
                      </div>
                    </div>
                  )}

                  {worldTrace.adopted && worldTrace.cuePreview?.trim() && (
                    <div
                      data-testid="inspector-world-inference-preview"
                      className={`mt-1.5 rounded border px-2 py-1.5 font-mono text-[11px] leading-snug whitespace-pre-wrap break-words ${
                        isDarkCodex
                          ? "border-emerald-500/35 bg-emerald-950/30 text-emerald-100"
                          : "border-[#BDD8C6] bg-[#EFF8F2] text-[#215137]"
                      }`}
                    >
                      {worldTrace.cuePreview}
                    </div>
                  )}
                </div>
              )}

              {hasPhase5BranchSummary && (
                <div
                  data-testid="inspector-world-laws-ledger-status"
                  className={`flex flex-wrap items-center gap-x-2.5 gap-y-1 border-t pt-1.5 text-[11px] leading-snug ${
                    isDarkCodex
                      ? "border-slate-700/75 text-slate-300"
                      : "border-[#E5D5B8] text-[#5B4631]"
                  }`}
                >
                  {worldLawsTotalCount > 0 && (
                    <span className="inline-flex items-center gap-1 font-mono">
                      <span>
                        世界规律: {worldLawsEnabledCount}/{worldLawsTotalCount}
                      </span>
                      {worldLawsIsStale && (
                        <span
                          className={`rounded px-1 py-0.2 text-[10px] font-sans ${
                            isDarkCodex
                              ? "bg-amber-500/20 text-amber-200"
                              : "bg-[#FBF3E0] text-[#7A531B]"
                          }`}
                        >
                          待刷新
                        </span>
                      )}
                    </span>
                  )}
                  {(openObligationsCount > 0 || closedObligationsCount > 0) && (
                    <span className="font-mono">
                      未决契约: {openObligationsCount} · 已结清: {closedObligationsCount}
                    </span>
                  )}
                </div>
              )}
            </div>

            <div>
              <div className="mb-1.5 text-[13px] font-medium text-[#3A2C1D]">
                命中世界书词条（{activeTrace.lorebookHits.length}）
              </div>
              <div className="space-y-1.5">
                {activeTrace.lorebookHits.map((hit, i) => (
                  <div
                    key={`${hit.entryId}_${i}`}
                    className="rounded-[7px] border border-[#E6D7BC] bg-[#FFFDF8] p-2.5 text-[12.5px]"
                  >
                    <div className="flex items-center justify-between gap-1 font-medium text-[#2F2418]">
                      <span className="truncate">{hit.entryName}</span>
                      <span className="shrink-0 rounded bg-[#F5E1DC] px-2 py-0.5 text-[11.5px] text-[#8A3030]">
                        {hit.reason}
                      </span>
                    </div>
                    <div className="mt-1 text-[12px] text-[#836F54]">
                      {hit.worldbookName} ·{" "}
                      {THEATER_LOREBOOK_POSITION_LABELS[hit.position] ?? hit.position}
                      {hit.position === "at_depth"
                        ? `(${hit.depth})`
                        : hit.position === "outlet" && hit.outletName?.trim()
                          ? `(${hit.outletName.trim()})`
                          : ""}{" "}
                      · {hit.chars} 字
                    </div>
                  </div>
                ))}
                {activeTrace.lorebookHits.length === 0 && (
                  <div className="text-[12.5px] text-[#8D785B]">本轮未命中任何世界书词条。</div>
                )}
              </div>
            </div>
          </div>

          {/* Right: 3-View Message Stack (原始组装 / SPreset 预览 / 实际发包) + Prefix Diff */}
          <div className={`${cardBg} min-h-0 flex flex-col gap-2.5 overflow-hidden p-3.5`}>
            {/* Cross-turn Prefix Diff Banner */}
            {prefixDiff && (
              <div
                className={`rounded-[8px] border px-3 py-2 text-[12px] space-y-1.5 ${
                  isDarkCodex
                    ? "border-slate-700/80 bg-[#1B1E26] text-slate-200"
                    : "border-[#D8C7A6] bg-[#FAF4E7] text-[#3F3122]"
                }`}
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <span
                      className={
                        isDarkCodex
                          ? "font-semibold text-slate-100"
                          : "font-semibold text-[#2E2317]"
                      }
                    >
                      跨轮前缀 Diff
                    </span>
                    <span
                      className={`rounded-full px-2 py-0.5 text-[11px] font-medium ${
                        isDarkCodex
                          ? "bg-slate-700/80 text-slate-100"
                          : "bg-[#EAE0CE] text-[#4B3926]"
                      }`}
                    >
                      {PREFIX_DIFF_KIND_LABELS[prefixDiff.comparisonKind] ??
                        prefixDiff.comparisonKind}
                    </span>
                    <span
                      className={`font-mono text-[11.5px] ${
                        isDarkCodex ? "text-emerald-300" : "text-[#2E5641]"
                      }`}
                    >
                      稳定前缀 {prefixDiff.stablePrefixMessages}/{prefixDiff.prevMessageCount} 条 (
                      {Math.round(prefixDiff.prefixReuseRatio * 100)}%)
                    </span>
                    {prefixDiff.prevTotalChars > 0 && (
                      <span
                        className={`font-mono text-[11px] ${
                          isDarkCodex ? "text-slate-400" : "text-[#7D684A]"
                        }`}
                      >
                        {prefixDiff.stablePrefixChars.toLocaleString()}/
                        {prefixDiff.prevTotalChars.toLocaleString()} 字
                      </span>
                    )}
                  </div>
                  <span
                    className={`font-mono text-[11px] ${
                      isDarkCodex ? "text-slate-400" : "text-[#7D684A]"
                    }`}
                  >
                    本轮共 {prefixDiff.currMessageCount} 条
                  </span>
                </div>
                {prefixDiff.firstDiffIndex != null && (
                  <div
                    className={`space-y-1 border-t pt-1.5 ${
                      isDarkCodex ? "border-slate-700/80" : "border-[#E6D7BC]"
                    }`}
                  >
                    <div
                      className={`flex flex-wrap items-center gap-1.5 text-[11.5px] ${
                        isDarkCodex ? "text-slate-300" : "text-[#6B5439]"
                      }`}
                    >
                      <span>首个分歧槽位：</span>
                      <button
                        type="button"
                        onClick={handleJumpToFirstDiff}
                        title="点击定位并展开该分歧槽位"
                        className={`inline-flex items-center gap-1 rounded border px-2 py-0.5 font-mono font-medium transition-colors cursor-pointer ${
                          isDarkCodex
                            ? "border-amber-400/45 bg-amber-500/15 text-amber-200 hover:bg-amber-500/25"
                            : "border-[#D9A79B] bg-[#FBF0EC] text-[#8A3030] hover:bg-[#F5E0DA]"
                        }`}
                      >
                        <span>
                          #{prefixDiff.firstDiffIndex} · {prefixDiff.firstDiffRole ?? "unknown"} ·{" "}
                          {prefixDiff.firstDiffSource || "脚本/未知来源"}
                        </span>
                        <span aria-hidden="true">↗</span>
                      </button>
                    </div>
                    {(prefixDiff.prevSnippet || prefixDiff.currSnippet) && (
                      <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2 font-mono text-[11px] leading-snug">
                        <div
                          className={`rounded border px-2 py-1 break-all ${
                            isDarkCodex
                              ? "border-rose-500/45 bg-rose-950/45 text-rose-200"
                              : "border-[#E5C5C0] bg-[#FDF2F0] text-[#7D2B2B]"
                          }`}
                        >
                          <span className="mr-1 font-semibold select-none">- 上轮</span>
                          {prefixDiff.prevSnippet || "（无此槽位）"}
                        </div>
                        <div
                          className={`rounded border px-2 py-1 break-all ${
                            isDarkCodex
                              ? "border-emerald-500/45 bg-emerald-950/45 text-emerald-200"
                              : "border-[#BDD8C6] bg-[#EFF8F2] text-[#215137]"
                          }`}
                        >
                          <span className="mr-1 font-semibold select-none">+ 本轮</span>
                          {prefixDiff.currSnippet || "（无此槽位）"}
                        </div>
                      </div>
                    )}
                  </div>
                )}
              </div>
            )}

            {/* 3-View Tabs Header */}
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#E4D5B8] pb-2">
              <div
                className={`inline-flex flex-wrap items-center rounded-full border p-0.5 text-[12.5px] ${
                  isDarkCodex
                    ? "border-slate-700/80 bg-[#171A21]"
                    : "border-[#C5A265]/45 bg-[#F4E9D6]/85"
                }`}
              >
                <button
                  type="button"
                  onClick={() => setInspectorView("raw")}
                  className={`rounded-full px-3 py-0.5 transition-colors cursor-pointer ${
                    inspectorView === "raw"
                      ? isDarkCodex
                        ? "bg-rose-500/25 text-rose-100 ring-1 ring-inset ring-rose-400/50 font-medium"
                        : "bg-[#8E3535] text-[#FDF8EE] font-medium"
                      : isDarkCodex
                        ? "text-slate-300 hover:text-white"
                        : "text-[#6D5B47] hover:text-[#2B231E]"
                  }`}
                >
                  原始组装 ({activeTrace.messages.length} 条)
                </button>
                <button
                  type="button"
                  onClick={() => setInspectorView("spreset")}
                  className={`rounded-full px-3 py-0.5 transition-colors cursor-pointer ${
                    inspectorView === "spreset"
                      ? isDarkCodex
                        ? "bg-indigo-500/25 text-indigo-100 ring-1 ring-inset ring-indigo-400/50 font-medium"
                        : "bg-[#38487E] text-[#FDF8EE] font-medium"
                      : isDarkCodex
                        ? "text-slate-300 hover:text-white"
                        : "text-[#6D5B47] hover:text-[#2B231E]"
                  }`}
                >
                  SPreset 预览 ({spresetCountLabel})
                </button>
                <button
                  type="button"
                  onClick={() => setInspectorView("dispatched")}
                  className={`rounded-full px-3 py-0.5 transition-colors cursor-pointer ${
                    inspectorView === "dispatched"
                      ? isDarkCodex
                        ? "bg-emerald-500/25 text-emerald-100 ring-1 ring-inset ring-emerald-400/50 font-medium"
                        : "bg-[#2E5641] text-[#FDF8EE] font-medium"
                      : isDarkCodex
                        ? "text-slate-300 hover:text-white"
                        : "text-[#6D5B47] hover:text-[#2B231E]"
                  }`}
                >
                  实际发包 ({dispatchedCountLabel})
                </button>
              </div>
              {previewMode === "live_preview" && livePreviewPreparedMeta?.source && (
                <span
                  className={`font-mono text-[11.5px] ${
                    isDarkCodex ? "text-slate-400" : "text-[#7D684A]"
                  }`}
                >
                  preview={livePreviewPreparedMeta.source}
                  {livePreviewPreparedMeta.model ? ` · ${livePreviewPreparedMeta.model}` : ""}
                </span>
              )}
              {previewMode === "last_turn" && dispatchedMeta && (
                <span
                  className={`font-mono text-[11.5px] ${
                    isDarkCodex ? "text-slate-300" : "text-[#5B4935]"
                  }`}
                >
                  {dispatchedMeta.provider} / {dispatchedMeta.model} ·{" "}
                  {dispatchedMeta.stream ? "stream" : "one-shot"} · tools:{dispatchedMeta.toolsCount}
                  {dispatchedMeta.fallbackRetried ? " · fallbackRetried" : ""}
                </span>
              )}
            </div>

            <div className="min-h-0 flex-1 space-y-2 overflow-y-auto pr-0.5">
              {/* View 1: Raw Assembly */}
              {inspectorView === "raw" &&
                renderTraceMessageList(
                  activeTrace.messages,
                  expandedTraceMsgIdx,
                  setExpandedTraceMsgIdx,
                  {
                    viewKey: "raw",
                    isDarkCodex,
                    diffSlotIdx: getDiffSlotIdxForView("raw", activeTrace.messages.length),
                    copiedKey,
                    onCopy: (k, t) => void handleCopyTraceText(k, t),
                    registerSlotEl,
                  },
                )}

              {/* View 2: SPreset Preview */}
              {inspectorView === "spreset" && (
                previewMode === "live_preview" ? (
                  livePreviewSPresetResult ? (
                    <>
                      <div className="flex flex-wrap items-center gap-1.5 rounded-[8px] border border-[#D8C5A0] bg-[#FAF4E8] px-3 py-2 text-[12px] text-[#4E3D2A]">
                        <span className="rounded bg-[#EEF1FA] px-2 py-0.5 font-medium text-[11.5px] text-[#38487E]">
                          SPreset 沙盒预览（未含后续会话脚本与实际网络发包）
                        </span>
                        <span className="rounded bg-[#EEF1FA] px-2 py-0.5 font-mono text-[11.5px] text-[#38487E]">
                          messages: {liveSpMessages.length}
                        </span>
                        <span className="rounded bg-[#EEF1FA] px-2 py-0.5 font-mono text-[11.5px] text-[#38487E]">
                          tools: {liveSpTools.length}
                        </span>
                        {spReq?.tool_choice !== undefined && (
                          <span className="rounded bg-[#F2E6D2] px-2 py-0.5 font-mono text-[11.5px]">
                            tool_choice: {JSON.stringify(spReq.tool_choice)}
                          </span>
                        )}
                        {spReq?.toolConfig !== undefined && (
                          <span className="rounded bg-[#F2E6D2] px-2 py-0.5 font-mono text-[11.5px]">
                            toolConfig: {JSON.stringify(spReq.toolConfig)}
                          </span>
                        )}
                        {spReq?.reasoning_effort !== undefined && (
                          <span className="rounded bg-[#F2E6D2] px-2 py-0.5 font-mono text-[11.5px]">
                            reasoning_effort: {String(spReq.reasoning_effort)}
                          </span>
                        )}
                      </div>

                      {livePreviewSPresetResult.warnings.length > 0 && (
                        <div className="space-y-1">
                          {livePreviewSPresetResult.warnings.map((w, wi) => (
                            <div
                              key={wi}
                              className="rounded border border-[#DFB5AE] bg-[#FAF0EE] px-2.5 py-1 text-[12px] text-[#9A3535]"
                            >
                              SPreset 提示：{w}
                            </div>
                          ))}
                        </div>
                      )}

                      {liveSpTools.length > 0 && (
                        <div className="rounded-[8px] border border-[#D0D7EE] bg-[#F7F9FE]">
                          <button
                            type="button"
                            onClick={() => setExpandedSpresetTools((v) => !v)}
                            className="flex w-full items-center justify-between gap-2 px-3 py-2 text-left text-[12.5px] text-[#38487E] cursor-pointer"
                          >
                            <span className="font-medium">
                              已注入工具声明 ({liveSpTools.length})：
                              {liveSpTools
                                .map((t) => {
                                  const fn = t.function as Record<string, unknown> | undefined;
                                  return String(fn?.name ?? t.name ?? "tool");
                                })
                                .join(", ")}
                            </span>
                            <span className="text-[12px]">
                              {expandedSpresetTools ? "▲" : "▼"}
                            </span>
                          </button>
                          {expandedSpresetTools && (
                            <pre className="max-h-60 overflow-auto whitespace-pre-wrap border-t border-[#DDE3F4] bg-[#FBFCFF] p-3 font-mono text-[12px] leading-relaxed text-[#2C3658]">
                              {JSON.stringify(liveSpTools, null, 2)}
                            </pre>
                          )}
                        </div>
                      )}

                      {liveSpMessages.map((msg, idx) => {
                        const open = expandedSpresetMsgIdx === idx;
                        const role = String(msg.role ?? "user");
                        const contentStr =
                          typeof msg.content === "string"
                            ? msg.content
                            : msg.content != null
                              ? JSON.stringify(msg.content, null, 2)
                              : "";
                        const hasToolCalls =
                          Array.isArray(msg.tool_calls) && msg.tool_calls.length > 0;
                        const hasThoughtSig = Boolean(msg.thoughtSignature);
                        const label =
                          typeof msg.name === "string" && msg.name
                            ? `${msg.name}`
                            : hasToolCalls
                              ? `tool_calls × ${(msg.tool_calls as unknown[]).length}`
                              : `msg #${idx}`;
                        return (
                          <div
                            key={idx}
                            className="rounded-[8px] border border-[#E4D5B8] bg-[#FFFDF8]"
                          >
                            <button
                              type="button"
                              onClick={() => setExpandedSpresetMsgIdx(open ? null : idx)}
                              className="flex w-full items-center justify-between gap-2 px-3 py-2 text-left text-[12.5px] cursor-pointer"
                            >
                              <div className="flex min-w-0 items-center gap-1.5">
                                <span className="shrink-0 font-mono text-[11px] text-[#8E7757]">
                                  #{idx}
                                </span>
                                <span className="rounded bg-[#EAE0CE] px-2 py-0.5 font-mono text-[11.5px] uppercase text-[#4B3926]">
                                  {role}
                                </span>
                                <span className="truncate font-medium text-[#2F2418]">
                                  {label}
                                </span>
                                {hasToolCalls && (
                                  <span className="shrink-0 rounded bg-[#EEF1FA] px-2 py-0.5 font-mono text-[11.5px] text-[#38487E]">
                                    tool_calls
                                  </span>
                                )}
                                {hasThoughtSig && (
                                  <span className="shrink-0 rounded bg-[#F8E9E4] px-2 py-0.5 font-mono text-[11.5px] text-[#862D3A]">
                                    thoughtSig
                                  </span>
                                )}
                              </div>
                              <span className="shrink-0 text-[12px] text-[#8A7557]">
                                {contentStr.length} 字 {open ? "▲" : "▼"}
                              </span>
                            </button>
                            {open && (
                              <div className="border-t border-[#ECE0C8] bg-[#FAF5EA] p-3 space-y-2">
                                {contentStr && (
                                  <div>
                                    <div className="mb-1.5 flex items-center justify-between gap-2 text-[11px]">
                                      <span
                                        className={
                                          isDarkCodex
                                            ? "font-mono text-slate-400"
                                            : "font-mono text-[#8A7557]"
                                        }
                                      >
                                        #{idx} · {role} · {contentStr.length} 字
                                      </span>
                                      <button
                                        type="button"
                                        onClick={() =>
                                          void handleCopyTraceText(`live-sp:${idx}`, contentStr)
                                        }
                                        className={`rounded border px-2 py-0.5 text-[11px] font-medium transition-colors cursor-pointer ${
                                          copiedKey === `live-sp:${idx}`
                                            ? isDarkCodex
                                              ? "border-emerald-400/50 bg-emerald-500/25 text-emerald-100"
                                              : "border-[#8FB89D] bg-[#E7F4EC] text-[#215137]"
                                            : isDarkCodex
                                              ? "border-slate-600/80 bg-slate-800/80 text-slate-200 hover:bg-slate-700/80"
                                              : "border-[#D6C3A0] bg-[#FFFDF8] text-[#5A452E] hover:bg-[#F3E7D2]"
                                        }`}
                                      >
                                        {copiedKey === `live-sp:${idx}` ? "已复制 ✓" : "复制"}
                                      </button>
                                    </div>
                                    <pre className="max-h-72 overflow-auto whitespace-pre-wrap font-mono text-[12px] leading-relaxed text-[#3A2D1F]">
                                      {contentStr}
                                    </pre>
                                  </div>
                                )}
                                {Boolean(hasToolCalls || hasThoughtSig || msg.tool_call_id) && (
                                  <pre className="max-h-52 overflow-auto whitespace-pre-wrap rounded border border-[#E2D4B7] bg-[#FFFDF8] p-2.5 font-mono text-[12px] leading-relaxed text-[#38487E]">
                                    {JSON.stringify(
                                      {
                                        ...(msg.tool_calls ? { tool_calls: msg.tool_calls } : {}),
                                        ...(msg.tool_call_id
                                          ? { tool_call_id: msg.tool_call_id }
                                          : {}),
                                        ...(msg.thoughtSignature
                                          ? { thoughtSignature: msg.thoughtSignature }
                                          : {}),
                                      },
                                      null,
                                      2,
                                    )}
                                  </pre>
                                )}
                              </div>
                            )}
                          </div>
                        );
                      })}
                    </>
                  ) : (
                    <div className="rounded-[8px] border border-[#E4D5B8] bg-[#FAF5EA] p-4 text-[12.5px] text-[#7D6A50]">
                      当前预设未启用 SPreset 请求改写，预览栈与「原始组装」一致。
                    </div>
                  )
                ) : recordedSpresetMessages.length > 0 ? (
                  renderTraceMessageList(
                    recordedSpresetMessages,
                    expandedSpresetMsgIdx,
                    setExpandedSpresetMsgIdx,
                    {
                      viewKey: "spreset",
                      isDarkCodex,
                      diffSlotIdx: getDiffSlotIdxForView(
                        "spreset",
                        recordedSpresetMessages.length,
                      ),
                      copiedKey,
                      onCopy: (k, t) => void handleCopyTraceText(k, t),
                      registerSlotEl,
                    },
                  )
                ) : (
                  <div className="rounded-[8px] border border-[#E4D5B8] bg-[#FAF5EA] p-4 text-[12.5px] text-[#7D6A50]">
                    本轮未触发 SPreset 请求改写，消息直接进入会话脚本与发包阶段。
                  </div>
                )
              )}

              {/* View 3: Actual Dispatched Messages + Metadata */}
              {inspectorView === "dispatched" && (
                previewMode === "live_preview" ? (
                  <div className="rounded-[8px] border border-[#E4D5B8] bg-[#FAF5EA] p-4 text-[12.5px] text-[#7D6A50]">
                    当前处于「实时拼装预览」模式，尚未真实发包。请发送 / 续写 / 重演一轮，或点击上方「返回最近一轮实录」查看实际发包内容。
                  </div>
                ) : dispatchedMessages.length > 0 ? (
                  <>
                    {dispatchedMeta && (
                      <div
                        className={`flex flex-wrap items-center gap-1.5 rounded-[8px] border px-3 py-2 text-[11.5px] ${
                          isDarkCodex
                            ? "border-emerald-500/35 bg-emerald-950/35 text-emerald-100"
                            : "border-[#C6DBC9] bg-[#F2F8F4] text-[#284E3A]"
                        }`}
                      >
                        <span
                          className={`rounded px-2 py-0.5 font-mono ${
                            isDarkCodex
                              ? "border border-emerald-400/25 bg-emerald-900/45 text-emerald-100"
                              : "bg-[#E2EFE6]"
                          }`}
                        >
                          provider: {dispatchedMeta.provider}
                        </span>
                        <span
                          className={`rounded px-2 py-0.5 font-mono ${
                            isDarkCodex
                              ? "border border-emerald-400/25 bg-emerald-900/45 text-emerald-100"
                              : "bg-[#E2EFE6]"
                          }`}
                        >
                          model: {dispatchedMeta.model}
                        </span>
                        <span
                          className={`rounded px-2 py-0.5 font-mono ${
                            isDarkCodex
                              ? "border border-emerald-400/25 bg-emerald-900/45 text-emerald-100"
                              : "bg-[#E2EFE6]"
                          }`}
                        >
                          stream: {dispatchedMeta.stream ? "true" : "false"}
                        </span>
                        <span
                          className={`rounded px-2 py-0.5 font-mono ${
                            isDarkCodex
                              ? "border border-emerald-400/25 bg-emerald-900/45 text-emerald-100"
                              : "bg-[#E2EFE6]"
                          }`}
                        >
                          toolsCount: {dispatchedMeta.toolsCount}
                        </span>
                        {dispatchedMeta.toolChoice && (
                          <span
                            className={`rounded px-2 py-0.5 font-mono ${
                              isDarkCodex
                                ? "border border-emerald-400/25 bg-emerald-900/35 text-emerald-100"
                                : "bg-[#EAF2ED]"
                            }`}
                          >
                            toolChoice: {dispatchedMeta.toolChoice}
                          </span>
                        )}
                        {dispatchedMeta.reasoningEffort && (
                          <span
                            className={`rounded px-2 py-0.5 font-mono ${
                              isDarkCodex
                                ? "border border-emerald-400/25 bg-emerald-900/35 text-emerald-100"
                                : "bg-[#EAF2ED]"
                            }`}
                          >
                            reasoning: {dispatchedMeta.reasoningEffort}
                          </span>
                        )}
                        <span
                          className={`rounded px-2 py-0.5 font-mono ${
                            dispatchedMeta.fallbackRetried
                              ? isDarkCodex
                                ? "border border-amber-400/45 bg-amber-900/45 font-semibold text-amber-200"
                                : "bg-[#FCE8D5] font-semibold text-[#9A4B14]"
                              : isDarkCodex
                                ? "border border-emerald-400/25 bg-emerald-900/45 text-emerald-100"
                                : "bg-[#E2EFE6] text-[#284E3A]"
                          }`}
                        >
                          fallbackRetried: {dispatchedMeta.fallbackRetried ? "true" : "false"}
                        </span>
                      </div>
                    )}
                    {renderTraceMessageList(
                      dispatchedMessages,
                      expandedDispatchedMsgIdx,
                      setExpandedDispatchedMsgIdx,
                      {
                        viewKey: "dispatched",
                        isDarkCodex,
                        diffSlotIdx: getDiffSlotIdxForView(
                          "dispatched",
                          dispatchedMessages.length,
                        ),
                        copiedKey,
                        onCopy: (k, t) => void handleCopyTraceText(k, t),
                        registerSlotEl,
                      },
                    )}
                  </>
                ) : (
                  <div className="rounded-[8px] border border-[#E4D5B8] bg-[#FAF5EA] p-4 text-[12.5px] text-[#7D6A50]">
                    本轮尚未记录实际发包快照（旧版记录或未完成发送）。发送、续写或重演新的一轮后将自动记录完整发包栈。
                  </div>
                )
              )}
            </div>
          </div>
        </div>
      ) : (
        <div className={`${cardBg} flex flex-1 items-center justify-center text-[13px] text-[#7D6A50]`}>
          点击「实时拼装预览」或发送一轮对话后，可在此检视实际发送的 Prompt 栈与世界书命中记录。
        </div>
      )}
    </div>
  );
}
