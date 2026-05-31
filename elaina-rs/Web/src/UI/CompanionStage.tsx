import React, { useState, useRef } from "react";
import MascotCanvas from "../components/MascotCanvas";
import CameraPreview from "./CameraPreview";
import ChatPanel from "./ChatPanel";
import ControlBar from "./ControlBar";
import HeaderBadges from "./HeaderBadges";
import SpeechBubble from "./SpeechBubble";
import UserSpeechBubble from "./UserSpeechBubble";
import type { TtsServiceStatus } from "../Service/tts";

export interface CompanionStageModel {
  buildMark: string;
  bubbleActionText: string;
  bubbleText: string;
  bubbleVisible: boolean;
  cameraOpen: boolean;
  inputDisabled: boolean;
  inputText: string;
  intimacy: number;
  isControlsVisible: boolean;
  keyboardOpen: boolean;
  mascotMood: string;
  mediaBusy: boolean;
  micActive: boolean;
  motionGroup: string;
  mouthOpen: number;
  showSettings: boolean;
  statusText: string;
  systemNotice: string;
  userBubbleText: string;
  userBubbleVisible: boolean;
  voiceEnabled: boolean;
  ttsServices: TtsServiceStatus[];
  activeTtsProvider?: string;
}

export interface CompanionStageRefs {
  cameraPreviewRef: React.RefObject<HTMLDivElement | null>;
  cameraVideoRef: React.RefObject<HTMLVideoElement | null>;
  chatPanelRef: React.RefObject<HTMLDivElement | null>;
  controlBarRef: React.RefObject<HTMLDivElement | null>;
  headerBadgesRef?: React.RefObject<HTMLDivElement | null>;
}

export interface CompanionStageActions {
  onCaptureCameraFrame: () => void;
  onDesktopVision: (withMascot: boolean) => void;
  onMascotHoverChange: (hovered: boolean) => void;
  onMascotPartClick: (partName: string) => void;
  onOpenHistory: () => void;
  onPromptChange: (value: string) => void;
  onSendPrompt: () => void;
  onStartWindowDrag: (event: React.MouseEvent<HTMLElement>) => void;
  onToggleCamera: () => void;
  onToggleKeyboard: () => void;
  onToggleMic: () => void;
  onToggleSettings: () => void;
  onToggleVoice: () => void;
  onControlBarHoverChange: (hovered: boolean) => void;
  onQuit: () => void;
  onSelectTtsProvider: (provider: string) => void;
}

interface CompanionStageProps {
  actions: CompanionStageActions;
  model: CompanionStageModel;
  refs: CompanionStageRefs;
}

interface LayoutOffset {
  x: number;
  y: number;
}
type LayoutOffsets = Record<string, LayoutOffset>;

interface LayoutRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

const DEFAULT_LAYOUT_RECTS: Record<string, (viewportWidth: number, viewportHeight: number) => LayoutRect> = {
  badges: (vw) => ({ left: vw - 40 - 330, top: 15, width: 330, height: 48 }),
  bubble: (vw, vh) => ({ left: vw - 370 - 330, top: vh - 285 - 150, width: 330, height: 150 }),
  userBubble: (vw, vh) => ({ left: vw - 370 - 330, top: vh - 125 - 120, width: 330, height: 120 }),
  mascot: (vw, vh) => ({ left: vw - 20 - 330, top: vh - 65 - 500, width: 330, height: 500 }),
  chatPanel: (vw, vh) => ({ left: vw - 370 - 340, top: vh - 5 - 120, width: 340, height: 120 }),
  controlBar: (vw, vh) => ({ left: vw - 15 - 340, top: vh - 5 - 64, width: 340, height: 64 }),
};

const isOffsetFinite = (offset: unknown): offset is LayoutOffset => {
  if (!offset || typeof offset !== "object") return false;
  const value = offset as LayoutOffset;
  return Number.isFinite(value.x) && Number.isFinite(value.y);
};

const isRectOffscreen = (rect: LayoutRect, viewportWidth: number, viewportHeight: number) => {
  const visibleMargin = 24;
  const left = rect.left;
  const right = rect.left + rect.width;
  const top = rect.top;
  const bottom = rect.top + rect.height;
  return (
    right < visibleMargin ||
    left > viewportWidth - visibleMargin ||
    bottom < visibleMargin ||
    top > viewportHeight - visibleMargin
  );
};

const sanitizeLayoutOffsets = (offsets: LayoutOffsets): LayoutOffsets => {
  const viewportWidth = Math.max(window.innerWidth || 0, 1);
  const viewportHeight = Math.max(window.innerHeight || 0, 1);
  const sanitized: LayoutOffsets = {};

  for (const [id, offset] of Object.entries(offsets)) {
    if (!isOffsetFinite(offset)) continue;

    const getDefaultRect = DEFAULT_LAYOUT_RECTS[id];
    if (!getDefaultRect) {
      sanitized[id] = offset;
      continue;
    }

    const defaultRect = getDefaultRect(viewportWidth, viewportHeight);
    const rect = {
      ...defaultRect,
      left: defaultRect.left + offset.x,
      top: defaultRect.top + offset.y,
    };

    if (!isRectOffscreen(rect, viewportWidth, viewportHeight)) {
      sanitized[id] = offset;
    }
  }

  return sanitized;
};

const saveLayoutOffsets = (offsets: LayoutOffsets) => {
  if (Object.keys(offsets).length === 0) {
    localStorage.removeItem("elaina_layout_offsets");
  } else {
    localStorage.setItem("elaina_layout_offsets", JSON.stringify(offsets));
  }
};

interface DraggableWrapperProps {
  id: string;
  isEditable: boolean;
  offset: LayoutOffset;
  onOffsetChange: (id: string, offset: LayoutOffset) => void;
  children: React.ReactNode;
  className?: string;
  label: string;
}

function DraggableWrapper({
  id,
  isEditable,
  offset,
  onOffsetChange,
  children,
  className = "",
  label,
}: DraggableWrapperProps) {
  const dragRef = useRef<{
    startX: number;
    startY: number;
    startOffsetX: number;
    startOffsetY: number;
  } | null>(null);

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!isEditable) return;
    if (e.button !== 0) return;
    
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    
    dragRef.current = {
      startX: e.clientX,
      startY: e.clientY,
      startOffsetX: offset.x,
      startOffsetY: offset.y,
    };
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag) return;
    
    e.stopPropagation();
    const dx = e.clientX - drag.startX;
    const dy = e.clientY - drag.startY;
    
    onOffsetChange(id, {
      x: drag.startOffsetX + dx,
      y: drag.startOffsetY + dy,
    });
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag) return;
    
    e.stopPropagation();
    e.currentTarget.releasePointerCapture(e.pointerId);
    dragRef.current = null;
  };

  return (
    <div
      style={{
        transform: `translate(${offset.x}px, ${offset.y}px)`,
      }}
      className={className}
    >
      {isEditable && (
        <div 
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          className="absolute inset-0 bg-purple-950/30 backdrop-blur-[1px] border-2 border-dashed border-purple-400/80 rounded-3xl flex flex-col items-center justify-center cursor-move z-[999] pointer-events-auto shadow-[0_0_15px_rgba(168,85,247,0.3)] animate-pulse"
        >
          <span className="text-[10px] font-bold text-white bg-purple-700/90 px-2 py-0.5 rounded-lg shadow-md font-serif tracking-wider select-none">
            {label}
          </span>
          <span className="text-[8px] text-purple-200 mt-1 select-none font-sans font-semibold">
            拖动以移动位置
          </span>
        </div>
      )}
      {children}
    </div>
  );
}

export default function CompanionStage(props: CompanionStageProps) {
  const {
    actions,
    model,
    refs,
  } = props;
  const {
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
  } = model;
  const {
    cameraPreviewRef,
    cameraVideoRef,
    chatPanelRef,
    controlBarRef,
    headerBadgesRef,
  } = refs;
  const {
    onCaptureCameraFrame,
    onDesktopVision,
    onMascotHoverChange,
    onMascotPartClick,
    onOpenHistory,
    onPromptChange,
    onSendPrompt,
    onStartWindowDrag,
    onToggleCamera,
    onToggleKeyboard,
    onToggleMic,
    onToggleSettings,
    onToggleVoice,
    onControlBarHoverChange,
    onQuit,
    onSelectTtsProvider,
  } = actions;

  const [layoutOffsets, setLayoutOffsets] = useState<LayoutOffsets>(() => {
    try {
      const saved = localStorage.getItem("elaina_layout_offsets");
      const parsed = saved ? JSON.parse(saved) : {};
      const sanitized = sanitizeLayoutOffsets(parsed);
      if (saved && JSON.stringify(parsed) !== JSON.stringify(sanitized)) {
        saveLayoutOffsets(sanitized);
      }
      return sanitized;
    } catch (e) {
      localStorage.removeItem("elaina_layout_offsets");
      return {};
    }
  });
  const [isLayoutEditable, setIsLayoutEditable] = useState(false);

  const handleOffsetChange = (id: string, offset: LayoutOffset) => {
    setLayoutOffsets((prev) => {
      const updated = { ...prev, [id]: offset };
      saveLayoutOffsets(updated);
      return updated;
    });
  };

  const handleResetLayout = () => {
    setLayoutOffsets({});
    saveLayoutOffsets({});
  };

  return (
    <>
      {isLayoutEditable && (
        <div className="fixed top-4 right-4 z-[10000] flex gap-2 pointer-events-auto">
          <button
            onClick={handleResetLayout}
            className="px-4 py-2 bg-zinc-800/90 hover:bg-zinc-700/90 backdrop-blur-md border border-white/10 text-white text-xs font-bold rounded-full shadow-xl transition-all cursor-pointer hover:scale-105 active:scale-95"
          >
            重置默认布局
          </button>
          <button
            onClick={() => setIsLayoutEditable(false)}
            className="px-4 py-2 bg-gradient-to-r from-purple-600 to-indigo-600 hover:from-purple-500 hover:to-indigo-500 text-white text-xs font-bold rounded-full shadow-xl transition-all flex items-center gap-1.5 cursor-pointer hover:scale-105 active:scale-95"
          >
            🔒 保存并锁定布局
          </button>
        </div>
      )}

      <DraggableWrapper
        id="badges"
        isEditable={isLayoutEditable}
        offset={layoutOffsets.badges || { x: 0, y: 0 }}
        onOffsetChange={handleOffsetChange}
        className="absolute right-[40px] w-[330px] top-[15px] z-50 transition-all duration-500"
        label="顶部徽章"
      >
        <HeaderBadges
          panelRef={headerBadgesRef}
          isVisible={isControlsVisible || isLayoutEditable}
          intimacy={intimacy}
          statusText={statusText}
          micActive={micActive}
          buildMark={buildMark}
          isLayoutEditable={isLayoutEditable}
          onToggleLayoutEditable={() => setIsLayoutEditable(!isLayoutEditable)}
          onResetLayout={handleResetLayout}
        />
      </DraggableWrapper>

      <DraggableWrapper
        id="bubble"
        isEditable={isLayoutEditable}
        offset={layoutOffsets.bubble || { x: 0, y: 0 }}
        onOffsetChange={handleOffsetChange}
        className="absolute right-[370px] bottom-[285px] w-[330px] z-50 transition-all duration-500"
        label="魔女气泡"
      >
        <SpeechBubble
          bubbleVisible={bubbleVisible || isLayoutEditable}
          bubbleText={bubbleText || (isLayoutEditable ? "这是一条魔女气泡示例，用于调整布局位置。" : "")}
          actionText={bubbleActionText}
        />
      </DraggableWrapper>

      <DraggableWrapper
        id="userBubble"
        isEditable={isLayoutEditable}
        offset={layoutOffsets.userBubble || { x: 0, y: 0 }}
        onOffsetChange={handleOffsetChange}
        className="absolute right-[370px] bottom-[125px] w-[330px] z-50 transition-all duration-500"
        label="用户气泡"
      >
        <UserSpeechBubble 
          bubbleVisible={userBubbleVisible || isLayoutEditable}
          bubbleText={userBubbleText || (isLayoutEditable ? "这是一条用户气泡示例，用于调整布局位置。" : "")}
        />
      </DraggableWrapper>

      {systemNotice ? (
        <div className="absolute right-[20px] top-[74px] max-w-[420px] px-3 py-2 text-xs font-semibold text-zinc-100 bg-black/70 border border-white/15 rounded-xl shadow-lg z-50 pointer-events-none">
          {systemNotice}
        </div>
      ) : null}

      <DraggableWrapper
        id="mascot"
        isEditable={isLayoutEditable}
        offset={layoutOffsets.mascot || { x: 0, y: 0 }}
        onOffsetChange={handleOffsetChange}
        className="absolute right-[20px] bottom-[65px] w-[330px] h-[500px] z-10 transition-all duration-500"
        label="看板娘"
      >
        <MascotCanvas
          mouthOpenVal={mouthOpen}
          mood={mascotMood}
          motionGroup={motionGroup}
          onHoverChange={onMascotHoverChange}
          onPartClick={onMascotPartClick}
        />
      </DraggableWrapper>

      <DraggableWrapper
        id="chatPanel"
        isEditable={isLayoutEditable}
        offset={layoutOffsets.chatPanel || { x: 0, y: 0 }}
        onOffsetChange={handleOffsetChange}
        className="absolute right-[370px] bottom-[5px] w-[340px] z-50 transition-all duration-500"
        label="输入框"
      >
        <ChatPanel
          panelRef={chatPanelRef}
          keyboardOpen={keyboardOpen || isLayoutEditable}
          inputText={inputText}
          inputDisabled={inputDisabled}
          mediaBusy={mediaBusy}
          onInputChange={onPromptChange}
          onSend={onSendPrompt}
          onDesktopVision={onDesktopVision}
          onOpenHistory={onOpenHistory}
        />
      </DraggableWrapper>

      <CameraPreview
        panelRef={cameraPreviewRef}
        cameraOpen={cameraOpen}
        keyboardOpen={keyboardOpen}
        mediaBusy={mediaBusy}
        cameraVideoRef={cameraVideoRef}
        onCapture={onCaptureCameraFrame}
      />

      <DraggableWrapper
        id="controlBar"
        isEditable={isLayoutEditable}
        offset={layoutOffsets.controlBar || { x: 0, y: 0 }}
        onOffsetChange={handleOffsetChange}
        className="absolute right-[15px] bottom-[5px] w-[340px] z-50 transition-all duration-500"
        label="控制栏"
      >
        <ControlBar
          panelRef={controlBarRef}
          isControlsVisible={isControlsVisible || isLayoutEditable}
          keyboardOpen={keyboardOpen}
          voiceEnabled={voiceEnabled}
          micActive={micActive}
          cameraOpen={cameraOpen}
          showSettings={showSettings}
          ttsServices={ttsServices}
          activeTtsProvider={activeTtsProvider}
          onSelectTtsProvider={onSelectTtsProvider}
          onToggleKeyboard={onToggleKeyboard}
          onToggleVoice={onToggleVoice}
          onToggleMic={onToggleMic}
          onToggleCamera={onToggleCamera}
          onToggleSettings={onToggleSettings}
          onQuit={onQuit}
          onMouseDown={onStartWindowDrag}
          onHoverChange={onControlBarHoverChange}
        />
      </DraggableWrapper>
    </>
  );
}
