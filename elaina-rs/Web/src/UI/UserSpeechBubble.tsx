interface UserSpeechBubbleProps {
  bubbleVisible: boolean;
  bubbleText: string;
}

export default function UserSpeechBubble(props: UserSpeechBubbleProps) {
  const { bubbleVisible, bubbleText } = props;

  return (
    <div
      className={`w-full bg-[#211932]/95 backdrop-blur-md border border-indigo-300/40 p-4 rounded-2xl shadow-[0_8px_32px_rgba(0,0,0,0.6)] hover:scale-[1.02] hover:shadow-[0_12px_40px_rgba(99,102,241,0.2)] transition-all duration-500 transform ${
        bubbleVisible ? "opacity-100 scale-100 translate-y-0 pointer-events-auto" : "opacity-0 scale-95 -translate-y-4 pointer-events-none"
      }`}
    >
      <p className="text-[#f8fafc] text-[13px] font-medium leading-loose font-serif tracking-wide">{bubbleText}</p>
      {/* Small tail pointing down/right towards the chat panel */}
      <div className="absolute bottom-[20px] -right-[6px] w-3 h-3 bg-[#211932]/95 border-t border-r border-indigo-300/40 transform rotate-45 backdrop-blur-md"></div>
    </div>
  );
}
