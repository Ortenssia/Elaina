import { useCallback, useEffect, useRef, useState } from "react";
import { bubbleDurationForText } from "./dialogue";

export const useCompanionSpeechBubbles = () => {
  const [bubbleText, setBubbleText] = useState("");
  const [bubbleSubtitleText, setBubbleSubtitleText] = useState("");
  const [bubbleActionText, setBubbleActionText] = useState("");
  const [bubbleVisible, setBubbleVisible] = useState(false);
  const [userBubbleText, setUserBubbleText] = useState("");
  const [userBubbleVisible, setUserBubbleVisible] = useState(false);
  const bubbleTimerRef = useRef<number | null>(null);
  const userBubbleTimerRef = useRef<number | null>(null);
  const bubbleTextRef = useRef("");

  useEffect(() => {
    bubbleTextRef.current = bubbleText;
  }, [bubbleText]);

  const clearBubbleTimer = useCallback(() => {
    if (bubbleTimerRef.current) {
      clearTimeout(bubbleTimerRef.current);
      bubbleTimerRef.current = null;
    }
  }, []);

  const clearUserBubbleTimer = useCallback(() => {
    if (userBubbleTimerRef.current) {
      clearTimeout(userBubbleTimerRef.current);
      userBubbleTimerRef.current = null;
    }
  }, []);

  const showUserBubble = useCallback(
    (text: string, durationMs: number = 7000) => {
      setUserBubbleText(text);
      setUserBubbleVisible(true);
      clearUserBubbleTimer();
      if (durationMs > 0) {
        userBubbleTimerRef.current = window.setTimeout(() => {
          setUserBubbleVisible(false);
          userBubbleTimerRef.current = null;
        }, durationMs);
      }
    },
    [clearUserBubbleTimer],
  );

  const showBubble = useCallback(
    (text: string, durationMs: number = 8000) => {
      bubbleTextRef.current = text;
      setBubbleText(text);
      setBubbleVisible(true);
      clearBubbleTimer();
      if (durationMs > 0) {
        bubbleTimerRef.current = window.setTimeout(() => {
          setBubbleVisible(false);
          bubbleTimerRef.current = null;
        }, durationMs);
      }
    },
    [clearBubbleTimer],
  );

  const scheduleBubbleHide = useCallback(
    (durationMs?: number, fallbackText?: string) => {
      clearBubbleTimer();
      const text = bubbleTextRef.current || fallbackText || "";
      const delay = durationMs ?? bubbleDurationForText(text);
      bubbleTimerRef.current = window.setTimeout(() => {
        setBubbleVisible(false);
        bubbleTimerRef.current = null;
      }, delay);
    },
    [clearBubbleTimer],
  );

  const hideBubble = useCallback(() => {
    clearBubbleTimer();
    setBubbleVisible(false);
  }, [clearBubbleTimer]);

  const resetBubble = useCallback(() => {
    clearBubbleTimer();
    bubbleTextRef.current = "";
    setBubbleActionText("");
    setBubbleText("");
    setBubbleSubtitleText("");
    setBubbleVisible(false);
  }, [clearBubbleTimer]);

  const cleanup = useCallback(() => {
    clearBubbleTimer();
    clearUserBubbleTimer();
  }, [clearBubbleTimer, clearUserBubbleTimer]);

  useEffect(() => cleanup, [cleanup]);

  return {
    bubbleText,
    bubbleSubtitleText,
    bubbleActionText,
    bubbleVisible,
    userBubbleText,
    userBubbleVisible,
    clearBubbleTimer,
    clearUserBubbleTimer,
    cleanup,
    hideBubble,
    resetBubble,
    scheduleBubbleHide,
    setBubbleActionText,
    setBubbleText,
    setBubbleSubtitleText,
    setBubbleVisible,
    showBubble,
    showUserBubble,
  };
};
