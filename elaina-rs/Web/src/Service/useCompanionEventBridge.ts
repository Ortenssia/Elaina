import { useCallback, useEffect, useRef } from "react";
import { commandBus, type DialogueTextDraftOptions } from "./commandBus";
import { wireCompanionEventBus, type ObjectEventEnvelope } from "./eventBus";
import { applyObjectRuntimeEvent, createObjectRuntimeState } from "./objectRuntimeState";
import { objectOperationId } from "./objectEvents";
import {
  acceptsSpeechPlayback,
  acceptsSpeechPlaybackCompletion,
} from "./speechPlaybackIdentity";
import {
  createIncrementalSpeechBatchState,
  createOrderedSpeechSegmentState,
  enqueueOrderedSpeechSegment,
  incrementalSpeechVisibleStatus,
  transitionIncrementalSpeechBatch,
  type IncrementalSpeechBatchState,
  type OrderedSpeechSegmentState,
} from "./speechPlaybackLifecycle";
import { replyDisplaySnapshotForTurn } from "./dialogueDisplayLanguage";
import { acceptsVoiceTextOutcome, voiceTextOutcomeNotice } from "./voiceTextOutcome";
import type { TtsServiceStatus } from "./tts";
import type { CompanionAudioPlaybackCallbacks } from "./useCompanionAudio";
import type { AudioStopReason } from "./audio";
import type { WaitingSpeechControl } from "./waitingSpeech";
import {
  isProactiveDialogueGenerationCurrent,
  isProactiveRoastFollowUp,
  takeProactiveVisionFollowUpGeneration,
  TIMED_ROAST_TURN_CONTEXT,
  visionFollowUpPrompt,
} from "./proactiveVisionRouting";
import {
  readAudioSurfaceOwner,
  readRoleplayAudioGrant,
  subscribeAudioSurfaceOwner,
  subscribeRoleplayAudioGrant,
} from "./audioSurfaceLease";
import {
  takeRoleplayAudioSegment,
  type RoleplayAudioSegment,
} from "./roleplayAudioEvents";

interface CompanionDialogueStreamController {
  appendJa: (text: string) => void;
  appendZh: (text: string) => void;
  appendEn: (text: string) => void;
  beginStream: (mood?: string, operationId?: string) => void;
  clearIdleTimer: () => void;
  clearTurnIdentity: () => void;
  finish: (speak?: boolean) => { hasVoice: boolean; mood: string; speech: string };
  markFinalized: () => void;
  replaceText: (zh: string, ja: string, en?: string) => void;
  scheduleIdleFinish: (finish: () => void, durationMs?: number) => void;
  setAction: (action: string) => void;
  setMood: (mood: string) => void;
  startReveal: (operationId: string) => void;
  updateRevealPacing: (operationId: string, currentTime: number, duration: number) => void;
  revealFullText: () => void;
  getCurrentTurnId: () => string | null;
}

interface CompanionAudioController {
  claimExpectedSpeech: (speechId: string) => number | null;
  currentPlaybackIntent: (surface?: "companion" | "roleplay") => number;
  isPlaybackIntentCurrent: (intentEpoch: number) => boolean;
  playWav: (wavPath: string, callbacks?: CompanionAudioPlaybackCallbacks) => void;
  stopAudio: (
    reason?: AudioStopReason,
    surface?: "companion" | "roleplay" | "all",
  ) => number;
  transitionSpeechPlayback: (event: "reveal_started") => void;
}

interface CompanionBubbleController {
  clearBubbleTimer: () => void;
  scheduleBubbleHide: (durationMs?: number, fallbackText?: string) => void;
  showUserBubble: (text: string, durationMs?: number) => void;
}

interface VoiceTextOverride {
  text: string;
  mood?: string;
}

interface IncrementalPlaybackTracker {
  speechId: string;
  intentEpoch: number;
  turnId?: string;
  completed: boolean;
  playbackFailureReported: boolean;
  batch: IncrementalSpeechBatchState;
  ordered: OrderedSpeechSegmentState<{
    wavPath: string;
    turnId?: string;
    pauseAfterMs: number;
  }>;
}

interface RoleplayPlaybackTracker {
  grantToken: string;
  sessionId: string;
  turnId: string;
  speechId: string;
  ordered: OrderedSpeechSegmentState<RoleplayAudioSegment>;
  playedEventIds: Set<string>;
}

interface ActiveAsrOperation {
  operationId: string;
  sessionId: string;
}

const isCanonicalRouteId = (value: unknown): value is string => (
  typeof value === "string"
  && value === value.trim()
  && /^[A-Za-z0-9._:-]{1,128}$/.test(value)
);

interface CompanionEventBridgeOptions {
  waitingSpeech?: WaitingSpeechControl;
  sessionId: string;
  audio: CompanionAudioController;
  bubbles: CompanionBubbleController;
  dialogueStream: CompanionDialogueStreamController;
  finishDialogueTurn: (speak?: boolean, voiceOverride?: VoiceTextOverride) => void;
  scheduleDialogueIdleFinish: (durationMs?: number, revealOnly?: boolean) => void;
  setCharacterState: (intimacy?: number | null, mood?: string | null) => void;
  setCurrentMood: (mood: string) => void;
  setSubmissionLocked: (disabled: boolean) => void;
  setMascotMood: (mood: string) => void;
  setMascotMotionGroup: (motionGroup: string) => void;
  setMediaBusy: (busy: boolean) => void;
  setStatusText: (statusText: string) => void;
  showSystemNotice: (text: string, durationMs?: number) => void;
  statusText: string;
  setTtsServices?: (services: TtsServiceStatus[]) => void;
  reserveSubmissionLock: (token: string) => boolean;
  releaseSubmissionLock: (token: string) => void;
  submitUserPrompt?: (
    text: string,
    options?: DialogueTextDraftOptions,
    presentation?: {
      handoffLockToken?: string;
      initialMood?: string;
      showUserBubble?: boolean;
    },
  ) => Promise<boolean> | boolean | void;
  addCapabilityBubble?: (capabilityId: string, label: string, emoji: string, operationId: string) => void;
  dismissCapabilityBubble?: (capabilityId: string, operationId: string, phase: "finished" | "failed" | "cancelled") => void;
  clearAllCapabilityBubbles?: () => void;
  onSkinChanged?: (path: string, isPreview: boolean) => void;
  onSkinCacheRefreshed?: (path: string) => void;
  onCharacterChanged?: (id: string) => void;
  roleplaySurfaceOpen: boolean;
  roleplaySurfaceResolved: boolean;
  voiceEnabled: boolean;
}

const VOICE_OUTCOME_WATCHDOG_MS = 15000;

export const useCompanionEventBridge = ({
  waitingSpeech,
  sessionId,
  audio,
  bubbles,
  dialogueStream,
  finishDialogueTurn,
  scheduleDialogueIdleFinish,
  setCharacterState,
  setCurrentMood,
  setSubmissionLocked,
  setMascotMood,
  setMascotMotionGroup,
  setMediaBusy,
  setStatusText,
  showSystemNotice,
  statusText,
  setTtsServices,
  reserveSubmissionLock,
  releaseSubmissionLock,
  submitUserPrompt,
  addCapabilityBubble,
  dismissCapabilityBubble,
  clearAllCapabilityBubbles,
  onSkinChanged,
  onSkinCacheRefreshed,
  onCharacterChanged,
  roleplaySurfaceOpen,
  roleplaySurfaceResolved,
  voiceEnabled,
}: CompanionEventBridgeOptions) => {
  const waitingSpeechRef = useRef(waitingSpeech);
  waitingSpeechRef.current = waitingSpeech;
  const objectRuntimeStateRef = useRef(createObjectRuntimeState());
  const sessionIdRef = useRef(sessionId);
  const sessionTransitioningRef = useRef(false);
  if (sessionIdRef.current !== sessionId) sessionTransitioningRef.current = true;
  const statusTextRef = useRef(statusText);
  const pendingVoiceFinishTimerRef = useRef<number | null>(null);
  const awaitingVoiceTextRef = useRef(false);
  const streamOpenRef = useRef(false);
  const latestVoiceTextRef = useRef<VoiceTextOverride | null>(null);
  const activeSpeechOperationIdRef = useRef<string | null>(null);
  const activeSpeechIntentEpochRef = useRef<number | null>(null);
  const latestOriginRef = useRef<string>("unknown");
  const voiceOutcomeConsumedRef = useRef<boolean>(false);
  const voiceEnabledRef = useRef(voiceEnabled);
  const finishDialogueTurnRef = useRef(finishDialogueTurn);
  const scheduleDialogueIdleFinishRef = useRef(scheduleDialogueIdleFinish);
  const reserveSubmissionLockRef = useRef(reserveSubmissionLock);
  const releaseSubmissionLockRef = useRef(releaseSubmissionLock);
  const submitUserPromptRef = useRef(submitUserPrompt);
  const activeAsrRef = useRef<ActiveAsrOperation | null>(null);
  finishDialogueTurnRef.current = finishDialogueTurn;
  scheduleDialogueIdleFinishRef.current = scheduleDialogueIdleFinish;
  reserveSubmissionLockRef.current = reserveSubmissionLock;
  releaseSubmissionLockRef.current = releaseSubmissionLock;
  submitUserPromptRef.current = submitUserPrompt;
  const companionOwnsAudioRef = useRef(readAudioSurfaceOwner() === "companion");
  const roleplayPlaybackRef = useRef<RoleplayPlaybackTracker | null>(null);
  const roleplaySurfaceOpenRef = useRef(roleplaySurfaceOpen);
  const roleplaySurfaceResolvedRef = useRef(roleplaySurfaceResolved);
  const roleplaySurfaceOpenedAtRef = useRef(roleplaySurfaceOpen ? Date.now() : 0);
  const previousRoleplaySurfaceResolved = roleplaySurfaceResolvedRef.current;
  if (roleplaySurfaceOpenRef.current !== roleplaySurfaceOpen) {
    roleplaySurfaceOpenRef.current = roleplaySurfaceOpen;
    roleplaySurfaceOpenedAtRef.current = roleplaySurfaceOpen
      ? (previousRoleplaySurfaceResolved ? Date.now() : 0)
      : 0;
  }
  roleplaySurfaceResolvedRef.current = roleplaySurfaceResolved;
  // Incremental TTS segment tracking — segments arrive asynchronously via
  // tts_segment_synthesized events and are played sequentially through the
  // existing audio.playWav() queue.
  const incrementalRef = useRef<IncrementalPlaybackTracker | null>(null);
  // Speech and stream-finished events come from different actors and may arrive in either order.
  const speechOwnedTurnRef = useRef<string | null>(null);
  const finishedStreamTurnRef = useRef<string | null>(null);

  useEffect(() => {
    statusTextRef.current = statusText;
  }, [statusText]);

  useEffect(() => subscribeAudioSurfaceOwner((owner) => {
    const ownsAudio = owner === "companion";
    if (companionOwnsAudioRef.current === ownsAudio) return;
    companionOwnsAudioRef.current = ownsAudio;
    if (ownsAudio) {
      const roleplay = roleplayPlaybackRef.current;
      roleplayPlaybackRef.current = null;
      if (roleplay) void commandBus.cancelSpeech(roleplay.speechId, roleplay.turnId);
      audio.stopAudio("window_change", "roleplay");
      return;
    }
    const activeSpeechId = activeSpeechOperationIdRef.current;
    if (activeSpeechId) {
      void commandBus.cancelSpeech(
        activeSpeechId,
        dialogueStream.getCurrentTurnId() ?? undefined,
      );
    }
    activeSpeechOperationIdRef.current = null;
    activeSpeechIntentEpochRef.current = null;
    incrementalRef.current = null;
    audio.stopAudio("window_change");
    dialogueStream.revealFullText();
    setStatusText("ready");
  }), [audio, dialogueStream, setStatusText]);

  useEffect(() => subscribeRoleplayAudioGrant((grant) => {
    const active = roleplayPlaybackRef.current;
    if (!active) return;
    if (
      grant?.token === active.grantToken
      && grant.sessionId === active.sessionId
      && grant.turnId === active.turnId
    ) {
      return;
    }
    roleplayPlaybackRef.current = null;
    void commandBus.cancelSpeech(active.speechId, active.turnId);
    audio.stopAudio("window_change", "roleplay");
  }), [audio]);

  useEffect(() => {
    if (!roleplaySurfaceResolved || roleplaySurfaceOpen) return;
    const active = roleplayPlaybackRef.current;
    roleplayPlaybackRef.current = null;
    if (active) void commandBus.cancelSpeech(active.speechId, active.turnId);
    audio.stopAudio("window_change", "roleplay");
  }, [audio, roleplaySurfaceOpen, roleplaySurfaceResolved]);

  const clearPendingVoiceFinish = () => {
    if (pendingVoiceFinishTimerRef.current) {
      clearTimeout(pendingVoiceFinishTimerRef.current);
      pendingVoiceFinishTimerRef.current = null;
    }
  };

  const resetVoiceTextGate = () => {
    clearPendingVoiceFinish();
    awaitingVoiceTextRef.current = false;
    streamOpenRef.current = false;
    latestVoiceTextRef.current = null;
    activeSpeechOperationIdRef.current = null;
    activeSpeechIntentEpochRef.current = null;
    voiceOutcomeConsumedRef.current = false;
    latestOriginRef.current = "unknown";
    incrementalRef.current = null;
    speechOwnedTurnRef.current = null;
    finishedStreamTurnRef.current = null;
  };

  const retireCompanionSpeech = useCallback((
    reason: AudioStopReason = "speech_cancelled",
  ) => {
    waitingSpeechRef.current?.cancel();
    clearPendingVoiceFinish();
    const speechId = activeSpeechOperationIdRef.current;
    const turnId = dialogueStream.getCurrentTurnId() ?? undefined;
    if (speechId) void commandBus.cancelSpeech(speechId, turnId);
    activeSpeechOperationIdRef.current = null;
    activeSpeechIntentEpochRef.current = null;
    incrementalRef.current = null;
    awaitingVoiceTextRef.current = false;
    audio.stopAudio(reason, "companion");
    dialogueStream.revealFullText();
    setStatusText("ready");
  }, [audio, dialogueStream, setStatusText]);

  useEffect(() => {
    voiceEnabledRef.current = voiceEnabled;
    if (voiceEnabled) return;
    retireCompanionSpeech("voice_disabled");
  }, [retireCompanionSpeech, voiceEnabled]);

  useEffect(() => {
    if (sessionIdRef.current === sessionId) return;
    const previousTurnId = dialogueStream.getCurrentTurnId();
    const previousSpeechId = activeSpeechOperationIdRef.current;
    const previousAsr = activeAsrRef.current;
    activeAsrRef.current = null;
    if (previousAsr) {
      releaseSubmissionLockRef.current(previousAsr.operationId);
    }
    if (
      previousTurnId
      && objectRuntimeStateRef.current.activeDialogueOperationIds.has(previousTurnId)
    ) {
      void commandBus.interruptDialogue({
        kind: "turn_timeout",
        turn_id: previousTurnId,
        requested_at: new Date().toISOString(),
      });
    }
    if (previousSpeechId) {
      void commandBus.cancelSpeech(previousSpeechId, previousTurnId ?? undefined);
    }
    resetVoiceTextGate();
    dialogueStream.markFinalized();
    dialogueStream.clearIdleTimer();
    dialogueStream.revealFullText();
    dialogueStream.clearTurnIdentity();
    audio.stopAudio("window_change");
    setMediaBusy(false);
    setSubmissionLocked(false);
    setStatusText("ready");
    sessionIdRef.current = sessionId;
    objectRuntimeStateRef.current = createObjectRuntimeState();
    sessionTransitioningRef.current = false;
  }, [audio, dialogueStream, sessionId, setMediaBusy, setStatusText, setSubmissionLocked]);

  const finishPendingDialogueTurn = (voiceOverride?: VoiceTextOverride) => {
    resetVoiceTextGate();
    finishDialogueTurnRef.current(true, voiceOverride);
  };

  const completeIncrementalPlayback = (
    incremental: IncrementalPlaybackTracker,
    turnId?: string,
  ) => {
    if (
      incremental.completed ||
      !audio.isPlaybackIntentCurrent(incremental.intentEpoch) ||
      incrementalSpeechVisibleStatus(incremental.batch) !== "ready"
    ) {
      return;
    }

    const playbackTurnId = turnId ?? incremental.turnId;
    if (
      !acceptsSpeechPlaybackCompletion(
        incremental.speechId,
        playbackTurnId,
        activeSpeechOperationIdRef.current,
        dialogueStream.getCurrentTurnId(),
      )
    ) {
      return;
    }

    incremental.completed = true;
    if (activeSpeechOperationIdRef.current === incremental.speechId) {
      activeSpeechOperationIdRef.current = null;
      activeSpeechIntentEpochRef.current = null;
    }
    if (playbackTurnId) dialogueStream.revealFullText();
    setStatusText("ready");
    if (!playbackTurnId) bubbles.scheduleBubbleHide();
  };

  const submitProactiveTimedRoast = async (
    promptText: string,
    noticeText: string,
    visionContext?: string,
  ) => {
    try {
      const generation = takeProactiveVisionFollowUpGeneration();
      if (generation === null) return;
      const proactiveOs = await commandBus.getProactiveOs();
      if (
        proactiveOs.current_mode !== "companion"
        || !isProactiveDialogueGenerationCurrent(generation)
      ) return;
      showSystemNotice(noticeText, 2500);
      if (!submitUserPromptRef.current) return;
      await submitUserPromptRef.current(
        promptText,
        {
          sessionId: sessionIdRef.current,
          turnContext: TIMED_ROAST_TURN_CONTEXT,
          visionContext,
        },
        { initialMood: "Teasing", showUserBubble: false },
      );
    } catch (err) {
      console.warn("Proactive timed roast follow-up skipped:", err);
    }
  };

  const handleRoleplayAudioEvent = (event: ObjectEventEnvelope) => {
    const payload = event.payload ?? {};
    if (event.source !== "engine.multimodal" || payload.surface_mode !== "roleplay") {
      return false;
    }

    const sessionId = payload.session_id;
    const turnId = payload.turn_id;
    const speechId = event.correlation_id;
    const isSpeechLifecycle = payload.capability_id === "capability.speech_synthesis";
    if (event.status === "started" && isSpeechLifecycle) {
      const grant = readRoleplayAudioGrant();
      if (
        !isCanonicalRouteId(sessionId)
        || !isCanonicalRouteId(turnId)
        || !isCanonicalRouteId(speechId)
        || payload.standalone !== false
        || (roleplaySurfaceResolvedRef.current && !roleplaySurfaceOpenRef.current)
        || grant?.sessionId !== sessionId
        || grant.turnId !== turnId
        || grant.issuedAt < roleplaySurfaceOpenedAtRef.current
      ) {
        if (isCanonicalRouteId(speechId) && isCanonicalRouteId(turnId)) {
          void commandBus.cancelSpeech(speechId, turnId);
        }
        return true;
      }
      if (readAudioSurfaceOwner() !== "roleplay") {
        void commandBus.cancelSpeech(speechId, turnId);
        return true;
      }
      const previous = roleplayPlaybackRef.current;
      if (previous && previous.speechId !== speechId) {
        void commandBus.cancelSpeech(previous.speechId, previous.turnId);
      }
      audio.stopAudio("replacement", "roleplay");
      roleplayPlaybackRef.current = {
        grantToken: grant.token,
        sessionId,
        turnId,
        speechId,
        ordered: createOrderedSpeechSegmentState(),
        playedEventIds: new Set(),
      };
      return true;
    }

    const active = roleplayPlaybackRef.current;
    if (!active) return true;
    const grant = readRoleplayAudioGrant();
    if (
      readAudioSurfaceOwner() !== "roleplay"
      || grant?.token !== active.grantToken
      || grant.sessionId !== active.sessionId
      || grant.turnId !== active.turnId
    ) {
      roleplayPlaybackRef.current = null;
      void commandBus.cancelSpeech(active.speechId, active.turnId);
      audio.stopAudio("window_change", "roleplay");
      return true;
    }

    const segment = takeRoleplayAudioSegment(
      event,
      active,
      active.playedEventIds,
    );
    if (segment) {
      const ready = enqueueOrderedSpeechSegment(active.ordered, segment.sequence, segment);
      for (const queued of ready) {
        audio.playWav(queued.wavPath, {
          surface: "roleplay",
          sessionId: active.sessionId,
          roleplayGrantToken: active.grantToken,
          speechId: queued.speechId,
          turnId: active.turnId,
          pauseAfterMs: queued.pauseAfterMs,
        });
      }
      return true;
    }

    const exactTerminal = isSpeechLifecycle
      && event.correlation_id === active.speechId
      && payload.session_id === active.sessionId
      && payload.turn_id === active.turnId
      && payload.standalone === false
      && (event.status === "finished" || event.status === "failed" || event.status === "cancelled");
    if (exactTerminal) {
      roleplayPlaybackRef.current = null;
      if (event.status === "failed" || event.status === "cancelled") {
        audio.stopAudio("speech_cancelled", "roleplay");
        if (event.status === "failed") {
          showSystemNotice("RP 语音合成失败，文字内容已保留。", 6000);
        }
      }
    }
    return true;
  };

  const trackObjectEvent = (event: ObjectEventEnvelope) => {
    if (handleRoleplayAudioEvent(event)) return;
    if (sessionTransitioningRef.current) return;
    const payload = event.payload ?? {};

    // Handle TTS cross-engine fallback notifications (StatusChanged with
    // "tts_fallback:<from>-><to>:<lang>" payload).  The Rust backend emits
    // this when the primary engine fails and the backup engine is used
    // instead — the user needs to know the voice may sound different.
    if (payload.event === "status_changed") {
      const status = typeof payload.status === "string" ? payload.status : "";
      if (status.startsWith("tts_fallback:")) {
        const parts = status.slice("tts_fallback:".length).split("->");
        if (parts.length === 2) {
          const fromProvider = parts[0];
          const toAndLang = parts[1].split(":");
          const toProvider = toAndLang[0];
          showSystemNotice(
            `⚠️ 主语音引擎 ${fromProvider} 合成失败，已自动回退到 ${toProvider}。`,
            8000,
          );
        }
        return;
      }
    }

    // Handle speech recognition capability lifecycle
    if (payload.capability_id === "capability.speech_recognition") {
      const status = event.status;
      const operationId = objectOperationId(event);
      if (!isCanonicalRouteId(operationId)) return;
      const currentSessionId = sessionIdRef.current;
      if (status === "started") {
        const active = activeAsrRef.current;
        if (
          active
          && active.operationId === operationId
          && active.sessionId === currentSessionId
        ) {
          return;
        }
        if (active) return;
        if (!reserveSubmissionLockRef.current(operationId)) {
          // Recording can finish after a text turn has already claimed the
          // submission lock. Ignore this ASR operation without ever releasing
          // the text turn's lock, but retire the recorder's local busy state.
          setMediaBusy(false);
          setStatusText("thinking");
          showSystemNotice("当前已有对话进行中，这次语音输入已忽略。", 3500);
          return;
        }
        activeAsrRef.current = {
          operationId,
          sessionId: currentSessionId,
        };
        setStatusText("transcribing");
        setMediaBusy(true);
        return;
      }
      if (status === "finished" || status === "failed" || status === "cancelled") {
        const active = activeAsrRef.current;
        if (
          !active
          || active.operationId !== operationId
          || active.sessionId !== currentSessionId
        ) {
          return;
        }
        activeAsrRef.current = null;
        setMediaBusy(false);

        if (status === "finished") {
          const text = typeof payload.text === "string" ? payload.text.trim() : "";
          if (text && submitUserPromptRef.current) {
            void submitUserPromptRef.current(
              text,
              { sessionId: active.sessionId },
              { handoffLockToken: active.operationId },
            );
            return;
          }
          releaseSubmissionLockRef.current(active.operationId);
          setStatusText("ready");
          showSystemNotice(
            text ? "语音输入暂时无法提交。" : "没有识别到清晰语音。",
            2500,
          );
          return;
        }

        releaseSubmissionLockRef.current(active.operationId);
        setStatusText("ready");
        const errMsg = event.error?.message || "未知错误";
        showSystemNotice(`语音输入失败：${errMsg}`, 7000);
        return;
      }
    }

    if (payload.event === "coding_agent_plan_pending") {
      const sessionId = typeof payload.session_id === "string" ? payload.session_id : "";
      showSystemNotice(
        `Coding-agent 计划等待确认${sessionId ? `：${sessionId}` : ""}。请在 OS Console 审批后启动。`,
        9000,
      );
    }

    const effect = applyObjectRuntimeEvent(
      objectRuntimeStateRef.current,
      event,
      sessionIdRef.current,
    );
    if (effect.phase === "ignored") return;
    if (effect.role === "speech" && !companionOwnsAudioRef.current) {
      if (effect.phase === "started") {
        void commandBus.cancelSpeech(effect.operationId, effect.turnId);
      }
      return;
    }
    const currentSpeechFailure = effect.role === "speech"
      && (effect.phase === "failed" || effect.phase === "cancelled")
      && activeSpeechOperationIdRef.current === effect.operationId;

    // ── Capability bubble lifecycle ──────────────────────────────
    if (effect.capabilityEvent) {
      const { phase: capPhase, capabilityId, label, emoji } = effect.capabilityEvent;
      if (capPhase === "started") {
        addCapabilityBubble?.(capabilityId, label, emoji, effect.operationId);
      } else {
        dismissCapabilityBubble?.(capabilityId, effect.operationId, capPhase as "finished" | "failed" | "cancelled");
      }
    }
    if (effect.clearAllCapabilityBubbles) {
      clearAllCapabilityBubbles?.();
    }

    // Track active speech operation lifecycle
    if (effect.role === "speech" && effect.phase === "started") {
      const standalone = payload.standalone;
      const currentTurnId = dialogueStream.getCurrentTurnId();
      const expectedIntentEpoch = audio.claimExpectedSpeech(effect.operationId);
      const intentEpoch = expectedIntentEpoch ?? (
        standalone === false && effect.turnId && effect.turnId === currentTurnId
          ? audio.currentPlaybackIntent("companion")
          : null
      );
      if (intentEpoch === null) {
        void commandBus.cancelSpeech(effect.operationId, effect.turnId);
        return;
      }
      if (effect.turnId && effect.turnId !== currentTurnId) {
        void commandBus.cancelSpeech(effect.operationId, effect.turnId);
        return;
      }
      activeSpeechOperationIdRef.current = effect.operationId;
      activeSpeechIntentEpochRef.current = intentEpoch;
      // Confirms that this turn's voice is being synthesized, so waiting
      // cues may keep covering the first inference after reply text.
      if (effect.turnId === currentTurnId && voiceEnabledRef.current) {
        waitingSpeechRef.current?.speechStarted();
      }
      if (
        effect.turnId === currentTurnId
        && (streamOpenRef.current || finishedStreamTurnRef.current === currentTurnId)
      ) {
        speechOwnedTurnRef.current = currentTurnId;
        dialogueStream.clearIdleTimer();
        clearPendingVoiceFinish();
        awaitingVoiceTextRef.current = false;
        if (finishedStreamTurnRef.current === currentTurnId) dialogueStream.markFinalized();
      }
      if (!voiceEnabledRef.current) {
        void commandBus.cancelSpeech(effect.operationId, effect.turnId);
      }
    }
    if (currentSpeechFailure) {
      waitingSpeechRef.current?.cancel();
      activeSpeechOperationIdRef.current = null;
      activeSpeechIntentEpochRef.current = null;
    }

    if (effect.role === "dialogue" && (effect.phase === "failed" || effect.phase === "cancelled")) {
      waitingSpeechRef.current?.cancel();
      // Dialogue cancellation and multimodal cancellation are delivered by
      // different actors. Retire the local queue before clearing its identity
      // so a late speech terminal cannot leave already-buffered audio playing.
      retireCompanionSpeech("speech_cancelled");
      resetVoiceTextGate();
      dialogueStream.markFinalized();
      dialogueStream.clearIdleTimer();
      dialogueStream.revealFullText();
    }

    if (effect.dialogueBeginMood) {
      // A new dialogue turn begins — cancel any obsolete speech synthesis
      // that is still in progress. This is NOT a relationship interruption;
      // it is simply discarding stale work.
      if (activeSpeechOperationIdRef.current) {
        void commandBus.interruptDialogue({
          kind: "synthesis_replaced",
          speech_id: activeSpeechOperationIdRef.current,
          ...(dialogueStream.getCurrentTurnId()
            ? { turn_id: dialogueStream.getCurrentTurnId()! }
            : {}),
          requested_at: new Date().toISOString(),
        });
        activeSpeechOperationIdRef.current = null;
      }
      audio.stopAudio("replacement", "companion");
      resetVoiceTextGate();
      streamOpenRef.current = true;
      dialogueStream.beginStream(effect.dialogueBeginMood, effect.operationId);
      waitingSpeechRef.current?.begin(effect.operationId);
    }
    if (effect.operationId === dialogueStream.getCurrentTurnId()
      && (effect.zhText || effect.jaText || effect.enText || effect.streamFinished)) {
      // Reply text is not reply audio: with voice on, waiting continues
      // through the first synthesis (the controller verifies that speech
      // actually starts); without voice, the text itself ends the wait.
      if (voiceEnabledRef.current) waitingSpeechRef.current?.textArrived();
      else waitingSpeechRef.current?.answerReady();
    }
    if (effect.zhText) {
      streamOpenRef.current = true;
      dialogueStream.appendZh(effect.zhText);
      if (speechOwnedTurnRef.current !== dialogueStream.getCurrentTurnId()) {
        scheduleDialogueIdleFinishRef.current(8000, true);
      }
    }
    if (effect.jaText) {
      streamOpenRef.current = true;
      dialogueStream.appendJa(effect.jaText);
      if (speechOwnedTurnRef.current !== dialogueStream.getCurrentTurnId()) {
        scheduleDialogueIdleFinishRef.current(8000, true);
      }
    }
    if (effect.enText) {
      streamOpenRef.current = true;
      dialogueStream.appendEn(effect.enText);
      if (speechOwnedTurnRef.current !== dialogueStream.getCurrentTurnId()) {
        scheduleDialogueIdleFinishRef.current(8000, true);
      }
    }
    if (effect.action) {
      dialogueStream.setAction(effect.action);
    }
    if (effect.mood && effect.role === "dialogue") {
      dialogueStream.setMood(effect.mood);
      setMascotMood(effect.mood);
      setCurrentMood(effect.mood);
    }
    if (effect.streamFinished) {
      streamOpenRef.current = false;
      finishedStreamTurnRef.current = effect.operationId;
      dialogueStream.clearIdleTimer();
      if (
        speechOwnedTurnRef.current === effect.operationId
        || (incrementalRef.current && !incrementalRef.current.completed)
      ) {
        dialogueStream.markFinalized();
      } else if (latestVoiceTextRef.current) {
        finishPendingDialogueTurn(latestVoiceTextRef.current);
      } else {
        clearPendingVoiceFinish();
        awaitingVoiceTextRef.current = true;
        pendingVoiceFinishTimerRef.current = window.setTimeout(() => {
          pendingVoiceFinishTimerRef.current = null;
          if (!awaitingVoiceTextRef.current) return;
          waitingSpeechRef.current?.cancel();
          showSystemNotice("语音结果等待超时，已改为显示文字。", 5000);
          finishPendingDialogueTurn({ text: "" });
        }, VOICE_OUTCOME_WATCHDOG_MS);
      }
    }
    if (effect.role === "memory" && (effect.mood || typeof effect.intimacy === "number")) {
      setCharacterState(effect.intimacy ?? null, effect.mood ?? null);
      if (effect.mood) setMascotMood(effect.mood);
    }
    if (effect.asrText) {
      bubbles.showUserBubble(effect.asrText, 7000);
    }
    if (currentSpeechFailure) {
      audio.stopAudio("speech_cancelled");
      dialogueStream.revealFullText();
      if (effect.phase === "failed") {
        showSystemNotice(effect.message || "语音合成失败，已显示文字。", 5000);
      }
      if (effect.phase === "failed" && !effect.turnId) bubbles.scheduleBubbleHide(12000);
    }
    if (effect.ttsWavPath !== undefined) {
      const activeTurnId = dialogueStream.getCurrentTurnId();
      const activeSpeechId = activeSpeechOperationIdRef.current;

      if (!acceptsSpeechPlayback(effect.operationId, effect.turnId, activeSpeechId, activeTurnId)) {
        console.warn(
          "TTS WAV ignored: stale speech or turn identity",
          effect.operationId,
          effect.turnId,
          activeSpeechId,
          activeTurnId,
        );
        return;
      }
      const playbackTurnId = effect.turnId;
      waitingSpeechRef.current?.answerReady();

      if (!effect.ttsWavPath || !voiceEnabledRef.current) {
        if (activeSpeechOperationIdRef.current === effect.operationId) {
          activeSpeechOperationIdRef.current = null;
          activeSpeechIntentEpochRef.current = null;
        }
        setStatusText("ready");
        if (playbackTurnId) dialogueStream.revealFullText();
      } else {
        bubbles.clearBubbleTimer();
        const playbackIntentEpoch = activeSpeechIntentEpochRef.current;
        if (playbackIntentEpoch === null) return;
        let revealStarted = false;
        const finishPlayback = () => {
          if (!audio.isPlaybackIntentCurrent(playbackIntentEpoch)) return;
          if (
            !acceptsSpeechPlaybackCompletion(
              effect.operationId,
              playbackTurnId,
              activeSpeechOperationIdRef.current,
              dialogueStream.getCurrentTurnId(),
            )
          ) {
            return;
          }
          if (activeSpeechOperationIdRef.current === effect.operationId) {
            activeSpeechOperationIdRef.current = null;
            activeSpeechIntentEpochRef.current = null;
          }
          if (playbackTurnId) dialogueStream.revealFullText();
          setStatusText("ready");
          if (!playbackTurnId) bubbles.scheduleBubbleHide();
        };
        // Voice-sync reveal starts only after audio playback actually
        // begins (via the onStart callback), not when the WAV arrives.
        const callbacks: CompanionAudioPlaybackCallbacks = {
          intentEpoch: playbackIntentEpoch,
          speechId: effect.operationId,
          turnId: playbackTurnId,
          onCompleted: finishPlayback,
          onStarted: () => {
            setStatusText("speaking");
            if (revealStarted) return;
            revealStarted = true;
            audio.transitionSpeechPlayback("reveal_started");
            if (playbackTurnId) dialogueStream.startReveal(playbackTurnId);
          },
          onBuffering: () => setStatusText("synthesizing"),
          onTimeUpdate: (currentTime, duration) => {
            if (playbackTurnId) {
              dialogueStream.updateRevealPacing(playbackTurnId, currentTime, duration);
            }
          },
          onFailed: (error) => {
            if (audio.isPlaybackIntentCurrent(playbackIntentEpoch)) {
              showSystemNotice(`语音播放失败，已显示文字：${String(error)}`, 8000);
            }
            finishPlayback();
          },
          onStopped: finishPlayback,
        };
        audio.playWav(effect.ttsWavPath, callbacks);
      }
    }

    // ── Incremental TTS segment playback ───────────────────────────
    // Segments arrive via tts_segment_synthesized events and are played
    // sequentially through the existing audio.playWav() queue.  The first
    // segment triggers text reveal (voice-sync); the last segment
    // (detected when tts_incremental_committed fires and no later segments
    // remain) finishes the reveal.
    if (effect.ttsIncrementalStarted) {
      if (activeSpeechOperationIdRef.current !== effect.operationId) return;
      if (effect.turnId && effect.turnId !== dialogueStream.getCurrentTurnId()) return;
      if (
        effect.turnId
        && effect.turnId === dialogueStream.getCurrentTurnId()
      ) {
        // A routed realtime stream is now the authoritative voice outcome.
        // Do not let the generic voice-text watchdog tear down a healthy
        // stream merely because no separate voice_text_* semantic event is
        // emitted for deferred RP/beat synthesis.
        clearPendingVoiceFinish();
        awaitingVoiceTextRef.current = false;
        speechOwnedTurnRef.current = effect.turnId;
        dialogueStream.clearIdleTimer();
        if (finishedStreamTurnRef.current === effect.turnId) dialogueStream.markFinalized();
      }
      incrementalRef.current = {
        speechId: effect.operationId,
        intentEpoch: activeSpeechIntentEpochRef.current!,
        turnId: effect.turnId,
        completed: false,
        playbackFailureReported: false,
        batch: createIncrementalSpeechBatchState(),
        ordered: createOrderedSpeechSegmentState(),
      };
      return;
    }

    if (effect.ttsSegmentWavPath !== undefined) {
      if (activeSpeechOperationIdRef.current !== effect.operationId) return;
      const inc = incrementalRef.current;
      if (!inc || inc.speechId !== effect.operationId) return;
      if (!effect.ttsSegmentWavPath || !voiceEnabledRef.current) return;
      waitingSpeechRef.current?.answerReady();
      const sequence = effect.ttsSegmentSequence ?? 0;
      const readySegments = enqueueOrderedSpeechSegment(inc.ordered, sequence, {
        wavPath: effect.ttsSegmentWavPath,
        turnId: effect.turnId,
        pauseAfterMs: effect.ttsSegmentPauseAfterMs ?? 0,
      });
      for (const queued of readySegments) {
        inc.batch = transitionIncrementalSpeechBatch(inc.batch, "segment_queued");
        const finishSegment = () => {
          inc.batch = transitionIncrementalSpeechBatch(inc.batch, "segment_settled");
          completeIncrementalPlayback(inc, queued.turnId);
          if (!inc.completed && incrementalSpeechVisibleStatus(inc.batch) === "synthesizing") {
            setStatusText("synthesizing");
          }
        };
        const callbacks: CompanionAudioPlaybackCallbacks = {
          intentEpoch: inc.intentEpoch,
          speechId: effect.operationId,
          turnId: queued.turnId,
          pauseAfterMs: queued.pauseAfterMs,
          onCompleted: finishSegment,
          onStarted: () => {
            setStatusText("speaking");
            const firstSegment = !inc.batch.playbackStarted;
            inc.batch = transitionIncrementalSpeechBatch(inc.batch, "playback_started");
            if (!firstSegment) return;
            audio.transitionSpeechPlayback("reveal_started");
            if (queued.turnId) dialogueStream.startReveal(queued.turnId);
          },
          onBuffering: () => {
            inc.batch = transitionIncrementalSpeechBatch(inc.batch, "playback_buffering");
            setStatusText("synthesizing");
          },
          onTimeUpdate: (currentTime, duration) => {
            if (queued.turnId) {
              dialogueStream.updateRevealPacing(queued.turnId, currentTime, duration);
            }
          },
          onFailed: (error) => {
            if (!inc.playbackFailureReported && audio.isPlaybackIntentCurrent(inc.intentEpoch)) {
              inc.playbackFailureReported = true;
              showSystemNotice(`语音播放失败，已显示文字：${String(error)}`, 8000);
              dialogueStream.revealFullText();
            }
            finishSegment();
          },
          onStopped: finishSegment,
        };
        audio.playWav(queued.wavPath, callbacks);
      }
      return;
    }

    if (effect.ttsIncrementalCommitted) {
      if (activeSpeechOperationIdRef.current !== effect.operationId) return;
      const inc = incrementalRef.current;
      if (!inc || inc.speechId !== effect.operationId) return;
      inc.batch = transitionIncrementalSpeechBatch(inc.batch, "committed");
      completeIncrementalPlayback(inc, effect.turnId);
      return;
    }

    if (effect.visionSummary !== undefined) {
      const visionContext = effect.visionSummary.trim();
      if (visionContext) {
        const promptText = visionFollowUpPrompt(effect.visionFollowUpKind);
        const proactiveRoast = isProactiveRoastFollowUp(effect.visionFollowUpKind);
        if (proactiveRoast) {
          void submitProactiveTimedRoast(promptText, "看完啦，正在整理围观吐槽。", visionContext);
        } else if (submitUserPromptRef.current) {
          showSystemNotice("我看到了，正在整理回应。", 2500);
          void submitUserPromptRef.current(promptText, {
            sessionId: sessionIdRef.current,
            visionContext,
          });
        } else {
          showSystemNotice("我看到了，正在整理回应。", 2500);
          void commandBus.sendDialogueText(promptText, {
            sessionId: sessionIdRef.current,
            visionContext,
          });
        }
      }
      if (effect.visionCapturePath) {
        void commandBus.cleanupCapture(effect.visionCapturePath).catch((err) => {
          console.error("Vision capture cleanup failed:", err);
        });
      }
      setMediaBusy(false);
    }
    if (
      effect.role === "media"
      && (effect.phase === "failed" || effect.phase === "cancelled")
      && isProactiveRoastFollowUp(effect.visionFollowUpKind)
    ) {
      void submitProactiveTimedRoast(
        "请进行一次简短、友善的定时围观吐槽。视觉分析未成功，不要声称看到了桌面。",
        "围观吐槽的视觉分析失败，改为普通吐槽。",
      );
      if (effect.visionCapturePath) {
        void commandBus.cleanupCapture(effect.visionCapturePath).catch((err) => {
          console.error("Proactive vision capture cleanup failed:", err);
        });
      }
    }

    if (typeof effect.submissionLocked === "boolean") setSubmissionLocked(effect.submissionLocked);
    if (typeof effect.mediaBusy === "boolean") setMediaBusy(effect.mediaBusy);
    if (effect.statusText && (effect.role !== "speech" || currentSpeechFailure || effect.phase === "started")) {
      setStatusText(effect.statusText);
    }
    if (effect.resetThinkingStatus && statusTextRef.current === "thinking") setStatusText("ready");

    if (effect.message && (effect.role !== "speech" || currentSpeechFailure)) {
      const prefix = effect.role === "speech" ? "语音合成失败：" : "";
      showSystemNotice(`${prefix}${effect.message}`, 8000);
    }
  };

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;

    void wireCompanionEventBus({
      onObjectEvent: trackObjectEvent,
      onTtsActivationState: (state) => {
        if (state.phase === "ready") {
          showSystemNotice(`语音引擎 [${state.target_provider}] 已完成启动与语音验证。`, 5000);
        } else if (state.phase === "failed") {
          showSystemNotice(
            `语音引擎激活失败：${state.error_message || "未知错误"}${state.previous_provider ? `；仍使用 ${state.previous_provider}` : ""}`,
            10000,
          );
        }
      },
      onSemanticEvent: (event) => {
        if (sessionTransitioningRef.current) return;
        if (event.event_type === "reply_parsed") {
          const reply = event.payload?.reply;
          const snapshot = replyDisplaySnapshotForTurn(
            event.payload,
            dialogueStream.getCurrentTurnId(),
          );
          if (!snapshot) return;
          if (reply?.origin) {
            latestOriginRef.current = reply.origin;
          }
          dialogueStream.replaceText(snapshot.zh, snapshot.ja, snapshot.en);
          if (typeof reply?.mood === "string" && reply.mood) {
            dialogueStream.setMood(reply.mood);
            setMascotMood(reply.mood);
            setCurrentMood(reply.mood);
          }
          const action = Array.isArray(reply?.action_labels) && reply.action_labels.length > 0
            ? String(reply.action_labels[0])
            : (typeof reply?.action_text === "string" ? reply.action_text : "");
          if (action && action !== "none") dialogueStream.setAction(action);
        }
        if (
          event.event_type === "voice_text_ready" ||
          event.event_type === "voice_text_skipped" ||
          event.event_type === "voice_text_failed"
        ) {
          const p = event.payload;
          const eventTurnId = typeof p?.turn_id === "string" ? p.turn_id : undefined;

          if (!acceptsVoiceTextOutcome(eventTurnId, dialogueStream.getCurrentTurnId())) {
            console.info(`[VoiceTextOutcome] Rejected Stale Outcome - Turn: ${eventTurnId}, Origin: ${latestOriginRef.current}, Outcome: ${event.event_type}, Reason: stale turn ID`);
            return;
          }
          if (speechOwnedTurnRef.current === eventTurnId) return;
          if (voiceOutcomeConsumedRef.current) {
            console.info(`[VoiceTextOutcome] Rejected Duplicate Outcome - Turn: ${eventTurnId}, Origin: ${latestOriginRef.current}, Outcome: ${event.event_type}, Reason: already consumed`);
            return;
          }
          if (!streamOpenRef.current && !awaitingVoiceTextRef.current) {
            console.info(`[VoiceTextOutcome] Rejected Inactive Outcome - Turn: ${eventTurnId}, Origin: ${latestOriginRef.current}, Outcome: ${event.event_type}, Reason: stream inactive`);
            return;
          }

          voiceOutcomeConsumedRef.current = true;
          console.info(`[VoiceTextOutcome] Active Outcome - Turn: ${eventTurnId}, Origin: ${latestOriginRef.current}, Outcome: ${event.event_type}, Reason: ${p?.reason || 'none'}`);

          if (event.event_type === "voice_text_ready") {
            const text = typeof p?.text === "string" ? p.text.trim() : "";
            const voiceOverride: VoiceTextOverride = { text };
            if (typeof p?.mood === "string") voiceOverride.mood = p.mood;
            latestVoiceTextRef.current = voiceOverride;
            if (awaitingVoiceTextRef.current) {
              finishPendingDialogueTurn(voiceOverride);
            }
          } else {
            const failed = event.event_type === "voice_text_failed";
            const noVoiceOutcome: VoiceTextOverride = { text: "" };
            latestVoiceTextRef.current = noVoiceOutcome;
            const reason = typeof p?.reason === "string" ? p.reason : undefined;
            showSystemNotice(voiceTextOutcomeNotice(failed, reason), 5000);
            if (awaitingVoiceTextRef.current) {
              finishPendingDialogueTurn(noVoiceOutcome);
            }
          }
        }
        if (event.event_type === "expression_changed") {
          const p = event.payload;
          const eventTurnId = typeof p?.correlation_id === "string" ? p.correlation_id : "";
          const activeTurnId = dialogueStream.getCurrentTurnId();
          if (!eventTurnId || !activeTurnId || eventTurnId !== activeTurnId) return;
          if (p?.mood) setMascotMood(p.mood);
          if (p?.expression) setMascotMotionGroup(`expr_${p.expression}`);
          if (p?.action && p.action !== "none") setMascotMotionGroup(`action_${p.action}`);
        }
      },
      onProcessCrashed: async (id) => {
        showSystemNotice(`⚠️ 外部组件异常退出: ${id}`, 10000);
        if (setTtsServices) {
          try {
            const status = await commandBus.getTtsServiceStatus();
            setTtsServices(status);
          } catch (err) {
            console.error("Failed to reload TTS services after process crash:", err);
          }
        }
      },
      onSkinChanged: (path, isPreview) => {
        onSkinChanged?.(path, isPreview);
      },
      onSkinCacheRefreshed: (path) => {
        onSkinCacheRefreshed?.(path);
      },
      onCharacterChanged: (id) => {
        onCharacterChanged?.(id);
      },
    }).then((cleanup) => {
      if (disposed) {
        cleanup();
        return;
      }
      unlisten = cleanup;
    }).catch((error) => {
      if (!disposed) {
        console.warn("Failed to wire companion event bus:", error);
      }
    });

    return () => {
      disposed = true;
      resetVoiceTextGate();
      dialogueStream.clearIdleTimer();
      if (unlisten) unlisten();
    };
  }, []);

  return { retireCompanionSpeech };
};
