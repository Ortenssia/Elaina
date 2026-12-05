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
      className={`relative w-full max-h-[304px] flex flex-col rounded-r-2xl bg-[linear-gradient(90deg,rgba(24,20,30,0.92)_0%,rgba(35,31,39,0.84)_78%,rgba(35,31,39,0.22)_100%)] pl-7 pr-5 pt-3.5 pb-4 shadow-[0_14px_38px_rgba(8,6,12,0.42)] transition-all duration-300 ${
        bubbleVisible ? "opacity-100 scale-100 translate-y-0 pointer-events-auto" : "opacity-0 scale-[0.97] -translate-y-2 pointer-events-none"
      }`}
    >
      {/* Left Eyecatch vertical Crescent & Star-Track SVG filigree */}
      <svg
        aria-hidden="true"
        viewBox="0 0 24 120"
        fill="none"
        className="pointer-events-none absolute left-1 top-2.5 bottom-2.5 w-4 h-[calc(100%-20px)] text-[#C4A265]"
      >
        <line x1="12" y1="4" x2="12" y2="42" stroke="currentColor" strokeWidth="1" strokeOpacity="0.55" />
        <path d="M16 48 A 9 9 0 1 0 16 72 A 7 7 0 1 1 16 48 Z" fill="currentColor" />
        <circle cx="15" cy="60" r="1.6" fill="#7CC2F0" />
        <polygon points="12,80 15,85 12,90 9,85" stroke="currentColor" strokeWidth="1" fill="none" />
        <line x1="12" y1="94" x2="12" y2="116" stroke="currentColor" strokeWidth="1" strokeOpacity="0.55" />
      </svg>

      {/* Clean floating speaker header: gold name + mauve mood seal + ruri voice wave */}
      <div className="mb-1.5 flex shrink-0 items-center justify-between gap-2 pb-1 font-sans">
        <div className="flex items-center gap-2">
          <span style={{ fontFamily: "var(--font-display)" }} className="text-[14px] font-semibold tracking-[0.1em] text-[#DFC086]">
            伊蕾娜
          </span>
          {actionLabel && (
            <span className="rounded-sm bg-[#8E526B]/38 border border-[#C4A265]/40 px-2 py-0.5 text-[10.5px] font-medium text-[#F5F0E8]">
              {actionLabel}
            </span>
          )}
          {hasActiveAudio && (
            <span className="inline-flex items-center gap-0.5 h-3 px-1" aria-hidden="true">
              <span className="w-0.5 h-2 bg-[#7CC2F0] rounded-full animate-pulse" />
              <span className="w-0.5 h-3 bg-[#7CC2F0] rounded-full animate-pulse" />
              <span className="w-0.5 h-1.5 bg-[#7CC2F0] rounded-full animate-pulse" />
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
              className={`flex h-6 w-6 items-center justify-center rounded-full text-[#DDD6DF]/75 hover:bg-[#9E3B49]/35 hover:text-[#F5F0E8] transition-colors ${!hasActiveAudio ? "opacity-0 pointer-events-none" : "opacity-100 pointer-events-auto"}`}
            >
              <svg width="10" height="10" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="6" width="12" height="12" rx="2" /></svg>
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
              className="flex h-6 w-6 items-center justify-center rounded-full text-[#DDD6DF]/70 hover:bg-[#C4A265]/22 hover:text-[#DFC086] transition-colors"
            >
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round">
                <path d="M6 12h12" />
              </svg>
            </button>
          )}
        </div>
      </div>

      {/* Secondary JP subtitle whisper right under speaker header (Eyecatch pairing) */}
      {normalizedSubtitle && (
        <div
          ref={subtitleScrollRef}
          className="mb-1.5 shrink-0 max-h-[54px] overflow-y-auto overscroll-contain pr-1.5"
        >
          <p className="whitespace-pre-wrap break-words font-serif italic text-[12px] leading-[1.58] text-[#DDD6DF]/82 tracking-wide">
            {displayedSubtitle}
          </p>
        </div>
      )}

      {/* Primary Chinese zone: dedicated scroll area never displaced by JP subtitle */}
      <div
        ref={primaryScrollRef}
        className="min-h-0 flex-1 overflow-y-auto overscroll-contain pr-1.5"
      >
        <p className="whitespace-pre-wrap break-words font-serif text-[15.5px] font-normal leading-[1.82] text-[#F5F0E8] tracking-[0.015em]">
          {displayedPrimary}
        </p>
      </div>
    </div>
  );
}
