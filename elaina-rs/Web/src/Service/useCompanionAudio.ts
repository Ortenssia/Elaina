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

export interface CompanionAudioPlaybackCallbacks {
  onCompleted?: () => void;
  onStarted?: () => void;
  onTimeUpdate?: (currentTime: number, duration: number) => void;
  onFailed?: (error: unknown) => void;
  onStopped?: (reason: AudioStopReason) => void;
}

export const useCompanionAudio = () => {
  const activeAudioRef = useRef<AudioPlaybackHandle | null>(null);
  const queueRef = useRef<
    { wavPath: string; callbacks: CompanionAudioPlaybackCallbacks }[]
  >([]);
  const [mouthOpen, setMouthOpen] = useState(0.0);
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
    activeAudioRef.current = playAudioWithLipSync(
      next.wavPath,
      (volume) => setMouthOpen(volume),
      (result) => {
        activeAudioRef.current = null;
        setAudioActive(false);
        setMouthOpen(0);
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
        processQueue();
      },
      () => {
        transitionSpeechPlayback("audio_started");
        next.callbacks.onStarted?.();
      },
      next.callbacks.onTimeUpdate,
    );
  }, [transitionSpeechPlayback]);

  const stopAudio = useCallback((reason: AudioStopReason = "replacement") => {
    queueRef.current = [];
    if (activeAudioRef.current) {
      transitionSpeechPlayback("stop_requested");
      activeAudioRef.current.stop(reason);
      activeAudioRef.current = null;
    }
    setAudioActive(false);
    setMouthOpen(0);
  }, [transitionSpeechPlayback]);

  const playWav = useCallback(
    (wavPath: string, callbacks: CompanionAudioPlaybackCallbacks = {}) => {
      queueRef.current.push({ wavPath, callbacks });
      processQueue();
    },
    [processQueue],
  );

  const hasActiveAudio = useCallback(() => activeAudioRef.current !== null, []);

  useEffect(() => () => stopAudio("unmount"), [stopAudio]);

  return {
    audioActive,
    mouthOpen,
    playWav,
    speechPhase,
    stopAudio,
    hasActiveAudio,
    transitionSpeechPlayback,
  };
};
