interface MicroThoughtBubbleProps {
  text?: string | null;
  closeEyes?: boolean;
  suppressed?: boolean;
}

/**
 * Non-intrusive L1 micro-thought & Close-Eyes status indicator floating softly
 * above the companion. Always pointer-events-none so it never blocks work.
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
        className="pointer-events-none select-none absolute -top-2 left-1/2 -translate-x-1/2 z-30 px-3 py-1 rounded-full bg-[var(--elaina-bg-glass)]/85 backdrop-blur-md border border-[var(--elaina-border-glass)] text-[11px] text-[var(--elaina-text-muted)] shadow-lg whitespace-nowrap tracking-wide"
      >
        闭眼回避中 · 已暂停桌面感知
      </div>
    );
  }

  if (!text) return null;

  return (
    <div
      aria-live="polite"
      className="pointer-events-none select-none absolute top-2 left-1/2 -translate-x-1/2 z-30 max-w-[260px] px-3.5 py-1.5 rounded-2xl bg-[var(--elaina-bg-glass)]/85 backdrop-blur-md border border-[var(--elaina-border-glass)] text-[12px] text-[var(--elaina-text-main)] shadow-[0_6px_24px_rgba(0,0,0,0.35)] text-center leading-snug animate-fadeIn"
    >
      {text}
    </div>
  );
}
