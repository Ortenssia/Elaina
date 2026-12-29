import type { SandboxLocalGalleryMap } from "./types";

export type SandboxVendorKey =
  | "jquery"
  | "vue"
  | "lodash"
  | "toastr"
  | "jsyaml"
  | "marked"
  | "icons";

export interface SandboxProxyConfig {
  proxyAvailable: boolean;
  vendorBasePath: string;
  localGallery?: SandboxLocalGalleryMap | null;
}

const FONTAWESOME_CSS_RE = /(?:font-?awesome|fontawesome)[^?#]*\.css(?:[?#]|$)/i;

export function isFontAwesomeStylesheetUrl(rawUrl: string): boolean {
  const clean = String(rawUrl || "").trim();
  if (!clean || clean.startsWith("data:") || clean.startsWith("blob:")) return false;
  return FONTAWESOME_CSS_RE.test(clean);
}

const VENDOR_URL_MATCHERS: Array<{ key: SandboxVendorKey; file: string; re: RegExp }> = [
  { key: "vue", file: "vue.global.prod.js", re: /\bvue(?:\.global|\.runtime)?(?:\.prod)?(?:\.min)?\.js(?:[?#]|$)/i },
  { key: "jquery", file: "jquery.min.js", re: /\bjquery(?:[-@.\d]+)?(?:\.slim)?(?:\.min)?\.js(?:[?#]|$)/i },
  { key: "lodash", file: "lodash.min.js", re: /\blodash(?:\.core)?(?:\.min)?\.js(?:[?#]|$)/i },
  { key: "toastr", file: "toastr.min.js", re: /\btoastr(?:\.min)?\.js(?:[?#]|$)/i },
  { key: "toastr", file: "toastr.min.css", re: /\btoastr(?:\.min)?\.css(?:[?#]|$)/i },
  { key: "jsyaml", file: "js-yaml.min.js", re: /\bjs-yaml(?:\.min)?\.js(?:[?#]|$)/i },
  { key: "marked", file: "marked.min.js", re: /\bmarked(?:\.umd)?(?:\.min)?\.js(?:[?#]|$)/i },
  {
    key: "icons",
    file: "icons.min.css",
    re: FONTAWESOME_CSS_RE,
  },
];

function joinVendorPath(vendorBasePath: string, file: string): string {
  const base = vendorBasePath.replace(/\/+$/, "");
  return `${base}/${file}`;
}

export function resolveRemoteUrl(raw: string | null | undefined, base?: string): string {
  if (!raw) return "";
  const s = String(raw).trim();
  if (!s || /^(?:https?:|data:|blob:|mailto:|javascript:|#)/i.test(s)) return s;
  if (!base) return s;
  try {
    return new URL(s, base).href;
  } catch {
    return s;
  }
}

/**
 * Matches external CDN script/stylesheet URLs to pinned local sandbox vendor files so common
 * libraries never depend on public CDN reachability.
 */
export function matchLocalVendorForUrl(
  rawUrl: string,
  vendorBasePath: string,
): { key: SandboxVendorKey; localUrl: string } | null {
  const clean = String(rawUrl || "").trim();
  if (!clean || clean.startsWith("data:") || clean.startsWith("blob:")) return null;
  for (const matcher of VENDOR_URL_MATCHERS) {
    if (matcher.re.test(clean)) {
      return {
        key: matcher.key,
        localUrl: joinVendorPath(vendorBasePath, matcher.file),
      };
    }
  }
  return null;
}

function normalizeGalleryKey(raw: string): string {
  try {
    return decodeURIComponent(raw).trim().replace(/^\/+/, "").toLowerCase();
  } catch {
    return raw.trim().replace(/^\/+/, "").toLowerCase();
  }
}

/**
 * Matches a remote image URL or relative local filename (e.g. `立绘_微笑.png`, `assets/bg1.webp`)
 * against the active card's bound offline gallery directory, returning a same-origin
 * `/gallery?card=...&path=...` URL served directly by `elaina-sandbox`.
 */
export function resolveLocalGallerySandboxUrl(
  rawUrl: string,
  localGallery?: SandboxLocalGalleryMap | null,
): string | null {
  if (!rawUrl || !localGallery?.cardId) return null;
  const trimmed = String(rawUrl).trim();
  if (
    !trimmed ||
    trimmed.startsWith("data:") ||
    trimmed.startsWith("blob:") ||
    trimmed.startsWith("#") ||
    trimmed.startsWith("/gallery?") ||
    trimmed.startsWith("/vendor/")
  ) {
    return null;
  }

  let candidate = trimmed;
  // Unwrap already-proxied `/proxy?url=...` so switching to a local pack live upgrades existing imgs.
  if (candidate.startsWith("/proxy?")) {
    try {
      const inner = new URLSearchParams(candidate.slice("/proxy?".length)).get("url");
      if (inner) candidate = inner;
    } catch {
      // ignore
    }
  }

  let pathname = candidate;
  try {
    if (/^https?:\/\//i.test(candidate)) {
      pathname = new URL(candidate).pathname;
    }
  } catch {
    // keep raw relative path
  }

  const cleanPath = pathname.split(/[?#]/)[0].replace(/\\/g, "/");
  const normPath = normalizeGalleryKey(cleanPath);
  let matchedRel: string | undefined;

  if (normPath && localGallery.byRelPath[normPath]) {
    matchedRel = localGallery.byRelPath[normPath];
  }
  if (!matchedRel) {
    const segs = cleanPath.split("/").filter(Boolean);
    if (segs.length >= 2) {
      const tail2 = normalizeGalleryKey(`${segs[segs.length - 2]}/${segs[segs.length - 1]}`);
      if (localGallery.byRelPath[tail2]) {
        matchedRel = localGallery.byRelPath[tail2];
      }
    }
    if (!matchedRel && segs.length >= 1) {
      const baseKey = normalizeGalleryKey(segs[segs.length - 1]);
      if (localGallery.byFileName[baseKey]) {
        matchedRel = localGallery.byFileName[baseKey];
      } else if (baseKey && !/\.(?:png|jpe?g|webp|gif|avif|svg)$/i.test(baseKey)) {
        for (const ext of ["webp", "png", "jpg", "jpeg", "gif", "avif"]) {
          const withExt = `${baseKey}.${ext}`;
          if (localGallery.byFileName[withExt]) {
            matchedRel = localGallery.byFileName[withExt];
            break;
          }
        }
      }
    }
  }

  if (!matchedRel) return null;
  return `/gallery?card=${encodeURIComponent(localGallery.cardId)}&path=${encodeURIComponent(matchedRel)}`;
}

/**
 * Routes external HTTP(S) static URLs and local gallery assets through the `elaina-sandbox`
 * `/gallery`, `/vendor/*`, or `/proxy?url=...` endpoints.
 */
export function rewriteSandboxResourceUrl(
  rawUrl: string,
  config: SandboxProxyConfig,
  baseUrl?: string,
): { url: string; matchedVendor?: SandboxVendorKey; proxied: boolean; localGallery?: boolean } {
  const resolved = resolveRemoteUrl(rawUrl, baseUrl);
  if (!resolved) return { url: "", proxied: false };

  const localVendor = matchLocalVendorForUrl(resolved, config.vendorBasePath);
  if (localVendor) {
    // Allow online FontAwesome CDN stylesheets through `/proxy` so full vector glyphs load when
    // online, while falling back to local `icons.min.css` offline or when the proxy request fails.
    if (localVendor.key === "icons" && config.proxyAvailable && /^https?:\/\//i.test(resolved)) {
      return {
        url: `/proxy?url=${encodeURIComponent(resolved)}`,
        proxied: true,
      };
    }
    return { url: localVendor.localUrl, matchedVendor: localVendor.key, proxied: false };
  }

  if (config.proxyAvailable && config.localGallery) {
    const galleryHit = resolveLocalGallerySandboxUrl(resolved, config.localGallery);
    if (galleryHit) {
      return { url: galleryHit, proxied: false, localGallery: true };
    }
  }

  if (!/^https?:\/\//i.test(resolved)) {
    return { url: resolved, proxied: false };
  }

  // Never double-proxy already-proxied or same-origin sandbox URLs.
  if (typeof window !== "undefined") {
    try {
      const parsed = new URL(resolved);
      if (parsed.origin === window.location.origin) {
        return { url: resolved, proxied: false };
      }
    } catch {
      // fall through
    }
  }

  if (!config.proxyAvailable) {
    return { url: resolved, proxied: false };
  }

  return {
    url: `/proxy?url=${encodeURIComponent(resolved)}`,
    proxied: true,
  };
}

/**
 * Rewrites `url(...)` references inside `<style>` text or inline `[style]` attributes
 * through `rewriteSandboxResourceUrl` (local `/gallery` first, then `/proxy?url=...`).
 */
export function rewriteCssUrls(
  cssText: string,
  config: SandboxProxyConfig,
  baseUrl?: string,
): string {
  if (!cssText || !cssText.includes("url(")) return cssText;
  return cssText.replace(
    /url\(\s*(?:"([^"]+)"|'([^']+)'|([^)'"\s]+))\s*\)/gi,
    (fullMatch, dq: string | undefined, sq: string | undefined, bare: string | undefined) => {
      const raw = (dq ?? sq ?? bare ?? "").trim();
      if (
        !raw ||
        raw.startsWith("data:") ||
        raw.startsWith("blob:") ||
        raw.startsWith("#") ||
        raw.startsWith("/gallery?") ||
        raw.startsWith("/proxy?") ||
        raw.startsWith("/vendor/")
      ) {
        return fullMatch;
      }
      const rewritten = rewriteSandboxResourceUrl(raw, config, baseUrl);
      if (!rewritten.url || rewritten.url === raw) {
        return fullMatch;
      }
      return `url("${rewritten.url.replace(/"/g, '\\"')}")`;
    },
  );
}

let proxyPatchInstalled = false;
let activeProxyConfig: SandboxProxyConfig = {
  proxyAvailable: false,
  vendorBasePath: "/vendor",
};

let savedNativeSetAttribute: typeof Element.prototype.setAttribute | null = null;
let savedNativeRemoveAttribute: typeof Element.prototype.removeAttribute | null = null;
let savedNativeInnerHtmlGet: (() => string) | null = null;
let savedNativeInnerHtmlSet: ((value: string) => void) | null = null;

function shouldSkipHtmlMediaRewriteTarget(el: Element): boolean {
  const tag = el.tagName ? el.tagName.toUpperCase() : "";
  if (
    tag === "SCRIPT" ||
    tag === "STYLE" ||
    tag === "TEXTAREA" ||
    tag === "TITLE" ||
    tag === "TEMPLATE"
  ) {
    return true;
  }
  if (typeof SVGElement !== "undefined" && el instanceof SVGElement) {
    return true;
  }
  if (el.namespaceURI && el.namespaceURI !== "http://www.w3.org/1999/xhtml") {
    return true;
  }
  return false;
}

/**
 * Synchronously rewrites external `<img src>` and inline `style="...url(...)..."` inside an HTML
 * fragment string using an inert `<template>` (zero network fetches, zero script execution,
 * HTML5-spec safe against `<script>`/`<style>`/`<textarea>`/JSON corruption).
 */
export function rewriteHtmlStringMediaUrls(
  html: string,
  config: SandboxProxyConfig,
  baseUrl?: string,
): string {
  if (
    !config.proxyAvailable ||
    typeof html !== "string" ||
    !html ||
    !html.includes("<") ||
    (!/<img\b/i.test(html) && !html.includes("url(")) ||
    typeof document === "undefined"
  ) {
    return html;
  }
  try {
    const tpl = document.createElement("template");
    if (savedNativeInnerHtmlSet) {
      savedNativeInnerHtmlSet.call(tpl, html);
    } else {
      tpl.innerHTML = html;
    }
    let changed = false;
    const setAttr = (el: Element, name: string, val: string) => {
      if (savedNativeSetAttribute) {
        savedNativeSetAttribute.call(el, name, val);
      } else {
        el.setAttribute(name, val);
      }
    };
    const removeAttr = (el: Element, name: string) => {
      if (savedNativeRemoveAttribute) {
        savedNativeRemoveAttribute.call(el, name);
      } else {
        el.removeAttribute(name);
      }
    };

    const imgs = tpl.content.querySelectorAll("img");
    for (let i = 0; i < imgs.length; i += 1) {
      const img = imgs[i];
      const rawSrc = img.getAttribute("src");
      if (!rawSrc) continue;
      const rewritten = rewriteSandboxResourceUrl(rawSrc, config, baseUrl);
      if (
        rewritten.url &&
        rewritten.url !== rawSrc &&
        (rewritten.proxied || rewritten.localGallery)
      ) {
        setAttr(img, "src", rewritten.url);
        setAttr(img, "referrerpolicy", "no-referrer");
        setAttr(img, "data-elaina-rewritten-src", rewritten.url);
        if (img.getAttribute("loading")?.toLowerCase() === "lazy") {
          removeAttr(img, "loading");
        }
        changed = true;
      }
    }

    if (html.includes("url(")) {
      const styled = tpl.content.querySelectorAll("[style]");
      for (let i = 0; i < styled.length; i += 1) {
        const el = styled[i];
        const rawStyle = el.getAttribute("style");
        if (!rawStyle || !rawStyle.includes("url(")) continue;
        const nextStyle = rewriteCssUrls(rawStyle, config, baseUrl);
        if (nextStyle !== rawStyle) {
          setAttr(el, "style", nextStyle);
          changed = true;
        }
      }
    }

    if (!changed) return html;
    return savedNativeInnerHtmlGet ? savedNativeInnerHtmlGet.call(tpl) : tpl.innerHTML;
  } catch {
    return html;
  }
}

export function configureSandboxProxyRouter(config: SandboxProxyConfig): void {
  activeProxyConfig = { ...config };
  if (typeof window !== "undefined") {
    (window as unknown as { __elainaResolveSandboxUrl?: (u: string) => string }).__elainaResolveSandboxUrl =
      (rawUrl: string) => rewriteSandboxResourceUrl(rawUrl, activeProxyConfig).url || rawUrl;
  }
  if (proxyPatchInstalled || typeof window === "undefined") return;
  proxyPatchInstalled = true;

  // Intercept `window.fetch` GET requests to external HTTP(S) URLs and route through `/proxy`.
  const nativeFetch = window.fetch.bind(window);
  window.fetch = (input: RequestInfo | URL, init?: RequestInit): Promise<Response> => {
    const method = (
      init?.method ??
      (input instanceof Request ? input.method : "GET")
    ).toUpperCase();
    const rawUrl =
      typeof input === "string"
        ? input
        : input instanceof URL
          ? input.href
          : input instanceof Request
            ? input.url
            : String(input);

    if (method === "GET") {
      const rewritten = rewriteSandboxResourceUrl(rawUrl, activeProxyConfig);
      if (rewritten.proxied || rewritten.matchedVendor || rewritten.localGallery) {
        return nativeFetch(rewritten.url, {
          ...init,
          method: "GET",
          credentials: "same-origin",
        });
      }
    }
    return nativeFetch(input, init);
  };

  // Intercept `XMLHttpRequest.prototype.open` for GET requests (covering jQuery `$.ajax`/`$.get`).
  const nativeOpen = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function patchedOpen(
    this: XMLHttpRequest,
    method: string,
    url: string | URL,
    async?: boolean,
    username?: string | null,
    password?: string | null,
  ): void {
    const upper = String(method || "GET").toUpperCase();
    const rawUrl = typeof url === "string" ? url : url.href;
    let finalUrl = rawUrl;
    if (upper === "GET") {
      const rewritten = rewriteSandboxResourceUrl(rawUrl, activeProxyConfig);
      if (rewritten.proxied || rewritten.matchedVendor || rewritten.localGallery) {
        finalUrl = rewritten.url;
      }
    }
    if (arguments.length <= 2) {
      nativeOpen.call(this, method, finalUrl, true);
    } else {
      nativeOpen.call(this, method, finalUrl, async ?? true, username ?? null, password ?? null);
    }
  };

  // Intercept synchronous DOM media creation paths so card scripts writing `innerHTML`,
  // `insertAdjacentHTML`, `img.src`, or `setAttribute("src"|"style")` route through `/proxy`
  // or `/gallery` BEFORE the browser initiates any unproxied direct network fetch.
  if (typeof Element !== "undefined") {
    const nativeSetAttribute = Element.prototype.setAttribute;
    const nativeRemoveAttribute = Element.prototype.removeAttribute;
    savedNativeSetAttribute = nativeSetAttribute;
    savedNativeRemoveAttribute = nativeRemoveAttribute;

    Element.prototype.setAttribute = function patchedSetAttribute(
      this: Element,
      name: string,
      value: string,
    ): void {
      if (activeProxyConfig.proxyAvailable && typeof name === "string") {
        const lower = name.toLowerCase();
        if (
          lower === "src" &&
          ((typeof HTMLImageElement !== "undefined" && this instanceof HTMLImageElement) ||
            (typeof HTMLSourceElement !== "undefined" && this instanceof HTMLSourceElement) ||
            (typeof HTMLAudioElement !== "undefined" && this instanceof HTMLAudioElement) ||
            (typeof HTMLVideoElement !== "undefined" && this instanceof HTMLVideoElement))
        ) {
          const rawVal = String(value ?? "");
          if (rawVal.trim()) {
            const rewritten = rewriteSandboxResourceUrl(rawVal, activeProxyConfig);
            if (
              rewritten.url &&
              rewritten.url !== rawVal &&
              (rewritten.proxied || rewritten.localGallery)
            ) {
              if (typeof HTMLImageElement !== "undefined" && this instanceof HTMLImageElement) {
                this.referrerPolicy = "no-referrer";
                this.dataset.elainaRewrittenSrc = rewritten.url;
                if (this.getAttribute("loading")?.toLowerCase() === "lazy") {
                  nativeRemoveAttribute.call(this, "loading");
                  this.loading = "eager";
                }
              }
              nativeSetAttribute.call(this, name, rewritten.url);
              return;
            }
          }
        } else if (lower === "style" && typeof value === "string" && value.includes("url(")) {
          const rewrittenStyle = rewriteCssUrls(value, activeProxyConfig);
          if (rewrittenStyle !== value) {
            nativeSetAttribute.call(this, name, rewrittenStyle);
            return;
          }
        }
      }
      nativeSetAttribute.call(this, name, value);
    };

    if (typeof HTMLImageElement !== "undefined") {
      const imgSrcDesc = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, "src");
      if (imgSrcDesc?.set && imgSrcDesc.configurable !== false) {
        const nativeImgSrcSet = imgSrcDesc.set;
        Object.defineProperty(HTMLImageElement.prototype, "src", {
          configurable: true,
          enumerable: imgSrcDesc.enumerable ?? true,
          get: imgSrcDesc.get,
          set(this: HTMLImageElement, value: string) {
            if (activeProxyConfig.proxyAvailable && typeof value === "string" && value.trim()) {
              const rewritten = rewriteSandboxResourceUrl(value, activeProxyConfig);
              if (
                rewritten.url &&
                rewritten.url !== value &&
                (rewritten.proxied || rewritten.localGallery)
              ) {
                this.referrerPolicy = "no-referrer";
                this.dataset.elainaRewrittenSrc = rewritten.url;
                if (this.getAttribute("loading")?.toLowerCase() === "lazy") {
                  nativeRemoveAttribute.call(this, "loading");
                  this.loading = "eager";
                }
                nativeImgSrcSet.call(this, rewritten.url);
                return;
              }
            }
            nativeImgSrcSet.call(this, value);
          },
        });
      }
    }

    const innerHtmlOwner = Object.getOwnPropertyDescriptor(Element.prototype, "innerHTML")
      ? Element.prototype
      : typeof HTMLElement !== "undefined"
        ? HTMLElement.prototype
        : Element.prototype;
    const innerHtmlDesc = Object.getOwnPropertyDescriptor(innerHtmlOwner, "innerHTML");
    if (innerHtmlDesc?.get && innerHtmlDesc?.set && innerHtmlDesc.configurable !== false) {
      const nativeInnerHtmlGet = innerHtmlDesc.get;
      const nativeInnerHtmlSet = innerHtmlDesc.set;
      savedNativeInnerHtmlGet = nativeInnerHtmlGet;
      savedNativeInnerHtmlSet = nativeInnerHtmlSet;
      Object.defineProperty(innerHtmlOwner, "innerHTML", {
        configurable: true,
        enumerable: innerHtmlDesc.enumerable ?? true,
        get: nativeInnerHtmlGet,
        set(this: Element, value: string) {
          if (
            activeProxyConfig.proxyAvailable &&
            typeof value === "string" &&
            !shouldSkipHtmlMediaRewriteTarget(this)
          ) {
            const next = rewriteHtmlStringMediaUrls(value, activeProxyConfig);
            nativeInnerHtmlSet.call(this, next);
            return;
          }
          nativeInnerHtmlSet.call(this, value);
        },
      });
    }

    const nativeInsertAdjacentHTML = Element.prototype.insertAdjacentHTML;
    if (typeof nativeInsertAdjacentHTML === "function") {
      Element.prototype.insertAdjacentHTML = function patchedInsertAdjacentHTML(
        this: Element,
        position: InsertPosition,
        text: string,
      ): void {
        if (activeProxyConfig.proxyAvailable && typeof text === "string") {
          const posLower = String(position || "").toLowerCase();
          const containerTarget =
            posLower === "beforebegin" || posLower === "afterend"
              ? (this.parentElement ?? this)
              : this;
          if (!shouldSkipHtmlMediaRewriteTarget(containerTarget)) {
            const next = rewriteHtmlStringMediaUrls(text, activeProxyConfig);
            nativeInsertAdjacentHTML.call(this, position, next);
            return;
          }
        }
        nativeInsertAdjacentHTML.call(this, position, text);
      };
    }
  }
}
