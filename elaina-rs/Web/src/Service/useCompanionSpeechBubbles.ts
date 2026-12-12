import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { bubbleDurationForText } from "./dialogue";
import { safeListen } from "./eventBus";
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
  const bubbleVisibleRef = useRef(false);
  const bubbleHoveredRef = useRef(false);
  const deferredHideDurationRef = useRef<number | null>(null);

  useEffect(() => {
    bubbleTextRef.current = bubbleText;
  }, [bubbleText]);

  useEffect(() => {
    bubbleVisibleRef.current = bubbleVisible;
    if (!bubbleVisible) {
      bubbleHoveredRef.current = false;
      deferredHideDurationRef.current = null;
    }
  }, [bubbleVisible]);

  const clearBubbleTimer = useCallback(() => {
    if (bubbleTimerRef.current) {
      clearTimeout(bubbleTimerRef.current);
      bubbleTimerRef.current = null;
    }
    deferredHideDurationRef.current = null;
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

  const armBubbleHideTimer = useCallback(
    (delay: number) => {
      if (bubbleTimerRef.current) {
        clearTimeout(bubbleTimerRef.current);
        bubbleTimerRef.current = null;
      }
      if (bubbleHoveredRef.current) {
        deferredHideDurationRef.current = delay;
        return;
      }
      deferredHideDurationRef.current = null;
      bubbleTimerRef.current = window.setTimeout(() => {
        setBubbleVisible(false);
        bubbleTimerRef.current = null;
        deferredHideDurationRef.current = null;
      }, delay);
    },
    [],
  );

  const showBubble = useCallback(
    (text: string, durationMs: number = 8000) => {
      bubbleTextRef.current = text;
      setBubbleText(text);
      setBubbleVisible(true);
      clearBubbleTimer();
      if (durationMs > 0) {
        armBubbleHideTimer(durationMs);
      }
    },
    [armBubbleHideTimer, clearBubbleTimer],
  );

  const scheduleBubbleHide = useCallback(
    (durationMs?: number, fallbackText?: string) => {
      const text = bubbleTextRef.current || fallbackText || "";
      const delay = durationMs ?? bubbleDurationForText(text);
      armBubbleHideTimer(delay);
    },
    [armBubbleHideTimer],
  );

  const ensureBubbleAutoHide = useCallback(
    (fallbackText?: string, durationMs?: number) => {
      if (!bubbleVisibleRef.current) return;
      if (bubbleTimerRef.current !== null || deferredHideDurationRef.current !== null) return;
      scheduleBubbleHide(durationMs, fallbackText);
    },
    [scheduleBubbleHide],
  );

  const setBubbleHovered = useCallback(
    (hovered: boolean) => {
      bubbleHoveredRef.current = hovered;
      if (hovered) {
        if (bubbleTimerRef.current !== null) {
          clearTimeout(bubbleTimerRef.current);
          bubbleTimerRef.current = null;
          deferredHideDurationRef.current = deferredHideDurationRef.current ?? 3500;
        }
        return;
      }
      if (bubbleVisibleRef.current && deferredHideDurationRef.current !== null) {
        const resumeDelay = Math.min(deferredHideDurationRef.current, 4000);
        armBubbleHideTimer(resumeDelay);
      }
    },
    [armBubbleHideTimer],
  );

  // Clear stuck bubble hover when the transparent overlay transitions back to click-through
  // or loses focus, where WebView2 may skip firing DOM mouseleave.
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    const clearBubbleHover = () => {
      if (bubbleHoveredRef.current) {
        setBubbleHovered(false);
      }
    };
    if (typeof window !== "undefined" && typeof window.addEventListener === "function") {
      window.addEventListener("blur", clearBubbleHover);
    }
    void safeListen("companion-pointer-left", clearBubbleHover)
      .then((cleanup) => {
        if (disposed) cleanup();
        else unlisten = cleanup;
      })
      .catch(() => {});
    return () => {
      disposed = true;
      if (typeof window !== "undefined" && typeof window.removeEventListener === "function") {
        window.removeEventListener("blur", clearBubbleHover);
      }
      unlisten?.();
    };
  }, [setBubbleHovered]);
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

  return useMemo(
    () => ({
      bubbleText,
      bubbleSubtitleText,
      bubbleActionText,
      bubbleVisible,
      userBubbleText,
      userBubbleVisible,
      clearBubbleTimer,
      clearUserBubbleTimer,
      cleanup,
      ensureBubbleAutoHide,
      hideBubble,
      resetBubble,
      scheduleBubbleHide,
      setBubbleActionText,
      setBubbleHovered,
      setBubbleText,
      setBubbleSubtitleText,
      setBubbleVisible,
      showBubble,
      showUserBubble,
    }),
    [
      bubbleText,
      bubbleSubtitleText,
      bubbleActionText,
      bubbleVisible,
      userBubbleText,
      userBubbleVisible,
      clearBubbleTimer,
      clearUserBubbleTimer,
      cleanup,
      ensureBubbleAutoHide,
      hideBubble,
      resetBubble,
      scheduleBubbleHide,
      setBubbleHovered,
      showBubble,
      showUserBubble,
    ],
  );
};
