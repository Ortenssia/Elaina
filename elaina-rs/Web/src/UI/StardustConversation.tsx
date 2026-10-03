import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  commandBus,
  type ConversationBeat,
  type ConversationSessionState,
} from "../Service/commandBus";
import {
  listenObjectEvents,
  matchStardustBeatEvent,
} from "../Service/eventBus";
import {
  isObjectOperationTerminal,
  objectEventMessage,
  objectOperationId,
  objectEventStatus,
} from "../Service/objectEvents";
import { localizedMotionLabel } from "../Service/motionLabels";
import {
  canonicalStardustAlternatives,
  DEFAULT_STARDUST_SESSION_ID,
} from "../Service/conversationSession";
import { claimStardustAudioSurface } from "../Service/audioSurfaceLease";
import ConversationSettings from "./ConversationSettings";

const TURN_TERMINAL_TIMEOUT_MS = 90_000;

const emotionLabels: Record<string, string> = {
  Angry: "生气",
  Happy: "愉快",
  Normal: "平静",
  Proud: "得意",
  Sulking: "闹别扭",
  Teasing: "揶揄",
};

const localizedEmotion = (emotion: string) =>
  emotionLabels[emotion.trim()] ?? "";

const sceneString = (scene: Record<string, unknown>, key: string) =>
  typeof scene[key] === "string" ? String(scene[key]).trim() : "";

const sceneNumber = (scene: Record<string, unknown>, key: string) =>
  typeof scene[key] === "number" ? Number(scene[key]) : null;

const sceneStrings = (scene: Record<string, unknown>, key: string) =>
  Array.isArray(scene[key])
    ? (scene[key] as unknown[]).filter((value): value is string => typeof value === "string")
    : [];

interface StardustBeatGroupProps {
  beats: ConversationBeat[];
  characterName: string;
  live?: boolean;
}

const StardustBeatGroup = ({ beats, characterName, live = false }: StardustBeatGroupProps) => (
  <div className="space-y-4" aria-live={live ? "polite" : undefined}>
    {beats.map((beat) => {
      const narration = beat.narrationZh.trim();
      const speech = beat.speechZh.trim();
      const motion = localizedMotionLabel(beat.motion);
      const emotion = localizedEmotion(beat.emotion);
      return (
        <section key={beat.sequence} className="space-y-3" data-conversation-beat-sequence={beat.sequence}>
          {narration && (
            <div
              data-conversation-channel="narration"
              className="relative mx-auto my-3 max-w-[92%] rounded-2xl border border-violet-300/15 bg-gradient-to-r from-violet-950/25 via-violet-900/20 to-violet-950/25 px-6 py-3.5 text-center font-serif text-[13px] italic leading-7 text-violet-100/75 shadow-[inset_0_1px_2px_rgba(255,255,255,0.04)] backdrop-blur-sm"
            >
              <div className="mb-1 select-none text-[10px] tracking-[0.25em] text-violet-300/40">✦ 场景记述 ✦</div>
              {narration}
            </div>
          )}
          {speech && (
            <div className="flex items-start gap-3.5 my-3" data-conversation-channel="speech">
              <div className="mt-1 flex h-8 w-8 shrink-0 items-center justify-center rounded-2xl border border-violet-300/30 bg-gradient-to-br from-violet-600/30 to-fuchsia-600/20 text-xs font-bold text-violet-100 shadow-[0_0_12px_rgba(168,85,247,0.3)] select-none">
                ✦
              </div>
              <div className="min-w-0 max-w-[85%]">
                <div className="mb-1 text-[10px] font-semibold tracking-[0.14em] text-violet-300/70">
                  {characterName}
                </div>
                <div className="rounded-2xl rounded-tl-sm border border-violet-300/20 bg-gradient-to-br from-violet-950/45 via-[#180f2b]/80 to-[#120a22]/90 px-4 py-3 font-serif text-sm leading-7 text-zinc-100 shadow-[0_8px_24px_rgba(0,0,0,0.25),0_0_12px_rgba(124,58,237,0.1)]">
                  {speech}
                </div>
              </div>
            </div>
          )}
          {(motion || emotion) && (
            <div className="flex flex-wrap gap-2 pl-11" data-conversation-channel="performance">
              {motion && (
                <span className="flex items-center gap-1 rounded-full border border-amber-300/20 bg-amber-400/10 px-3 py-1 text-[10px] font-medium text-amber-200/80 shadow-[0_0_8px_rgba(248,216,122,0.12)]">
                  <span>✦</span> 动作 · {motion}
                </span>
              )}
              {emotion && (
                <span className="flex items-center gap-1 rounded-full border border-rose-300/20 bg-rose-400/10 px-3 py-1 text-[10px] font-medium text-rose-200/80 shadow-[0_0_8px_rgba(244,63,94,0.12)]">
                  <span>♥</span> 情绪 · {emotion}
                </span>
              )}
            </div>
          )}
        </section>
      );
    })}
  </div>
);

const TravelerInputCard = ({ text }: { text: string }) => (
  <section
    data-conversation-channel="traveler-input"
    className="relative rounded-2xl border border-violet-300/15 border-l-4 border-l-amber-300/60 bg-gradient-to-r from-white/[0.04] via-white/[0.02] to-transparent px-5 py-3.5 shadow-sm backdrop-blur-sm"
  >
    <div className="mb-1.5 flex items-center gap-1.5 text-[10px] font-semibold tracking-[0.14em] text-amber-200/70">
      <span>🧭</span> 旅行者输入
    </div>
    <div className="whitespace-pre-wrap break-words font-serif text-sm leading-7 text-zinc-100">
      {text}
    </div>
  </section>
);

interface StardustConversationProps {
  sessionId?: string;
  onBusyChange?: (busy: boolean) => void;
}

export default function StardustConversation({
  sessionId = DEFAULT_STARDUST_SESSION_ID,
  onBusyChange,
}: StardustConversationProps) {
  const audioLeaseRef = useRef<ReturnType<typeof claimStardustAudioSurface> | null>(null);
  const sessionIdRef = useRef(sessionId);
  const sessionGenerationRef = useRef(0);
  sessionIdRef.current = sessionId;
  const [session, setSession] = useState<ConversationSessionState | null>(null);
  const [input, setInput] = useState("");
  const [pendingUserInput, setPendingUserInput] = useState("");
  const [liveBeats, setLiveBeats] = useState<ConversationBeat[]>([]);
  const [loading, setLoading] = useState(true);
  const [sending, setSending] = useState(false);
  const [cancelling, setCancelling] = useState(false);
  const [listenerReady, setListenerReady] = useState(false);
  const [error, setError] = useState("");
  const [voiceEnabled, setVoiceEnabled] = useState(false);
  const [stardustConfigReady, setStardustConfigReady] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const activeTurnRef = useRef<string | null>(null);
  const audioTurnRef = useRef<string | null>(null);
  const activeSpeechRef = useRef<{ speechId: string; turnId: string } | null>(null);
  const speechExpectedRef = useRef<boolean | null>(null);
  const voiceEnabledRef = useRef(voiceEnabled);
  const listenerReadyRef = useRef(false);
  const settlingTurnRef = useRef<string | null>(null);
  const cancellingTurnRef = useRef<string | null>(null);
  const terminalWatchdogRef = useRef<number | null>(null);
  const mountedRef = useRef(true);
  const timelineRef = useRef<HTMLDivElement | null>(null);
  const busy = sending || cancelling;

  useEffect(() => {
    let active = true;
    void commandBus.getRuntimeConfig()
      .then((config) => {
        if (!active) return;
        setVoiceEnabled(config.stardust.voiceEnabled);
        setStardustConfigReady(true);
      })
      .catch((reason) => {
        if (!active) return;
        setError(`篇章配置读取失败：${String(reason)}`);
        setStardustConfigReady(false);
      });
    return () => { active = false; };
  }, []);

  useEffect(() => {
    if (!voiceEnabled) {
      audioLeaseRef.current?.release();
      audioLeaseRef.current = null;
      return;
    }
    const lease = claimStardustAudioSurface();
    audioLeaseRef.current = lease;
    const stopOnLeaseLoss = lease.subscribe((owned) => {
      if (owned) return;
      const activeSpeech = activeSpeechRef.current;
      if (activeSpeech) {
        void commandBus.cancelSpeech(activeSpeech.speechId, activeSpeech.turnId);
      }
      activeSpeechRef.current = null;
    });
    const releaseOnPageHide = () => lease.release();
    window.addEventListener("pagehide", releaseOnPageHide);
    return () => {
      window.removeEventListener("pagehide", releaseOnPageHide);
      stopOnLeaseLoss();
      lease.release();
      if (audioLeaseRef.current === lease) audioLeaseRef.current = null;
    };
  }, [voiceEnabled]);

  useEffect(() => {
    voiceEnabledRef.current = voiceEnabled;
    if (voiceEnabled) return;
    const activeSpeech = activeSpeechRef.current;
    audioLeaseRef.current?.clearTurn(activeSpeech?.turnId ?? audioTurnRef.current ?? undefined);
    if (activeSpeech) {
      void commandBus.cancelSpeech(activeSpeech.speechId, activeSpeech.turnId);
    }
  }, [voiceEnabled]);

  useEffect(() => {
    onBusyChange?.(busy);
  }, [busy, onBusyChange]);

  useEffect(() => () => {
    onBusyChange?.(false);
  }, [onBusyChange]);

  const refreshSession = useCallback(async (
    expectedGeneration: number = sessionGenerationRef.current,
  ) => {
    const requestedSessionId = sessionId;
    const next = await commandBus.getConversationSession(requestedSessionId);
    if (
      mountedRef.current
      && sessionGenerationRef.current === expectedGeneration
      && sessionIdRef.current === requestedSessionId
    ) {
      setSession(next);
    }
    return next;
  }, [sessionId]);

  useEffect(() => {
    const generation = sessionGenerationRef.current + 1;
    sessionGenerationRef.current = generation;
    mountedRef.current = true;
    setSending(false);
    setCancelling(false);
    setPendingUserInput("");
    setLiveBeats([]);
    setLoading(true);
    setError("");
    void refreshSession(generation)
      .catch((reason) => {
        if (
          mountedRef.current
          && sessionGenerationRef.current === generation
          && sessionIdRef.current === sessionId
        ) {
          setError(`无法读取演绎篇章：${String(reason)}`);
        }
      })
      .finally(() => {
        if (
          mountedRef.current
          && sessionGenerationRef.current === generation
          && sessionIdRef.current === sessionId
        ) {
          setLoading(false);
        }
      });
    return () => {
      if (sessionGenerationRef.current === generation) {
        sessionGenerationRef.current += 1;
      }
      mountedRef.current = false;
      const activeTurn = activeTurnRef.current;
      const audioTurn = audioTurnRef.current;
      activeTurnRef.current = null;
      audioTurnRef.current = null;
      speechExpectedRef.current = null;
      settlingTurnRef.current = null;
      cancellingTurnRef.current = null;
      if (activeTurn) {
        void commandBus.interruptConversation(sessionId, {
          kind: "turn_timeout",
          turn_id: activeTurn,
          requested_at: new Date().toISOString(),
        });
      }
      audioLeaseRef.current?.clearTurn(activeTurn ?? audioTurn ?? undefined);
      const activeSpeech = activeSpeechRef.current;
      activeSpeechRef.current = null;
      if (activeSpeech) {
        void commandBus.cancelSpeech(activeSpeech.speechId, activeSpeech.turnId);
      }
      if (terminalWatchdogRef.current !== null) {
        window.clearTimeout(terminalWatchdogRef.current);
        terminalWatchdogRef.current = null;
      }
      if (sessionIdRef.current !== sessionId) onBusyChange?.(false);
    };
  }, [onBusyChange, refreshSession, sessionId]);

  const settleTurn = useCallback(async (turnId: string, failure?: string) => {
    if (activeTurnRef.current !== turnId || settlingTurnRef.current === turnId) return;
    const generation = sessionGenerationRef.current;
    const settlingSessionId = sessionIdRef.current;
    settlingTurnRef.current = turnId;
    if (terminalWatchdogRef.current !== null) {
      window.clearTimeout(terminalWatchdogRef.current);
      terminalWatchdogRef.current = null;
    }
    if (failure) {
      audioLeaseRef.current?.clearTurn(turnId);
      if (audioTurnRef.current === turnId) audioTurnRef.current = null;
      const activeSpeech = activeSpeechRef.current;
      if (activeSpeech?.turnId === turnId) {
        activeSpeechRef.current = null;
        void commandBus.cancelSpeech(activeSpeech.speechId, activeSpeech.turnId);
      }
    }
    if (failure && mountedRef.current) setError(failure);
    try {
      await refreshSession(generation);
    } catch (reason) {
      if (
        mountedRef.current
        && sessionGenerationRef.current === generation
        && sessionIdRef.current === settlingSessionId
      ) {
        setError(`演绎记录刷新失败：${String(reason)}`);
      }
    } finally {
      if (
        !mountedRef.current
        || sessionGenerationRef.current !== generation
        || sessionIdRef.current !== settlingSessionId
      ) {
        return;
      }
      if (activeTurnRef.current === turnId) activeTurnRef.current = null;
      settlingTurnRef.current = null;
      if (cancellingTurnRef.current === turnId) cancellingTurnRef.current = null;
      if (mountedRef.current) {
        setSending(false);
        setCancelling(false);
        setPendingUserInput("");
        setLiveBeats([]);
      }
    }
  }, [refreshSession]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    listenerReadyRef.current = false;
    setListenerReady(false);
    void listenObjectEvents((event) => {
      if (event.payload?.owner !== "stardust" || event.payload?.subsystem !== "conversation") return;
      const turnId = activeTurnRef.current;
      const audioTurnId = audioTurnRef.current;
      if (!turnId && !audioTurnId) return;

      if (
        turnId
        && event.source === "engine.stardust.conversation"
        && event.status === "delta"
        && event.correlation_id === turnId
        && event.payload?.domain === "dialogue"
        && event.payload?.event === "conversation_output_finalized"
        && event.payload?.surface_mode === "stardust"
        && event.payload?.session_id === sessionId
        && typeof event.payload?.has_speech === "boolean"
      ) {
        speechExpectedRef.current = event.payload.has_speech;
        if (!event.payload.has_speech && audioTurnRef.current === turnId) {
          audioLeaseRef.current?.clearTurn(turnId);
          audioTurnRef.current = null;
        }
      }

      if (
        audioTurnId
        && event.source === "engine.multimodal"
        && event.status === "started"
        && event.payload?.capability_id === "capability.speech_synthesis"
        && event.payload?.surface_mode === "stardust"
        && event.payload?.session_id === sessionId
        && event.payload?.turn_id === audioTurnId
        && event.payload?.standalone === false
        && typeof event.correlation_id === "string"
        && event.correlation_id.trim() === event.correlation_id
        && event.correlation_id.length > 0
      ) {
        const speechId = objectOperationId(event);
        if (audioLeaseRef.current?.isOwner() !== true) {
          void commandBus.cancelSpeech(speechId, audioTurnId);
          return;
        }
        activeSpeechRef.current = { speechId, turnId: audioTurnId };
        if (!voiceEnabledRef.current) {
          void commandBus.cancelSpeech(speechId, audioTurnId);
        }
      }

      const beat = turnId
        ? matchStardustBeatEvent(event, { sessionId, turnId })
        : null;
      if (beat) {
        setLiveBeats((current) => {
          const next = current.filter((candidate) => candidate.sequence !== beat.sequence);
          next.push(beat);
          return next.sort((left, right) => left.sequence - right.sequence);
        });
      }

      if (
        audioTurnId
        && event.source === "engine.multimodal"
        && event.payload?.capability_id === "capability.speech_synthesis"
        && event.payload?.surface_mode === "stardust"
        && event.payload?.session_id === sessionId
        && event.payload?.turn_id === audioTurnId
        && event.payload?.standalone === false
        && activeSpeechRef.current?.speechId === objectOperationId(event)
        && isObjectOperationTerminal(event)
      ) {
        const speechTerminalStatus = objectEventStatus(event);
        activeSpeechRef.current = null;
        if (speechTerminalStatus === "failed" || speechTerminalStatus === "cancelled") {
          audioLeaseRef.current?.clearTurn(audioTurnId);
          if (speechTerminalStatus === "failed" && mountedRef.current) {
            setError(objectEventMessage(event) || "语音合成失败，文字已保留");
          }
        }
        audioTurnRef.current = null;
        speechExpectedRef.current = null;
      }

      if (
        turnId
        &&
        event.source === "engine.stardust.conversation"
        && event.correlation_id === turnId
        && event.payload?.surface_mode === "stardust"
        && event.payload?.session_id === sessionId
        && isObjectOperationTerminal(event)
      ) {
        const terminalStatus = objectEventStatus(event);
        const failure = terminalStatus === "finished"
          ? undefined
          : objectEventMessage(event) || "本轮演绎未能完成";
        if (terminalStatus !== "finished") {
          audioLeaseRef.current?.clearTurn(turnId);
          audioTurnRef.current = null;
        } else if (speechExpectedRef.current !== true) {
          audioTurnRef.current = null;
        }
        void settleTurn(turnId, failure);
      }
    }).then((cleanup) => {
      if (disposed) cleanup();
      else {
        unlisten = cleanup;
        listenerReadyRef.current = true;
        if (mountedRef.current) setListenerReady(true);
      }
    }).catch((reason) => {
      if (disposed || !mountedRef.current) return;
      setError(`演绎事件连接失败：${String(reason)}`);
    });
    return () => {
      disposed = true;
      listenerReadyRef.current = false;
      if (mountedRef.current) setListenerReady(false);
      unlisten?.();
    };
  }, [sessionId, settleTurn]);

  const canonicalTurns = useMemo(
    () => canonicalStardustAlternatives(session),
    [session],
  );

  useEffect(() => {
    const element = timelineRef.current;
    if (!element) return;
    element.scrollTop = element.scrollHeight;
  }, [canonicalTurns.length, liveBeats]);

  const characterName = useMemo(() => {
    if (!session) return "伊蕾娜";
    return session.importedCards.find(
      (card) => card.id === session.activeCharacterId && card.reviewed,
    )?.name || "伊蕾娜";
  }, [session]);

  const submit = useCallback(() => {
    const text = input.trim();
    if (!text || sending || !listenerReadyRef.current || !stardustConfigReady) return;
    const audioLease = audioLeaseRef.current;
    if (voiceEnabledRef.current && !audioLease?.isOwner()) {
      setError("演绎语音所有权尚未就绪，请稍后重试。");
      return;
    }
    setInput("");
    setPendingUserInput(text);
    setLiveBeats([]);
    setSending(true);
    setCancelling(false);
    setError("");
    speechExpectedRef.current = null;
    const previousSpeech = activeSpeechRef.current;
    activeSpeechRef.current = null;
    if (previousSpeech) {
      void commandBus.cancelSpeech(previousSpeech.speechId, previousSpeech.turnId);
    }
    cancellingTurnRef.current = null;
    onBusyChange?.(true);

    let handle: ReturnType<typeof commandBus.startDialogueTextTracked>;
    try {
      handle = commandBus.startDialogueTextTracked(text, {
        sessionId,
        turnContext: {
          origin: "direct",
          conversation: {
            sessionId,
          },
        },
      }, (turnId) => {
        if (voiceEnabledRef.current && !audioLease?.authorizeTurn(sessionId, turnId)) {
          throw new Error("Stardust audio surface authorization was lost before dispatch");
        }
      });
    } catch (reason) {
      setInput(text);
      setPendingUserInput("");
      setSending(false);
      setCancelling(false);
      setError(`演绎请求未发送：${String(reason)}`);
      onBusyChange?.(false);
      return;
    }
    activeTurnRef.current = handle.correlationId;
    audioTurnRef.current = handle.correlationId;
    terminalWatchdogRef.current = window.setTimeout(() => {
      terminalWatchdogRef.current = null;
      if (activeTurnRef.current !== handle.correlationId) return;
      cancellingTurnRef.current = handle.correlationId;
      if (mountedRef.current) {
        setCancelling(true);
        setError("");
      }
      void commandBus.interruptConversation(sessionId, {
        kind: "turn_timeout",
        turn_id: handle.correlationId,
        requested_at: new Date().toISOString(),
      }).catch((reason) => {
        if (activeTurnRef.current === handle.correlationId && mountedRef.current) {
          setError(`超时回合中止请求失败，仍在等待后端终态：${String(reason)}`);
        }
      });
    }, TURN_TERMINAL_TIMEOUT_MS);
    void handle.completion.catch((reason) => {
      void settleTurn(handle.correlationId, `演绎请求失败：${String(reason)}`);
    });
  }, [input, onBusyChange, stardustConfigReady, sending, sessionId, settleTurn]);

  const scene = session?.scene ?? {};
  const location = sceneString(scene, "location");
  const timeLabel = sceneString(scene, "timeLabel");
  const tension = sceneNumber(scene, "tension");
  const openThreads = sceneStrings(scene, "openThreads");

  return (
    <div className="grid h-full min-h-0 grid-cols-1 overflow-hidden bg-[radial-gradient(circle_at_top_left,rgba(124,58,237,0.13),transparent_36%),#08050f] lg:grid-cols-[minmax(0,1fr)_260px]">
      <section className="flex min-h-0 min-w-0 flex-col border-r border-white/5">
        <div className="flex items-center justify-between gap-4 border-b border-violet-300/15 bg-gradient-to-r from-[#120824]/90 via-[#180d2e]/80 to-[#120824]/90 px-5 py-3 backdrop-blur-md">
          <div className="flex min-w-0 items-center gap-2.5">
            <div className="flex h-7 w-7 items-center justify-center rounded-lg border border-violet-300/25 bg-violet-600/25 text-xs text-violet-200 shadow-[0_0_8px_rgba(124,58,237,0.3)]">
              ☽
            </div>
            <div className="min-w-0">
              <div className="truncate font-serif text-sm font-bold tracking-wide text-transparent bg-clip-text bg-gradient-to-r from-violet-100 via-[#fff8dc] to-violet-200">
                {characterName} · 演绎篇章
              </div>
              <div className="mt-0.5 text-[10px] tracking-[0.12em] text-violet-300/50">
                旁白、台词与动作保持独立 · {voiceEnabled ? "语音已开启 ✦" : "语音已关闭"}
              </div>
            </div>
          </div>
          <div className="flex shrink-0 gap-2">
            <button
              type="button"
              disabled={sending}
              onClick={() => setSettingsOpen((open) => !open)}
              className={`rounded-xl border px-3 py-1.5 text-[11px] font-medium transition-all ${
                settingsOpen
                  ? "border-violet-300/40 bg-violet-600/30 text-white shadow-[0_0_10px_rgba(168,85,247,0.3)]"
                  : "border-violet-300/20 bg-violet-950/40 text-violet-200 hover:bg-violet-800/30 hover:border-violet-300/35 hover:shadow-[0_0_8px_rgba(196,168,245,0.2)]"
              } disabled:opacity-40`}
            >
              ⚙ 篇章设置
            </button>
            <button
              type="button"
              disabled={loading || sending}
              onClick={() => {
                setLoading(true);
                void refreshSession()
                  .catch((reason) => setError(`刷新失败：${String(reason)}`))
                  .finally(() => setLoading(false));
              }}
              className="rounded-xl border border-white/10 bg-black/20 px-3 py-1.5 text-[11px] font-medium text-zinc-300 transition-all hover:bg-white/10 hover:text-white disabled:opacity-40"
            >
              ↻ 刷新篇章
            </button>
          </div>
        </div>

        {settingsOpen ? (
          <ConversationSettings
            sessionId={sessionId}
            session={session}
            onSessionChange={setSession}
            onConfigChange={(config) => setVoiceEnabled(config.voiceEnabled)}
            onClose={() => setSettingsOpen(false)}
          />
        ) : null}

        <details
          data-conversation-mobile-scene
          className="group border-b border-white/5 bg-black/15 lg:hidden"
        >
          <summary className="flex cursor-pointer list-none items-center justify-between gap-3 px-4 py-3 text-xs text-violet-100/70 [&::-webkit-details-marker]:hidden">
            <span className="font-semibold tracking-[0.12em]">当前场景</span>
            <span className="min-w-0 truncate text-right text-zinc-500">
              {location || "尚未确定"}
              <span className="ml-2 inline-block transition-transform group-open:rotate-180">⌄</span>
            </span>
          </summary>
          <div className="max-h-[42vh] overflow-y-auto px-4 pb-4">
            <SceneDetails
              location={location}
              timeLabel={timeLabel}
              tension={tension}
              openThreads={openThreads}
              activeBranchId={session?.activeBranchId}
              selectedTurnCount={canonicalTurns.length}
              alternativeCount={session?.alternatives.length ?? 0}
            />
          </div>
        </details>

        <div ref={timelineRef} className="min-h-0 flex-1 overflow-y-auto px-5 py-6">
          {loading ? (
            <div className="py-20 text-center text-sm tracking-[0.18em] text-violet-200/45 animate-pulse">
              正在展开篇章…
            </div>
          ) : canonicalTurns.length === 0 && !pendingUserInput ? (
            <div className="mx-auto mt-16 max-w-lg rounded-3xl border border-violet-300/10 bg-violet-950/15 px-8 py-10 text-center">
              <div className="text-3xl">✦</div>
              <h4 className="mt-4 font-serif text-lg font-semibold text-violet-100">新的旅程尚未落笔</h4>
              <p className="mt-3 text-xs leading-6 text-zinc-500">
                在下方写下你的言行。场景旁白会留在篇章中，角色真正说出口的话才会进入语音与桌面气泡。
              </p>
            </div>
          ) : (
            <div className="mx-auto max-w-3xl space-y-7">
              {canonicalTurns.map((turn) => (
                <article key={turn.id} className="space-y-4" data-conversation-turn-id={turn.turnId}>
                  <TravelerInputCard text={turn.userInput} />
                  <StardustBeatGroup beats={turn.beats} characterName={characterName} />
                </article>
              ))}
              {pendingUserInput && (
                <article className="space-y-4" data-conversation-turn-id={activeTurnRef.current ?? "pending"}>
                  <TravelerInputCard text={pendingUserInput} />
                  {liveBeats.length > 0 ? (
                    <StardustBeatGroup beats={liveBeats} characterName={characterName} live />
                  ) : (
                    <div className="pl-11 text-xs tracking-[0.15em] text-violet-300/45 animate-pulse">
                      {cancelling ? "正在安全中止超时回合…" : `${characterName} 正在回应…`}
                    </div>
                  )}
                </article>
              )}
            </div>
          )}
        </div>

        <div className="border-t border-white/8 bg-[#0d0814]/95 p-4 backdrop-blur-xl">
          {error && (
            <div className="mb-3 rounded-xl border border-rose-400/20 bg-rose-950/25 px-3 py-2 text-xs text-rose-200">
              {error}
            </div>
          )}
          <div className="flex flex-col items-stretch gap-3 sm:flex-row sm:items-end">
            <textarea
              rows={2}
              value={input}
              disabled={sending || !listenerReady || !stardustConfigReady}
              onChange={(event) => setInput(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter" && !event.shiftKey) {
                  event.preventDefault();
                  submit();
                }
              }}
              placeholder={listenerReady && stardustConfigReady ? "写下你在这段旅程中的言行…" : "正在连接演绎篇章…"}
              className="min-h-[58px] min-w-0 w-full flex-1 resize-none rounded-2xl border border-violet-300/15 bg-black/35 px-4 py-3 font-serif text-sm leading-6 text-zinc-100 outline-none transition focus:border-violet-300/35 focus:ring-2 focus:ring-violet-500/15 disabled:opacity-50"
            />
            <button
              type="button"
              disabled={sending || !listenerReady || !stardustConfigReady || !input.trim()}
              onClick={submit}
              className="h-[58px] w-full rounded-2xl bg-gradient-to-br from-violet-600 to-fuchsia-700 px-6 text-sm font-bold text-white shadow-[0_8px_24px_rgba(124,58,237,0.28)] transition hover:brightness-110 disabled:cursor-not-allowed disabled:opacity-40 sm:w-auto"
            >
              {cancelling ? "取消中" : sending ? "编织中" : "续写"}
            </button>
          </div>
          <div className="mt-2 text-[10px] text-zinc-600">Enter 发送 · Shift + Enter 换行</div>
        </div>
      </section>

      <aside className="hidden min-h-0 overflow-y-auto bg-black/20 p-4 lg:block">
        <div className="text-[11px] font-bold tracking-[0.16em] text-violet-200/70">当前场景</div>
        <SceneDetails
          location={location}
          timeLabel={timeLabel}
          tension={tension}
          openThreads={openThreads}
          activeBranchId={session?.activeBranchId}
          selectedTurnCount={canonicalTurns.length}
          alternativeCount={session?.alternatives.length ?? 0}
        />
      </aside>
    </div>
  );
}

const SceneRow = ({ label, value }: { label: string; value: string }) => (
  <div className="flex items-start justify-between gap-3 border-b border-violet-300/10 py-2 first:pt-0 last:border-0 last:pb-0">
    <span className="shrink-0 font-medium text-zinc-500">{label}</span>
    <span className="text-right font-serif leading-5 text-zinc-200">{value}</span>
  </div>
);

interface SceneDetailsProps {
  location: string;
  timeLabel: string;
  tension: number | null;
  openThreads: string[];
  activeBranchId?: string;
  selectedTurnCount: number;
  alternativeCount: number;
}

const SceneDetails = ({
  location,
  timeLabel,
  tension,
  openThreads,
  activeBranchId,
  selectedTurnCount,
  alternativeCount,
}: SceneDetailsProps) => (
  <div data-conversation-scene-details className="space-y-4">
    <div className="space-y-1 rounded-2xl border border-violet-300/15 bg-gradient-to-br from-violet-950/30 to-black/30 p-4 text-xs shadow-sm backdrop-blur-sm">
      <SceneRow label="地点" value={location || "尚未确定"} />
      <SceneRow label="时间" value={timeLabel || "现在"} />
      <SceneRow label="张力" value={tension === null ? "—" : `${Math.max(0, Math.min(100, tension))} / 100`} />
    </div>

    <div>
      <div className="flex items-center gap-1.5 text-[11px] font-bold tracking-[0.16em] text-violet-200/80">
        <span>✦</span> 未完线索
      </div>
      <div className="mt-2.5 space-y-2">
        {openThreads.length > 0 ? openThreads.map((thread, index) => (
          <div key={`${thread}-${index}`} className="rounded-xl border border-violet-300/10 bg-violet-950/20 px-3.5 py-2.5 font-serif text-[11px] leading-relaxed text-zinc-300 shadow-sm">
            {thread}
          </div>
        )) : (
          <div className="rounded-xl border border-dashed border-violet-300/15 bg-violet-950/10 px-3 py-4 text-center text-[11px] text-zinc-500">
            暂无悬而未决的线索
          </div>
        )}
      </div>
    </div>

    <div className="rounded-2xl border border-violet-300/15 bg-gradient-to-br from-violet-950/35 to-black/25 p-3.5 text-[11px] leading-5 text-violet-200/60 shadow-sm">
      <div className="flex justify-between"><span>当前分支</span><span className="font-medium text-violet-100">{activeBranchId || "main"}</span></div>
      <div className="mt-1 flex justify-between"><span>已选回合</span><span className="font-medium text-violet-100">{selectedTurnCount}</span></div>
      <div className="mt-1 flex justify-between"><span>候选记录</span><span className="font-medium text-violet-100">{alternativeCount}</span></div>
    </div>
  </div>
);
