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
        className="pointer-events-none select-none absolute -top-2 left-1/2 -translate-x-1/2 z-30 px-3 py-1 rounded-full bg-[linear-gradient(160deg,rgba(244,247,252,0.96),rgba(234,240,248,0.95))] border border-[#3B6CC4]/22 font-sans text-[11.5px] font-medium text-[#3D4B63] shadow-[inset_0_1px_0_rgba(255,255,255,0.88),0_6px_18px_rgba(18,28,48,0.16)] whitespace-nowrap"
      >
        闭眼回避中 · 已暂停桌面感知
      </div>
    );
  }

  if (!text) return null;

  return (
    <div
      aria-live="polite"
      className="pointer-events-none select-none absolute top-1 left-1/2 -translate-x-1/2 z-30 max-w-[260px] px-3.5 py-1.5 rounded-2xl bg-[linear-gradient(160deg,rgba(244,247,252,0.96),rgba(234,240,248,0.95))] border border-[#3B6CC4]/24 font-serif text-[13px] text-[#161E2E] shadow-[inset_0_1px_0_rgba(255,255,255,0.88),0_8px_22px_rgba(18,28,48,0.16)] text-center leading-snug animate-fadeInUp"
    >
      {text}
    </div>
  );
}
