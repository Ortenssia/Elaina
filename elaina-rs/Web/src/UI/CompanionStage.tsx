import React, { useEffect, useLayoutEffect, useMemo, useRef, useState, useCallback } from "react";
import {
  desktopGeometryChanging,
  expandToDesktop,
  findAdjacentMonitorForCursor,
  getMonitorCount,
  layoutVisibleAreas,
  migrateCompanionToMonitor,
  rebaseDesktopScene,
  switchToNextMonitor,
} from "../Service/desktopLayout";
import { commandBus } from "../Service/commandBus";
import MascotCanvas from "../components/MascotCanvas";
import type { StageCameraCue } from "../components/MascotCanvas/MascotDrawing";
import type { AmbientPosture } from "../components/MascotCanvas/MotionController";
import MicroThoughtBubble from "./MicroThoughtBubble";
import CameraPreview from "./CameraPreview";
import WindowControls from "./WindowControls";
import CapabilityBubbleContainer from "./CapabilityBubbleContainer";
import type { CapabilityBubbleData } from "./CapabilityBubble";
import ChatPanel from "./ChatPanel";
import ControlBar from "./ControlBar";
import HeaderBadges from "./HeaderBadges";
import StarBroochArc, { type BroochAnchorSide, type BroochMenuAlign } from "./StarBroochArc";

const LumosHandbook = React.lazy(() => import("./LumosHandbook"));
import { useDirectGpuDrag } from "./useDirectGpuDrag";
import { listenForMainHandbookRequests, onHandbookRequest } from "../Service/lumosHandbook";
import type { BootstrapStep } from "../Service/useRuntimeBootstrap";
import SpeechBubble from "./SpeechBubble";
import type { CompanionSpeechStopAction } from "./SpeechBubble";
import UserSpeechBubble from "./UserSpeechBubble";
import type { TtsServiceStatus } from "../Service/tts";
import type { MouthSignal } from "../Service/mouthSignal";
import InteractiveSurface from "../Renderer/InteractiveSurface";
import { useRegisterHitRegion } from "../Renderer/HitRegionRegistry";

export interface CompanionStageModel {
  isDesktop: boolean;
  hasActiveAudio: boolean;
  buildMark: string;
  bubbleActionText: string;
  bubbleText: string;
  bubbleSubtitleText: string;
  bubbleVisible: boolean;
  cameraOpen: boolean;
  currentSkinPath: string;
  skinRenderRevision: number;
  submissionLocked: boolean;
  inputText: string;
  intimacy: number;
  isControlsVisible: boolean;
  keyboardOpen: boolean;
  mascotMood: string;
  ambientPosture?: AmbientPosture;
  cameraCue?: StageCameraCue;
  microThought?: string | null;
  closeEyes?: boolean;
  theaterOpen?: boolean;
  isWindowReady?: boolean;
  mascotRenderScale: number;
  mascotOnlyCapture: boolean;
  companionCaptureSuppressed: boolean;
  mediaBusy: boolean;
  micActive: boolean;
  motionGroup: string;
  mouthSignal: MouthSignal;
  showSettings: boolean;
  statusText: string;
  preparationSteps?: BootstrapStep[];
  systemNotice: string;
  userBubbleText: string;
  userBubbleVisible: boolean;
  voiceEnabled: boolean;
  ttsServices: TtsServiceStatus[];
  activeTtsProvider?: string;
  activeCapabilityBubbles: Map<string, CapabilityBubbleData>;
  unreadJourneyCount?: number;
}

export interface CompanionStageRefs {
  cameraPreviewRef: React.RefObject<HTMLDivElement | null>;
  cameraVideoRef: React.RefObject<HTMLVideoElement | null>;
  chatPanelRef: React.RefObject<HTMLDivElement | null>;
  controlBarRef: React.RefObject<HTMLDivElement | null>;
  headerBadgesRef?: React.RefObject<HTMLDivElement | null>;
}

export interface CompanionStageActions {
  onStopAudio: (action: CompanionSpeechStopAction) => void;
  onCaptureCameraFrame: () => void;
  onDesktopVision: (withMascot: boolean) => void;
  onMascotDialogue: (text: string) => void;
  onAskAboutJournal?: (prompt: string) => void;
  onMascotHoverChange: (hovered: boolean) => void;
  onMascotPartClick: (partName: string) => void;
  onHideBubble: () => void;
  onBubbleHoverChange?: (hovered: boolean) => void;
  onPromptChange: (value: string) => void;
  onRecallInput: (direction: -1 | 1) => void;
  onSendPrompt: () => void;
  onStartWindowDrag: (event: React.MouseEvent<HTMLElement>) => void;
  onToggleCamera: () => void;
  onToggleCloseEyes?: () => void;
  onToggleTheater?: () => void;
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
  renderAside?: (mascotRect: LayoutRect, viewport: { width: number; height: number }) => React.ReactNode;
}

interface LayoutOffset {
  x: number;
  y: number;
  scale?: number;
}
type LayoutOffsets = Record<string, LayoutOffset>;

interface LayoutRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

const MASCOT_BASE_WIDTH = 330;
const MASCOT_BASE_HEIGHT = 500;
const mascotBaseRect = (vw: number, vh: number): LayoutRect => ({
  left: vw - 20 - MASCOT_BASE_WIDTH,
  top: vh - 68 - MASCOT_BASE_HEIGHT,
  width: MASCOT_BASE_WIDTH,
  height: MASCOT_BASE_HEIGHT,
});

const DEFAULT_LAYOUT_RECTS: Record<string, (viewportWidth: number, viewportHeight: number, badgesAnchorHeight: number) => LayoutRect> = {
  // All companion widgets anchor relative to mascotBaseRect (never raw viewport clamps) so
  // relative widget spacing stays invariant across viewport resizes and multi-monitor switches.
  badges: (vw, vh, anchorHeight) => {
    const m = mascotBaseRect(vw, vh);
    return { left: m.left - 70, top: m.top + 568 - anchorHeight + 15, width: 400, height: 48 };
  },
  bubble: (vw, vh) => {
    const m = mascotBaseRect(vw, vh);
    return { left: m.left - 456, top: m.top - 20, width: 432, height: 304 };
  },
  userBubble: (vw, vh) => {
    const m = mascotBaseRect(vw, vh);
    return { left: m.left - 456, top: m.top + 294, width: 432, height: 80 };
  },
  mascot: (vw, vh) => mascotBaseRect(vw, vh),
  chatPanel: (vw, vh) => {
    const m = mascotBaseRect(vw, vh);
    return { left: m.left - 456, top: m.top + 386, width: 432, height: 110 };
  },
  controlBar: (vw, vh) => {
    const m = mascotBaseRect(vw, vh);
    return { left: m.left - 66, top: m.top + 508, width: 396, height: 48 };
  },
};

const BROOCH_ORB_SIZE = 44;
const BROOCH_FOLIO_WIDTH = 224;
const BROOCH_FOLIO_GAP = 14;
const BROOCH_FOLIO_HEIGHT = 412;
const BROOCH_CHAT_CLEARANCE = 12;

interface RectBox {
  left: number;
  top: number;
  width: number;
  height: number;
}

const rectsOverlapArea = (a: RectBox, b: RectBox): number => {
  const xOverlap = Math.min(a.left + a.width, b.left + b.width) - Math.max(a.left, b.left);
  const yOverlap = Math.min(a.top + a.height, b.top + b.height) - Math.max(a.top, b.top);
  return xOverlap > 0 && yOverlap > 0 ? xOverlap * yOverlap : 0;
};

const resolveFolioPlacement = (params: {
  orbLeftPx: number;
  orbTopPx: number;
  preferredSide: BroochAnchorSide;
  originX: number;
  originY: number;
  sceneScale: number;
  viewportWidth: number;
  viewportHeight: number;
  chatPanelSceneRect: RectBox | null;
}): { side: BroochAnchorSide; menuAlign: BroochMenuAlign; menuTopOffsetPx: number } => {
  const {
    orbLeftPx,
    orbTopPx,
    preferredSide,
    originX,
    originY,
    sceneScale,
    viewportWidth,
    viewportHeight,
    chatPanelSceneRect,
  } = params;
  const safeScale = sceneScale > 0.05 ? sceneScale : 1;
  const minSceneX = (8 - originX) / safeScale;
  const maxSceneX = (viewportWidth - 8 - originX) / safeScale;
  const minSceneY = (8 - originY) / safeScale;
  const maxSceneY = (viewportHeight - 8 - originY) / safeScale;

  const folioLeftForSide = (side: BroochAnchorSide) =>
    side === "right"
      ? orbLeftPx + BROOCH_ORB_SIZE + BROOCH_FOLIO_GAP
      : orbLeftPx - BROOCH_FOLIO_GAP - BROOCH_FOLIO_WIDTH;

  const clampTop = (candidateTop: number) => {
    const maxTop = Math.max(minSceneY, maxSceneY - BROOCH_FOLIO_HEIGHT);
    return Math.min(Math.max(candidateTop, minSceneY), maxTop);
  };

  const defaultTop = clampTop(
    orbTopPx + BROOCH_FOLIO_HEIGHT > maxSceneY
      ? orbTopPx + BROOCH_ORB_SIZE + 16 - BROOCH_FOLIO_HEIGHT
      : orbTopPx - 24,
  );
  const chatPadded: RectBox | null = chatPanelSceneRect
    ? {
        left: chatPanelSceneRect.left - BROOCH_CHAT_CLEARANCE,
        top: chatPanelSceneRect.top - BROOCH_CHAT_CLEARANCE,
        width: chatPanelSceneRect.width + BROOCH_CHAT_CLEARANCE * 2,
        height: chatPanelSceneRect.height + BROOCH_CHAT_CLEARANCE * 2,
      }
    : null;

  const altSide: BroochAnchorSide = preferredSide === "left" ? "right" : "left";
  const liftAboveChatTop = chatPanelSceneRect
    ? clampTop(chatPanelSceneRect.top - BROOCH_CHAT_CLEARANCE - BROOCH_FOLIO_HEIGHT)
    : defaultTop;

  const candidates: Array<{ side: BroochAnchorSide; top: number; order: number }> = [
    { side: preferredSide, top: defaultTop, order: 0 },
  ];
  if (chatPadded) {
    candidates.push({ side: preferredSide, top: liftAboveChatTop, order: 1 });
  }
  candidates.push({ side: altSide, top: defaultTop, order: 2 });
  if (chatPadded) {
    candidates.push({ side: altSide, top: liftAboveChatTop, order: 3 });
  }

  let best = {
    side: preferredSide,
    top: defaultTop,
    score: Number.POSITIVE_INFINITY,
  };

  for (const c of candidates) {
    const left = folioLeftForSide(c.side);
    const box: RectBox = { left, top: c.top, width: BROOCH_FOLIO_WIDTH, height: BROOCH_FOLIO_HEIGHT };
    const horizOverflow =
      Math.max(0, minSceneX - left) + Math.max(0, left + BROOCH_FOLIO_WIDTH - maxSceneX);
    const vertOverflow =
      Math.max(0, minSceneY - c.top) + Math.max(0, c.top + BROOCH_FOLIO_HEIGHT - maxSceneY);
    const chatOverlap = chatPadded ? rectsOverlapArea(box, chatPadded) : 0;
    const score =
      (chatOverlap > 0 ? 1_000_000 + chatOverlap : 0)
      + (horizOverflow + vertOverflow) * 200
      + c.order * 10;
    if (score < best.score) {
      best = { side: c.side, top: c.top, score };
    }
  }

  const menuTopOffsetPx = best.top - orbTopPx;
  const menuAlign: BroochMenuAlign =
    menuTopOffsetPx < -80 ? "bottom" : "top";
  return { side: best.side, menuAlign, menuTopOffsetPx };
};

const MIN_LAYOUT_SCALE = 0.25;
const MAX_LAYOUT_SCALE = 3;

const clampLayoutScale = (scale: number) =>
  Number.isFinite(scale) ? Math.min(MAX_LAYOUT_SCALE, Math.max(MIN_LAYOUT_SCALE, scale)) : 1;

const normalizeLayoutScale = (scale: number | undefined) =>
  scale === undefined ? 1 : clampLayoutScale(scale);

const normalizeLayoutOffset = (offset: LayoutOffset): LayoutOffset => {
  const scale = normalizeLayoutScale(offset.scale);
  return scale === 1
    ? { x: offset.x, y: offset.y }
    : { x: offset.x, y: offset.y, scale };
};

const isOffsetFinite = (offset: unknown): offset is LayoutOffset => {
  if (!offset || typeof offset !== "object") return false;
  const value = offset as LayoutOffset;
  return (
    Number.isFinite(value.x) &&
    Number.isFinite(value.y) &&
    (value.scale === undefined || Number.isFinite(value.scale))
  );
};

const sanitizeLayoutOffsets = (offsets: LayoutOffsets): LayoutOffsets => {
  if (!offsets || typeof offsets !== "object" || Array.isArray(offsets)) return {};
  return Object.fromEntries(Object.entries(offsets)
    .filter((entry): entry is [string, LayoutOffset] => isOffsetFinite(entry[1]))
    .map(([id, offset]) => [id, normalizeLayoutOffset(offset)]));
};

const saveLayoutOffsets = (offsets: LayoutOffsets) => {
  try {
    if (Object.keys(offsets).length === 0) {
      localStorage.removeItem("elaina_layout_offsets");
    } else {
      localStorage.setItem("elaina_layout_offsets", JSON.stringify(offsets));
    }
  } catch (error) {
    console.warn("Unable to remember companion layout:", error);
  }
};

const LAYOUT_SCHEMA_VERSION = "2";

// Zoom is scene state. Legacy mascot zoom also translated its wrapper; undo that
// translation once when moving to a shared scene transform.
const loadSceneLayout = () => {
  // One-time schema v2 migration: clear stale pre-Part-B offsets/position/viewport once
  // so legacy mismatched offsets (e.g. SpeechBubble pushed over Elaina) reset cleanly.
  try {
    if (localStorage.getItem("elaina_layout_schema_version") !== LAYOUT_SCHEMA_VERSION) {
      localStorage.removeItem("elaina_layout_offsets");
      localStorage.removeItem("elaina_companion_position");
      localStorage.removeItem("elaina_layout_viewport");
      localStorage.setItem("elaina_layout_schema_version", LAYOUT_SCHEMA_VERSION);
    }
  } catch { /* ignore storage errors */ }

  const currentHeight = Math.max(window.innerHeight || 0, 1);
  let badgesAnchorHeight = currentHeight;
  try {
    const savedViewport = JSON.parse(localStorage.getItem("elaina_layout_viewport") ?? "null");
    const anchorHeight = [savedViewport?.badgesAnchorHeight, savedViewport?.height]
      .find(height => Number.isFinite(height) && height > 0);
    badgesAnchorHeight = anchorHeight ?? currentHeight;
  } catch { /* Invalid viewport metadata must not discard independently saved offsets. */ }
  try {
    const offsets = sanitizeLayoutOffsets(JSON.parse(localStorage.getItem("elaina_layout_offsets") ?? "{}"));
    const savedZoom = JSON.parse(localStorage.getItem("elaina_companion_zoom") ?? "null");
    const hasSceneZoom = typeof savedZoom === "number" && Number.isFinite(savedZoom);
    const legacyScale = normalizeLayoutScale(offsets.mascot?.scale);
    if (offsets.mascot) {
      const { x, y } = offsets.mascot;
      offsets.mascot = {
        x: x + (hasSceneZoom ? 0 : 330 * (legacyScale - 1) / 2),
        y: y + (hasSceneZoom ? 0 : 500 * (legacyScale - 1)),
      };
    }
    const savedPosition = JSON.parse(localStorage.getItem("elaina_companion_position") ?? "null");
    const position = isOffsetFinite(savedPosition) ? { x: savedPosition.x, y: savedPosition.y } : { x: 0, y: 0 };
    return { offsets, zoom: hasSceneZoom ? clampLayoutScale(savedZoom) : legacyScale, position, badgesAnchorHeight };
  } catch {
    return { offsets: {} as LayoutOffsets, zoom: 1, position: { x: 0, y: 0 }, badgesAnchorHeight };
  }
};

const ZOOM_CONTROL_IDLE_MS = 2000;

interface DraggableWrapperProps {
  id: string;
  baseRect: LayoutRect;
  isEditable: boolean;
  offset: LayoutOffset;
  onOffsetChange: (id: string, offset: LayoutOffset) => void;
  coordinateScale: number;
  children: React.ReactNode;
  className?: string;
  label: string;
  activeInteraction?: boolean;
  interactionQuery?: string;
}

function DraggableWrapper({
  id,
  baseRect,
  isEditable,
  offset,
  onOffsetChange,
  coordinateScale,
  children,
  className = "",
  label,
  activeInteraction = false,
  interactionQuery,
}: DraggableWrapperProps) {
  const wrapperRef = useRef<HTMLDivElement | null>(null);
  const {
    handlePointerDown,
    handlePointerMove,
    handlePointerUp,
    handlePointerCancel,
    handleLostPointerCapture,
  } = useDirectGpuDrag({
    elementRef: wrapperRef,
    enabled: isEditable,
    offsetX: offset.x,
    offsetY: offset.y,
    coordinateScale,
    onCommit: (nextX, nextY) => {
      onOffsetChange(id, { ...offset, x: nextX, y: nextY });
    },
  });

  const currentScale = normalizeLayoutScale(offset.scale);
  const [targetRect, setTargetRect] = useState<LayoutRect | null>(null);

  useLayoutEffect(() => {
    if (!isEditable || !interactionQuery) {
      setTargetRect(null);
      return;
    }
    const wrapper = wrapperRef.current;
    const target = wrapper?.querySelector<HTMLElement>(interactionQuery);
    if (!wrapper || !target) {
      setTargetRect(null);
      return;
    }
    const updateTargetRect = () => {
      const wRect = wrapper.getBoundingClientRect();
      const tRect = target.getBoundingClientRect();
      const scaleX = wrapper.offsetWidth > 0 && wRect.width > 0 ? wRect.width / wrapper.offsetWidth : coordinateScale || 1;
      const scaleY = wrapper.offsetHeight > 0 && wRect.height > 0 ? wRect.height / wrapper.offsetHeight : coordinateScale || 1;
      setTargetRect({
        left: (tRect.left - wRect.left) / scaleX,
        top: (tRect.top - wRect.top) / scaleY,
        width: tRect.width / scaleX,
        height: tRect.height / scaleY,
      });
    };
    updateTargetRect();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(updateTargetRect);
    observer.observe(wrapper);
    observer.observe(target);
    return () => observer.disconnect();
  }, [isEditable, interactionQuery, coordinateScale]);

  const overlayShape =
    id === "badges" || id === "controlBar"
      ? "rounded-full"
      : id === "userBubble"
        ? "rounded-[16px]"
        : "rounded-[18px]";
  const isCenteredLabel = id === "controlBar";

  return (
    <InteractiveSurface
      regionId={`draggable_wrapper_${id}`}
      elementRef={wrapperRef}
      active={isEditable || activeInteraction}
      regionSelector={isEditable ? (interactionQuery ? ":scope > .border-dashed" : undefined) : interactionQuery}
      style={{
        left: `${Math.round(baseRect.left + offset.x)}px`,
        top: `${Math.round(baseRect.top + offset.y)}px`,
        width: `${Math.round(baseRect.width * currentScale)}px`,
        ...(id === "mascot" ? { height: `${Math.round(baseRect.height * currentScale)}px` } : {}),
      }}
      className={`absolute ${className}`}
    >
      {isEditable && (
        <div
          data-no-drag
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerCancel}
          onLostPointerCapture={handleLostPointerCapture}
          style={targetRect ? {
            left: `${targetRect.left}px`,
            top: `${targetRect.top}px`,
            width: `${targetRect.width}px`,
            height: `${targetRect.height}px`,
          } : undefined}
          className={`absolute ${targetRect ? "" : "inset-0 "}border-[1.5px] border-dashed border-[#DFC086]/82 bg-[#DFC086]/[0.05] ${overlayShape} cursor-move z-[999] pointer-events-auto shadow-[0_0_16px_rgba(196,162,101,0.22)] transition-colors hover:bg-[#DFC086]/[0.10]`}
        >
          <span
            style={{ fontFamily: "var(--font-display)" }}
            className={`pointer-events-none absolute -top-3 ${isCenteredLabel ? "left-1/2 -translate-x-1/2" : "left-3"} whitespace-nowrap rounded-full border border-[#DFC086]/65 bg-[#1D1826]/96 px-2.5 py-0.5 text-[10px] font-medium tracking-[0.08em] text-[#F2D9A2] shadow-[0_4px_12px_rgba(8,6,14,0.52)] select-none`}
          >
            ✦ {label} · 拖动
          </span>
        </div>
      )}
      {children}
    </InteractiveSurface>
  );
}

export default function CompanionStage(props: CompanionStageProps) {
  const [handbookOpen, setHandbookOpen] = useState(false);
  const [handbookRequest, setHandbookRequest] = useState<{ page?: string; journeyId?: string; seq: number } | undefined>();
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    const navigate = (request: { page?: string; journeyId?: string }) => {
      if (disposed) return;
      setHandbookRequest(previous => ({ ...request, seq: (previous?.seq ?? 0) + 1 }));
      setHandbookOpen(true);
    };
    const unsubscribe = onHandbookRequest(navigate);
    void listenForMainHandbookRequests(navigate).then(cleanup => {
      if (disposed) cleanup(); else unlisten = cleanup;
    }).catch(error => console.warn("Handbook navigation listener unavailable:", error));
    return () => { disposed = true; unsubscribe(); unlisten?.(); };
  }, []);
  const {
    actions,
    model,
    refs,
  } = props;
  const {
    isDesktop,
    buildMark,
    bubbleActionText,
    bubbleText,
    bubbleSubtitleText,
    bubbleVisible,
    cameraOpen,
    submissionLocked,
    inputText,
    intimacy,
    isControlsVisible,
    keyboardOpen,
    currentSkinPath,
    skinRenderRevision,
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
    activeCapabilityBubbles,
    ambientPosture = "idle_calm",
    microThought = null,
    closeEyes = false,
    theaterOpen = false,
    isWindowReady = true,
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
    onMascotDialogue,
    onMascotHoverChange,
    onMascotPartClick,
    onPromptChange,
    onRecallInput,
    onSendPrompt,
    onToggleCamera,
    onToggleCloseEyes,
    onToggleTheater,
    onToggleKeyboard,
    onToggleMic,
    onToggleSettings,
    onToggleVoice,
    onControlBarHoverChange,
    onQuit,
    onSelectTtsProvider,
  } = actions;

  const [isLayoutEditable, setIsLayoutEditable] = useState(false);
  const [broochOpen, setBroochOpen] = useState(false);
  const [pinnedBrooch, setPinnedBrooch] = useState<{
    leftPx: number;
    topPx: number;
    side: BroochAnchorSide;
    menuAlign: BroochMenuAlign;
    menuTopOffsetPx: number;
  } | null>(null);
  const broochRef = useRef<HTMLDivElement | null>(null);
  const initialMascotSkinRef = useRef<string | null>(null);
  if (currentSkinPath && initialMascotSkinRef.current === null) {
    initialMascotSkinRef.current = currentSkinPath;
  }
  const effectiveMascotSkin = currentSkinPath || initialMascotSkinRef.current || "__initial__";
  const mascotMountKey =
    effectiveMascotSkin === (initialMascotSkinRef.current ?? "__initial__")
      ? `initial:${skinRenderRevision}`
      : `${effectiveMascotSkin}:${skinRenderRevision}`;

  useEffect(() => {
    if (!isControlsVisible || isLayoutEditable) {
      setBroochOpen(false);
      setPinnedBrooch(null);
    }
  }, [isControlsVisible, isLayoutEditable]);

  useEffect(() => {
    if (!broochOpen) {
      setPinnedBrooch(null);
    }
  }, [broochOpen]);

  useEffect(() => {
    if (!broochOpen) return;
    const handleOutside = (event: MouseEvent) => {
      const target = event.target as Node | null;
      if (!target) return;
      if (broochRef.current?.contains(target)) return;
      if (headerBadgesRef?.current?.contains(target)) return;
      if (controlBarRef?.current?.contains(target)) return;
      setBroochOpen(false);
    };
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setBroochOpen(false);
      }
    };
    document.addEventListener("mousedown", handleOutside);
    window.addEventListener("keydown", handleKey);
    return () => {
      document.removeEventListener("mousedown", handleOutside);
      window.removeEventListener("keydown", handleKey);
    };
  }, [broochOpen, headerBadgesRef, controlBarRef]);
  const [layoutPreparing, setLayoutPreparing] = useState(false);
  const layoutTransition = useRef(false);
  const [layoutNotice, setLayoutNotice] = useState("");
  const [sceneLayout, setSceneLayout] = useState(loadSceneLayout);
  const { offsets: layoutOffsets, zoom: sceneScale, position: scenePosition } = sceneLayout;
  const stageRef = useRef<HTMLDivElement | null>(null);
  const [zoomControlsVisible, setZoomControlsVisible] = useState(false);
  const zoomTimer = useRef<number | undefined>(undefined);
  const zoomPointerHeld = useRef(false);

  useEffect(() => {
    saveLayoutOffsets(layoutOffsets);
    try {
      localStorage.setItem("elaina_companion_zoom", JSON.stringify(sceneScale));
      localStorage.setItem("elaina_companion_position", JSON.stringify(scenePosition));
    } catch (error) {
      console.warn("Unable to remember companion zoom:", error);
    }
  }, [layoutOffsets, sceneScale, scenePosition]);

  const clearZoomTimer = useCallback(() => {
    window.clearTimeout(zoomTimer.current);
    zoomTimer.current = undefined;
  }, []);
  const showZoomControls = useCallback(() => {
    setZoomControlsVisible(true);
    clearZoomTimer();
    if (!zoomPointerHeld.current) {
      zoomTimer.current = window.setTimeout(() => setZoomControlsVisible(false), ZOOM_CONTROL_IDLE_MS);
    }
  }, [clearZoomTimer]);

  useEffect(() => {
    const release = () => {
      if (!zoomPointerHeld.current) return;
      zoomPointerHeld.current = false;
      showZoomControls();
    };
    window.addEventListener("pointerup", release, true);
    window.addEventListener("pointercancel", release, true);
    window.addEventListener("blur", release);
    return () => {
      window.removeEventListener("pointerup", release, true);
      window.removeEventListener("pointercancel", release, true);
      window.removeEventListener("blur", release);
      clearZoomTimer();
    };
  }, [clearZoomTimer, showZoomControls]);

  useEffect(() => {
    if (!isLayoutEditable || mascotOnlyCapture || companionCaptureSuppressed) {
      zoomPointerHeld.current = false;
      clearZoomTimer();
      setZoomControlsVisible(false);
    }
  }, [isLayoutEditable, mascotOnlyCapture, companionCaptureSuppressed, clearZoomTimer]);

  const [viewportSize, setViewportSize] = useState(() => ({
    width: Math.max(window.innerWidth || 0, 1),
    height: Math.max(window.innerHeight || 0, 1),
  }));
  const [monitorCount, setMonitorCount] = useState(1);
  const monitorMigrationBusyRef = useRef(false);
  const lastMonitorProbeMsRef = useRef(0);
  const lastMonitorMigrationMsRef = useRef(0);

  useEffect(() => {
    let disposed = false;
    const refreshMonitors = () => {
      void getMonitorCount().then((count) => {
        if (!disposed) setMonitorCount(count);
      });
    };
    refreshMonitors();
    window.addEventListener("elaina-desktop-geometry-settled", refreshMonitors);
    return () => {
      disposed = true;
      window.removeEventListener("elaina-desktop-geometry-settled", refreshMonitors);
    };
  }, []);

  const getChatPanelSceneRect = useCallback((): RectBox | null => {
    if (!keyboardOpen) return null;
    const originX = viewportSize.width * (1 - sceneScale) + scenePosition.x;
    const originY = viewportSize.height * (1 - sceneScale) + scenePosition.y;
    const safeScale = sceneScale > 0.05 ? sceneScale : 1;
    const el = chatPanelRef.current;
    if (el) {
      const domRect = el.getBoundingClientRect();
      if (domRect.width > 16 && domRect.height > 16) {
        return {
          left: (domRect.left - originX) / safeScale,
          top: (domRect.top - originY) / safeScale,
          width: domRect.width / safeScale,
          height: domRect.height / safeScale,
        };
      }
    }
    const base = DEFAULT_LAYOUT_RECTS.chatPanel(
      viewportSize.width,
      viewportSize.height,
      sceneLayout.badgesAnchorHeight,
    );
    const off = layoutOffsets.chatPanel ?? { x: 0, y: 0 };
    const ownScale = normalizeLayoutScale(off.scale);
    return {
      left: base.left + off.x,
      top: base.top + off.y,
      width: base.width * ownScale,
      height: base.height * ownScale,
    };
  }, [
    chatPanelRef,
    keyboardOpen,
    layoutOffsets.chatPanel,
    sceneLayout.badgesAnchorHeight,
    scenePosition.x,
    scenePosition.y,
    sceneScale,
    viewportSize.height,
    viewportSize.width,
  ]);

  const resolvePinnedBrooch = useCallback(
    (clientX: number, clientY: number) => {
      const originX = viewportSize.width * (1 - sceneScale) + scenePosition.x;
      const originY = viewportSize.height * (1 - sceneScale) + scenePosition.y;

      const folioW = 242 * sceneScale;
      const leftSpace = clientX;
      const rightSpace = viewportSize.width - clientX;
      const preferredSide: BroochAnchorSide =
        leftSpace >= folioW + 28
          ? "left"
          : rightSpace >= folioW + 28
            ? "right"
            : rightSpace > leftSpace
              ? "right"
              : "left";

      const minScreenX = 16;
      const maxScreenX = Math.max(16, viewportSize.width - 58);
      const clampedScreenX = Math.min(Math.max(clientX - 22, minScreenX), maxScreenX);
      const clampedScreenY = Math.min(Math.max(clientY - 22, 56), Math.max(56, viewportSize.height - 64));

      const leftPx = (clampedScreenX - originX) / sceneScale;
      const topPx = (clampedScreenY - originY) / sceneScale;
      const placed = resolveFolioPlacement({
        orbLeftPx: leftPx,
        orbTopPx: topPx,
        preferredSide,
        originX,
        originY,
        sceneScale,
        viewportWidth: viewportSize.width,
        viewportHeight: viewportSize.height,
        chatPanelSceneRect: getChatPanelSceneRect(),
      });

      return {
        leftPx,
        topPx,
        side: placed.side,
        menuAlign: placed.menuAlign,
        menuTopOffsetPx: placed.menuTopOffsetPx,
      };
    },
    [getChatPanelSceneRect, scenePosition.x, scenePosition.y, sceneScale, viewportSize.height, viewportSize.width],
  );

  const layoutLocked = theaterOpen || showSettings || !isWindowReady || desktopGeometryChanging();
  const layoutLockedRef = useRef(layoutLocked);
  layoutLockedRef.current = layoutLocked;

  useEffect(() => {
    const handleResize = () => {
      if (layoutLockedRef.current || desktopGeometryChanging()) return;
      setViewportSize({
        width: Math.max(window.innerWidth || 0, 1),
        height: Math.max(window.innerHeight || 0, 1),
      });
    };

    window.addEventListener("resize", handleResize);
    window.addEventListener("elaina-desktop-geometry-settled", handleResize);
    return () => {
      window.removeEventListener("resize", handleResize);
      window.removeEventListener("elaina-desktop-geometry-settled", handleResize);
    };
  }, []);

  const baseRects = useMemo(() => {
    const rects: Record<string, LayoutRect> = {};
    Object.entries(DEFAULT_LAYOUT_RECTS).forEach(([id, getRect]) => {
      rects[id] = getRect(viewportSize.width, viewportSize.height, sceneLayout.badgesAnchorHeight);
    });
    return rects;
  }, [viewportSize.height, viewportSize.width, sceneLayout.badgesAnchorHeight]);

  useEffect(() => {
    if (layoutLocked) return;
    try {
      localStorage.setItem("elaina_layout_viewport", JSON.stringify({
        ...viewportSize, badgesAnchorHeight: sceneLayout.badgesAnchorHeight,
      }));
    } catch { /* Optional preference. */ }
  }, [layoutLocked, viewportSize, sceneLayout.badgesAnchorHeight]);

  const visibleOffsets = layoutOffsets;
  const clampPosition = (position: number, available: number, extent: number) => {
    const end = Math.max(8, available - extent - 8);
    return Math.min(Math.max(position, 8), end);
  };

  // Recover any off-screen or edge-clipped scene as a single group by shifting ONLY
  // `scenePosition` back into the nearest visible monitor rect — NEVER mutating saved
  // per-widget `offsets`. Require at least 72% horizontal / 65% vertical overlap (not 48px
  // of transparent box padding!) so the opaque clickable silhouette NEVER hangs outside
  // the Tauri WebView HWND onto an adjacent monitor as an unclickable D3D11 ghost.
  useEffect(() => {
    if (isLayoutEditable || layoutPreparing || layoutLocked || desktopGeometryChanging()) return;
    const rescueIfClipped = () => {
      if (layoutLockedRef.current || desktopGeometryChanging()) return;
      setSceneLayout(prev => {
        const areas = layoutVisibleAreas(viewportSize.width, viewportSize.height);
        if (!areas.length) return prev;
        const mascotRect = baseRects.mascot;
        const mascotOffset = prev.offsets.mascot ?? { x: 0, y: 0 };
        const mascotScale = normalizeLayoutScale(mascotOffset.scale);
        const mw = mascotRect.width * mascotScale * prev.zoom;
        const mh = mascotRect.height * mascotScale * prev.zoom;
        const mx = viewportSize.width * (1 - prev.zoom) + prev.position.x + (mascotRect.left + mascotOffset.x) * prev.zoom;
        const my = viewportSize.height * (1 - prev.zoom) + prev.position.y + (mascotRect.top + mascotOffset.y) * prev.zoom;
        const mascotCoreInteractiveInAnyArea = areas.some(area => {
          const minVisibleX = Math.min(mw * 0.72, area.width);
          const minVisibleY = Math.min(mh * 0.65, area.height);
          const overlapX = Math.min(mx + mw, area.x + area.width) - Math.max(mx, area.x);
          const overlapY = Math.min(my + mh, area.y + area.height) - Math.max(my, area.y);
          return overlapX >= minVisibleX && overlapY >= minVisibleY;
        });
        if (mascotCoreInteractiveInAnyArea) return prev;

        const target = areas
          .map(area => ({
            x: area.x + clampPosition(mx - area.x, area.width, mw),
            y: area.y + clampPosition(my - area.y, area.height, mh),
          }))
          .sort((a, b) => Math.hypot(a.x - mx, a.y - my) - Math.hypot(b.x - mx, b.y - my))[0];
        const dx = target.x - mx;
        const dy = target.y - my;
        if (Math.abs(dx) < 0.5 && Math.abs(dy) < 0.5) return prev;
        return {
          ...prev,
          position: { x: prev.position.x + dx, y: prev.position.y + dy },
        };
      });
    };
    const raf = window.requestAnimationFrame(rescueIfClipped);
    const timer = window.setTimeout(rescueIfClipped, 220);
    return () => {
      window.cancelAnimationFrame(raf);
      window.clearTimeout(timer);
    };
  }, [viewportSize.width, viewportSize.height, sceneLayout.badgesAnchorHeight, isLayoutEditable, layoutPreparing, layoutLocked, baseRects.mascot]);

  const handleOffsetChange = (id: string, offset: LayoutOffset) => {
    setSceneLayout(prev => ({
      ...prev,
      offsets: { ...prev.offsets, [id]: normalizeLayoutOffset({ ...prev.offsets[id], ...offset }) },
    }));
  };

  const moveScene = (dx: number, dy: number) => {
    setSceneLayout(prev => {
      const mascot = baseRects.mascot;
      const offset = prev.offsets.mascot ?? { x: 0, y: 0 };
      const mw = mascot.width * normalizeLayoutScale(offset.scale) * prev.zoom;
      const mh = mascot.height * normalizeLayoutScale(offset.scale) * prev.zoom;
      const x = viewportSize.width * (1 - prev.zoom) + prev.position.x + (mascot.left + offset.x) * prev.zoom;
      const y = viewportSize.height * (1 - prev.zoom) + prev.position.y + (mascot.top + offset.y) * prev.zoom;
      const areas = layoutVisibleAreas(viewportSize.width, viewportSize.height);
      const minX = areas.length ? Math.min(...areas.map(a => a.x)) : 0;
      const minY = areas.length ? Math.min(...areas.map(a => a.y)) : 0;
      const maxX = areas.length ? Math.max(...areas.map(a => a.x + a.width)) : viewportSize.width;
      const maxY = areas.length ? Math.max(...areas.map(a => a.y + a.height)) : viewportSize.height;
      // Keep the entire opaque clickable silhouette inside the Tauri WebView HWND:
      // allow only outer transparent hair/skirt padding (~16% W / 10% H, capped at 48/44px)
      // to touch the monitor edge, preventing the unclipped D3D11 stage from protruding
      // onto an adjacent monitor outside WebView hit-test bounds.
      const edgeMarginX = Math.min(mw * 0.16, 48);
      const edgeMarginY = Math.min(mh * 0.10, 44);
      const clampMinX = minX - edgeMarginX;
      const clampMaxX = Math.max(clampMinX, maxX - mw + edgeMarginX);
      const clampMinY = minY - edgeMarginY;
      const clampMaxY = Math.max(clampMinY, maxY - mh + edgeMarginY);
      const nextX = Math.min(clampMaxX, Math.max(clampMinX, x + dx));
      const nextY = Math.min(clampMaxY, Math.max(clampMinY, y + dy));
      return { ...prev, position: { x: prev.position.x + nextX - x, y: prev.position.y + nextY - y } };
    });
  };

  const applyMonitorArrivalPosition = useCallback(
    (
      nextWidth: number,
      nextHeight: number,
      desiredCenterCssX: number,
      desiredCenterCssY: number,
    ) => {
      setViewportSize({ width: nextWidth, height: nextHeight });
      setSceneLayout((prev) => {
        const nextMascotBase = mascotBaseRect(nextWidth, nextHeight);
        const offset = prev.offsets.mascot ?? { x: 0, y: 0 };
        const mascotScale = normalizeLayoutScale(offset.scale);
        const mw = nextMascotBase.width * mascotScale * prev.zoom;
        const mh = nextMascotBase.height * mascotScale * prev.zoom;
        const edgeMarginX = Math.min(mw * 0.16, 48);
        const edgeMarginY = Math.min(mh * 0.10, 44);
        const clampMinX = -edgeMarginX;
        const clampMaxX = Math.max(clampMinX, nextWidth - mw + edgeMarginX);
        const clampMinY = -edgeMarginY;
        const clampMaxY = Math.max(clampMinY, nextHeight - mh + edgeMarginY);
        const targetX = Math.min(clampMaxX, Math.max(clampMinX, desiredCenterCssX - mw * 0.5));
        const targetY = Math.min(clampMaxY, Math.max(clampMinY, desiredCenterCssY - mh * 0.42));
        const nextPosX =
          targetX - nextWidth * (1 - prev.zoom) - (nextMascotBase.left + offset.x) * prev.zoom;
        const nextPosY =
          targetY - nextHeight * (1 - prev.zoom) - (nextMascotBase.top + offset.y) * prev.zoom;
        return {
          ...prev,
          position: { x: nextPosX, y: nextPosY },
        };
      });
    },
    [],
  );

  const handleDragPointerMove = useCallback(
    (info: {
      clientX: number;
      clientY: number;
      screenX: number;
      screenY: number;
      releaseDrag: () => void;
    }) => {
      if (
        !isDesktop
        || isLayoutEditable
        || mascotOnlyCapture
        || layoutLockedRef.current
        || desktopGeometryChanging()
        || monitorMigrationBusyRef.current
      ) {
        return;
      }
      const edgeThreshold = 32;
      const outsideEdge =
        info.clientX < -edgeThreshold
        || info.clientX > viewportSize.width + edgeThreshold
        || info.clientY < -edgeThreshold
        || info.clientY > viewportSize.height + edgeThreshold;
      if (!outsideEdge) return;

      const now = Date.now();
      if (now - lastMonitorMigrationMsRef.current < 700) return;
      if (now - lastMonitorProbeMsRef.current < 80) return;
      lastMonitorProbeMsRef.current = now;
      monitorMigrationBusyRef.current = true;

      void (async () => {
        try {
          const [px, py] = await commandBus.getPointerPosition();
          const adjacent = await findAdjacentMonitorForCursor(px, py, 24);
          if (!adjacent) return;
          info.releaseDrag();
          const result = await migrateCompanionToMonitor({
            screenX: px,
            screenY: py,
            maximize: true,
          });
          lastMonitorMigrationMsRef.current = Date.now();
          setMonitorCount(result.monitorCount);
          const cursorCssX = (px - result.monitor.work_x) / result.dpr;
          const cursorCssY = (py - result.monitor.work_y) / result.dpr;
          applyMonitorArrivalPosition(
            result.cssWidth,
            result.cssHeight,
            cursorCssX,
            cursorCssY,
          );
        } catch (error) {
          console.warn("Unable to migrate companion across monitors:", error);
        } finally {
          monitorMigrationBusyRef.current = false;
        }
      })();
    },
    [
      applyMonitorArrivalPosition,
      isDesktop,
      isLayoutEditable,
      mascotOnlyCapture,
      viewportSize.height,
      viewportSize.width,
    ],
  );

  const handleSwitchMonitor = useCallback(async () => {
    if (monitorMigrationBusyRef.current || desktopGeometryChanging()) return;
    monitorMigrationBusyRef.current = true;
    try {
      const oldW = Math.max(viewportSize.width, 1);
      const oldH = Math.max(viewportSize.height, 1);
      const mascot = baseRects.mascot;
      const offset = sceneLayout.offsets.mascot ?? { x: 0, y: 0 };
      const mascotScale = normalizeLayoutScale(offset.scale);
      const mw = mascot.width * mascotScale * sceneLayout.zoom;
      const mh = mascot.height * mascotScale * sceneLayout.zoom;
      const curX = oldW * (1 - sceneLayout.zoom) + sceneLayout.position.x + (mascot.left + offset.x) * sceneLayout.zoom;
      const curY = oldH * (1 - sceneLayout.zoom) + sceneLayout.position.y + (mascot.top + offset.y) * sceneLayout.zoom;
      const relX = Math.min(0.92, Math.max(0.08, (curX + mw * 0.5) / oldW));
      const relY = Math.min(0.92, Math.max(0.08, (curY + mh * 0.42) / oldH));

      const result = await switchToNextMonitor();
      lastMonitorMigrationMsRef.current = Date.now();
      setMonitorCount(result.monitorCount);
      applyMonitorArrivalPosition(
        result.cssWidth,
        result.cssHeight,
        relX * result.cssWidth,
        relY * result.cssHeight,
      );
    } catch (error) {
      setLayoutNotice(`无法切换屏幕：${String(error)}`);
    } finally {
      monitorMigrationBusyRef.current = false;
    }
  }, [
    applyMonitorArrivalPosition,
    baseRects.mascot,
    sceneLayout.offsets.mascot,
    sceneLayout.position.x,
    sceneLayout.position.y,
    sceneLayout.zoom,
    viewportSize.height,
    viewportSize.width,
  ]);
  const enterLayout = async () => {
    if (layoutTransition.current || desktopGeometryChanging()) return;
    layoutTransition.current = true;
    setLayoutPreparing(true);
    let delayed = false;
    const deadline = window.setTimeout(() => {
      delayed = true;
      setLayoutPreparing(false);
      setLayoutNotice("桌面范围调整仍在等待系统响应，当前操作尚未完成。");
    }, 8000);
    setLayoutNotice("");
    try {
      const { before, after } = await expandToDesktop();
      setSceneLayout(prev => ({ ...prev, ...rebaseDesktopScene(before, after, prev.position, prev.zoom) }));
      setViewportSize({ width: after.width, height: after.height });
      if (!delayed) { setIsLayoutEditable(true); showZoomControls(); }
      else setLayoutNotice("桌面范围已调整完成，可以再次进入布局模式。");
    } catch (error) {
      setLayoutNotice(`无法扩展到整个桌面：${String(error)}`);
    } finally { window.clearTimeout(deadline); layoutTransition.current = false; setLayoutPreparing(false); }
  };
  useEffect(() => {
    if (!isLayoutEditable) return;
    const exitLayout = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopImmediatePropagation();
      setIsLayoutEditable(false);
    };
    window.addEventListener("keydown", exitLayout, true);
    return () => window.removeEventListener("keydown", exitLayout, true);
  }, [isLayoutEditable]);

  const withSceneScale = (layout: typeof sceneLayout, scale: number) => {
    const zoom = clampLayoutScale(scale);
    const rect = baseRects.mascot;
    const offset = layout.offsets.mascot ?? { x: 0, y: 0 };
    // Keep the character's feet fixed even after expanding to multiple monitors.
    const anchorX = rect.left + offset.x + rect.width / 2;
    const anchorY = rect.top + offset.y + rect.height;
    return { ...layout, zoom, position: {
      x: layout.position.x + (viewportSize.width - anchorX) * (zoom - layout.zoom),
      y: layout.position.y + (viewportSize.height - anchorY) * (zoom - layout.zoom),
    } };
  };
  const handleScaleChange = (scale: number) => {
    if (!isLayoutEditable) return;
    setSceneLayout(prev => withSceneScale(prev, scale));
    showZoomControls();
  };

  const handleResetLayout = () => {
    if (!isLayoutEditable) return;
    setSceneLayout({ offsets: {}, zoom: 1, position: { x: 0, y: 0 }, badgesAnchorHeight: viewportSize.height });
  };

  const controlArea = layoutVisibleAreas(viewportSize.width, viewportSize.height)
    .reduce((right, area) => area.x + area.width > right.x + right.width ? area : right);

  const getCameraRegions = useCallback(() => {
    if (!cameraPreviewRef.current) return [];
    const rect = cameraPreviewRef.current.getBoundingClientRect();
    return [{
      id: "camera_preview",
      bounds: { x: rect.left, y: rect.top, width: rect.width, height: rect.height },
      behavior: "interactive" as const
    }];
  }, []);
  useRegisterHitRegion("camera_preview", cameraOpen, getCameraRegions);

  const draggableProps = (id: string, label: string) => ({
    id,
    label,
    baseRect: baseRects[id],
    offset: visibleOffsets[id] || { x: 0, y: 0 },
    isEditable: isLayoutEditable,
    onOffsetChange: handleOffsetChange,
    coordinateScale: sceneScale,
    className: "z-50",
  });

  const chromeExpanded = broochOpen || isLayoutEditable;

  const mascotSceneLeft = baseRects.mascot.left + (visibleOffsets.mascot?.x ?? 0);
  const mascotSceneTop = baseRects.mascot.top + (visibleOffsets.mascot?.y ?? 0);
  const mascotSceneWidth = baseRects.mascot.width * (visibleOffsets.mascot?.scale ?? 1);
  const mascotSceneHeight = baseRects.mascot.height * (visibleOffsets.mascot?.scale ?? 1);
  const broochOffset = visibleOffsets.brooch ?? { x: 0, y: 0 };

  const defaultBroochAnchor = useMemo(() => {
    const originX = viewportSize.width * (1 - sceneScale) + scenePosition.x;
    const originY = viewportSize.height * (1 - sceneScale) + scenePosition.y;
    const mascotScreenLeft = originX + mascotSceneLeft * sceneScale;
    const mascotScreenRight = originX + (mascotSceneLeft + mascotSceneWidth) * sceneScale;
    const folioNeeded = 250 * sceneScale;
    const hasCustomOffset = Math.abs(broochOffset.x) > 0.5 || Math.abs(broochOffset.y) > 0.5;

    const autoSide: BroochAnchorSide =
      mascotScreenLeft < folioNeeded && viewportSize.width - mascotScreenRight >= folioNeeded
        ? "right"
        : "left";
    // When custom-placed, always anchor `baseLeftPx` stably relative to `mascotSceneLeft` so
    // crossing a screen edge never flips `baseLeftPx` by ~234px; only auto-flip default resting side.
    const baseLeftPx = hasCustomOffset
      ? mascotSceneLeft + 26
      : autoSide === "left"
        ? mascotSceneLeft + 26
        : mascotSceneLeft + mascotSceneWidth - 70;
    const baseTopPx = mascotSceneTop + mascotSceneHeight * 0.24;
    const leftPx = baseLeftPx + broochOffset.x;
    const topPx = baseTopPx + broochOffset.y;

    const mascotCenterX = mascotSceneLeft + mascotSceneWidth * 0.5;
    const preferredSide: BroochAnchorSide = hasCustomOffset
      ? leftPx + 22 > mascotCenterX
        ? "right"
        : "left"
      : autoSide;

    const placed = resolveFolioPlacement({
      orbLeftPx: leftPx,
      orbTopPx: topPx,
      preferredSide,
      originX,
      originY,
      sceneScale,
      viewportWidth: viewportSize.width,
      viewportHeight: viewportSize.height,
      chatPanelSceneRect: getChatPanelSceneRect(),
    });
    return {
      leftPx,
      topPx,
      side: placed.side,
      menuAlign: placed.menuAlign,
      menuTopOffsetPx: placed.menuTopOffsetPx,
    };
  }, [
    broochOffset.x,
    broochOffset.y,
    broochOpen,
    getChatPanelSceneRect,
    mascotSceneHeight,
    mascotSceneLeft,
    mascotSceneTop,
    mascotSceneWidth,
    scenePosition.x,
    scenePosition.y,
    sceneScale,
    viewportSize.height,
    viewportSize.width,
  ]);

  const activeBroochAnchor = pinnedBrooch ?? defaultBroochAnchor;

  return (companionCaptureSuppressed || theaterOpen) ? null : (
    <InteractiveSurface
      regionId="companion_window"
      elementRef={stageRef}
      active={false}
      onMouseLeave={() => onControlBarHoverChange(false)}
      className="absolute inset-0"
    >
      {layoutNotice && <div role="status" className="absolute top-16 left-4 right-4 z-[10000] rounded-xl bg-slate-950/95 p-3 text-sm text-amber-200 pointer-events-none">{layoutNotice}</div>}
      {!mascotOnlyCapture && isLayoutEditable && zoomControlsVisible && (
        <InteractiveSurface regionId="companion_zoom_controls" data-no-drag data-companion-zoom-hud
          onPointerDownCapture={() => { zoomPointerHeld.current = true; clearZoomTimer(); }}
          onKeyDownCapture={showZoomControls}
          className={`absolute ${viewportSize.width < 760 ? "top-20" : keyboardOpen || isLayoutEditable ? "bottom-36" : "bottom-4"} left-4 z-[10000] flex items-center gap-2.5 rounded-full border border-[#C4A265]/48 bg-[linear-gradient(155deg,rgba(27,22,36,0.96),rgba(20,16,28,0.95))] px-3.5 py-2 text-xs text-[#F2D9A2] shadow-[inset_0_1px_0_rgba(223,192,134,0.2),0_10px_28px_rgba(8,6,14,0.52)] pointer-events-auto`}>
          <label htmlFor="mascot-size" style={{ fontFamily: "var(--font-display)" }} className="tracking-[0.08em]">整体大小</label>
          <input id="mascot-size" type="range" min="25" max="300" step="1"
            className="w-28 accent-[#DFC086]" aria-label="整体大小"
            value={Math.round(sceneScale * 100)}
            onChange={event => handleScaleChange(Number(event.target.value) / 100)} />
          <output htmlFor="mascot-size" className="w-10 text-right tabular-nums text-[#F6F1E7]">
            {Math.round(sceneScale * 100)}%
          </output>
          <button type="button" className="rounded-full border border-[#C4A265]/32 px-2 py-0.5 text-[11px] text-[#DDD6DF] hover:border-[#DFC086]/60 hover:bg-[#C4A265]/18 hover:text-[#F6F1E7] cursor-pointer"
            onClick={() => handleScaleChange(1)} title="恢复整体默认大小">重置</button>
        </InteractiveSurface>
      )}
      {isLayoutEditable && !mascotOnlyCapture && (
        <InteractiveSurface regionId="companion_layout_controls" data-no-drag style={{ top: controlArea.y + 16, right: Math.max(16, viewportSize.width - controlArea.x - controlArea.width + 16) }} className="fixed top-4 right-4 z-[10000] flex flex-wrap items-center gap-2 pointer-events-auto rounded-full border border-[#C4A265]/48 bg-[linear-gradient(155deg,rgba(27,22,36,0.96),rgba(20,16,28,0.95))] px-2 py-1.5 shadow-[inset_0_1px_0_rgba(223,192,134,0.2),0_12px_30px_rgba(8,6,14,0.52)]">
          <button
            onClick={handleResetLayout}
            style={{ fontFamily: "var(--font-display)" }}
            className="px-3.5 py-1.5 bg-[#261F31]/90 hover:bg-[#C4A265]/18 border border-[#C4A265]/34 hover:border-[#DFC086]/60 text-[#E6DFEE] hover:text-[#F6F1E7] text-xs tracking-[0.06em] rounded-full transition-all cursor-pointer active:scale-95"
          >
            重置默认布局
          </button>
          <button
            onClick={() => setIsLayoutEditable(false)}
            style={{ fontFamily: "var(--font-display)" }}
            className="px-3.5 py-1.5 bg-[linear-gradient(145deg,#4D5193_0%,#353166_100%)] hover:brightness-115 border border-[#DFC086]/58 text-[#FAF5EB] text-xs tracking-[0.08em] rounded-full shadow-[inset_0_1px_0_rgba(223,192,134,0.28),0_4px_14px_rgba(53,49,102,0.45)] transition-all flex items-center gap-1.5 cursor-pointer active:scale-95"
          >
            <span className="text-[#DFC086]" aria-hidden="true">✦</span>
            保存并锁定布局
          </button>
          {monitorCount > 1 && (
            <button
              type="button"
              onClick={() => void handleSwitchMonitor()}
              style={{ fontFamily: "var(--font-display)" }}
              title="将伊蕾娜移动到另一块显示器（也可直接拖过屏幕边缘自动切换）"
              className="px-3 py-1.5 bg-[#261F31]/90 hover:bg-[#C4A265]/18 border border-[#C4A265]/34 hover:border-[#DFC086]/60 text-[#E6DFEE] hover:text-[#F6F1E7] text-xs tracking-[0.06em] rounded-full transition-all cursor-pointer active:scale-95"
            >
              切换屏幕
            </button>
          )}
          <WindowControls onQuit={onQuit} />
        </InteractiveSurface>
      )}

      <div data-companion-scene data-companion-zoom={sceneScale}
        className="absolute pointer-events-none"
        style={Math.abs(sceneScale - 1) < 0.001
          ? {
              left: `${Math.round(scenePosition.x)}px`,
              top: `${Math.round(scenePosition.y)}px`,
              width: viewportSize.width,
              height: viewportSize.height,
            }
          : {
              left: 0,
              top: 0,
              width: viewportSize.width,
              height: viewportSize.height,
              transform: `translate(${Math.round(scenePosition.x)}px, ${Math.round(scenePosition.y)}px) scale(${sceneScale})`,
              transformOrigin: "right bottom",
            }}>
      {!mascotOnlyCapture && (
      <DraggableWrapper
        {...draggableProps("badges", "顶部徽章")}
        activeInteraction={broochOpen}
        interactionQuery=".pointer-events-auto"
      >
        <HeaderBadges
          panelRef={headerBadgesRef}
          isVisible={chromeExpanded}
          intimacy={intimacy}
          statusText={statusText}
          preparationSteps={preparationSteps}
          micActive={micActive}
          buildMark={buildMark}
          isLayoutEditable={isLayoutEditable}
          onToggleLayoutEditable={() => { if (isLayoutEditable) setIsLayoutEditable(false); else void enterLayout(); }}
          onResetLayout={handleResetLayout}
          onOpenHandbook={() => setHandbookOpen(true)}
          onHoverChange={onControlBarHoverChange}
          unreadJourneyCount={model.unreadJourneyCount}
        />
      </DraggableWrapper>
      )}

      {!mascotOnlyCapture && (
        <DraggableWrapper
          {...draggableProps("bubble", "魔女气泡")}
          activeInteraction={bubbleVisible && !broochOpen}
        >
          <SpeechBubble
            bubbleVisible={bubbleVisible || isLayoutEditable}
            yielded={broochOpen && !isLayoutEditable}
            bubbleText={bubbleText || (isLayoutEditable ? "这是一条魔女气泡示例，用于调整布局位置。" : "")}
            subtitleText={bubbleSubtitleText}
            actionText={bubbleActionText}
            onHide={actions.onHideBubble}
            onHoverChange={actions.onBubbleHoverChange}
            onStopAudio={actions.onStopAudio}
            hasActiveAudio={model.hasActiveAudio}
          />
        </DraggableWrapper>
      )}

      {!mascotOnlyCapture && (
      <DraggableWrapper
        {...draggableProps("userBubble", "用户气泡")}
        activeInteraction={userBubbleVisible}
      >
        <UserSpeechBubble 
          bubbleVisible={userBubbleVisible || isLayoutEditable}
          bubbleText={userBubbleText || (isLayoutEditable ? "这是一条用户气泡示例，用于调整布局位置。" : "")}
        />
      </DraggableWrapper>
      )}

      {!mascotOnlyCapture && systemNotice ? (
        <div className="absolute right-[20px] top-[74px] max-w-[400px] px-3.5 py-2 text-xs font-medium text-[#F5F0E8] bg-[rgba(29,25,34,0.94)] border border-[#C4A265]/46 rounded-xl shadow-[0_10px_24px_rgba(8,6,12,0.42)] z-50 pointer-events-none font-sans">
          {systemNotice}
        </div>
      ) : null}

      <DraggableWrapper
          {...draggableProps("mascot", "看板娘")}
          isEditable={false}
          className="z-10"
          activeInteraction={false}
        >
          <div
            className="relative w-full h-full"
            data-no-drag
            onContextMenu={(e) => {
              if (!isLayoutEditable && !mascotOnlyCapture) {
                e.preventDefault();
                onControlBarHoverChange(true);
                setPinnedBrooch(resolvePinnedBrooch(e.clientX, e.clientY));
                setBroochOpen(true);
              }
            }}
            title={isLayoutEditable ? "拖动人物调整位置，滚轮整体缩放" : "拖动人物移动，右键任意位置立即展开星辰胸针手帖"}
          >
            {!mascotOnlyCapture && (
              <MicroThoughtBubble
                text={microThought}
                closeEyes={closeEyes}
                suppressed={bubbleVisible}
              />
            )}
            <MascotCanvas
              key={mascotMountKey}
              mouthSignal={mouthSignal}
              speechText={bubbleVisible && !model.hasActiveAudio && !model.voiceEnabled ? bubbleText : ""}
              mood={mascotMood}
              motionGroup={motionGroup}
              ambientPosture={ambientPosture}
              cameraCue={model.cameraCue}
              renderScale={mascotRenderScale}
              displayScale={sceneScale}
              interactionEnabled={!mascotOnlyCapture}
              onDragBy={mascotOnlyCapture ? undefined : isLayoutEditable
                ? (dx, dy) => setSceneLayout(prev => ({ ...prev, offsets: { ...prev.offsets, mascot: {
                    x: (prev.offsets.mascot?.x ?? 0) + dx / prev.zoom,
                    y: (prev.offsets.mascot?.y ?? 0) + dy / prev.zoom,
                  } } }))
                : isDesktop ? moveScene : undefined}
              onDragPointerMove={mascotOnlyCapture || isLayoutEditable || !isDesktop ? undefined : handleDragPointerMove}
              onZoomBy={isLayoutEditable && !mascotOnlyCapture ? pixels => {
                const delta = Math.max(-120, Math.min(120, pixels));
                setSceneLayout(prev => withSceneScale(prev, prev.zoom * Math.exp(-delta * 0.002)));
                showZoomControls();
              } : undefined}
              onDialogueTrigger={isLayoutEditable ? undefined : onMascotDialogue}
              onHoverChange={onMascotHoverChange}
              onPartClick={isLayoutEditable ? undefined : onMascotPartClick}
            />
          </div>
      </DraggableWrapper>

      {!mascotOnlyCapture && (
        <StarBroochArc
          visible={isControlsVisible || isLayoutEditable}
          open={broochOpen && !isLayoutEditable}
          onOpenChange={setBroochOpen}
          containerRef={broochRef}
          anchorSide={activeBroochAnchor.side}
          anchorLeftPx={activeBroochAnchor.leftPx}
          anchorTopPx={activeBroochAnchor.topPx}
          menuVerticalAlign={activeBroochAnchor.menuAlign}
          menuTopOffsetPx={activeBroochAnchor.menuTopOffsetPx}
          isEditable={isLayoutEditable}
          broochOffsetX={broochOffset.x}
          broochOffsetY={broochOffset.y}
          coordinateScale={sceneScale}
          onBroochOffsetCommit={(nextX, nextY) => handleOffsetChange("brooch", { x: nextX, y: nextY })}
          micActive={micActive}
          keyboardOpen={keyboardOpen}
          voiceEnabled={voiceEnabled}
          closeEyes={closeEyes}
          theaterOpen={theaterOpen}
          mediaBusy={mediaBusy}
          onHoverChange={onControlBarHoverChange}
          onToggleMic={onToggleMic}
          onToggleKeyboard={onToggleKeyboard}
          onToggleVoice={onToggleVoice}
          onToggleCloseEyes={onToggleCloseEyes}
          onOpenHandbook={() => setHandbookOpen(true)}
          onToggleTheater={onToggleTheater}
          onDesktopVision={onDesktopVision}
          onToggleSettings={onToggleSettings}
          onQuit={onQuit}
        />
      )}

      {!mascotOnlyCapture && props.renderAside?.({
        left: baseRects.mascot.left + (visibleOffsets.mascot?.x ?? 0),
        top: baseRects.mascot.top + (visibleOffsets.mascot?.y ?? 0),
        width: baseRects.mascot.width * (visibleOffsets.mascot?.scale ?? 1),
        height: baseRects.mascot.height * (visibleOffsets.mascot?.scale ?? 1),
      }, viewportSize)}

      {!mascotOnlyCapture && (
        <CapabilityBubbleContainer
          activeCapabilities={activeCapabilityBubbles}
          mascotRect={baseRects.mascot}
          mascotOffset={visibleOffsets.mascot || { x: 0, y: 0 }}
          viewportSize={viewportSize}
        />
      )}

      {!mascotOnlyCapture && (
      <DraggableWrapper
        {...draggableProps("chatPanel", "输入框")}
        activeInteraction={keyboardOpen}
      >
        <div
          onPointerDownCapture={() => {
            if (broochOpen) setBroochOpen(false);
          }}
          onFocusCapture={() => {
            if (broochOpen) setBroochOpen(false);
          }}
        >
          <ChatPanel
            panelRef={chatPanelRef}
            keyboardOpen={keyboardOpen || isLayoutEditable}
            inputText={inputText}
            submissionLocked={submissionLocked}
            mediaBusy={mediaBusy}
            onInputChange={onPromptChange}
            onRecallInput={onRecallInput}
            onSend={onSendPrompt}
            onDesktopVision={onDesktopVision}
          />
        </div>
      </DraggableWrapper>
      )}

      {!mascotOnlyCapture && (
      <DraggableWrapper
        {...draggableProps("controlBar", "控制栏")}
        activeInteraction={isControlsVisible}
        isEditable={false}
        interactionQuery="[data-control-bar-hit]"
      >
        <ControlBar
          panelRef={controlBarRef}
          isControlsVisible={false}
          minimalWindowShell
          keyboardOpen={keyboardOpen}
          voiceEnabled={voiceEnabled}
          micActive={micActive}
          cameraOpen={cameraOpen}
          closeEyes={closeEyes}
          theaterOpen={theaterOpen}
          showSettings={showSettings}
          ttsServices={ttsServices}
          activeTtsProvider={activeTtsProvider}
          onSelectTtsProvider={onSelectTtsProvider}
          onToggleKeyboard={onToggleKeyboard}
          onToggleVoice={onToggleVoice}
          onToggleMic={onToggleMic}
          onToggleCamera={onToggleCamera}
          onToggleCloseEyes={onToggleCloseEyes}
          onToggleTheater={onToggleTheater}
          onToggleSettings={onToggleSettings}
          onQuit={onQuit}
          onMouseDown={() => {}}
          onHoverChange={onControlBarHoverChange}
        />
      </DraggableWrapper>
      )}
      </div>
      {!mascotOnlyCapture && (
      <CameraPreview
        panelRef={cameraPreviewRef}
        cameraOpen={cameraOpen}
        anchorRef={controlBarRef}
        layoutKey={`${sceneScale}:${scenePosition.x}:${scenePosition.y}:${visibleOffsets.controlBar?.x}:${visibleOffsets.controlBar?.y}:${visibleOffsets.controlBar?.scale}:${viewportSize.width}:${viewportSize.height}`}
        onClose={onToggleCamera}
        mediaBusy={mediaBusy}
        cameraVideoRef={cameraVideoRef}
        onCapture={onCaptureCameraFrame}
      />
      )}

      {handbookOpen && !mascotOnlyCapture && !companionCaptureSuppressed && !showSettings && (
        <React.Suspense fallback={null}>
          <LumosHandbook
            open
            request={handbookRequest}
            intimacy={intimacy}
            closeEyes={closeEyes}
            onToggleCloseEyes={onToggleCloseEyes}
            onOpenSettings={onToggleSettings}
            onAskAbout={actions.onAskAboutJournal}
            onClose={() => setHandbookOpen(false)}
            anchor={{
              left: viewportSize.width * (1 - sceneScale) + scenePosition.x + (baseRects.mascot.left + (visibleOffsets.mascot?.x ?? 0)) * sceneScale,
              right: viewportSize.width * (1 - sceneScale) + scenePosition.x + (baseRects.mascot.left + (visibleOffsets.mascot?.x ?? 0) + baseRects.mascot.width * (visibleOffsets.mascot?.scale ?? 1)) * sceneScale,
              top: viewportSize.height * (1 - sceneScale) + scenePosition.y + (baseRects.mascot.top + (visibleOffsets.mascot?.y ?? 0)) * sceneScale,
            }}
          />
        </React.Suspense>
      )}
    </InteractiveSurface>
  );
}
