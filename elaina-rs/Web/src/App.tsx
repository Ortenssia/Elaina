import React, { useEffect, useCallback, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import CompanionStage from "./UI/CompanionStage";
import { invalidateMascotPrewarmCache, prewarmMascotStage } from "./components/MascotCanvas";
import LoadingScreen from "./UI/LoadingScreen";
import { useCompanionShortcuts } from "./Service/useCompanionShortcuts";
import { isDismissKey } from "./Service/companionKeys";
import GeneratedImageCard from "./UI/GeneratedImageCard";
import { useGeneratedImages } from "./Service/useGeneratedImages";
import { useJourneyInbox } from "./Service/useJourneyInbox";
import { installAudioGestureUnlock, type AudioStopReason } from "./Service/audio";
import { useSettingsController } from "./Service/useSettingsController";
import { useTtsServiceSettings } from "./Service/settings/ttsServiceSettings";
import { useRuntimeBootstrap } from "./Service/useRuntimeBootstrap";
import { useRuntimeSnapshot } from "./Service/useRuntimeSnapshot";
import { useCompanionAudio } from "./Service/useCompanionAudio";
import { useCompanionWaitingSpeech } from "./Service/useCompanionWaitingSpeech";
import { useCompanionChatController } from "./Service/useCompanionChatController";
import { useCompanionDialogueStream } from "./Service/useCompanionDialogueStream";
import { useCompanionEventBridge } from "./Service/useCompanionEventBridge";
import {
  listenForSkinChanges,
  listenForWardrobeConflict,
  listenObjectEvents,
} from "./Service/eventBus";
import type { AmbientPosture } from "./components/MascotCanvas/MotionController";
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

import { useConfirmable } from "./UI/Settings/useConfirmable";
import type { CompanionSpeechStopAction } from "./UI/SpeechBubble";
import { commandBus, type ProactiveVisualRoastGrantState } from "./Service/commandBus";
import type { CapabilityBubbleData } from "./UI/CapabilityBubble";
import {
  CAPABILITY_BUBBLE_MAX_ACTIVE_MS,
  CAPABILITY_BUBBLE_TERMINAL_VISIBLE_MS,
  capabilityBubbleRemovalDelay,
  shouldAddCapabilityBubble,
} from "./Service/capabilityBubbleLifecycle";
import { normalizeEmotionDecorationStyle, normalizeMascotRenderScale } from "./Service/tts";

const ProviderSetupWindow = React.lazy(() => import("./UI/Settings/ProviderSetupWindow"));
const SettingsPanel = React.lazy(() => import("./UI/SettingsPanel"));
const SetupWizard = React.lazy(() => import("./UI/SetupWizard"));
const TheaterWindow = React.lazy(() => import("./UI/Theater/TheaterWindow"));

const BUILD_MARK = "rs-ui-2026-08-09-web-canvas";

function MainWindow() {
  const generatedImages = useGeneratedImages();
  const runtime = useRuntimeSnapshot();
  const [skinRenderRevision, setSkinRenderRevision] = useState(0);
  const [companionCaptureSuppressed, setCompanionCaptureSuppressed] = useState(false);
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
    setCurrentSkinPath,
    setSkins,
  } = runtime;

  const companionAudio = useCompanionAudio();
  const retireCompanionSpeechRef = useRef<(reason?: AudioStopReason) => void>(
    (reason) => { companionAudio.stopAudio(reason); },
  );
  const presentation = useCompanionPresentation({
    onVoiceDisabled: () => retireCompanionSpeechRef.current("voice_disabled"),
    companionAlwaysOnTop: runtimeConfig?.companion.always_on_top ?? true,
  });
  const {
    submissionLocked,
    inputText,
    isControlsVisible: baseControlsVisible,
    keyboardOpen,
    setControlBarHovered,
    setSubmissionLocked,
    setInputText,
    setKeyboardOpen,
    recallInput,
    submitInput,
    setShowSettings,
    settingsWindowOpen,
    theaterWindowOpen,
    setStatusText,
    setWindowHovered,
    showSettings,
    showSystemNotice,
    statusText,
    systemNotice,
    toggleKeyboard,
    toggleSettings,
    toggleTheater,
    toggleVoice,
    voiceEnabled,
    windowHovered,
  } = presentation;

  // ── Capability bubbles (agent能力气泡) ────────────────────────────
  const [activeCapabilityBubbles, setActiveCapabilityBubbles] = useState<Map<string, CapabilityBubbleData>>(new Map());

  const addCapabilityBubble = useCallback((capabilityId: string, label: string, emoji: string, operationId: string) => {
    setActiveCapabilityBubbles((prev) => {
      if (!shouldAddCapabilityBubble(prev.size, prev.has(operationId))) {
        console.warn(`[CapabilityBubble] Rejected overflow bubble: ${operationId}`);
        return prev;
      }
      const next = new Map(prev);
      next.set(operationId, {
        id: operationId,
        capabilityId,
        label,
        emoji,
        spawnedAt: Date.now(),
        status: "started",
      });
      window.setTimeout(() => {
        setActiveCapabilityBubbles((current) => {
          const active = current.get(operationId);
          if (!active || active.status !== "started") return current;
          const terminalAt = Date.now();
          const updated = new Map(current);
          updated.set(operationId, {
            ...active,
            status: "failed",
            finishedAt: terminalAt,
          });
          window.setTimeout(() => {
            setActiveCapabilityBubbles((latest) => {
              const expired = new Map(latest);
              expired.delete(operationId);
              return expired;
            });
          }, CAPABILITY_BUBBLE_TERMINAL_VISIBLE_MS);
          return updated;
        });
      }, CAPABILITY_BUBBLE_MAX_ACTIVE_MS);
      return next;
    });
  }, []);

  const dismissCapabilityBubble = useCallback((
    _capabilityId: string,
    operationId: string,
    phase: "finished" | "failed" | "cancelled" = "finished"
  ) => {
    setActiveCapabilityBubbles((prev) => {
      const bubble = prev.get(operationId);
      if (!bubble) return prev;

      const now = Date.now();
      const delay = capabilityBubbleRemovalDelay(bubble.spawnedAt, now);

      const next = new Map(prev);
      next.set(operationId, {
        ...bubble,
        status: phase,
        finishedAt: now,
      });

      setTimeout(() => {
        setActiveCapabilityBubbles((current) => {
          const updated = new Map(current);
          updated.delete(operationId);
          return updated;
        });
      }, delay);

      return next;
    });
  }, []);

  const clearAllCapabilityBubbles = useCallback(() => {
    setActiveCapabilityBubbles((prev) => {
      const next = new Map(prev);
      const now = Date.now();
      for (const [operationId, bubble] of next) {
        if (bubble.status === "started") {
          next.set(operationId, {
            ...bubble,
            status: "cancelled",
            finishedAt: now,
          });
          const delay = capabilityBubbleRemovalDelay(bubble.spawnedAt, now);
          setTimeout(() => {
            setActiveCapabilityBubbles((current) => {
              const updated = new Map(current);
              updated.delete(operationId);
              return updated;
            });
          }, delay);
        }
      }
      return next;
    });
  }, []);

  const [mascotMood, setMascotMood] = useState("Normal");
  const [motionGroup, setMotionGroup] = useState("Idle");
  const [cameraCue, setCameraCue] = useState<"center" | "focus_speaker" | "close_up" | "wide" | "shake">("center");
  const [ambientPosture, setAmbientPosture] = useState<AmbientPosture>("idle_calm");
  const [closeEyes, setCloseEyes] = useState(false);
  const [microThought, setMicroThought] = useState<string | null>(null);
  const microThoughtTimerRef = useRef<number | undefined>(undefined);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void commandBus.getAmbientPerception()
      .then((snap) => {
        if (disposed) return;
        setCloseEyes(Boolean(snap.closeEyes));
        if (snap.currentPosture) {
          setAmbientPosture(snap.currentPosture as AmbientPosture);
        }
      })
      .catch(() => {});

    void listenObjectEvents((event) => {
      if (disposed || event.source !== "engine.presence" || event.kind !== "state_changed") return;
      const payload = event.payload as {
        posture?: AmbientPosture;
        microThought?: string | null;
        moodHint?: string | null;
        closeEyes?: boolean;
      };
      if (payload.posture) setAmbientPosture(payload.posture);
      if (typeof payload.closeEyes === "boolean") setCloseEyes(payload.closeEyes);
      if (payload.moodHint && !payload.closeEyes) {
        setMascotMood(payload.moodHint);
      }
      if (payload.microThought && !payload.closeEyes) {
        setMicroThought(payload.microThought);
        window.clearTimeout(microThoughtTimerRef.current);
        microThoughtTimerRef.current = window.setTimeout(() => {
          setMicroThought(null);
        }, 3200);
      } else if (payload.closeEyes) {
        setMicroThought(null);
      }
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });

    return () => {
      disposed = true;
      window.clearTimeout(microThoughtTimerRef.current);
      unlisten?.();
    };
  }, []);

  const toggleCloseEyes = useCallback(() => {
    const next = !closeEyes;
    setCloseEyes(next);
    setAmbientPosture(next ? "eyes_closed" : "idle_calm");
    if (next) setMicroThought(null);
    void commandBus.setCloseEyes(next).catch(() => {
      setCloseEyes(!next);
    });
  }, [closeEyes]);

  const speechBubbles = useCompanionSpeechBubbles();
  const {
    bubbleText,
    bubbleSubtitleText,
    bubbleActionText,
    bubbleVisible,
    userBubbleText,
    userBubbleVisible,
  } = speechBubbles;

  const { launchMode, loadingSteps, loadingVisible, setLoadingVisible, startupOpening } = useRuntimeBootstrap({
    setCharacterState,
    setLevelDesc,
    setMascotMood,
    setRuntimeConfig,
    setStatusText,
    setTtsServices,
    showSystemNotice,
  });
  // Archived journey pages outlive the startup window until they are read.
  const journeyInbox = useJourneyInbox(!loadingVisible);

  // Prewarm Live2D layout & native D3D11 stage behind LoadingScreen as soon as backend is ready
  useEffect(() => {
    if (statusText !== "ready") return;
    void prewarmMascotStage();
  }, [statusText]);

  const windowShell = useWindowShell({
    startupVisible: loadingVisible,
    alwaysOnTop: runtimeConfig?.companion.always_on_top ?? true,
  });

  const mouthSignal = companionAudio.mouthSignal;

  const wizard = useFirstRunWizard();

  useEffect(() => {
    void wizard.checkFirstRun();
  }, []);

  useEffect(() => {
    return installAudioGestureUnlock();
  }, []);

  const inputMedia = useCompanionInputMedia({
    runtimeConfig,
    onStopAudio: () => retireCompanionSpeechRef.current("input_media"),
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

  const mainTtsSettings = useTtsServiceSettings({
    runtimeConfig,
    setRuntimeConfig,
    setTtsServices,
    setTtsServiceBusy: runtime.setTtsServiceBusy,
    showSystemNotice,
  });
  const [visualRoastGrant, setVisualRoastGrant] =
    useState<ProactiveVisualRoastGrantState | null>(null);
  useEffect(() => {
    let active = true;
    void commandBus
      .getProactiveVisualRoastGrant()
      .then((grant) => {
        if (active) setVisualRoastGrant(grant);
      })
      .catch((err) => {
        console.warn("Failed to read proactive visual-roast grant:", err);
      });
    return () => {
      active = false;
    };
  }, [runtimeConfig?.companion.proactive_companion]);
  const companionVoice = useCompanionVoice({
    audio: companionAudio,
    setStatusText,
    showSystemNotice,
    voiceEnabled,
    sessionId: runtimeConfig?.companion.session_id ?? "default",
  });

  const dialogueStream = useCompanionDialogueStream({
    bubbles: speechBubbles,
    interactionLanguage: runtimeConfig?.companion.interaction_language ?? "zh",
    setSubmissionLocked,
    setStatusText,
    ttsProvider: runtimeConfig?.tts_primary.provider,
    ttsSpeechLanguage: runtimeConfig?.companion.tts_speech_language ?? "ja",
    voiceEnabled,
    responseDisplayMode: runtimeConfig?.companion.response_display_mode ?? "instant",
    displayPrimaryLanguage: runtimeConfig?.companion.display_primary_language ?? "zh",
    displaySubtitleEnabled: runtimeConfig?.companion.display_subtitle_enabled ?? true,
    displaySubtitleLanguage: runtimeConfig?.companion.display_subtitle_language ?? "ja",
    emotionDecorationStyle: normalizeEmotionDecorationStyle(
      runtimeConfig?.companion.emotion_decoration_style,
      runtimeConfig?.companion.display_emotion_decoration ?? true,
    ),
  });

  const scheduleBubbleHide = (durationMs?: number) => {
    speechBubbles.scheduleBubbleHide(durationMs, dialogueStream.currentText());
  };

  const finishDialogueTurn = (speak: boolean = true, voiceOverride?: { text: string; mood?: string }) => {
    const result = dialogueStream.finish(speak);
    if (!result.didFinish) return;

    const voiceLanguage = runtimeConfig?.companion.tts_speech_language ?? "ja";
    // Always prefer the backend's validated Lumos speech field over the
    // display-text fallback.
    let speech: string;
    if (voiceOverride !== undefined) {
      speech = voiceOverride.text.trim();
    } else {
      speech = result.speech;
    }



    if (speak && speech && voiceEnabled) {
      speechBubbles.clearBubbleTimer();
      const currentTurnId = dialogueStream.getCurrentTurnId() ?? undefined;
      void companionVoice
        .speakText(speech, voiceOverride?.mood ?? result.mood, currentTurnId, voiceLanguage)
        .then((dispatched) => {
          if (!dispatched) dialogueStream.revealFullText();
        });
    } else {
      dialogueStream.revealFullText();
    }
  };

  const scheduleDialogueIdleFinish = (durationMs: number = 2800, revealOnly: boolean = false) => {
    dialogueStream.scheduleIdleFinish(() => {
      // An idle timer may expose text or close a stalled turn, but never starts TTS.
      if (revealOnly) dialogueStream.revealFullText();
      else finishDialogueTurn(false);
    }, durationMs);
  };

  const companionChat = useCompanionChatController({
    audio: companionAudio,
    bubbles: speechBubbles,
    dialogueStream,
    submissionLocked,
    scheduleDialogueIdleFinish,
    setSubmissionLocked,
    setIntimacy,
    setStatusText,
    showSystemNotice,
    statusText,
    dialogueSessionId: runtimeConfig?.companion.session_id ?? "default",
  });
  const {
    releaseSubmissionLock,
    reserveSubmissionLock,
    submitUserPrompt,
  } = companionChat;
  const sendPrompt = () => {
    if (submissionLocked) return;
    void submitInput((text) => submitUserPrompt(text, { turnContext: { origin: "direct" } }));
  };




  const waitingSpeech = useCompanionWaitingSpeech({
    audio: companionAudio,
    config: runtimeConfig,
    voiceEnabled,
    statusText,
    wardrobeIdentity: `${runtime.snapshot.currentSkinPath}:${skinRenderRevision}`,
  });
  const companionEventBridge = useCompanionEventBridge({
    waitingSpeech,
    sessionId: runtimeConfig?.companion.session_id ?? "default",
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
    setMascotCameraCue: setCameraCue,
    setMediaBusy,
    setStatusText,
    showSystemNotice,
    statusText,
    setTtsServices,
    reserveSubmissionLock,
    releaseSubmissionLock,
    submitUserPrompt,
    addCapabilityBubble,
    dismissCapabilityBubble,
    clearAllCapabilityBubbles,
    voiceEnabled,
    onSkinChanged: (path, _isPreview) => {
      // Update runtime snapshot so MascotCanvas remounts with the current effective skin
      invalidateMascotPrewarmCache();
      setCurrentSkinPath(path);
      // Preview events (from Settings selection) update the canvas immediately.
      // Commit events (from Settings Save or agent direct commit) also update here.
    },
    onSkinCacheRefreshed: (path) => {
      if (path === runtime.snapshot.currentSkinPath) {
        invalidateMascotPrewarmCache();
        setSkinRenderRevision((revision) => revision + 1);
      }
    },
    onCharacterChanged: async (_id) => {
      invalidateMascotPrewarmCache();
      setSkinRenderRevision((revision) => revision + 1);
      // Reload skins for the new character without full page reload
      try {
        const { commandBus } = await import("./Service/commandBus");
        const skinsData = await commandBus.getSkins();
        setSkins(skinsData.skins);
        setCurrentSkinPath(skinsData.current_skin);
      } catch (err) {
        console.error("Failed to reload skins after character change:", err);
      }
    },
  });
  retireCompanionSpeechRef.current = companionEventBridge.retireCompanionSpeech;

  const companionInteractions = useCompanionInteractions({
    audio: companionAudio,
    bubbles: speechBubbles,
    dialogueStream,
    submissionLocked,
    intimacy,
    runtimeConfig,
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
    settingsOpen: showSettings,
    mediaBusy,
    visualRoastGrant,
    showNotice: showSystemNotice,
    setCaptureSuppressed: setCompanionCaptureSuppressed,
    submitUserPrompt,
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
    companionEventBridge.retireCompanionSpeech(action.kind);
    void commandBus.interruptDialogue(request);
  };

  // Structural guarantee: an idle visible bubble with no active audio or turn
  // in flight must always have an armed auto-hide timer (paused while hovered).
  useEffect(() => {
    if (
      bubbleVisible
      && !waitingSpeech.bubble
      && statusText === "ready"
      && !companionAudio.audioActive
      && !submissionLocked
    ) {
      speechBubbles.ensureBubbleAutoHide(dialogueStream.currentText());
    }
  }, [
    bubbleVisible,
    waitingSpeech.bubble,
    statusText,
    companionAudio.audioActive,
    submissionLocked,
    speechBubbles,
    dialogueStream,
  ]);

  const showWizard = !wizard.loading && !wizard.completed;

  const companionStage = useCompanionStageBinding({
    baseControlsVisible,
    cameraVideoRef,
    isFullScreenOverlay: showSettings || loadingVisible,
    model: {
      isDesktop: windowShell.isDesktop,
      hasActiveAudio: companionAudio.audioActive,
      preparationSteps: loadingSteps,
      buildMark: BUILD_MARK,
      bubbleActionText: waitingSpeech.bubble ? "" : bubbleActionText,
      bubbleText: waitingSpeech.bubble?.text ?? bubbleText,
      bubbleSubtitleText: waitingSpeech.bubble?.subtitle ?? bubbleSubtitleText,
      bubbleVisible: waitingSpeech.bubble !== null || bubbleVisible,
      cameraOpen,
      currentSkinPath: runtime.snapshot.currentSkinPath,
      skinRenderRevision,
      submissionLocked,
      inputText,
      intimacy,
      keyboardOpen,
      mascotMood,
      ambientPosture,
      cameraCue,
      microThought,
      closeEyes,
      theaterOpen: theaterWindowOpen,
      mascotRenderScale: normalizeMascotRenderScale(runtimeConfig?.companion.mascot_render_scale),
      mascotOnlyCapture,
      companionCaptureSuppressed,
      mediaBusy,
      micActive,
      motionGroup,
      mouthSignal,
      showSettings: settingsWindowOpen,
      statusText,
      systemNotice,
      userBubbleText,
      userBubbleVisible,
      voiceEnabled,
      ttsServices: runtime.snapshot.ttsServices,
      activeTtsProvider: runtimeConfig?.tts_primary.provider,
      activeCapabilityBubbles,
      unreadJourneyCount: journeyInbox.unreadCount,
    },
    actions: {
      onStopAudio: handleSpeechStop,
      onCaptureCameraFrame: captureCameraFrame,
      onDesktopVision: handleDesktopVision,
      onHideBubble: () => { waitingSpeech.cancel(); speechBubbles.hideBubble(); },
      onBubbleHoverChange: speechBubbles.setBubbleHovered,
      onMascotDialogue: (text) => {
        void submitUserPrompt(text, { turnContext: { origin: "direct" } });
      },
      onAskAboutJournal: (text) => {
        void submitUserPrompt(text, { turnContext: { origin: "direct" } });
      },
      onMascotHoverChange: setWindowHovered,
      onMascotPartClick: companionInteractions.handlePartClick,
      onPromptChange: setInputText,
      onRecallInput: recallInput,
      onSendPrompt: sendPrompt,
      onStartWindowDrag: windowShell.startWindowDrag,
      onToggleCamera: toggleCamera,
      onToggleCloseEyes: toggleCloseEyes,
      onToggleTheater: toggleTheater,
      onToggleKeyboard: toggleKeyboard,
      onToggleMic: toggleMicRecording,
      onToggleSettings: toggleSettings,
      onToggleVoice: toggleVoice,
      onSelectTtsProvider: mainTtsSettings.selectTtsProvider,
      onControlBarHoverChange: setControlBarHovered,
      onQuit: windowShell.quitApp,
    },
  });

  const shellPanels = useShellPanelsBinding({
    onQuit: windowShell.quitApp,
    launchMode,
    startupOpening,
    loadingSteps,
    loadingVisible,
    setLoadingVisible,
    showWelcomeBubble: companionInteractions.showWelcomeBubble,
    windowReady: windowShell.isWindowReady,
    suppressWelcomeBubble: submissionLocked || mediaBusy || micActive || userBubbleVisible || inputText.trim().length > 0,
  });
  useCompanionShortcuts({
    ready: !loadingVisible && !wizard.loading && wizard.completed,
    keyboardOpen,
    onKeyboardOpenChange: setKeyboardOpen,
    onDismiss: () => {
      if (showSettings) setShowSettings(false);
      else if (keyboardOpen) setKeyboardOpen(false);
      else if (cameraOpen) toggleCamera();
      else windowShell.dismissMain(runtimeConfig?.companion.escape_action);
    },
    onNotice: showSystemNotice,
  });

  return (
    <div
      className="w-full h-full relative overflow-hidden select-none bg-transparent pointer-events-none"
    >
      {showWizard && (
        <div className="pointer-events-auto">
          <React.Suspense fallback={null}>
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
          </React.Suspense>
        </div>
      )}
      <LoadingScreen
        actions={shellPanels.loading.actions}
        model={shellPanels.loading.model}
      />
      {!loadingVisible && windowShell.isWindowReady && <CompanionStage
        actions={companionStage.actions}
        model={companionStage.model}
        refs={companionStage.refs}
        renderAside={(mascotRect, viewport) => !loadingVisible && !showWizard && !showSettings && (
          generatedImages.visible && generatedImages.drawings.length > 0 ?
          <GeneratedImageCard drawings={generatedImages.drawings} mascotRect={mascotRect} viewport={viewport} onDismiss={generatedImages.dismiss} /> : null
        )}
      />}
    </div>
  );
}

function SettingsWindow() {
  const runtime = useRuntimeSnapshot();
  const closingRef = React.useRef(false);
  const noticeTimerRef = React.useRef<number | undefined>(undefined);
  const [settingsNotice, setSettingsNotice] = useState("");
  const { setCurrentSkinPath, setRuntimeConfig, setSelectedSkinPath } = runtime;
  const { confirmAction, ConfirmDialog } = useConfirmable();
  const showSettingsNotice = useCallback((text: string, durationMs = 3000) => {
    setSettingsNotice(text);
    if (noticeTimerRef.current !== undefined) {
      window.clearTimeout(noticeTimerRef.current);
    }
    noticeTimerRef.current = window.setTimeout(() => {
      setSettingsNotice("");
      noticeTimerRef.current = undefined;
    }, durationMs);
  }, []);
  const settingsController = useSettingsController({
    runtime,
    showSettings: true,
    setMascotMood: () => {},
    showSystemNotice: showSettingsNotice,
    confirmAction,
  });

  useEffect(() => () => {
    if (noticeTimerRef.current !== undefined) {
      window.clearTimeout(noticeTimerRef.current);
    }
  }, []);

  // ── Unified close coordinator ─────────────────────────────────────
  // All close entry points (header ×, footer 合上书本, Escape, native
  // close-request) route through this single function.
  const closeSettings = React.useCallback(async (beforeClose?: () => Promise<void>) => {
    if (closingRef.current) return;
    closingRef.current = true;
    try {
      const skinSaved = await settingsController.appearance.flushWardrobeChanges();
      const configSaved = await settingsController.autoSave.flush();
      if (!skinSaved || !configSaved) {
        const discard = await confirmAction("仍有未保存的修改。是否放弃这些修改并关闭？", { confirmLabel: "放弃并关闭", danger: true });
        if (!discard) { closingRef.current = false; return; }
      }
      try {
        await settingsController.appearance.cancelWardrobePreview();
      } catch (err) {
        console.error("Settings: wardrobe preview cancellation failed:", err);
        // Never trap the user in an unclosable Settings window.
      }
      // Use destroy() to terminate the window without emitting another
      // close-request (close() would re-trigger onCloseRequested).
      await beforeClose?.();
      await getCurrentWebviewWindow().destroy();
    } catch (err) {
      closingRef.current = false;
      console.error("Settings: failed to destroy managed window:", err);
      showSettingsNotice(`无法合上设定书: ${err}`, 5000);
    }
  }, [settingsController.appearance, settingsController.autoSave, confirmAction, showSettingsNotice]);

  // Stable ref so effects never need to re-register on callback change.
  const closeSettingsRef = React.useRef(closeSettings);
  closeSettingsRef.current = closeSettings;

  const settingsPanel = useSettingsPanelBinding({
    onClose: closeSettings,
    onSetSelectedSkinPath: setSelectedSkinPath,
    settings: settingsController,
    snapshot: runtime.snapshot,
  });

  useEffect(() => {
    let disposed = false;
    let unlistenSkin: (() => void) | undefined;
    let unlistenConflict: (() => void) | undefined;
    void listenForSkinChanges((path, isPreview) => {
      setCurrentSkinPath(path);
      // Only update Save model on authoritative commit events.
      // Preview events change the canvas but not the Save payload.
      if (!isPreview) {
        setSelectedSkinPath(path);
        setRuntimeConfig((current) =>
          current
            ? {
                ...current,
                companion: {
                  ...current.companion,
                  skin: path,
                },
              }
            : current,
        );
        // Clear conflict status on successful commit
        settingsController.appearance.setWardrobeStatus("committed");
        settingsController.appearance.setWardrobeStatusText("");
        settingsController.appearance.setHasWardrobePreview(false);
        settingsController.appearance.setWardrobePreviewToken(null);
        settingsController.appearance.setWardrobePreviewRevision(null);
      }
    }).then((cleanup) => {
      if (disposed) {
        cleanup();
      } else {
        unlistenSkin = cleanup;
      }
    });
    // Listen for wardrobe conflicts: an agent changed the skin while Settings is open
    void listenForWardrobeConflict((path) => {
      setCurrentSkinPath(path);
      setSelectedSkinPath(path);
      setRuntimeConfig((current) =>
        current
          ? {
              ...current,
              companion: {
                ...current.companion,
                skin: path,
              },
            }
          : current,
      );
      settingsController.appearance.setWardrobeStatus("conflict");
      settingsController.appearance.setWardrobeStatusText("代理人更换了装扮");
      settingsController.appearance.setHasWardrobePreview(false);
      settingsController.appearance.setWardrobePreviewToken(null);
      settingsController.appearance.setWardrobePreviewRevision(null);
    }).then((cleanup) => {
      if (disposed) {
        cleanup();
      } else {
        unlistenConflict = cleanup;
      }
    });
    return () => {
      disposed = true;
      unlistenSkin?.();
      unlistenConflict?.();
    };
  }, [setCurrentSkinPath, setRuntimeConfig, setSelectedSkinPath, settingsController.appearance]);

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (isDismissKey(event)) {
        event.preventDefault();
        closeSettingsRef.current();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;

    void getCurrentWebviewWindow().onCloseRequested((event) => {
      event.preventDefault();
      void closeSettingsRef.current();
    }).then((fn) => {
      if (disposed) {
        fn();
        return;
      }
      unlisten = fn;
    }).catch((error) => {
      if (!disposed) {
        console.warn("Settings: failed to register onCloseRequested listener:", error);
      }
    });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  return (
    <div className="w-full h-full relative overflow-hidden bg-transparent pointer-events-auto">
      <SettingsPanel
        sections={settingsPanel.sections}
        runtime={settingsPanel.runtime}
        settingsTab={settingsPanel.settingsTab}
        noticeText={settingsNotice}
        registeredProviders={settingsPanel.registeredProviders}
        registeredCapabilities={settingsPanel.registeredCapabilities}
        platformCompatibility={settingsPanel.platformCompatibility}
        ttsProviderMatrix={settingsPanel.ttsProviderMatrix}
        actions={settingsPanel.actions}
      />
      {ConfirmDialog}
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

  // Load the repository's 4-tier open-source (SIL OFL) font stack at runtime (zero binary bloat).
  useEffect(() => {
    let disposed = false;
    const loadOpenSourceFonts = async () => {
      for (let attempt = 0; attempt < 8; attempt++) {
        try {
          const basePath = await commandBus.getFontPath();
          if (disposed || !basePath) return;
          const normalized = basePath.replace(/\\/g, "/");
          const fontDir = normalized.replace(/\/[^/]+$/, "");
          const specs = [
            { family: "LXGW WenKai", file: "LXGWWenKai-Regular.ttf" },
            { family: "ZCOOL XiaoWei", file: "ZCOOLXiaoWei-Regular.ttf" },
            { family: "Ma Shan Zheng", file: "MaShanZheng-Regular.ttf" },
            { family: "Cinzel Decorative", file: "CinzelDecorative-Bold.ttf" },
          ];
          await Promise.allSettled(
            specs.map(async ({ family, file }) => {
              const url = convertFileSrc(`${fontDir}/${file}`);
              const face = new FontFace(family, `url("${url}") format("truetype")`, {
                style: "normal",
                weight: "100 900",
                display: "swap",
              });
              const loaded = await face.load();
              if (!disposed) {
                document.fonts.add(loaded);
              }
            }),
          );
          return;
        } catch {
          if (attempt < 7) {
            await new Promise((resolve) => window.setTimeout(resolve, 800));
          }
        }
      }
    };
    void loadOpenSourceFonts();
    return () => { disposed = true; };
  }, []);

  if (windowTarget === null) {
    return <div className="w-full h-full bg-transparent"></div>;
  }

  let content;
  switch (windowTarget) {
    case "settings":
      content = <AppErrorBoundary><SettingsWindow /></AppErrorBoundary>;
      break;
    case "provider_setup":
      content = <AppErrorBoundary><ProviderSetupWindow /></AppErrorBoundary>;
      break;
    case "theater":
      content = <AppErrorBoundary><TheaterWindow /></AppErrorBoundary>;
      break;
    case "main":
      content = <MainWindow />;
      break;
    case "unknown":
    default:
      content = <AppErrorFallback error={new Error("Unknown managed window target")} />;
      break;
  }

  return (
    <React.Suspense fallback={
      <div role="status" className="flex h-full items-center justify-center text-sm text-slate-400">
        正在加载…
      </div>
    }>
      {content}
    </React.Suspense>
  );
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
