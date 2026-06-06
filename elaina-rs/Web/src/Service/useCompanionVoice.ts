import { commandBus } from "./commandBus";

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
  const speakText = async (text: string, moodName: string, turnId?: string, voiceLanguage?: string) => {
    if (!voiceEnabled) return;

    audio.stopAudio();

    try {
      setStatusText("synthesizing");
      await ensureCurrentTtsServiceReady();
      await commandBus.synthesizeSpeech(text, moodName, turnId, voiceLanguage);
    } catch (err) {
      console.error("TTS synthesis failed:", err);
      showSystemNotice(`语音合成失败：${String(err)}`, 8000);
      setStatusText("ready");
    }
  };

  return {
    speakText,
  };
};
