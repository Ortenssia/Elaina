import { useCallback, useEffect, useRef, useState } from "react";
import { playAudioWithLipSync, type AudioPlaybackHandle } from "./audio";

export const useCompanionAudio = () => {
  const activeAudioRef = useRef<AudioPlaybackHandle | null>(null);
  const queueRef = useRef<{ wavPath: string; onDone?: () => void; onStart?: () => void }[]>([]);
  const [mouthOpen, setMouthOpen] = useState(0.0);

  const processQueue = useCallback(() => {
    if (activeAudioRef.current !== null || queueRef.current.length === 0) return;

    const next = queueRef.current.shift();
    if (!next) return;

    activeAudioRef.current = playAudioWithLipSync(
      next.wavPath,
      (volume) => setMouthOpen(volume),
      () => {
        activeAudioRef.current = null;
        setMouthOpen(0);
        next.onDone?.();
        processQueue();
      },
      next.onStart,
    );
  }, []);

  const stopAudio = useCallback(() => {
    queueRef.current = [];
    if (activeAudioRef.current) {
      activeAudioRef.current.stop();
      activeAudioRef.current = null;
    }
    setMouthOpen(0);
  }, []);

  const playWav = useCallback(
    (wavPath: string, onDone?: () => void, onStart?: () => void) => {
      queueRef.current.push({ wavPath, onDone, onStart });
      processQueue();
    },
    [processQueue],
  );

  const hasActiveAudio = useCallback(() => activeAudioRef.current !== null, []);

  useEffect(() => stopAudio, [stopAudio]);

  return {
    mouthOpen,
    playWav,
    stopAudio,
    hasActiveAudio,
  };
};
