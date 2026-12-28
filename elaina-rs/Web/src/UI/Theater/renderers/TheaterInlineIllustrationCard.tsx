import React, { useEffect, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import type { TheaterInlineIllustration } from "../../../Service/theaterApi";
import { dispatchOpenTheaterLightbox } from "../cardGallery";
import { theaterFoley } from "../theaterFoley";
import {
  ILLUSTRATION_LAYOUT_OVERRIDE_OPTIONS,
  parseIllustrationAspectRatio,
  setIllustrationLayoutOverride,
  type TheaterConcreteIllustrationFrameStyle,
  type TheaterIllustrationLayoutOverride,
  type TheaterResolvedIllustrationLayout,
} from "./illustratedNovelStyle";

function normalizeForAnchorMatch(text: string): string {
  return text
    .replace(/[\s\u3000]+/g, "")
    .replace(/[“”"‘’'「」『』《》〈〉（）()【】\[\]，。！？、：；…—,.!?;:*+?\\^$|{}]/g, "")
    .toLowerCase();
}

function splitAnchorWildcardFragments(rawAnchor: string): string[] {
  const cleaned = rawAnchor.trim().replace(/^\^+|\$+$/g, "");
  if (!cleaned) return [];
  return cleaned
    .split(/(?:\.\*\??|\.\+\??|\\s\*|\\s\+|\[\\s\\S\]\*\??)/)
    .map((part) => normalizeForAnchorMatch(part))
    .filter((part) => part.length > 0);
}

function matchesOrderedFragments(normPara: string, fragments: string[]): boolean {
  let pos = 0;
  for (const frag of fragments) {
    const idx = normPara.indexOf(frag, pos);
    if (idx < 0) return false;
    pos = idx + frag.length;
  }
  return true;
}

function findParagraphIndexWithCursor(
  normParas: string[],
  cursor: number,
  predicate: (para: string) => boolean,
): number {
  const start = Math.max(0, Math.min(cursor, normParas.length));
  for (let i = start; i < normParas.length; i++) {
    if (predicate(normParas[i])) return i;
  }
  for (let i = 0; i < start; i++) {
    if (predicate(normParas[i])) return i;
  }
  return -1;
}

/**
 * Match a turn's `inlineIllustrations` against an ordered list of paragraph strings.
 * Supports `.*?` / `.+` wildcard anchors (standard `st-chatu8` syntax) and advances a
 * paragraph cursor so duplicate phrases across paragraphs do not stack on paragraph 0.
 */
export function matchInlineIllustrationsToParagraphs(
  paragraphs: string[],
  illustrations: TheaterInlineIllustration[] | undefined,
): {
  byParagraph: Map<number, TheaterInlineIllustration[]>;
  unmatched: TheaterInlineIllustration[];
} {
  const byParagraph = new Map<number, TheaterInlineIllustration[]>();
  const unmatched: TheaterInlineIllustration[] = [];
  if (!illustrations || illustrations.length === 0) {
    return { byParagraph, unmatched };
  }
  const normParas = paragraphs.map((p) => normalizeForAnchorMatch(p));
  let searchCursor = 0;
  for (const item of illustrations) {
    const rawAnchor = (item.anchorText || "").trim();
    const fragments = splitAnchorWildcardFragments(rawAnchor);
    const normAnchor = normalizeForAnchorMatch(rawAnchor);
    let matchedIdx = -1;

    if (fragments.length > 1) {
      // 1. Ordered wildcard fragment match (e.g. `foo.*?bar`)
      matchedIdx = findParagraphIndexWithCursor(normParas, searchCursor, (p) =>
        matchesOrderedFragments(p, fragments),
      );
      // 2. Fallback to the longest individual fragment if one side was slightly paraphrased
      if (matchedIdx < 0) {
        const longest = [...fragments].sort((a, b) => b.length - a.length)[0];
        if (longest && longest.length >= 4) {
          matchedIdx = findParagraphIndexWithCursor(normParas, searchCursor, (p) =>
            p.includes(longest),
          );
        }
      }
    } else if (normAnchor.length >= 4) {
      // 1. Exact normalized substring match
      matchedIdx = findParagraphIndexWithCursor(normParas, searchCursor, (p) =>
        p.includes(normAnchor),
      );
      // 2. Prefix/slice match if LLM slightly altered ending punctuation or truncated the quote
      if (matchedIdx < 0 && normAnchor.length >= 10) {
        const slice = normAnchor.slice(0, Math.min(18, normAnchor.length));
        matchedIdx = findParagraphIndexWithCursor(normParas, searchCursor, (p) =>
          p.includes(slice),
        );
      }
      if (matchedIdx < 0 && normAnchor.length >= 10) {
        const tail = normAnchor.slice(Math.max(0, normAnchor.length - 16));
        matchedIdx = findParagraphIndexWithCursor(normParas, searchCursor, (p) =>
          p.includes(tail),
        );
      }
    }
    if (matchedIdx >= 0) {
      const list = byParagraph.get(matchedIdx) ?? [];
      list.push(item);
      byParagraph.set(matchedIdx, list);
      if (matchedIdx >= searchCursor) {
        searchCursor = matchedIdx + 1;
      }
    } else {
      unmatched.push(item);
    }
  }
  return { byParagraph, unmatched };
}

export interface TheaterInlineIllustrationCardProps {
  item: TheaterInlineIllustration;
  isModernSurface?: boolean;
  isDarkSurface?: boolean;
  busy?: boolean;
  layout?: TheaterResolvedIllustrationLayout;
  frameStyle?: TheaterConcreteIllustrationFrameStyle;
  figureIndex?: number;
  allowLayoutControls?: boolean;
  onChangeLayout?: (next: TheaterIllustrationLayoutOverride) => void;
  onOpenOverlay?: (path: string) => void;
  onRender?: (illustrationId: string, force?: boolean) => void;
  onDelete?: (illustrationId: string) => void;
}

export const TheaterInlineIllustrationCard: React.FC<TheaterInlineIllustrationCardProps> = ({
  item,
  isModernSurface = false,
  isDarkSurface = false,
  busy = false,
  layout = "banner",
  frameStyle = "parchment",
  figureIndex = 0,
  allowLayoutControls = true,
  onChangeLayout,
  onOpenOverlay,
  onRender,
  onDelete,
}) => {
  const [promptExpanded, setPromptExpanded] = useState(false);
  const [imageLoaded, setImageLoaded] = useState(false);

  useEffect(() => {
    setImageLoaded(false);
  }, [item.imagePath]);

  if (layout === "hidden") return null;

  const shellCls = isModernSurface
    ? isDarkSurface
      ? "border-white/12 bg-white/[0.04] text-[#D1D5DB]"
      : "border-black/10 bg-black/[0.025] text-[#374151]"
    : "border-[#C5A265]/55 bg-[#FBF6EB]/92 text-[#523E29]";
  const mutedCls = isModernSurface
    ? isDarkSurface
      ? "text-[#9CA3AF]"
      : "text-[#6B7280]"
    : "text-[#826C4F]";

  const figCode = `FIG.${String(figureIndex + 1).padStart(2, "0")}`;
  const aspectSpec = parseIllustrationAspectRatio(item.size);
  const isFloat = layout === "float-left" || layout === "float-right";

  if (item.imagePath && item.status === "ready") {
    const resolvedSrc = convertFileSrc(item.imagePath);
    const handleOpenLightbox = () => {
      theaterFoley.playClick("brass");
      if (item.imagePath) {
        if (onOpenOverlay) {
          onOpenOverlay(item.imagePath);
        } else {
          dispatchOpenTheaterLightbox({
            src: resolvedSrc,
            rawUrl: item.imagePath,
            title: item.title || "段落剧情插画",
          });
        }
      }
    };

    const handlePickLayout = (next: TheaterIllustrationLayoutOverride) => {
      theaterFoley.playClick("soft");
      if (onChangeLayout) {
        onChangeLayout(next);
      } else {
        setIllustrationLayoutOverride(item.id, next);
      }
    };

    return (
      <figure
        data-testid="theater-inline-illustration-card"
        data-illus-layout={layout}
        data-illus-frame={frameStyle}
        onClick={(e) => e.stopPropagation()}
        className={`theater-novel-illus theater-novel-illus--${layout} theater-novel-frame--${frameStyle} ${
          isDarkSurface ? "is-dark" : ""
        } ${isModernSurface ? "is-modern" : ""}`}
      >
        {frameStyle === "dossier" && (
          <div className="theater-novel-dossier-bar" aria-hidden="true">
            <span className="font-mono tracking-[0.08em]">{figCode}</span>
            <span>ARCHIVE · PLATE</span>
          </div>
        )}
        {frameStyle === "holo" && (
          <div className="theater-novel-holo-bar" aria-hidden="true">
            <span>VISUAL // {figCode}</span>
            <span>{item.size || "FRAME"}</span>
          </div>
        )}
        <button
          type="button"
          onClick={handleOpenLightbox}
          title="点击全屏赏阅内嵌插画"
          className="theater-novel-illus-media group relative block w-full overflow-hidden cursor-zoom-in"
          style={{
            aspectRatio: isFloat ? aspectSpec.ratio : undefined,
            ...(layout === "banner" || layout === "spread"
              ? { aspectRatio: aspectSpec.ratio }
              : {}),
          }}
        >
          {!imageLoaded && (
            <span
              aria-hidden="true"
              className="theater-novel-illus-skeleton absolute inset-0 block"
            />
          )}
          <img
            src={resolvedSrc}
            alt={item.title || "段落剧情插画"}
            onLoad={() => setImageLoaded(true)}
            onError={() => setImageLoaded(true)}
            className={`theater-novel-illus-img h-full w-full object-cover transition-all duration-300 group-hover:scale-[1.015] ${
              imageLoaded ? "opacity-100" : "opacity-0"
            }`}
          />
          <span className="pointer-events-none absolute right-2 bottom-2 rounded-full bg-black/62 px-2 py-0.5 text-[10px] text-white opacity-0 transition-opacity group-hover:opacity-100">
            点击全屏
          </span>
        </button>
        <figcaption className={`theater-novel-illus-caption ${mutedCls}`}>
          <div className="flex min-w-0 items-center justify-between gap-2">
            <div className="flex min-w-0 items-center gap-1.5">
              {frameStyle === "ink" && (
                <span className="theater-novel-ink-seal" aria-hidden="true">
                  印
                </span>
              )}
              <span className="truncate font-medium">
                {frameStyle === "polaroid" ? "" : "✦ "}
                {item.title || "段落插画"}
              </span>
              {item.size && frameStyle !== "polaroid" && frameStyle !== "holo" && (
                <span className="shrink-0 rounded border border-current/20 px-1 py-0.2 font-mono text-[9.5px] opacity-75">
                  {item.size}
                </span>
              )}
            </div>
            {allowLayoutControls && (
              <div
                role="group"
                aria-label="插画版式切换"
                className="theater-novel-layout-strip flex shrink-0 items-center gap-0.5"
              >
                {ILLUSTRATION_LAYOUT_OVERRIDE_OPTIONS.map((opt) => {
                  const active = layout === opt.value;
                  return (
                    <button
                      key={opt.value}
                      type="button"
                      aria-pressed={active}
                      onClick={() => handlePickLayout(opt.value)}
                      title={`切换为${opt.label}排布`}
                      className={`rounded px-1 py-0.5 text-[9.5px] leading-none transition-colors cursor-pointer ${
                        active
                          ? "bg-current/15 font-semibold opacity-100"
                          : "opacity-60 hover:opacity-100"
                      }`}
                    >
                      {opt.label}
                    </button>
                  );
                })}
              </div>
            )}
          </div>
          <div className="mt-1 flex flex-wrap items-center justify-end gap-2.5 text-[10px] opacity-85">
            <button
              type="button"
              onClick={() => setPromptExpanded((v) => !v)}
              className="hover:underline cursor-pointer"
            >
              {promptExpanded ? "收起提示词" : "提示词"}
            </button>
            {onRender && (
              <button
                type="button"
                disabled={busy}
                onClick={() => onRender(item.id, true)}
                className="hover:underline disabled:opacity-45 cursor-pointer"
              >
                {busy ? "重绘中…" : "重绘"}
              </button>
            )}
            {onDelete && (
              <button
                type="button"
                disabled={busy}
                onClick={() => onDelete(item.id)}
                className="text-[#B84A58] hover:underline disabled:opacity-45 cursor-pointer"
              >
                移除
              </button>
            )}
          </div>
        </figcaption>
        {promptExpanded && (
          <div className={`mt-1.5 rounded border border-current/15 bg-black/[0.03] px-2 py-1.5 font-mono text-[10px] leading-relaxed break-words select-text ${mutedCls}`}>
            {item.prompt}
          </div>
        )}
      </figure>
    );
  }

  return (
    <div
      onClick={(e) => e.stopPropagation()}
      className={`my-2.5 rounded-[10px] border px-3 py-2 text-[11px] ${shellCls}`}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-1.5">
          <span className="font-medium truncate">
            ✦ {item.title || "待绘段落插画"}
          </span>
          {item.size && (
            <span className="rounded border border-current/20 px-1 font-mono text-[9.5px] opacity-80">
              {item.size}
            </span>
          )}
          <span className={`text-[10px] ${item.status === "error" ? "text-[#C0444E]" : mutedCls}`}>
            {item.status === "generating"
              ? "绘制中…"
              : item.status === "error"
                ? `失败：${item.error || "未知错误"}`
                : "已规划分镜"}
          </span>
        </div>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setPromptExpanded((v) => !v)}
            className={`text-[10.5px] hover:underline cursor-pointer ${mutedCls}`}
          >
            {promptExpanded ? "收起提示词" : "提示词"}
          </button>
          {onRender && (
            <button
              type="button"
              disabled={busy}
              onClick={() => onRender(item.id, false)}
              className="rounded border border-current/25 px-2 py-0.5 text-[10.5px] font-medium hover:bg-black/5 disabled:opacity-45 cursor-pointer"
            >
              {busy ? "绘制中…" : "✦ 绘出此图"}
            </button>
          )}
          {onDelete && (
            <button
              type="button"
              disabled={busy}
              onClick={() => onDelete(item.id)}
              className="text-[10.5px] text-[#B84A58] hover:underline disabled:opacity-45 cursor-pointer"
            >
              移除
            </button>
          )}
        </div>
      </div>
      {promptExpanded && (
        <div className={`mt-1.5 rounded border border-current/15 bg-black/[0.03] px-2 py-1.5 font-mono text-[10px] leading-relaxed break-words select-text ${mutedCls}`}>
          {item.prompt}
        </div>
      )}
    </div>
  );
};
