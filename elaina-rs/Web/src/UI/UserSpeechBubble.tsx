interface UserSpeechBubbleProps {
  bubbleVisible: boolean;
  bubbleText: string;
}

export default function UserSpeechBubble(props: UserSpeechBubbleProps) {
  const { bubbleVisible, bubbleText } = props;

  return (
    <div
      className={`w-full bg-[var(--elaina-bg-deep)]/80 backdrop-blur-xl border border-[var(--elaina-border-glass)] p-4 rounded-2xl shadow-[0_8px_32px_rgba(0,0,0,0.4)] transition-all duration-500 transform ${
        bubbleVisible ? "opacity-100 scale-100 translate-y-0 pointer-events-auto" : "opacity-0 scale-95 -translate-y-4 pointer-events-none"
      }`}
    >
      <p className="text-[var(--elaina-text-muted)] text-[13px] font-medium leading-loose font-serif tracking-wide">{bubbleText}</p>
      {/* Small tail pointing down/right towards the chat panel */}
      <div className="absolute bottom-[20px] -right-[6px] w-3 h-3 bg-[var(--elaina-bg-deep)]/80 border-t border-r border-[var(--elaina-border-glass)] transform rotate-45 backdrop-blur-xl"></div>
    </div>
  );
}
