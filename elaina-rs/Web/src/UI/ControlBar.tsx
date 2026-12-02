import WindowControls from "./WindowControls";
import React, { useState, useEffect, useRef } from "react";
import { ttsServiceIdForProvider, type TtsServiceStatus } from "../Service/tts";

interface ControlBarProps {
  panelRef?: React.RefObject<HTMLDivElement | null>;
  isControlsVisible: boolean;
  keyboardOpen: boolean;
  voiceEnabled: boolean;
  micActive: boolean;
  cameraOpen: boolean;
  closeEyes?: boolean;
  theaterOpen?: boolean;
  showSettings: boolean;
  ttsServices?: TtsServiceStatus[];
  activeTtsProvider?: string;
  onSelectTtsProvider?: (provider: string) => void;
  onToggleKeyboard: () => void;
  onToggleVoice: () => void;
  onToggleMic: () => void;
  onToggleCamera: () => void;
  onToggleCloseEyes?: () => void;
  onToggleTheater?: () => void;
  onToggleSettings: () => void;
  onQuit: () => void;
  onMouseDown: (event: React.MouseEvent<HTMLElement>) => void;
  onHoverChange?: (hovered: boolean) => void;
}

const SpellbookIcon = () => (
  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M2 3h6a4 4 0 0 1 4 4v14a3 3 0 0 0-3-3H2z"/><path d="M22 3h-6a4 4 0 0 0-4 4v14a3 3 0 0 1 3-3h7z"/></svg>
);
const VoiceIcon = () => (
  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M11 5L6 9H2v6h4l5 4V5z"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>
);
const WandIcon = () => (
  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M21 3l-6 6"/><path d="M21 3v6"/><path d="M21 3h-6"/><path d="M14 10l-4 4"/><path d="M9 15l-6 6"/></svg>
);
const MagicEyeIcon = () => (
  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>
);
const CloseEyesIcon = () => (
  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94"/><path d="M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19"/><line x1="1" y1="1" x2="23" y2="23"/></svg>
);
const TheaterStageIcon = () => (
  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><rect x="2" y="3" width="20" height="14" rx="2"/><path d="M8 21h8"/><path d="M12 17v4"/><path d="M7 8h4"/><path d="M7 12h10"/></svg>
);
const AstrolabeIcon = () => (
  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>
);


export default function ControlBar(props: ControlBarProps) {
  const {
    panelRef, isControlsVisible, keyboardOpen, voiceEnabled, micActive, cameraOpen,
    closeEyes = false, theaterOpen = false, showSettings, ttsServices = [], activeTtsProvider, onSelectTtsProvider,
    onToggleKeyboard, onToggleVoice, onToggleMic,
    onToggleCamera, onToggleCloseEyes, onToggleTheater, onToggleSettings, onQuit, onMouseDown, onHoverChange,
  } = props;

  const [showVoiceMenu, setShowVoiceMenu] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const handleClickOutside = (event: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(event.target as Node)) {
        setShowVoiceMenu(false);
      }
    };
    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, []);

  const getProviderNameForService = (serviceId: string) => {
    if (serviceId === "style-bert-vits2-jpextra") return "Style-Bert-VITS2-JPEXTRA";
    if (serviceId === "gpt-sovits-v5dev") return "GPT-SoVITS-V5Dev";
    if (serviceId === "gpt-sovits-v5turbo") return "GPT-SoVITS-V5Turbo";
    return serviceId;
  };

  const btnClass = "p-2.5 rounded-full transition-all duration-300 flex items-center justify-center relative hover:scale-110 active:scale-95";
  const activeClass = `${btnClass} bg-[var(--elaina-gold)] text-[var(--elaina-bg-deep)] scale-[1.15] shadow-[0_0_16px_var(--elaina-gold-glow)] ${isControlsVisible ? "animate-goldPulse" : ""}`;
  const inactiveClass = `${btnClass} text-[var(--elaina-text-muted)] hover:text-[var(--elaina-star-bright)] hover:bg-[var(--elaina-bg-deep)] hover:shadow-[0_0_12px_rgba(196,168,245,0.2)]`;

  return (
    <div
      ref={panelRef}
      inert={!isControlsVisible}
      aria-hidden={!isControlsVisible}
      title="按住菜单栏空白处拖动窗口"
      onMouseDown={onMouseDown}
      onMouseEnter={() => onHoverChange?.(true)}
      onMouseLeave={() => onHoverChange?.(false)}
      className={`w-full bg-[var(--elaina-bg-glass)] backdrop-blur-xl border border-[var(--elaina-border-glass)] px-3 py-2.5 rounded-full shadow-[0_8px_32px_rgba(0,0,0,0.5)] flex justify-between items-center z-50 transition-all duration-500 cursor-move ${
        isControlsVisible
          ? "opacity-100 translate-y-0 scale-100 pointer-events-auto"
          : "opacity-0 translate-y-6 scale-95 pointer-events-none"
      }`}
    >
      <button onClick={onToggleKeyboard} className={keyboardOpen ? activeClass : inactiveClass} title="魔导书录入 (文字输入)">
        <SpellbookIcon />
      </button>

      <div className="relative">
        <button
          onClick={onToggleVoice}
          onContextMenu={(e) => {
            e.preventDefault();
            setShowVoiceMenu((prev) => !prev);
          }}
          className={voiceEnabled ? activeClass : inactiveClass}
          title="倾听魔女之声 (左键开关声音，右键选择服务)"
        >
          <VoiceIcon />
        </button>

        {showVoiceMenu && (
          <div
            ref={menuRef}
            className="absolute bottom-[60px] left-1/2 -translate-x-1/2 w-[180px] bg-[var(--elaina-bg-glass)] backdrop-blur-xl border border-[var(--elaina-border-glass)] rounded-2xl p-2 shadow-2xl flex flex-col gap-1 z-50 animate-scaleUp text-left"
            data-no-drag
          >
            <div className="text-[10px] text-[var(--elaina-text-muted)] px-2 py-1 border-b border-[var(--elaina-border-glass)] font-bold mb-1">
              选择语音合成引擎
            </div>
            {ttsServices.length === 0 ? (
              <div className="text-[9px] text-[var(--elaina-text-muted)] px-2 py-1 italic">
                无可用语音服务
              </div>
            ) : (
              ttsServices.map((service) => {
                const isCurrent = service.service === ttsServiceIdForProvider(activeTtsProvider ?? "");
                return (
                  <button
                    key={service.service}
                    onClick={() => {
                      onSelectTtsProvider?.(getProviderNameForService(service.service));
                      setShowVoiceMenu(false);
                    }}
                    className={`w-full text-left px-2.5 py-1.5 rounded-xl text-[10px] font-bold transition-all flex items-center justify-between ${
                      isCurrent
                        ? "bg-[var(--elaina-gold)] text-[var(--elaina-bg-deep)]"
                        : "text-[var(--elaina-text-main)] hover:bg-white/10"
                    }`}
                  >
                    <div className="flex flex-col">
                      <span>{service.label}</span>
                      <span className={`text-[8px] ${isCurrent ? "text-purple-900/60" : "text-zinc-400"}`}>
                        {service.online ? "● 运行中" : "○ 未监听"}
                      </span>
                    </div>
                    {isCurrent && <span className="text-[10px]">✓</span>}
                  </button>
                );
              })
            )}
          </div>
        )}
      </div>

      <button onClick={onToggleMic} className={micActive ? `${btnClass} bg-teal-400 text-teal-950 scale-[1.15] shadow-[0_0_16px_rgba(45,212,191,0.6)] ${isControlsVisible ? "animate-pulse" : ""}` : inactiveClass} title="共鸣水晶 (麦克风)">
        <WandIcon />
      </button>
      <button onClick={onToggleCamera} className={cameraOpen ? `${btnClass} bg-sky-400 text-sky-950 scale-[1.15] shadow-[0_0_16px_rgba(56,189,248,0.6)] ${isControlsVisible ? "animate-pulse" : ""}` : inactiveClass} title="探知魔眼 (摄像头)">
        <MagicEyeIcon />
      </button>
      {onToggleCloseEyes && (
        <button
          onClick={onToggleCloseEyes}
          className={closeEyes ? `${btnClass} bg-violet-400 text-violet-950 scale-[1.15] shadow-[0_0_16px_rgba(167,139,250,0.55)]` : inactiveClass}
          title={closeEyes ? "闭眼回避中 (点击恢复桌面感知)" : "闭眼回避 (一键暂停桌面感知)"}
        >
          <CloseEyesIcon />
        </button>
      )}
      {onToggleTheater && (
        <button
          onClick={onToggleTheater}
          className={theaterOpen ? `${btnClass} bg-amber-300 text-amber-950 scale-[1.15] shadow-[0_0_16px_rgba(252,211,77,0.55)]` : inactiveClass}
          title="视觉小说剧场 (多模态 RP 舞台)"
        >
          <TheaterStageIcon />
        </button>
      )}
      <button onClick={onToggleSettings} className={showSettings ? `${btnClass} bg-indigo-400 text-indigo-950 scale-[1.15] shadow-[0_0_16px_rgba(129,140,248,0.6)] ${isControlsVisible ? "animate-pulse" : ""}` : inactiveClass} title="星相仪 (魔女设定)">
        <AstrolabeIcon />
      </button>
      
      <div className="w-[1px] h-6 bg-[var(--elaina-border-glass)] mx-1" />
      
      <WindowControls onQuit={onQuit} />
    </div>
  );
}
