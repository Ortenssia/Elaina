import { useCallback, useEffect, useRef } from "react";
import { bubbleDurationForText, currentSpeechText, renderInteractionText } from "./dialogue";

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
  setInputDisabled: (disabled: boolean) => void;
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
  setInputDisabled,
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
    if (optionsRef.current.responseDisplayMode === "voice_sync") {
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
      setInputDisabled(false);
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
        const isVoiceSync = optionsRef.current.responseDisplayMode === "voice_sync" && hasVoice;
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
      setInputDisabled,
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

    const revealNext = () => {
      if (pendingSegmentsRef.current.length === 0) {
        revealTimerRef.current = null;
        return;
      }

      const segment = pendingSegmentsRef.current.shift()!;
      revealedSegmentsRef.current.push(segment);
      const currentShowText = revealedSegmentsRef.current.join("");

      bubbles.setBubbleText(currentShowText);
      bubbles.setBubbleVisible(true);

      const charCount = segment.length;
      const isLatin = /^[a-zA-Z0-9\s,.'"-]+$/.test(segment);
      let delay = 1200;
      if (isLatin) {
        const wordCount = segment.split(/\s+/).filter(Boolean).length;
        delay = Math.max(1200, wordCount * 300);
      } else {
        delay = Math.max(1200, charCount * 220);
      }

      revealTimerRef.current = window.setTimeout(revealNext, delay);
    };

    revealNext();
  }, [bubbles, clearReveal]);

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
    clearReveal,
    getCurrentTurnId: () => currentTurnIdRef.current,
  };
};
