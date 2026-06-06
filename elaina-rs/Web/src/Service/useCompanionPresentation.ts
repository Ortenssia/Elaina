import { useEffect, useRef, useState } from "react";
import { useManagedWindowController } from "./useManagedWindowController";

interface UseCompanionPresentationOptions {
  onVoiceDisabled?: () => void;
}

export const useCompanionPresentation = ({
  onVoiceDisabled,
}: UseCompanionPresentationOptions = {}) => {
  const [statusText, setStatusText] = useState("连接中...");
  const [systemNotice, setSystemNotice] = useState("");
  const [keyboardOpen, setKeyboardOpen] = useState(false);
  const [voiceEnabled, setVoiceEnabled] = useState(true);
  const [showSettings, setShowSettings] = useState(false);
  const settingsWindow = useManagedWindowController("settings");
  const [windowHovered, setWindowHovered] = useState(false);
  const [controlBarHovered, setControlBarHovered] = useState(false);
  const [delayedHovered, setDelayedHovered] = useState(false);
  const [inputText, setInputText] = useState("");
  const [submissionLocked, setSubmissionLocked] = useState(false);
  const systemNoticeTimerRef = useRef<number | null>(null);

  const clearSystemNoticeTimer = () => {
    if (systemNoticeTimerRef.current) {
      clearTimeout(systemNoticeTimerRef.current);
      systemNoticeTimerRef.current = null;
    }
  };

  const showSystemNotice = (text: string, durationMs: number = 6000) => {
    setSystemNotice(text);
    clearSystemNoticeTimer();
    if (durationMs > 0) {
      systemNoticeTimerRef.current = window.setTimeout(() => {
        setSystemNotice("");
        systemNoticeTimerRef.current = null;
      }, durationMs);
    }
  };

  const toggleKeyboard = () => setKeyboardOpen((open) => !open);

  const toggleSettings = () => {
    void settingsWindow.open();
  };

  const toggleVoice = () => {
    setVoiceEnabled((enabled) => {
      const next = !enabled;
      if (!next) onVoiceDisabled?.();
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
    }, 800);
    return () => clearTimeout(timer);
  }, [windowHovered, controlBarHovered]);

  useEffect(() => {
    return () => clearSystemNoticeTimer();
  }, []);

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
    windowHovered,
    setWindowHovered,
    controlBarHovered,
    setControlBarHovered,
    inputText,
    setInputText,
    submissionLocked,
    setSubmissionLocked,
    isControlsVisible: delayedHovered || keyboardOpen || showSettings,
  };
};
