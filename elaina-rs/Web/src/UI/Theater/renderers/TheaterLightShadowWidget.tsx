import React, { useEffect, useRef, useState } from "react";
import {
  buildSmartThemeCssBlock,
  resolveSmartThemeTokens,
  type CardAccentPalette,
  type TheaterStageSurfaceTheme,
} from "../../../Sandbox/themeTokens";
import {
  dispatchAutoCacheGalleryImage,
  dispatchOpenTheaterLightbox,
  getLocalGalleryVersion,
  resolveLocalGalleryOverride,
  subscribeLocalGalleryChanges,
} from "../cardGallery";
import { normalizeStaticLightHtmlFragment } from "./tavernCompatPipeline";

export interface TheaterLightShadowWidgetProps {
  html: string;
  title?: string;
  stageTheme?: TheaterStageSurfaceTheme;
  cardAccent?: CardAccentPalette | null;
  preserveWhitespace?: boolean;
  className?: string;
  /** Optional page-scoped CSS stylesheets hoisted from shared-stylesheet preset regexes (e.g. Hemini). */
  sharedStyles?: string[];
  /** Optional callback for clickable option lists (e.g. Hemini `<div class="hm-options" data-hemini-options="1">`). */
  onSetInput?: (text: string) => void;
}

const DANGEROUS_TAGS = new Set([
  "SCRIPT",
  "IFRAME",
  "OBJECT",
  "EMBED",
  "APPLET",
  "BASE",
  "META",
  "LINK",
  "FRAME",
  "FRAMESET",
  "FORM",
  "TEMPLATE",
  "FOREIGNOBJECT",
  "USE",
  "SET",
  "ANIMATE",
  "ANIMATEMOTION",
  "ANIMATETRANSFORM",
  "HANDLER",
  "LISTENER",
]);

const URL_ATTRIBUTES = new Set([
  "href",
  "src",
  "xlink:href",
  "action",
  "formaction",
  "poster",
  "background",
]);

function isSafeStaticShadowUrl(rawValue: string): boolean {
  const normalized = rawValue.replace(/[\u0000-\u0020\u007f]+/g, "");
  if (!normalized) return false;
  const lower = normalized.toLowerCase();
  if (lower.startsWith("#")) return true;
  if (lower.startsWith("/")) return !lower.startsWith("//");
  if (/^https?:\/\//i.test(lower)) return true;
  if (lower.startsWith("data:image/")) {
    return !/^data:image\/svg\+xml\b/i.test(lower);
  }
  const colonIdx = lower.indexOf(":");
  if (colonIdx === -1) return !lower.startsWith("//");
  const firstDelimiter = lower.search(/[/?#]/);
  if (firstDelimiter !== -1 && colonIdx > firstDelimiter) {
    return !lower.startsWith("//");
  }
  return false;
}

function sanitizeStyleCss(rawCss: string): string {
  // Strip `@import` in main-origin Shadow DOM to keep network font/CSS fetches inside isolated sandboxes.
  let css = rawCss.replace(/@import\b[^;]+;?/gi, "");
  // Multi-pass scrub against obfuscated `javasjavascript:cript:` or breakout tokens.
  for (let pass = 0; pass < 3; pass += 1) {
    const next = css
      .replace(/expression\s*\(/gi, "/*blocked*/(")
      .replace(/(?:java|vb)script\s*:/gi, "")
      .replace(/data\s*:\s*(?:text\/html|image\/svg\+xml)/gi, "")
      .replace(/<\/style/gi, "");
    if (next === css) break;
    css = next;
  }
  return css;
}

/**
 * Sanitizes static HTML+CSS light-frontend fragments for zero-iframe Shadow DOM rendering.
 * Enforces case-insensitive dangerous-tag stripping, inline handler removal, and strict URL scheme allowlisting.
 */
function sanitizeStaticLightHtml(rawHtml: string): { styles: string[]; bodyHtml: string } {
  const parser = new DOMParser();
  const doc = parser.parseFromString(rawHtml, "text/html");
  const styles: string[] = [];

  for (const st of Array.from(doc.querySelectorAll("style"))) {
    // Reject foreign-content `<svg><style>` / `<math><style>` where HTML5 decodes entities.
    if (st.closest("svg, math")) {
      st.remove();
      continue;
    }
    const css = sanitizeStyleCss(st.textContent ?? "");
    if (css.trim()) styles.push(css);
    st.remove();
  }

  const root = doc.body || doc.documentElement;
  for (const el of Array.from(root.querySelectorAll("*"))) {
    const tagUpper = el.tagName.toUpperCase();
    if (DANGEROUS_TAGS.has(tagUpper)) {
      el.remove();
      continue;
    }
    for (const attr of Array.from(el.attributes)) {
      const lname = attr.name.toLowerCase();
      if (lname.startsWith("on") || lname === "srcdoc") {
        el.removeAttribute(attr.name);
        continue;
      }
      if (URL_ATTRIBUTES.has(lname)) {
        if (!isSafeStaticShadowUrl(attr.value)) {
          el.removeAttribute(attr.name);
        }
        continue;
      }
      if (lname === "style") {
        const cleanedStyle = sanitizeStyleCss(attr.value);
        if (cleanedStyle !== attr.value) {
          el.setAttribute(attr.name, cleanedStyle);
        }
      }
    }
  }

  return { styles, bodyHtml: root.innerHTML };
}

/**
 * Ultra-lightweight Shadow DOM renderer for pure HTML+CSS light-frontend card blocks
 * (SMS/chat bubbles, `<details>` foldouts, badges, character stat plaques, CG plates).
 * - Zero iframe process overhead & instant paint.
 * - Uses programmatic `<style>` DOM nodes (`textContent`) to eliminate `</style>` XSS breakout.
 */
export const TheaterLightShadowWidget: React.FC<TheaterLightShadowWidgetProps> = React.memo(
  ({
    html,
    title,
    stageTheme = "parchment",
    cardAccent = null,
    preserveWhitespace = false,
    className = "",
    sharedStyles,
    onSetInput,
  }) => {
    const hostRef = useRef<HTMLDivElement | null>(null);
    const shadowRef = useRef<ShadowRoot | null>(null);
    const onSetInputRef = useRef(onSetInput);
    onSetInputRef.current = onSetInput;
    const [galleryRev, setGalleryRev] = useState(getLocalGalleryVersion);

    useEffect(() => subscribeLocalGalleryChanges(() => setGalleryRev(getLocalGalleryVersion())), []);

    const sharedStylesKey = sharedStyles?.length ? sharedStyles.join("\n/*---*/\n") : "";

    useEffect(() => {
      const host = hostRef.current;
      if (!host) return;
      if (!shadowRef.current) {
        shadowRef.current = host.shadowRoot ?? host.attachShadow({ mode: "open" });
      }
      const shadow = shadowRef.current;
      const normalizedHtml = normalizeStaticLightHtmlFragment(html);
      const { styles, bodyHtml } = sanitizeStaticLightHtml(normalizedHtml);
      const hoistedStyles = (sharedStyles ?? [])
        .map((css) => sanitizeStyleCss(css))
        .filter((css) => css.trim().length > 0);
      const tokens = resolveSmartThemeTokens(stageTheme, cardAccent);
      const smartThemeCss = buildSmartThemeCssBlock(stageTheme, ":host", cardAccent);
      const isDarkHost = tokens.dataTheme === "dark";
      const distinctDarkQuoteFix =
        isDarkHost &&
        tokens.vars["--SmartThemeQuoteColor"]?.toLowerCase() ===
          tokens.vars["--SmartThemeBodyColor"]?.toLowerCase()
          ? ":host { --SmartThemeQuoteColor: #F2A8B0; }"
          : "";

      const baseReset = `
        ${smartThemeCss}
        ${distinctDarkQuoteFix}
        :host {
          display: block;
          width: 100%;
          box-sizing: border-box;
          font-family: var(--font-serif, "LXGW WenKai", "Noto Serif SC Variable", "Noto Serif SC", "Source Han Serif SC", "Songti SC", Georgia, serif);
          font-synthesis-weight: none;
          font-size: inherit;
          color: ${tokens.vars["--SmartThemeBodyColor"]};
          line-height: inherit;
          overflow-x: auto;
          ${preserveWhitespace ? "white-space: pre-wrap; word-break: break-word;" : ""}
        }
        *, *::before, *::after { box-sizing: border-box; }
        img { max-width: 100%; height: auto; border-radius: 6px; cursor: zoom-in; }
        [role="img"] { cursor: zoom-in; }
        details > summary { cursor: pointer; }
        details > summary.elaina-auto-summary {
          display: inline-flex;
          align-items: center;
          gap: 6px;
          padding: 4px 10px;
          border-radius: 7px;
          font-size: 0.9em;
          font-weight: 500;
          border: 1px solid var(--SmartThemeBorderColor, rgba(148, 163, 184, 0.3));
          background: var(--SmartThemeChatTintColor, rgba(148, 163, 184, 0.08));
          color: var(--SmartThemeBodyColor);
          user-select: none;
        }
        pre.elaina-md-codeblock {
          margin: 8px 0 4px;
          padding: 10px 12px;
          border-radius: 8px;
          border: 1px solid var(--SmartThemeBorderColor, rgba(148, 163, 184, 0.28));
          background: ${isDarkHost ? "rgba(17, 19, 24, 0.88)" : "rgba(246, 244, 239, 0.92)"};
          color: var(--SmartThemeBodyColor);
          font-family: var(--font-serif, "LXGW WenKai", "Noto Serif SC", serif);
          font-size: 0.92em;
          line-height: 1.65;
          white-space: pre-wrap;
          word-break: break-word;
          overflow-x: auto;
        }
        pre.elaina-md-codeblock > code {
          font-family: inherit;
          background: transparent;
          padding: 0;
        }
        hr {
          border: 0;
          height: 1px;
          margin: 10px 0;
          background: var(--SmartThemeBorderColor, rgba(148, 163, 184, 0.3));
        }
        [data-hemini-options="1"] option {
          cursor: pointer;
          border-radius: 6px;
          padding: 0.4em 0.65em !important;
          margin: 0.2em 0;
          transition: background-color 0.16s ease, color 0.16s ease;
        }
        [data-hemini-options="1"] option:hover {
          background-color: color-mix(in srgb, currentColor 8%, transparent);
        }
        [data-ta-inline-inner="1"][aria-expanded="true"] {
          color: inherit !important;
          background: color-mix(in srgb, currentColor 10%, transparent) !important;
        }
      `;

      const frag = document.createDocumentFragment();
      for (const css of [baseReset, ...hoistedStyles, ...styles]) {
        const styleEl = document.createElement("style");
        styleEl.textContent = css;
        frag.appendChild(styleEl);
      }
      const wrapper = document.createElement("div");
      wrapper.className = "elaina-shadow-light-root";
      wrapper.setAttribute("data-theme", tokens.dataTheme);
      wrapper.innerHTML = preserveWhitespace
        ? bodyHtml.replace(/^(?:[ \t]*\r?\n)+/, "").replace(/(?:\r?\n[ \t]*)+$/, "")
        : bodyHtml;
      frag.appendChild(wrapper);
      shadow.replaceChildren(frag);

      // Apply local gallery overrides, auto-cache, click-to-lightbox, and repeatable retry placeholders.
      for (const img of Array.from(shadow.querySelectorAll("img"))) {
        const rawSrc = img.getAttribute("src") || "";
        const localOverride = resolveLocalGalleryOverride(rawSrc);
        if (localOverride) {
          img.setAttribute("src", localOverride);
        } else if (/^https?:\/\//i.test(rawSrc)) {
          img.addEventListener(
            "load",
            () => {
              dispatchAutoCacheGalleryImage(rawSrc);
            },
            { once: true },
          );
        }
        img.loading = "lazy";
        img.decoding = "async";
        img.referrerPolicy = "no-referrer";
        img.addEventListener("click", (ev) => {
          ev.stopPropagation();
          const currentSrc = img.getAttribute("src") || rawSrc;
          if (currentSrc) {
            dispatchOpenTheaterLightbox({
              src: currentSrc,
              rawUrl: rawSrc || currentSrc,
              title: img.getAttribute("alt") || title || "插图",
            });
          }
        });
        let retryAttempt = 0;
        img.addEventListener("error", () => {
          const rect = img.getBoundingClientRect();
          const pRect = img.parentElement?.getBoundingClientRect();
          const attrW = Number(img.getAttribute("width"));
          const attrH = Number(img.getAttribute("height"));
          const isCompact =
            (pRect !== undefined && pRect.width > 0 && pRect.width <= 64) ||
            (Number.isFinite(attrW) && attrW > 0 && attrW <= 64) ||
            (Number.isFinite(attrH) && attrH > 0 && attrH <= 64) ||
            (rect.width > 24 && rect.width <= 64) ||
            (rect.height > 24 && rect.height <= 64);
          img.style.display = "none";
          if (img.parentNode?.querySelector("[data-elaina-img-fallback='1']")) return;
          const fallback = document.createElement(isCompact ? "button" : "span");
          if (fallback instanceof HTMLButtonElement) fallback.type = "button";
          fallback.setAttribute("data-elaina-img-fallback", "1");
          if (isCompact) {
            fallback.title = `加载失败，点击重试${img.alt ? `（${img.alt}）` : ""}`;
            fallback.setAttribute("aria-label", fallback.title);
            fallback.style.cssText =
              "display:inline-flex;align-items:center;justify-content:center;width:100%;height:100%;min-width:20px;min-height:20px;max-width:64px;max-height:64px;padding:0;border-radius:9999px;border:1px solid rgba(197,162,101,0.52);background:rgba(250,243,228,0.88);color:#7A542E;font-size:13px;line-height:1;cursor:pointer;box-sizing:border-box;";
            fallback.textContent = "↻";
          } else {
            fallback.style.cssText =
              "display:inline-flex;align-items:center;gap:6px;padding:4px 9px;border-radius:6px;border:1px solid rgba(197,162,101,0.55);background:#FAF3E4;color:#7A542E;font-size:11px;cursor:pointer;";
            fallback.textContent = `▲ 插图暂不可达${img.alt ? `（${img.alt}）` : ""} · 点击重试`;
          }
          fallback.addEventListener("click", (ev) => {
            ev.stopPropagation();
            retryAttempt += 1;
            const retrySrc = resolveLocalGalleryOverride(rawSrc) || rawSrc;
            if (retrySrc) {
              img.style.display = "";
              fallback.remove();
              img.setAttribute(
                "src",
                /^https?:\/\//i.test(retrySrc)
                  ? `${retrySrc}${retrySrc.includes("?") ? "&" : "?"}_r=${Date.now()}_${retryAttempt}`
                  : retrySrc,
              );
            }
          });
          img.parentNode?.insertBefore(fallback, img.nextSibling);
        });
      }

      // Support CSS background-image `role="img"` gallery tiles (e.g. Arika dual plates) clicking into lightbox.
      for (const tile of Array.from(shadow.querySelectorAll('[role="img"]'))) {
        const styleAttr = tile.getAttribute("style") || "";
        const urlMatch = styleAttr.match(/url\(\s*['"]?([^'")]+)['"]?\s*\)/i);
        if (!urlMatch?.[1]) continue;
        const rawUrl = urlMatch[1].trim();
        const localOverride = resolveLocalGalleryOverride(rawUrl);
        if (localOverride) {
          tile.setAttribute("style", styleAttr.replace(rawUrl, localOverride));
        } else if (/^https?:\/\//i.test(rawUrl)) {
          dispatchAutoCacheGalleryImage(rawUrl);
        }
        tile.addEventListener("click", (ev) => {
          ev.stopPropagation();
          dispatchOpenTheaterLightbox({
            src: resolveLocalGalleryOverride(rawUrl) || rawUrl,
            rawUrl,
            title: tile.getAttribute("aria-label") || title || "插图",
          });
        });
      }
      // Native safe interaction shims inside Shadow DOM:
      // 1. TRANS-AM masked inline inner thoughts (`[data-ta-inline-inner="1"]`) click/Enter toggle.
      for (const spoiler of Array.from(shadow.querySelectorAll('[data-ta-inline-inner="1"]'))) {
        const toggleReveal = (ev: Event) => {
          ev.stopPropagation();
          const expanded = spoiler.getAttribute("aria-expanded") === "true";
          spoiler.setAttribute("aria-expanded", expanded ? "false" : "true");
        };
        spoiler.addEventListener("click", toggleReveal);
        spoiler.addEventListener("keydown", (ev) => {
          const ke = ev as KeyboardEvent;
          if (ke.key === "Enter" || ke.key === " ") {
            ke.preventDefault();
            toggleReveal(ev);
          }
        });
      }

      // 2. Hemini guided action options (`[data-hemini-options="1"] option`) fill composer on click.
      for (const opt of Array.from(shadow.querySelectorAll('[data-hemini-options="1"] option'))) {
        opt.setAttribute("role", "button");
        opt.setAttribute("tabindex", "0");
        const pick = (ev: Event) => {
          ev.stopPropagation();
          const text = (opt.textContent ?? "").trim();
          if (text && onSetInputRef.current) {
            onSetInputRef.current(text);
          }
        };
        opt.addEventListener("click", pick);
        opt.addEventListener("keydown", (ev) => {
          const ke = ev as KeyboardEvent;
          if (ke.key === "Enter" || ke.key === " ") {
            ke.preventDefault();
            pick(ev);
          }
        });
      }
    }, [html, title, stageTheme, cardAccent, preserveWhitespace, galleryRev, sharedStylesKey]);

    return (
      <div
        ref={hostRef}
        aria-label={title || "轻前端排版组件"}
        className={`w-full max-w-full overflow-x-auto select-text ${className}`}
      />
    );
  },
);
