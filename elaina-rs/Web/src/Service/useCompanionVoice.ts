import { commandBus } from "./commandBus";
import type { AudioStopReason } from "./audio";
import type { SpeechPlaybackEvent } from "./speechPlaybackLifecycle";

interface CompanionVoiceAudio {
  stopAudio: (reason?: AudioStopReason) => void;
  transitionSpeechPlayback: (event: SpeechPlaybackEvent) => void;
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

    audio.stopAudio("replacement");

    try {
      audio.transitionSpeechPlayback("synthesis_started");
      setStatusText("synthesizing");
      await ensureCurrentTtsServiceReady();
      await commandBus.synthesizeSpeech(text, moodName, turnId, voiceLanguage);
    } catch (err) {
      audio.transitionSpeechPlayback("playback_failed");
      console.error("TTS synthesis failed:", err);
      showSystemNotice(`语音合成失败：${String(err)}`, 8000);
      setStatusText("ready");
    }
  };

  return {
    speakText,
  };
};
