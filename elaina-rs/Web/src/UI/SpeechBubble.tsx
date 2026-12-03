import { useEffect, useRef, useState } from "react";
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

const primaryCharDelayMs = (prevChar: string | undefined, backlog: number) => {
  if (backlog > 120) return 22;
  if (prevChar && /[。！？!?…\n]/.test(prevChar)) return 108;
  if (prevChar && /[，、；：,;:]/.test(prevChar)) return 64;
  return 36;
};

const primaryStepSize = (backlog: number) => {
  if (backlog > 140) return 3;
  if (backlog > 75) return 2;
  return 1;
};

const subtitleCharDelayMs = (prevChar: string | undefined, backlog: number) => {
  if (backlog > 120) return 18;
  if (prevChar && /[。！？!?…\n]/.test(prevChar)) return 76;
  if (prevChar && /[、，,;]/.test(prevChar)) return 46;
  return 26;
};

const subtitleStepSize = (backlog: number) => {
  if (backlog > 110) return 3;
  if (backlog > 55) return 2;
  return 1;
};

export default function SpeechBubble(props: SpeechBubbleProps) {
  const { bubbleVisible, bubbleText, subtitleText, actionText, onHide, onStopAudio, hasActiveAudio } = props;
  const actionLabel = localizedMotionLabel(actionText ?? "none");
  const bubbleRef = useRef<HTMLDivElement | null>(null);
  const primaryScrollRef = useRef<HTMLDivElement | null>(null);
  const subtitleScrollRef = useRef<HTMLDivElement | null>(null);

  const normalizedPrimary = bubbleText ?? "";
  const normalizedSubtitle = subtitleText ?? "";

  const [displayedPrimaryLen, setDisplayedPrimaryLen] = useState(0);
  const [displayedSubtitleLen, setDisplayedSubtitleLen] = useState(0);
  const prevPrimaryRef = useRef("");
  const prevSubtitleRef = useRef("");

  // Reset or continue calm typewriter reveal when primary Chinese text updates.
  useEffect(() => {
    if (!bubbleVisible || !normalizedPrimary) {
      prevPrimaryRef.current = "";
      setDisplayedPrimaryLen(0);
      return;
    }
    const prev = prevPrimaryRef.current;
    prevPrimaryRef.current = normalizedPrimary;
    if (!prev || !normalizedPrimary.startsWith(prev)) {
      setDisplayedPrimaryLen(Math.min(1, normalizedPrimary.length));
      if (primaryScrollRef.current) {
        primaryScrollRef.current.scrollTop = 0;
      }
    } else {
      setDisplayedPrimaryLen((len) => Math.min(len, normalizedPrimary.length));
    }
  }, [bubbleVisible, normalizedPrimary]);

  useEffect(() => {
    if (!bubbleVisible || displayedPrimaryLen >= normalizedPrimary.length) return;
    const backlog = normalizedPrimary.length - displayedPrimaryLen;
    const prevChar = displayedPrimaryLen > 0 ? normalizedPrimary[displayedPrimaryLen - 1] : undefined;
    const step = primaryStepSize(backlog);
    const delay = primaryCharDelayMs(prevChar, backlog);
    const timer = window.setTimeout(() => {
      setDisplayedPrimaryLen((len) => Math.min(normalizedPrimary.length, len + step));
    }, delay);
    return () => window.clearTimeout(timer);
  }, [bubbleVisible, normalizedPrimary, displayedPrimaryLen]);

  // Independent calm reveal for Japanese subtitle so it never jostles Chinese text.
  useEffect(() => {
    if (!bubbleVisible || !normalizedSubtitle) {
      prevSubtitleRef.current = "";
      setDisplayedSubtitleLen(0);
      return;
    }
    const prev = prevSubtitleRef.current;
    prevSubtitleRef.current = normalizedSubtitle;
    if (!prev || !normalizedSubtitle.startsWith(prev)) {
      setDisplayedSubtitleLen(Math.min(1, normalizedSubtitle.length));
      if (subtitleScrollRef.current) {
        subtitleScrollRef.current.scrollTop = 0;
      }
    } else {
      setDisplayedSubtitleLen((len) => Math.min(len, normalizedSubtitle.length));
    }
  }, [bubbleVisible, normalizedSubtitle]);

  useEffect(() => {
    if (!bubbleVisible || displayedSubtitleLen >= normalizedSubtitle.length) return;
    const backlog = normalizedSubtitle.length - displayedSubtitleLen;
    const prevChar = displayedSubtitleLen > 0 ? normalizedSubtitle[displayedSubtitleLen - 1] : undefined;
    const step = subtitleStepSize(backlog);
    const delay = subtitleCharDelayMs(prevChar, backlog);
    const timer = window.setTimeout(() => {
      setDisplayedSubtitleLen((len) => Math.min(normalizedSubtitle.length, len + step));
    }, delay);
    return () => window.clearTimeout(timer);
  }, [bubbleVisible, normalizedSubtitle, displayedSubtitleLen]);

  const displayedPrimary = normalizedPrimary.slice(0, displayedPrimaryLen);
  const displayedSubtitle = normalizedSubtitle.slice(0, displayedSubtitleLen);

  // Follow ONLY Chinese inside its dedicated scroll container — Japanese never pushes Chinese away.
  useEffect(() => {
    const primaryScroll = primaryScrollRef.current;
    if (!bubbleVisible || !primaryScroll || !displayedPrimary) return;
    const nearBottom = primaryScroll.scrollHeight - primaryScroll.scrollTop - primaryScroll.clientHeight < 56;
    if (nearBottom || displayedPrimaryLen <= 2) {
      followLatestBubbleText(primaryScroll);
    }
  }, [displayedPrimary, displayedPrimaryLen, bubbleVisible]);

  // Follow Japanese subtitle inside its own separate scroll zone.
  useEffect(() => {
    const subtitleScroll = subtitleScrollRef.current;
    if (!bubbleVisible || !subtitleScroll || !displayedSubtitle) return;
    const nearBottom = subtitleScroll.scrollHeight - subtitleScroll.scrollTop - subtitleScroll.clientHeight < 44;
    if (nearBottom || displayedSubtitleLen <= 2) {
      followLatestBubbleText(subtitleScroll);
    }
  }, [displayedSubtitle, displayedSubtitleLen, bubbleVisible]);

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
      className={`relative w-full max-h-[304px] flex flex-col rounded-2xl bg-[linear-gradient(160deg,rgba(245,247,252,0.97),rgba(234,240,248,0.96))] border border-[#3B6CC4]/24 px-5 pt-3.5 pb-4 shadow-[inset_0_1px_0_rgba(255,255,255,0.92),0_12px_32px_rgba(18,28,48,0.20),0_2px_6px_rgba(18,28,48,0.08)] transition-all duration-300 ${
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

      {/* Primary Chinese zone: dedicated scroll area never displaced by JP subtitle */}
      <div
        ref={primaryScrollRef}
        className="min-h-0 flex-1 overflow-y-auto overscroll-contain pr-1.5"
      >
        <p className="whitespace-pre-wrap break-words font-serif text-[15px] font-normal leading-[1.82] text-[#161E2E] tracking-[0.015em]">
          {displayedPrimary}
        </p>
      </div>

      {/* Secondary JP subtitle zone: fixed-cap independent scroll area below divider */}
      {normalizedSubtitle && (
        <div
          ref={subtitleScrollRef}
          className="mt-2 shrink-0 max-h-[68px] overflow-y-auto overscroll-contain border-t border-[#273550]/10 pt-2 pr-1.5"
        >
          <p className="whitespace-pre-wrap break-words font-serif text-[12.5px] font-normal leading-[1.64] text-[#3E4E68]">
            {displayedSubtitle}
          </p>
        </div>
      )}

      {/* Subtle frosted ash-silver pointer toward Elaina */}
      <div className="pointer-events-none absolute top-[34px] -right-[6px] h-3 w-3 rotate-45 border-t border-r border-[#3B6CC4]/24 bg-[rgba(239,243,250,0.97)]" />
    </div>
  );
}
