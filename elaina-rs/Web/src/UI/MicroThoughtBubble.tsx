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
        className="pointer-events-none select-none absolute -top-2 left-1/2 -translate-x-1/2 z-30 px-3 py-1 rounded-full bg-[linear-gradient(155deg,rgba(235,240,247,0.72),rgba(218,226,238,0.64))] backdrop-blur-2xl border border-white/45 ring-1 ring-[#273550]/14 font-sans text-[11px] font-medium text-[#445064] shadow-[inset_0_1px_0_rgba(255,255,255,0.6),0_6px_18px_rgba(18,28,48,0.14)] whitespace-nowrap"
      >
        闭眼回避中 · 已暂停桌面感知
      </div>
    );
  }

  if (!text) return null;

  return (
    <div
      aria-live="polite"
      className="pointer-events-none select-none absolute top-1 left-1/2 -translate-x-1/2 z-30 max-w-[260px] px-3.5 py-1.5 rounded-2xl bg-[linear-gradient(155deg,rgba(235,240,247,0.74),rgba(218,226,238,0.66))] backdrop-blur-2xl border border-white/45 ring-1 ring-[#3B6CC4]/18 font-serif text-[12.5px] text-[#1A2130] shadow-[inset_0_1px_0_rgba(255,255,255,0.6),0_8px_22px_rgba(18,28,48,0.15)] text-center leading-snug animate-fadeInUp"
    >
      {text}
    </div>
  );
}
