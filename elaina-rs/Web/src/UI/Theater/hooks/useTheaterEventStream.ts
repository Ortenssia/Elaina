import { useEffect, useRef } from "react";
import { listenObjectEvents, safeListen } from "../../../Service/eventBus";
import {
  isSPresetOutputActive,
  theaterApi,
  type TheaterPreset,
  type TheaterSession,
  type TheaterStageBeat,
  type TheaterTurn,
  type TheaterWeatherKind,
} from "../../../Service/theaterApi";
import { theaterPresetRuntimeHost } from "../../../Service/theaterPresetRuntimeHost";
import { extractTheaterThinkingBlocks } from "../theaterRichText";
import { formatPersonaAnalyzerError } from "../persona/formatPersonaAnalyzerError";
import { theaterSessionStore } from "../stores/theaterSessionStore";
import { theaterStreamStore } from "./theaterStreamStore";

export const THEATER_REFRESH_COALESCE_MS = 120;
export const THEATER_REFRESH_RETRY_DELAY_MS = 1000;
export const THEATER_REFRESH_MANUAL_RETRY_NOTICE =
  "后台状态同步失败，请稍后手动刷新当前剧情";

export interface TheaterRefreshContext {
  sessionId: string | null;
  branchKey?: string | null;
  loadSeq?: number;
}

export interface TheaterRefreshTimerHost {
  setTimeout: (fn: () => void, ms: number) => unknown;
  clearTimeout: (handle: unknown) => void;
}

export interface TheaterBackgroundRefreshControllerOptions<TSession = TheaterSession> {
  getContext: () => TheaterRefreshContext;
  fetchSession: (sessionId: string) => Promise<TSession>;
  applySession: (session: TSession) => void;
  enqueueNotice: (msg: string, targetSid?: string | null) => void;
  coalesceMs?: number;
  retryDelayMs?: number;
  manualRetryNotice?: string;
  timers?: TheaterRefreshTimerHost;
}

export interface TheaterBackgroundRefreshController {
  requestRefresh: (targetSid: string, noticeMsg?: string) => void;
  syncContext: () => boolean;
  notifyManualRefreshSucceeded: () => void;
  dispose: () => void;
}

/**
 * Pure coalescing & bounded-retry controller for Theater background session refreshes.
 *
 * Guarantees:
 * - Adjacent background events coalesce into 1 `fetchSession` read while preserving FIFO notices.
 * - On first failure with no newer event queued, retains coalesced notices and schedules at most
 *   ONE delayed retry (`retryDelayMs`).
 * - If the delayed retry also fails, stops retrying, clears unsynced batch notices, and surfaces
 *   a clear manual-retry notice; retry budget resets once a subsequent manual or event-triggered
 *   refresh succeeds.
 * - Immediately cancels timers, drops retained notices, and rejects late out-of-order reads on
 *   session switch, branch switch, `loadSeq` change, or unmount (`dispose`).
 */
export function createTheaterBackgroundRefreshController<TSession = TheaterSession>(
  options: TheaterBackgroundRefreshControllerOptions<TSession>,
): TheaterBackgroundRefreshController {
  const {
    getContext,
    fetchSession,
    applySession,
    enqueueNotice,
    coalesceMs = THEATER_REFRESH_COALESCE_MS,
    retryDelayMs = THEATER_REFRESH_RETRY_DELAY_MS,
    manualRetryNotice = THEATER_REFRESH_MANUAL_RETRY_NOTICE,
  } = options;
  const timerHost: TheaterRefreshTimerHost = options.timers ?? {
    setTimeout: (fn, ms) => globalThis.setTimeout(fn, ms),
    clearTimeout: (handle) =>
      globalThis.clearTimeout(handle as ReturnType<typeof setTimeout>),
  };

  const readNormalizedContext = () => {
    const raw = getContext();
    return {
      sessionId: raw.sessionId ?? null,
      branchKey: raw.branchKey ?? null,
      loadSeq: raw.loadSeq,
    };
  };

  let disposed = false;
  let contextGeneration = 0;
  const initialCtx = readNormalizedContext();
  let trackedSessionId: string | null = initialCtx.sessionId;
  let trackedBranchKey: string | null = initialCtx.branchKey;
  let trackedLoadSeq: number | undefined = initialCtx.loadSeq;

  let coalesceTimer: unknown | null = null;
  let retryTimer: unknown | null = null;
  let inFlight: {
    seq: number;
    generation: number;
    sessionId: string;
  } | null = null;
  let dirty = false;
  let pendingNotices: string[] = [];
  let nextRequestSeq = 0;
  let lastAppliedRequestSeq = 0;
  let retryAttemptedInCycle = false;

  const clearTimers = () => {
    if (coalesceTimer !== null) {
      timerHost.clearTimeout(coalesceTimer);
      coalesceTimer = null;
    }
    if (retryTimer !== null) {
      timerHost.clearTimeout(retryTimer);
      retryTimer = null;
    }
  };

  const invalidateForContextChange = (next: {
    sessionId: string | null;
    branchKey: string | null;
    loadSeq: number | undefined;
  }) => {
    contextGeneration += 1;
    trackedSessionId = next.sessionId;
    trackedBranchKey = next.branchKey;
    trackedLoadSeq = next.loadSeq;
    clearTimers();
    inFlight = null;
    dirty = false;
    pendingNotices = [];
    retryAttemptedInCycle = false;
  };

  const syncContext = (): boolean => {
    if (disposed) return false;
    const next = readNormalizedContext();
    if (
      next.sessionId !== trackedSessionId ||
      next.branchKey !== trackedBranchKey ||
      next.loadSeq !== trackedLoadSeq
    ) {
      invalidateForContextChange(next);
      return true;
    }
    return false;
  };

  const prependRetainedNotices = (batchNotices: string[]) => {
    if (batchNotices.length === 0) return;
    for (let i = batchNotices.length - 1; i >= 0; i -= 1) {
      const msg = batchNotices[i];
      if (!pendingNotices.includes(msg)) {
        pendingNotices.unshift(msg);
      }
    }
  };

  const runRefresh = (isRetry: boolean, scheduledGen: number) => {
    if (disposed) return;
    syncContext();
    if (scheduledGen !== contextGeneration) return;

    const targetSid = trackedSessionId;
    const targetBranchKey = trackedBranchKey;
    const targetLoadSeq = trackedLoadSeq;
    if (!targetSid) {
      pendingNotices = [];
      dirty = false;
      return;
    }

    if (!isRetry) {
      if (!dirty) return;
      dirty = false;
    }

    const batchNotices = pendingNotices.slice();
    pendingNotices = [];

    const reqSeq = ++nextRequestSeq;
    const capturedGen = contextGeneration;
    inFlight = {
      seq: reqSeq,
      generation: capturedGen,
      sessionId: targetSid,
    };

    let reqPromise: Promise<TSession>;
    try {
      reqPromise = Promise.resolve(fetchSession(targetSid));
    } catch (err) {
      reqPromise = Promise.reject(err);
    }

    void reqPromise
      .then((fresh) => {
        if (disposed) return;
        syncContext();
        if (capturedGen !== contextGeneration) return;
        if (
          trackedSessionId !== targetSid ||
          trackedBranchKey !== targetBranchKey ||
          trackedLoadSeq !== targetLoadSeq
        ) {
          return;
        }
        if (reqSeq <= lastAppliedRequestSeq || reqSeq < nextRequestSeq) {
          return;
        }
        if (
          fresh &&
          typeof fresh === "object" &&
          "id" in fresh &&
          typeof (fresh as { id?: unknown }).id === "string" &&
          (fresh as { id: string }).id !== targetSid
        ) {
          return;
        }
        lastAppliedRequestSeq = reqSeq;
        retryAttemptedInCycle = false;
        applySession(fresh);
        for (const msg of batchNotices) {
          enqueueNotice(msg, targetSid);
        }
      })
      .catch(() => {
        if (disposed) return;
        syncContext();
        if (capturedGen !== contextGeneration) return;
        if (
          trackedSessionId !== targetSid ||
          trackedBranchKey !== targetBranchKey ||
          trackedLoadSeq !== targetLoadSeq
        ) {
          return;
        }
        if (reqSeq < nextRequestSeq) {
          return;
        }

        if (dirty) {
          // A newer event already queued another refresh for the same session & branch while
          // this read was in flight: keep these notices ahead of newer ones for that refresh.
          prependRetainedNotices(batchNotices);
          return;
        }

        if (!isRetry && !retryAttemptedInCycle) {
          // First failure with no newer event queued: retain coalesced notices and schedule
          // at most ONE bounded delayed retry.
          retryAttemptedInCycle = true;
          prependRetainedNotices(batchNotices);
          if (retryTimer !== null) {
            timerHost.clearTimeout(retryTimer);
          }
          retryTimer = timerHost.setTimeout(() => {
            retryTimer = null;
            runRefresh(true, capturedGen);
          }, retryDelayMs);
          return;
        }

        // Delayed retry also failed (and no newer event reset the cycle): stop retrying,
        // clear unsynced batch notices, and surface a clear manual-retry notice.
        pendingNotices = [];
        enqueueNotice(manualRetryNotice, targetSid);
      })
      .finally(() => {
        if (inFlight?.seq === reqSeq) {
          inFlight = null;
        }
        if (disposed) return;
        syncContext();
        if (
          capturedGen === contextGeneration &&
          dirty &&
          coalesceTimer === null &&
          retryTimer === null
        ) {
          const nextGen = contextGeneration;
          coalesceTimer = timerHost.setTimeout(() => {
            coalesceTimer = null;
            runRefresh(false, nextGen);
          }, coalesceMs);
        }
      });
  };

  const requestRefresh = (targetSid: string, noticeMsg?: string) => {
    if (disposed || !targetSid) return;
    syncContext();
    if (trackedSessionId !== targetSid) return;

    // A newly arriving event starts a fresh cycle (cancelling any pending delayed retry timer
    // while retaining earlier unsynced notices from this same session & branch).
    if (retryTimer !== null) {
      timerHost.clearTimeout(retryTimer);
      retryTimer = null;
    }
    retryAttemptedInCycle = false;

    const trimmed = noticeMsg?.trim() ?? "";
    if (trimmed && !pendingNotices.includes(trimmed)) {
      pendingNotices.push(trimmed);
    }

    dirty = true;
    if (
      inFlight &&
      inFlight.generation === contextGeneration &&
      inFlight.sessionId === targetSid
    ) {
      return;
    }
    if (coalesceTimer === null) {
      const scheduledGen = contextGeneration;
      coalesceTimer = timerHost.setTimeout(() => {
        coalesceTimer = null;
        runRefresh(false, scheduledGen);
      }, coalesceMs);
    }
  };

  const notifyManualRefreshSucceeded = () => {
    if (disposed) return;
    syncContext();
    retryAttemptedInCycle = false;
  };

  const dispose = () => {
    if (disposed) return;
    disposed = true;
    contextGeneration += 1;
    clearTimers();
    inFlight = null;
    dirty = false;
    pendingNotices = [];
    retryAttemptedInCycle = false;
  };

  return {
    requestRefresh,
    syncContext,
    notifyManualRefreshSucceeded,
    dispose,
  };
}

export interface UseTheaterEventStreamParams {
  activeSessionIdRef: React.MutableRefObject<string | null>;
  activeBranchKeyRef?: React.MutableRefObject<string | null>;
  sessionLoadSeqRef?: React.MutableRefObject<number>;
  activePresetRef: React.MutableRefObject<TheaterPreset | null>;
  sendingRef: React.MutableRefObject<boolean>;
  activeStreamTurnIdRef: React.MutableRefObject<string | null>;
  isUserNearBottomRef: React.MutableRefObject<boolean>;
  triggerPageFlip: (mode: "chapter" | "chapter-back" | "leaf", playSound: boolean) => void;
  setViewingPageIndex: React.Dispatch<React.SetStateAction<number | null>>;
  setBeatIndex: React.Dispatch<React.SetStateAction<number>>;
  setSparksPopoverOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setThinkingExpanded: React.Dispatch<React.SetStateAction<boolean | null>>;
  setStreamingTurn: React.Dispatch<React.SetStateAction<TheaterTurn | null>>;
  setSpresetPhase: React.Dispatch<
    React.SetStateAction<"idle" | "preparing" | "streaming_tool" | "finalizing">
  >;
  setLiveAtmosphere: React.Dispatch<
    React.SetStateAction<{
      lighting?: string | null;
      bgmMood?: string | null;
      weather?: TheaterWeatherKind;
    } | null>
  >;
  setActiveSession: React.Dispatch<React.SetStateAction<TheaterSession | null>>;
  setPersonaAnalyzerRunning?: React.Dispatch<React.SetStateAction<boolean>>;
  onPersonaAnalyzerStatusChange?: (sessionId: string, running: boolean) => void;
  onUniversalStatusStateChange?: (running: boolean) => void;
  showNotice: (msg: string) => void;
}

/**
 * Subscribes to incremental `runtime.theater` object events (`turn_started`, `prose_delta`,
 * `tool_call_delta`, `stage_beat`, `atmosphere_changed`, `backdrop_ready`, chronicle/table
 * background updates, and `turn_finished`) with 1-per-rAF coalescing, incremental delta
 * accumulation, leaf-store publishing (`theaterStreamStore`), and SPreset tool formatting.
 */
export function useTheaterEventStream({
  activeSessionIdRef,
  activeBranchKeyRef,
  sessionLoadSeqRef,
  activePresetRef,
  sendingRef,
  activeStreamTurnIdRef,
  isUserNearBottomRef,
  triggerPageFlip,
  setViewingPageIndex,
  setBeatIndex,
  setSparksPopoverOpen,
  setThinkingExpanded,
  setStreamingTurn,
  setSpresetPhase,
  setLiveAtmosphere,
  setActiveSession,
  setPersonaAnalyzerRunning,
  onPersonaAnalyzerStatusChange,
  onUniversalStatusStateChange,
  showNotice,
}: UseTheaterEventStreamParams): void {
  const onUniversalStatusStateChangeRef = useRef(onUniversalStatusStateChange);
  onUniversalStatusStateChangeRef.current = onUniversalStatusStateChange;
  const showNoticeRef = useRef(showNotice);
  showNoticeRef.current = showNotice;

  useEffect(() => {
    let unlistenFn: (() => void) | null = null;
    let unlistenUniversalFn: (() => void) | null = null;
    let disposed = false;
    let lastUniversalEventKey = "";
    let lastUniversalEventAt = 0;
    let accDisplayText = "";
    let accThinkingText = "";
    let announcedLiveBeatTurnId: string | null = null;
    let pendingProsePayload: {
      sessionId: string | null;
      turnId?: string;
      speakerId?: string;
      displayText: string;
      thinkingText: string | null;
    } | null = null;
    let proseRafId: number | null = null;
    let toolFormatInFlight = false;
    let toolStreamResetPending = true;
    let latestToolPayload: {
      sessionId: string | null;
      turnId?: string;
      speakerId?: string;
      calls: Array<Record<string, unknown>>;
      rawText: string;
      thinkingText: string | null;
      existingProse: string;
      continued: boolean;
    } | null = null;

    // Independent FIFO notice queue so simultaneous background events (e.g. chronicle_archived +
    // cg_ready + error toasts) never overwrite each other in single-slot overlay notice state.
    const NOTICE_PACING_MS = 3900;
    const NOTICE_ERROR_PACING_MS = 6600;
    const isErrorLikeNotice = (msg: string): boolean =>
      /失败|异常|未完成|跳过|错误|中止/.test(msg);
    let noticeQueue: string[] = [];
    let noticeDrainTimer: number | null = null;
    let noticeActive = false;
    let lastShownNotice = "";
    let noticeQueueSessionId: string | null = activeSessionIdRef.current;

    const clearNoticeQueue = () => {
      if (noticeDrainTimer !== null) {
        window.clearTimeout(noticeDrainTimer);
        noticeDrainTimer = null;
      }
      noticeQueue = [];
      noticeActive = false;
      lastShownNotice = "";
    };

    const drainNextNotice = () => {
      noticeDrainTimer = null;
      if (disposed || noticeQueueSessionId !== activeSessionIdRef.current) {
        clearNoticeQueue();
        return;
      }
      const nextMsg = noticeQueue.shift();
      if (!nextMsg) {
        noticeActive = false;
        lastShownNotice = "";
        return;
      }
      noticeActive = true;
      lastShownNotice = nextMsg;
      showNoticeRef.current(nextMsg);
      const pacingMs = isErrorLikeNotice(nextMsg)
        ? NOTICE_ERROR_PACING_MS
        : NOTICE_PACING_MS;
      noticeDrainTimer = window.setTimeout(drainNextNotice, pacingMs);
    };

    const enqueueNotice = (msg: string, targetSid?: string | null) => {
      if (disposed) return;
      const trimmed = msg.trim();
      if (!trimmed) return;
      const currentSid = activeSessionIdRef.current;
      if (targetSid && targetSid !== currentSid) return;
      if (noticeQueueSessionId !== currentSid) {
        clearNoticeQueue();
        noticeQueueSessionId = currentSid;
      }
      if (!noticeActive) {
        noticeActive = true;
        lastShownNotice = trimmed;
        showNoticeRef.current(trimmed);
        const pacingMs = isErrorLikeNotice(trimmed)
          ? NOTICE_ERROR_PACING_MS
          : NOTICE_PACING_MS;
        noticeDrainTimer = window.setTimeout(drainNextNotice, pacingMs);
        return;
      }
      if (lastShownNotice === trimmed || noticeQueue.includes(trimmed)) {
        return;
      }
      noticeQueue.push(trimmed);
    };

    // 120ms leading-window coalescing + single-flight dedup + bounded single delayed retry on
    // failure so bursty post-turn background events trigger 1 `getSession` instead of 4x parallel
    // RPCs while preserving attached notices (`chronicle_archived`, `cg_ready`, etc.) across
    // transient failures and strictly cancelling stale work on session/branch switch or unmount.
    let lastAppliedByStreamSession: TheaterSession | null = null;
    const resolveActiveBranchKey = (currentSid: string | null): string | null => {
      if (activeBranchKeyRef) {
        return activeBranchKeyRef.current ?? null;
      }
      if (!currentSid) return null;
      const storeSession = theaterSessionStore.getState().activeSession;
      if (storeSession && storeSession.id === currentSid) {
        return storeSession.activeLeafId ?? null;
      }
      return null;
    };

    const refreshController = createTheaterBackgroundRefreshController<TheaterSession>({
      getContext: () => {
        const currentSid = activeSessionIdRef.current;
        return {
          sessionId: currentSid,
          branchKey: resolveActiveBranchKey(currentSid),
          loadSeq: sessionLoadSeqRef?.current,
        };
      },
      fetchSession: (targetSid) => theaterApi.getSession(targetSid),
      applySession: (fresh) => {
        lastAppliedByStreamSession = fresh;
        setActiveSession(fresh);
      },
      enqueueNotice,
      coalesceMs: THEATER_REFRESH_COALESCE_MS,
      retryDelayMs: THEATER_REFRESH_RETRY_DELAY_MS,
      manualRetryNotice: THEATER_REFRESH_MANUAL_RETRY_NOTICE,
    });

    let lastObservedStoreSid: string | null =
      theaterSessionStore.getState().activeSession?.id ?? activeSessionIdRef.current;
    let lastObservedStoreLeafId: string | null =
      theaterSessionStore.getState().activeSession?.activeLeafId ?? null;
    let lastObservedStoreUpdatedAt: string | null =
      theaterSessionStore.getState().activeSession?.updatedAt ?? null;

    const unlistenSessionStore = theaterSessionStore.subscribe(() => {
      if (disposed) return;
      const storeSession = theaterSessionStore.getState().activeSession;
      const nextSid = storeSession?.id ?? activeSessionIdRef.current;
      const nextLeafId = storeSession?.activeLeafId ?? null;
      const nextUpdatedAt = storeSession?.updatedAt ?? null;
      const sessionOrBranchChanged =
        nextSid !== lastObservedStoreSid || nextLeafId !== lastObservedStoreLeafId;

      lastObservedStoreSid = nextSid;
      lastObservedStoreLeafId = nextLeafId;

      const contextChanged = refreshController.syncContext();
      if (sessionOrBranchChanged) {
        clearNoticeQueue();
        noticeQueueSessionId = activeSessionIdRef.current;
      }
      if (
        !contextChanged &&
        storeSession &&
        storeSession !== lastAppliedByStreamSession &&
        nextUpdatedAt !== lastObservedStoreUpdatedAt
      ) {
        refreshController.notifyManualRefreshSucceeded();
      }
      lastObservedStoreUpdatedAt = nextUpdatedAt;
    });

    const refreshSessionGuarded = (targetSid: string, noticeMsg?: string) => {
      refreshController.requestRefresh(targetSid, noticeMsg);
    };

    const cancelPendingProseRaf = () => {
      if (proseRafId !== null) {
        cancelAnimationFrame(proseRafId);
        proseRafId = null;
      }
      pendingProsePayload = null;
      latestToolPayload = null;
    };

    const flushPendingProseDelta = () => {
      proseRafId = null;
      const queued = pendingProsePayload;
      pendingProsePayload = null;
      if (!queued || !sendingRef.current) return;
      if (queued.sessionId && queued.sessionId !== activeSessionIdRef.current) return;

      // Publish high-frequency streaming frames ONLY to the external leaf store (0 TheaterWindow re-renders!).
      theaterStreamStore.updateProse({
        sessionId: queued.sessionId ?? activeSessionIdRef.current,
        turnId: queued.turnId,
        speakerId: queued.speakerId,
        displayText: queued.displayText,
        thinkingText: queued.thinkingText,
      });

      // Notify `TheaterWindow` ONCE when the first prose or thinking characters arrive so it flips
      // from `isWaitingFirstStreamBeat` to `isLiveStreamingTurn` without re-rendering on subsequent frames.
      const resolvedTurnId = queued.turnId ?? activeStreamTurnIdRef.current ?? "streaming_turn";
      const hasFirstStreamContent =
        queued.displayText.length > 0 || (queued.thinkingText?.length ?? 0) > 0;
      if (hasFirstStreamContent && announcedLiveBeatTurnId !== resolvedTurnId) {
        announcedLiveBeatTurnId = resolvedTurnId;
        const placeholderBeat: TheaterStageBeat = {
          schemaId: "elaina.stage_beat.v1",
          sequence: 1,
          surface: "theater",
          speakerId: queued.speakerId ?? "旁白",
          displayText: queued.displayText,
          speechText: "",
          speechLanguage: "zh",
          emotion: "gentle",
          motion: "none",
          pauseAfterMs: 0,
          camera: "focus_speaker",
          finalBeat: false,
        };
        setStreamingTurn((prev) => ({
          id: resolvedTurnId,
          role: "stage",
          beats: [placeholderBeat],
          suggestedActions: prev?.suggestedActions ?? [],
          thinkingText: queued.thinkingText ?? prev?.thinkingText ?? null,
          createdAt: prev?.createdAt ?? new Date().toISOString(),
        }));
      }
    };

    const drainToolFormatQueue = () => {
      if (toolFormatInFlight || disposed || !sendingRef.current) return;
      const job = latestToolPayload;
      if (!job) return;
      latestToolPayload = null;
      const preset = activePresetRef.current;
      if (!preset?.spreset || !isSPresetOutputActive(preset)) return;
      const shouldReset = toolStreamResetPending;
      toolStreamResetPending = false;
      toolFormatInFlight = true;
      void theaterPresetRuntimeHost
        .formatOutput({
          spreset: preset.spreset,
          calls: job.calls,
          buffer: job.rawText,
          final: false,
          resetState: shouldReset,
        })
        .then((formatted) => {
          if (disposed || !sendingRef.current) return;
          if (job.sessionId && job.sessionId !== activeSessionIdRef.current) return;
          if (
            activeStreamTurnIdRef.current &&
            job.turnId &&
            job.turnId !== activeStreamTurnIdRef.current
          ) {
            return;
          }
          const split = extractTheaterThinkingBlocks(formatted.output || "", { isStreaming: true });
          const combinedProse =
            job.continued && job.existingProse
              ? split.prose
                ? `${job.existingProse}\n\n${split.prose}`
                : job.existingProse
              : split.prose;
          const extThinking = job.thinkingText?.trim() ?? "";
          const inlineThinking = split.thinkingText?.trim() ?? "";
          const extNorm = extThinking.replace(/\r\n?/g, "\n");
          const inlineNorm = inlineThinking.replace(/\r\n?/g, "\n");
          const combinedThinking = !extThinking
            ? inlineThinking || null
            : !inlineThinking
              ? extThinking
              : extNorm === inlineNorm || extNorm.includes(inlineNorm)
                ? extThinking
                : inlineNorm.includes(extNorm)
                  ? inlineThinking
                  : `${extThinking}\n\n${inlineThinking}`;
          accDisplayText = combinedProse;
          accThinkingText = combinedThinking ?? "";
          pendingProsePayload = {
            sessionId: job.sessionId,
            turnId: job.turnId,
            speakerId: job.speakerId,
            displayText: combinedProse,
            thinkingText: combinedThinking,
          };
          if (proseRafId === null) {
            proseRafId = requestAnimationFrame(flushPendingProseDelta);
          }
        })
        .catch(() => {})
        .finally(() => {
          toolFormatInFlight = false;
          if (!disposed && sendingRef.current && latestToolPayload) {
            drainToolFormatQueue();
          }
        });
    };

    const handleUniversalStateUpdated = (rawPayload: unknown) => {
      if (disposed) return;
      let p: Record<string, unknown> | null = null;
      if (typeof rawPayload === "string") {
        try {
          const parsed = JSON.parse(rawPayload);
          if (parsed && typeof parsed === "object") {
            p = parsed as Record<string, unknown>;
          }
        } catch {
          return;
        }
      } else if (rawPayload && typeof rawPayload === "object") {
        p = rawPayload as Record<string, unknown>;
      }
      if (!p || typeof p.sessionId !== "string") return;
      const sessionId = p.sessionId;
      const status = typeof p.status === "string" ? p.status : "";
      if (!status) return;
      const nodeId = typeof p.nodeId === "string" ? p.nodeId : "";
      const errMsg = typeof p.error === "string" && p.error.trim() ? p.error.trim() : "";
      // Deduplicate identical payloads arriving back-to-back over both `object-event`
      // and `theater-universal-state-updated` from the Tauri event forwarder.
      const dedupeKey = `${sessionId}|${status}|${nodeId}|${errMsg}`;
      const now = Date.now();
      if (dedupeKey === lastUniversalEventKey && now - lastUniversalEventAt < 300) {
        return;
      }
      lastUniversalEventKey = dedupeKey;
      lastUniversalEventAt = now;

      const isCurrent = sessionId === activeSessionIdRef.current;
      if (!isCurrent) return;
      if (status === "running") {
        onUniversalStatusStateChangeRef.current?.(true);
      } else if (status === "done") {
        onUniversalStatusStateChangeRef.current?.(false);
        refreshSessionGuarded(sessionId);
      } else if (status === "error") {
        onUniversalStatusStateChangeRef.current?.(false);
        refreshSessionGuarded(sessionId);
        enqueueNotice(`通用状态栏后台推演未完成：${errMsg || "未知错误"}`, sessionId);
      }
    };

    void safeListen<unknown>("theater-universal-state-updated", (event) => {
      handleUniversalStateUpdated(event.payload);
    })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlistenUniversalFn = fn;
        }
      })
      .catch(() => {});

    void listenObjectEvents((parsed) => {
      if (parsed.source !== "runtime.theater") return;
      const p = parsed.payload as any;
      if (!p) return;
      if (p.event === "colab_comfy_status" && p.status) {
        if (typeof window !== "undefined") {
          window.dispatchEvent(
            new CustomEvent("elaina:theater-colab-status", { detail: p.status }),
          );
        }
        return;
      }
      // Track background persona analyzer completion across ALL sessions so switching away
      // mid-run never leaves `personaAnalyzerRunning` permanently stuck `true`.
      if (
        (p.event === "persona_analyzer_updated" || p.event === "theater-persona-analyzer-updated") &&
        typeof p.sessionId === "string"
      ) {
        const status = typeof p.status === "string" ? p.status : "";
        const isCurrent = p.sessionId === activeSessionIdRef.current;
        if (status === "running") {
          onPersonaAnalyzerStatusChange?.(p.sessionId, true);
          if (isCurrent && !onPersonaAnalyzerStatusChange) setPersonaAnalyzerRunning?.(true);
        } else if (status === "done" || status === "completed") {
          onPersonaAnalyzerStatusChange?.(p.sessionId, false);
          if (isCurrent) {
            if (!onPersonaAnalyzerStatusChange) setPersonaAnalyzerRunning?.(false);
            refreshSessionGuarded(p.sessionId);
          }
        } else if (status === "cancelled") {
          onPersonaAnalyzerStatusChange?.(p.sessionId, false);
          if (isCurrent) {
            if (!onPersonaAnalyzerStatusChange) setPersonaAnalyzerRunning?.(false);
            refreshSessionGuarded(p.sessionId);
            const cancelMsg =
              typeof p.error === "string" && p.error.trim()
                ? p.error.trim()
                : typeof p.message === "string" && p.message.trim()
                  ? p.message.trim()
                  : "已中止动态人设分析";
            enqueueNotice(cancelMsg, p.sessionId);
          }
        } else if (status === "error") {
          onPersonaAnalyzerStatusChange?.(p.sessionId, false);
          if (isCurrent) {
            if (!onPersonaAnalyzerStatusChange) setPersonaAnalyzerRunning?.(false);
            const rawErr = typeof p.error === "string" && p.error.trim() ? p.error.trim() : "";
            const errMsg = rawErr ? formatPersonaAnalyzerError(rawErr).message : "未知错误";
            enqueueNotice(`动态人设后台分析未完成：${errMsg}`, p.sessionId);
          }
        }
        return;
      }
      if (
        (p.event === "universal_state_updated" || p.event === "theater-universal-state-updated") &&
        typeof p.sessionId === "string"
      ) {
        handleUniversalStateUpdated(p);
        return;
      }
      if (p.sessionId !== activeSessionIdRef.current) return;

      if (p.event === "turn_started" && sendingRef.current) {
        cancelPendingProseRaf();
        toolStreamResetPending = true;
        const turnId = typeof p.turnId === "string" && p.turnId ? p.turnId : "streaming_turn";
        const eventSid = typeof p.sessionId === "string" ? p.sessionId : activeSessionIdRef.current;
        activeStreamTurnIdRef.current = turnId;
        if (p.continued) {
          const snap = theaterStreamStore.getSnapshot(eventSid);
          accDisplayText = snap.displayText;
          accThinkingText = snap.thinkingText;
          announcedLiveBeatTurnId =
            accDisplayText.length > 0 || accThinkingText.length > 0 ? turnId : null;
        } else {
          accDisplayText = "";
          accThinkingText = "";
          announcedLiveBeatTurnId = null;
        }
        theaterStreamStore.start({
          sessionId: eventSid,
          turnId,
          continued: Boolean(p.continued),
        });
        if (!p.continued) {
          setViewingPageIndex(null);
        }
        setBeatIndex(0);
        setSparksPopoverOpen(false);
        setThinkingExpanded(null);
        isUserNearBottomRef.current = true;
        if (p.continued) {
          triggerPageFlip("leaf", false);
        } else {
          triggerPageFlip("chapter", true);
        }
        setStreamingTurn((prev) => ({
          id: turnId,
          role: "stage",
          beats: p.continued ? (prev?.beats ?? []) : [],
          suggestedActions: [],
          thinkingText: p.continued ? (prev?.thinkingText ?? null) : null,
          createdAt: new Date().toISOString(),
        }));
      } else if (
        p.event === "prose_delta" &&
        sendingRef.current &&
        (p.incremental === true ||
          typeof p.deltaText === "string" ||
          typeof p.thinkingDelta === "string" ||
          typeof p.displayText === "string" ||
          typeof p.thinkingText === "string")
      ) {
        if (
          activeStreamTurnIdRef.current &&
          typeof p.turnId === "string" &&
          p.turnId &&
          p.turnId !== activeStreamTurnIdRef.current
        ) {
          return;
        }
        if (p.incremental === true) {
          if (typeof p.deltaText === "string" && p.deltaText.length > 0) {
            accDisplayText += p.deltaText;
          }
          if (typeof p.thinkingDelta === "string" && p.thinkingDelta.length > 0) {
            accThinkingText += p.thinkingDelta;
          }
        } else {
          if (typeof p.displayText === "string") {
            accDisplayText = p.displayText;
          }
          if (typeof p.thinkingText === "string") {
            accThinkingText = p.thinkingText;
          }
        }
        pendingProsePayload = {
          sessionId: typeof p.sessionId === "string" ? p.sessionId : activeSessionIdRef.current,
          turnId: typeof p.turnId === "string" ? p.turnId : undefined,
          speakerId: typeof p.speakerId === "string" ? p.speakerId : undefined,
          displayText: accDisplayText,
          thinkingText: accThinkingText || null,
        };
        if (proseRafId === null) {
          proseRafId = requestAnimationFrame(flushPendingProseDelta);
        }
      } else if (p.event === "tool_call_delta" && sendingRef.current && Array.isArray(p.calls)) {
        if (
          activeStreamTurnIdRef.current &&
          typeof p.turnId === "string" &&
          p.turnId &&
          p.turnId !== activeStreamTurnIdRef.current
        ) {
          return;
        }
        if (isSPresetOutputActive(activePresetRef.current)) {
          setSpresetPhase("streaming_tool");
          latestToolPayload = {
            sessionId: typeof p.sessionId === "string" ? p.sessionId : activeSessionIdRef.current,
            turnId: typeof p.turnId === "string" ? p.turnId : undefined,
            speakerId: typeof p.speakerId === "string" ? p.speakerId : undefined,
            calls: p.calls as Array<Record<string, unknown>>,
            rawText: typeof p.rawText === "string" ? p.rawText : "",
            thinkingText: typeof p.thinkingText === "string" ? p.thinkingText : null,
            existingProse: typeof p.existingProse === "string" ? p.existingProse : "",
            continued: Boolean(p.continued),
          };
          drainToolFormatQueue();
        }
      } else if (p.event === "stage_beat" && sendingRef.current && p.beat) {
        if (
          activeStreamTurnIdRef.current &&
          typeof p.turnId === "string" &&
          p.turnId &&
          p.turnId !== activeStreamTurnIdRef.current
        ) {
          return;
        }
        const incomingBeat = p.beat as TheaterStageBeat;
        const turnId = typeof p.turnId === "string" && p.turnId ? p.turnId : "streaming_turn";
        const eventSid = typeof p.sessionId === "string" ? p.sessionId : activeSessionIdRef.current;
        theaterStreamStore.upsertBeat(turnId, incomingBeat, eventSid);
        announcedLiveBeatTurnId = turnId;
        setStreamingTurn((prev) => {
          const base: TheaterTurn = prev ?? {
            id: turnId,
            role: "stage",
            beats: [],
            suggestedActions: [],
            createdAt: new Date().toISOString(),
          };
          const existingIdx = base.beats.findIndex((b) => b.sequence === incomingBeat.sequence);
          if (existingIdx >= 0) {
            const nextBeats = [...base.beats];
            nextBeats[existingIdx] = incomingBeat;
            return { ...base, beats: nextBeats };
          }
          return {
            ...base,
            beats: [...base.beats, incomingBeat],
          };
        });
      } else if (p.event === "atmosphere_changed") {
        setLiveAtmosphere({
          lighting: p.lighting ?? null,
          bgmMood: p.bgmMood ?? null,
          weather: (p.weather as TheaterWeatherKind) ?? "none",
        });
        setActiveSession((prev) =>
          prev
            ? {
                ...prev,
                currentSceneTag: p.sceneTag ?? prev.currentSceneTag,
                currentLighting: p.lighting ?? prev.currentLighting,
                currentBgmMood: p.bgmMood ?? prev.currentBgmMood,
              }
            : prev,
        );
      } else if (p.event === "backdrop_ready" && p.backgroundPath) {
        setActiveSession((prev) =>
          prev
            ? {
                ...prev,
                currentSceneTag: p.sceneTag ?? prev.currentSceneTag,
                currentLighting: p.lighting ?? prev.currentLighting,
                currentBackgroundPath: p.backgroundPath,
              }
            : prev,
        );
      } else if (p.event === "cg_ready" && typeof p.sessionId === "string") {
        if (activeSessionIdRef.current === p.sessionId) {
          refreshSessionGuarded(p.sessionId, "后台已自动绘就本幕插画并镶入书页");
        }
      } else if (p.event === "inline_cg_updated" && typeof p.sessionId === "string") {
        if (activeSessionIdRef.current === p.sessionId) {
          refreshSessionGuarded(p.sessionId);
        }
      } else if (p.event === "cg_error" && typeof p.sessionId === "string") {
        if (activeSessionIdRef.current === p.sessionId) {
          const errMsg = typeof p.error === "string" && p.error.trim() ? p.error.trim() : "未知原因";
          enqueueNotice(`后台自动绘插画跳过：${errMsg}`, p.sessionId);
        }
      } else if (p.event === "chronicle_archived" && typeof p.sessionId === "string") {
        if (activeSessionIdRef.current === p.sessionId) {
          const title =
            typeof (p.entry as { title?: string } | undefined)?.title === "string"
              ? (p.entry as { title: string }).title
              : "新卷宗小结";
          refreshSessionGuarded(p.sessionId, `后台已自动归档「${title}」并隐藏旧幕原文`);
        }
      } else if (p.event === "chronicle_consolidated" && typeof p.sessionId === "string") {
        if (activeSessionIdRef.current === p.sessionId) {
          refreshSessionGuarded(p.sessionId, "后台已自动将多份小结归并为阶段大总结");
        }
      } else if (p.event === "memory_tables_updated" && typeof p.sessionId === "string") {
        if (activeSessionIdRef.current === p.sessionId) {
          refreshSessionGuarded(p.sessionId);
        }
      } else if (p.event === "turn_finished" && sendingRef.current) {
        if (
          activeStreamTurnIdRef.current &&
          typeof p.turnId === "string" &&
          p.turnId &&
          p.turnId !== activeStreamTurnIdRef.current
        ) {
          return;
        }
        if (pendingProsePayload) {
          if (proseRafId !== null) {
            cancelAnimationFrame(proseRafId);
            proseRafId = null;
          }
          flushPendingProseDelta();
        }
        if (Array.isArray(p.suggestedActions)) {
          const eventSid = typeof p.sessionId === "string" ? p.sessionId : activeSessionIdRef.current;
          theaterStreamStore.setSuggestedActions(p.suggestedActions, eventSid);
        }
        setStreamingTurn((prev) =>
          prev
            ? {
                ...prev,
                suggestedActions: Array.isArray(p.suggestedActions)
                  ? p.suggestedActions
                  : prev.suggestedActions,
              }
            : prev,
        );
      }
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlistenFn = fn;
      }
    });

    return () => {
      disposed = true;
      unlistenSessionStore();
      refreshController.dispose();
      clearNoticeQueue();
      cancelPendingProseRaf();
      unlistenFn?.();
      unlistenUniversalFn?.();
    };
  }, [triggerPageFlip]);
}
