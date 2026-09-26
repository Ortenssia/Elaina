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
import {
  readAudioSurfaceOwner,
  readRoleplayAudioGrant,
  subscribeAudioSurfaceOwner,
  subscribeRoleplayAudioGrant,
  type AudioSurfaceOwner,
} from "./audioSurfaceLease";

export type AudioPlaybackSurfaceScope = AudioSurfaceOwner | "all";

export interface CompanionAudioPlaybackCallbacks {
  surface?: AudioSurfaceOwner;
  sessionId?: string;
  roleplayGrantToken?: string;
  intentEpoch?: number;
  turnId?: string;
  speechId?: string;
  onCompleted?: () => void;
  onStarted?: () => void;
  onBuffering?: () => void;
  onTimeUpdate?: (currentTime: number, duration: number) => void;
  onFailed?: (error: unknown) => void;
  onStopped?: (reason: AudioStopReason) => void;
  pauseAfterMs?: number;
  /** Optional cached acknowledgement, below reply audio in priority. */
  waitingCue?: boolean;
}

export const useCompanionAudio = () => {
  const activeAudioRef = useRef<AudioPlaybackHandle | null>(null);
  const playbackGenerationRef = useRef(0);
  const mouthSignalRef = useRef<ReturnType<typeof createMouthSignal> | null>(null);
  if (mouthSignalRef.current === null) {
    mouthSignalRef.current = createMouthSignal();
  }
  const mouthSignal = mouthSignalRef.current;
  type PlaybackOwner = {
    surface: AudioSurfaceOwner;
    sessionId?: string;
    roleplayGrantToken?: string;
    intentEpoch: number;
    turnId?: string;
    speechId?: string;
    elapsedSeconds: number;
    durationSeconds: number;
    waitingCue: boolean;
    started: boolean;
  };
  const activePlaybackRef = useRef<PlaybackOwner | null>(null);
  // Retain the exact stream owner while advancing between ordered segments.
  // A pause is still part of the same speech; dropping identity there used to
  // turn a targeted interruption into a global legacy cancellation.
  const speechOwnerRef = useRef<PlaybackOwner | null>(null);
  const queueRef = useRef<
    { wavPath: string; callbacks: CompanionAudioPlaybackCallbacks }[]
  >([]);
  const queueAdvanceTimerRef = useRef<number | null>(null);
  const [audioActive, setAudioActive] = useState(false);
  const [speechPhase, dispatchSpeechEvent] = useReducer(
    transitionSpeechPlaybackPhase,
    "idle",
  );
  const surfaceOwnerRef = useRef(readAudioSurfaceOwner());
  const intentEpochRef = useRef<Record<AudioSurfaceOwner, number>>({
    companion: 0,
    roleplay: 0,
  });
  const expectedSpeechRef = useRef<{ speechId: string; intentEpoch: number } | null>(null);

  const ownsPlaybackEntry = useCallback(
    (callbacks: CompanionAudioPlaybackCallbacks) => {
      const surface = callbacks.surface ?? "companion";
      if (
        surfaceOwnerRef.current !== surface
        || readAudioSurfaceOwner() !== surface
        || callbacks.intentEpoch !== intentEpochRef.current[surface]
      ) {
        return false;
      }
      if (surface !== "roleplay") return true;
      const grant = readRoleplayAudioGrant();
      return grant !== null
        && grant.token === callbacks.roleplayGrantToken
        && grant.sessionId === callbacks.sessionId
        && grant.turnId === callbacks.turnId;
    },
    [],
  );

  const transitionSpeechPlayback = useCallback((event: SpeechPlaybackEvent) => {
    dispatchSpeechEvent(event);
  }, []);

  const processQueue = useCallback(() => {
    if (activeAudioRef.current !== null || queueAdvanceTimerRef.current !== null) return;
    if (queueRef.current.length === 0) {
      if (queueAdvanceTimerRef.current === null) speechOwnerRef.current = null;
      return;
    }

    const next = queueRef.current.shift();
    if (!next) return;
    const playbackSurface = next.callbacks.surface ?? "companion";
    if (!ownsPlaybackEntry(next.callbacks)) {
      next.callbacks.onStopped?.("window_change");
      processQueue();
      return;
    }

    transitionSpeechPlayback("audio_buffering");
    setAudioActive(true);
    const playbackOwner = {
      surface: playbackSurface,
      sessionId: next.callbacks.sessionId,
      roleplayGrantToken: next.callbacks.roleplayGrantToken,
      intentEpoch: next.callbacks.intentEpoch!,
      turnId: next.callbacks.turnId,
      speechId: next.callbacks.speechId,
      elapsedSeconds: 0,
      durationSeconds: 0,
      waitingCue: next.callbacks.waitingCue === true,
      started: false,
    };
    activePlaybackRef.current = playbackOwner;
    speechOwnerRef.current = playbackOwner;
    const playbackGeneration = ++playbackGenerationRef.current;
    try {
      activeAudioRef.current = playAudioWithLipSync(
        next.wavPath,
        (volume) => mouthSignal.publish(volume),
        (result) => {
          const ownsPlaybackSlot = playbackGenerationRef.current === playbackGeneration;
          if (ownsPlaybackSlot) {
            activeAudioRef.current = null;
            activePlaybackRef.current = null;
            setAudioActive(false);
            mouthSignal.reset();
            // Reserve the pause before callbacks can enqueue the next segment
            // or replace this speech. Arrivals must respect the same deadline.
            const pauseAfterMs = Math.max(0, Math.min(1500, next.callbacks.pauseAfterMs ?? 0));
            if (result.status === "completed" && pauseAfterMs > 0) {
              queueAdvanceTimerRef.current = window.setTimeout(() => {
                queueAdvanceTimerRef.current = null;
                processQueue();
              }, pauseAfterMs);
            }
          }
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
          // A completion callback may have cancelled or replaced this speech.
          if (!ownsPlaybackSlot || playbackGenerationRef.current !== playbackGeneration) return;
          processQueue();
        },
        () => {
          if (playbackGenerationRef.current !== playbackGeneration) return;
          playbackOwner.started = true;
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
        () => {
          transitionSpeechPlayback("audio_buffering");
          next.callbacks.onBuffering?.();
        },
      );
    } catch (error) {
      activeAudioRef.current = null;
      activePlaybackRef.current = null;
      setAudioActive(false);
      mouthSignal.reset();
      transitionSpeechPlayback("playback_failed");
      next.callbacks.onFailed?.(error);
      processQueue();
    }
  }, [mouthSignal, ownsPlaybackEntry, transitionSpeechPlayback]);

  const stopAudio = useCallback((
    reason: AudioStopReason = "replacement",
    scope: AudioPlaybackSurfaceScope = "companion",
  ) => {
    if (scope === "all") {
      intentEpochRef.current.companion += 1;
      intentEpochRef.current.roleplay += 1;
    } else {
      intentEpochRef.current[scope] += 1;
    }
    if (scope === "all" || scope === "companion") expectedSpeechRef.current = null;

    const pausedSurface = speechOwnerRef.current?.surface;
    if (
      queueAdvanceTimerRef.current !== null
      && pausedSurface
      && (scope === "all" || pausedSurface === scope)
    ) {
      window.clearTimeout(queueAdvanceTimerRef.current);
      queueAdvanceTimerRef.current = null;
    }
    const retained = [] as typeof queueRef.current;
    for (const entry of queueRef.current) {
      const surface = entry.callbacks.surface ?? "companion";
      if (scope === "all" || surface === scope) entry.callbacks.onStopped?.(reason);
      else retained.push(entry);
    }
    queueRef.current = retained;

    const activeSurface = activePlaybackRef.current?.surface;
    const stopsActive = Boolean(
      activeAudioRef.current
      && activeSurface
      && (scope === "all" || activeSurface === scope),
    );
    if (stopsActive && activeAudioRef.current) {
      const stoppedHandle = activeAudioRef.current;
      transitionSpeechPlayback("stop_requested");
      stoppedHandle.stop(reason);
      if (activeAudioRef.current === stoppedHandle) {
        playbackGenerationRef.current += 1;
        activeAudioRef.current = null;
        activePlaybackRef.current = null;
        setAudioActive(false);
        mouthSignal.reset();
      }
    }
    if (
      speechOwnerRef.current
      && (scope === "all" || speechOwnerRef.current.surface === scope)
    ) {
      speechOwnerRef.current = null;
    }
    if (activeAudioRef.current === null) processQueue();
    return scope === "all"
      ? Math.max(intentEpochRef.current.companion, intentEpochRef.current.roleplay)
      : intentEpochRef.current[scope];
  }, [mouthSignal, processQueue, transitionSpeechPlayback]);

  const beginPlaybackIntent = useCallback(
    (surface: AudioSurfaceOwner = "companion") => stopAudio("replacement", surface),
    [stopAudio],
  );

  const isPlaybackIntentCurrent = useCallback(
    (intentEpoch: number, surface: AudioSurfaceOwner = "companion") => (
      intentEpochRef.current[surface] === intentEpoch
    ),
    [],
  );

  const currentPlaybackIntent = useCallback(
    (surface: AudioSurfaceOwner = "companion") => intentEpochRef.current[surface],
    [],
  );

  const expectSpeech = useCallback((speechId: string, intentEpoch: number) => {
    if (
      !/^[A-Za-z0-9._:-]{1,128}$/.test(speechId)
      || intentEpochRef.current.companion !== intentEpoch
      || readAudioSurfaceOwner() !== "companion"
    ) {
      return false;
    }
    expectedSpeechRef.current = { speechId, intentEpoch };
    return true;
  }, []);

  const claimExpectedSpeech = useCallback((speechId: string) => {
    const expected = expectedSpeechRef.current;
    if (
      !expected
      || expected.speechId !== speechId
      || expected.intentEpoch !== intentEpochRef.current.companion
    ) {
      return null;
    }
    expectedSpeechRef.current = null;
    return expected.intentEpoch;
  }, []);

  const clearExpectedSpeech = useCallback((speechId: string) => {
    if (expectedSpeechRef.current?.speechId === speechId) expectedSpeechRef.current = null;
  }, []);

  const cancelWaitingCue = useCallback((finishStarted: boolean = true) => {
    const active = activePlaybackRef.current;
    if (!active?.waitingCue || (finishStarted && active.started)) return;
    activeAudioRef.current?.stop("replacement");
  }, []);

  const playWav = useCallback(
    (wavPath: string, callbacks: CompanionAudioPlaybackCallbacks = {}) => {
      const playbackSurface = callbacks.surface ?? "companion";
      const normalizedCallbacks = {
        ...callbacks,
        surface: playbackSurface,
        intentEpoch: callbacks.intentEpoch ?? intentEpochRef.current[playbackSurface],
      } satisfies CompanionAudioPlaybackCallbacks;
      if (!ownsPlaybackEntry(normalizedCallbacks)) {
        normalizedCallbacks.onStopped?.("window_change");
        return;
      }
      if (!callbacks.waitingCue) cancelWaitingCue(true);
      queueRef.current.push({ wavPath, callbacks: normalizedCallbacks });
      processQueue();
    },
    [cancelWaitingCue, ownsPlaybackEntry, processQueue],
  );

  const playWaitingCue = useCallback((
    wavPath: string,
    callbacks: CompanionAudioPlaybackCallbacks,
  ): boolean => {
    // Never let an acknowledgement join the queue behind a real reply.
    if (activeAudioRef.current || queueAdvanceTimerRef.current !== null
      || queueRef.current.length || readAudioSurfaceOwner() !== "companion") return false;
    playWav(wavPath, { ...callbacks, surface: "companion", waitingCue: true, pauseAfterMs: 0 });
    return activePlaybackRef.current?.waitingCue === true;
  }, [playWav]);

  const hasActiveAudio = useCallback(
    () => activeAudioRef.current !== null || speechOwnerRef.current !== null,
    [],
  );

  const getInterruptionRequest = useCallback(
    (kind: DialogueInterruptionKind): DialogueInterruptionRequest => {
      const candidate = activePlaybackRef.current ?? speechOwnerRef.current;
      // Waiting cues carry no relationship/answer playback credit.
      const playback = candidate?.surface === "companion" && !candidate.waitingCue ? candidate : null;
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

  useEffect(() => subscribeAudioSurfaceOwner((owner) => {
    const previousOwner = surfaceOwnerRef.current;
    surfaceOwnerRef.current = owner;
    if (previousOwner !== owner) stopAudio("window_change", previousOwner);
  }), [processQueue, stopAudio]);

  useEffect(() => subscribeRoleplayAudioGrant(() => {
    const active = activePlaybackRef.current ?? speechOwnerRef.current;
    if (active?.surface === "roleplay") {
      const callbacks: CompanionAudioPlaybackCallbacks = {
        surface: active.surface,
        sessionId: active.sessionId,
        roleplayGrantToken: active.roleplayGrantToken,
        turnId: active.turnId,
        intentEpoch: active.intentEpoch,
      };
      if (!ownsPlaybackEntry(callbacks)) {
        stopAudio("window_change", "roleplay");
        return;
      }
    }
    if (queueRef.current.some((entry) => (
      (entry.callbacks.surface ?? "companion") === "roleplay"
      && !ownsPlaybackEntry(entry.callbacks)
    ))) {
      stopAudio("window_change", "roleplay");
    }
  }), [ownsPlaybackEntry, stopAudio]);

  useEffect(() => () => { stopAudio("unmount", "all"); }, [stopAudio]);

  return {
    audioActive,
    beginPlaybackIntent,
    claimExpectedSpeech,
    clearExpectedSpeech,
    currentPlaybackIntent,
    expectSpeech,
    isPlaybackIntentCurrent,
    mouthSignal,
    playWav,
    playWaitingCue,
    cancelWaitingCue,
    speechPhase,
    stopAudio,
    hasActiveAudio,
    getInterruptionRequest,
    transitionSpeechPlayback,
  };
};
