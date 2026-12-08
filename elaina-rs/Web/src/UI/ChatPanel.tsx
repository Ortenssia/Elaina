import { useEffect, useRef } from "react";
import { isComposingKey } from "../Service/companionKeys";
import { resolveChatSubmissionPolicy } from "../Service/chatSubmissionPolicy";

interface ChatPanelProps {
  panelRef?: React.RefObject<HTMLDivElement | null>;
  keyboardOpen: boolean;
  inputText: string;
  submissionLocked: boolean;
  mediaBusy: boolean;
  onInputChange: (value: string) => void;
  onRecallInput?: (direction: -1 | 1) => void;
  onSend: () => void;
  onDesktopVision: (withMascot: boolean) => void;
}

export default function ChatPanel(props: ChatPanelProps) {
  const { panelRef, keyboardOpen, inputText, submissionLocked, mediaBusy, onInputChange, onRecallInput, onSend, onDesktopVision } = props;
  const inputRef = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (keyboardOpen) inputRef.current?.focus({ preventScroll: true });
    else inputRef.current?.blur();
  }, [keyboardOpen]);

  useEffect(() => {
    if (!keyboardOpen) return;
    const handleWindowFocus = () => {
      inputRef.current?.focus({ preventScroll: true });
    };
    window.addEventListener("focus", handleWindowFocus);
    return () => window.removeEventListener("focus", handleWindowFocus);
  }, [keyboardOpen]);
  const submissionPolicy = resolveChatSubmissionPolicy(submissionLocked);

  return (
    <div
      ref={panelRef}
      className={`group relative w-full overflow-hidden rounded-[18px] border border-[#C4A265]/42 bg-[radial-gradient(ellipse_at_14%_10%,rgba(77,81,147,0.22)_0%,transparent_54%),linear-gradient(122deg,rgba(24,20,33,0.95)_0%,rgba(31,26,41,0.91)_74%,rgba(28,23,36,0.84)_100%)] px-4 pt-2.5 pb-2.5 shadow-[inset_0_1px_0_rgba(223,192,134,0.22),0_14px_34px_rgba(8,6,14,0.44)] transition-all duration-300 font-sans ${
        keyboardOpen ? "opacity-100 translate-y-0 scale-100 pointer-events-auto" : "opacity-0 translate-y-4 scale-[0.97] pointer-events-none"
      }`}
    >
      {/* Recessed inner gilded hairline frame */}
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-[3.5px] rounded-[14.5px] border border-[#DFC086]/16"
      />
      {/* Corner filigree scrollwork */}
      <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" className="pointer-events-none absolute top-[4px] left-[4px] w-4.5 h-4.5 text-[#DFC086]">
        <path d="M2 18 V7 C2 4 4 2 7 2 H18" stroke="currentColor" strokeWidth="0.95" strokeOpacity="0.6" />
        <circle cx="4.8" cy="4.8" r="1" fill="#7CC2F0" fillOpacity="0.85" />
      </svg>
      <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" className="pointer-events-none absolute top-[4px] right-[4px] w-4.5 h-4.5 -scale-x-100 text-[#DFC086]">
        <path d="M2 18 V7 C2 4 4 2 7 2 H18" stroke="currentColor" strokeWidth="0.95" strokeOpacity="0.54" />
        <circle cx="4.8" cy="4.8" r="0.95" fill="#DFC086" fillOpacity="0.72" />
      </svg>
      <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" className="pointer-events-none absolute bottom-[4px] left-[4px] w-4.5 h-4.5 -scale-y-100 text-[#DFC086]">
        <path d="M2 18 V7 C2 4 4 2 7 2 H18" stroke="currentColor" strokeWidth="0.95" strokeOpacity="0.52" />
      </svg>
      <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" className="pointer-events-none absolute bottom-[4px] right-[4px] w-4.5 h-4.5 -scale-x-100 -scale-y-100 text-[#DFC086]">
        <path d="M2 18 V7 C2 4 4 2 7 2 H18" stroke="currentColor" strokeWidth="0.95" strokeOpacity="0.52" />
        <circle cx="4.8" cy="4.8" r="0.95" fill="#7CC2F0" fillOpacity="0.76" />
      </svg>

      <div className="relative flex gap-2.5 items-center pb-1">
        <span className="shrink-0 text-[#DFC086] transition-transform duration-300 group-focus-within:-rotate-12" aria-hidden="true">
          <svg width="17" height="17" viewBox="0 0 24 24" fill="none">
            <path d="M19.8 4.2 C15.2 4.6 11.1 7.6 8.6 12.6 L7.2 16.8 L11.4 15.4 C16.4 12.9 19.4 8.8 19.8 4.2 Z" stroke="currentColor" strokeWidth="1.35" strokeLinejoin="round" fill="currentColor" fillOpacity="0.14" />
            <path d="M18.6 5.4 L5.2 18.8" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
            <circle cx="17.2" cy="17.2" r="2.1" stroke="currentColor" strokeWidth="1.1" fill="#3B66B8" fillOpacity="0.6" />
            <circle cx="17.2" cy="17.2" r="0.8" fill="#7CC2F0" />
          </svg>
        </span>
        <input
          ref={inputRef}
          tabIndex={keyboardOpen ? 0 : -1}
          id="companion-chat-input"
          name="companion_chat_input"
          type="text"
          className="flex-1 bg-transparent py-1 text-[13.5px] text-[#F6F1E7] font-serif placeholder-[#CFC8DB]/56 focus:outline-none transition-all"
          placeholder="在此轻语，按 Enter 如落墨般送达..."
          value={inputText}
          disabled={!submissionPolicy.inputEditable}
          onChange={(e) => onInputChange(e.target.value)}
          onKeyDown={(e) => {
            if (isComposingKey(e.nativeEvent)) return;
            if (!e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey
              && (e.key === "ArrowUp" || e.key === "ArrowDown") && onRecallInput) {
              e.preventDefault();
              e.stopPropagation();
              onRecallInput(e.key === "ArrowUp" ? -1 : 1);
            } else if (e.key === "Enter" && !e.repeat && submissionPolicy.submitEnabled) {
              e.preventDefault();
              onSend();
            }
          }}
        />
        <button
          type="button"
          style={{ fontFamily: "var(--font-display)" }}
          className="px-3.5 py-1 text-[12px] font-medium tracking-[0.12em] text-[#FAF4EC] bg-[linear-gradient(155deg,#A84252_0%,#893140_100%)] hover:brightness-110 active:scale-95 disabled:opacity-45 rounded-full border border-[#DFC086]/52 shadow-[inset_0_1px_0_rgba(255,236,214,0.22),0_4px_12px_rgba(158,59,73,0.34)] transition-all cursor-pointer"
          disabled={!submissionPolicy.submitEnabled}
          onClick={onSend}
        >
          落墨
        </button>
      </div>

      {/* Ornamental star & lozenge hairline divider */}
      <svg className="relative w-full h-2.5 text-[#C4A265]" viewBox="0 0 520 10" preserveAspectRatio="none" aria-hidden="true">
        <line x1="0" y1="5" x2="226" y2="5" stroke="currentColor" strokeWidth="0.85" strokeOpacity="0.42" />
        <polygon points="238,5 243,2 248,5 243,8" stroke="currentColor" strokeWidth="0.9" fill="none" strokeOpacity="0.72" />
        <polygon points="256,5 260,1.2 264,5 260,8.8" stroke="#DFC086" strokeWidth="0.9" fill="#7CC2F0" fillOpacity="0.55" />
        <polygon points="272,5 277,2 282,5 277,8" stroke="currentColor" strokeWidth="0.9" fill="none" strokeOpacity="0.72" />
        <line x1="294" y1="5" x2="520" y2="5" stroke="currentColor" strokeWidth="0.85" strokeOpacity="0.42" />
      </svg>

      <div className="relative flex items-center gap-1.5 mt-1">
        <button
          type="button"
          style={{ fontFamily: "var(--font-display)" }}
          className="inline-flex items-center gap-1.5 px-3 py-1 text-[11px] tracking-[0.06em] text-[#DFD8E8] hover:text-[#F4DEAF] bg-[#241E2E]/84 hover:bg-[#C4A265]/18 border border-[#C4A265]/30 hover:border-[#DFC086]/50 disabled:opacity-45 rounded-full transition-colors cursor-pointer"
          disabled={mediaBusy}
          onClick={() => onDesktopVision(false)}
        >
          <span className="text-[#DFC086]/85" aria-hidden="true">✦</span>
          看看桌面
        </button>
        <button
          type="button"
          style={{ fontFamily: "var(--font-display)" }}
          className="inline-flex items-center gap-1.5 px-3 py-1 text-[11px] tracking-[0.06em] text-[#9ED1F6] hover:text-[#F6F1E7] bg-[#241E2E]/84 hover:bg-[#3B66B8]/38 border border-[#7CC2F0]/36 hover:border-[#7CC2F0]/60 disabled:opacity-45 rounded-full transition-colors cursor-pointer"
          disabled={mediaBusy}
          onClick={() => onDesktopVision(true)}
        >
          <span className="text-[#7CC2F0]" aria-hidden="true">❖</span>
          合影视野
        </button>
      </div>
    </div>
  );
}
