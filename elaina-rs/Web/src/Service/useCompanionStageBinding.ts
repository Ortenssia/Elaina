import { useRef, type RefObject } from "react";
import type React from "react";
import { useToolbarRenderSync } from "../Renderer/useToolbarRenderSync";
import type { TtsServiceStatus } from "./tts";
import type { RpInputMode } from "./tts";
import type { MouthSignal } from "./mouthSignal";
import type { CapabilityBubbleData } from "../UI/CapabilityBubble";
import type {
  CompanionPresentationLayout,
  PresentationLayoutPatch,
} from "./commandBus";
import type {
  CompanionStageActions,
  CompanionStageModel,
  CompanionStageRefs,
} from "../UI/CompanionStage";
import type { CompanionSpeechStopAction } from "../UI/SpeechBubble";

interface UseCompanionStageBindingParams {
  baseControlsVisible: boolean;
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
  nativeRendererActive: boolean;
  presentationLayout: CompanionPresentationLayout | null;
  presentationLayoutSaving: boolean;
  isFullScreenOverlay: boolean;
  showSettings: boolean;
  statusText: string;
  systemNotice: string;
  userBubbleText: string;
  userBubbleVisible: boolean;
  voiceEnabled: boolean;
  onCaptureCameraFrame: () => void;
  onControlBarHoverChange: (hovered: boolean) => void;
  onDesktopVision: (withMascot: boolean) => void;
  onMascotHoverChange: (hovered: boolean) => void;
  onMascotPartClick: (partName: string) => void;
  onHideBubble: () => void;
  onOpenHistory: () => void;
  onPromptChange: (value: string) => void;
  onQuit: () => void;
  onSendPrompt: (inputMode?: RpInputMode) => void;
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
  onCommitPresentationLayout: (patch: PresentationLayoutPatch) => Promise<void>;
  hasActiveAudio: boolean;
  activeCapabilityBubbles: Map<string, CapabilityBubbleData>;
}

export const useCompanionStageBinding = ({
  baseControlsVisible,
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
  nativeRendererActive,
  presentationLayout,
  presentationLayoutSaving,
  isFullScreenOverlay,
  showSettings,
  statusText,
  systemNotice,
  userBubbleText,
  userBubbleVisible,
  voiceEnabled,
  onCaptureCameraFrame,
  onControlBarHoverChange,
  onDesktopVision,
  onMascotHoverChange,
  onMascotPartClick,
  onHideBubble,
  onOpenHistory,
  onPromptChange,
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
  onCommitPresentationLayout,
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
    nativeRendererActive,
    presentationLayout,
    presentationLayoutSaving,
    showSettings,
    statusText,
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
    onMascotHoverChange,
    onMascotPartClick,
    onHideBubble,
    onOpenHistory,
    onPromptChange,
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
    onCommitPresentationLayout,
  };


  return {
    actions,
    model,
    refs,
  };
};
