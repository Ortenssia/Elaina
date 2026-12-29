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
  getActiveLocalGalleryCardId,
  getLocalGalleryVersion,
  resolveLocalGalleryOverride,
  subscribeLocalGalleryChanges,
} from "../cardGallery";
import {
  isTheaterProxyUrl,
  isTheaterSandboxAssetUrl,
  resolveTheaterImageUrl,
  rewriteCssUrlsForTheaterMedia,
  stripInternalRetryParams,
} from "../../../Service/theaterMediaProxy";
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
  if (isTheaterProxyUrl(normalized) || isTheaterSandboxAssetUrl(normalized)) return true;
  const lower = normalized.toLowerCase();
  if (lower.startsWith("#")) return true;
  if (lower.startsWith("/")) return !lower.startsWith("//");
  if (/^https?:\/\//i.test(lower)) return true;
  if (lower.startsWith("asset:")) return true;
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

function rewriteShadowVhInDeclarations(decls: string): string {
  if (!decls || !/(?:d|s|l)?vh\b/i.test(decls)) return decls;
  const rewriteVal = (val: string) =>
    val.replace(
      /(?<![.\w-])(\d+(?:\.\d+)?|\.\d+)(?:d|s|l)?vh\b/gi,
      (match, rawNum: string) => {
        const num = Number.parseFloat(rawNum);
        if (!Number.isFinite(num) || num <= 0) return match;
        if (Math.abs(num - 100) < 1e-6) {
          return "var(--elaina-stage-vh, 680px)";
        }
        const factor = Number((num / 100).toFixed(4));
        return `calc(var(--elaina-stage-vh, 680px) * ${factor})`;
      },
    );
  return decls.replace(
    /(?<![-\w])((?:(?:min-|max-)?height|flex-basis|grid-template-rows|--[\w-]+)\s*:\s*)([^;{}]+)(?=[;}]|$)/gi,
    (full, propPrefix: string, rawVal: string) => {
      if (!/(?:d|s|l)?vh\b/i.test(rawVal)) return full;
      const nextVal = rewriteVal(rawVal);
      return nextVal === rawVal ? full : `${propPrefix}${nextVal}`;
    },
  );
}

function rewriteShadowSelectorList(prelude: string): string {
  if (!prelude || !/(?::root|\b(?:html|body)\b)/i.test(prelude)) return prelude;
  // Mask [...] attribute selector blocks so attribute names/values like `[data-body="html"]` are never altered.
  const attrBlocks: string[] = [];
  let attrPrefix = "__ELAINA_SHATTR_";
  while (prelude.includes(attrPrefix)) attrPrefix += "_";
  let masked = "";
  let i = 0;
  while (i < prelude.length) {
    if (prelude[i] === "[") {
      let depth = 1;
      let j = i + 1;
      while (j < prelude.length && depth > 0) {
        if (prelude[j] === "[") depth += 1;
        else if (prelude[j] === "]") depth -= 1;
        j += 1;
      }
      const id = attrBlocks.length;
      attrBlocks.push(prelude.slice(i, j));
      masked += `${attrPrefix}${id}__`;
      i = j;
    } else {
      masked += prelude[i];
      i += 1;
    }
  }

  const escapedAttrPrefix = attrPrefix.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const attrPhRe = new RegExp(`^(?:${escapedAttrPrefix}\\d+__)`);
  const isQualifiedFollow = (after: string) =>
    /^[.#:\[]/.test(after) || attrPhRe.test(after);

  // Rewrite `:root` -> `:host` (or `.elaina-shadow-light-root` when qualified with `.foo`/`[data-theme]`/`:is`
  // since `:host.foo` / `:host[attr]` is invalid CSS Scoping syntax).
  const rootRe = new RegExp(`(?<![-\\w]):root(?=$|[^-\\w]|${escapedAttrPrefix})`, "gi");
  masked = masked.replace(
    rootRe,
    (_m, offset: number, whole: string) => {
      const after = whole.slice(offset + 5);
      return isQualifiedFollow(after) ? ".elaina-shadow-light-root" : ":host";
    },
  );

  // Rewrite standalone `html` and `body` type selectors only at selector boundaries
  // (never matching `.body-wrap`, `#html-box`, `tbody`, `--body`, or attribute values).
  const htmlBodyRe = new RegExp(
    `(^|[\\s,>+~(])(html|body)(?=$|[\\s,>+~).#:\\[]|${escapedAttrPrefix})`,
    "gi",
  );
  masked = masked.replace(
    htmlBodyRe,
    (_m, lead: string, tag: string, offset: number, whole: string) => {
      const after = whole.slice(offset + lead.length + tag.length);
      if (tag.toLowerCase() === "body" || lead === "(") {
        return `${lead}.elaina-shadow-light-root`;
      }
      return isQualifiedFollow(after)
        ? `${lead}.elaina-shadow-light-root`
        : `${lead}:host`;
    },
  );

  if (attrBlocks.length === 0) return masked;
  const restoreAttrRe = new RegExp(`${escapedAttrPrefix}(\\d+)__`, "g");
  return masked.replace(restoreAttrRe, (_m, idx: string) => attrBlocks[Number(idx)] ?? "");
}

function rewriteShadowCssSelectorsAndVh(css: string): string {
  if (!css) return css;
  // Mask CSS comments and string literals verbatim so braces, selectors, or `vh` inside them are never modified.
  const tokens: string[] = [];
  let tokPrefix = "__ELAINA_SHCSS_";
  while (css.includes(tokPrefix)) tokPrefix += "_";
  const maskedParts: string[] = [];
  let i = 0;
  const len = css.length;
  while (i < len) {
    const ch = css[i];
    if (ch === "/" && css[i + 1] === "*") {
      let j = i + 2;
      while (j + 1 < len && !(css[j] === "*" && css[j + 1] === "/")) j += 1;
      j = j + 1 < len ? j + 2 : len;
      const id = tokens.length;
      tokens.push(css.slice(i, j));
      maskedParts.push(`/*${tokPrefix}${id}__*/`);
      i = j;
      continue;
    }
    if (ch === '"' || ch === "'") {
      const quote = ch;
      let j = i + 1;
      while (j < len) {
        if (css[j] === "\\") {
          j += 2;
          continue;
        }
        if (css[j] === quote) {
          j += 1;
          break;
        }
        j += 1;
      }
      const id = tokens.length;
      tokens.push(css.slice(i, j));
      maskedParts.push(`${tokPrefix}${id}__`);
      i = j;
      continue;
    }
    maskedParts.push(ch);
    i += 1;
  }

  const maskedCss = maskedParts.join("");
  const findMatchingBrace = (src: string, openIdx: number): number => {
    let depth = 1;
    for (let k = openIdx + 1; k < src.length; k += 1) {
      if (src[k] === "{") depth += 1;
      else if (src[k] === "}") {
        depth -= 1;
        if (depth === 0) return k;
      }
    }
    return -1;
  };

  const processRuleList = (chunk: string): string => {
    let out = "";
    let pos = 0;
    const clen = chunk.length;
    while (pos < clen) {
      let parenDepth = 0;
      let bracketDepth = 0;
      let braceIdx = -1;
      let semiIdx = -1;
      for (let k = pos; k < clen; k += 1) {
        const c = chunk[k];
        if (c === "(") parenDepth += 1;
        else if (c === ")" && parenDepth > 0) parenDepth -= 1;
        else if (c === "[") bracketDepth += 1;
        else if (c === "]" && bracketDepth > 0) bracketDepth -= 1;
        else if (parenDepth === 0 && bracketDepth === 0) {
          if (c === "{") {
            braceIdx = k;
            break;
          }
          if (c === ";") {
            semiIdx = k;
            break;
          }
        }
      }
      if (semiIdx !== -1) {
        out += chunk.slice(pos, semiIdx + 1);
        pos = semiIdx + 1;
        continue;
      }
      if (braceIdx === -1) {
        out += chunk.slice(pos);
        break;
      }
      const closeIdx = findMatchingBrace(chunk, braceIdx);
      if (closeIdx === -1) {
        out += chunk.slice(pos);
        break;
      }
      const prelude = chunk.slice(pos, braceIdx);
      const body = chunk.slice(braceIdx + 1, closeIdx);
      const trimmedPrelude = prelude.replace(/\/\*[\s\S]*?\*\//g, "").trimStart();
      if (trimmedPrelude.startsWith("@")) {
        if (/^@(?:-webkit-)?keyframes\b/i.test(trimmedPrelude)) {
          out += `${prelude}{${body}}`;
        } else if (
          /^@(?:media|supports|container|layer|scope|document|starting-style)\b/i.test(
            trimmedPrelude,
          )
        ) {
          out += `${prelude}{${processRuleList(body)}}`;
        } else {
          out += `${prelude}{${body}}`;
        }
      } else {
        const nextPrelude = rewriteShadowSelectorList(prelude);
        const nextBody = body.includes("{")
          ? processDeclarationOrNestedBlock(body)
          : rewriteShadowVhInDeclarations(body);
        out += `${nextPrelude}{${nextBody}}`;
      }
      pos = closeIdx + 1;
    }
    return out;
  };

  const processDeclarationOrNestedBlock = (block: string): string => {
    let out = "";
    let pos = 0;
    const blen = block.length;
    while (pos < blen) {
      let parenDepth = 0;
      let bracketDepth = 0;
      let braceIdx = -1;
      let semiIdx = -1;
      for (let k = pos; k < blen; k += 1) {
        const c = block[k];
        if (c === "(") parenDepth += 1;
        else if (c === ")" && parenDepth > 0) parenDepth -= 1;
        else if (c === "[") bracketDepth += 1;
        else if (c === "]" && bracketDepth > 0) bracketDepth -= 1;
        else if (parenDepth === 0 && bracketDepth === 0) {
          if (c === "{") {
            braceIdx = k;
            break;
          }
          if (c === ";") {
            semiIdx = k;
            break;
          }
        }
      }
      if (semiIdx !== -1) {
        out += rewriteShadowVhInDeclarations(block.slice(pos, semiIdx + 1));
        pos = semiIdx + 1;
        continue;
      }
      if (braceIdx === -1) {
        out += rewriteShadowVhInDeclarations(block.slice(pos));
        break;
      }
      const closeIdx = findMatchingBrace(block, braceIdx);
      if (closeIdx === -1) {
        out += rewriteShadowVhInDeclarations(block.slice(pos));
        break;
      }
      const prelude = block.slice(pos, braceIdx);
      const inner = block.slice(braceIdx + 1, closeIdx);
      const trimmedPrelude = prelude.replace(/\/\*[\s\S]*?\*\//g, "").trimStart();
      if (trimmedPrelude.startsWith("@")) {
        if (/^@(?:-webkit-)?keyframes\b/i.test(trimmedPrelude)) {
          out += `${prelude}{${inner}}`;
        } else if (
          /^@(?:media|supports|container|layer|scope|document|starting-style)\b/i.test(
            trimmedPrelude,
          )
        ) {
          out += `${prelude}{${processDeclarationOrNestedBlock(inner)}}`;
        } else {
          out += `${prelude}{${inner}}`;
        }
      } else {
        out += `${rewriteShadowSelectorList(prelude)}{${
          inner.includes("{")
            ? processDeclarationOrNestedBlock(inner)
            : rewriteShadowVhInDeclarations(inner)
        }}`;
      }
      pos = closeIdx + 1;
    }
    return out;
  };

  const processed = processRuleList(maskedCss);
  if (tokens.length === 0) return processed;
  const escapedTokPrefix = tokPrefix.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const restoreRe = new RegExp(
    `/\\*${escapedTokPrefix}(\\d+)__\\*/|${escapedTokPrefix}(\\d+)__`,
    "g",
  );
  return processed.replace(restoreRe, (_m, cIdx?: string, sIdx?: string) => {
    const idx = Number(cIdx ?? sIdx);
    return tokens[idx] ?? "";
  });
}

function sanitizeStyleCss(rawCss: string, isInlineDeclaration = false): string {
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
  return isInlineDeclaration
    ? rewriteShadowVhInDeclarations(css)
    : rewriteShadowCssSelectorsAndVh(css);
}

const SANITIZED_SHADOW_CSS_CACHE_MAX = 128;
const sanitizedShadowCssCache = new Map<string, string>();

function getSanitizedAndRewrittenShadowCss(
  rawCss: string,
  cardId: string | undefined,
  galleryRev: number,
): string {
  if (!rawCss) return "";
  const hasUrl = /url\s*\(/i.test(rawCss);
  const cacheKey = hasUrl
    ? `${cardId ?? ""}\0${galleryRev}\0${rawCss}`
    : `\0\0${rawCss}`;
  const cached = sanitizedShadowCssCache.get(cacheKey);
  if (cached !== undefined) {
    sanitizedShadowCssCache.delete(cacheKey);
    sanitizedShadowCssCache.set(cacheKey, cached);
    return cached;
  }
  const sanitized = sanitizeStyleCss(rawCss);
  const rewritten =
    sanitized.trim().length > 0 && hasUrl
      ? rewriteCssUrlsForTheaterMedia(sanitized, { cardId })
      : sanitized;
  if (sanitizedShadowCssCache.size >= SANITIZED_SHADOW_CSS_CACHE_MAX) {
    const oldestKey = sanitizedShadowCssCache.keys().next().value;
    if (oldestKey !== undefined) {
      sanitizedShadowCssCache.delete(oldestKey);
    }
  }
  sanitizedShadowCssCache.set(cacheKey, rewritten);
  return rewritten;
}

/**
 * Sanitizes static HTML+CSS light-frontend fragments for zero-iframe Shadow DOM rendering.
 * Enforces case-insensitive dangerous-tag stripping, inline handler removal, and strict URL scheme allowlisting.
 */
function sanitizeStaticLightHtml(
  rawHtml: string,
  cardId: string | undefined,
  galleryRev: number,
): { styles: string[]; bodyHtml: string } {
  const parser = new DOMParser();
  const doc = parser.parseFromString(rawHtml, "text/html");
  const styles: string[] = [];

  for (const st of Array.from(doc.querySelectorAll("style"))) {
    // Reject foreign-content `<svg><style>` / `<math><style>` where HTML5 decodes entities.
    if (st.closest("svg, math")) {
      st.remove();
      continue;
    }
    const css = getSanitizedAndRewrittenShadowCss(st.textContent ?? "", cardId, galleryRev);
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
        const cleanedStyle = sanitizeStyleCss(attr.value, true);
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
      const activeCardId = getActiveLocalGalleryCardId() ?? undefined;
      const normalizedHtml = normalizeStaticLightHtmlFragment(html);
      const { styles, bodyHtml } = sanitizeStaticLightHtml(
        normalizedHtml,
        activeCardId,
        galleryRev,
      );
      const hoistedStyles = (sharedStyles ?? [])
        .map((css) => getSanitizedAndRewrittenShadowCss(css, activeCardId, galleryRev))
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
          overflow: visible;
          ${preserveWhitespace ? "white-space: pre-wrap; word-break: break-word;" : ""}
        }
        .elaina-shadow-light-root {
          width: 100%;
          max-width: 100%;
          overflow: visible;
        }
        *, *::before, *::after { box-sizing: border-box; }
        table, pre { max-width: 100%; }
        img { max-width: 100%; height: auto; border-radius: 6px; cursor: zoom-in; }
        [role="img"] { cursor: zoom-in; }
        details > summary { cursor: pointer; }
        details[open] > summary { margin-bottom: 6px; }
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
        blockquote.elaina-md-blockquote {
          margin: 8px 0;
          padding: 6px 12px;
          border-left: 3px solid color-mix(in srgb, var(--SmartThemeQuoteColor, #9E3B49) 55%, transparent);
          border-radius: 0 7px 7px 0;
          background: ${isDarkHost ? "rgba(148, 163, 184, 0.08)" : "rgba(197, 162, 101, 0.10)"};
          color: inherit;
        }
        hr.elaina-md-hr {
          border: 0;
          height: 1px;
          margin: 10px 0;
          background: ${isDarkHost ? "rgba(148, 163, 184, 0.24)" : "rgba(197, 162, 101, 0.36)"};
        }
        .elaina-md-heading {
          margin: 10px 0 6px;
          font-weight: 650;
          line-height: 1.4;
          color: var(--SmartThemeBodyColor);
          letter-spacing: 0.01em;
        }
        .elaina-md-h1 { font-size: 1.24em; }
        .elaina-md-h2 { font-size: 1.15em; }
        .elaina-md-h3 { font-size: 1.08em; }
        .elaina-md-h4 { font-size: 1.02em; }
        .elaina-md-h5 { font-size: 0.96em; opacity: 0.92; }
        .elaina-md-h6 { font-size: 0.92em; opacity: 0.86; }
        ul.elaina-md-list,
        ol.elaina-md-olist {
          margin: 6px 0 8px;
          padding-left: 1.45em;
          line-height: 1.65;
        }
        ul.elaina-md-list { list-style-type: disc; }
        ol.elaina-md-olist { list-style-type: decimal; }
        .elaina-md-list > li { margin: 2px 0; }
        .elaina-md-list > li::marker {
          color: ${isDarkHost ? "rgba(216, 185, 134, 0.78)" : "rgba(138, 104, 59, 0.78)"};
        }
        p.elaina-md-p {
          margin: 6px 0;
          line-height: 1.65;
        }
        code.elaina-md-inline-code {
          padding: 0.1em 0.38em;
          border-radius: 4px;
          font-family: var(--font-mono, ui-monospace, SFMono-Regular, Menlo, Consolas, monospace);
          font-size: 0.9em;
          background: ${isDarkHost ? "rgba(148, 163, 184, 0.14)" : "rgba(197, 162, 101, 0.16)"};
          border: 1px solid ${isDarkHost ? "rgba(148, 163, 184, 0.28)" : "rgba(197, 162, 101, 0.35)"};
          color: inherit;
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
      const mediaRewriteOpts = { cardId: activeCardId };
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

      // Route `<img src>` through unified persistent proxy/local gallery router with
      // automatic 1-time direct fallback, click-to-lightbox, and bypass_cache manual retry.
      for (const img of Array.from(shadow.querySelectorAll("img"))) {
        const rawAttrSrc = stripInternalRetryParams(img.getAttribute("src") || "");
        let unwrappedDirectSrc = rawAttrSrc;
        if (isTheaterProxyUrl(rawAttrSrc)) {
          try {
            const parsedProxy = new URL(rawAttrSrc, window.location.origin);
            const innerUrl = parsedProxy.searchParams.get("url");
            if (innerUrl && /^https?:\/\//i.test(innerUrl)) {
              unwrappedDirectSrc = innerUrl;
            }
          } catch {
            // keep rawAttrSrc
          }
        }
        const rawSrc = unwrappedDirectSrc;
        const localOverride = resolveLocalGalleryOverride(rawSrc);
        const resolvedSrc = resolveTheaterImageUrl(rawSrc, mediaRewriteOpts);
        if (resolvedSrc && resolvedSrc !== rawAttrSrc) {
          img.setAttribute("src", resolvedSrc);
        }
        if (!localOverride && /^https?:\/\//i.test(rawSrc)) {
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
          const currentSrc = localOverride || rawSrc || img.getAttribute("src") || "";
          if (currentSrc) {
            dispatchOpenTheaterLightbox({
              src: currentSrc,
              rawUrl: rawSrc || currentSrc,
              title: img.getAttribute("alt") || title || "插图",
            });
          }
        });
        let retryAttempt = 0;
        let triedDirectFallback = false;
        img.addEventListener("error", () => {
          const currentAttr = img.getAttribute("src") || "";
          if (
            !triedDirectFallback &&
            isTheaterProxyUrl(currentAttr) &&
            /^https?:\/\//i.test(rawSrc)
          ) {
            triedDirectFallback = true;
            img.referrerPolicy = "no-referrer";
            img.setAttribute("src", rawSrc);
            return;
          }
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
            triedDirectFallback = false;
            const retrySrc = resolveTheaterImageUrl(rawSrc, {
              bypassCache: true,
              retryNonce: `${Date.now()}_${retryAttempt}`,
              cardId: activeCardId,
            });
            if (retrySrc) {
              img.style.display = "";
              fallback.remove();
              img.setAttribute("src", retrySrc);
            }
          });
          img.parentNode?.insertBefore(fallback, img.nextSibling);
        });
      }

      // Support CSS background-image `role="img"` gallery tiles (e.g. Arika dual plates) clicking
      // into lightbox while routing their inline CSS `url(...)` through the persistent proxy cache.
      const handledRoleImg = new Set<Element>();
      for (const tile of Array.from(shadow.querySelectorAll('[role="img"]'))) {
        const styleAttr = tile.getAttribute("style") || "";
        const urlMatch = styleAttr.match(/url\(\s*['"]?([^'")]+)['"]?\s*\)/i);
        if (!urlMatch?.[1]) continue;
        const rawUrl = stripInternalRetryParams(urlMatch[1].trim());
        const rewrittenStyle = rewriteCssUrlsForTheaterMedia(styleAttr, mediaRewriteOpts);
        if (rewrittenStyle !== styleAttr) {
          tile.setAttribute("style", rewrittenStyle);
        }
        handledRoleImg.add(tile);
        const localOverride = resolveLocalGalleryOverride(rawUrl);
        if (!localOverride && /^https?:\/\//i.test(rawUrl)) {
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

      // Rewrite CSS `url(...)` in all other inline `[style]` attributes through `resolveTheaterImageUrl`.
      for (const styledEl of Array.from(shadow.querySelectorAll("[style]"))) {
        if (handledRoleImg.has(styledEl)) continue;
        const styleAttr = styledEl.getAttribute("style") || "";
        if (!/url\s*\(/i.test(styleAttr)) continue;
        const rewrittenStyle = rewriteCssUrlsForTheaterMedia(styleAttr, mediaRewriteOpts);
        if (rewrittenStyle !== styleAttr) {
          styledEl.setAttribute("style", rewrittenStyle);
        }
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

      // Dynamically enable local horizontal scroll ONLY when child content genuinely overflows width,
      // avoiding CSS Overflow Level 3 coercing `overflow-y: visible` into `auto` on normal cards.
      const syncHorizontalOverflow = () => {
        if (!wrapper.isConnected) return;
        const needsXScroll = wrapper.scrollWidth > wrapper.clientWidth + 2;
        const nextVal = needsXScroll ? "auto" : "";
        if (wrapper.style.overflowX !== nextVal) {
          wrapper.style.overflowX = nextVal;
        }
      };
      const rafId = window.requestAnimationFrame(syncHorizontalOverflow);
      const ro =
        typeof ResizeObserver !== "undefined"
          ? new ResizeObserver(syncHorizontalOverflow)
          : null;
      ro?.observe(wrapper);
      return () => {
        window.cancelAnimationFrame(rafId);
        ro?.disconnect();
      };
    }, [html, title, stageTheme, cardAccent, preserveWhitespace, galleryRev, sharedStylesKey]);

    return (
      <div
        ref={hostRef}
        aria-label={title || "轻前端排版组件"}
        className={`w-full max-w-full overflow-visible select-text ${className}`}
      />
    );
  },
);
