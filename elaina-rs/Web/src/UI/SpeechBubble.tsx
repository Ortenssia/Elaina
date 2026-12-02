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
      className={`relative w-full max-h-[240px] flex flex-col rounded-2xl bg-[linear-gradient(155deg,rgba(235,240,247,0.74),rgba(218,226,238,0.66))] backdrop-blur-2xl border border-white/45 ring-1 ring-[#273550]/14 px-5 pt-3.5 pb-4 shadow-[inset_0_1px_0_rgba(255,255,255,0.62),0_10px_30px_rgba(18,28,48,0.18),0_2px_6px_rgba(18,28,48,0.08)] transition-all duration-300 ${
        bubbleVisible ? "opacity-100 scale-100 translate-y-0 pointer-events-auto" : "opacity-0 scale-[0.97] -translate-y-2 pointer-events-none"
      }`}
    >
      {/* Crisp sans header: speaker name + compact non-overlapping controls */}
      <div className="mb-2 flex shrink-0 items-center justify-between gap-2 border-b border-[#273550]/10 pb-1.5 font-sans">
        <div className="flex items-center gap-1.5">
          <span className="h-1.5 w-1.5 rounded-full bg-[#3B6CC4]" />
          <span className="text-[11px] font-medium tracking-wide text-[#4E5A6E]">伊蕾娜</span>
          {actionLabel && (
            <span className="rounded-full bg-[#3B6CC4]/13 px-2 py-0.5 text-[10px] font-medium text-[#2A539E]">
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
              className="flex h-6 w-6 items-center justify-center rounded-md text-[#4E5A6E] hover:bg-[#3B6CC4]/13 hover:text-[#1A2130] transition-colors"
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
        className="max-h-[176px] min-h-0 flex-1 overflow-y-auto overscroll-contain pr-1.5"
      >
        <p className="whitespace-pre-wrap break-words font-serif text-[14.5px] font-normal leading-[1.8] text-[#1A2130] tracking-[0.015em]">
          {bubbleText}
        </p>
        {subtitleText && (
          <p className="mt-2 border-t border-[#273550]/8 pt-2 whitespace-pre-wrap break-words font-sans text-[11.5px] font-normal leading-relaxed text-[#525F74]">
            {subtitleText}
          </p>
        )}
      </div>

      {/* Subtle frosted ash-glass pointer toward Elaina */}
      <div className="pointer-events-none absolute top-[34px] -right-[6px] h-3 w-3 rotate-45 border-t border-r border-white/50 bg-[rgba(226,233,243,0.74)]" />
    </div>
  );
}
