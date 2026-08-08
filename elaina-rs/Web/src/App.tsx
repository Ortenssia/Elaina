import React, { useEffect, useCallback, useState } from "react";
import { safeListen } from "./Service/eventBus";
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
import {
  listenForPresentationLayoutChanges,
  listenForSkinChanges,
  listenForWardrobeConflict,
} from "./Service/eventBus";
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

import { useConfirmable } from "./UI/Settings/useConfirmable";
import type { CompanionSpeechStopAction } from "./UI/SpeechBubble";
import {
  commandBus,
  type CompanionPresentationLayout,
  type PresentationLayoutPatch,
} from "./Service/commandBus";
import type { CapabilityBubbleData } from "./UI/CapabilityBubble";
import {
  CAPABILITY_BUBBLE_MAX_ACTIVE_MS,
  CAPABILITY_BUBBLE_TERMINAL_VISIBLE_MS,
  capabilityBubbleRemovalDelay,
  shouldAddCapabilityBubble,
} from "./Service/capabilityBubbleLifecycle";
import { normalizeEmotionDecorationStyle, normalizeMascotRenderScale } from "./Service/tts";

const BUILD_MARK = "rs-ui-2026-06-15-native-layout";

interface NativeRendererEnvelope {
  kind: string;
  payload?: {
    zone?: string;
    turn_id?: string;
    speech_id?: string;
    played_ms?: number;
    total_ms?: number;
    layout?: CompanionPresentationLayout;
    base_revision?: number;
    interaction_id?: string;
    preview_sequence?: number;
    committed?: boolean;
  };
}

function nativeHitZoneToPart(zone: string): string {
  const normalized = zone.toLowerCase();
  return normalized.includes("head")
    || normalized.includes("face")
    || normalized.includes("hair")
    || normalized.includes("eye")
    ? "head"
    : "body";
}

export function MainWindow() {
  const windowTarget = window.location.hash.replace(/^#/, "") || null;
  const runtime = useRuntimeSnapshot();
  const [skinRenderRevision, setSkinRenderRevision] = useState(0);
  const [companionCaptureSuppressed, setCompanionCaptureSuppressed] = useState(false);
  const [presentationLayout, setPresentationLayout] =
    useState<CompanionPresentationLayout | null>(null);
  const [presentationLayoutSaving, setPresentationLayoutSaving] = useState(false);
  const presentationLayoutRef = React.useRef<CompanionPresentationLayout | null>(null);
  const presentationLayoutQueueRef = React.useRef<Promise<void>>(Promise.resolve());
  const presentationLayoutPendingRef = React.useRef(0);
  const presentationLayoutInteractionRef = React.useRef(0);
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
  const presentation = useCompanionPresentation({
    onVoiceDisabled: () => companionAudio.stopAudio("voice_disabled"),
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
    bubbleSubtitleText,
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

  const mouthSignal = companionAudio.mouthSignal;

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
    // Always prefer the backend's validated RP speech field over the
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
    rpMode: runtimeConfig?.companion.rp?.defaultMode ?? "companion",
    rpSessionId: runtimeConfig?.companion.session_id ?? "default",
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
    addCapabilityBubble,
    dismissCapabilityBubble,
    clearAllCapabilityBubbles,
    voiceEnabled,
    onSkinChanged: (path, _isPreview) => {
      // Update runtime snapshot so MascotCanvas remounts with the current effective skin
      setCurrentSkinPath(path);
      // Preview events (from Settings selection) update the canvas immediately.
      // Commit events (from Settings Save or agent direct commit) also update here.
    },
    onSkinCacheRefreshed: (path) => {
      if (path === runtime.snapshot.currentSkinPath) {
        setSkinRenderRevision((revision) => revision + 1);
      }
    },
    onCharacterChanged: async (_id) => {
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
    nativeRendererActive: runtimeConfig?.companion.renderer_backend === "native_wgpu",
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
    settingsOpen: showSettings,
    mediaBusy,
    visualRoastGrant: settingsController.social.visualRoastGrant,
    showNotice: showSystemNotice,
    setCaptureSuppressed: setCompanionCaptureSuppressed,
  });
  const nativePartClickRef = React.useRef(companionInteractions.handlePartClick);
  nativePartClickRef.current = companionInteractions.handlePartClick;

  const acceptPresentationLayout = useCallback((layout: CompanionPresentationLayout) => {
    presentationLayoutRef.current = layout;
    setPresentationLayout(layout);
  }, []);

  useEffect(() => {
    if (runtimeConfig?.companion.renderer_backend !== "native_wgpu") return;
    let disposed = false;
    let unlisten: (() => void) | undefined;

    void listenForPresentationLayoutChanges((layout) => {
      if (!disposed) acceptPresentationLayout(layout);
    }).then((cleanup) => {
      if (disposed) {
        cleanup();
      } else {
        unlisten = cleanup;
      }
    });

    void commandBus.getPresentationLayout()
      .then((result) => {
        if (!disposed) acceptPresentationLayout(result.layout);
      })
      .catch((error) => {
        console.error("Failed to load native presentation layout:", error);
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [runtimeConfig?.companion.renderer_backend, acceptPresentationLayout]);

  const commitPresentationLayout = useCallback(async (patch: PresentationLayoutPatch) => {
    presentationLayoutPendingRef.current += 1;
    setPresentationLayoutSaving(true);
    presentationLayoutInteractionRef.current += 1;
    const interactionId = `web-layout-${Date.now()}-${presentationLayoutInteractionRef.current}`;

    const commit = async () => {
      let current = presentationLayoutRef.current;
      if (!current) {
        current = (await commandBus.getPresentationLayout()).layout;
        acceptPresentationLayout(current);
      }
      const proposed: CompanionPresentationLayout = {
        ...current,
        window: { ...current.window, ...patch.window },
        character: { ...current.character, ...patch.character },
        bubble: { ...current.bubble, ...patch.bubble },
      };
      const result = await commandBus.commitPresentationLayout(
        current.revision,
        proposed,
        interactionId,
      );
      acceptPresentationLayout(result.layout);
    };

    const queued = presentationLayoutQueueRef.current.then(commit, commit);
    presentationLayoutQueueRef.current = queued.catch(() => undefined);
    try {
      await queued;
    } catch (error) {
      console.error("Failed to commit native presentation layout:", error);
      showSystemNotice("原生人物布局同步失败，请重试");
    } finally {
      presentationLayoutPendingRef.current -= 1;
      if (presentationLayoutPendingRef.current === 0) {
        setPresentationLayoutSaving(false);
      }
    }
  }, [acceptPresentationLayout, showSystemNotice]);

  useEffect(() => {
    if (runtimeConfig?.companion.renderer_backend !== "native_wgpu") return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void safeListen<NativeRendererEnvelope>("native-renderer-event", (event) => {
      const envelope = event.payload;
      const payload = envelope.payload;
      if (envelope.kind === "presentation_layout_changed") {
        if (payload?.layout) acceptPresentationLayout(payload.layout);
        return;
      }
      if (envelope.kind === "hit") {
        const zone = payload?.zone;
        if (zone) void nativePartClickRef.current(nativeHitZoneToPart(zone));
        return;
      }
      if (envelope.kind === "speech_started") {
        setStatusText("speaking");
        if (payload?.turn_id) dialogueStream.startReveal(payload.turn_id);
        return;
      }
      if (envelope.kind === "speech_progress") {
        if (payload?.turn_id && payload.total_ms) {
          dialogueStream.updateRevealPacing(
            payload.turn_id,
            (payload.played_ms ?? 0) / 1000,
            payload.total_ms / 1000,
          );
        }
        return;
      }
      if (envelope.kind === "speech_finished" || envelope.kind === "speech_stopped") {
        dialogueStream.revealFullText();
        setStatusText("ready");
        scheduleBubbleHide();
      }
    }).then((cleanup) => {
      if (disposed) {
        cleanup();
      } else {
        unlisten = cleanup;
      }
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [runtimeConfig?.companion.renderer_backend, acceptPresentationLayout]);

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
    baseControlsVisible:
      baseControlsVisible
      || runtimeConfig === null
      || runtimeConfig.companion.renderer_backend === "native_wgpu",
    buildMark: BUILD_MARK,
    bubbleActionText,
    bubbleText,
    bubbleSubtitleText,
    bubbleVisible,
    cameraOpen,
    cameraVideoRef,
    currentSkinPath: runtime.snapshot.currentSkinPath,
    skinRenderRevision,
    submissionLocked,
    inputText,
    intimacy,
    keyboardOpen,
    mascotMood,
    mascotRenderScale: normalizeMascotRenderScale(runtimeConfig?.companion.mascot_render_scale),
    mascotOnlyCapture,
    companionCaptureSuppressed,
    mediaBusy,
    micActive,
    motionGroup,
    mouthSignal,
    // Do not mount the legacy mascot while runtime configuration is still
    // loading. Native mode otherwise briefly shows both renderers at startup.
    nativeRendererActive:
      runtimeConfig === null || runtimeConfig.companion.renderer_backend === "native_wgpu",
    presentationLayout,
    presentationLayoutSaving,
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
    onHideBubble: speechBubbles.hideBubble,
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
    onCommitPresentationLayout: commitPresentationLayout,
    activeCapabilityBubbles,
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
  const closeSettings = React.useCallback(async () => {
    if (closingRef.current) return;
    closingRef.current = true;
    try {
      try {
        await settingsController.appearance.cancelWardrobePreview();
      } catch (err) {
        console.error("Settings: wardrobe preview cancellation failed:", err);
        // Never trap the user in an unclosable Settings window.
      }
      // Use destroy() to terminate the window without emitting another
      // close-request (close() would re-trigger onCloseRequested).
      await getCurrentWebviewWindow().destroy();
    } catch (err) {
      closingRef.current = false;
      console.error("Settings: failed to destroy managed window:", err);
      showSettingsNotice(`无法合上设定书: ${err}`, 5000);
    }
  }, [settingsController.appearance, showSettingsNotice]);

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
      if (event.key === "Escape") {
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
