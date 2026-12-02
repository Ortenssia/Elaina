interface UserSpeechBubbleProps {
  bubbleVisible: boolean;
  bubbleText: string;
}

export default function UserSpeechBubble(props: UserSpeechBubbleProps) {
  const { bubbleVisible, bubbleText } = props;

  return (
    <div
      className={`relative w-full max-h-[76px] overflow-y-auto rounded-2xl bg-[linear-gradient(155deg,rgba(222,232,246,0.74),rgba(206,220,240,0.66))] backdrop-blur-2xl border border-white/45 ring-1 ring-[#3B6CC4]/18 px-4 py-2.5 shadow-[inset_0_1px_0_rgba(255,255,255,0.58),0_8px_22px_rgba(18,28,48,0.14)] transition-all duration-300 ${
        bubbleVisible ? "opacity-100 scale-100 translate-y-0 pointer-events-auto" : "opacity-0 scale-[0.97] -translate-y-2 pointer-events-none"
      }`}
    >
      <p className="font-sans text-[13px] font-normal leading-relaxed text-[#1B2538]">{bubbleText}</p>
      <div className="pointer-events-none absolute bottom-[16px] -right-[6px] h-3 w-3 rotate-45 border-t border-r border-white/50 bg-[rgba(214,226,243,0.74)]" />
    </div>
  );
}
