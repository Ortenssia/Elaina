import React, { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { adaptAuthorColorForSurface, type TheaterTextRun } from "./theaterRichText";
import type { TheaterTypographyConfig } from "./theaterTypography";
import {
  dispatchAutoCacheGalleryImage,
  dispatchOpenTheaterLightbox,
  getActiveLocalGalleryCardId,
  getLocalGalleryVersion,
  isGalleryAutoCacheEnabled,
  resolveLocalGalleryOverride,
  subscribeLocalGalleryChanges,
} from "./cardGallery";
import {
  isTheaterProxyUrl,
  resolveTheaterImageUrl,
  stripInternalRetryParams,
} from "../../Service/theaterMediaProxy";
import {
  getActiveScriptCgGallery,
  getScriptCgGalleryVersion,
  resolveScriptCgTag,
  subscribeScriptCgGalleryChanges,
} from "./scriptCgGallery";

const TheaterInlineImagePlate: React.FC<{
  url: string;
  alt: string;
  isDarkSurface?: boolean;
}> = ({ url, alt, isDarkSurface = false }) => {
  const [retryNonce, setRetryNonce] = useState(0);
  const [fallbackToDirect, setFallbackToDirect] = useState(false);
  const [failed, setFailed] = useState(false);
  const [galleryRev, setGalleryRev] = useState(getLocalGalleryVersion);

  useEffect(() => subscribeLocalGalleryChanges(() => setGalleryRev(getLocalGalleryVersion())), []);

  const cleanRawUrl = stripInternalRetryParams(url);
  const localOverride = resolveLocalGalleryOverride(url) || resolveLocalGalleryOverride(cleanRawUrl);
  const primarySrc = resolveTheaterImageUrl(cleanRawUrl, {
    bypassCache: retryNonce > 0,
    retryNonce: retryNonce > 0 ? retryNonce : undefined,
    cardId: getActiveLocalGalleryCardId() ?? undefined,
  });
  const primaryIsProxy = isTheaterProxyUrl(primarySrc);
  const effectiveSrc = fallbackToDirect && primaryIsProxy ? cleanRawUrl : primarySrc;

  useEffect(() => {
    setFailed(false);
    setFallbackToDirect(false);
    setRetryNonce(0);
  }, [cleanRawUrl, galleryRev]);

  return (
    <span
      onClick={(e) => e.stopPropagation()}
      className={`my-2.5 block max-w-full overflow-hidden rounded-[10px] border p-1.5 ${
        isDarkSurface
          ? "border-[rgba(148,163,184,0.26)] bg-[#1C1F26]/92 shadow-[0_4px_16px_rgba(0,0,0,0.32)]"
          : "border-[#C5A265]/48 bg-[#FBF6EB]/92 shadow-[0_3px_12px_rgba(72,54,34,0.08)]"
      }`}
    >
      {failed ? (
        <span
          className={`select-none flex flex-wrap items-center justify-between gap-2 px-2.5 py-2 text-[11.5px] ${
            isDarkSurface ? "text-[#D1D5DB]" : "text-[#7A542E]"
          }`}
        >
          <span className="min-w-0 truncate">
            ▲ 插图暂不可达{alt ? `（${alt}）` : ""}
          </span>
          <span className="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              onClick={() => {
                setFailed(false);
                setFallbackToDirect(false);
                setRetryNonce(Date.now());
              }}
              className={`rounded border px-2 py-0.5 text-[10.5px] cursor-pointer ${
                isDarkSurface
                  ? "border-white/20 bg-white/10 text-[#F3F4F6] hover:bg-white/15"
                  : "border-[#C5A265]/60 bg-[#FFFBF2] text-[#5C3D1E] hover:border-[#9E3B49]"
              }`}
            >
              ↻ 重试
            </button>
            <button
              type="button"
              onClick={() => {
                try {
                  void navigator.clipboard?.writeText(cleanRawUrl);
                } catch {
                  // ignore
                }
              }}
              className={`rounded border px-2 py-0.5 text-[10.5px] cursor-pointer ${
                isDarkSurface
                  ? "border-white/15 bg-white/5 text-[#D1D5DB] hover:text-white"
                  : "border-[#C5A265]/50 bg-[#F4EAD6] text-[#6B5439] hover:text-[#2B1F16]"
              }`}
              title={cleanRawUrl}
            >
              复制链接
            </button>
          </span>
        </span>
      ) : (
        <button
          type="button"
          onClick={() =>
            dispatchOpenTheaterLightbox({
              src: localOverride || cleanRawUrl,
              rawUrl: cleanRawUrl,
              title: alt || "正文插图",
            })
          }
          title="点击全屏赏阅"
          className={`group relative block w-full overflow-hidden rounded-[7px] text-center cursor-zoom-in ${
            isDarkSurface ? "bg-black/30" : "bg-[#EFE5D1]/65"
          }`}
        >
          <img
            src={effectiveSrc}
            alt={alt || "插图"}
            referrerPolicy="no-referrer"
            loading="lazy"
            decoding="async"
            onLoad={() => {
              if (!localOverride && /^https?:\/\//i.test(cleanRawUrl) && isGalleryAutoCacheEnabled()) {
                dispatchAutoCacheGalleryImage(cleanRawUrl);
              }
            }}
            onError={() => {
              if (!fallbackToDirect && primaryIsProxy && /^https?:\/\//i.test(cleanRawUrl)) {
                setFallbackToDirect(true);
                return;
              }
              setFailed(true);
            }}
            className="mx-auto max-h-[460px] max-w-full rounded-[6px] object-contain transition-transform duration-300 group-hover:scale-[1.01]"
          />
          <span className="select-none pointer-events-none absolute right-2 bottom-2 rounded-full border border-[#E5C98E]/70 bg-[#231B16]/72 px-2 py-0.5 text-[10px] text-[#F9F2E4] opacity-0 transition-opacity group-hover:opacity-100">
            {localOverride ? "本地图包 · 全屏赏阅" : "点击全屏赏阅"}
          </span>
        </button>
      )}
      {alt && !failed && (
        <span
          className={`mt-1 block px-1 text-center font-serif text-[11px] italic ${
            isDarkSurface ? "text-[#9CA3AF]" : "text-[#7D684E]"
          }`}
        >
          {alt}
        </span>
      )}
    </span>
  );
};

const ScriptCgImageSlot: React.FC<{
  url: string;
  title: string;
  compact?: boolean;
}> = ({ url, title, compact = false }) => {
  const [retryNonce, setRetryNonce] = useState(0);
  const [fallbackToDirect, setFallbackToDirect] = useState(false);
  const [failed, setFailed] = useState(false);
  const [galleryRev, setGalleryRev] = useState(getLocalGalleryVersion);

  useEffect(() => subscribeLocalGalleryChanges(() => setGalleryRev(getLocalGalleryVersion())), []);

  const cleanRawUrl = stripInternalRetryParams(url);
  const localOverride = resolveLocalGalleryOverride(url) || resolveLocalGalleryOverride(cleanRawUrl);
  const primarySrc = resolveTheaterImageUrl(cleanRawUrl, {
    bypassCache: retryNonce > 0,
    retryNonce: retryNonce > 0 ? retryNonce : undefined,
    cardId: getActiveLocalGalleryCardId() ?? undefined,
  });
  const primaryIsProxy = isTheaterProxyUrl(primarySrc);
  const effectiveSrc = fallbackToDirect && primaryIsProxy ? cleanRawUrl : primarySrc;

  useEffect(() => {
    setFailed(false);
    setFallbackToDirect(false);
    setRetryNonce(0);
  }, [cleanRawUrl, galleryRev]);

  if (failed) {
    return (
      <span className="select-none flex flex-col items-center justify-center gap-2 rounded-[8px] border border-current/15 bg-black/15 px-3 py-6 text-center text-[11.5px] opacity-85">
        <span className="max-w-full truncate">▲ 图床暂不可达（{title}）</span>
        <span className="flex flex-wrap items-center justify-center gap-1.5">
          <button
            type="button"
            onClick={() => {
              setFailed(false);
              setFallbackToDirect(false);
              setRetryNonce(Date.now());
            }}
            className="rounded border border-current/25 bg-black/20 px-2 py-0.5 text-[10.5px] hover:border-current/50 cursor-pointer"
          >
            ↻ 重试
          </button>
          <button
            type="button"
            onClick={() => {
              try {
                void navigator.clipboard?.writeText(cleanRawUrl);
              } catch {
                // ignore
              }
            }}
            className="rounded border border-current/20 bg-black/10 px-2 py-0.5 text-[10.5px] opacity-85 hover:opacity-100 cursor-pointer"
            title={cleanRawUrl}
          >
            复制链接
          </button>
        </span>
      </span>
    );
  }

  return (
    <button
      type="button"
      onClick={() =>
        dispatchOpenTheaterLightbox({
          src: localOverride || cleanRawUrl,
          rawUrl: cleanRawUrl,
          title,
        })
      }
      title="点击全屏赏阅"
      className="group relative block w-full overflow-hidden rounded-[8px] bg-black/20 text-center cursor-zoom-in"
    >
      <img
        src={effectiveSrc}
        alt={title}
        referrerPolicy="no-referrer"
        loading="lazy"
        decoding="async"
        onLoad={() => {
          if (!localOverride && /^https?:\/\//i.test(cleanRawUrl) && isGalleryAutoCacheEnabled()) {
            dispatchAutoCacheGalleryImage(cleanRawUrl);
          }
        }}
        onError={() => {
          if (!fallbackToDirect && primaryIsProxy && /^https?:\/\//i.test(cleanRawUrl)) {
            setFallbackToDirect(true);
            return;
          }
          setFailed(true);
        }}
        className={`mx-auto w-full object-contain transition-transform duration-300 group-hover:scale-[1.01] ${
          compact ? "max-h-[340px]" : "max-h-[460px]"
        }`}
      />
      <span className="select-none pointer-events-none absolute right-2 bottom-2 rounded-full border border-[#E5C98E]/70 bg-[#1B1612]/78 px-2 py-0.5 text-[10px] text-[#F9F2E4] opacity-0 transition-opacity group-hover:opacity-100">
        {localOverride ? "本地图包 · 全屏" : "点击全屏"}
      </span>
    </button>
  );
};

const TheaterScriptCgCard: React.FC<{ rawBody: string; rawToken: string }> = ({
  rawBody,
  rawToken,
}) => {
  const [, setCgRev] = useState(getScriptCgGalleryVersion);
  const [, setLocalRev] = useState(getLocalGalleryVersion);

  useEffect(() => {
    const unsubCg = subscribeScriptCgGalleryChanges(() => setCgRev(getScriptCgGalleryVersion()));
    const unsubLocal = subscribeLocalGalleryChanges(() => setLocalRev(getLocalGalleryVersion()));
    return () => {
      unsubCg();
      unsubLocal();
    };
  }, []);

  const resolved = resolveScriptCgTag(rawBody, getActiveScriptCgGallery());
  const [layout, setLayout] = useState<"carousel" | "dual">(resolved?.layout ?? "carousel");
  const [activeIdx, setActiveIdx] = useState(0);

  useEffect(() => {
    setLayout(resolved?.layout ?? "carousel");
    setActiveIdx(0);
  }, [rawBody, resolved?.charKey, resolved?.poseKey, resolved?.layout]);

  if (!resolved) {
    return <span className="opacity-85">{rawToken}</span>;
  }

  const total = resolved.urls.length;
  const accent = resolved.accent || "#C5A265";
  const isDual = layout === "dual" && total >= 2;
  const safeIdx = total > 0 ? ((activeIdx % total) + total) % total : 0;
  const step = isDual ? 2 : 1;

  const handlePrev = () => {
    if (total <= 1) return;
    setActiveIdx((prev) => (prev - step + total) % total);
  };
  const handleNext = () => {
    if (total <= 1) return;
    setActiveIdx((prev) => (prev + step) % total);
  };

  const visibleUrls = isDual
    ? [resolved.urls[safeIdx], resolved.urls[(safeIdx + 1) % total]]
    : [resolved.urls[safeIdx]];
  const pageLabel = isDual
    ? `${safeIdx + 1}-${((safeIdx + 1) % total) + 1} / ${total}`
    : `${safeIdx + 1} / ${total}`;

  return (
    <span
      data-testid="theater-script-cg-card"
      onClick={(e) => e.stopPropagation()}
      className="my-3 block max-w-full overflow-hidden rounded-[12px] border p-2.5 shadow-[0_6px_22px_rgba(0,0,0,0.16)]"
      style={{
        borderColor: `${accent}55`,
        background: `linear-gradient(180deg, ${accent}12 0%, rgba(28, 22, 18, 0.14) 100%)`,
      }}
    >
      {/* Header bar */}
      <span className="select-none mb-2 flex flex-wrap items-center justify-between gap-2 px-0.5 text-[11.5px] leading-none">
        <span className="flex min-w-0 items-center gap-1.5">
          <span
            aria-hidden="true"
            className="inline-block h-2 w-2 shrink-0 rounded-full"
            style={{ backgroundColor: accent }}
          />
          <span className="truncate font-semibold tracking-[0.02em]">
            {resolved.displayName}
          </span>
          <span
            className="shrink-0 rounded-full border px-2 py-[2px] text-[10.5px]"
            style={{ borderColor: `${accent}55`, backgroundColor: `${accent}18` }}
          >
            {resolved.poseKey}
          </span>
        </span>
        <span className="flex shrink-0 items-center gap-1.5 text-[10.5px]">
          {total >= 2 && (
            <button
              type="button"
              onClick={() => setLayout((m) => (m === "carousel" ? "dual" : "carousel"))}
              className="rounded-full border border-current/25 px-2 py-[2px] opacity-85 transition hover:opacity-100 cursor-pointer"
              title={isDual ? "切换为单图轮播" : "切换为双图并列"}
            >
              {isDual ? "单图轮播" : "双图并列"}
            </button>
          )}
          <span className="rounded-full border border-current/20 px-2 py-[2px] font-mono text-[10px] opacity-80">
            {pageLabel}
          </span>
        </span>
      </span>

      {/* Image stage */}
      <span className="relative block">
        <span
          className={
            isDual ? "grid grid-cols-1 gap-2 sm:grid-cols-2" : "block"
          }
        >
          {visibleUrls.map((u, slotIdx) => (
            <ScriptCgImageSlot
              key={`${u}-${slotIdx}`}
              url={u}
              title={
                resolved.note
                  ? `${resolved.displayName} · ${resolved.poseKey} — ${resolved.note}`
                  : `${resolved.displayName} · ${resolved.poseKey}`
              }
              compact={isDual}
            />
          ))}
        </span>

        {total > (isDual ? 2 : 1) && (
          <>
            <button
              type="button"
              onClick={handlePrev}
              aria-label="上一张 CG"
              className="select-none absolute top-1/2 left-2 -translate-y-1/2 flex h-8 w-8 items-center justify-center rounded-full border border-white/25 bg-black/55 text-[16px] text-white backdrop-blur-xs transition hover:bg-black/75 cursor-pointer"
            >
              ‹
            </button>
            <button
              type="button"
              onClick={handleNext}
              aria-label="下一张 CG"
              className="select-none absolute top-1/2 right-2 -translate-y-1/2 flex h-8 w-8 items-center justify-center rounded-full border border-white/25 bg-black/55 text-[16px] text-white backdrop-blur-xs transition hover:bg-black/75 cursor-pointer"
            >
              ›
            </button>
          </>
        )}
      </span>

      {/* Dot pagination */}
      {total > 1 && total <= 12 && (
        <span className="select-none mt-2 flex items-center justify-center gap-1.5">
          {resolved.urls.map((_, i) => {
            const active = isDual
              ? i === safeIdx || i === (safeIdx + 1) % total
              : i === safeIdx;
            return (
              <button
                key={i}
                type="button"
                aria-label={`切换到第 ${i + 1} 张`}
                onClick={() => setActiveIdx(i)}
                className="h-1.5 rounded-full transition-all cursor-pointer"
                style={{
                  width: active ? "18px" : "6px",
                  backgroundColor: active ? accent : "currentColor",
                  opacity: active ? 0.95 : 0.28,
                }}
              />
            );
          })}
        </span>
      )}

      {/* Optional caption */}
      {resolved.note && (
        <span className="mt-2 block px-1 text-center font-serif text-[12px] italic opacity-80">
          {resolved.note}
        </span>
      )}
    </span>
  );
};

export const THEATER_OPEN_GLOSS_TARGET_EVENT = "elaina:theater:open-gloss-target";

export interface TheaterOpenGlossTargetDetail {
  worldbookId?: string;
  entryId?: string;
  entryName: string;
  worldbookName: string;
  category: "worldbook" | "item" | "location" | "character";
}

function cleanGlossRawText(raw: string): string {
  return (raw || "")
    .replace(/\r\n/g, "\n")
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/<\/?[A-Za-z][A-Za-z0-9_-]*(?:\s[^>]*)?>/g, "")
    .replace(/^[ \t]*[_\-=~*·•—─━]{3,}[ \t]*$/gm, "")
    .replace(/[_\-=]{6,}/g, " ")
    .split("\n")
    .map((line) => line.replace(/[ \t]+/g, " ").trim())
    .filter(Boolean)
    .join("\n");
}

function formatGlossTooltipText(raw: string): string {
  const cleaned = cleanGlossRawText(raw);
  return cleaned.length > 160 ? `${cleaned.slice(0, 160)}……` : cleaned;
}

const WorldbookGlossSpan: React.FC<{
  gloss: NonNullable<TheaterTextRun["worldbookGloss"]>;
  glossColor: string;
  categoryBadge: string;
  spanClassName: string;
  spanStyle: React.CSSProperties;
  isDarkSurface?: boolean;
  children: React.ReactNode;
}> = ({
  gloss,
  glossColor,
  categoryBadge,
  spanClassName,
  spanStyle,
  isDarkSurface = false,
  children,
}) => {
  const triggerRef = useRef<HTMLSpanElement | null>(null);
  const popoverRef = useRef<HTMLDivElement | null>(null);
  const [tipPos, setTipPos] = useState<{
    left: number;
    top?: number;
    bottom?: number;
  } | null>(null);
  const [pinned, setPinned] = useState(false);
  const [copied, setCopied] = useState(false);

  const fullText = cleanGlossRawText(gloss.content);
  const snippet = formatGlossTooltipText(gloss.content);
  const isTruncated = fullText.length > 160;
  const category = gloss.category ?? "worldbook";
  const jumpLabel =
    category === "worldbook" || gloss.worldbookId ? "前往藏书阁 ↗" : "打开剧场账本 ↗";

  const computePosition = (wide: boolean) => {
    const el = triggerRef.current;
    if (!el || typeof window === "undefined") return null;
    const rect = el.getBoundingClientRect();
    const tipWidth = Math.min(wide ? 392 : 292, Math.max(228, window.innerWidth - 24));
    const margin = 12;
    const centeredLeft = rect.left + rect.width / 2 - tipWidth / 2;
    const clampedLeft = Math.max(
      margin,
      Math.min(centeredLeft, window.innerWidth - tipWidth - margin),
    );
    const placeBelow = rect.top < (wide ? 260 : 186);
    return placeBelow
      ? { left: clampedLeft, top: Math.min(window.innerHeight - (wide ? 220 : 160), rect.bottom + 8) }
      : { left: clampedLeft, bottom: Math.max(12, window.innerHeight - rect.top + 8) };
  };

  useEffect(() => {
    if (!tipPos || typeof window === "undefined") return;
    const onResize = () => {
      if (pinned) {
        const next = computePosition(true);
        if (next) setTipPos(next);
      } else {
        setTipPos(null);
      }
    };
    const onScroll = (e: Event) => {
      if (pinned) {
        if (popoverRef.current && e.target instanceof Node && popoverRef.current.contains(e.target)) {
          return;
        }
        return;
      }
      setTipPos(null);
    };
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("resize", onResize);
    };
  }, [tipPos, pinned]);

  useEffect(() => {
    if (!pinned || typeof window === "undefined") return;
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (
        (popoverRef.current && target && popoverRef.current.contains(target)) ||
        (triggerRef.current && target && triggerRef.current.contains(target))
      ) {
        return;
      }
      setPinned(false);
      setTipPos(null);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setPinned(false);
        setTipPos(null);
      }
    };
    window.addEventListener("mousedown", onPointerDown, true);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("mousedown", onPointerDown, true);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [pinned]);

  const handleEnter = () => {
    if (pinned) return;
    const pos = computePosition(false);
    if (pos) setTipPos(pos);
  };

  const handleLeave = () => {
    if (pinned) return;
    setTipPos(null);
  };

  const handleTogglePin = (e: React.MouseEvent) => {
    e.stopPropagation();
    if (pinned) {
      setPinned(false);
      setTipPos(null);
      return;
    }
    const pos = computePosition(true);
    if (pos) {
      setTipPos(pos);
      setPinned(true);
    }
  };

  const handleJump = (e: React.MouseEvent) => {
    e.stopPropagation();
    setPinned(false);
    setTipPos(null);
    if (typeof window !== "undefined") {
      const detail: TheaterOpenGlossTargetDetail = {
        worldbookId: gloss.worldbookId,
        entryId: gloss.entryId,
        entryName: gloss.entryName,
        worldbookName: gloss.worldbookName,
        category,
      };
      window.dispatchEvent(new CustomEvent(THEATER_OPEN_GLOSS_TARGET_EVENT, { detail }));
    }
  };

  const handleCopy = (e: React.MouseEvent) => {
    e.stopPropagation();
    if (!fullText) return;
    try {
      void navigator.clipboard?.writeText(fullText);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      // ignore clipboard errors
    }
  };

  return (
    <span
      ref={triggerRef}
      onMouseEnter={handleEnter}
      onMouseLeave={handleLeave}
      onClick={handleTogglePin}
      title="点击展开词条全文或跳转至藏书阁"
      className={spanClassName}
      style={spanStyle}
    >
      {children}
      {tipPos &&
        typeof document !== "undefined" &&
        createPortal(
          pinned ? (
            <div
              ref={popoverRef}
              role="dialog"
              aria-label={`词条详情：${gloss.entryName}`}
              onClick={(e) => e.stopPropagation()}
              className={`pointer-events-auto fixed z-[95] flex w-[392px] max-w-[calc(100vw-24px)] flex-col rounded-[11px] border p-3 text-left not-italic font-normal leading-relaxed shadow-[0_16px_38px_rgba(24,18,12,0.30)] ${
                isDarkSurface
                  ? "border-[rgba(148,163,184,0.34)] bg-[#1B1D22]/98 text-[#E5E7EB]"
                  : "border-[#C8B289] bg-[#FBF6EA]/99 text-[#2F2418]"
              }`}
              style={{
                fontSize: "12px",
                left: `${tipPos.left}px`,
                ...(tipPos.top !== undefined ? { top: `${tipPos.top}px` } : {}),
                ...(tipPos.bottom !== undefined ? { bottom: `${tipPos.bottom}px` } : {}),
              }}
            >
              <div
                className={`mb-2 flex items-center justify-between gap-2 border-b pb-1.5 ${
                  isDarkSurface ? "border-white/12" : "border-[#E3D3B3]"
                }`}
              >
                <div className="flex min-w-0 items-center gap-1.5">
                  <span
                    className="shrink-0 rounded px-1.5 py-[1px] text-[10px] font-medium"
                    style={{ backgroundColor: `${glossColor}20`, color: glossColor }}
                  >
                    {categoryBadge}
                  </span>
                  <span
                    className="truncate text-[12.5px] font-semibold"
                    style={{ color: isDarkSurface ? "#F3F4F6" : glossColor }}
                  >
                    {gloss.entryName}
                  </span>
                </div>
                <div className="flex shrink-0 items-center gap-1.5">
                  <span
                    className={`max-w-[128px] truncate text-[10px] ${
                      isDarkSurface ? "text-[#9CA3AF]" : "text-[#8E7757]"
                    }`}
                    title={gloss.worldbookName}
                  >
                    {gloss.worldbookName}
                  </span>
                  <button
                    type="button"
                    onClick={() => {
                      setPinned(false);
                      setTipPos(null);
                    }}
                    aria-label="关闭词条详情"
                    className={`rounded px-1 text-[12px] leading-none transition-colors cursor-pointer ${
                      isDarkSurface
                        ? "text-[#9CA3AF] hover:bg-white/10 hover:text-white"
                        : "text-[#8E7757] hover:bg-[#EBDDC2] hover:text-[#3B2B1C]"
                    }`}
                  >
                    ×
                  </button>
                </div>
              </div>

              <div
                className={`max-h-[min(56vh,360px)] overflow-y-auto pr-1 whitespace-pre-line break-words select-text text-[12px] leading-[1.68] ${
                  isDarkSurface ? "text-[#D1D5DB]" : "text-[#403224]"
                }`}
              >
                {fullText || "（该世界书条目暂无纯文本内容）"}
              </div>

              <div
                className={`mt-2.5 flex items-center justify-between gap-2 border-t pt-2 ${
                  isDarkSurface ? "border-white/12" : "border-[#E3D3B3]"
                }`}
              >
                <button
                  type="button"
                  onClick={handleCopy}
                  className={`rounded-md border px-2 py-0.5 text-[11px] transition-colors cursor-pointer ${
                    isDarkSurface
                      ? "border-white/15 bg-white/5 text-[#D1D5DB] hover:bg-white/12"
                      : "border-[#D4C09B] bg-[#F4EAD6] text-[#5D4933] hover:bg-[#EBDCBE]"
                  }`}
                >
                  {copied ? "已复制" : "复制全文"}
                </button>
                <button
                  type="button"
                  onClick={handleJump}
                  className={`rounded-md border px-2.5 py-0.5 text-[11px] font-medium transition-colors cursor-pointer ${
                    isDarkSurface
                      ? "border-white/20 bg-white/10 text-[#F3F4F6] hover:bg-white/18"
                      : "border-[#C5A265]/80 bg-[#9E3B49]/10 text-[#8B2A38] hover:bg-[#9E3B49]/18"
                  }`}
                >
                  {jumpLabel}
                </button>
              </div>
            </div>
          ) : (
            <span
              role="tooltip"
              className={`pointer-events-none fixed z-[92] w-[292px] max-w-[calc(100vw-24px)] rounded-[9px] border p-2.5 text-left not-italic font-normal leading-relaxed ${
                isDarkSurface
                  ? "border-[rgba(148,163,184,0.34)] bg-[#1B1D22]/98 text-[#E4E2DC] shadow-[0_14px_32px_rgba(0,0,0,0.52)]"
                  : "border-[#C8B289] bg-[#FBF6EA]/98 text-[#2F2418] shadow-[0_12px_28px_rgba(52,36,18,0.24)]"
              }`}
              style={{
                fontSize: "12px",
                left: `${tipPos.left}px`,
                ...(tipPos.top !== undefined ? { top: `${tipPos.top}px` } : {}),
                ...(tipPos.bottom !== undefined ? { bottom: `${tipPos.bottom}px` } : {}),
              }}
            >
              <span
                className={`mb-1 flex items-center justify-between gap-2 border-b pb-1 ${
                  isDarkSurface ? "border-white/12" : "border-[#E3D3B3]"
                }`}
              >
                <span className="flex min-w-0 items-center gap-1.5">
                  <span
                    className="shrink-0 rounded px-1 py-[1px] text-[9.5px] font-medium"
                    style={{
                      backgroundColor: `${glossColor}${isDarkSurface ? "28" : "18"}`,
                      color: isDarkSurface ? "#F3F4F6" : glossColor,
                    }}
                  >
                    {categoryBadge}
                  </span>
                  <span
                    className="truncate font-semibold"
                    style={{ color: isDarkSurface ? "#F3F4F6" : glossColor }}
                  >
                    {gloss.entryName}
                  </span>
                </span>
                <span
                  className={`max-w-[116px] shrink-0 truncate text-[10px] ${
                    isDarkSurface ? "text-[#9CA3AF]" : "text-[#8E7757]"
                  }`}
                >
                  {gloss.worldbookName}
                </span>
              </span>
              <span
                className={`block max-h-[120px] overflow-hidden whitespace-pre-line break-words text-[11.5px] leading-[1.55] ${
                  isDarkSurface ? "text-[#E4E2DC]" : "text-[#473828]"
                }`}
              >
                {snippet || "（该世界书条目暂无纯文本摘要）"}
              </span>
              <span
                className={`mt-1.5 flex items-center justify-between border-t pt-1 text-[10px] ${
                  isDarkSurface
                    ? "border-white/12 text-[#B8B5AD]"
                    : "border-[#E3D3B3]/70 text-[#8E7757]"
                }`}
              >
                <span>{isTruncated ? "点击展开全文" : "点击固定查看"}</span>
                <span>{jumpLabel}</span>
              </span>
            </span>
          ),
          document.body,
        )}
    </span>
  );
};

/**
 * Shared semantic ink renderer used by both `TheaterWindow` and `TheaterCodexView`
 * live preview, ensuring pixel-exact parity between customized typography settings
 * and the storybook page.
 */
export function renderTheaterStyledRun(
  run: TheaterTextRun,
  textSlice: string,
  keyPrefix: string,
  typography: TheaterTypographyConfig,
  freshStartInSlice?: number,
  calmGlossMode = false,
  isDarkSurface = false,
): React.ReactNode {
  if (run.isLineBreak) {
    return <br key={keyPrefix} />;
  }

  if (run.isHorizontalRule) {
    return <span key={keyPrefix} role="separator" aria-hidden="true" className="theater-prose-hr" />;
  }

  if (run.inlineImage) {
    return (
      <TheaterInlineImagePlate
        key={keyPrefix}
        url={run.inlineImage.url}
        alt={run.inlineImage.alt}
        isDarkSurface={isDarkSurface}
      />
    );
  }

  if (run.scriptCgTag) {
    return (
      <TheaterScriptCgCard
        key={keyPrefix}
        rawBody={run.scriptCgTag.body}
        rawToken={run.scriptCgTag.rawToken}
      />
    );
  }

  // Fenced monospace block (ASCII plates, logs, letters, or raw-preserved status frames)
  if (run.codeBlock) {
    return (
      <span
        key={keyPrefix}
        className={`my-2.5 block overflow-x-auto rounded-[9px] border px-3 py-2.5 font-mono text-[12px] leading-[1.6] whitespace-pre select-text ${
          isDarkSurface
            ? "border-[rgba(148,163,184,0.28)] bg-[#16181D] text-[#E5E7EB]"
            : "border-[#D4C09B]/85 bg-[#F5ECDB]/92 text-[#3B2E24] shadow-[inset_0_1px_0_rgba(255,253,246,0.75)]"
        }`}
      >
        {textSlice}
      </span>
    );
  }

  const roleKey = run.semantic ?? "narration";
  const roleStyle = typography.roles[roleKey] ?? typography.roles.narration;
  const resolvedAuthorColor = run.rawColor
    ? adaptAuthorColorForSurface(run.rawColor, isDarkSurface)
    : run.color
      ? isDarkSurface
        ? adaptAuthorColorForSurface(run.color, true)
        : run.color
      : undefined;

  // Build inline style & classes. Explicit card author `<font color>` / `<span>` takes precedence.
  const style: React.CSSProperties = {};
  const classes: string[] = [];

  if (run.code) {
    classes.push(
      isDarkSurface
        ? "px-1 py-0.5 rounded bg-[#16181D] border border-[rgba(148,163,184,0.28)] font-mono text-[0.88em] text-[#E5E7EB]"
        : "px-1 py-0.5 rounded bg-[#EFE6D4] border border-[#C5A265]/35 font-mono text-[0.88em] text-[#5C4426]",
    );
  } else {
    style.color = resolvedAuthorColor ?? roleStyle.color;
    if (roleKey === "dialogue" && (run.bold || roleStyle.bold)) {
      style.fontWeight = roleStyle.fontWeight ?? 500;
      style.fontSynthesisWeight = "none";
    } else if (run.bold || roleStyle.bold) {
      style.fontWeight = roleStyle.fontWeight ?? 600;
      style.fontSynthesisWeight = "none";
    }
    if (run.italic || roleStyle.italic) {
      style.fontStyle = "italic";
    }
    if (roleStyle.fontScale && Math.abs(roleStyle.fontScale - 1.0) > 0.005) {
      style.fontSize = `${roleStyle.fontScale}em`;
    }
    if (run.underline || roleStyle.underline) {
      classes.push(
        roleKey === "term"
          ? "underline decoration-dotted underline-offset-[4px]"
          : "underline decoration-[#C5A265]/80 underline-offset-[3px]",
      );
      if (roleKey === "term") {
        style.textDecorationColor = `${roleStyle.color}88`;
      }
    }
    if (roleStyle.subtleBg && !run.isHeadingLine) {
      classes.push("px-1 py-[1px] rounded-[4px]");
      style.backgroundColor = `${roleStyle.color}12`;
    }
  }

  if (run.strike) {
    classes.push("line-through opacity-70");
  }

  let children: React.ReactNode = textSlice;
  if (typeof freshStartInSlice === "number" && freshStartInSlice < textSlice.length) {
    const settled = textSlice.slice(0, Math.max(0, freshStartInSlice));
    const fresh = textSlice.slice(Math.max(0, freshStartInSlice));
    const tokens: React.ReactNode[] = [];
    for (let i = 0; i < fresh.length; i += 3) {
      tokens.push(
        <span key={`${keyPrefix}-f-${i}`} className="theater-ink-token">
          {fresh.slice(i, i + 3)}
        </span>,
      );
    }
    children = (
      <>
        {settled}
        {tokens}
      </>
    );
  }

  // Standalone `【...】` scene / location header banner (suppressed inside blockquotes)
  if (run.isHeadingLine && !run.isBlockquoteLine) {
    return (
      <span
        key={keyPrefix}
        className="my-2 flex items-center gap-2 text-[0.92em] tracking-[0.06em]"
        style={{
          color: resolvedAuthorColor ?? roleStyle.color,
          fontWeight: roleStyle.bold ? 600 : 500,
          fontStyle: roleStyle.italic ? "italic" : undefined,
        }}
      >
        <span
          aria-hidden="true"
          className="h-px w-4 shrink-0"
          style={{ backgroundColor: `${roleStyle.color}55` }}
        />
        <span
          className="rounded-[4px] px-1.5 py-0.5"
          style={roleStyle.subtleBg ? { backgroundColor: `${roleStyle.color}12` } : undefined}
        >
          {children}
        </span>
        <span
          aria-hidden="true"
          className="h-px flex-1"
          style={{ backgroundColor: `${roleStyle.color}28` }}
        />
      </span>
    );
  }

  // Worldbook & session entity inline gloss with category-harmonized ink tint + hover margin-note popover
  if (run.worldbookGloss && typography.worldbookGlossEnabled) {
    const gloss = run.worldbookGloss;
    const cat = gloss.category ?? "worldbook";
    const glossColor =
      cat === "item"
        ? typography.roles.term?.color || typography.worldbookGlossColor || "#2C4170"
        : cat === "location"
          ? typography.roles.location?.color || typography.worldbookGlossColor || "#7D5624"
          : typography.worldbookGlossColor || "#2C4170";
    const categoryBadge =
      cat === "item"
        ? "物品"
        : cat === "location"
          ? "地点"
          : cat === "character"
            ? "人物"
            : "典籍";
    const shouldTintText = !calmGlossMode && !run.color && roleKey !== "dialogue" && !run.code;
    return (
      <WorldbookGlossSpan
        key={keyPrefix}
        gloss={gloss}
        glossColor={glossColor}
        categoryBadge={categoryBadge}
        isDarkSurface={isDarkSurface}
        spanClassName={`relative inline cursor-pointer underline decoration-dotted underline-offset-[4px] ${classes.join(" ")}`}
        spanStyle={{
          ...style,
          ...(shouldTintText
            ? {
                color: glossColor,
                fontWeight: style.fontWeight ?? 500,
              }
            : {}),
          textDecorationColor: calmGlossMode
            ? "color-mix(in srgb, var(--card-accent, #6B7280) 38%, transparent)"
            : `${glossColor}8F`,
        }}
      >
        {children}
      </WorldbookGlossSpan>
    );
  }

  return (
    <span key={keyPrefix} className={classes.length > 0 ? classes.join(" ") : undefined} style={style}>
      {children}
    </span>
  );
}

export interface RenderedTheaterRunEntry {
  run: TheaterTextRun;
  index: number;
  node: React.ReactNode;
}

/**
 * Groups consecutive runs carrying `isBlockquoteLine: true` into a single styled Markdown
 * blockquote container (`role="blockquote"`, `.theater-md-blockquote`) while keeping stable
 * React keys across both static rendering and live `TheaterInkBleedText` streaming.
 */
export function groupTheaterStyledRunNodes(
  entries: RenderedTheaterRunEntry[],
  keyPrefix: string,
  isDarkSurface = false,
): React.ReactNode[] {
  const out: React.ReactNode[] = [];
  let i = 0;
  while (i < entries.length) {
    const entry = entries[i];
    if (!entry.run.isBlockquoteLine) {
      out.push(entry.node);
      i += 1;
      continue;
    }
    const startIdx = entry.index;
    const groupNodes: React.ReactNode[] = [];
    while (i < entries.length && entries[i].run.isBlockquoteLine) {
      groupNodes.push(entries[i].node);
      i += 1;
    }
    out.push(
      <span
        key={`${keyPrefix}-bq-${startIdx}`}
        role="blockquote"
        className={`theater-md-blockquote my-2 block rounded-r-[7px] border-l-[3px] px-3 py-1.5 ${
          isDarkSurface
            ? "bg-[rgba(148,163,184,0.08)]"
            : "bg-[rgba(197,162,101,0.10)]"
        }`}
        style={{
          borderLeftColor: isDarkSurface
            ? "color-mix(in srgb, var(--SmartThemeQuoteColor, #F2A8B0) 55%, transparent)"
            : "color-mix(in srgb, var(--SmartThemeQuoteColor, #9E3B49) 55%, transparent)",
        }}
      >
        {groupNodes}
      </span>,
    );
  }
  return out;
}
