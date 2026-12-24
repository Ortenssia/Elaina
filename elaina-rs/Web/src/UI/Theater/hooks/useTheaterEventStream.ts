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

export interface UseTheaterEventStreamParams {
  activeSessionIdRef: React.MutableRefObject<string | null>;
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
  showNotice: (msg: string) => void;
}

/**
 * Subscribes to incremental `runtime.theater` object events (`turn_started`, `prose_delta`,
 * `tool_call_delta`, `stage_beat`, `atmosphere_changed`, `backdrop_ready`, chronicle/table
 * background updates, and `turn_finished`) with 1-per-rAF coalescing and SPreset tool formatting.
 */
export function useTheaterEventStream({
  activeSessionIdRef,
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
  showNotice,
}: UseTheaterEventStreamParams): void {
  useEffect(() => {
    let unlistenFn: (() => void) | null = null;
    let disposed = false;
    let pendingProsePayload: {
      turnId?: string;
      speakerId?: string;
      displayText: string;
      thinkingText: string | null;
    } | null = null;
    let proseRafId: number | null = null;
    let toolFormatInFlight = false;
    let toolStreamResetPending = true;
    let latestToolPayload: {
      turnId?: string;
      speakerId?: string;
      calls: Array<Record<string, unknown>>;
      rawText: string;
      thinkingText: string | null;
      existingProse: string;
      continued: boolean;
    } | null = null;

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
      const liveBeat: TheaterStageBeat | null = queued.displayText
        ? {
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
          }
        : null;
      setStreamingTurn((prev) => ({
        id: queued.turnId ?? prev?.id ?? "streaming_turn",
        role: "stage",
        beats: liveBeat ? [liveBeat] : (prev?.beats ?? []),
        suggestedActions: prev?.suggestedActions ?? [],
        thinkingText: queued.thinkingText ?? prev?.thinkingText ?? null,
        createdAt: prev?.createdAt ?? new Date().toISOString(),
      }));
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
          pendingProsePayload = {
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
      if (!p || p.sessionId !== activeSessionIdRef.current) return;

      if (p.event === "turn_started" && sendingRef.current) {
        cancelPendingProseRaf();
        toolStreamResetPending = true;
        if (typeof p.turnId === "string" && p.turnId) {
          activeStreamTurnIdRef.current = p.turnId;
        }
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
          id: p.turnId ?? "streaming_turn",
          role: "stage",
          beats: p.continued ? (prev?.beats ?? []) : [],
          suggestedActions: [],
          thinkingText: p.continued ? (prev?.thinkingText ?? null) : null,
          createdAt: new Date().toISOString(),
        }));
      } else if (
        p.event === "prose_delta" &&
        sendingRef.current &&
        (typeof p.displayText === "string" || typeof p.thinkingText === "string")
      ) {
        if (
          activeStreamTurnIdRef.current &&
          typeof p.turnId === "string" &&
          p.turnId &&
          p.turnId !== activeStreamTurnIdRef.current
        ) {
          return;
        }
        pendingProsePayload = {
          turnId: typeof p.turnId === "string" ? p.turnId : undefined,
          speakerId: typeof p.speakerId === "string" ? p.speakerId : undefined,
          displayText: typeof p.displayText === "string" ? p.displayText : "",
          thinkingText: typeof p.thinkingText === "string" ? p.thinkingText : null,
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
        setStreamingTurn((prev) => {
          const base: TheaterTurn = prev ?? {
            id: p.turnId ?? "streaming_turn",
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
      } else if (p.event === "chronicle_archived" && typeof p.sessionId === "string") {
        if (activeSessionIdRef.current === p.sessionId) {
          const targetSid = p.sessionId;
          void theaterApi
            .getSession(targetSid)
            .then((fresh) => {
              if (activeSessionIdRef.current !== targetSid) return;
              setActiveSession(fresh);
              const title =
                typeof (p.entry as { title?: string } | undefined)?.title === "string"
                  ? (p.entry as { title: string }).title
                  : "新卷宗小结";
              showNotice(`后台已自动归档「${title}」并隐藏旧幕原文`);
            })
            .catch(() => {});
        }
      } else if (p.event === "chronicle_consolidated" && typeof p.sessionId === "string") {
        if (activeSessionIdRef.current === p.sessionId) {
          const targetSid = p.sessionId;
          void theaterApi
            .getSession(targetSid)
            .then((fresh) => {
              if (activeSessionIdRef.current !== targetSid) return;
              setActiveSession(fresh);
              showNotice("后台已自动将多份小结归并为阶段大总结");
            })
            .catch(() => {});
        }
      } else if (p.event === "memory_tables_updated" && typeof p.sessionId === "string") {
        if (activeSessionIdRef.current === p.sessionId) {
          const targetSid = p.sessionId;
          void theaterApi
            .getSession(targetSid)
            .then((fresh) => {
              if (activeSessionIdRef.current !== targetSid) return;
              setActiveSession(fresh);
            })
            .catch(() => {});
        }
      } else if (
        (p.event === "persona_analyzer_updated" || p.event === "theater-persona-analyzer-updated") &&
        typeof p.sessionId === "string"
      ) {
        if (activeSessionIdRef.current === p.sessionId) {
          const status = typeof p.status === "string" ? p.status : "";
          if (status === "running") {
            setPersonaAnalyzerRunning?.(true);
          } else if (status === "done") {
            setPersonaAnalyzerRunning?.(false);
            const targetSid = p.sessionId;
            void theaterApi
              .getSession(targetSid)
              .then((fresh) => {
                if (activeSessionIdRef.current !== targetSid) return;
                setActiveSession(fresh);
              })
              .catch(() => {});
          } else if (status === "error") {
            setPersonaAnalyzerRunning?.(false);
            const errMsg = typeof p.error === "string" && p.error.trim() ? p.error.trim() : "未知错误";
            showNotice(`动态人设后台分析未完成：${errMsg}`);
          }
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
