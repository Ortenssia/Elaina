import { useCallback, useEffect, useRef } from "react";
import { bubbleDurationForText, currentSpeechText, renderInteractionText } from "./dialogue";
import { shouldApplyVoiceSyncReveal } from "./responseDisplayMode";

interface CompanionDialogueBubbles {
  resetBubble: () => void;
  scheduleBubbleHide: (durationMs?: number, fallbackText?: string) => void;
  setBubbleActionText: (text: string) => void;
  setBubbleText: (text: string) => void;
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
}

interface FinishDialogueResult {
  didFinish: boolean;
  hasVoice: boolean;
  mood: string;
  speech: string;
}

const splitIntoSegments = (text: string): string[] => {
  const regex = /[^。！？!?\n\r]+[。！？!?\n\r]*/g;
  const matches = text.match(regex);
  if (!matches) return [text];
  return matches.map((m) => m.trim()).filter(Boolean);
};

export const useCompanionDialogueStream = ({
  bubbles,
  interactionLanguage,
  setSubmissionLocked,
  setStatusText,
  ttsProvider,
  ttsSpeechLanguage,
  voiceEnabled,
  responseDisplayMode = "instant",
}: CompanionDialogueStreamOptions) => {
  const idleTimerRef = useRef<number | null>(null);
  const finalizedRef = useRef(true);
  const zhRef = useRef("");
  const jaRef = useRef("");
  const moodRef = useRef("Normal");
  const actionRef = useRef("none");
  const currentTurnIdRef = useRef<string | null>(null);

  const pendingBubbleTextRef = useRef("");
  const pendingSegmentsRef = useRef<string[]>([]);
  const revealedSegmentsRef = useRef<string[]>([]);
  const revealTimerRef = useRef<number | null>(null);

  const optionsRef = useRef({
    interactionLanguage,
    ttsProvider,
    ttsSpeechLanguage,
    voiceEnabled,
    responseDisplayMode,
  });

  useEffect(() => {
    optionsRef.current = {
      interactionLanguage,
      ttsProvider,
      ttsSpeechLanguage,
      voiceEnabled,
      responseDisplayMode,
    };
  }, [interactionLanguage, ttsProvider, ttsSpeechLanguage, voiceEnabled, responseDisplayMode]);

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
  }, []);

  const beginStream = useCallback(
    (mood: string = "Normal", operationId?: string) => {
      finalizedRef.current = false;
      clearIdleTimer();
      clearReveal();
      zhRef.current = "";
      jaRef.current = "";
      moodRef.current = mood;
      actionRef.current = "none";
      currentTurnIdRef.current = operationId || null;
      bubbles.resetBubble();
    },
    [bubbles, clearIdleTimer, clearReveal],
  );

  const renderCurrentBubble = useCallback(() => {
    if (shouldApplyVoiceSyncReveal(optionsRef.current.responseDisplayMode)) {
      return;
    }
    const text = renderInteractionText(
      optionsRef.current.interactionLanguage,
      zhRef.current,
      jaRef.current,
    );
    bubbles.setBubbleText(text);
    bubbles.setBubbleVisible(true);
  }, [bubbles]);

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

  const replaceText = useCallback(
    (zh: string, ja: string) => {
      zhRef.current = zh;
      jaRef.current = ja;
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

      const finalBubbleText = renderInteractionText(
        optionsRef.current.interactionLanguage,
        zhRef.current,
        jaRef.current,
      );
      const speech = currentSpeechText(
        optionsRef.current.ttsSpeechLanguage,
        zhRef.current,
        jaRef.current,
        optionsRef.current.ttsProvider,
      );
      const hasVoice = Boolean(speak && speech && optionsRef.current.voiceEnabled);

      if (finalBubbleText) {
        const isVoiceSync =
          shouldApplyVoiceSyncReveal(optionsRef.current.responseDisplayMode) && hasVoice;
        if (isVoiceSync) {
          pendingBubbleTextRef.current = finalBubbleText;
          pendingSegmentsRef.current = splitIntoSegments(finalBubbleText);
          revealedSegmentsRef.current = [];
        } else {
          bubbles.setBubbleText(finalBubbleText);
          bubbles.setBubbleVisible(true);
          if (!hasVoice) {
            bubbles.scheduleBubbleHide(bubbleDurationForText(finalBubbleText), finalBubbleText);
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
    const finalBubbleText = renderInteractionText(
      optionsRef.current.interactionLanguage,
      zhRef.current,
      jaRef.current,
    );
    if (finalBubbleText) {
      bubbles.setBubbleText(finalBubbleText);
      bubbles.setBubbleVisible(true);
      bubbles.scheduleBubbleHide(bubbleDurationForText(finalBubbleText), finalBubbleText);
    }
  }, [bubbles, clearReveal]);

  const startReveal = useCallback((operationId: string) => {
    if (!shouldApplyVoiceSyncReveal(optionsRef.current.responseDisplayMode)) return;
    if (!currentTurnIdRef.current || operationId !== currentTurnIdRef.current) {
      console.warn("Reveal ignored: operation ID mismatch", operationId, currentTurnIdRef.current);
      return;
    }

    clearReveal();

    const finalBubbleText = renderInteractionText(
      optionsRef.current.interactionLanguage,
      zhRef.current,
      jaRef.current,
    );
    if (!finalBubbleText) return;

    pendingBubbleTextRef.current = finalBubbleText;
    pendingSegmentsRef.current = splitIntoSegments(finalBubbleText);
    revealedSegmentsRef.current = [];

    if (pendingSegmentsRef.current.length > 0) {
      revealedSegmentsRef.current.push(pendingSegmentsRef.current.shift()!);
      bubbles.setBubbleText(revealedSegmentsRef.current.join(""));
      bubbles.setBubbleVisible(true);
    }
  }, [bubbles, clearReveal]);

  const updateRevealPacing = useCallback((operationId: string, currentTime: number, duration: number) => {
    if (!shouldApplyVoiceSyncReveal(optionsRef.current.responseDisplayMode)) return;
    if (!currentTurnIdRef.current || operationId !== currentTurnIdRef.current) return;
    if (pendingSegmentsRef.current.length === 0) return;

    const totalText = pendingBubbleTextRef.current;
    if (!totalText) return;

    const ratio = Math.min(1.0, currentTime / duration);
    const targetLength = Math.floor(totalText.length * ratio);

    let currentLength = revealedSegmentsRef.current.join("").length;

    let updated = false;
    while (pendingSegmentsRef.current.length > 0) {
      const nextSegmentLength = pendingSegmentsRef.current[0].length;
      if (currentLength + (nextSegmentLength / 2) <= targetLength || ratio > 0.95) {
        revealedSegmentsRef.current.push(pendingSegmentsRef.current.shift()!);
        currentLength += nextSegmentLength;
        updated = true;
      } else {
        break;
      }
    }

    if (updated) {
      bubbles.setBubbleText(revealedSegmentsRef.current.join(""));
    }
  }, [bubbles]);

  const markFinalized = useCallback(() => {
    finalizedRef.current = true;
  }, []);

  const currentText = useCallback(() => {
    return zhRef.current || jaRef.current;
  }, []);

  return {
    appendJa,
    appendZh,
    beginStream,
    clearIdleTimer,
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
