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
  onHoverChange?: (hovered: boolean) => void;
  onStopAudio?: (action: CompanionSpeechStopAction) => void;
  hasActiveAudio?: boolean;
  bubbleVisible: boolean;
  /** Temporarily yields visual & hit-region space (e.g. while brooch command folio is open) without resetting text reveal. */
  yielded?: boolean;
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
  const { bubbleVisible, yielded = false, bubbleText, subtitleText, actionText, onHide, onHoverChange, onStopAudio, hasActiveAudio } = props;
  const effectiveVisible = bubbleVisible && !yielded;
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
        effectiveVisible,
        50,
        effectiveVisible ? bounds : null,
        effectiveVisible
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

    let resizeObserver: ResizeObserver | undefined;
    if (effectiveVisible) {
      window.addEventListener("resize", updateBounds);
      if (typeof ResizeObserver !== "undefined") {
        resizeObserver = new ResizeObserver(updateBounds);
        resizeObserver.observe(bubbleEl);
      }
    }

    return () => {
      if (effectiveVisible) {
        window.removeEventListener("resize", updateBounds);
      }
      resizeObserver?.disconnect();
      syncRenderObject("renderer.bubble", false, 50, null, []);
    };
  }, [effectiveVisible]);

  return (
    <div
      ref={bubbleRef}
      onMouseEnter={() => onHoverChange?.(true)}
      onMouseLeave={() => onHoverChange?.(false)}
      className={`relative w-full max-h-[312px] flex flex-col overflow-hidden rounded-[18px] border border-[#C4A265]/38 bg-[radial-gradient(ellipse_at_12%_8%,rgba(77,81,147,0.20)_0%,transparent_54%),linear-gradient(128deg,rgba(24,20,33,0.95)_0%,rgba(31,26,41,0.91)_66%,rgba(28,23,36,0.78)_100%)] pl-8 pr-5 pt-4 pb-4.5 shadow-[inset_0_1px_0_rgba(223,192,134,0.22),inset_0_-1px_0_rgba(124,194,240,0.10),0_16px_42px_rgba(8,6,14,0.48)] transition-all duration-200 ${
        effectiveVisible ? "opacity-100 scale-100 translate-y-0 pointer-events-auto" : "opacity-0 scale-[0.97] -translate-y-2 pointer-events-none"
      }`}
    >
      {/* Recessed inner gilded hairline frame */}
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-[4px] rounded-[14px] border border-[#DFC086]/18"
      />

      {/* Top lace-filigree center arch ornament */}
      <svg
        aria-hidden="true"
        viewBox="0 0 200 14"
        fill="none"
        className="pointer-events-none absolute top-[2px] left-1/2 -translate-x-1/2 w-[176px] h-[12px] text-[#DFC086]"
      >
        <path d="M8 7 H74 C82 7 86 2.5 92 2.5" stroke="currentColor" strokeWidth="0.75" strokeOpacity="0.45" />
        <path d="M192 7 H126 C118 7 114 2.5 108 2.5" stroke="currentColor" strokeWidth="0.75" strokeOpacity="0.45" />
        <path d="M74 7 C80 10.5 87 10.5 93 7" stroke="currentColor" strokeWidth="0.75" strokeOpacity="0.42" />
        <path d="M126 7 C120 10.5 113 10.5 107 7" stroke="currentColor" strokeWidth="0.75" strokeOpacity="0.42" />
        <circle cx="83" cy="7" r="1" fill="currentColor" fillOpacity="0.65" />
        <circle cx="117" cy="7" r="1" fill="currentColor" fillOpacity="0.65" />
        <path d="M100 1.5 L101.6 5.4 L105.5 7 L101.6 8.6 L100 12.5 L98.4 8.6 L94.5 7 L98.4 5.4 Z" fill="currentColor" fillOpacity="0.88" />
        <circle cx="100" cy="7" r="1.2" fill="#7CC2F0" />
      </svg>

      {/* Bottom lace-filigree center flourish */}
      <svg
        aria-hidden="true"
        viewBox="0 0 180 12"
        fill="none"
        className="pointer-events-none absolute bottom-[2px] left-1/2 -translate-x-1/2 w-[156px] h-[10px] text-[#C4A265]"
      >
        <path d="M6 6 H72 C78 6 82 9.5 88 9.5" stroke="currentColor" strokeWidth="0.7" strokeOpacity="0.4" />
        <path d="M174 6 H108 C102 6 98 9.5 92 9.5" stroke="currentColor" strokeWidth="0.7" strokeOpacity="0.4" />
        <path d="M90 2.5 L93 6 L90 9.5 L87 6 Z" stroke="#DFC086" strokeWidth="0.85" fill="#7CC2F0" fillOpacity="0.42" />
        <circle cx="78" cy="6" r="0.9" fill="#DFC086" fillOpacity="0.58" />
        <circle cx="102" cy="6" r="0.9" fill="#DFC086" fillOpacity="0.58" />
      </svg>

      {/* Four delicate Victorian corner scrollwork ornaments */}
      <svg aria-hidden="true" viewBox="0 0 32 32" fill="none" className="pointer-events-none absolute top-[5px] left-[5px] w-7 h-7 text-[#DFC086]">
        <path d="M2 26 V10 C2 5.2 5.2 2 10 2 H26" stroke="currentColor" strokeWidth="1" strokeOpacity="0.62" />
        <path d="M6 19 C6 11 9 6 19 6" stroke="currentColor" strokeWidth="0.75" strokeOpacity="0.42" />
        <path d="M7.5 11.5 C5.5 9.5 6.5 6.5 9.5 6.5 C11.5 6.5 12 8.2 10.6 9.2" stroke="currentColor" strokeWidth="0.8" strokeOpacity="0.72" />
        <circle cx="5.2" cy="5.2" r="1.2" fill="#7CC2F0" fillOpacity="0.85" />
      </svg>
      <svg aria-hidden="true" viewBox="0 0 32 32" fill="none" className="pointer-events-none absolute top-[5px] right-[5px] w-7 h-7 -scale-x-100 text-[#DFC086]">
        <path d="M2 26 V10 C2 5.2 5.2 2 10 2 H26" stroke="currentColor" strokeWidth="1" strokeOpacity="0.54" />
        <path d="M6 19 C6 11 9 6 19 6" stroke="currentColor" strokeWidth="0.75" strokeOpacity="0.34" />
        <path d="M7.5 11.5 C5.5 9.5 6.5 6.5 9.5 6.5 C11.5 6.5 12 8.2 10.6 9.2" stroke="currentColor" strokeWidth="0.8" strokeOpacity="0.6" />
        <circle cx="5.2" cy="5.2" r="1.1" fill="#DFC086" fillOpacity="0.72" />
      </svg>
      <svg aria-hidden="true" viewBox="0 0 32 32" fill="none" className="pointer-events-none absolute bottom-[5px] left-[5px] w-7 h-7 -scale-y-100 text-[#DFC086]">
        <path d="M2 26 V10 C2 5.2 5.2 2 10 2 H26" stroke="currentColor" strokeWidth="1" strokeOpacity="0.58" />
        <path d="M6 19 C6 11 9 6 19 6" stroke="currentColor" strokeWidth="0.75" strokeOpacity="0.36" />
        <path d="M7.5 11.5 C5.5 9.5 6.5 6.5 9.5 6.5 C11.5 6.5 12 8.2 10.6 9.2" stroke="currentColor" strokeWidth="0.8" strokeOpacity="0.65" />
        <circle cx="5.2" cy="5.2" r="1.1" fill="#7CC2F0" fillOpacity="0.75" />
      </svg>
      <svg aria-hidden="true" viewBox="0 0 32 32" fill="none" className="pointer-events-none absolute bottom-[5px] right-[5px] w-7 h-7 -scale-x-100 -scale-y-100 text-[#DFC086]">
        <path d="M2 26 V10 C2 5.2 5.2 2 10 2 H26" stroke="currentColor" strokeWidth="1" strokeOpacity="0.5" />
        <path d="M6 19 C6 11 9 6 19 6" stroke="currentColor" strokeWidth="0.75" strokeOpacity="0.32" />
        <circle cx="5.2" cy="5.2" r="1.1" fill="#DFC086" fillOpacity="0.68" />
      </svg>

      {/* Left Eyecatch vertical Crescent & Star-Track SVG filigree */}
      <svg
        aria-hidden="true"
        viewBox="0 0 24 140"
        fill="none"
        className="pointer-events-none absolute left-2 top-5 bottom-5 w-4 h-[calc(100%-40px)] text-[#DFC086]"
      >
        <line x1="12" y1="2" x2="12" y2="44" stroke="currentColor" strokeWidth="0.85" strokeOpacity="0.5" />
        <circle cx="12" cy="36" r="1.1" fill="currentColor" fillOpacity="0.7" />
        <path d="M16.5 52 A 9.5 9.5 0 1 0 16.5 76 A 7.3 7.3 0 1 1 16.5 52 Z" fill="currentColor" fillOpacity="0.92" />
        <path d="M15 60.5 L16.2 63.2 L19 64.2 L16.2 65.2 L15 68 L13.8 65.2 L11 64.2 L13.8 63.2 Z" fill="#7CC2F0" />
        <polygon points="12,84 15.2,89 12,94 8.8,89" stroke="currentColor" strokeWidth="0.95" fill="rgba(124,194,240,0.22)" />
        <circle cx="12" cy="100" r="1.1" fill="currentColor" fillOpacity="0.65" />
        <line x1="12" y1="105" x2="12" y2="138" stroke="currentColor" strokeWidth="0.85" strokeOpacity="0.5" />
      </svg>

      {/* Clean floating speaker header: gold name + mauve mood seal + ruri voice wave */}
      <div className="mb-1.5 flex shrink-0 items-center justify-between gap-2 pb-1.5 font-sans">
        <div className="flex items-center gap-2">
          <span style={{ fontFamily: "var(--font-display)" }} className="text-[14.5px] font-semibold tracking-[0.14em] text-[#E6C98F] drop-shadow-[0_1px_6px_rgba(223,192,134,0.22)]">
            伊蕾娜
          </span>
          {actionLabel && (
            <span className="rounded-full bg-[#8E526B]/34 border border-[#DFC086]/38 px-2.5 py-0.5 text-[10.5px] font-medium tracking-[0.04em] text-[#F5F0E8]">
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
              className={`flex h-6 w-6 items-center justify-center rounded-full border border-transparent text-[#DDD6DF]/75 hover:border-[#9E3B49]/55 hover:bg-[#9E3B49]/28 hover:text-[#F5F0E8] transition-colors ${!hasActiveAudio ? "opacity-0 pointer-events-none" : "opacity-100 pointer-events-auto"}`}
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
              className="flex h-6 w-6 items-center justify-center rounded-full border border-transparent text-[#DDD6DF]/72 hover:border-[#C4A265]/42 hover:bg-[#C4A265]/18 hover:text-[#DFC086] transition-colors"
            >
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round">
                <path d="M5.5 12h13" />
                <path d="M12 10.2 L13.4 12 L12 13.8 L10.6 12 Z" fill="currentColor" stroke="none" />
              </svg>
            </button>
          )}
        </div>
      </div>

      {/* Delicate ornamental lace divider under speaker header */}
      <svg
        aria-hidden="true"
        viewBox="0 0 320 8"
        preserveAspectRatio="none"
        className="mb-2 h-[7px] w-full shrink-0 text-[#C4A265]"
      >
        <line x1="0" y1="4" x2="128" y2="4" stroke="currentColor" strokeWidth="0.7" strokeOpacity="0.34" />
        <path d="M140 4 L144 1.5 L148 4 L144 6.5 Z" stroke="currentColor" strokeWidth="0.7" fill="none" strokeOpacity="0.65" />
        <circle cx="160" cy="4" r="1.4" fill="#7CC2F0" fillOpacity="0.82" />
        <path d="M172 4 L176 1.5 L180 4 L176 6.5 Z" stroke="currentColor" strokeWidth="0.7" fill="none" strokeOpacity="0.65" />
        <line x1="192" y1="4" x2="320" y2="4" stroke="currentColor" strokeWidth="0.7" strokeOpacity="0.22" />
      </svg>

      {/* Secondary JP subtitle whisper right under speaker header (Eyecatch pairing) */}
      {normalizedSubtitle && (
        <div
          ref={subtitleScrollRef}
          className="mb-1.5 shrink-0 max-h-[54px] overflow-y-auto overscroll-contain pr-2"
        >
          <p className="whitespace-pre-wrap break-words font-serif italic text-[12px] leading-[1.6] text-[#D7CFE3]/84 tracking-[0.03em]">
            {displayedSubtitle}
          </p>
        </div>
      )}

      {/* Primary Chinese zone: dedicated scroll area never displaced by JP subtitle */}
      <div
        ref={primaryScrollRef}
        className="min-h-0 flex-1 overflow-y-auto overscroll-contain pr-2"
      >
        <p className="whitespace-pre-wrap break-words font-serif text-[15.5px] font-normal leading-[1.82] text-[#F6F1E7] tracking-[0.02em]">
          {displayedPrimary}
        </p>
      </div>
    </div>
  );
}
