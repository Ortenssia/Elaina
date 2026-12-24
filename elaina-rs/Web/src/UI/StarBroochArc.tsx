import React, { useRef, useState } from "react";
import InteractiveSurface from "../Renderer/InteractiveSurface";
import WindowControls from "./WindowControls";
import { useDirectGpuDrag } from "./useDirectGpuDrag";

export type BroochAnchorSide = "left" | "right";
export type BroochMenuAlign = "top" | "center" | "bottom";

export interface StarBroochArcProps {
  visible: boolean;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  containerRef?: React.RefObject<HTMLDivElement | null>;
  anchorSide?: BroochAnchorSide;
  /** Scene-space X coordinate (px) of the 44x44 brooch medallion. */
  anchorLeftPx: number;
  /** Scene-space Y coordinate (px) of the 44x44 brooch medallion. */
  anchorTopPx: number;
  menuVerticalAlign?: BroochMenuAlign;
  /** Optional collision-avoiding vertical offset (px) relative to the brooch orb top. */
  menuTopOffsetPx?: number;
  /** Layout edit mode: allows dragging the brooch medallion to customize its default resting spot. */
  isEditable?: boolean;
  broochOffsetX?: number;
  broochOffsetY?: number;
  coordinateScale?: number;
  onBroochOffsetCommit?: (nextX: number, nextY: number) => void;
  micActive: boolean;
  keyboardOpen?: boolean;
  voiceEnabled?: boolean;
  closeEyes?: boolean;
  theaterOpen?: boolean;
  mediaBusy: boolean;
  onHoverChange?: (hovered: boolean) => void;
  onBroochHoverChange?: (hovered: boolean) => void;
  onToggleMic: () => void;
  onToggleKeyboard?: () => void;
  onToggleVoice?: () => void;
  onToggleCloseEyes?: () => void;
  onOpenHandbook: () => void;
  onToggleTheater?: () => void;
  onDesktopVision: (withMascot: boolean) => void;
  onToggleSettings: () => void;
  onQuit?: () => void | Promise<void>;
}

/* ── Bespoke Dual-Tone Wandering Witch SVG Emblems (Antique Gold + Ruri-iro Lapis) ── */

/** Resonance Crystal Chime (语音聆听) */
const ResonanceChimeIcon = ({ active }: { active: boolean }) => (
  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <path d="M12 2.5V5" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" />
    <path d="M7.5 8.5 A 5.2 5.2 0 0 1 16.5 8.5" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" />
    <path
      d="M12 6.8 L15.4 12 L12 17.6 L8.6 12 Z"
      stroke="currentColor"
      strokeWidth="1.3"
      fill={active ? "#E06B7A" : "#4D5193"}
      fillOpacity={active ? "0.45" : "0.42"}
    />
    <path d="M12 9.4 L13.4 12 L12 14.6 L10.6 12 Z" fill={active ? "#F8B4BE" : "#7CC2F0"} />
    <path d="M4.8 10.2 C3.7 11.4 3.7 13.1 4.8 14.3" stroke={active ? "#F08A98" : "#7CC2F0"} strokeWidth="1.2" strokeLinecap="round" strokeOpacity="0.8" />
    <path d="M19.2 10.2 C20.3 11.4 20.3 13.1 19.2 14.3" stroke={active ? "#F08A98" : "#7CC2F0"} strokeWidth="1.2" strokeLinecap="round" strokeOpacity="0.8" />
    <path d="M9.5 20.5 H14.5 M12 17.6 V20.5" stroke="currentColor" strokeWidth="1.25" strokeLinecap="round" strokeOpacity="0.72" />
  </svg>
);

/** Quill & Wax-Sealed Letter (文字对话) */
const QuillLetterIcon = ({ active }: { active: boolean }) => (
  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <path d="M19.8 4.2 C15.2 4.6 11.1 7.6 8.6 12.6 L7.2 16.8 L11.4 15.4 C16.4 12.9 19.4 8.8 19.8 4.2 Z" stroke="currentColor" strokeWidth="1.3" strokeLinejoin="round" fill="currentColor" fillOpacity={active ? "0.2" : "0.08"} />
    <path d="M18.6 5.4 L5.2 18.8" stroke="currentColor" strokeWidth="1.25" strokeLinecap="round" />
    <path d="M4.5 19.5 H16.5" stroke="currentColor" strokeWidth="1.25" strokeLinecap="round" strokeOpacity="0.7" />
    <circle cx="17.2" cy="17.2" r="2.3" stroke="currentColor" strokeWidth="1.15" fill={active ? "#7CC2F0" : "#3B66B8"} fillOpacity="0.58" />
    <circle cx="17.2" cy="17.2" r="0.85" fill="#F6F1E7" />
  </svg>
);

/** Clasped Travel Grimoire (旅途手记) */
const TravelGrimoireIcon = () => (
  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <path d="M5.5 4.2 C5.5 3.3 6.2 2.8 7.1 2.8 H18.2 C18.8 2.8 19.2 3.2 19.2 3.8 V19.6 C19.2 20.2 18.8 20.6 18.2 20.6 H7.1 C6.2 20.6 5.5 20 5.5 19.1 V4.2 Z" stroke="currentColor" strokeWidth="1.3" fill="currentColor" fillOpacity="0.06" />
    <path d="M8.2 2.9 V20.5" stroke="currentColor" strokeWidth="1.1" strokeOpacity="0.55" />
    <path d="M13.6 7.8 L14.5 10.1 L16.8 11 L14.5 11.9 L13.6 14.2 L12.7 11.9 L10.4 11 L12.7 10.1 Z" fill="#7CC2F0" fillOpacity="0.88" />
    <path d="M16.5 15.8 H20.4" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
    <circle cx="19.6" cy="15.8" r="1.2" fill="#DFC086" />
  </svg>
);

/** Star-Bookmark Chronicle (妮可冒险谭) */
const StarChronicleIcon = ({ active }: { active: boolean }) => (
  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <path d="M3.2 6.2 C5.8 5 9 5.1 12 6.8 C15 5.1 18.2 5 20.8 6.2 V18.4 C18.2 17.2 15 17.3 12 19 C9 17.3 5.8 17.2 3.2 18.4 V6.2 Z" stroke="currentColor" strokeWidth="1.3" strokeLinejoin="round" fill="currentColor" fillOpacity={active ? "0.18" : "0.06"} />
    <path d="M12 6.8 V19" stroke="currentColor" strokeWidth="1.1" strokeOpacity="0.55" />
    <path d="M15.8 6 V13.5 L17.3 12.2 L18.8 13.5 V5.9" fill={active ? "#DFC086" : "#3B66B8"} fillOpacity="0.72" stroke="currentColor" strokeWidth="0.85" />
    <path d="M7.6 9.5 L8.2 11 L9.7 11.6 L8.2 12.2 L7.6 13.7 L7 12.2 L5.5 11.6 L7 11 Z" fill="#7CC2F0" />
  </svg>
);

/** Lapis Scrying Monocle (看看桌面) */
const LapisMonocleIcon = () => (
  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <path d="M2.6 12 C5.4 7.6 8.5 5.8 12 5.8 C15.5 5.8 18.6 7.6 21.4 12 C18.6 16.4 15.5 18.2 12 18.2 C8.5 18.2 5.4 16.4 2.6 12 Z" stroke="currentColor" strokeWidth="1.3" />
    <circle cx="12" cy="12" r="3.4" stroke="currentColor" strokeWidth="1.2" fill="#4D5193" fillOpacity="0.45" />
    <path d="M12 9.4 L12.8 11.2 L14.6 12 L12.8 12.8 L12 14.6 L11.2 12.8 L9.4 12 L11.2 11.2 Z" fill="#7CC2F0" />
    <circle cx="12" cy="3.5" r="0.8" fill="currentColor" fillOpacity="0.75" />
    <circle cx="12" cy="20.5" r="0.8" fill="currentColor" fillOpacity="0.75" />
  </svg>
);

/** Magic Star-Bell (朗读 / 静音) */
const StarBellIcon = ({ enabled }: { enabled: boolean }) => (
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <path
      d="M12 4 C8.6 4 6.5 6.5 6.5 10.2 C6.5 13.4 5.4 15.3 4.2 16.6 H19.8 C18.6 15.3 17.5 13.4 17.5 10.2 C17.5 6.5 15.4 4 12 4 Z"
      stroke="currentColor"
      strokeWidth="1.35"
      strokeLinejoin="round"
      fill={enabled ? "#7CC2F0" : "none"}
      fillOpacity={enabled ? "0.22" : "0"}
    />
    <path d="M9.8 18.4 A 2.3 2.3 0 0 0 14.2 18.4" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" />
    {enabled ? (
      <>
        <circle cx="12" cy="10.8" r="1.4" fill="#7CC2F0" />
        <path d="M3.2 8.2 C2.3 9.5 2.3 11.1 3.2 12.4 M20.8 8.2 C21.7 9.5 21.7 11.1 20.8 12.4" stroke="#7CC2F0" strokeWidth="1.2" strokeLinecap="round" />
      </>
    ) : (
      <path d="M4.5 4.5 L19.5 19.5" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" strokeOpacity="0.82" />
    )}
  </svg>
);

/** Sleeping Crescent & Lashes (闭眼回避) */
const CrescentSlumberIcon = ({ active }: { active: boolean }) => (
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <path d="M3.5 11.2 C6 14.6 8.8 16.1 12 16.1 C15.2 16.1 18 14.6 20.5 11.2" stroke="currentColor" strokeWidth="1.45" strokeLinecap="round" />
    <path d="M7.2 14.8 L5.8 17.4 M12 16.1 V19 M16.8 14.8 L18.2 17.4" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
    <path d="M16.2 5.4 A 3.4 3.4 0 1 0 19.2 9.4 A 2.7 2.7 0 1 1 16.2 5.4 Z" fill={active ? "#F08A98" : "#DFC086"} fillOpacity="0.88" />
  </svg>
);

/** Witch Astrolabe Compass (设定) */
const AstrolabeCompassIcon = () => (
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <circle cx="12" cy="12" r="8.2" stroke="currentColor" strokeWidth="1.25" strokeOpacity="0.86" />
    <circle cx="12" cy="12" r="4.8" stroke="currentColor" strokeWidth="0.95" strokeDasharray="2 2" strokeOpacity="0.65" />
    <path d="M12 2.2 V5.4 M12 18.6 V21.8 M2.2 12 H5.4 M18.6 12 H21.8" stroke="currentColor" strokeWidth="1.25" strokeLinecap="round" />
    <path d="M12 7.2 L13.4 10.6 L16.8 12 L13.4 13.4 L12 16.8 L10.6 13.4 L7.2 12 L10.6 10.6 Z" fill="#7CC2F0" fillOpacity="0.85" />
  </svg>
);

/**
 * Diegetic Witch Star-Brooch medallion & Wandering Witch Grimoire Command Folio.
 * Dynamically anchors beside Elaina near the cursor on hover (locking on approach/open),
 * summons at right-click position, auto-flips away from viewport edges, and integrates
 * bespoke filigree window controls in the folio footer.
 */
export default function StarBroochArc({
  visible,
  open,
  onOpenChange,
  containerRef,
  anchorSide = "left",
  anchorLeftPx,
  anchorTopPx,
  menuVerticalAlign = "top",
  menuTopOffsetPx,
  isEditable = false,
  broochOffsetX = 0,
  broochOffsetY = 0,
  coordinateScale = 1,
  onBroochOffsetCommit,
  micActive,
  keyboardOpen = false,
  voiceEnabled = false,
  closeEyes = false,
  theaterOpen = false,
  mediaBusy,
  onHoverChange,
  onBroochHoverChange,
  onToggleMic,
  onToggleKeyboard,
  onToggleVoice,
  onToggleCloseEyes,
  onOpenHandbook,
  onToggleTheater,
  onDesktopVision,
  onToggleSettings,
  onQuit,
}: StarBroochArcProps) {
  const internalRef = useRef<HTMLDivElement | null>(null);
  const rootRef = containerRef ?? internalRef;
  const [editPreviewActive, setEditPreviewActive] = useState(false);
  const {
    handlePointerDown,
    handlePointerMove,
    handlePointerUp,
    handlePointerCancel,
    handleLostPointerCapture,
  } = useDirectGpuDrag({
    elementRef: rootRef,
    enabled: isEditable,
    offsetX: broochOffsetX,
    offsetY: broochOffsetY,
    coordinateScale,
    onCommit: (nextX, nextY) => {
      onBroochOffsetCommit?.(nextX, nextY);
    },
  });

  if (!visible) return null;

  const closeMenu = () => onOpenChange(false);
  const isRightSide = anchorSide === "right";

  const handleEnter = () => {
    onHoverChange?.(true);
    onBroochHoverChange?.(true);
  };
  const handleLeave = () => {
    onBroochHoverChange?.(false);
    onHoverChange?.(false);
  };

  const hasExactTopOffset = typeof menuTopOffsetPx === "number" && Number.isFinite(menuTopOffsetPx);
  const verticalCardClass = hasExactTopOffset
    ? ""
    : menuVerticalAlign === "bottom"
      ? "-bottom-[16px]"
      : menuVerticalAlign === "center"
        ? "top-1/2 -translate-y-1/2"
        : "-top-[24px]";
  const verticalCardStyle = hasExactTopOffset
    ? { top: `${Math.round(menuTopOffsetPx)}px` }
    : undefined;

  const primaryRowBase =
    "group relative pointer-events-auto w-full px-2.5 py-[6.5px] rounded-[11px] border flex items-center justify-between gap-2 text-left transition-all duration-150 cursor-pointer overflow-hidden";
  const primaryRowIdle =
    `${primaryRowBase} border-transparent bg-transparent text-[#F6F1E7] hover:border-[#C4A265]/34 hover:bg-[linear-gradient(90deg,rgba(196,162,101,0.16)_0%,rgba(77,81,147,0.10)_68%,transparent_100%)]`;

  const ritualTileBase =
    "pointer-events-auto flex-1 h-[48px] rounded-[11px] border flex flex-col items-center justify-center gap-1 transition-all duration-150 cursor-pointer";
  const ritualTileIdle =
    `${ritualTileBase} border-[#C4A265]/18 bg-[#251F30]/55 text-[#CFC8DB] hover:border-[#DFC086]/46 hover:bg-[#C4A265]/14 hover:text-[#F6F1E7]`;

  return (
    <InteractiveSurface
      regionId="star_brooch_arc"
      elementRef={rootRef}
      active={visible}
      regionSelector="[data-brooch-hit]"
      syncKey={`${open}:${isEditable}:${anchorSide}:${Math.round(anchorLeftPx)}:${Math.round(anchorTopPx)}:${menuVerticalAlign}:${hasExactTopOffset ? Math.round(menuTopOffsetPx) : "auto"}`}
      data-no-drag
      style={{ left: `${anchorLeftPx}px`, top: `${anchorTopPx}px` }}
      className="pointer-events-none absolute z-[70] select-none"
    >
      <div className="relative h-[44px] w-[44px]">
        {isEditable && (
          <div
            data-brooch-hit
            data-no-drag
            onPointerEnter={() => setEditPreviewActive(true)}
            onPointerLeave={() => setEditPreviewActive(false)}
            onPointerDown={(e) => {
              setEditPreviewActive(true);
              handlePointerDown(e);
            }}
            onPointerMove={handlePointerMove}
            onPointerUp={(e) => {
              handlePointerUp(e);
              setEditPreviewActive(false);
            }}
            onPointerCancel={(e) => {
              handlePointerCancel(e);
              setEditPreviewActive(false);
            }}
            onLostPointerCapture={() => {
              handleLostPointerCapture();
              setEditPreviewActive(false);
            }}
            title="按住拖动调整星辰胸针默认位置"
            className="pointer-events-auto absolute -inset-1.5 z-50 rounded-full border-[1.5px] border-dashed border-[#DFC086]/90 bg-[#DFC086]/10 shadow-[0_0_16px_rgba(223,192,134,0.34)] cursor-move"
          >
            <span
              style={{ fontFamily: "var(--font-display)" }}
              className="pointer-events-none absolute -top-6 left-1/2 -translate-x-1/2 whitespace-nowrap rounded-full border border-[#DFC086]/65 bg-[#1D1826]/95 px-2 py-0.5 text-[10px] tracking-[0.08em] text-[#F2D9A2] shadow-[0_4px_12px_rgba(8,6,14,0.48)]"
            >
              ✦ 星辰胸针 · 拖动
            </span>
          </div>
        )}
        {isEditable && editPreviewActive && (
          <div
            aria-hidden="true"
            style={verticalCardStyle}
            className={`pointer-events-none absolute ${
              isRightSide ? "left-[calc(100%+14px)]" : "right-[calc(100%+14px)]"
            } ${verticalCardClass} h-[400px] w-[224px] rounded-[18px] border-[1.5px] border-dashed border-[#DFC086]/58 bg-[#1D1826]/28 flex items-start justify-center pt-3`}
          >
            <span
              style={{ fontFamily: "var(--font-display)" }}
              className="rounded-full border border-[#DFC086]/45 bg-[#1D1826]/88 px-2.5 py-0.5 text-[10px] tracking-[0.1em] text-[#E6C98F]/90"
            >
              ✦ 旅途随行展开范围
            </span>
          </div>
        )}
        {/* Authentic Elaina Witch Star-Brooch Medallion */}
        <button
          type="button"
          data-brooch-hit
          aria-expanded={open}
          aria-label="星章捷径弧菜单"
          title={isEditable ? "拖动调整星辰胸针位置" : "点击展开灰之魔女手帖（或右键伊蕾娜任意位置就近唤出）"}
          onMouseEnter={handleEnter}
          onMouseLeave={handleLeave}
          onClick={(e) => {
            e.stopPropagation();
            if (!isEditable) onOpenChange(!open);
          }}
          className={`pointer-events-auto relative flex h-[44px] w-[44px] items-center justify-center rounded-full border transition-all duration-200 cursor-pointer ${
            open
              ? "scale-105 border-[#E6C98F] bg-[radial-gradient(circle_at_35%_28%,#332B42_0%,#201B29_100%)] ring-2 ring-[#DFC086]/36 shadow-[0_0_24px_rgba(124,194,240,0.24),0_10px_28px_rgba(8,6,14,0.52)]"
              : "border-[#C4A265]/78 bg-[radial-gradient(circle_at_35%_28%,#2C2538_0%,#1D1924_100%)] shadow-[0_8px_22px_rgba(8,6,14,0.48)] hover:scale-105 hover:border-[#E6C98F] hover:shadow-[0_0_18px_rgba(223,192,134,0.26),0_10px_24px_rgba(8,6,14,0.5)]"
          }`}
        >
          {/* Inner engraved hair-ring */}
          <span
            aria-hidden="true"
            className="pointer-events-none absolute inset-[3px] rounded-full border border-[#DFC086]/26"
          />
          <svg className="h-[27px] w-[27px]" viewBox="0 0 48 48" fill="none" aria-hidden="true">
            <path d="M9 24 A 15 15 0 0 1 39 24" stroke="#E6C98F" strokeWidth="2.9" strokeLinecap="round" />
            <circle cx="13.5" cy="15.5" r="2.2" fill="#B83346" />
            <circle cx="34.5" cy="15.5" r="2.2" fill="#B83346" />
            <polygon points="24,11 32,26 16,26" stroke="#C4A265" strokeWidth="1.4" fill="none" />
            <polygon points="24,30 32,15 16,15" stroke="#C4A265" strokeWidth="1.4" fill="none" />
            <path d="M15 28 C15 28 12.5 33 12.5 35 A 2.5 2.5 0 0 0 17.5 35 C17.5 33 15 28 15 28 Z" fill="#3B66B8" stroke="#7CC2F0" strokeWidth="0.85" />
            <path d="M24 31 C24 31 21 37 21 39.5 A 3 3 0 0 0 27 39.5 C27 37 24 31 24 31 Z" fill="#3B66B8" stroke="#7CC2F0" strokeWidth="0.85" />
            <path d="M33 28 C33 28 30.5 33 30.5 35 A 2.5 2.5 0 0 0 35.5 35 C35.5 33 33 28 33 28 Z" fill="#3B66B8" stroke="#7CC2F0" strokeWidth="0.85" />
          </svg>
        </button>

        {/* Expanded Grimoire Command Folio */}
        {open && (
          <div
            onMouseEnter={handleEnter}
            onMouseLeave={handleLeave}
            className="pointer-events-none"
          >
            {/* Hit-safe brass filament bridge linking brooch medallion to command folio */}
            <div
              data-brooch-hit
              className={`pointer-events-auto absolute top-0 flex h-[44px] w-[16px] items-center justify-center ${
                isRightSide ? "left-full" : "right-full"
              }`}
            >
              <svg width="16" height="14" viewBox="0 0 16 14" fill="none" aria-hidden="true">
                <line x1="0" y1="7" x2="16" y2="7" stroke="#DFC086" strokeWidth="1" strokeOpacity="0.68" />
                <path d="M8 3.2 L9.7 7 L8 10.8 L6.3 7 Z" fill="#7CC2F0" fillOpacity="0.92" stroke="#DFC086" strokeWidth="0.7" />
              </svg>
            </div>

            <div
              data-brooch-hit
              role="menu"
              aria-label="星辰胸针快捷操作"
              style={verticalCardStyle}
              className={`pointer-events-auto absolute ${
                isRightSide ? "left-[calc(100%+14px)]" : "right-[calc(100%+14px)]"
              } ${verticalCardClass} w-[224px] overflow-hidden rounded-[18px] border border-[#C4A265]/46 bg-[radial-gradient(ellipse_at_18%_0%,rgba(77,81,147,0.24)_0%,transparent_54%),linear-gradient(166deg,rgba(25,20,35,0.97)_0%,rgba(19,15,27,0.96)_100%)] px-2.5 pt-3 pb-2.5 shadow-[inset_0_1px_0_rgba(223,192,134,0.22),0_18px_42px_rgba(8,6,14,0.56)]`}
            >
              {/* Recessed inner gilded hairline frame */}
              <div
                aria-hidden="true"
                className="pointer-events-none absolute inset-[4px] rounded-[14px] border border-[#DFC086]/18"
              />

              {/* Four delicate corner scrollwork ornaments matching SpeechBubble */}
              <svg aria-hidden="true" viewBox="0 0 26 26" fill="none" className="pointer-events-none absolute top-[5px] left-[5px] w-5 h-5 text-[#DFC086]">
                <path d="M2 20 V8 C2 4.4 4.4 2 8 2 H20" stroke="currentColor" strokeWidth="0.95" strokeOpacity="0.62" />
                <path d="M5.5 14 C5.5 8.5 8 5.5 14 5.5" stroke="currentColor" strokeWidth="0.7" strokeOpacity="0.38" />
                <circle cx="4.8" cy="4.8" r="1.05" fill="#7CC2F0" fillOpacity="0.88" />
              </svg>
              <svg aria-hidden="true" viewBox="0 0 26 26" fill="none" className="pointer-events-none absolute top-[5px] right-[5px] w-5 h-5 -scale-x-100 text-[#DFC086]">
                <path d="M2 20 V8 C2 4.4 4.4 2 8 2 H20" stroke="currentColor" strokeWidth="0.95" strokeOpacity="0.62" />
                <path d="M5.5 14 C5.5 8.5 8 5.5 14 5.5" stroke="currentColor" strokeWidth="0.7" strokeOpacity="0.38" />
                <circle cx="4.8" cy="4.8" r="1.05" fill="#DFC086" fillOpacity="0.78" />
              </svg>
              <svg aria-hidden="true" viewBox="0 0 26 26" fill="none" className="pointer-events-none absolute bottom-[5px] left-[5px] w-5 h-5 -scale-y-100 text-[#DFC086]">
                <path d="M2 20 V8 C2 4.4 4.4 2 8 2 H20" stroke="currentColor" strokeWidth="0.95" strokeOpacity="0.54" />
                <circle cx="4.8" cy="4.8" r="1" fill="#DFC086" fillOpacity="0.72" />
              </svg>
              <svg aria-hidden="true" viewBox="0 0 26 26" fill="none" className="pointer-events-none absolute bottom-[5px] right-[5px] w-5 h-5 -scale-x-100 -scale-y-100 text-[#DFC086]">
                <path d="M2 20 V8 C2 4.4 4.4 2 8 2 H20" stroke="currentColor" strokeWidth="0.95" strokeOpacity="0.54" />
                <circle cx="4.8" cy="4.8" r="1" fill="#7CC2F0" fillOpacity="0.78" />
              </svg>

              {/* Gilded Folio Crest Header */}
              <div className="relative mb-2 px-1 text-center">
                <div className="flex items-center justify-center gap-1.5">
                  <span className="h-px w-4 bg-gradient-to-r from-transparent to-[#DFC086]/60" aria-hidden="true" />
                  <span
                    style={{ fontFamily: "var(--font-display)" }}
                    className="text-[12.5px] font-semibold tracking-[0.16em] text-[#E6C98F]"
                  >
                    旅途随行
                  </span>
                  <span className="h-px w-4 bg-gradient-to-l from-transparent to-[#DFC086]/60" aria-hidden="true" />
                </div>
                <p
                  style={{ fontFamily: "var(--font-grimoire)" }}
                  className="mt-0.5 text-[8.5px] tracking-[0.2em] text-[#CFC8DB]/58 uppercase"
                >
                  La Sorcière de Cendre
                </p>
              </div>

              {/* Primary Witch Folio Actions */}
              <div className="relative flex flex-col gap-0.5">
                <button
                  type="button"
                  role="menuitem"
                  data-brooch-hit
                  title={micActive ? "暂停聆听" : "语音输入"}
                  onClick={(e) => {
                    e.stopPropagation();
                    onToggleMic();
                    closeMenu();
                  }}
                  className={
                    micActive
                      ? `${primaryRowBase} border-[#C86474]/52 bg-[linear-gradient(90deg,rgba(158,59,73,0.28)_0%,rgba(142,82,107,0.14)_100%)] text-[#FBF0F2]`
                      : primaryRowIdle
                  }
                >
                  <span className="flex items-center gap-2.5 min-w-0">
                    <span
                      className={`flex h-6 w-6 shrink-0 items-center justify-center rounded-full border transition-colors ${
                        micActive
                          ? "border-[#E06B7A]/55 bg-[#9E3B49]/28 text-[#F5A3AF]"
                          : "border-[#C4A265]/22 bg-[#272032]/75 text-[#D8BE8C] group-hover:border-[#DFC086]/50 group-hover:text-[#F2D9A2]"
                      }`}
                    >
                      <ResonanceChimeIcon active={micActive} />
                    </span>
                    <span className="flex flex-col leading-tight">
                      <span style={{ fontFamily: "var(--font-display)" }} className="text-[13.5px] tracking-[0.06em]">
                        {micActive ? "聆听中" : "语音聆听"}
                      </span>
                      <span className="font-serif text-[10px] text-[#BEB6CC]/68">
                        {micActive ? "魔力共鸣收音" : "轻唤低语传声"}
                      </span>
                    </span>
                  </span>
                  {micActive ? (
                    <span className="h-2 w-2 shrink-0 rounded-full bg-[#E06B7A] shadow-[0_0_8px_rgba(224,107,122,0.75)]" aria-hidden="true" />
                  ) : (
                    <span className="text-[9px] text-[#DFC086]/0 transition-all group-hover:text-[#DFC086]/80" aria-hidden="true">◆</span>
                  )}
                </button>

                {onToggleKeyboard && (
                  <button
                    type="button"
                    role="menuitem"
                    data-brooch-hit
                    title="文字对话"
                    onClick={(e) => {
                      e.stopPropagation();
                      onToggleKeyboard();
                      closeMenu();
                    }}
                    className={
                      keyboardOpen
                        ? `${primaryRowBase} border-[#DFC086]/46 bg-[linear-gradient(90deg,rgba(196,162,101,0.22)_0%,rgba(59,102,184,0.14)_100%)] text-[#FBF5E8]`
                        : primaryRowIdle
                    }
                  >
                    <span className="flex items-center gap-2.5 min-w-0">
                      <span
                        className={`flex h-6 w-6 shrink-0 items-center justify-center rounded-full border transition-colors ${
                          keyboardOpen
                            ? "border-[#DFC086]/60 bg-[#C4A265]/22 text-[#F2D9A2]"
                            : "border-[#C4A265]/22 bg-[#272032]/75 text-[#D8BE8C] group-hover:border-[#DFC086]/50 group-hover:text-[#F2D9A2]"
                        }`}
                      >
                        <QuillLetterIcon active={keyboardOpen} />
                      </span>
                      <span className="flex flex-col leading-tight">
                        <span style={{ fontFamily: "var(--font-display)" }} className="text-[13.5px] tracking-[0.06em]">
                          文字对话
                        </span>
                        <span className="font-serif text-[10px] text-[#BEB6CC]/68">
                          落墨缄书传信
                        </span>
                      </span>
                    </span>
                    {keyboardOpen ? (
                      <span className="h-2 w-2 shrink-0 rounded-full bg-[#7CC2F0] shadow-[0_0_8px_rgba(124,194,240,0.78)]" aria-hidden="true" />
                    ) : (
                      <span className="text-[9px] text-[#DFC086]/0 transition-all group-hover:text-[#DFC086]/80" aria-hidden="true">◆</span>
                    )}
                  </button>
                )}

                <button
                  type="button"
                  role="menuitem"
                  data-brooch-hit
                  title="旅途手记"
                  onClick={(e) => {
                    e.stopPropagation();
                    onOpenHandbook();
                    closeMenu();
                  }}
                  className={primaryRowIdle}
                >
                  <span className="flex items-center gap-2.5 min-w-0">
                    <span className="flex h-6 w-6 shrink-0 items-center justify-center rounded-full border border-[#C4A265]/22 bg-[#272032]/75 text-[#D8BE8C] transition-colors group-hover:border-[#DFC086]/50 group-hover:text-[#F2D9A2]">
                      <TravelGrimoireIcon />
                    </span>
                    <span className="flex flex-col leading-tight">
                      <span style={{ fontFamily: "var(--font-display)" }} className="text-[13.5px] tracking-[0.06em]">
                        旅途手记
                      </span>
                      <span className="font-serif text-[10px] text-[#BEB6CC]/68">
                        见闻册与羁绊
                      </span>
                    </span>
                  </span>
                  <span className="text-[9px] text-[#DFC086]/0 transition-all group-hover:text-[#DFC086]/80" aria-hidden="true">◆</span>
                </button>

                {onToggleTheater && (
                  <button
                    type="button"
                    role="menuitem"
                    data-brooch-hit
                    title="妮可冒险谭"
                    onClick={(e) => {
                      e.stopPropagation();
                      onToggleTheater();
                      closeMenu();
                    }}
                    className={
                      theaterOpen
                        ? `${primaryRowBase} border-[#DFC086]/46 bg-[linear-gradient(90deg,rgba(142,82,107,0.32)_0%,rgba(77,81,147,0.18)_100%)] text-[#FAF2F6]`
                        : primaryRowIdle
                    }
                  >
                    <span className="flex items-center gap-2.5 min-w-0">
                      <span
                        className={`flex h-6 w-6 shrink-0 items-center justify-center rounded-full border transition-colors ${
                          theaterOpen
                            ? "border-[#DFC086]/58 bg-[#8E526B]/34 text-[#F2D9A2]"
                            : "border-[#C4A265]/22 bg-[#272032]/75 text-[#D8BE8C] group-hover:border-[#DFC086]/50 group-hover:text-[#F2D9A2]"
                        }`}
                      >
                        <StarChronicleIcon active={theaterOpen} />
                      </span>
                      <span className="flex flex-col leading-tight">
                        <span style={{ fontFamily: "var(--font-display)" }} className="text-[13.5px] tracking-[0.06em]">
                          妮可冒险谭
                        </span>
                        <span className="font-serif text-[10px] text-[#BEB6CC]/68">
                          绘卷剧场物语
                        </span>
                      </span>
                    </span>
                    {theaterOpen ? (
                      <span className="h-2 w-2 shrink-0 rounded-full bg-[#DFC086] shadow-[0_0_8px_rgba(223,192,134,0.75)]" aria-hidden="true" />
                    ) : (
                      <span className="text-[9px] text-[#DFC086]/0 transition-all group-hover:text-[#DFC086]/80" aria-hidden="true">◆</span>
                    )}
                  </button>
                )}

                <button
                  type="button"
                  role="menuitem"
                  data-brooch-hit
                  disabled={mediaBusy}
                  title="看看桌面"
                  onClick={(e) => {
                    e.stopPropagation();
                    onDesktopVision(false);
                    closeMenu();
                  }}
                  className={`${primaryRowIdle} disabled:cursor-not-allowed disabled:opacity-45`}
                >
                  <span className="flex items-center gap-2.5 min-w-0">
                    <span className="flex h-6 w-6 shrink-0 items-center justify-center rounded-full border border-[#C4A265]/22 bg-[#272032]/75 text-[#D8BE8C] transition-colors group-hover:border-[#DFC086]/50 group-hover:text-[#F2D9A2]">
                      <LapisMonocleIcon />
                    </span>
                    <span className="flex flex-col leading-tight">
                      <span style={{ fontFamily: "var(--font-display)" }} className="text-[13.5px] tracking-[0.06em]">
                        看看桌面
                      </span>
                      <span className="font-serif text-[10px] text-[#BEB6CC]/68">
                        琉璃窥镜观景
                      </span>
                    </span>
                  </span>
                  <span className="text-[9px] text-[#DFC086]/0 transition-all group-hover:text-[#DFC086]/80" aria-hidden="true">◆</span>
                </button>
              </div>

              {/* Ornamental Filigree Star Divider */}
              <svg aria-hidden="true" viewBox="0 0 200 10" className="my-2 h-[9px] w-full text-[#C4A265]">
                <line x1="6" y1="5" x2="78" y2="5" stroke="currentColor" strokeWidth="0.7" strokeOpacity="0.34" />
                <circle cx="88" cy="5" r="1" fill="#7CC2F0" fillOpacity="0.78" />
                <path d="M100 1.2 L101.3 3.9 L104 5 L101.3 6.1 L100 8.8 L98.7 6.1 L96 5 L98.7 3.9 Z" fill="#DFC086" fillOpacity="0.86" />
                <circle cx="112" cy="5" r="1" fill="#7CC2F0" fillOpacity="0.78" />
                <line x1="122" y1="5" x2="194" y2="5" stroke="currentColor" strokeWidth="0.7" strokeOpacity="0.34" />
              </svg>

              {/* Quick Ritual Medallion Trio */}
              <div className="relative flex items-stretch gap-1.5">
                {onToggleVoice && (
                  <button
                    type="button"
                    role="menuitemcheckbox"
                    aria-checked={voiceEnabled}
                    data-brooch-hit
                    title={voiceEnabled ? "关闭语音朗读" : "开启语音朗读"}
                    onClick={(e) => {
                      e.stopPropagation();
                      onToggleVoice();
                    }}
                    className={
                      voiceEnabled
                        ? `${ritualTileBase} border-[#7CC2F0]/46 bg-[linear-gradient(160deg,rgba(59,102,184,0.32),rgba(77,81,147,0.22))] text-[#D2ECFF] shadow-[inset_0_1px_0_rgba(124,194,240,0.25)]`
                        : ritualTileIdle
                    }
                  >
                    <StarBellIcon enabled={voiceEnabled} />
                    <span style={{ fontFamily: "var(--font-display)" }} className="text-[11px] tracking-[0.08em]">
                      {voiceEnabled ? "朗读" : "静音"}
                    </span>
                  </button>
                )}

                {onToggleCloseEyes && (
                  <button
                    type="button"
                    role="menuitemcheckbox"
                    aria-checked={closeEyes}
                    data-brooch-hit
                    title={closeEyes ? "恢复桌面感知" : "闭眼回避"}
                    onClick={(e) => {
                      e.stopPropagation();
                      onToggleCloseEyes();
                    }}
                    className={
                      closeEyes
                        ? `${ritualTileBase} border-[#E07A88]/48 bg-[linear-gradient(160deg,rgba(158,59,73,0.32),rgba(142,82,107,0.20))] text-[#FCE0E4]`
                        : ritualTileIdle
                    }
                  >
                    <CrescentSlumberIcon active={closeEyes} />
                    <span style={{ fontFamily: "var(--font-display)" }} className="text-[11px] tracking-[0.08em]">
                      {closeEyes ? "闭眼中" : "闭眼"}
                    </span>
                  </button>
                )}

                <button
                  type="button"
                  role="menuitem"
                  data-brooch-hit
                  title="打开设定"
                  aria-label="打开设定"
                  onClick={(e) => {
                    e.stopPropagation();
                    onToggleSettings();
                    closeMenu();
                  }}
                  className={`${ritualTileBase} border-[#C4A265]/26 bg-[#2A2234]/65 text-[#E6C98F] hover:border-[#DFC086]/62 hover:bg-[#C4A265]/18 hover:text-[#FBF2DC]`}
                >
                  <AstrolabeCompassIcon />
                  <span style={{ fontFamily: "var(--font-display)" }} className="text-[11px] tracking-[0.08em]">
                    设定
                  </span>
                </button>
              </div>

              {/* 2A Integrated Window Controls Filigree Footer */}
              {onQuit && (
                <div className="relative mt-2 flex items-center justify-between border-t border-[#C4A265]/22 pt-2 px-1">
                  <span
                    style={{ fontFamily: "var(--font-display)" }}
                    className="inline-flex items-center gap-1 text-[10.5px] tracking-[0.14em] text-[#C9B58C]/78"
                  >
                    <span className="text-[#7CC2F0]/80" aria-hidden="true">✦</span>
                    视窗
                  </span>
                  <WindowControls onQuit={onQuit} variant="folio" />
                </div>
              )}
            </div>
          </div>
        )}
      </div>
    </InteractiveSurface>
  );
}
