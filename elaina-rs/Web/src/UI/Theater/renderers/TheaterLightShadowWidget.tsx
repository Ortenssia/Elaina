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

export interface TheaterLightShadowWidgetProps {
  html: string;
  title?: string;
  stageTheme?: TheaterStageSurfaceTheme;
  cardAccent?: CardAccentPalette | null;
  preserveWhitespace?: boolean;
  className?: string;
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
]);

function sanitizeStyleCss(rawCss: string): string {
  // Strip `@import` in main-origin Shadow DOM to keep network font/CSS fetches inside isolated sandboxes.
  let css = rawCss.replace(/@import\b[^;]+;?/gi, "");
  // Multi-pass scrub against obfuscated `javasjavascript:cript:` or breakout tokens.
  for (let pass = 0; pass < 3; pass += 1) {
    const next = css
      .replace(/expression\s*\(/gi, "/*blocked*/(")
      .replace(/(?:java|vb)script\s*:/gi, "")
      .replace(/<\/style/gi, "");
    if (next === css) break;
    css = next;
  }
  return css;
}

/**
 * Sanitizes static HTML+CSS light-frontend fragments for zero-iframe Shadow DOM rendering.
 * Strips executable elements, inline event handlers, and `javascript:` / `vbscript:` URLs.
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
    if (DANGEROUS_TAGS.has(el.tagName)) {
      el.remove();
      continue;
    }
    for (const attr of Array.from(el.attributes)) {
      const lname = attr.name.toLowerCase();
      const val = attr.value.trim();
      if (lname.startsWith("on") || lname === "srcdoc") {
        el.removeAttribute(attr.name);
        continue;
      }
      if (
        (lname === "href" ||
          lname === "src" ||
          lname === "xlink:href" ||
          lname === "action" ||
          lname === "formaction") &&
        /^(?:javascript|vbscript|data\s*:\s*text\/html)/i.test(val)
      ) {
        el.removeAttribute(attr.name);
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
  }) => {
    const hostRef = useRef<HTMLDivElement | null>(null);
    const shadowRef = useRef<ShadowRoot | null>(null);
    const [galleryRev, setGalleryRev] = useState(getLocalGalleryVersion);

    useEffect(() => subscribeLocalGalleryChanges(() => setGalleryRev(getLocalGalleryVersion())), []);

    useEffect(() => {
      const host = hostRef.current;
      if (!host) return;
      if (!shadowRef.current) {
        shadowRef.current = host.shadowRoot ?? host.attachShadow({ mode: "open" });
      }
      const shadow = shadowRef.current;
      const { styles, bodyHtml } = sanitizeStaticLightHtml(html);
      const tokens = resolveSmartThemeTokens(stageTheme, cardAccent);
      const smartThemeCss = buildSmartThemeCssBlock(stageTheme, ":host", cardAccent);

      const baseReset = `
        ${smartThemeCss}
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
      `;

      const frag = document.createDocumentFragment();
      for (const css of [baseReset, ...styles]) {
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
    }, [html, title, stageTheme, cardAccent, preserveWhitespace, galleryRev]);

    return (
      <div
        ref={hostRef}
        aria-label={title || "轻前端排版组件"}
        className={`w-full max-w-full overflow-x-auto select-text ${className}`}
      />
    );
  },
);
