import { useCallback, useEffect, useRef, useState } from "react";
import { playAudioWithLipSync, type AudioPlaybackHandle } from "./audio";

export const useCompanionAudio = () => {
  const activeAudioRef = useRef<AudioPlaybackHandle | null>(null);
  const [mouthOpen, setMouthOpen] = useState(0.0);

  const stopAudio = useCallback(() => {
    if (activeAudioRef.current) {
      activeAudioRef.current.stop();
      activeAudioRef.current = null;
    }
    setMouthOpen(0);
  }, []);

  const playWav = useCallback(
    (wavPath: string, onDone?: () => void) => {
      stopAudio();
      activeAudioRef.current = playAudioWithLipSync(
        wavPath,
        (volume) => setMouthOpen(volume),
        () => {
          activeAudioRef.current = null;
          setMouthOpen(0);
          onDone?.();
        },
      );
    },
    [stopAudio],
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
