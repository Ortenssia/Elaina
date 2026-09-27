import { useEffect, useRef, useState } from "react";
import { commandBus, dispatchProtocolPayload } from "./commandBus";
import { readAudioSurfaceOwner, subscribeAudioSurfaceOwner } from "./audioSurfaceLease";
import { createWaitingSpeech, type WaitingSpeechLanguage } from "./waitingSpeech";
import { isJapaneseOnlyTtsProvider, ttsServiceIdForProvider, type RuntimeConfig } from "./tts";
import type { useCompanionAudio } from "./useCompanionAudio";

interface Options {
  audio: ReturnType<typeof useCompanionAudio>;
  config: RuntimeConfig | null;
  voiceEnabled: boolean;
  statusText: string;
  wardrobeIdentity: string;
}

export function useCompanionWaitingSpeech(options: Options) {
  const [bubble, setBubble] = useState<{ text: string; subtitle: string } | null>(null);
  const current = useRef(options);
  current.current = options;
  const controller = useRef<ReturnType<typeof createWaitingSpeech> | null>(null);
  const language: WaitingSpeechLanguage = isJapaneseOnlyTtsProvider(options.config?.tts_primary.provider)
    ? "ja"
    : options.config?.companion.tts_speech_language === "en" ? "en"
      : options.config?.companion.tts_speech_language === "zh" ? "zh" : "ja";
  const identity = options.config ? JSON.stringify([
    options.config.tts_primary, language, options.wardrobeIdentity,
    options.config.companion.session_id,
  ]) : "";
  const available = () => Boolean(current.current.config && current.current.voiceEnabled
    && readAudioSurfaceOwner() === "companion");
  const canPrepare = () => available() && current.current.statusText === "ready"
    && !current.current.audio.hasActiveAudio();

  useEffect(() => {
    const speech = createWaitingSpeech({
      now: Date.now,
      setTimer: (callback, delay) => window.setTimeout(callback, delay),
      clearTimer: (timer) => window.clearTimeout(timer),
      available,
      canPrepare,
      playbackIntent: () => current.current.audio.currentPlaybackIntent(),
      prepare: async (text, cueLanguage) => {
        const config = current.current.config!;
        const wardrobe = current.current.wardrobeIdentity;
        const statuses = await commandBus.getTtsServiceStatus();
        if (!canPrepare() || current.current.config !== config
          || current.current.wardrobeIdentity !== wardrobe) return "";
        const service = ttsServiceIdForProvider(config.tts_primary.provider);
        if (!statuses.some((entry) => entry.service === service && entry.online)) return "";
        const result = await dispatchProtocolPayload<{ wav_path: string }>(
          "service.tts", "speech_synthesize", {
            text, mood: "Normal", language: cueLanguage,
            provider: config.tts_primary.provider, model: config.tts_primary.model,
          },
        );
        return result.wav_path;
      },
      play: (path, turnId, onStarted, onSettled) => current.current.audio.playWaitingCue(path, {
        turnId, onStarted, onCompleted: onSettled, onStopped: onSettled, onFailed: onSettled,
      }),
      cancelPlayback: (finishStarted) => current.current.audio.cancelWaitingCue(finishStarted),
      show: (phrase) => {
        const { config } = current.current;
        const primary = config?.companion.display_primary_language;
        const secondary = config?.companion.display_subtitle_language;
        const text = (key: string | undefined) => key === "ja" ? phrase.ja : key === "en" ? phrase.en : phrase.zh;
        setBubble({ text: text(primary), subtitle:
          config?.companion.display_subtitle_enabled && secondary !== primary ? text(secondary) : "" });
      },
      clear: () => setBubble(null),
    });
    controller.current = speech;
    const unsubscribe = subscribeAudioSurfaceOwner(() => {
      if (readAudioSurfaceOwner() !== "companion") speech.cancel();
      speech.refresh();
    });
    return () => { unsubscribe(); speech.dispose(); controller.current = null; };
  }, []);

  useEffect(() => { controller.current?.configure(identity, language); }, [identity, language]);
  useEffect(() => {
    if (!options.voiceEnabled) controller.current?.cancel();
    // "ready" also occurs between final reply text and its synthesized voice,
    // so it only retires a turn that never produced reply text.
    else if (options.statusText === "ready") controller.current?.idle();
    controller.current?.refresh();
  }, [options.voiceEnabled, options.statusText, options.audio.audioActive]);

  return {
    bubble,
    begin: (turnId: string) => controller.current?.begin(turnId),
    textArrived: () => controller.current?.textArrived(),
    speechStarted: () => controller.current?.speechStarted(),
    answerReady: () => controller.current?.answerReady(),
    cancel: () => controller.current?.cancel(),
  };
}
