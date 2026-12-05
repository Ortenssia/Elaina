import React, { useRef } from "react";
import InteractiveSurface from "../Renderer/InteractiveSurface";

export interface StarBroochArcProps {
  visible: boolean;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  containerRef?: React.RefObject<HTMLDivElement | null>;
  micActive: boolean;
  keyboardOpen?: boolean;
  voiceEnabled?: boolean;
  closeEyes?: boolean;
  theaterOpen?: boolean;
  mediaBusy: boolean;
  onHoverChange?: (hovered: boolean) => void;
  onToggleMic: () => void;
  onToggleKeyboard?: () => void;
  onToggleVoice?: () => void;
  onToggleCloseEyes?: () => void;
  onOpenHandbook: () => void;
  onToggleTheater?: () => void;
  onDesktopVision: (withMascot: boolean) => void;
  onToggleSettings: () => void;
}

const MicLineIcon = () => (
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.55" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <rect x="9" y="2.5" width="6" height="11" rx="3" />
    <path d="M5.5 10.5a6.5 6.5 0 0 0 13 0" />
    <path d="M12 17v4" />
    <path d="M8.5 21h7" />
  </svg>
);

const QuillChatIcon = () => (
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.55" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="M4.5 6.5a3 3 0 0 1 3-3h9a3 3 0 0 1 3 3v7a3 3 0 0 1-3 3H10l-4.5 3.5v-3.5a3 3 0 0 1-1-2.2V6.5z" />
    <path d="M8.5 8.5h7" />
    <path d="M8.5 12h4.5" />
  </svg>
);

const GrimoireBookIcon = () => (
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.55" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="M2.5 5.5A2.5 2.5 0 0 1 5 3h5.5a2 2 0 0 1 2 2v14.5a1.5 1.5 0 0 0-1.5-1.5H5a2.5 2.5 0 0 0-2.5 2.5V5.5z" />
    <path d="M21.5 5.5A2.5 2.5 0 0 0 19 3h-5.5a2 2 0 0 0-2 2v14.5a1.5 1.5 0 0 1 1.5-1.5H19a2.5 2.5 0 0 1 2.5 2.5V5.5z" />
  </svg>
);

const ChronicleStarIcon = () => (
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.55" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="M5 4.5A2.5 2.5 0 0 1 7.5 2H19v18H7.5A2.5 2.5 0 0 0 5 22V4.5z" />
    <path d="M5 18h14" />
    <path d="M12.5 7l.9 2.1 2.1.9-2.1.9-.9 2.1-.9-2.1-2.1-.9 2.1-.9z" />
  </svg>
);

const DesktopEyeIcon = () => (
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.55" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="M2.2 12s3.5-6.5 9.8-6.5 9.8 6.5 9.8 6.5-3.5 6.5-9.8 6.5S2.2 12 2.2 12z" />
    <circle cx="12" cy="12" r="2.8" />
  </svg>
);

const VoiceWaveIcon = () => (
  <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.55" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="M11 5.5L6.5 9H3.5v6h3L11 18.5v-13z" />
    <path d="M15.2 8.8a4.5 4.5 0 0 1 0 6.4" />
    <path d="M18.3 6.2a8 8 0 0 1 0 11.6" />
  </svg>
);

const VoiceMutedIcon = () => (
  <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.55" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="M11 5.5L6.5 9H3.5v6h3L11 18.5v-13z" />
    <path d="M15.5 9.5l5 5" />
    <path d="M20.5 9.5l-5 5" />
  </svg>
);

const EyeClosedIcon = () => (
  <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.55" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="M3 10.5c2.2 3.2 5.2 4.8 9 4.8s6.8-1.6 9-4.8" />
    <path d="M6.5 14l-1.4 2.4" />
    <path d="M12 15.3V18" />
    <path d="M17.5 14l1.4 2.4" />
  </svg>
);

const SettingsGearIcon = () => (
  <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.55" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <circle cx="12" cy="12" r="3" />
    <path d="M12 2.8v2.1M12 19.1v2.1M4.9 6.3l1.8 1.1M17.3 16.6l1.8 1.1M2.8 12h2.1M19.1 12h2.1M4.9 17.7l1.8-1.1M17.3 7.4l1.8-1.1" />
    <circle cx="12" cy="12" r="7.2" strokeDasharray="2.5 2.5" />
  </svg>
);

/**
 * Diegetic shoulder-mounted Star-Brooch medallion & Astrolabe Command Card.
 * Visible on mascot hover; clicking the medallion or right-clicking Elaina
 * expands the command card, top HeaderBadges, and bottom WindowControls in lockstep.
 */
export default function StarBroochArc({
  visible,
  open,
  onOpenChange,
  containerRef,
  micActive,
  keyboardOpen = false,
  voiceEnabled = false,
  closeEyes = false,
  theaterOpen = false,
  mediaBusy,
  onHoverChange,
  onToggleMic,
  onToggleKeyboard,
  onToggleVoice,
  onToggleCloseEyes,
  onOpenHandbook,
  onToggleTheater,
  onDesktopVision,
  onToggleSettings,
}: StarBroochArcProps) {
  const internalRef = useRef<HTMLDivElement | null>(null);
  const rootRef = containerRef ?? internalRef;

  if (!visible) return null;

  const closeMenu = () => onOpenChange(false);

  const primaryRowBase =
    "group pointer-events-auto h-[34px] w-full px-2.5 rounded-[10px] border flex items-center justify-between gap-2.5 text-left font-sans text-[13px] font-medium tracking-[0.02em] leading-none transition-colors duration-150 cursor-pointer";
  const primaryRowIdle =
    `${primaryRowBase} border-transparent text-[#F2ECE3] hover:bg-[#C4A265]/12 hover:border-[#C4A265]/28`;

  const utilityTileBase =
    "pointer-events-auto flex-1 h-[44px] rounded-[10px] border flex flex-col items-center justify-center gap-1 font-sans text-[11px] font-medium leading-none transition-colors duration-150 cursor-pointer";
  const utilityTileIdle =
    `${utilityTileBase} border-transparent bg-transparent text-[#B8B1BE] hover:bg-[#C4A265]/12 hover:border-[#C4A265]/22 hover:text-[#F2ECE3]`;

  return (
    <InteractiveSurface
      regionId="star_brooch_arc"
      elementRef={rootRef}
      active={visible}
      regionSelector="[data-brooch-hit]"
      data-no-drag
      className="pointer-events-none absolute top-[22%] -left-2 z-40 select-none"
    >
      <div className="relative h-[42px] w-[42px]">
        {/* Authentic Star-Brooch Medallion */}
        <button
          type="button"
          data-brooch-hit
          aria-expanded={open}
          aria-label="星章捷径弧菜单"
          title="点击展开星辰胸针菜单（或右键伊蕾娜）"
          onMouseEnter={() => onHoverChange?.(true)}
          onMouseLeave={() => onHoverChange?.(false)}
          onClick={(e) => {
            e.stopPropagation();
            onOpenChange(!open);
          }}
          className={`pointer-events-auto flex h-[42px] w-[42px] items-center justify-center rounded-full border transition-all duration-150 cursor-pointer shadow-[0_8px_22px_rgba(12,10,18,0.46)] ${
            open
              ? "scale-105 border-[#DFC086] bg-[#26212D] ring-2 ring-[#DFC086]/35"
              : "border-[#C4A265]/75 bg-[#231F27]/94 hover:scale-105 hover:border-[#DFC086] hover:bg-[#2B2532]"
          }`}
        >
          <svg className="h-[26px] w-[26px]" viewBox="0 0 48 48" fill="none" aria-hidden="true">
            <path d="M9 24 A 15 15 0 0 1 39 24" stroke="#DFC086" strokeWidth="3" strokeLinecap="round" />
            <circle cx="13.5" cy="15.5" r="2.2" fill="#B83346" />
            <circle cx="34.5" cy="15.5" r="2.2" fill="#B83346" />
            <polygon points="24,11 32,26 16,26" stroke="#C4A265" strokeWidth="1.4" fill="none" />
            <polygon points="24,30 32,15 16,15" stroke="#C4A265" strokeWidth="1.4" fill="none" />
            <path d="M15 28 C15 28 12.5 33 12.5 35 A 2.5 2.5 0 0 0 17.5 35 C17.5 33 15 28 15 28 Z" fill="#3B66B8" stroke="#7CC2F0" strokeWidth="0.8" />
            <path d="M24 31 C24 31 21 37 21 39.5 A 3 3 0 0 0 27 39.5 C27 37 24 31 24 31 Z" fill="#3B66B8" stroke="#7CC2F0" strokeWidth="0.8" />
            <path d="M33 28 C33 28 30.5 33 30.5 35 A 2.5 2.5 0 0 0 35.5 35 C35.5 33 33 28 33 28 Z" fill="#3B66B8" stroke="#7CC2F0" strokeWidth="0.8" />
          </svg>
        </button>

        {/* Expanded Astrolabe Command Card */}
        {open && (
          <div
            onMouseEnter={() => onHoverChange?.(true)}
            onMouseLeave={() => onHoverChange?.(false)}
            className="pointer-events-none"
          >
            {/* Hit-safe brass filament bridge linking medallion to command card */}
            <div
              data-brooch-hit
              className="pointer-events-auto absolute right-full top-0 flex h-[42px] w-[14px] items-center justify-center"
            >
              <svg width="14" height="12" viewBox="0 0 14 12" fill="none" aria-hidden="true">
                <line x1="0" y1="6" x2="14" y2="6" stroke="#C4A265" strokeWidth="1" strokeOpacity="0.6" />
                <path d="M7 2.8L8.4 6L7 9.2L5.6 6Z" fill="#DFC086" fillOpacity="0.85" />
              </svg>
            </div>

            <div
              data-brooch-hit
              role="menu"
              aria-label="星辰胸针快捷操作"
              className="pointer-events-auto absolute right-[calc(100%+12px)] -top-[22px] w-[188px] rounded-2xl border border-[#C4A265]/42 bg-[#1B1721]/[0.96] p-2 shadow-[inset_0_1px_0_rgba(223,192,134,0.14),0_14px_34px_rgba(8,6,14,0.46)]"
            >
              <div className="flex flex-col gap-0.5">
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
                      ? `${primaryRowBase} border-[#9E3B49]/50 bg-[#9E3B49]/22 text-[#FBF0F2]`
                      : primaryRowIdle
                  }
                >
                  <span className="flex items-center gap-2.5">
                    <span
                      className={`flex h-5 w-5 shrink-0 items-center justify-center transition-colors ${
                        micActive ? "text-[#F08A98]" : "text-[#C9B58C] group-hover:text-[#DFC086]"
                      }`}
                    >
                      <MicLineIcon />
                    </span>
                    <span>{micActive ? "聆听中" : "语音聆听"}</span>
                  </span>
                  {micActive && <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-[#E06B7A]" aria-hidden="true" />}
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
                        ? `${primaryRowBase} border-[#DFC086]/42 bg-[#C4A265]/16 text-[#FBF5E8]`
                        : primaryRowIdle
                    }
                  >
                    <span className="flex items-center gap-2.5">
                      <span
                        className={`flex h-5 w-5 shrink-0 items-center justify-center transition-colors ${
                          keyboardOpen ? "text-[#DFC086]" : "text-[#C9B58C] group-hover:text-[#DFC086]"
                        }`}
                      >
                        <QuillChatIcon />
                      </span>
                      <span>文字对话</span>
                    </span>
                    {keyboardOpen && <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-[#DFC086]" aria-hidden="true" />}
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
                  <span className="flex items-center gap-2.5">
                    <span className="flex h-5 w-5 shrink-0 items-center justify-center text-[#C9B58C] transition-colors group-hover:text-[#DFC086]">
                      <GrimoireBookIcon />
                    </span>
                    <span>旅途手记</span>
                  </span>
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
                        ? `${primaryRowBase} border-[#DFC086]/42 bg-[#8E526B]/28 text-[#FAF2F6]`
                        : primaryRowIdle
                    }
                  >
                    <span className="flex items-center gap-2.5">
                      <span
                        className={`flex h-5 w-5 shrink-0 items-center justify-center transition-colors ${
                          theaterOpen ? "text-[#DFC086]" : "text-[#C9B58C] group-hover:text-[#DFC086]"
                        }`}
                      >
                        <ChronicleStarIcon />
                      </span>
                      <span>妮可冒险谭</span>
                    </span>
                    {theaterOpen && <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-[#DFC086]" aria-hidden="true" />}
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
                  <span className="flex items-center gap-2.5">
                    <span className="flex h-5 w-5 shrink-0 items-center justify-center text-[#C9B58C] transition-colors group-hover:text-[#DFC086]">
                      <DesktopEyeIcon />
                    </span>
                    <span>看看桌面</span>
                  </span>
                </button>
              </div>

              <div className="my-1.5 mx-1 h-px bg-[#C4A265]/22" aria-hidden="true" />

              <div className="flex items-stretch gap-1">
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
                        ? `${utilityTileBase} border-[#7CC2F0]/40 bg-[#3B66B8]/22 text-[#C2E2FA]`
                        : utilityTileIdle
                    }
                  >
                    {voiceEnabled ? <VoiceWaveIcon /> : <VoiceMutedIcon />}
                    <span>{voiceEnabled ? "朗读" : "静音"}</span>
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
                        ? `${utilityTileBase} border-[#E07A88]/42 bg-[#9E3B49]/24 text-[#F8D3D8]`
                        : utilityTileIdle
                    }
                  >
                    <EyeClosedIcon />
                    <span>{closeEyes ? "闭眼中" : "闭眼"}</span>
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
                  className={`${utilityTileBase} border-transparent bg-transparent text-[#DFC086] hover:bg-[#C4A265]/14 hover:border-[#C4A265]/30`}
                >
                  <SettingsGearIcon />
                  <span>设定</span>
                </button>
              </div>
            </div>
          </div>
        )}
      </div>
    </InteractiveSurface>
  );
}
