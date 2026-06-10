import { useEffect, useRef } from "react";
import { getRandomDialogue, getRandomHoverGreeting, getRandomLongHoverGreeting } from "../dialogues";
import { commandBus } from "./commandBus";
import type { RuntimeConfig } from "./tts";
import type { AudioStopReason } from "./audio";
import { shouldArmLongHoverGreeting } from "./hoverGreetingPolicy";
import type { CompanionAudioPlaybackCallbacks } from "./useCompanionAudio";
import { getRandomOpening, findAuthoritativeMatch, warmupOpeningPool } from "./openingGenerator";

interface CompanionInteractionAudio {
  playWav: (wavPath: string, callbacks?: CompanionAudioPlaybackCallbacks) => void;
  stopAudio: (reason?: AudioStopReason) => void;
}

interface CompanionInteractionBubbles {
  clearBubbleTimer: () => void;
  showBubble: (text: string, durationMs?: number) => void;
}

interface CompanionInteractionStream {
  beginStream: (mood?: string) => void;
  replaceText: (zh: string, ja: string, en?: string) => void;
}

interface UseCompanionInteractionsParams {
  audio: CompanionInteractionAudio;
  bubbles: CompanionInteractionBubbles;
  dialogueStream: CompanionInteractionStream;
  submissionLocked: boolean;
  intimacy: number;
  runtimeConfig: RuntimeConfig | null;
  showPlatform: boolean;
  statusText: string;
  voiceEnabled: boolean;
  windowHovered: boolean;
  scheduleBubbleHide: (durationMs?: number) => void;
  setCurrentMood: (mood: string) => void;
  setIntimacy: (intimacy: number) => void;
  setMascotMood: (mood: string) => void;
  setMotionGroup: (motionGroup: string) => void;
  setStatusText: (statusText: string) => void;
  speakText: (text: string, moodName: string) => Promise<void>;
}

export const useCompanionInteractions = ({
  audio,
  bubbles,
  dialogueStream,
  submissionLocked,
  intimacy,
  runtimeConfig,
  showPlatform,
  statusText,
  voiceEnabled,
  windowHovered,
  scheduleBubbleHide,
  setCurrentMood,
  setIntimacy,
  setMascotMood,
  setMotionGroup,
  setStatusText,
  speakText,
}: UseCompanionInteractionsParams) => {
  const longHoverGreetingShownRef = useRef(false);

  const playVoiceFile = (wavPath: string) => {
    if (!voiceEnabled) return;
    setStatusText("speaking");
    bubbles.clearBubbleTimer();
    audio.playWav(wavPath, {
      onCompleted: () => {
        setStatusText("ready");
        scheduleBubbleHide(1500);
      },
      onFailed: () => {
        setStatusText("ready");
        scheduleBubbleHide(1500);
      },
      onStopped: () => {
        setStatusText("ready");
        scheduleBubbleHide(1500);
      },
    });
  };

  const playInteractiveVoice = async (partName: string, dialogueKey?: string) => {
    try {
      const voice = await commandBus.resolveInteractiveVoice(partName, dialogueKey, intimacy);
      playVoiceFile(voice.wav_path);
    } catch (err) {
      console.warn("No pre-recorded interaction voice found:", err);
      setStatusText("ready");
    }
  };

  const handlePartClick = async (partName: string) => {
    audio.stopAudio("replacement");

    if (partName === "head" || partName === "body") {
      const dialogue = getRandomDialogue(partName, intimacy);

      setMotionGroup(dialogue.motion);
      setMascotMood(dialogue.mood);
      setCurrentMood(dialogue.mood);

      dialogueStream.replaceText(dialogue.zh, dialogue.ja);
      scheduleBubbleHide(8000);

      void playInteractiveVoice(partName, dialogue.key);

      try {
        const increment = partName.toLowerCase().includes("face") || partName.includes("脸") ? 0.2 : 0.1;
        const next = await commandBus.updateIntimacy(increment);
        setIntimacy(next);
      } catch (err) {
        // Background intimacy sync is best-effort; the visible interaction already happened.
      }
    }
  };

  const triggerHoverGreeting = () => {
    const greeting = getRandomHoverGreeting();
    setMascotMood(greeting.mood);
    setCurrentMood(greeting.mood);
    setMotionGroup(greeting.motion);
    dialogueStream.replaceText(greeting.zh, greeting.ja);
    scheduleBubbleHide(6000);
    void playInteractiveVoice("idle");
  };

  const showWelcomeBubble = (prechosenLine?: string) => {
    // Lazy-init the opening pool (authoritative + template-generated, cached in memory)
    warmupOpeningPool(30);

    let chosen = prechosenLine
      ? (findAuthoritativeMatch(prechosenLine) ?? getRandomOpening())
      : getRandomOpening();

    const voiceLang = runtimeConfig?.companion.tts_speech_language ?? 'ja';
    const voiceText = voiceLang === 'en' ? chosen.en
      : voiceLang === 'zh' ? chosen.zh
      : chosen.ja;

    dialogueStream.replaceText(chosen.zh, chosen.ja, chosen.en);
    scheduleBubbleHide(12000);
    if (voiceEnabled) {
      void speakText(voiceText, chosen.mood);
    }
  };

  useEffect(() => {
    const intervalMinutes = runtimeConfig?.companion.roast.intervalMinutes ?? 0;
    if (!runtimeConfig?.companion.proactive_companion || intervalMinutes <= 0 || showPlatform) return;
    const timer = window.setInterval(() => {
      if (submissionLocked || statusText !== "ready") return;
      dialogueStream.beginStream("Teasing");
      setStatusText("thinking");
      void commandBus
        .sendDialogueText(
          `请进行一次定时围观吐槽，风格=${runtimeConfig.companion.roast.style}，长度=${runtimeConfig.companion.roast.length}。不要等待用户提问，直接评价当前状态或桌面陪伴氛围。`,
        )
        .catch((err) => {
          setStatusText("ready");
          console.error("Timed roast failed:", err);
        });
    }, intervalMinutes * 60_000);
    return () => window.clearInterval(timer);
  }, [runtimeConfig, submissionLocked, statusText, showPlatform]);

  useEffect(() => {
    if (!windowHovered || showPlatform) {
      longHoverGreetingShownRef.current = false;
      return;
    }
    if (
      !shouldArmLongHoverGreeting(
        windowHovered,
        showPlatform,
        longHoverGreetingShownRef.current,
      )
    ) {
      return;
    }

    const timer = window.setTimeout(() => {
      if (statusText === "ready" && !submissionLocked) {
        longHoverGreetingShownRef.current = true;
        const greeting = getRandomLongHoverGreeting();
        if (greeting) {
          setMascotMood(greeting.mood);
          setCurrentMood(greeting.mood);
          setMotionGroup(greeting.motion);
          dialogueStream.replaceText(greeting.zh, greeting.ja);
          scheduleBubbleHide(8000);
          void playInteractiveVoice("idle");
        }
      }
    }, 3500);

    return () => window.clearTimeout(timer);
  }, [windowHovered, statusText, submissionLocked, showPlatform]);

  return {
    handlePartClick,
    showWelcomeBubble,
    triggerHoverGreeting,
  };
};
