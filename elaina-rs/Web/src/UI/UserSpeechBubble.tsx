interface UserSpeechBubbleProps {
  bubbleVisible: boolean;
  bubbleText: string;
}

export default function UserSpeechBubble(props: UserSpeechBubbleProps) {
  const { bubbleVisible, bubbleText } = props;

  return (
    <div
      className={`relative w-full rounded-2xl bg-[#EFEBE3]/95 backdrop-blur-xl border border-[#23201D]/10 px-4 py-3 shadow-[0_6px_22px_rgba(28,24,20,0.10)] transition-all duration-300 ${
        bubbleVisible ? "opacity-100 scale-100 translate-y-0 pointer-events-auto" : "opacity-0 scale-[0.97] -translate-y-2 pointer-events-none"
      }`}
    >
      <p className="font-sans text-[13px] font-normal leading-relaxed text-[#2D2925]">{bubbleText}</p>
      <div className="pointer-events-none absolute bottom-[16px] -right-[6px] h-3 w-3 rotate-45 border-t border-r border-[#23201D]/10 bg-[#EFEBE3]/95" />
    </div>
  );
}
