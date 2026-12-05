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
  minimalWindowShell?: boolean;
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
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg>
);
const VoiceIcon = () => (
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M11 5L6 9H2v6h4l5 4V5z"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>
);
const MicIcon = () => (
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><line x1="12" y1="19" x2="12" y2="23"/><line x1="8" y1="23" x2="16" y2="23"/></svg>
);
const CameraIcon = () => (
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>
);
const CloseEyesIcon = () => (
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94"/><path d="M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19"/><line x1="1" y1="1" x2="23" y2="23"/></svg>
);
const ChronicleBookIcon = () => (
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20"/><path d="M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z"/></svg>
);
const SettingsIcon = () => (
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>
);

export default function ControlBar(props: ControlBarProps) {
  const {
    panelRef, isControlsVisible, keyboardOpen, voiceEnabled, micActive, cameraOpen,
    closeEyes = false, theaterOpen = false, showSettings, minimalWindowShell = false, ttsServices = [], activeTtsProvider, onSelectTtsProvider,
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

  // Compact 28x28 Warm Obsidian & Antique Gold filigree dock buttons — zero backdrop-blur bloat, strict 340px fit.
  const baseBtn = "flex h-7 w-7 shrink-0 items-center justify-center rounded-full transition-all duration-150 relative";
  const inactiveBtn = `${baseBtn} text-[#DDD6DF]/78 hover:text-[#DFC086] hover:bg-[#C4A265]/16`;
  const activeBtn = `${baseBtn} bg-[#3B66B8] text-[#FAF7F2] shadow-[inset_0_1px_0_rgba(255,255,255,0.28),0_3px_10px_rgba(59,102,184,0.38)]`;
  const subtleActiveBtn = `${baseBtn} bg-[#8E526B]/65 text-[#F5F0E8] border border-[#DFC086]/48 shadow-[inset_0_1px_0_rgba(223,192,134,0.22)]`;

  return (
    <div
      ref={panelRef}
      data-control-bar-hit={isControlsVisible ? "" : undefined}
      inert={!isControlsVisible}
      aria-hidden={!isControlsVisible}
      title={minimalWindowShell ? "窗口控制" : "按住控制栏空白处拖动窗口"}
      onMouseDown={onMouseDown}
      onMouseEnter={() => onHoverChange?.(true)}
      onMouseLeave={() => onHoverChange?.(false)}
      className={`mx-auto w-max max-w-full bg-[linear-gradient(155deg,rgba(31,27,36,0.94),rgba(24,20,28,0.92))] border border-[#C4A265]/48 ${
        minimalWindowShell ? "px-1.5 py-0.5" : "px-2 py-1"
      } rounded-full shadow-[inset_0_1px_0_rgba(223,192,134,0.14),0_10px_28px_rgba(8,6,12,0.42)] flex items-center gap-0.5 z-50 transition-all duration-200 ease-out ${
        minimalWindowShell ? "cursor-default" : "cursor-move"
      } font-sans ${
        isControlsVisible
          ? "opacity-100 translate-y-0 scale-100 pointer-events-auto"
          : "opacity-0 translate-y-1.5 scale-95 pointer-events-none"
      }`}
    >
      {!minimalWindowShell && (
        <>
          <button type="button" onClick={onToggleKeyboard} className={keyboardOpen ? activeBtn : inactiveBtn} title="文字对话">
            <SpellbookIcon />
          </button>

          <div className="relative shrink-0">
            <button
              type="button"
              onClick={onToggleVoice}
              onContextMenu={(e) => {
                e.preventDefault();
                setShowVoiceMenu((prev) => !prev);
              }}
              className={voiceEnabled ? activeBtn : inactiveBtn}
              title="语音朗读 (左键开关，右键切换引擎)"
            >
              <VoiceIcon />
            </button>

            {showVoiceMenu && (
              <div
                ref={menuRef}
                className="absolute bottom-[44px] left-1/2 -translate-x-1/2 w-[196px] bg-[linear-gradient(160deg,rgba(31,27,36,0.98),rgba(23,19,27,0.98))] border border-[#C4A265]/46 rounded-2xl p-2 shadow-[0_14px_36px_rgba(8,6,12,0.55)] flex flex-col gap-1 z-50 text-left font-sans"
                data-no-drag
              >
                <div className="text-[11px] text-[#DFC086] px-2 py-1 border-b border-[#C4A265]/26 font-medium mb-0.5">
                  选择语音合成引擎
                </div>
                {ttsServices.length === 0 ? (
                  <div className="text-[11px] text-[#DDD6DF]/65 px-2 py-1">
                    无可用语音服务
                  </div>
                ) : (
                  ttsServices.map((service) => {
                    const isCurrent = service.service === ttsServiceIdForProvider(activeTtsProvider ?? "");
                    return (
                      <button
                        key={service.service}
                        type="button"
                        onClick={() => {
                          onSelectTtsProvider?.(getProviderNameForService(service.service));
                          setShowVoiceMenu(false);
                        }}
                        className={`w-full text-left px-2.5 py-1.5 rounded-xl text-[11px] font-medium transition-colors flex items-center justify-between ${
                          isCurrent
                            ? "bg-[#3B66B8]/32 text-[#7CC2F0]"
                            : "text-[#F5F0E8] hover:bg-[#C4A265]/18"
                        }`}
                      >
                        <div className="flex flex-col">
                          <span>{service.label}</span>
                          <span className="text-[10px] text-[#DDD6DF]/68">
                            {service.online ? "● 运行中" : "○ 未监听"}
                          </span>
                        </div>
                        {isCurrent && <span className="text-[11px] font-bold">✓</span>}
                      </button>
                    );
                  })
                )}
              </div>
            )}
          </div>

          <button type="button" onClick={onToggleMic} className={micActive ? `${baseBtn} bg-[#9E3B49] text-[#FAF7F2] shadow-[0_3px_10px_rgba(158,59,73,0.45)]` : inactiveBtn} title="语音输入 (麦克风)">
            <MicIcon />
          </button>
          <button type="button" onClick={onToggleCamera} className={cameraOpen ? subtleActiveBtn : inactiveBtn} title="摄像头">
            <CameraIcon />
          </button>
          {onToggleCloseEyes && (
            <button
              type="button"
              onClick={onToggleCloseEyes}
              className={closeEyes ? subtleActiveBtn : inactiveBtn}
              title={closeEyes ? "闭眼回避中 (点击恢复桌面感知)" : "闭眼回避 (暂停桌面感知)"}
            >
              <CloseEyesIcon />
            </button>
          )}
          {onToggleTheater && (
            <button
              type="button"
              onClick={onToggleTheater}
              className={theaterOpen ? activeBtn : inactiveBtn}
              title="妮可冒险谭 (互动冒险物语)"
            >
              <ChronicleBookIcon />
            </button>
          )}
          <button type="button" onClick={onToggleSettings} className={showSettings ? subtleActiveBtn : inactiveBtn} title="设置">
            <SettingsIcon />
          </button>

          <div className="mx-0.5 h-4 w-px shrink-0 bg-[#C4A265]/32" aria-hidden="true" />
        </>
      )}
      <WindowControls onQuit={onQuit} />
    </div>
  );
}
