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
  onOpenHistory: () => void;
}

export default function ChatPanel(props: ChatPanelProps) {
  const { panelRef, keyboardOpen, inputText, submissionLocked, mediaBusy, onInputChange, onRecallInput, onSend, onDesktopVision, onOpenHistory } = props;
  const inputRef = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (keyboardOpen) inputRef.current?.focus({ preventScroll: true });
    else inputRef.current?.blur();
  }, [keyboardOpen]);
  const submissionPolicy = resolveChatSubmissionPolicy(submissionLocked);

  return (
    <div
      ref={panelRef}
      className={`w-full bg-[var(--elaina-bg-glass)] backdrop-blur-xl border border-[var(--elaina-border-glass)] p-3 rounded-[24px] shadow-[0_8px_32px_rgba(0,0,0,0.5)] transition-all duration-500 transform ${
        keyboardOpen ? "opacity-100 translate-y-0 scale-100 mb-2 pointer-events-auto" : "opacity-0 translate-y-6 scale-95 pointer-events-none"
      }`}
    >
      <div className="flex gap-2 items-center">
        <input
          ref={inputRef}
          tabIndex={keyboardOpen ? 0 : -1}
          id="companion-chat-input"
          name="companion_chat_input"
          type="text"
          className="flex-1 px-4 py-2 text-[13px] text-[var(--elaina-text-main)] font-serif bg-[var(--elaina-bg-deep)] border border-[var(--elaina-border-glass)] rounded-2xl focus:outline-none focus:ring-2 focus:ring-[var(--elaina-primary)] focus:border-[var(--elaina-primary)] focus:shadow-[0_0_15px_var(--elaina-purple-glow)] placeholder-[var(--elaina-text-muted)] shadow-inner transition-all duration-300"
          placeholder="和灰之魔女搭话吧..."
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
          className="px-4 py-2 text-[13px] font-bold text-white bg-gradient-to-r from-[var(--elaina-primary)] to-[var(--elaina-primary-light)] hover:opacity-90 active:scale-95 disabled:opacity-50 disabled:scale-100 rounded-2xl shadow-[0_4px_12px_rgba(124,92,191,0.4)] hover:shadow-[0_4px_16px_var(--elaina-purple-glow)] transition-all font-serif tracking-widest hover:scale-105"
          disabled={!submissionPolicy.submitEnabled}
          onClick={onSend}
        >
          诉说
        </button>
      </div>
      <div className="grid grid-cols-3 gap-2 mt-3">
        <button
          className="px-2 py-1.5 text-[11px] font-semibold text-[var(--elaina-text-muted)] hover:text-white bg-[var(--elaina-bg-deep)] hover:bg-gradient-to-b hover:from-[var(--elaina-bg-surface)] hover:to-[var(--elaina-bg-deep)] border border-[var(--elaina-border-glass)] hover:border-indigo-400/50 disabled:opacity-50 rounded-xl transition-all font-serif hover:shadow-[0_0_8px_var(--elaina-indigo-glow)]"
          disabled={mediaBusy}
          onClick={() => onDesktopVision(false)}
        >
          探知视野
        </button>
        <button
          className="px-2 py-1.5 text-[11px] font-semibold text-[var(--elaina-gold)] hover:text-[#fffdeb] bg-[var(--elaina-bg-deep)] hover:bg-gradient-to-b hover:from-[var(--elaina-bg-surface)] hover:to-[var(--elaina-bg-deep)] border border-[var(--elaina-border-glass)] hover:border-[var(--elaina-gold)] hover:shadow-[0_0_12px_var(--elaina-gold-glow)] disabled:opacity-50 rounded-xl transition-all font-serif"
          disabled={mediaBusy}
          onClick={() => onDesktopVision(true)}
        >
          魔女视野
        </button>
        <button
          className="px-2 py-1.5 text-[11px] font-semibold text-[#c4a8f5] hover:text-white bg-[var(--elaina-bg-deep)] hover:bg-gradient-to-b hover:from-[var(--elaina-bg-surface)] hover:to-[var(--elaina-bg-deep)] border border-[var(--elaina-border-glass)] hover:border-[#c4a8f5] hover:shadow-[0_0_12px_rgba(196,168,245,0.6)] rounded-xl transition-all font-serif"
          onClick={onOpenHistory}
        >
          星屑之忆
        </button>
      </div>
    </div>
  );
}
