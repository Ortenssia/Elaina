import { convertFileSrc as tauriConvertFileSrc } from "@tauri-apps/api/core";

export interface AudioPlaybackHandle {
  stop: (reason?: AudioStopReason) => void;
}

export type AudioStopReason =
  | "polite_stop"
  | "replacement"
  | "voice_disabled"
  | "window_change"
  | "input_media"
  | "speech_cancelled"
  | "unmount";

export type AudioPlaybackResult =
  | { status: "completed" }
  | { status: "stopped"; reason: AudioStopReason }
  | { status: "failed"; error: unknown };

let sharedAudioContext: AudioContext | null = null;

const getAudioContext = () => {
  if (!sharedAudioContext) {
    sharedAudioContext = new (window.AudioContext || (window as any).webkitAudioContext)();
  }
  return sharedAudioContext;
};

const normalizeAudioPath = (path: string) => tauriConvertFileSrc(path.replace(/\\/g, "/"));

export const installAudioGestureUnlock = () => {
  const handleGesture = () => {
    if (sharedAudioContext && sharedAudioContext.state === "suspended") {
      void sharedAudioContext.resume();
    }
  };
  window.addEventListener("click", handleGesture);
  window.addEventListener("pointerdown", handleGesture);
  return () => {
    window.removeEventListener("click", handleGesture);
    window.removeEventListener("pointerdown", handleGesture);
  };
};

export async function blobTo16kPcm(blob: Blob): Promise<Uint8Array> {
  const arrayBuffer = await blob.arrayBuffer();
  const audioContext = new (window.AudioContext || (window as any).webkitAudioContext)();
  const decoded = await audioContext.decodeAudioData(arrayBuffer.slice(0));
  const input = decoded.getChannelData(0);
  const ratio = decoded.sampleRate / 16000;
  const outputLength = Math.floor(input.length / ratio);
  const pcm = new Int16Array(outputLength);

  for (let i = 0; i < outputLength; i++) {
    const sourceIndex = Math.min(input.length - 1, Math.floor(i * ratio));
    const sample = Math.max(-1, Math.min(1, input[sourceIndex]));
    pcm[i] = sample < 0 ? sample * 0x8000 : sample * 0x7fff;
  }

  await audioContext.close();
  return new Uint8Array(pcm.buffer);
}

export const playAudioWithLipSync = (
  wavPath: string,
  onVolumeChange: (vol: number) => void,
  onSettled: (result: AudioPlaybackResult) => void,
  onStart?: () => void,
  onTimeUpdate?: (currentTime: number, duration: number) => void,
): AudioPlaybackHandle => {
  const audio = new Audio();
  audio.crossOrigin = "anonymous";
  audio.src = normalizeAudioPath(wavPath);

  const audioContext = getAudioContext();
  if (audioContext.state === "suspended") {
    void audioContext.resume();
  }

  const source = audioContext.createMediaElementSource(audio);
  const analyser = audioContext.createAnalyser();
  analyser.fftSize = 256;
  source.connect(analyser);
  analyser.connect(audioContext.destination);

  const bufferLength = analyser.frequencyBinCount;
  const dataArray = new Uint8Array(bufferLength);
  let animId = 0;
  let finalized = false;

  const settle = (result: AudioPlaybackResult) => {
    if (finalized) return;
    finalized = true;
    cancelAnimationFrame(animId);
    audio.onplay = null;
    audio.ontimeupdate = null;
    audio.onended = null;
    audio.onerror = null;
    source.disconnect();
    analyser.disconnect();
    onVolumeChange(0);
    onSettled(result);
  };

  const checkVolume = () => {
    analyser.getByteTimeDomainData(dataArray);
    let sum = 0;
    for (let i = 0; i < bufferLength; i++) {
      const val = (dataArray[i] - 128) / 128.0;
      sum += val * val;
    }
    const rms = Math.sqrt(sum / bufferLength);
    // Smooth power curve mapping without sudden step thresholds
    let targetMouth = Math.min(1.0, Math.pow(Math.max(0.0, (rms - 0.005) * 25.0), 0.8));
    if (targetMouth < 0.02) targetMouth = 0.0;
    onVolumeChange(targetMouth);
    if (onTimeUpdate && Number.isFinite(audio.duration) && audio.duration > 0) {
      onTimeUpdate(audio.currentTime, audio.duration);
    }
    animId = requestAnimationFrame(checkVolume);
  };

  audio.onplay = () => {
    if (audioContext.state === "suspended") {
      void audioContext.resume();
    }
    onStart?.();
    checkVolume();
  };
  audio.onended = () => settle({ status: "completed" });
  audio.onerror = () => {
    settle({
      status: "failed",
      error: new Error(`Audio element failed to play ${wavPath}`),
    });
  };
  audio.play().catch((e) => {
    console.error("Audio playback error:", e);
    settle({ status: "failed", error: e });
  });

  return {
    stop: (reason = "replacement") => {
      audio.pause();
      settle({ status: "stopped", reason });
    },
  };
};
