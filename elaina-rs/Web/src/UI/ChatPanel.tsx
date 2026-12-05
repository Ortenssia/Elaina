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
      className={`group w-full rounded-xl bg-[linear-gradient(90deg,rgba(24,20,30,0.88)_0%,rgba(32,27,38,0.78)_82%,rgba(32,27,38,0.20)_100%)] px-3 pt-2 pb-1.5 shadow-[0_12px_30px_rgba(8,6,12,0.34)] transition-all duration-300 font-sans ${
        keyboardOpen ? "opacity-100 translate-y-0 scale-100 pointer-events-auto" : "opacity-0 translate-y-4 scale-[0.97] pointer-events-none"
      }`}
    >
      <div className="flex gap-2.5 items-center pb-1">
        <span className="shrink-0 text-[#C4A265] transition-transform duration-300 group-focus-within:-rotate-12" aria-hidden="true">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7">
            <path d="M20.24 12.24a6 6 0 0 0-8.49-8.49L5 10.5V19h8.5z" />
            <line x1="16" y1="8" x2="2" y2="22" />
          </svg>
        </span>
        <input
          ref={inputRef}
          tabIndex={keyboardOpen ? 0 : -1}
          id="companion-chat-input"
          name="companion_chat_input"
          type="text"
          className="flex-1 bg-transparent py-1 text-[13.5px] text-[#F5F0E8] font-sans placeholder-[#DDD6DF]/55 focus:outline-none transition-all"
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
          className="px-3.5 py-1 text-[12px] font-serif font-medium text-[#F5F0E8] bg-[#9E3B49]/90 hover:bg-[#9E3B49] active:scale-95 disabled:opacity-45 rounded-full border border-[#DFC086]/45 shadow-[0_4px_12px_rgba(158,59,73,0.32)] transition-all cursor-pointer"
          disabled={!submissionPolicy.submitEnabled}
          onClick={onSend}
        >
          落墨
        </button>
      </div>

      {/* Robe-sleeve geometric single-hairline lozenge trim */}
      <svg className="w-full h-2.5 text-[#C4A265]" viewBox="0 0 520 10" preserveAspectRatio="none" aria-hidden="true">
        <line x1="0" y1="5" x2="228" y2="5" stroke="currentColor" strokeWidth="1" strokeOpacity="0.52" />
        <polygon points="240,5 245,1.5 250,5 245,8.5" stroke="currentColor" strokeWidth="1" fill="none" />
        <polygon points="260,5 266,1 272,5 266,9" stroke="#7CC2F0" strokeWidth="1.1" fill="none" />
        <polygon points="282,5 287,1.5 292,5 287,8.5" stroke="currentColor" strokeWidth="1" fill="none" />
        <line x1="304" y1="5" x2="520" y2="5" stroke="currentColor" strokeWidth="1" strokeOpacity="0.52" />
      </svg>

      <div className="flex items-center gap-1.5 mt-1">
        <button
          type="button"
          className="px-3 py-1 text-[11px] font-medium text-[#DDD6DF]/85 hover:text-[#DFC086] bg-[#231F27]/84 hover:bg-[#8E526B]/55 border border-[#C4A265]/32 disabled:opacity-45 rounded-full transition-colors cursor-pointer"
          disabled={mediaBusy}
          onClick={() => onDesktopVision(false)}
        >
          看看桌面
        </button>
        <button
          type="button"
          className="px-3 py-1 text-[11px] font-medium text-[#7CC2F0] hover:text-[#F5F0E8] bg-[#231F27]/84 hover:bg-[#3B66B8]/65 border border-[#7CC2F0]/38 disabled:opacity-45 rounded-full transition-colors cursor-pointer"
          disabled={mediaBusy}
          onClick={() => onDesktopVision(true)}
        >
          合影视野
        </button>
      </div>
    </div>
  );
}
