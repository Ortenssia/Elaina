import { useEffect, useRef } from "react";
import { syncRenderObject } from "../Renderer/RenderObjectSync";
import { followLatestBubbleText } from "../Service/bubbleScroll";

export interface CompanionSpeechStopAction {
  kind: "polite_stop";
  requestedAt: number;
}

interface SpeechBubbleProps {
  onHide?: () => void;
  onStopAudio?: (action: CompanionSpeechStopAction) => void;
  hasActiveAudio?: boolean;
  bubbleVisible: boolean;
  bubbleText: string;
  subtitleText?: string;
  actionText?: string;
}

export default function SpeechBubble(props: SpeechBubbleProps) {
  const { bubbleVisible, bubbleText, subtitleText, actionText, onHide, onStopAudio, hasActiveAudio } = props;
  const actionLabel = labelForAction(actionText ?? "none");
  const bubbleRef = useRef<HTMLDivElement | null>(null);
  const textScrollRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const textScroll = textScrollRef.current;
    if (!bubbleVisible || !textScroll) return;
    followLatestBubbleText(textScroll);
  }, [bubbleText, subtitleText, bubbleVisible]);

  useEffect(() => {
    const bubbleEl = bubbleRef.current;
    if (!bubbleEl) return;

    const updateBounds = () => {
      const rect = bubbleEl.getBoundingClientRect();
      const bounds = {
        x: rect.left,
        y: rect.top,
        width: rect.width,
        height: rect.height,
      };
      syncRenderObject(
        "renderer.bubble",
        bubbleVisible,
        50,
        bubbleVisible ? bounds : null,
        bubbleVisible
          ? [
              {
                id: "bubble_body",
                bounds,
                behavior: "interactive",
              },
            ]
          : [],
      );
    };

    updateBounds();

    let intervalId: number | undefined;
    if (bubbleVisible) {
      intervalId = window.setInterval(updateBounds, 250);
    }

    return () => {
      if (intervalId) clearInterval(intervalId);
      syncRenderObject("renderer.bubble", false, 50, null, []);
    };
  }, [bubbleVisible]);

  return (
    <div
      ref={bubbleRef}
      className={`relative w-full max-h-[min(70vh,38rem)] bg-[var(--elaina-bg-glass)] backdrop-blur-3xl border border-[var(--elaina-border-glass)] p-5 rounded-3xl shadow-[0_8px_32px_rgba(0,0,0,0.6),inset_0_0_16px_rgba(196,168,245,0.1)] transition-all duration-500 transform ${
        bubbleVisible ? "opacity-100 scale-100 translate-y-0 pointer-events-auto animate-cosmicAura" : "opacity-0 scale-95 -translate-y-4 pointer-events-none"
      }`}
    >
      <div
        ref={textScrollRef}
        className="max-h-[min(52vh,30rem)] min-h-0 overflow-y-auto overscroll-contain pr-2 scrollbar-thin scrollbar-thumb-[var(--elaina-primary)]"
      >
        <p className="whitespace-pre-wrap break-words text-[var(--elaina-text-main)] text-[13px] font-semibold leading-loose font-serif tracking-wide drop-shadow-[0_2px_4px_rgba(0,0,0,0.5)]">
          {bubbleText}
        </p>
        {subtitleText && (
          <p className="mt-2 whitespace-pre-wrap break-words text-[var(--elaina-text-muted)] text-[11px] font-normal leading-relaxed drop-shadow-[0_1px_2px_rgba(0,0,0,0.3)]">
            {subtitleText}
          </p>
        )}
      </div>
      {actionLabel && (
        <div className="mt-3 inline-flex max-w-full rounded-full border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/80 px-3 py-1 text-[11px] font-semibold text-[var(--elaina-gold)] shadow-[0_0_8px_var(--elaina-gold-glow)]">
          {actionLabel}
        </div>
      )}
      {(onHide || hasActiveAudio || onStopAudio) && (
        <div className="absolute -top-3 -right-3 flex items-center gap-2">
          {onHide && (
            <button
              onClick={(e) => {
                e.stopPropagation();
                onHide();
              }}
              title="隐藏气泡"
              aria-label="隐藏当前气泡"
              className="p-1.5 rounded-full bg-[var(--elaina-bg-deep)] border border-[var(--elaina-border-glass)] text-[var(--elaina-text-muted)] hover:text-white hover:bg-[var(--elaina-primary)]/80 transition-all shadow-md"
            >
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round">
                <path d="M6 12h12" />
              </svg>
            </button>
          )}
          {(hasActiveAudio || onStopAudio) && (
            <button
              onClick={(e) => {
                e.stopPropagation();
                onStopAudio?.({ kind: "polite_stop", requestedAt: Date.now() });
              }}
              title="婉拒 (停止当前语音及动画)"
              aria-label="婉拒并停止当前语音"
              className={`p-1.5 rounded-full bg-[var(--elaina-bg-deep)] border border-[var(--elaina-border-glass)] text-[var(--elaina-text-muted)] hover:text-white hover:bg-red-500/80 transition-all shadow-md ${!hasActiveAudio ? "opacity-0 pointer-events-none" : "opacity-100 pointer-events-auto"}`}
            >
              <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="6" width="12" height="12" /></svg>
            </button>
          )}
        </div>
      )}
      {/* Small tail pointing to Elaina */}
      <div className="absolute top-[40px] -right-[6px] w-3 h-3 bg-[var(--elaina-bg-glass)] border-t border-r border-[var(--elaina-border-glass)] transform rotate-45 backdrop-blur-2xl"></div>
    </div>
  );
}

function labelForAction(actionText: string) {
  const firstAction = actionText.split(",").map((item) => item.trim()).find(Boolean) ?? "none";
  const labels: Record<string, string> = {
    raise_chin: "得意地扬起下巴",
    smile_proud: "露出得意的笑容",
    puff_cheek: "鼓起脸颊",
    pout: "有点不满",
    wink: "轻轻眨眼",
    nod: "点了点头",
    none: "",
  };
  return labels[firstAction] ?? firstAction.replace(/[_-]/g, " ");
}
