import { useRef, type RefObject } from "react";
import type React from "react";
import { useToolbarRenderSync } from "../Renderer/useToolbarRenderSync";
import type { TtsServiceStatus } from "./tts";
import type {
  CompanionStageActions,
  CompanionStageModel,
  CompanionStageRefs,
} from "../UI/CompanionStage";

interface UseCompanionStageBindingParams {
  baseControlsVisible: boolean;
  buildMark: string;
  bubbleActionText: string;
  bubbleText: string;
  bubbleVisible: boolean;
  cameraOpen: boolean;
  cameraVideoRef: RefObject<HTMLVideoElement | null>;
  inputDisabled: boolean;
  inputText: string;
  intimacy: number;
  keyboardOpen: boolean;
  mascotMood: string;
  mediaBusy: boolean;
  micActive: boolean;
  motionGroup: string;
  mouthOpen: number;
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
  onOpenHistory: () => void;
  onPromptChange: (value: string) => void;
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
}

export const useCompanionStageBinding = ({
  baseControlsVisible,
  buildMark,
  bubbleActionText,
  bubbleText,
  bubbleVisible,
  cameraOpen,
  cameraVideoRef,
  inputDisabled,
  inputText,
  intimacy,
  keyboardOpen,
  mascotMood,
  mediaBusy,
  micActive,
  motionGroup,
  mouthOpen,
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
}: UseCompanionStageBindingParams) => {
  const controlBarRef = useRef<HTMLDivElement | null>(null);
  const chatPanelRef = useRef<HTMLDivElement | null>(null);
  const cameraPreviewRef = useRef<HTMLDivElement | null>(null);
  const headerBadgesRef = useRef<HTMLDivElement | null>(null);
  const isControlsVisible = baseControlsVisible || cameraOpen;

  useToolbarRenderSync({
    cameraOpen,
    cameraPreviewRef,
    chatPanelRef,
    controlBarRef,
    badgesRef: headerBadgesRef,
    isControlsVisible,
    keyboardOpen,
    isFullScreenOverlay,
  });

  const model: CompanionStageModel = {
    buildMark,
    bubbleActionText,
    bubbleText,
    bubbleVisible,
    cameraOpen,
    inputDisabled,
    inputText,
    intimacy,
    isControlsVisible,
    keyboardOpen,
    mascotMood,
    mediaBusy,
    micActive,
    motionGroup,
    mouthOpen,
    showSettings,
    statusText,
    systemNotice,
    userBubbleText,
    userBubbleVisible,
    voiceEnabled,
    ttsServices,
    activeTtsProvider,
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
  };

  return {
    actions,
    model,
    refs,
  };
};
