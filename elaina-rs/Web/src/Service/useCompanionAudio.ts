import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import {
  playAudioWithLipSync,
  type AudioPlaybackHandle,
  type AudioStopReason,
} from "./audio";
import {
  transitionSpeechPlaybackPhase,
  type SpeechPlaybackEvent,
} from "./speechPlaybackLifecycle";
import { createMouthSignal } from "./mouthSignal";
import type {
  DialogueInterruptionKind,
  DialogueInterruptionRequest,
} from "./commandBus";

export interface CompanionAudioPlaybackCallbacks {
  turnId?: string;
  speechId?: string;
  onCompleted?: () => void;
  onStarted?: () => void;
  onTimeUpdate?: (currentTime: number, duration: number) => void;
  onFailed?: (error: unknown) => void;
  onStopped?: (reason: AudioStopReason) => void;
  pauseAfterMs?: number;
}

export const useCompanionAudio = () => {
  const activeAudioRef = useRef<AudioPlaybackHandle | null>(null);
  const mouthSignalRef = useRef<ReturnType<typeof createMouthSignal> | null>(null);
  if (mouthSignalRef.current === null) {
    mouthSignalRef.current = createMouthSignal();
  }
  const mouthSignal = mouthSignalRef.current;
  const activePlaybackRef = useRef<{
    turnId?: string;
    speechId?: string;
    elapsedSeconds: number;
    durationSeconds: number;
  } | null>(null);
  const queueRef = useRef<
    { wavPath: string; callbacks: CompanionAudioPlaybackCallbacks }[]
  >([]);
  const queueAdvanceTimerRef = useRef<number | null>(null);
  const [audioActive, setAudioActive] = useState(false);
  const [speechPhase, dispatchSpeechEvent] = useReducer(
    transitionSpeechPlaybackPhase,
    "idle",
  );

  const transitionSpeechPlayback = useCallback((event: SpeechPlaybackEvent) => {
    dispatchSpeechEvent(event);
  }, []);

  const processQueue = useCallback(() => {
    if (activeAudioRef.current !== null || queueRef.current.length === 0) return;

    const next = queueRef.current.shift();
    if (!next) return;

    transitionSpeechPlayback("audio_buffering");
    setAudioActive(true);
    activePlaybackRef.current = {
      turnId: next.callbacks.turnId,
      speechId: next.callbacks.speechId,
      elapsedSeconds: 0,
      durationSeconds: 0,
    };
    activeAudioRef.current = playAudioWithLipSync(
      next.wavPath,
      (volume) => mouthSignal.publish(volume),
      (result) => {
        activeAudioRef.current = null;
        activePlaybackRef.current = null;
        setAudioActive(false);
        mouthSignal.reset();
        if (result.status === "completed") {
          transitionSpeechPlayback("playback_completed");
          next.callbacks.onCompleted?.();
        } else if (result.status === "failed") {
          transitionSpeechPlayback("playback_failed");
          next.callbacks.onFailed?.(result.error);
        } else {
          transitionSpeechPlayback("playback_stopped");
          next.callbacks.onStopped?.(result.reason);
        }
        const pauseAfterMs = Math.max(0, Math.min(1500, next.callbacks.pauseAfterMs ?? 0));
        if (result.status === "completed" && pauseAfterMs > 0) {
          queueAdvanceTimerRef.current = window.setTimeout(() => {
            queueAdvanceTimerRef.current = null;
            processQueue();
          }, pauseAfterMs);
        } else {
          processQueue();
        }
      },
      () => {
        transitionSpeechPlayback("audio_started");
        next.callbacks.onStarted?.();
      },
      (currentTime, duration) => {
        if (activePlaybackRef.current) {
          activePlaybackRef.current.elapsedSeconds = currentTime;
          activePlaybackRef.current.durationSeconds = duration;
        }
        next.callbacks.onTimeUpdate?.(currentTime, duration);
      },
    );
  }, [mouthSignal, transitionSpeechPlayback]);

  const stopAudio = useCallback((reason: AudioStopReason = "replacement") => {
    if (queueAdvanceTimerRef.current !== null) {
      window.clearTimeout(queueAdvanceTimerRef.current);
      queueAdvanceTimerRef.current = null;
    }
    const queued = queueRef.current;
    queueRef.current = [];
    for (const entry of queued) {
      entry.callbacks.onStopped?.(reason);
    }
    if (activeAudioRef.current) {
      transitionSpeechPlayback("stop_requested");
      activeAudioRef.current.stop(reason);
      activeAudioRef.current = null;
    }
    activePlaybackRef.current = null;
    setAudioActive(false);
    mouthSignal.reset();
  }, [mouthSignal, transitionSpeechPlayback]);

  const playWav = useCallback(
    (wavPath: string, callbacks: CompanionAudioPlaybackCallbacks = {}) => {
      queueRef.current.push({ wavPath, callbacks });
      processQueue();
    },
    [processQueue],
  );

  const hasActiveAudio = useCallback(() => activeAudioRef.current !== null, []);

  const getInterruptionRequest = useCallback(
    (kind: DialogueInterruptionKind): DialogueInterruptionRequest => {
      const playback = activePlaybackRef.current;
      const resolvedKind =
        kind === "direct_send" && !playback ? "synthesis_replaced" : kind;
      const duration = playback?.durationSeconds ?? 0;
      const elapsed = playback?.elapsedSeconds ?? 0;
      return {
        kind: resolvedKind,
        ...(playback?.turnId ? { turn_id: playback.turnId } : {}),
        ...(playback?.speechId ? { speech_id: playback.speechId } : {}),
        ...(elapsed > 0 ? { elapsed_seconds: elapsed } : {}),
        ...(duration > 0 ? { duration_seconds: duration } : {}),
        ...(duration > 0 ? { played_ratio: Math.min(1, elapsed / duration) } : {}),
        requested_at: new Date().toISOString(),
      };
    },
    [],
  );

  useEffect(() => () => stopAudio("unmount"), [stopAudio]);

  return {
    audioActive,
    mouthSignal,
    playWav,
    speechPhase,
    stopAudio,
    hasActiveAudio,
    getInterruptionRequest,
    transitionSpeechPlayback,
  };
};
