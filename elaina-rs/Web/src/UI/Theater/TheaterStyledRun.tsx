import React, { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type { TheaterTextRun } from "./theaterRichText";
import type { TheaterTypographyConfig } from "./theaterTypography";
import {
  dispatchAutoCacheGalleryImage,
  dispatchOpenTheaterLightbox,
  getLocalGalleryVersion,
  isGalleryAutoCacheEnabled,
  resolveLocalGalleryOverride,
  subscribeLocalGalleryChanges,
} from "./cardGallery";

const TheaterInlineImagePlate: React.FC<{ url: string; alt: string }> = ({ url, alt }) => {
  const [retryNonce, setRetryNonce] = useState(0);
  const [failed, setFailed] = useState(false);
  const [, setGalleryRev] = useState(getLocalGalleryVersion);

  useEffect(() => subscribeLocalGalleryChanges(() => setGalleryRev(getLocalGalleryVersion())), []);

  const localOverride = resolveLocalGalleryOverride(url);
  const baseSrc = localOverride || url;
  const effectiveSrc =
    retryNonce > 0 && /^https?:\/\//i.test(baseSrc)
      ? `${baseSrc}${baseSrc.includes("?") ? "&" : "?"}_r=${retryNonce}`
      : baseSrc;

  useEffect(() => {
    setFailed(false);
    setRetryNonce(0);
  }, [baseSrc]);

  return (
    <span
      onClick={(e) => e.stopPropagation()}
      className="my-2.5 block max-w-full overflow-hidden rounded-[10px] border border-[#C5A265]/48 bg-[#FBF6EB]/92 p-1.5 shadow-[0_3px_12px_rgba(72,54,34,0.08)]"
    >
      {failed ? (
        <span className="flex flex-wrap items-center justify-between gap-2 px-2.5 py-2 text-[11.5px] text-[#7A542E]">
          <span className="min-w-0 truncate">
            ▲ 插图暂不可达{alt ? `（${alt}）` : ""}
          </span>
          <span className="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              onClick={() => {
                setFailed(false);
                setRetryNonce((n) => n + 1);
              }}
              className="rounded border border-[#C5A265]/60 bg-[#FFFBF2] px-2 py-0.5 text-[10.5px] text-[#5C3D1E] hover:border-[#9E3B49] cursor-pointer"
            >
              ↻ 重试
            </button>
            <button
              type="button"
              onClick={() => {
                try {
                  void navigator.clipboard?.writeText(url);
                } catch {
                  // ignore
                }
              }}
              className="rounded border border-[#C5A265]/50 bg-[#F4EAD6] px-2 py-0.5 text-[10.5px] text-[#6B5439] hover:text-[#2B1F16] cursor-pointer"
              title={url}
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
              src: effectiveSrc,
              rawUrl: url,
              title: alt || "正文插图",
            })
          }
          title="点击全屏赏阅"
          className="group relative block w-full overflow-hidden rounded-[7px] bg-[#EFE5D1]/65 text-center cursor-zoom-in"
        >
          <img
            src={effectiveSrc}
            alt={alt || "插图"}
            loading="lazy"
            decoding="async"
            onLoad={() => {
              if (!localOverride && /^https?:\/\//i.test(url) && isGalleryAutoCacheEnabled()) {
                dispatchAutoCacheGalleryImage(url);
              }
            }}
            onError={() => setFailed(true)}
            className="mx-auto max-h-[460px] max-w-full rounded-[6px] object-contain transition-transform duration-300 group-hover:scale-[1.01]"
          />
          <span className="pointer-events-none absolute right-2 bottom-2 rounded-full border border-[#E5C98E]/70 bg-[#231B16]/72 px-2 py-0.5 text-[10px] text-[#F9F2E4] opacity-0 transition-opacity group-hover:opacity-100">
            {localOverride ? "本地图包 · 全屏赏阅" : "点击全屏赏阅"}
          </span>
        </button>
      )}
      {alt && !failed && (
        <span className="mt-1 block px-1 text-center font-serif text-[11px] italic text-[#7D684E]">
          {alt}
        </span>
      )}
    </span>
  );
};

function formatGlossTooltipText(raw: string): string {
  const cleaned = (raw || "")
    .replace(/\r\n/g, "\n")
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/<\/?[A-Za-z][A-Za-z0-9_-]*(?:\s[^>]*)?>/g, "")
    .replace(/^[ \t]*[_\-=~*·•—─━]{3,}[ \t]*$/gm, "")
    .replace(/[_\-=]{6,}/g, " ")
    .split("\n")
    .map((line) => line.replace(/[ \t]+/g, " ").trim())
    .filter(Boolean)
    .join("\n");
  return cleaned.length > 160 ? `${cleaned.slice(0, 160)}……` : cleaned;
}

const WorldbookGlossSpan: React.FC<{
  gloss: NonNullable<TheaterTextRun["worldbookGloss"]>;
  glossColor: string;
  categoryBadge: string;
  spanClassName: string;
  spanStyle: React.CSSProperties;
  children: React.ReactNode;
}> = ({ gloss, glossColor, categoryBadge, spanClassName, spanStyle, children }) => {
  const triggerRef = useRef<HTMLSpanElement | null>(null);
  const [tipPos, setTipPos] = useState<{
    left: number;
    top?: number;
    bottom?: number;
  } | null>(null);

  const snippet = formatGlossTooltipText(gloss.content);

  useEffect(() => {
    if (!tipPos || typeof window === "undefined") return;
    const dismiss = () => setTipPos(null);
    window.addEventListener("scroll", dismiss, true);
    window.addEventListener("resize", dismiss);
    return () => {
      window.removeEventListener("scroll", dismiss, true);
      window.removeEventListener("resize", dismiss);
    };
  }, [tipPos]);

  const handleEnter = () => {
    const el = triggerRef.current;
    if (!el || typeof window === "undefined") return;
    const rect = el.getBoundingClientRect();
    const tipWidth = Math.min(284, Math.max(220, window.innerWidth - 24));
    const margin = 12;
    const centeredLeft = rect.left + rect.width / 2 - tipWidth / 2;
    const clampedLeft = Math.max(
      margin,
      Math.min(centeredLeft, window.innerWidth - tipWidth - margin),
    );
    const placeBelow = rect.top < 176;
    setTipPos(
      placeBelow
        ? { left: clampedLeft, top: Math.min(window.innerHeight - 160, rect.bottom + 8) }
        : { left: clampedLeft, bottom: Math.max(12, window.innerHeight - rect.top + 8) },
    );
  };

  return (
    <span
      ref={triggerRef}
      onMouseEnter={handleEnter}
      onMouseLeave={() => setTipPos(null)}
      className={spanClassName}
      style={spanStyle}
    >
      {children}
      {tipPos &&
        typeof document !== "undefined" &&
        createPortal(
          <span
            role="tooltip"
            className="pointer-events-none fixed z-[92] w-[284px] max-w-[calc(100vw-24px)] rounded-[9px] border border-[#C8B289] bg-[#FBF6EA]/98 p-2.5 text-left not-italic font-normal leading-relaxed text-[#2F2418] shadow-[0_12px_28px_rgba(52,36,18,0.24)]"
            style={{
              fontSize: "12px",
              left: `${tipPos.left}px`,
              ...(tipPos.top !== undefined ? { top: `${tipPos.top}px` } : {}),
              ...(tipPos.bottom !== undefined ? { bottom: `${tipPos.bottom}px` } : {}),
            }}
          >
            <span className="mb-1 flex items-center justify-between gap-2 border-b border-[#E3D3B3] pb-1">
              <span className="flex items-center gap-1.5 min-w-0">
                <span
                  className="shrink-0 rounded px-1 py-[1px] text-[9.5px] font-medium"
                  style={{ backgroundColor: `${glossColor}18`, color: glossColor }}
                >
                  {categoryBadge}
                </span>
                <span className="truncate font-semibold" style={{ color: glossColor }}>
                  {gloss.entryName}
                </span>
              </span>
              <span className="shrink-0 max-w-[116px] truncate text-[10px] text-[#8E7757]">
                {gloss.worldbookName}
              </span>
            </span>
            <span className="block max-h-[120px] overflow-hidden whitespace-pre-line break-words text-[11.5px] leading-[1.55] text-[#473828]">
              {snippet || "（该世界书条目暂无纯文本摘要）"}
            </span>
          </span>,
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
): React.ReactNode {
  if (run.isLineBreak) {
    return <br key={keyPrefix} />;
  }

  if (run.inlineImage) {
    return (
      <TheaterInlineImagePlate
        key={keyPrefix}
        url={run.inlineImage.url}
        alt={run.inlineImage.alt}
      />
    );
  }

  // Fenced monospace block (ASCII plates, logs, letters, or raw-preserved status frames)
  if (run.codeBlock) {
    return (
      <span
        key={keyPrefix}
        className="my-2.5 block overflow-x-auto rounded-[9px] border border-[#D4C09B]/85 bg-[#F5ECDB]/92 px-3 py-2.5 font-mono text-[12px] leading-[1.6] text-[#3B2E24] whitespace-pre shadow-[inset_0_1px_0_rgba(255,253,246,0.75)] select-text"
      >
        {textSlice}
      </span>
    );
  }

  const roleKey = run.semantic ?? "narration";
  const roleStyle = typography.roles[roleKey] ?? typography.roles.narration;

  // Build inline style & classes. Explicit card author `<font color>` / `<span>` takes precedence.
  const style: React.CSSProperties = {};
  const classes: string[] = [];

  if (run.code) {
    classes.push(
      "px-1 py-0.5 rounded bg-[#EFE6D4] border border-[#C5A265]/35 font-mono text-[0.88em] text-[#5C4426]",
    );
  } else {
    style.color = run.color ?? roleStyle.color;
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

  // Standalone `【...】` scene / location header banner
  if (run.isHeadingLine) {
    return (
      <span
        key={keyPrefix}
        className="my-2 flex items-center gap-2 text-[0.92em] tracking-[0.06em]"
        style={{
          color: run.color ?? roleStyle.color,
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
        spanClassName={`relative inline cursor-help underline decoration-dotted underline-offset-[4px] ${classes.join(" ")}`}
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
