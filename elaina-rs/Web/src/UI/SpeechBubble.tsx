import { useEffect, useRef } from "react";
import { syncRenderObject } from "../Renderer/RenderObjectSync";
import { followLatestBubbleText } from "../Service/bubbleScroll";
import { localizedMotionLabel } from "../Service/motionLabels";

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
  const actionLabel = localizedMotionLabel(actionText ?? "none");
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
      className={`relative w-full max-h-[min(66vh,34rem)] rounded-2xl bg-[#FAF8F4]/95 backdrop-blur-xl border border-[#23201D]/12 px-5 pt-3.5 pb-4 shadow-[0_10px_32px_rgba(28,24,20,0.14),0_2px_6px_rgba(28,24,20,0.06)] transition-all duration-300 ${
        bubbleVisible ? "opacity-100 scale-100 translate-y-0 pointer-events-auto" : "opacity-0 scale-[0.97] -translate-y-2 pointer-events-none"
      }`}
    >
      {/* Crisp sans editorial header: speaker name + compact non-overlapping controls */}
      <div className="mb-2 flex items-center justify-between gap-2 border-b border-[#23201D]/8 pb-1.5 font-sans">
        <div className="flex items-center gap-1.5">
          <span className="h-1.5 w-1.5 rounded-full bg-[#C96442]" />
          <span className="text-[11px] font-medium tracking-wide text-[#6F685F]">伊蕾娜</span>
          {actionLabel && (
            <span className="rounded-full bg-[#C96442]/10 px-2 py-0.5 text-[10px] font-medium text-[#B85432]">
              {actionLabel}
            </span>
          )}
        </div>
        <div className="flex items-center gap-1">
          {(hasActiveAudio || onStopAudio) && (
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                onStopAudio?.({ kind: "polite_stop", requestedAt: Date.now() });
              }}
              title="婉拒 (停止当前语音及动画)"
              aria-label="婉拒并停止当前语音"
              className={`flex h-6 w-6 items-center justify-center rounded-md text-[#6F685F] hover:bg-[#D94C4C]/12 hover:text-[#B83232] transition-colors ${!hasActiveAudio ? "opacity-0 pointer-events-none" : "opacity-100 pointer-events-auto"}`}
            >
              <svg width="11" height="11" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="6" width="12" height="12" rx="2" /></svg>
            </button>
          )}
          {onHide && (
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                onHide();
              }}
              title="收起气泡 (语音继续播放)"
              aria-label="隐藏当前气泡，语音继续播放"
              className="flex h-6 w-6 items-center justify-center rounded-md text-[#6F685F] hover:bg-[#23201D]/8 hover:text-[#23201D] transition-colors"
            >
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round">
                <path d="M6 12h12" />
              </svg>
            </button>
          )}
        </div>
      </div>

      {/* Literary serif prose body + clean muted sans subtitle */}
      <div
        ref={textScrollRef}
        className="max-h-[min(48vh,26rem)] min-h-0 overflow-y-auto overscroll-contain pr-1.5"
      >
        <p className="whitespace-pre-wrap break-words font-serif text-[14.5px] font-normal leading-[1.82] text-[#23201D] tracking-[0.015em]">
          {bubbleText}
        </p>
        {subtitleText && (
          <p className="mt-2.5 border-t border-[#23201D]/6 pt-2 whitespace-pre-wrap break-words font-sans text-[11.5px] font-normal leading-relaxed text-[#7A7268]">
            {subtitleText}
          </p>
        )}
      </div>

      {/* Subtle warm paper pointer toward Elaina */}
      <div className="pointer-events-none absolute top-[34px] -right-[6px] h-3 w-3 rotate-45 border-t border-r border-[#23201D]/12 bg-[#FAF8F4]/95" />
    </div>
  );
}
