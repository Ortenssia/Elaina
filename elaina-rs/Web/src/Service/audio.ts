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
const PLAYBACK_START_TIMEOUT_MS = 8000;
const PLAYBACK_STALL_TIMEOUT_MS = 15000;

const getAudioContext = () => {
  if (!sharedAudioContext) {
    sharedAudioContext = new (window.AudioContext || (window as any).webkitAudioContext)();
  }
  return sharedAudioContext;
};

const normalizeAudioPath = (path: string) => tauriConvertFileSrc(path.replace(/\\/g, "/"));

export const installAudioGestureUnlock = () => {
  const handleGesture = () => {
    try {
      const audioContext = getAudioContext();
      if (audioContext.state === "running") return;
      void audioContext.resume().catch((error) => {
        console.warn("Audio context unlock failed:", error);
      });
    } catch (error) {
      console.warn("Audio context could not be created:", error);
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
  try {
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

    return new Uint8Array(pcm.buffer);
  } finally {
    if (audioContext.state !== "closed") {
      await audioContext.close().catch(() => {});
    }
  }
}

export const playAudioWithLipSync = (
  wavPath: string,
  onVolumeChange: (vol: number, form?: number) => void,
  onSettled: (result: AudioPlaybackResult) => void,
  onStart?: () => void,
  onTimeUpdate?: (currentTime: number, duration: number) => void,
  onBuffering?: () => void,
): AudioPlaybackHandle => {
  const audio = new Audio();
  audio.crossOrigin = "anonymous";
  audio.src = normalizeAudioPath(wavPath);

  const audioContext = getAudioContext();
  const source = audioContext.createMediaElementSource(audio);
  const analyser = audioContext.createAnalyser();
  analyser.fftSize = 256;
  source.connect(analyser);
  analyser.connect(audioContext.destination);

  const bufferLength = analyser.frequencyBinCount;
  const dataArray = new Uint8Array(bufferLength);
  const freqArray = new Uint8Array(bufferLength);
  const hasFrequencyData = typeof analyser.getByteFrequencyData === "function";
  let smoothedForm = 0;
  let animId = 0;
  let finalized = false;
  let playbackStarted = false;
  let playbackStartTimer: number | null = null;
  let playbackStallTimer: number | null = null;

  const settle = (result: AudioPlaybackResult) => {
    if (finalized) return;
    finalized = true;
    if (playbackStartTimer !== null) {
      window.clearTimeout(playbackStartTimer);
      playbackStartTimer = null;
    }
    if (playbackStallTimer !== null) {
      window.clearTimeout(playbackStallTimer);
      playbackStallTimer = null;
    }
    cancelAnimationFrame(animId);
    audio.onplaying = null;
    audio.onwaiting = null;
    audio.onstalled = null;
    audio.ontimeupdate = null;
    audio.onended = null;
    audio.onerror = null;
    if (result.status !== "completed" && typeof audio.pause === "function") {
      audio.pause();
    }
    if (typeof audio.removeAttribute === "function") {
      audio.removeAttribute("src");
    } else {
      audio.src = "";
    }
    if (typeof audio.load === "function") {
      audio.load();
    }
    source.disconnect();
    analyser.disconnect();
    audioContext.removeEventListener("statechange", handleContextStateChange);
    onVolumeChange(0, 0);
    onSettled(result);
  };

  const handleContextStateChange = () => {
    if (playbackStarted && audioContext.state !== "running") {
      settle({ status: "failed", error: new Error("音频输出中断") });
    }
  };
  audioContext.addEventListener("statechange", handleContextStateChange);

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
    let targetForm = 0;
    if (targetMouth > 0.02 && hasFrequencyData) {
      analyser.getByteFrequencyData(freqArray);
      const nyquist = (audioContext.sampleRate || 48000) / 2;
      const binHz = nyquist / Math.max(bufferLength, 1);
      let low = 0;
      let mid = 0;
      let high = 0;
      for (let i = 1; i < bufferLength; i++) {
        const hz = i * binHz;
        const mag = freqArray[i];
        if (hz < 850) low += mag;
        else if (hz < 2100) mid += mag;
        else if (hz < 5200) high += mag;
      }
      const total = low + mid + high;
      if (total > 12) {
        const rawForm = ((high * 1.35 - low * 0.92) / total) * 2.2;
        targetForm = Math.max(-1, Math.min(1, rawForm));
      }
    }
    smoothedForm += (targetForm - smoothedForm) * 0.34;
    onVolumeChange(targetMouth, targetMouth > 0.02 ? smoothedForm : 0);
    if (onTimeUpdate && Number.isFinite(audio.duration) && audio.duration > 0) {
      onTimeUpdate(audio.currentTime, audio.duration);
    }
    animId = requestAnimationFrame(checkVolume);
  };

  audio.onplaying = () => {
    if (finalized) return;
    if (audioContext.state !== "running") {
      settle({ status: "failed", error: new Error("音频输出尚未就绪") });
      return;
    }
    if (playbackStartTimer !== null) {
      window.clearTimeout(playbackStartTimer);
      playbackStartTimer = null;
    }
    if (playbackStallTimer !== null) {
      window.clearTimeout(playbackStallTimer);
      playbackStallTimer = null;
    }
    playbackStarted = true;
    onStart?.();
    if (animId === 0) checkVolume();
  };
  audio.onwaiting = audio.onstalled = () => {
    if (finalized) return;
    onBuffering?.();
    if (!playbackStarted) return;
    cancelAnimationFrame(animId);
    animId = 0;
    if (playbackStallTimer !== null) window.clearTimeout(playbackStallTimer);
    playbackStallTimer = window.setTimeout(() => {
      settle({ status: "failed", error: new Error("音频缓冲超时") });
    }, PLAYBACK_STALL_TIMEOUT_MS);
  };
  audio.onended = () => settle({ status: "completed" });
  audio.onerror = () => {
    settle({
      status: "failed",
      error: new Error("音频文件无法播放"),
    });
  };
  playbackStartTimer = window.setTimeout(() => {
    settle({ status: "failed", error: new Error("音频启动超时") });
  }, PLAYBACK_START_TIMEOUT_MS);
  void (async () => {
    try {
      if (audioContext.state !== "running") await audioContext.resume();
      if (finalized) return;
      if (audioContext.state !== "running") {
        throw new Error("音频输出尚未就绪");
      }
      await audio.play();
    } catch (error) {
      console.error("Audio playback error:", error);
      settle({ status: "failed", error });
    }
  })();

  return {
    stop: (reason = "replacement") => {
      audio.pause();
      settle({ status: "stopped", reason });
    },
  };
};
