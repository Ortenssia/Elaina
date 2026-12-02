interface UserSpeechBubbleProps {
  bubbleVisible: boolean;
  bubbleText: string;
}

export default function UserSpeechBubble(props: UserSpeechBubbleProps) {
  const { bubbleVisible, bubbleText } = props;

  return (
    <div
      className={`relative w-full max-h-[76px] overflow-y-auto rounded-2xl bg-[linear-gradient(160deg,rgba(232,240,252,0.97),rgba(221,232,248,0.96))] border border-[#3B6CC4]/24 px-4 py-2.5 shadow-[inset_0_1px_0_rgba(255,255,255,0.88),0_10px_26px_rgba(18,28,48,0.16)] transition-all duration-300 ${
        bubbleVisible ? "opacity-100 scale-100 translate-y-0 pointer-events-auto" : "opacity-0 scale-[0.97] -translate-y-2 pointer-events-none"
      }`}
    >
      <p className="font-sans text-[13.5px] font-normal leading-relaxed text-[#162134]">{bubbleText}</p>
      <div className="pointer-events-none absolute bottom-[16px] -right-[6px] h-3 w-3 rotate-45 border-t border-r border-[#3B6CC4]/24 bg-[rgba(227,236,250,0.97)]" />
    </div>
  );
}
