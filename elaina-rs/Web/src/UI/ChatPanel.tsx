interface ChatPanelProps {
  panelRef?: React.RefObject<HTMLDivElement | null>;
  keyboardOpen: boolean;
  inputText: string;
  inputDisabled: boolean;
  mediaBusy: boolean;
  onInputChange: (value: string) => void;
  onSend: () => void;
  onDesktopVision: (withMascot: boolean) => void;
  onOpenHistory: () => void;
}

export default function ChatPanel(props: ChatPanelProps) {
  const { panelRef, keyboardOpen, inputText, inputDisabled, mediaBusy, onInputChange, onSend, onDesktopVision, onOpenHistory } = props;

  return (
    <div
      ref={panelRef}
      className={`w-full bg-[var(--elaina-bg-glass)] backdrop-blur-xl border border-[var(--elaina-border-glass)] p-3 rounded-[24px] shadow-[0_8px_32px_rgba(0,0,0,0.5)] transition-all duration-500 transform ${
        keyboardOpen ? "opacity-100 translate-y-0 scale-100 mb-2 pointer-events-auto" : "opacity-0 translate-y-6 scale-95 pointer-events-none"
      }`}
    >
      <div className="flex gap-2 items-center">
        <input
          type="text"
          className="flex-1 px-4 py-2 text-[13px] text-[var(--elaina-text-main)] font-serif bg-[var(--elaina-bg-deep)] border border-[var(--elaina-border-glass)] rounded-2xl focus:outline-none focus:ring-1 focus:ring-[var(--elaina-primary)] focus:border-[var(--elaina-primary)] placeholder-[var(--elaina-text-muted)] shadow-inner transition-colors"
          placeholder="和灰之魔女搭话吧..."
          value={inputText}
          disabled={inputDisabled}
          onChange={(e) => onInputChange(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && onSend()}
        />
        <button
          className="px-4 py-2 text-[13px] font-bold text-white bg-gradient-to-r from-[var(--elaina-primary)] to-[var(--elaina-primary-light)] hover:opacity-90 active:scale-95 disabled:opacity-50 disabled:scale-100 rounded-2xl shadow-[0_4px_12px_rgba(124,92,191,0.4)] transition-all font-serif tracking-widest"
          disabled={inputDisabled}
          onClick={onSend}
        >
          诉说
        </button>
      </div>
      <div className="grid grid-cols-3 gap-2 mt-3">
        <button
          className="px-2 py-1.5 text-[11px] font-semibold text-[var(--elaina-text-muted)] hover:text-[var(--elaina-text-main)] bg-[var(--elaina-bg-deep)] hover:bg-[var(--elaina-bg-surface)] border border-[var(--elaina-border-glass)] disabled:opacity-50 rounded-xl transition-all font-serif"
          disabled={mediaBusy}
          onClick={() => onDesktopVision(false)}
        >
          探知视野
        </button>
        <button
          className="px-2 py-1.5 text-[11px] font-semibold text-[var(--elaina-gold)] hover:text-white bg-[var(--elaina-bg-deep)] hover:bg-[var(--elaina-bg-surface)] border border-[var(--elaina-border-glass)] hover:border-[var(--elaina-gold)] hover:shadow-[0_0_8px_var(--elaina-gold-glow)] disabled:opacity-50 rounded-xl transition-all font-serif"
          disabled={mediaBusy}
          onClick={() => onDesktopVision(true)}
        >
          魔女视野
        </button>
        <button
          className="px-2 py-1.5 text-[11px] font-semibold text-[#c4a8f5] hover:text-white bg-[var(--elaina-bg-deep)] hover:bg-[var(--elaina-bg-surface)] border border-[var(--elaina-border-glass)] hover:border-[#c4a8f5] hover:shadow-[0_0_8px_rgba(196,168,245,0.6)] rounded-xl transition-all font-serif"
          onClick={onOpenHistory}
        >
          星屑之忆
        </button>
      </div>
    </div>
  );
}
