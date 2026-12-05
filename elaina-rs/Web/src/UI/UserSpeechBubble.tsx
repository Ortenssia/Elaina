interface UserSpeechBubbleProps {
  bubbleVisible: boolean;
  bubbleText: string;
}

export default function UserSpeechBubble(props: UserSpeechBubbleProps) {
  const { bubbleVisible, bubbleText } = props;

  return (
    <div
      className={`relative w-full max-h-[76px] overflow-y-auto rounded-2xl bg-[linear-gradient(90deg,rgba(29,25,36,0.92)_0%,rgba(45,39,51,0.88)_100%)] border border-[#C4A265]/38 px-4 py-2.5 shadow-[0_10px_26px_rgba(8,6,12,0.34)] transition-all duration-300 ${
        bubbleVisible ? "opacity-100 scale-100 translate-y-0 pointer-events-auto" : "opacity-0 scale-[0.97] -translate-y-2 pointer-events-none"
      }`}
    >
      <p className="font-sans text-[13.5px] font-normal leading-relaxed text-[#F5F0E8]">{bubbleText}</p>
      <div className="pointer-events-none absolute bottom-[16px] -right-[6px] h-3 w-3 rotate-45 border-t border-r border-[#C4A265]/38 bg-[rgba(41,35,47,0.92)]" />
    </div>
  );
}
