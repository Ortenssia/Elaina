import { useCallback, useEffect, useRef, useState } from "react";
import { safeListen } from "./eventBus";
import { useCompanionInput } from "./useCompanionInput";
import { useManagedWindowController } from "./useManagedWindowController";
import { useWindowLayerCoordinator } from "./useWindowLayerCoordinator";
import {
  readVoiceEnabledPreference,
  writeVoiceEnabledPreference,
} from "./voicePreference";

interface UseCompanionPresentationOptions {
  onVoiceDisabled?: () => void;
  /** The companion main window configured always‑on‑top preference. */
  companionAlwaysOnTop?: boolean;
}

export const useCompanionPresentation = ({
  onVoiceDisabled,
  companionAlwaysOnTop = true,
}: UseCompanionPresentationOptions = {}) => {
  const [statusText, setStatusText] = useState("连接中...");
  const [systemNotice, setSystemNotice] = useState("");
  const [keyboardOpen, setKeyboardOpen] = useState(false);
  const [voiceEnabled, setVoiceEnabled] = useState(readVoiceEnabledPreference);
  const [showSettings, setShowSettings] = useState(false);
  const settingsWindow = useManagedWindowController("settings");
  const theaterWindow = useManagedWindowController("theater");
  const [windowHovered, setWindowHovered] = useState(false);
  const [controlBarHovered, setControlBarHovered] = useState(false);
  const [delayedHovered, setDelayedHovered] = useState(false);
  const input = useCompanionInput();
  const [submissionLocked, setSubmissionLocked] = useState(false);
  const systemNoticeTimerRef = useRef<number | null>(null);

  const clearSystemNoticeTimer = useCallback(() => {
    if (systemNoticeTimerRef.current) {
      clearTimeout(systemNoticeTimerRef.current);
      systemNoticeTimerRef.current = null;
    }
  }, []);

  const showSystemNotice = useCallback((text: string, durationMs: number = 6000) => {
    setSystemNotice(text);
    clearSystemNoticeTimer();
    if (durationMs > 0) {
      systemNoticeTimerRef.current = window.setTimeout(() => {
        setSystemNotice("");
        systemNoticeTimerRef.current = null;
      }, durationMs);
    }
  }, [clearSystemNoticeTimer]);

  const toggleKeyboard = () => setKeyboardOpen((open) => !open);

  const toggleSettings = () => {
    void settingsWindow.open();
  };

  const toggleTheater = () => {
    void theaterWindow.open();
  };

  const toggleVoice = () => {
    setVoiceEnabled((enabled) => {
      const next = !enabled;
      if (!next) onVoiceDisabled?.();
      writeVoiceEnabledPreference(next);
      return next;
    });
  };

  useEffect(() => {
    if (windowHovered || controlBarHovered) {
      setDelayedHovered(true);
      return;
    }

    const timer = window.setTimeout(() => {
      setDelayedHovered(false);
    }, 450);
    return () => clearTimeout(timer);
  }, [windowHovered, controlBarHovered]);

  // Clear stuck hover state immediately when Rust transitions back to click-through
  // or when the desktop overlay loses OS window focus.
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    const clearHover = () => {
      setWindowHovered(false);
      setControlBarHovered(false);
    };
    window.addEventListener("blur", clearHover);
    void safeListen("companion-pointer-left", clearHover)
      .then((cleanup) => {
        if (disposed) cleanup();
        else unlisten = cleanup;
      })
      .catch(() => {});
    return () => {
      disposed = true;
      window.removeEventListener("blur", clearHover);
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    return () => clearSystemNoticeTimer();
  }, [clearSystemNoticeTimer]);

  // ── Window layer coordination ────────────────────────────────────
  // Temporarily demote the companion always‑on‑top while Settings is
  // open so the Settings panel is not obscured. Restore when closed.
  useWindowLayerCoordinator({
    settingsOpen: settingsWindow.isOpen || theaterWindow.isOpen,
    companionAlwaysOnTop,
  });

  return {
    statusText,
    setStatusText,
    systemNotice,
    showSystemNotice,
    keyboardOpen,
    setKeyboardOpen,
    toggleKeyboard,
    voiceEnabled,
    setVoiceEnabled,
    toggleVoice,
    showSettings,
    setShowSettings,
    settingsWindowOpen: settingsWindow.isOpen,
    toggleSettings,
    theaterWindowOpen: theaterWindow.isOpen,
    toggleTheater,
    windowHovered,
    setWindowHovered,
    controlBarHovered,
    setControlBarHovered,
    ...input,
    submissionLocked,
    setSubmissionLocked,
    isControlsVisible: delayedHovered || keyboardOpen || showSettings,
  };
};
