interface MicroThoughtBubbleProps {
  text?: string | null;
  closeEyes?: boolean;
  suppressed?: boolean;
}

/**
 * Non-intrusive L1 micro-thought & Close-Eyes status pill floating softly
 * above the companion in translucent Ashen Silver-Grey & Ruri-iro glass.
 */
export default function MicroThoughtBubble({
  text,
  closeEyes = false,
  suppressed = false,
}: MicroThoughtBubbleProps) {
  if (suppressed) return null;

  if (closeEyes) {
    return (
      <div
        aria-live="polite"
        className="pointer-events-none select-none absolute -top-2 left-1/2 -translate-x-1/2 z-30 px-3 py-1 rounded-full bg-[rgba(29,25,34,0.94)] border border-[#9E3B49]/55 font-sans text-[11.5px] font-medium text-[#F5C2CA] shadow-[0_8px_20px_rgba(8,6,12,0.42)] whitespace-nowrap"
      >
        闭眼回避中 · 已暂停桌面感知
      </div>
    );
  }

  if (!text) return null;

  return (
    <div
      aria-live="polite"
      className="pointer-events-none select-none absolute top-1 left-1/2 -translate-x-1/2 z-30 max-w-[260px] px-3.5 py-1.5 rounded-2xl bg-[rgba(29,25,34,0.94)] border border-[#C4A265]/46 font-serif text-[13px] text-[#F5F0E8] shadow-[0_8px_22px_rgba(8,6,12,0.42)] text-center leading-snug animate-fadeInUp"
    >
      {text}
    </div>
  );
}
