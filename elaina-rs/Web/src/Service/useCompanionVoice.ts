import { commandBus } from "./commandBus";
import type { SpeechPlaybackEvent } from "./speechPlaybackLifecycle";
import { readAudioSurfaceOwner } from "./audioSurfaceLease";

interface CompanionVoiceAudio {
  beginPlaybackIntent: () => number;
  clearExpectedSpeech: (speechId: string) => void;
  expectSpeech: (speechId: string, intentEpoch: number) => boolean;
  isPlaybackIntentCurrent: (intentEpoch: number) => boolean;
  transitionSpeechPlayback: (event: SpeechPlaybackEvent) => void;
}

interface UseCompanionVoiceParams {
  audio: CompanionVoiceAudio;
  setStatusText: (statusText: string) => void;
  showSystemNotice: (text: string, durationMs?: number) => void;
  voiceEnabled: boolean;
  sessionId: string;
}

export const useCompanionVoice = ({
  audio,
  setStatusText,
  showSystemNotice,
  voiceEnabled,
  sessionId,
}: UseCompanionVoiceParams) => {
  const speakText = async (text: string, moodName: string, turnId?: string, voiceLanguage?: string) => {
    if (!voiceEnabled || readAudioSurfaceOwner() !== "companion") return false;

    const intentEpoch = audio.beginPlaybackIntent();
    let speechId: string | null = null;

    try {
      audio.transitionSpeechPlayback("synthesis_started");
      setStatusText("synthesizing");
      // Rust resolves cached audio before acquiring a live model. A frontend
      // readiness barrier would force cached greetings through cold startup.
      const intentCurrent = audio.isPlaybackIntentCurrent(intentEpoch);
      if (readAudioSurfaceOwner() !== "companion" || !intentCurrent) {
        if (intentCurrent) {
          audio.transitionSpeechPlayback("playback_stopped");
          setStatusText("ready");
        }
        return false;
      }
      const route = turnId
        ? { sessionId, scope: "dialogue" as const, turnId }
        : { sessionId, scope: "standalone" as const };
      const handle = commandBus.startSpeechSynthesisTracked(
        text,
        moodName,
        route,
        voiceLanguage,
        (preparedSpeechId) => {
          if (!audio.expectSpeech(preparedSpeechId, intentEpoch)) {
            throw new Error("Companion speech intent was replaced before dispatch");
          }
          speechId = preparedSpeechId;
        },
      );
      await handle.completion;
      return true;
    } catch (err) {
      if (speechId) audio.clearExpectedSpeech(speechId);
      if (!audio.isPlaybackIntentCurrent(intentEpoch)) return false;
      audio.transitionSpeechPlayback("playback_failed");
      console.error("TTS synthesis failed:", err);
      showSystemNotice(`语音合成失败：${String(err)}`, 8000);
      setStatusText("ready");
      return false;
    }
  };

  return {
    speakText,
  };
};
