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
      className={`w-full rounded-2xl bg-[#FAF8F4]/95 backdrop-blur-xl border border-[#23201D]/12 p-3 shadow-[0_10px_30px_rgba(28,24,20,0.13)] transition-all duration-300 font-sans ${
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
          className="flex-1 px-3.5 py-2 text-[13px] text-[#23201D] font-sans bg-[#F2EDE4]/90 border border-[#23201D]/10 rounded-xl focus:outline-none focus:ring-2 focus:ring-[#C96442]/30 focus:border-[#C96442]/60 placeholder-[#8C847A] transition-all"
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
          className="px-4 py-2 text-[13px] font-medium text-[#FAF8F4] bg-[#C96442] hover:bg-[#B85432] active:scale-[0.98] disabled:opacity-45 rounded-xl shadow-[0_2px_8px_rgba(201,100,66,0.28)] transition-all"
          disabled={!submissionPolicy.submitEnabled}
          onClick={onSend}
        >
          发送
        </button>
      </div>
      <div className="grid grid-cols-2 gap-2 mt-2.5">
        <button
          type="button"
          className="px-2.5 py-1.5 text-[11.5px] font-medium text-[#5C554D] hover:text-[#23201D] bg-[#F2EDE4]/70 hover:bg-[#EAE3D7] border border-[#23201D]/8 disabled:opacity-45 rounded-lg transition-colors"
          disabled={mediaBusy}
          onClick={() => onDesktopVision(false)}
        >
          看看桌面
        </button>
        <button
          type="button"
          className="px-2.5 py-1.5 text-[11.5px] font-medium text-[#B85432] hover:text-[#963E21] bg-[#C96442]/8 hover:bg-[#C96442]/14 border border-[#C96442]/20 disabled:opacity-45 rounded-lg transition-colors"
          disabled={mediaBusy}
          onClick={() => onDesktopVision(true)}
        >
          合影视野
        </button>
      </div>
    </div>
  );
}
