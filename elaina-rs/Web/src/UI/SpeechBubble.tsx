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
      className={`relative w-full max-h-[272px] flex flex-col rounded-2xl bg-[linear-gradient(160deg,rgba(245,247,252,0.97),rgba(234,240,248,0.96))] border border-[#3B6CC4]/24 px-5 pt-3.5 pb-4 shadow-[inset_0_1px_0_rgba(255,255,255,0.92),0_12px_32px_rgba(18,28,48,0.20),0_2px_6px_rgba(18,28,48,0.08)] transition-all duration-300 ${
        bubbleVisible ? "opacity-100 scale-100 translate-y-0 pointer-events-auto" : "opacity-0 scale-[0.97] -translate-y-2 pointer-events-none"
      }`}
    >
      {/* Clean header: speaker name + compact non-overlapping controls */}
      <div className="mb-2.5 flex shrink-0 items-center justify-between gap-2 border-b border-[#273550]/10 pb-1.5 font-sans">
        <div className="flex items-center gap-1.5">
          <span className="text-[11px] leading-none text-[#3B6CC4]">✦</span>
          <span style={{ fontFamily: "var(--font-display)" }} className="text-[13px] tracking-[0.08em] text-[#263652]">伊蕾娜</span>
          {actionLabel && (
            <span className="rounded-full bg-[#3B6CC4]/13 px-2 py-0.5 text-[10.5px] font-medium text-[#2A539E]">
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
              className={`flex h-6 w-6 items-center justify-center rounded-md text-[#4E5A6E] hover:bg-[#C94A5A]/14 hover:text-[#A32E3C] transition-colors ${!hasActiveAudio ? "opacity-0 pointer-events-none" : "opacity-100 pointer-events-auto"}`}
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
              className="flex h-6 w-6 items-center justify-center rounded-md text-[#4E5A6E] hover:bg-[#3B6CC4]/13 hover:text-[#161E2E] transition-colors"
            >
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round">
                <path d="M6 12h12" />
              </svg>
            </button>
          )}
        </div>
      </div>

      {/* High-legibility prose body + clear JP subtitle in LXGW WenKai */}
      <div
        ref={textScrollRef}
        className="max-h-[208px] min-h-0 flex-1 overflow-y-auto overscroll-contain pr-1.5"
      >
        <p className="whitespace-pre-wrap break-words font-serif text-[15px] font-normal leading-[1.82] text-[#161E2E] tracking-[0.015em]">
          {bubbleText}
        </p>
        {subtitleText && (
          <p className="mt-2.5 border-t border-[#273550]/10 pt-2 whitespace-pre-wrap break-words font-serif text-[12.5px] font-normal leading-[1.68] text-[#3E4E68]">
            {subtitleText}
          </p>
        )}
      </div>

      {/* Subtle frosted ash-silver pointer toward Elaina */}
      <div className="pointer-events-none absolute top-[34px] -right-[6px] h-3 w-3 rotate-45 border-t border-r border-[#3B6CC4]/24 bg-[rgba(239,243,250,0.97)]" />
    </div>
  );
}
