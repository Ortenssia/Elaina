import { useEffect, useRef } from "react";
import { commandBus, type DialogueTextOptions } from "./commandBus";
import { wireCompanionEventBus, type ObjectEventEnvelope } from "./eventBus";
import { applyObjectRuntimeEvent, createObjectRuntimeState } from "./objectRuntimeState";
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
import {
  isProactiveRoastFollowUp,
  TIMED_ROAST_TURN_CONTEXT,
  visionFollowUpPrompt,
} from "./proactiveVisionRouting";

interface CompanionDialogueStreamController {
  appendJa: (text: string) => void;
  appendZh: (text: string) => void;
  appendEn: (text: string) => void;
  beginStream: (mood?: string, operationId?: string) => void;
  clearIdleTimer: () => void;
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
  playWav: (wavPath: string, callbacks?: CompanionAudioPlaybackCallbacks) => void;
  stopAudio: (reason?: AudioStopReason) => void;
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
  turnId?: string;
  completed: boolean;
  batch: IncrementalSpeechBatchState;
  ordered: OrderedSpeechSegmentState<{
    wavPath: string;
    turnId?: string;
    pauseAfterMs: number;
  }>;
}

interface CompanionEventBridgeOptions {
  audio: CompanionAudioController;
  bubbles: CompanionBubbleController;
  dialogueStream: CompanionDialogueStreamController;
  finishDialogueTurn: (speak?: boolean, voiceOverride?: VoiceTextOverride) => void;
  scheduleDialogueIdleFinish: (durationMs?: number) => void;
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
  submitUserPrompt?: (text: string, options?: DialogueTextOptions) => Promise<void> | void;
  addCapabilityBubble?: (capabilityId: string, label: string, emoji: string, operationId: string) => void;
  dismissCapabilityBubble?: (capabilityId: string, operationId: string, phase: "finished" | "failed" | "cancelled") => void;
  clearAllCapabilityBubbles?: () => void;
  onSkinChanged?: (path: string, isPreview: boolean) => void;
  onSkinCacheRefreshed?: (path: string) => void;
  onCharacterChanged?: (id: string) => void;
  nativeRendererActive?: boolean;
  voiceEnabled: boolean;
}

const VOICE_OUTCOME_WATCHDOG_MS = 15000;

export const useCompanionEventBridge = ({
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
  submitUserPrompt,
  addCapabilityBubble,
  dismissCapabilityBubble,
  clearAllCapabilityBubbles,
  onSkinChanged,
  onSkinCacheRefreshed,
  onCharacterChanged,
  nativeRendererActive = false,
  voiceEnabled,
}: CompanionEventBridgeOptions) => {
  const objectRuntimeStateRef = useRef(createObjectRuntimeState());
  const statusTextRef = useRef(statusText);
  const pendingVoiceFinishTimerRef = useRef<number | null>(null);
  const awaitingVoiceTextRef = useRef(false);
  const streamOpenRef = useRef(false);
  const latestVoiceTextRef = useRef<VoiceTextOverride | null>(null);
  const activeSpeechOperationIdRef = useRef<string | null>(null);
  const latestOriginRef = useRef<string>("unknown");
  const voiceOutcomeConsumedRef = useRef<boolean>(false);
  const nativeRendererActiveRef = useRef(nativeRendererActive);
  const voiceEnabledRef = useRef(voiceEnabled);
  // Incremental TTS segment tracking — segments arrive asynchronously via
  // tts_segment_synthesized events and are played sequentially through the
  // existing audio.playWav() queue.
  const incrementalRef = useRef<IncrementalPlaybackTracker | null>(null);

  useEffect(() => {
    statusTextRef.current = statusText;
  }, [statusText]);

  useEffect(() => {
    nativeRendererActiveRef.current = nativeRendererActive;
  }, [nativeRendererActive]);

  useEffect(() => {
    voiceEnabledRef.current = voiceEnabled;
  }, [voiceEnabled]);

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
    voiceOutcomeConsumedRef.current = false;
    latestOriginRef.current = "unknown";
    incrementalRef.current = null;
  };

  const finishPendingDialogueTurn = (voiceOverride?: VoiceTextOverride) => {
    resetVoiceTextGate();
    finishDialogueTurn(true, voiceOverride);
  };

  const completeIncrementalPlayback = (
    incremental: IncrementalPlaybackTracker,
    turnId?: string,
  ) => {
    if (
      incremental.completed ||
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
      const proactiveOs = await commandBus.getProactiveOs();
      if (proactiveOs.current_mode !== "companion") return;
      showSystemNotice(noticeText, 2500);
      await commandBus.sendDialogueText(promptText, {
        turnContext: TIMED_ROAST_TURN_CONTEXT,
        visionContext,
      });
    } catch (err) {
      console.warn("Proactive timed roast follow-up skipped:", err);
    }
  };

  const trackObjectEvent = (event: ObjectEventEnvelope) => {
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
      if (status === "finished") {
        const text = typeof payload.text === "string" ? payload.text.trim() : "";
        setMediaBusy(false);
        if (text) {
          if (submitUserPrompt) {
            void submitUserPrompt(text);
          }
        } else {
          setStatusText("ready");
          setSubmissionLocked(false);
          showSystemNotice("没有识别到清晰语音。", 2500);
        }
        return;
      }
      if (status === "failed" || status === "cancelled") {
        setMediaBusy(false);
        setStatusText("ready");
        setSubmissionLocked(false);
        const errMsg = event.error?.message || "未知错误";
        showSystemNotice(`语音输入失败：${errMsg}`, 7000);
        return;
      }
      if (status === "started") {
        setStatusText("transcribing");
        setSubmissionLocked(true);
        setMediaBusy(true);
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

    const effect = applyObjectRuntimeEvent(objectRuntimeStateRef.current, event);
    if (effect.phase === "ignored") return;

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
      activeSpeechOperationIdRef.current = effect.operationId;
    }
    if (effect.role === "speech" && (effect.phase === "failed" || effect.phase === "cancelled")) {
      if (activeSpeechOperationIdRef.current === effect.operationId) {
        activeSpeechOperationIdRef.current = null;
      }
    }

    if (effect.role === "dialogue" && (effect.phase === "failed" || effect.phase === "cancelled")) {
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
      resetVoiceTextGate();
      streamOpenRef.current = true;
      dialogueStream.beginStream(effect.dialogueBeginMood, effect.operationId);
    }
    if (effect.zhText) {
      streamOpenRef.current = true;
      dialogueStream.appendZh(effect.zhText);
      scheduleDialogueIdleFinish(8000);
    }
    if (effect.jaText) {
      streamOpenRef.current = true;
      dialogueStream.appendJa(effect.jaText);
      scheduleDialogueIdleFinish(8000);
    }
    if (effect.enText) {
      streamOpenRef.current = true;
      dialogueStream.appendEn(effect.enText);
      scheduleDialogueIdleFinish(8000);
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
      if (incrementalRef.current && !incrementalRef.current.completed) {
        dialogueStream.markFinalized();
      } else if (latestVoiceTextRef.current) {
        finishPendingDialogueTurn(latestVoiceTextRef.current);
      } else {
        clearPendingVoiceFinish();
        awaitingVoiceTextRef.current = true;
        pendingVoiceFinishTimerRef.current = window.setTimeout(() => {
          pendingVoiceFinishTimerRef.current = null;
          if (!awaitingVoiceTextRef.current) return;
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
    if (effect.role === "speech" && (effect.phase === "failed" || effect.phase === "cancelled")) {
      audio.stopAudio("speech_cancelled");
      dialogueStream.revealFullText();
      if (effect.phase === "failed") {
        showSystemNotice(effect.message || "语音合成失败，已显示文字。", 5000);
      }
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

      if (!effect.ttsWavPath || !voiceEnabledRef.current) {
        setStatusText("ready");
        if (playbackTurnId) dialogueStream.revealFullText();
      } else {
        setStatusText("speaking");
        bubbles.clearBubbleTimer();
        if (nativeRendererActiveRef.current) {
          return;
        }
        const finishPlayback = () => {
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
          if (playbackTurnId) dialogueStream.revealFullText();
          setStatusText("ready");
          if (!playbackTurnId) bubbles.scheduleBubbleHide();
        };
        // Voice-sync reveal starts only after audio playback actually
        // begins (via the onStart callback), not when the WAV arrives.
        const callbacks: CompanionAudioPlaybackCallbacks = {
          speechId: effect.operationId,
          turnId: playbackTurnId,
          onCompleted: finishPlayback,
          onStarted: () => {
            audio.transitionSpeechPlayback("reveal_started");
            if (playbackTurnId) dialogueStream.startReveal(playbackTurnId);
          },
          onTimeUpdate: (currentTime, duration) => {
            if (playbackTurnId) {
              dialogueStream.updateRevealPacing(playbackTurnId, currentTime, duration);
            }
          },
          onFailed: finishPlayback,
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
      incrementalRef.current = {
        speechId: effect.operationId,
        turnId: effect.turnId,
        completed: false,
        batch: createIncrementalSpeechBatchState(),
        ordered: createOrderedSpeechSegmentState(),
      };
      return;
    }

    if (effect.ttsSegmentWavPath !== undefined && !nativeRendererActiveRef.current) {
      const inc = incrementalRef.current;
      if (!inc || inc.speechId !== effect.operationId) return;
      if (!effect.ttsSegmentWavPath || !voiceEnabledRef.current) return;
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
        };
        const callbacks: CompanionAudioPlaybackCallbacks = {
          speechId: effect.operationId,
          turnId: queued.turnId,
          pauseAfterMs: queued.pauseAfterMs,
          onCompleted: finishSegment,
          onStarted: () => {
            if (inc.batch.playbackStarted) return;
            inc.batch = transitionIncrementalSpeechBatch(inc.batch, "playback_started");
            setStatusText("speaking");
            audio.transitionSpeechPlayback("reveal_started");
            if (queued.turnId) dialogueStream.startReveal(queued.turnId);
          },
          onTimeUpdate: (currentTime, duration) => {
            if (queued.turnId) {
              dialogueStream.updateRevealPacing(queued.turnId, currentTime, duration);
            }
          },
          onFailed: finishSegment,
          onStopped: finishSegment,
        };
        audio.playWav(queued.wavPath, callbacks);
      }
      return;
    }

    if (effect.ttsIncrementalCommitted && !nativeRendererActiveRef.current) {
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
        } else if (submitUserPrompt) {
          showSystemNotice("我看到了，正在整理回应。", 2500);
          void submitUserPrompt(promptText, { visionContext });
        } else {
          showSystemNotice("我看到了，正在整理回应。", 2500);
          void commandBus.sendDialogueText(promptText, { visionContext });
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
    if (effect.statusText) setStatusText(effect.statusText);
    if (effect.resetThinkingStatus && statusTextRef.current === "thinking") setStatusText("ready");

    if (effect.message) {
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
};
