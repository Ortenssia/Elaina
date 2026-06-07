import React, { useEffect } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import CompanionStage from "./UI/CompanionStage";
import DialoguePlatform from "./UI/DialoguePlatform";
import SettingsPanel from "./UI/SettingsPanel";
import LoadingScreen from "./UI/LoadingScreen";
import { installAudioGestureUnlock } from "./Service/audio";
import { useSettingsController } from "./Service/useSettingsController";
import { useRuntimeBootstrap } from "./Service/useRuntimeBootstrap";
import { useRuntimeSnapshot } from "./Service/useRuntimeSnapshot";
import { useCompanionAudio } from "./Service/useCompanionAudio";
import { useCompanionChatController } from "./Service/useCompanionChatController";
import { useCompanionDialogueStream } from "./Service/useCompanionDialogueStream";
import { useCompanionEventBridge } from "./Service/useCompanionEventBridge";
import { useCompanionExpressionController } from "./Service/useCompanionExpressionController";
import { useCompanionInteractions } from "./Service/useCompanionInteractions";
import { useCompanionInputMedia } from "./Service/useCompanionInputMedia";
import { useCompanionPresentation } from "./Service/useCompanionPresentation";
import { useCompanionStageBinding } from "./Service/useCompanionStageBinding";
import { useCompanionSpeechBubbles } from "./Service/useCompanionSpeechBubbles";
import { useCompanionVoice } from "./Service/useCompanionVoice";
import { useSettingsPanelBinding } from "./Service/useSettingsPanelBinding";
import { useShellPanelsBinding } from "./Service/useShellPanelsBinding";
import { useWindowShell } from "./Service/useWindowShell";
import { isManagedWindowId, type AppWindowTarget } from "./Service/managedWindows";
import { useFirstRunWizard } from "./Service/useFirstRunWizard";
import SetupWizard from "./UI/SetupWizard";
import { normalizeTtsProvider, isGptSovitsProvider } from "./Service/tts";
import { useConfirmable } from "./UI/Settings/useConfirmable";
import type { CompanionSpeechStopAction } from "./UI/SpeechBubble";
import { commandBus } from "./Service/commandBus";

const BUILD_MARK = "rs-ui-2026-05-26-voice-interactive";

export function MainWindow() {
  const windowTarget = window.location.hash.replace(/^#/, "") || null;
  const runtime = useRuntimeSnapshot();
  const {
    intimacy,
    runtimeConfig,
  } = runtime.snapshot;
  const {
    setCharacterState,
    setIntimacy,
    setLevelDesc,
    setCurrentMood,
    setRuntimeConfig,
    setTtsServices,
  } = runtime;

  const companionAudio = useCompanionAudio();
  const presentation = useCompanionPresentation({
    onVoiceDisabled: () => companionAudio.stopAudio("voice_disabled"),
  });
  const {
    submissionLocked,
    inputText,
    isControlsVisible: baseControlsVisible,
    keyboardOpen,
    setControlBarHovered,
    setSubmissionLocked,
    setInputText,
    setShowSettings,
    settingsWindowOpen,
    setStatusText,
    setWindowHovered,
    showSettings,
    showSystemNotice,
    statusText,
    systemNotice,
    toggleKeyboard,
    toggleSettings,
    toggleVoice,
    voiceEnabled,
    windowHovered,
  } = presentation;

  const expression = useCompanionExpressionController();
  const {
    mascotMood,
    motionGroup,
    setMascotMood,
    setMotionGroup,
  } = expression;

  const speechBubbles = useCompanionSpeechBubbles();
  const {
    bubbleText,
    bubbleActionText,
    bubbleVisible,
    userBubbleText,
    userBubbleVisible,
  } = speechBubbles;

  const windowShell = useWindowShell({
    alwaysOnTop: runtimeConfig?.companion.always_on_top ?? true,
    audio: companionAudio,
    setStatusText,
    windowSizePref: runtimeConfig?.companion.window_size ?? "desktop_overlay",
  });
  const { showPlatform } = windowShell;

  const mouthOpen = companionAudio.mouthOpen;

  const wizard = useFirstRunWizard();

  useEffect(() => {
    void wizard.checkFirstRun();
  }, []);

  useEffect(() => {
    return installAudioGestureUnlock();
  }, []);

  const inputMedia = useCompanionInputMedia({
    onStopAudio: () => companionAudio.stopAudio("input_media"),
    setStatusText,
    showSystemNotice,
  });
  const {
    cameraOpen,
    cameraVideoRef,
    captureCameraFrame,
    handleDesktopVision,
    mascotOnlyCapture,
    mediaBusy,
    micActive,
    setMediaBusy,
    toggleCamera,
    toggleMicRecording,
  } = inputMedia;

  const settingsController = useSettingsController({
    runtime,
    showSettings,
    setMascotMood,
    showSystemNotice,
    confirmAction: async () => false,
  });
  const companionVoice = useCompanionVoice({
    audio: companionAudio,
    ensureCurrentTtsServiceReady: settingsController.tts.ensureCurrentTtsServiceReady,
    setStatusText,
    showSystemNotice,
    voiceEnabled,
  });

  const dialogueStream = useCompanionDialogueStream({
    bubbles: speechBubbles,
    interactionLanguage: runtimeConfig?.companion.interaction_language ?? "zh",
    setSubmissionLocked,
    setStatusText,
    ttsProvider: runtimeConfig?.tts_primary.provider,
    ttsSpeechLanguage: runtimeConfig?.companion.tts_speech_language ?? "ja",
    voiceEnabled,
    responseDisplayMode: runtimeConfig?.companion.response_display_mode ?? "voice_sync",
  });

  const scheduleBubbleHide = (durationMs?: number) => {
    speechBubbles.scheduleBubbleHide(durationMs, dialogueStream.currentText());
  };

  const finishDialogueTurn = (speak: boolean = true, voiceOverride?: { text: string; mood?: string }) => {
    const result = dialogueStream.finish(speak);
    if (!result.didFinish) return;

    const ttsProvider = normalizeTtsProvider(runtimeConfig?.tts_primary.provider ?? "");
    const voiceLanguage = runtimeConfig?.companion.tts_speech_language ?? "ja";
    // Always prefer the backend voice_text (from 【VOICE】 region or
    // language-specific derivation) over the display-text fallback.
    let speech: string;
    if (voiceOverride !== undefined) {
      speech = voiceOverride.text.trim();
    } else {
      speech = result.speech;
    }

    // For GPT-SoVITS with Japanese voice language, skip TTS if speech has no
    // Japanese kana to avoid sending Chinese text with text_lang="ja" which
    // causes HTTP 400.
    if (
      speech &&
      isGptSovitsProvider(ttsProvider) &&
      voiceLanguage === "ja" &&
      !/[\u3040-\u309f\u30a0-\u30ff]/.test(speech)
    ) {
      dialogueStream.revealFullText();
      return;
    }

    if (speak && speech && voiceEnabled) {
      speechBubbles.clearBubbleTimer();
      const currentTurnId = dialogueStream.getCurrentTurnId() ?? undefined;
      void companionVoice.speakText(speech, voiceOverride?.mood ?? result.mood, currentTurnId, voiceLanguage);
    } else {
      dialogueStream.revealFullText();
    }
  };

  const scheduleDialogueIdleFinish = (durationMs: number = 2800) => {
    dialogueStream.scheduleIdleFinish(() => finishDialogueTurn(true), durationMs);
  };

  const companionChat = useCompanionChatController({
    audio: companionAudio,
    bubbles: speechBubbles,
    dialogueStream,
    submissionLocked,
    inputText,
    scheduleDialogueIdleFinish,
    setSubmissionLocked,
    setInputText,
    setIntimacy,
    setStatusText,
    showSystemNotice,
    statusText,
  });
  const { sendPrompt, submitUserPrompt } = companionChat;

  const { launchMode, loadingSteps, loadingVisible, setLoadingVisible } = useRuntimeBootstrap({
    setCharacterState,
    setLevelDesc,
    setMascotMood,
    setRuntimeConfig,
    setStatusText,
    setTtsServices,
    showSystemNotice,
  });

  useCompanionEventBridge({
    audio: companionAudio,
    bubbles: speechBubbles,
    dialogueStream,
    finishDialogueTurn,
    scheduleDialogueIdleFinish,
    setCharacterState,
    setCurrentMood,
    setSubmissionLocked,
    setMascotMood,
    setMascotMotionGroup: setMotionGroup,
    setMediaBusy,
    setStatusText,
    showSystemNotice,
    statusText,
    setTtsServices,
    submitUserPrompt,
  });

  const companionInteractions = useCompanionInteractions({
    audio: companionAudio,
    bubbles: speechBubbles,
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
    speakText: companionVoice.speakText,
  });

  useEffect(() => {
    return () => {
      speechBubbles.cleanup();
      dialogueStream.clearIdleTimer();
    };
  }, []);

  const handleSpeechStop = (action: CompanionSpeechStopAction) => {
    const request = companionAudio.getInterruptionRequest(action.kind);
    request.requested_at = new Date(action.requestedAt).toISOString();
    companionAudio.stopAudio(action.kind);
    void commandBus.interruptDialogue(request);
  };

  const companionStage = useCompanionStageBinding({
    onStopAudio: handleSpeechStop,
    hasActiveAudio: companionAudio.audioActive,
    baseControlsVisible,
    buildMark: BUILD_MARK,
    bubbleActionText,
    bubbleText,
    bubbleVisible,
    cameraOpen,
    cameraVideoRef,
    submissionLocked,
    inputText,
    intimacy,
    keyboardOpen,
    mascotMood,
    mascotOnlyCapture,
    mediaBusy,
    micActive,
    motionGroup,
    mouthOpen,
    isFullScreenOverlay: showSettings || showPlatform || loadingVisible,
    showSettings: settingsWindowOpen,
    statusText,
    systemNotice,
    userBubbleText,
    userBubbleVisible,
    voiceEnabled,
    ttsServices: runtime.snapshot.ttsServices,
    activeTtsProvider: runtimeConfig?.tts_primary.provider,
    onCaptureCameraFrame: captureCameraFrame,
    onDesktopVision: handleDesktopVision,
    onMascotHoverChange: setWindowHovered,
    onMascotPartClick: companionInteractions.handlePartClick,
    onOpenHistory: windowShell.openPlatform,
    onPromptChange: setInputText,
    onSendPrompt: sendPrompt,
    onStartWindowDrag: windowShell.startWindowDrag,
    onToggleCamera: toggleCamera,
    onToggleKeyboard: toggleKeyboard,
    onToggleMic: toggleMicRecording,
    onToggleSettings: toggleSettings,
    onToggleVoice: toggleVoice,
    onSelectTtsProvider: settingsController.tts.selectTtsProvider,
    onControlBarHoverChange: setControlBarHovered,
    onQuit: windowShell.quitApp,
  });

  const shellPanels = useShellPanelsBinding({
    closePlatform: () => {
      if (windowTarget === "platform") {
        import("@tauri-apps/api/webviewWindow").then(({ getCurrentWebviewWindow }) => getCurrentWebviewWindow().close());
      } else {
        windowShell.closePlatform();
      }
    },
    launchMode,
    loadingSteps,
    loadingVisible,
    setLoadingVisible,
    showPlatform,
    showWelcomeBubble: companionInteractions.showWelcomeBubble,
  });
  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        if (showSettings) {
          setShowSettings(false);
        } else if (keyboardOpen) {
          toggleKeyboard();
        } else if (cameraOpen) {
          toggleCamera();
        }
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [showSettings, keyboardOpen, cameraOpen, toggleKeyboard, toggleCamera]);

  const showWizard = !wizard.loading && !wizard.completed;

  return (
    <div
      className="w-full h-full relative overflow-hidden select-none bg-transparent pointer-events-none"
    >
      {showWizard && (
        <div className="pointer-events-auto">
          <SetupWizard
            currentStep={wizard.currentStep}
            currentStepIndex={wizard.currentStepIndex}
            totalSteps={wizard.totalSteps}
            wizardData={wizard.wizardData}
            onAdvance={wizard.advanceStep}
            onRetreat={wizard.retreatStep}
            onUpdateData={wizard.updateWizardData}
            onComplete={wizard.completeWizard}
            onSkip={wizard.skipWizard}
          />
        </div>
      )}
      <LoadingScreen
        actions={shellPanels.loading.actions}
        model={shellPanels.loading.model}
      />
      <CompanionStage
        actions={companionStage.actions}
        model={companionStage.model}
        refs={companionStage.refs}
      />
    </div>
  );
}

function SettingsWindow() {
  const runtime = useRuntimeSnapshot();
  const { setSelectedSkinPath } = runtime;
  const { confirmAction, ConfirmDialog } = useConfirmable();
  const settingsController = useSettingsController({
    runtime,
    showSettings: true,
    setMascotMood: () => {},
    showSystemNotice: () => {},
    confirmAction,
  });
  const settingsPanel = useSettingsPanelBinding({
    onClose: () => {
      import("@tauri-apps/api/webviewWindow").then(({ getCurrentWebviewWindow }) => getCurrentWebviewWindow().close());
    },
    onSetSelectedSkinPath: setSelectedSkinPath,
    settings: settingsController,
    showSettings: true,
    snapshot: runtime.snapshot,
  });

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        import("@tauri-apps/api/webviewWindow").then(({ getCurrentWebviewWindow }) => getCurrentWebviewWindow().close());
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);

  return (
    <div className="w-full h-full relative overflow-hidden bg-transparent pointer-events-auto">
      <SettingsPanel
        actions={settingsPanel.actions}
        model={settingsPanel.model}
      />
      {ConfirmDialog}
    </div>
  );
}

function PlatformWindow() {
  const handleClose = () => {
    import("@tauri-apps/api/webviewWindow").then(({ getCurrentWebviewWindow }) => getCurrentWebviewWindow().close());
  };

  React.useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        handleClose();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);

  return (
    <div className="w-full h-full relative overflow-hidden bg-transparent pointer-events-auto">
      <DialoguePlatform
        actions={{ onClose: handleClose }}
        model={{ show: true }}
      />
    </div>
  );
}

function getWindowTargetFallback(): AppWindowTarget {
  try {
    const injectedId = (window as any).__ELAINA_WINDOW_ID__;
    if (injectedId && isManagedWindowId(injectedId)) return injectedId;
    if (injectedId === "main") return "main";
    
    const label = getCurrentWebviewWindow().label;
    if (isManagedWindowId(label)) return label;
    if (label === "main") return "main";
  } catch (e) {
    // Ignore error if not running in Tauri
  }

  const hash = window.location.hash.replace(/^#/, "");
  const params = new URLSearchParams(window.location.search);
  const rawTarget = hash || params.get("window") || "";
  if (!rawTarget) return "main";
  if (isManagedWindowId(rawTarget)) return rawTarget;
  return "unknown";
}

export default function App() {
  const [windowTarget, setWindowTarget] = React.useState<AppWindowTarget | null>(null);

  React.useEffect(() => {
    let isMounted = true;
    const determineTarget = async () => {
      let resolvedTarget: AppWindowTarget = "unknown";
      let rustLabel = "N/A";

      // 1. Check the synchronous initialization_script injection first
      //    This is set by Tauri's WebviewWindowBuilder::initialization_script()
      //    and runs before any JS, so it's available immediately.
      const injectedId = (window as any).__ELAINA_WINDOW_ID__;
      if (injectedId && isManagedWindowId(injectedId)) {
        resolvedTarget = injectedId;
        rustLabel = "(skipped — used __ELAINA_WINDOW_ID__)";
      } else {
        // 2. Fall back to RPC call (works for main window)
        try {
          const { commandBus } = await import("./Service/commandBus");
          rustLabel = await commandBus.getMyLabel();
          if (rustLabel === "main" || isManagedWindowId(rustLabel)) {
            resolvedTarget = rustLabel as AppWindowTarget;
          }
        } catch (e: any) {
          rustLabel = e.toString();
          resolvedTarget = getWindowTargetFallback();
        }
      }

      if (isMounted) {
        setWindowTarget(resolvedTarget);
      }
    };
    determineTarget();
    return () => { isMounted = false; };
  }, []);

  if (windowTarget === null) {
    return <div className="w-full h-full bg-transparent"></div>;
  }

  let content;
  switch (windowTarget) {
    case "settings":
      content = <AppErrorBoundary><SettingsWindow /></AppErrorBoundary>;
      break;
    case "platform":
      content = <AppErrorBoundary><PlatformWindow /></AppErrorBoundary>;
      break;
    case "main":
      content = <MainWindow />;
      break;
    case "unknown":
    default:
      content = <AppErrorFallback error={new Error("Unknown managed window target")} />;
      break;
  }

  return content;
}

function AppErrorFallback({ error }: { error: Error }) {
  return (
    <div className="w-full h-full flex items-center justify-center bg-red-950/90 text-red-200 p-8">
      <div className="text-center">
        <h2 className="text-xl font-bold mb-2">渲染错误</h2>
        <pre className="text-xs bg-black/40 p-3 rounded max-w-lg overflow-auto">{error.message}</pre>
      </div>
    </div>
  );
}

class AppErrorBoundary extends React.Component<{ children: React.ReactNode }> {
  state: { error: Error | null } = { error: null };
  static getDerivedStateFromError(error: Error) {
    return { error };
  }
  render() {
    if (this.state.error) {
      return <AppErrorFallback error={this.state.error} />;
    }
    return this.props.children;
  }
}
