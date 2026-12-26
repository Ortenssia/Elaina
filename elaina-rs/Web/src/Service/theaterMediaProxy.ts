import type { SandboxLocalGalleryMap } from "../Sandbox/types";
import { resolveSandboxOrigin } from "./theaterBridgeHost";
import { resolveLocalGalleryOverride } from "../UI/Theater/cardGallery";

export interface ResolveTheaterImageOptions {
  bypassCache?: boolean;
  retryNonce?: string | number;
  cardId?: string;
  localGallery?: SandboxLocalGalleryMap | null;
}

const HTTP_URL_RE = /^https?:\/\//i;
const PASSTHROUGH_SCHEME_RE = /^(?:data:|blob:|asset:|tauri:|#)/i;
const PROXY_URL_RE =
  /^(?:https?:\/\/elaina-sandbox\.localhost|elaina-sandbox:\/\/localhost)?\/proxy\?/i;
const SANDBOX_ASSET_URL_RE =
  /^(?:https?:\/\/elaina-sandbox\.localhost|elaina-sandbox:\/\/localhost)\/(?:proxy|gallery)\?/i;

/**
 * Decodes HTML `&amp;` / `&#38;` / `&#x26;` entities that occasionally appear
 * in scraped card HTML/lorebook URLs (e.g. Discord CDN `?ex=...&amp;is=...`).
 */
export function decodeHtmlAmpUrl(rawUrl: string): string {
  let out = (rawUrl || "").trim();
  for (let i = 0; i < 4; i += 1) {
    const next = out.replace(/&(?:amp|#38|#x26);/gi, "&");
    if (next === out) break;
    out = next;
  }
  return out;
}

/**
 * Strips internal Elaina retry query params (`_r`, `bypass_cache`) if accidentally present
 * on a raw HTTP(S) URL, while preserving all upstream query parameters (e.g. `ex`, `is`, `hm`, `raw`)
 * byte-for-byte without re-encoding signed tokens.
 */
export function stripInternalRetryParams(rawUrl: string): string {
  const clean = decodeHtmlAmpUrl(rawUrl);
  if (!HTTP_URL_RE.test(clean)) return clean;

  const hashIdx = clean.indexOf("#");
  const withoutHash = hashIdx === -1 ? clean : clean.slice(0, hashIdx);
  const qIdx = withoutHash.indexOf("?");
  if (qIdx === -1) return withoutHash;

  const base = withoutHash.slice(0, qIdx);
  const query = withoutHash.slice(qIdx + 1);
  const pairs = query.split("&");
  let removedAny = false;
  const kept: string[] = [];
  for (const pair of pairs) {
    if (!pair) continue;
    const eqIdx = pair.indexOf("=");
    const key = eqIdx === -1 ? pair : pair.slice(0, eqIdx);
    if (key === "_r" || key === "bypass_cache") {
      removedAny = true;
      continue;
    }
    kept.push(pair);
  }
  if (!removedAny) return withoutHash;
  return kept.length > 0 ? `${base}?${kept.join("&")}` : base;
}

/**
 * Returns true if `rawUrl` points to the `elaina-sandbox` `/proxy?...` endpoint.
 */
export function isTheaterProxyUrl(rawUrl: string): boolean {
  const trimmed = (rawUrl || "").trim();
  if (!trimmed) return false;
  if (PROXY_URL_RE.test(trimmed)) return true;
  const env = resolveSandboxOrigin();
  if (env.origin && trimmed.startsWith(`${env.origin}/proxy?`)) {
    return true;
  }
  return false;
}

/**
 * Returns true if `rawUrl` points to an `elaina-sandbox` `/proxy?...` or `/gallery?...` URL.
 */
export function isTheaterSandboxAssetUrl(rawUrl: string): boolean {
  const trimmed = (rawUrl || "").trim();
  if (!trimmed) return false;
  if (SANDBOX_ASSET_URL_RE.test(trimmed)) return true;
  const env = resolveSandboxOrigin();
  if (
    env.origin &&
    (trimmed.startsWith(`${env.origin}/proxy?`) || trimmed.startsWith(`${env.origin}/gallery?`))
  ) {
    return true;
  }
  return false;
}

function normalizeGalleryKey(raw: string): string {
  try {
    return decodeURIComponent(raw).trim().replace(/^\/+/, "").toLowerCase();
  } catch {
    return raw.trim().replace(/^\/+/, "").toLowerCase();
  }
}

function resolveLocalGalleryMapUrl(
  rawUrl: string,
  localGallery: SandboxLocalGalleryMap,
  origin: string,
): string | null {
  let pathname = rawUrl;
  try {
    if (HTTP_URL_RE.test(rawUrl)) {
      pathname = new URL(rawUrl).pathname;
    }
  } catch {
    // keep raw path
  }
  const cleanPath = pathname.split(/[?#]/)[0].replace(/\\/g, "/");
  const normPath = normalizeGalleryKey(cleanPath);
  let matchedRel: string | null = localGallery.byRelPath[normPath] ?? null;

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
  return `${origin}/gallery?card=${encodeURIComponent(localGallery.cardId)}&path=${encodeURIComponent(matchedRel)}`;
}

/**
 * Unified Theater external image router:
 * 1. `data:` / `blob:` / `asset:` / `tauri:` / `#` / same-origin -> passthrough.
 * 2. `resolveLocalGalleryOverride` (and optional `localGallery` map) -> local offline asset (highest priority).
 * 3. External `http(s)://` when `resolveSandboxOrigin().proxyAvailable`:
 *    `${env.origin}/proxy?url=${encodeURIComponent(cleanUrl)}[&card=...][&bypass_cache=1&_r=...]`
 *    (NEVER appends `_r=` inside `url=`).
 * 4. Plain browser fallback (`vite dev`): returns clean raw `http(s)://` URL.
 */
export function resolveTheaterImageUrl(
  rawUrl: string,
  options?: ResolveTheaterImageOptions,
): string {
  const clean = decodeHtmlAmpUrl(rawUrl);
  if (!clean) return "";

  if (isTheaterProxyUrl(clean)) {
    if (!options?.bypassCache && options?.retryNonce === undefined) {
      return clean;
    }
    const stripped = clean
      .replace(/[?&]bypass_cache=[^&]*/gi, "")
      .replace(/[?&]_r=[^&]*/gi, "");
    const sep = stripped.includes("?") ? "&" : "?";
    if (options.bypassCache) {
      const nonce =
        options.retryNonce !== undefined && String(options.retryNonce).length > 0
          ? String(options.retryNonce)
          : String(Date.now());
      return `${stripped}${sep}bypass_cache=1&_r=${encodeURIComponent(nonce)}`;
    }
    if (options.retryNonce !== "" && options.retryNonce !== 0) {
      return `${stripped}${sep}_r=${encodeURIComponent(String(options.retryNonce))}`;
    }
    return stripped;
  }

  if (PASSTHROUGH_SCHEME_RE.test(clean)) {
    return clean;
  }

  // Same-origin HTTP(S) URLs (e.g. `http://tauri.localhost/...` or `http://asset.localhost/...`) pass through.
  if (HTTP_URL_RE.test(clean) && typeof window !== "undefined") {
    try {
      const parsed = new URL(clean);
      if (parsed.origin === window.location.origin) {
        return clean;
      }
    } catch {
      // fall through
    }
  }

  // Highest priority (for both external HTTP(S) URLs AND bare filenames / relative gallery paths):
  // user's bound local gallery pack on disk.
  const localOverride = resolveLocalGalleryOverride(clean);
  if (localOverride) {
    return localOverride;
  }

  const env = resolveSandboxOrigin();
  const normalizedTarget = stripInternalRetryParams(clean);

  if (env.proxyAvailable && env.origin && options?.localGallery) {
    const galleryHit = resolveLocalGalleryMapUrl(
      normalizedTarget,
      options.localGallery,
      env.origin,
    );
    if (galleryHit) {
      return galleryHit;
    }
  }

  if (!HTTP_URL_RE.test(clean)) {
    return clean;
  }

  if (env.proxyAvailable && env.origin) {
    let proxyUrl = `${env.origin}/proxy?url=${encodeURIComponent(normalizedTarget)}`;
    const cardId = options?.cardId?.trim();
    if (cardId) {
      proxyUrl += `&card=${encodeURIComponent(cardId)}`;
    }
    if (options?.bypassCache) {
      const nonce =
        options.retryNonce !== undefined && String(options.retryNonce).length > 0
          ? String(options.retryNonce)
          : String(Date.now());
      proxyUrl += `&bypass_cache=1&_r=${encodeURIComponent(nonce)}`;
    } else if (
      options?.retryNonce !== undefined &&
      options.retryNonce !== "" &&
      options.retryNonce !== 0
    ) {
      proxyUrl += `&_r=${encodeURIComponent(String(options.retryNonce))}`;
    }
    return proxyUrl;
  }

  return normalizedTarget;
}

/**
 * Rewrites external `url(...)` references inside `<style>` text or inline `[style]` attributes
 * through `resolveTheaterImageUrl` so CSS backgrounds/icons share the persistent disk cache.
 */
export function rewriteCssUrlsForTheaterMedia(
  cssText: string,
  options?: ResolveTheaterImageOptions,
): string {
  if (!cssText || !/url\s*\(/i.test(cssText)) return cssText;
  return cssText.replace(
    /url\(\s*(?:"([^"]+)"|'([^']+)'|([^)'"\s]+))\s*\)/gi,
    (fullMatch, dq: string | undefined, sq: string | undefined, bare: string | undefined) => {
      const raw = (dq ?? sq ?? bare ?? "").trim();
      if (
        !raw ||
        PASSTHROUGH_SCHEME_RE.test(raw) ||
        raw.startsWith("/gallery?") ||
        raw.startsWith("/proxy?") ||
        raw.startsWith("/vendor/") ||
        isTheaterProxyUrl(raw) ||
        isTheaterSandboxAssetUrl(raw)
      ) {
        return fullMatch;
      }
      const rewritten = resolveTheaterImageUrl(raw, options);
      if (!rewritten || rewritten === raw) {
        return fullMatch;
      }
      return `url("${rewritten.replace(/"/g, '\\"')}")`;
    },
  );
}
