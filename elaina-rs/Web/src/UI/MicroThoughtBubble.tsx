interface MicroThoughtBubbleProps {
  text?: string | null;
  closeEyes?: boolean;
  suppressed?: boolean;
}

/**
 * Non-intrusive L1 micro-thought & Close-Eyes status pill floating softly
 * above the companion in warm alabaster paper style.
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
        className="pointer-events-none select-none absolute -top-2 left-1/2 -translate-x-1/2 z-30 px-3 py-1 rounded-full bg-[#FAF8F4]/92 backdrop-blur-md border border-[#23201D]/12 font-sans text-[11px] font-medium text-[#6F685F] shadow-[0_6px_18px_rgba(28,24,20,0.10)] whitespace-nowrap"
      >
        闭眼回避中 · 已暂停桌面感知
      </div>
    );
  }

  if (!text) return null;

  return (
    <div
      aria-live="polite"
      className="pointer-events-none select-none absolute top-1 left-1/2 -translate-x-1/2 z-30 max-w-[260px] px-3.5 py-1.5 rounded-2xl bg-[#FAF8F4]/94 backdrop-blur-md border border-[#23201D]/12 font-serif text-[12.5px] text-[#23201D] shadow-[0_6px_22px_rgba(28,24,20,0.12)] text-center leading-snug animate-fadeInUp"
    >
      {text}
    </div>
  );
}
