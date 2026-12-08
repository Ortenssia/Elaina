interface UserSpeechBubbleProps {
  bubbleVisible: boolean;
  bubbleText: string;
}

export default function UserSpeechBubble(props: UserSpeechBubbleProps) {
  const { bubbleVisible, bubbleText } = props;

  return (
    <div
      className={`relative w-full max-h-[82px] overflow-y-auto rounded-[16px] border border-[#C4A265]/42 bg-[linear-gradient(112deg,rgba(24,20,33,0.95)_0%,rgba(37,31,49,0.93)_100%)] px-4.5 py-2.5 shadow-[inset_0_1px_0_rgba(223,192,134,0.20),0_12px_28px_rgba(8,6,14,0.38)] transition-all duration-300 ${
        bubbleVisible ? "opacity-100 scale-100 translate-y-0 pointer-events-auto" : "opacity-0 scale-[0.97] -translate-y-2 pointer-events-none"
      }`}
    >
      {/* Recessed inner gilded hairline frame */}
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-[3.5px] rounded-[12.5px] border border-[#DFC086]/16"
      />
      {/* Delicate top-left & bottom-right filigree corner sparks */}
      <svg aria-hidden="true" viewBox="0 0 22 22" fill="none" className="pointer-events-none absolute top-[4px] left-[4px] w-4 h-4 text-[#DFC086]">
        <path d="M2 15 V6 C2 3.6 3.6 2 6 2 H15" stroke="currentColor" strokeWidth="0.9" strokeOpacity="0.58" />
        <circle cx="4.5" cy="4.5" r="0.95" fill="#7CC2F0" fillOpacity="0.82" />
      </svg>
      <svg aria-hidden="true" viewBox="0 0 22 22" fill="none" className="pointer-events-none absolute bottom-[4px] right-[4px] w-4 h-4 -scale-x-100 -scale-y-100 text-[#DFC086]">
        <path d="M2 15 V6 C2 3.6 3.6 2 6 2 H15" stroke="currentColor" strokeWidth="0.9" strokeOpacity="0.52" />
        <circle cx="4.5" cy="4.5" r="0.9" fill="#DFC086" fillOpacity="0.72" />
      </svg>
      <p className="relative font-serif text-[13.5px] font-normal leading-relaxed tracking-[0.015em] text-[#F6F1E7]">
        {bubbleText}
      </p>
    </div>
  );
}
