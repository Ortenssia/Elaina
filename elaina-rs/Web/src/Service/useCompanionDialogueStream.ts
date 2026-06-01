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
  ttsSpeechMode: string;
  voiceEnabled: boolean;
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
  setInputDisabled,
  setStatusText,
  ttsProvider,
  ttsSpeechMode,
  voiceEnabled,
}: CompanionDialogueStreamOptions) => {
  const idleTimerRef = useRef<number | null>(null);
  const finalizedRef = useRef(true);
  const zhRef = useRef("");
  const jaRef = useRef("");
  const moodRef = useRef("Normal");
  const actionRef = useRef("none");
  const optionsRef = useRef({
    interactionLanguage,
    ttsProvider,
    ttsSpeechMode,
    voiceEnabled,
  });

  useEffect(() => {
    optionsRef.current = {
      interactionLanguage,
      ttsProvider,
      ttsSpeechMode,
      voiceEnabled,
    };
  }, [interactionLanguage, ttsProvider, ttsSpeechMode, voiceEnabled]);

  const clearIdleTimer = useCallback(() => {
    if (idleTimerRef.current) {
      clearTimeout(idleTimerRef.current);
      idleTimerRef.current = null;
    }
  }, []);

  const beginStream = useCallback(
    (mood: string = "Normal") => {
      finalizedRef.current = false;
      clearIdleTimer();
      zhRef.current = "";
      jaRef.current = "";
      moodRef.current = mood;
      actionRef.current = "none";
      bubbles.resetBubble();
    },
    [bubbles, clearIdleTimer],
  );

  const renderCurrentBubble = useCallback(() => {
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
        optionsRef.current.ttsSpeechMode,
        zhRef.current,
        jaRef.current,
        optionsRef.current.ttsProvider,
      );
      const hasVoice = Boolean(speak && speech && optionsRef.current.voiceEnabled);

      if (finalBubbleText) {
        bubbles.setBubbleText(finalBubbleText);
        bubbles.setBubbleVisible(true);
        if (!hasVoice) {
          bubbles.scheduleBubbleHide(bubbleDurationForText(finalBubbleText), finalBubbleText);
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
  };
};
