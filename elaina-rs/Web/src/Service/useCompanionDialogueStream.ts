import { useCallback, useEffect, useRef } from "react";
import { bubbleDurationForText, currentSpeechText, renderInteractionText } from "./dialogue";
import { hasVisibleDialogueText } from "./dialogueDisplayLanguage";
import { shouldApplyVoiceSyncReveal } from "./responseDisplayMode";
import { splitVoiceSyncSegments, voiceSyncRevealCounts } from "./voiceSyncReveal";
import type { EmotionDecorationStyle } from "./tts";
import type { CompanionBeat } from "./companionBeatEvents";

interface CompanionDialogueBubbles {
  resetBubble: () => void;
  scheduleBubbleHide: (durationMs?: number, fallbackText?: string) => void;
  setBubbleActionText: (text: string) => void;
  setBubbleText: (text: string) => void;
  setBubbleVisible: (visible: boolean) => void;
}

interface CompanionDialogueBubbles {
  resetBubble: () => void;
  scheduleBubbleHide: (durationMs?: number, fallbackText?: string) => void;
  setBubbleActionText: (text: string) => void;
  setBubbleText: (text: string) => void;
  setBubbleSubtitleText: (text: string) => void;
  setBubbleVisible: (visible: boolean) => void;
}

interface CompanionDialogueStreamOptions {
  bubbles: CompanionDialogueBubbles;
  interactionLanguage: string;
  setSubmissionLocked: (disabled: boolean) => void;
  setStatusText: (statusText: string) => void;
  ttsProvider?: string;
  ttsSpeechLanguage: string;
  voiceEnabled: boolean;
  responseDisplayMode?: string;
  displayPrimaryLanguage: string;
  displaySubtitleEnabled: boolean;
  displaySubtitleLanguage: string;
  emotionDecorationStyle: EmotionDecorationStyle;
}

interface FinishDialogueResult {
  didFinish: boolean;
  hasVoice: boolean;
  mood: string;
  speech: string;
}

export const useCompanionDialogueStream = ({
  bubbles,
  interactionLanguage,
  setSubmissionLocked,
  setStatusText,
  ttsProvider,
  ttsSpeechLanguage,
  voiceEnabled,
  responseDisplayMode = "voice_sync",
  displayPrimaryLanguage,
  displaySubtitleEnabled,
  displaySubtitleLanguage,
  emotionDecorationStyle,
}: CompanionDialogueStreamOptions) => {
  const idleTimerRef = useRef<number | null>(null);
  const finalizedRef = useRef(true);
  const zhRef = useRef("");
  const jaRef = useRef("");
  const enRef = useRef("");
  const beatSpeechRef = useRef<{ zh: string; ja: string; en: string } | null>(null);
  const moodRef = useRef("Normal");
  const actionRef = useRef("none");
  const currentTurnIdRef = useRef<string | null>(null);

  const pendingBubbleTextRef = useRef("");
  const pendingSegmentsRef = useRef<string[]>([]);
  const revealedSegmentsRef = useRef<string[]>([]);
  const pendingSubtitleTextRef = useRef("");
  const pendingSubtitleSegmentsRef = useRef<string[]>([]);
  const revealedSubtitleSegmentsRef = useRef<string[]>([]);
  const revealTimerRef = useRef<number | null>(null);

  const optionsRef = useRef({
    interactionLanguage,
    ttsProvider,
    ttsSpeechLanguage,
    voiceEnabled,
    responseDisplayMode,
    displayPrimaryLanguage,
    displaySubtitleEnabled,
    displaySubtitleLanguage,
    emotionDecorationStyle,
  });
  const turnOptionsRef = useRef(optionsRef.current);

  useEffect(() => {
    optionsRef.current = {
      interactionLanguage,
      ttsProvider,
      ttsSpeechLanguage,
      voiceEnabled,
      responseDisplayMode,
      displayPrimaryLanguage,
      displaySubtitleEnabled,
      displaySubtitleLanguage,
      emotionDecorationStyle,
    };
  }, [
    interactionLanguage,
    ttsProvider,
    ttsSpeechLanguage,
    voiceEnabled,
    responseDisplayMode,
    displayPrimaryLanguage,
    displaySubtitleEnabled,
    displaySubtitleLanguage,
    emotionDecorationStyle,
  ]);

  const clearIdleTimer = useCallback(() => {
    if (idleTimerRef.current) {
      clearTimeout(idleTimerRef.current);
      idleTimerRef.current = null;
    }
  }, []);

  const clearReveal = useCallback(() => {
    if (revealTimerRef.current) {
      clearTimeout(revealTimerRef.current);
      revealTimerRef.current = null;
    }
    pendingBubbleTextRef.current = "";
    pendingSegmentsRef.current = [];
    revealedSegmentsRef.current = [];
    pendingSubtitleTextRef.current = "";
    pendingSubtitleSegmentsRef.current = [];
    revealedSubtitleSegmentsRef.current = [];
  }, []);

  const beginStream = useCallback(
    (mood: string = "Normal", operationId?: string) => {
      finalizedRef.current = false;
      clearIdleTimer();
      clearReveal();
      zhRef.current = "";
      jaRef.current = "";
      enRef.current = "";
      beatSpeechRef.current = null;
      moodRef.current = mood;
      actionRef.current = "none";
      currentTurnIdRef.current = operationId || null;
      turnOptionsRef.current = { ...optionsRef.current };
      bubbles.resetBubble();
    },
    [bubbles, clearIdleTimer, clearReveal],
  );

  const renderCurrentBubble = useCallback(() => {
    // Only skip during active voice-sync streaming (before finish()).
    // When the stream is not active (finalizedRef is true — standalone
    // interactions like welcome bubble, hover greeting, part click),
    // always render the bubble immediately.
    if (!finalizedRef.current && shouldApplyVoiceSyncReveal(turnOptionsRef.current.responseDisplayMode)) {
      return;
    }
    const { text, subtitle } = renderInteractionText(
      turnOptionsRef.current.interactionLanguage,
      zhRef.current,
      jaRef.current,
      enRef.current,
      turnOptionsRef.current.displayPrimaryLanguage,
      turnOptionsRef.current.displaySubtitleEnabled,
      turnOptionsRef.current.displaySubtitleLanguage,
      turnOptionsRef.current.emotionDecorationStyle,
    );
    bubbles.setBubbleText(text);
    bubbles.setBubbleSubtitleText(subtitle || "");
    bubbles.setBubbleVisible(hasVisibleDialogueText(text, subtitle));
  }, [bubbles]);

  const appendBeat = useCallback((beat: CompanionBeat) => {
    const paragraph = (previous: string, next: string) => {
      const text = next.replace(/\r\n?/g, "\n").trim();
      if (!text) return previous;
      return previous ? `${previous}\n${text}` : text;
    };
    zhRef.current = paragraph(zhRef.current, beat.spokenZh);
    if (beat.speechLanguage === "ja") jaRef.current = paragraph(jaRef.current, beat.speech);
    if (beat.speechLanguage === "en") enRef.current = paragraph(enRef.current, beat.speech);
    const speech = beatSpeechRef.current ??= { zh: "", ja: "", en: "" };
    speech[beat.speechLanguage] = [speech[beat.speechLanguage], beat.speech.trim()].filter(Boolean).join(" ");
    renderCurrentBubble();
  }, [renderCurrentBubble]);

  const appendZh = useCallback(
    (text: string) => {
      zhRef.current += text;
      renderCurrentBubble();
    },
    [renderCurrentBubble],
  );

  const appendJa = useCallback(
    (text: string) => {
      jaRef.current += text;
      renderCurrentBubble();
    },
    [renderCurrentBubble],
  );

  const appendEn = useCallback(
    (text: string) => {
      enRef.current += text;
      renderCurrentBubble();
    },
    [renderCurrentBubble],
  );

  const replaceText = useCallback(
    (zh: string, ja: string, en: string = "") => {
      zhRef.current = zh;
      jaRef.current = ja;
      enRef.current = en;
      renderCurrentBubble();
    },
    [renderCurrentBubble],
  );

  const setAction = useCallback(
    (action: string) => {
      actionRef.current = action;
      bubbles.setBubbleActionText(action === "none" ? "" : action);
    },
    [bubbles],
  );

  const setMood = useCallback((mood: string) => {
    moodRef.current = mood;
  }, []);

  const scheduleIdleFinish = useCallback(
    (finish: () => void, durationMs: number = 2800) => {
      clearIdleTimer();
      idleTimerRef.current = window.setTimeout(finish, durationMs);
    },
    [clearIdleTimer],
  );

  const finish = useCallback(
    (speak: boolean = true): FinishDialogueResult => {
      if (finalizedRef.current) {
        return { didFinish: false, hasVoice: false, mood: moodRef.current, speech: "" };
      }

      finalizedRef.current = true;
      clearIdleTimer();
      setSubmissionLocked(false);
      setStatusText("ready");

      const { text: finalBubbleText, subtitle: finalBubbleSubtitleText } = renderInteractionText(
        turnOptionsRef.current.interactionLanguage,
        zhRef.current,
        jaRef.current,
        enRef.current,
        turnOptionsRef.current.displayPrimaryLanguage,
        turnOptionsRef.current.displaySubtitleEnabled,
        turnOptionsRef.current.displaySubtitleLanguage,
        turnOptionsRef.current.emotionDecorationStyle,
      );
      const speechSources = beatSpeechRef.current ?? { zh: zhRef.current, ja: jaRef.current, en: enRef.current };
      const speech = currentSpeechText(
        turnOptionsRef.current.ttsSpeechLanguage,
        speechSources.zh,
        speechSources.ja,
        speechSources.en,
        turnOptionsRef.current.ttsProvider,
      );
      const hasVoice = Boolean(speak && speech && turnOptionsRef.current.voiceEnabled);

      if (hasVisibleDialogueText(finalBubbleText, finalBubbleSubtitleText)) {
        const durationText = finalBubbleText || finalBubbleSubtitleText || "";
        const isVoiceSync =
          shouldApplyVoiceSyncReveal(turnOptionsRef.current.responseDisplayMode) && hasVoice;
        if (isVoiceSync) {
          pendingBubbleTextRef.current = finalBubbleText;
          pendingSegmentsRef.current = splitVoiceSyncSegments(finalBubbleText);
          revealedSegmentsRef.current = [];
          pendingSubtitleTextRef.current = finalBubbleSubtitleText || "";
          pendingSubtitleSegmentsRef.current = splitVoiceSyncSegments(pendingSubtitleTextRef.current);
          revealedSubtitleSegmentsRef.current = [];
        } else {
          bubbles.setBubbleText(finalBubbleText);
          bubbles.setBubbleSubtitleText(finalBubbleSubtitleText || "");
          bubbles.setBubbleVisible(true);
          if (!hasVoice) {
            bubbles.scheduleBubbleHide(bubbleDurationForText(durationText), durationText);
          }
        }
      }

      return { didFinish: true, hasVoice, mood: moodRef.current, speech };
    },
    [
      bubbles,
      clearIdleTimer,
      setSubmissionLocked,
      setStatusText,
    ],
  );

  const revealFullText = useCallback(() => {
    clearReveal();
    const { text: finalBubbleText, subtitle: finalBubbleSubtitleText } = renderInteractionText(
      turnOptionsRef.current.interactionLanguage,
      zhRef.current,
      jaRef.current,
      enRef.current,
      turnOptionsRef.current.displayPrimaryLanguage,
      turnOptionsRef.current.displaySubtitleEnabled,
      turnOptionsRef.current.displaySubtitleLanguage,
      turnOptionsRef.current.emotionDecorationStyle,
    );
    if (hasVisibleDialogueText(finalBubbleText, finalBubbleSubtitleText)) {
      const durationText = finalBubbleText || finalBubbleSubtitleText || "";
      bubbles.setBubbleText(finalBubbleText);
      bubbles.setBubbleSubtitleText(finalBubbleSubtitleText || "");
      bubbles.setBubbleVisible(true);
      bubbles.scheduleBubbleHide(bubbleDurationForText(durationText), durationText);
    }
  }, [bubbles, clearReveal]);

  const startReveal = useCallback((operationId: string) => {
    if (!shouldApplyVoiceSyncReveal(turnOptionsRef.current.responseDisplayMode)) return;
    if (!currentTurnIdRef.current || operationId !== currentTurnIdRef.current) {
      console.warn("Reveal ignored: operation ID mismatch", operationId, currentTurnIdRef.current);
      return;
    }

    clearReveal();

    const { text: finalBubbleText, subtitle: finalBubbleSubtitleText } = renderInteractionText(
      turnOptionsRef.current.interactionLanguage,
      zhRef.current,
      jaRef.current,
      enRef.current,
      turnOptionsRef.current.displayPrimaryLanguage,
      turnOptionsRef.current.displaySubtitleEnabled,
      turnOptionsRef.current.displaySubtitleLanguage,
      turnOptionsRef.current.emotionDecorationStyle,
    );
    if (!hasVisibleDialogueText(finalBubbleText, finalBubbleSubtitleText)) return;

    pendingBubbleTextRef.current = finalBubbleText;
    pendingSegmentsRef.current = splitVoiceSyncSegments(finalBubbleText);
    revealedSegmentsRef.current = [];

    pendingSubtitleTextRef.current = finalBubbleSubtitleText || "";
    pendingSubtitleSegmentsRef.current = splitVoiceSyncSegments(pendingSubtitleTextRef.current);
    revealedSubtitleSegmentsRef.current = [];

    let updated = false;
    if (pendingSegmentsRef.current.length > 0) {
      revealedSegmentsRef.current.push(pendingSegmentsRef.current.shift()!);
      updated = true;
    }
    if (pendingSubtitleSegmentsRef.current.length > 0) {
      revealedSubtitleSegmentsRef.current.push(pendingSubtitleSegmentsRef.current.shift()!);
      updated = true;
    }

    if (updated) {
      bubbles.setBubbleText(revealedSegmentsRef.current.join(""));
      bubbles.setBubbleSubtitleText(revealedSubtitleSegmentsRef.current.join(""));
      bubbles.setBubbleVisible(true);
    }
  }, [bubbles, clearReveal]);

  const updateRevealPacing = useCallback((operationId: string, currentTime: number, duration: number) => {
    if (!shouldApplyVoiceSyncReveal(turnOptionsRef.current.responseDisplayMode)) return;
    if (!currentTurnIdRef.current || operationId !== currentTurnIdRef.current) return;
    if (pendingSegmentsRef.current.length === 0 && pendingSubtitleSegmentsRef.current.length === 0) return;

    let updated = false;

    const segmentCount = revealedSegmentsRef.current.length + pendingSegmentsRef.current.length;
    const subtitleSegmentCount = revealedSubtitleSegmentsRef.current.length + pendingSubtitleSegmentsRef.current.length;
    const targetCounts = voiceSyncRevealCounts(segmentCount, subtitleSegmentCount, currentTime, duration);
    while (pendingSegmentsRef.current.length > 0 && revealedSegmentsRef.current.length < targetCounts.primary) {
      revealedSegmentsRef.current.push(pendingSegmentsRef.current.shift()!);
      updated = true;
    }

    while (pendingSubtitleSegmentsRef.current.length > 0 && revealedSubtitleSegmentsRef.current.length < targetCounts.subtitle) {
      revealedSubtitleSegmentsRef.current.push(pendingSubtitleSegmentsRef.current.shift()!);
      updated = true;
    }

    if (updated) {
      bubbles.setBubbleText(revealedSegmentsRef.current.join(""));
      bubbles.setBubbleSubtitleText(revealedSubtitleSegmentsRef.current.join(""));
    }
  }, [bubbles]);

  const markFinalized = useCallback(() => {
    finalizedRef.current = true;
  }, []);

  const clearTurnIdentity = useCallback(() => {
    currentTurnIdRef.current = null;
  }, []);

  const currentText = useCallback(() => {
    return zhRef.current || jaRef.current || enRef.current;
  }, []);

  return {
    appendBeat,
    appendJa,
    appendZh,
    appendEn,
    beginStream,
    clearIdleTimer,
    clearTurnIdentity,
    currentText,
    finish,
    markFinalized,
    replaceText,
    scheduleIdleFinish,
    setAction,
    setMood,
    revealFullText,
    startReveal,
    updateRevealPacing,
    clearReveal,
    getCurrentTurnId: () => currentTurnIdRef.current,
  };
};
