import { commandBus } from "./commandBus";

const LEGACY_BACKEND_URL = "http://127.0.0.1:8000";

interface CompanionVoiceAudio {
  playWav: (wavPath: string, onEnded?: () => void) => void;
  stopAudio: () => void;
}

interface UseCompanionVoiceParams {
  audio: CompanionVoiceAudio;
  ensureCurrentTtsServiceReady: () => Promise<unknown>;
  setStatusText: (statusText: string) => void;
  showSystemNotice: (text: string, durationMs?: number) => void;
  voiceEnabled: boolean;
}

export const useCompanionVoice = ({
  audio,
  ensureCurrentTtsServiceReady,
  setStatusText,
  showSystemNotice,
  voiceEnabled,
}: UseCompanionVoiceParams) => {
  const speakText = async (text: string, moodName: string) => {
    if (!voiceEnabled) return;

    audio.stopAudio();

    try {
      setStatusText("synthesizing");
      await ensureCurrentTtsServiceReady();
      await commandBus.synthesizeSpeech(text, moodName);
    } catch (err) {
      console.error("Rust TTS invoke failed, trying legacy server:", err);
      showSystemNotice(`语音合成服务不可用：${String(err)}`, 8000);
      try {
        const res = await fetch(`${LEGACY_BACKEND_URL}/api/tts`, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ text, mood: moodName }),
        });

        if (!res.ok) throw new Error("TTS endpoint error");
        const data = await res.json();

        if (data.wav_path) {
          setStatusText("speaking");
          audio.playWav(data.wav_path, () => setStatusText("ready"));
        } else {
          setStatusText("ready");
        }
      } catch (fallbackErr) {
        console.error("TTS failed:", fallbackErr);
        setStatusText("ready");
      }
    }
  };

  return {
    speakText,
  };
};
