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
  const submissionPolicy = resolveChatSubmissionPolicy(submissionLocked);

  return (
    <div
      ref={panelRef}
      className={`w-full rounded-2xl bg-[linear-gradient(155deg,rgba(235,240,247,0.72),rgba(218,226,238,0.64))] backdrop-blur-2xl border border-white/45 ring-1 ring-[#273550]/14 p-3 shadow-[inset_0_1px_0_rgba(255,255,255,0.62),0_10px_28px_rgba(18,28,48,0.18),0_2px_6px_rgba(18,28,48,0.08)] transition-all duration-300 font-sans ${
        keyboardOpen ? "opacity-100 translate-y-0 scale-100 pointer-events-auto" : "opacity-0 translate-y-4 scale-[0.97] pointer-events-none"
      }`}
    >
      <div className="flex gap-2 items-center">
        <input
          ref={inputRef}
          tabIndex={keyboardOpen ? 0 : -1}
          id="companion-chat-input"
          name="companion_chat_input"
          type="text"
          className="flex-1 px-3.5 py-2 text-[13px] text-[#1A2130] font-sans bg-white/55 border border-[#273550]/14 rounded-xl focus:outline-none focus:ring-2 focus:ring-[#3B6CC4]/30 focus:border-[#3B6CC4]/65 placeholder-[#677388] transition-all"
          placeholder="和伊蕾娜聊聊..."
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
          className="px-4 py-2 text-[13px] font-medium text-[#F4F7FC] bg-[#3B6CC4]/90 hover:bg-[#315EB0] active:scale-[0.98] disabled:opacity-45 rounded-xl shadow-[inset_0_1px_0_rgba(255,255,255,0.28),0_3px_10px_rgba(59,108,196,0.32)] transition-all"
          disabled={!submissionPolicy.submitEnabled}
          onClick={onSend}
        >
          发送
        </button>
      </div>
      <div className="grid grid-cols-2 gap-2 mt-2.5">
        <button
          type="button"
          className="px-2.5 py-1.5 text-[11.5px] font-medium text-[#3B4558] hover:text-[#1A2130] bg-white/42 hover:bg-white/68 border border-[#273550]/12 disabled:opacity-45 rounded-lg transition-colors"
          disabled={mediaBusy}
          onClick={() => onDesktopVision(false)}
        >
          看看桌面
        </button>
        <button
          type="button"
          className="px-2.5 py-1.5 text-[11.5px] font-medium text-[#274F99] hover:text-[#1C3D7A] bg-[#3B6CC4]/13 hover:bg-[#3B6CC4]/22 border border-[#3B6CC4]/28 disabled:opacity-45 rounded-lg transition-colors"
          disabled={mediaBusy}
          onClick={() => onDesktopVision(true)}
        >
          合影视野
        </button>
      </div>
    </div>
  );
}
