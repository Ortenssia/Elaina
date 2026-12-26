import { useEffect } from "react";
import { listenObjectEvents } from "../../../Service/eventBus";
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
import { theaterStreamStore } from "./theaterStreamStore";

export interface UseTheaterEventStreamParams {
  activeSessionIdRef: React.MutableRefObject<string | null>;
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
  showNotice,
}: UseTheaterEventStreamParams): void {
  useEffect(() => {
    let unlistenFn: (() => void) | null = null;
    let disposed = false;
    let accDisplayText = "";
    let accThinkingText = "";
    let announcedLiveBeatTurnId: string | null = null;
    let sessionRefreshSeq = 0;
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

    const refreshSessionGuarded = (
      targetSid: string,
      onApplied?: (fresh: TheaterSession) => void,
    ) => {
      const refreshSeq = ++sessionRefreshSeq;
      const loadSeqAtStart = sessionLoadSeqRef?.current;
      void theaterApi
        .getSession(targetSid)
        .then((fresh) => {
          if (disposed) return;
          if (refreshSeq !== sessionRefreshSeq) return;
          if (activeSessionIdRef.current !== targetSid) return;
          if (
            sessionLoadSeqRef &&
            loadSeqAtStart !== undefined &&
            sessionLoadSeqRef.current !== loadSeqAtStart
          ) {
            return;
          }
          setActiveSession(fresh);
          onApplied?.(fresh);
        })
        .catch(() => {});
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
          const split = extractTheaterThinkingBlocks(formatted.output || "");
          const combinedProse =
            job.continued && job.existingProse
              ? split.prose
                ? `${job.existingProse}\n\n${split.prose}`
                : job.existingProse
              : split.prose;
          const combinedThinking =
            [job.thinkingText?.trim(), split.thinkingText?.trim()]
              .filter((s): s is string => Boolean(s))
              .join("\n\n") || null;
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
        } else if (status === "done") {
          onPersonaAnalyzerStatusChange?.(p.sessionId, false);
          if (isCurrent) {
            if (!onPersonaAnalyzerStatusChange) setPersonaAnalyzerRunning?.(false);
            refreshSessionGuarded(p.sessionId);
          }
        } else if (status === "error") {
          onPersonaAnalyzerStatusChange?.(p.sessionId, false);
          if (isCurrent) {
            if (!onPersonaAnalyzerStatusChange) setPersonaAnalyzerRunning?.(false);
            const errMsg = typeof p.error === "string" && p.error.trim() ? p.error.trim() : "未知错误";
            showNotice(`动态人设后台分析未完成：${errMsg}`);
          }
        }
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
          refreshSessionGuarded(p.sessionId, () => {
            showNotice("后台已自动绘就本幕插画并镶入书页");
          });
        }
      } else if (p.event === "inline_cg_updated" && typeof p.sessionId === "string") {
        if (activeSessionIdRef.current === p.sessionId) {
          refreshSessionGuarded(p.sessionId);
        }
      } else if (p.event === "cg_error" && typeof p.sessionId === "string") {
        if (activeSessionIdRef.current === p.sessionId) {
          const errMsg = typeof p.error === "string" && p.error.trim() ? p.error.trim() : "未知原因";
          showNotice(`后台自动绘插画跳过：${errMsg}`);
        }
      } else if (p.event === "chronicle_archived" && typeof p.sessionId === "string") {
        if (activeSessionIdRef.current === p.sessionId) {
          const title =
            typeof (p.entry as { title?: string } | undefined)?.title === "string"
              ? (p.entry as { title: string }).title
              : "新卷宗小结";
          refreshSessionGuarded(p.sessionId, () => {
            showNotice(`后台已自动归档「${title}」并隐藏旧幕原文`);
          });
        }
      } else if (p.event === "chronicle_consolidated" && typeof p.sessionId === "string") {
        if (activeSessionIdRef.current === p.sessionId) {
          refreshSessionGuarded(p.sessionId, () => {
            showNotice("后台已自动将多份小结归并为阶段大总结");
          });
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
      cancelPendingProseRaf();
      unlistenFn?.();
    };
  }, [triggerPageFlip]);
}
