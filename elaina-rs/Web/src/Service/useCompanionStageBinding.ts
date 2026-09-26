import { useRef, type RefObject } from "react";
import type React from "react";
import type { BootstrapStep } from "./useRuntimeBootstrap";
import { useToolbarRenderSync } from "../Renderer/useToolbarRenderSync";
import type { TtsServiceStatus } from "./tts";
import type { MouthSignal } from "./mouthSignal";
import type { CapabilityBubbleData } from "../UI/CapabilityBubble";
import type {
  CompanionStageActions,
  CompanionStageModel,
  CompanionStageRefs,
} from "../UI/CompanionStage";
import type { CompanionSpeechStopAction } from "../UI/SpeechBubble";

interface UseCompanionStageBindingParams {
  baseControlsVisible: boolean;
  isDesktop: boolean;
  buildMark: string;
  bubbleActionText: string;
  bubbleText: string;
  bubbleSubtitleText: string;
  bubbleVisible: boolean;
  cameraOpen: boolean;
  cameraVideoRef: RefObject<HTMLVideoElement | null>;
  currentSkinPath: string;
  skinRenderRevision: number;
  submissionLocked: boolean;
  inputText: string;
  intimacy: number;
  keyboardOpen: boolean;
  mascotMood: string;
  mascotRenderScale: number;
  mascotOnlyCapture: boolean;
  companionCaptureSuppressed: boolean;
  mediaBusy: boolean;
  micActive: boolean;
  motionGroup: string;
  mouthSignal: MouthSignal;
  isFullScreenOverlay: boolean;
  showSettings: boolean;
  statusText: string;
  preparationSteps?: BootstrapStep[];
  systemNotice: string;
  userBubbleText: string;
  userBubbleVisible: boolean;
  voiceEnabled: boolean;
  onCaptureCameraFrame: () => void;
  onControlBarHoverChange: (hovered: boolean) => void;
  onDesktopVision: (withMascot: boolean) => void;
  onMascotDialogue: (text: string) => void;
  onMascotHoverChange: (hovered: boolean) => void;
  onMascotPartClick: (partName: string) => void;
  onHideBubble: () => void;
  onOpenHistory: () => void;
  onPromptChange: (value: string) => void;
  onRecallInput: (direction: -1 | 1) => void;
  onQuit: () => void;
  onSendPrompt: () => void;
  onStartWindowDrag: (event: React.MouseEvent<HTMLElement>) => void;
  onToggleCamera: () => void;
  onToggleKeyboard: () => void;
  onToggleMic: () => void;
  onToggleSettings: () => void;
  onToggleVoice: () => void;
  ttsServices: TtsServiceStatus[];
  activeTtsProvider?: string;
  onSelectTtsProvider: (provider: string) => void;
  onStopAudio: (action: CompanionSpeechStopAction) => void;
  hasActiveAudio: boolean;
  activeCapabilityBubbles: Map<string, CapabilityBubbleData>;
}

export const useCompanionStageBinding = ({
  baseControlsVisible,
  isDesktop,
  buildMark,
  bubbleActionText,
  bubbleText,
  bubbleSubtitleText,
  bubbleVisible,
  cameraOpen,
  cameraVideoRef,
  currentSkinPath,
  skinRenderRevision,
  submissionLocked,
  inputText,
  intimacy,
  keyboardOpen,
  mascotMood,
  mascotRenderScale,
  mascotOnlyCapture,
  companionCaptureSuppressed,
  mediaBusy,
  micActive,
  motionGroup,
  mouthSignal,
  isFullScreenOverlay,
  showSettings,
  statusText,
  preparationSteps,
  systemNotice,
  userBubbleText,
  userBubbleVisible,
  voiceEnabled,
  onCaptureCameraFrame,
  onControlBarHoverChange,
  onDesktopVision,
  onMascotDialogue,
  onMascotHoverChange,
  onMascotPartClick,
  onHideBubble,
  onOpenHistory,
  onPromptChange,
  onRecallInput,
  onQuit,
  onSendPrompt,
  onStartWindowDrag,
  onToggleCamera,
  onToggleKeyboard,
  onToggleMic,
  onToggleSettings,
  onToggleVoice,
  ttsServices,
  activeTtsProvider,
  onSelectTtsProvider,
  onStopAudio,
  hasActiveAudio,
  activeCapabilityBubbles,
}: UseCompanionStageBindingParams) => {
  const controlBarRef = useRef<HTMLDivElement | null>(null);
  const chatPanelRef = useRef<HTMLDivElement | null>(null);
  const cameraPreviewRef = useRef<HTMLDivElement | null>(null);
  const headerBadgesRef = useRef<HTMLDivElement | null>(null);
  const isControlsVisible = baseControlsVisible || cameraOpen;

  useToolbarRenderSync(isFullScreenOverlay);

  const model: CompanionStageModel = {
    isDesktop,
    buildMark,
    bubbleActionText,
    bubbleText,
    bubbleSubtitleText,
    bubbleVisible,
    cameraOpen,
    currentSkinPath,
    skinRenderRevision,
    submissionLocked,
    inputText,
    intimacy,
    isControlsVisible,
    keyboardOpen,
    mascotMood,
    mascotRenderScale,
    mascotOnlyCapture,
    companionCaptureSuppressed,
    mediaBusy,
    micActive,
    motionGroup,
    mouthSignal,
    showSettings,
    statusText,
    preparationSteps,
    systemNotice,
    userBubbleText,
    userBubbleVisible,
    voiceEnabled,
    ttsServices,
    activeTtsProvider,
    hasActiveAudio,
    activeCapabilityBubbles,
  };


  const refs: CompanionStageRefs = {
    cameraPreviewRef,
    cameraVideoRef,
    chatPanelRef,
    controlBarRef,
    headerBadgesRef,
  };

  const actions: CompanionStageActions = {
    onCaptureCameraFrame,
    onControlBarHoverChange,
    onDesktopVision,
    onMascotDialogue,
    onMascotHoverChange,
    onMascotPartClick,
    onHideBubble,
    onOpenHistory,
    onPromptChange,
    onRecallInput,
    onQuit,
    onSendPrompt,
    onStartWindowDrag,
    onToggleCamera,
    onToggleKeyboard,
    onToggleMic,
    onToggleSettings,
    onToggleVoice,
    onSelectTtsProvider,
    onStopAudio,
  };


  return {
    actions,
    model,
    refs,
  };
};
