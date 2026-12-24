import {
  NEUTRAL_DARK_ACCENT,
  NEUTRAL_LIGHT_ACCENT,
  type CardAccentPalette,
} from "../../Sandbox/themeTokens";

interface RgbaColor {
  r: number;
  g: number;
  b: number;
  a: number;
}

interface HslColor {
  h: number;
  s: number;
  l: number;
}

const MAX_HTML_CACHE_ENTRIES = 128;
const htmlAccentLruCache = new Map<string, CardAccentPalette | null>();
const avatarAccentCache = new Map<string, CardAccentPalette>();

function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

function fastHashSamples(samples: string[]): string {
  let h = 2166136261;
  for (let s = 0; s < samples.length; s++) {
    const str = samples[s] || "";
    const step = str.length > 4000 ? Math.floor(str.length / 1000) : 1;
    h ^= str.length;
    h = Math.imul(h, 16777619);
    for (let i = 0; i < str.length; i += step) {
      h ^= str.charCodeAt(i);
      h = Math.imul(h, 16777619);
    }
  }
  return (h >>> 0).toString(36);
}

function linearizeChannel(c255: number): number {
  const s = clamp(c255 / 255, 0, 1);
  return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
}

function relativeLuminance(r: number, g: number, b: number): number {
  return (
    0.2126 * linearizeChannel(r) +
    0.7152 * linearizeChannel(g) +
    0.0722 * linearizeChannel(b)
  );
}

function contrastRatio(lum1: number, lum2: number): number {
  const hi = Math.max(lum1, lum2);
  const lo = Math.min(lum1, lum2);
  return (hi + 0.05) / (lo + 0.05);
}

function rgbToHsl(r255: number, g255: number, b255: number): HslColor {
  const r = clamp(r255 / 255, 0, 1);
  const g = clamp(g255 / 255, 0, 1);
  const b = clamp(b255 / 255, 0, 1);
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  const d = max - min;
  if (d === 0) return { h: 0, s: 0, l };
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = 0;
  if (max === r) h = (g - b) / d + (g < b ? 6 : 0);
  else if (max === g) h = (b - r) / d + 2;
  else h = (r - g) / d + 4;
  return { h: (h * 60 + 360) % 360, s, l };
}

function hslToRgb(h: number, s: number, l: number): [number, number, number] {
  const hn = ((h % 360) + 360) % 360;
  const sn = clamp(s, 0, 1);
  const ln = clamp(l, 0, 1);
  if (sn === 0) {
    const v = Math.round(ln * 255);
    return [v, v, v];
  }
  const q = ln < 0.5 ? ln * (1 + sn) : ln + sn - ln * sn;
  const p = 2 * ln - q;
  const hue2rgb = (t: number) => {
    let tn = t;
    if (tn < 0) tn += 1;
    if (tn > 1) tn -= 1;
    if (tn < 1 / 6) return p + (q - p) * 6 * tn;
    if (tn < 1 / 2) return q;
    if (tn < 2 / 3) return p + (q - p) * (2 / 3 - tn) * 6;
    return p;
  };
  const r = Math.round(hue2rgb(hn / 360 + 1 / 3) * 255);
  const g = Math.round(hue2rgb(hn / 360) * 255);
  const b = Math.round(hue2rgb(hn / 360 - 1 / 3) * 255);
  return [r, g, b];
}

function rgbToHex(r: number, g: number, b: number): string {
  const toHex = (n: number) => clamp(Math.round(n), 0, 255).toString(16).padStart(2, "0");
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

function hslToHex(h: number, s: number, l: number): string {
  const [r, g, b] = hslToRgb(h, s, l);
  return rgbToHex(r, g, b);
}

function hslToRgba(h: number, s: number, l: number, alpha: number): string {
  const [r, g, b] = hslToRgb(h, s, l);
  return `rgba(${r}, ${g}, ${b}, ${alpha.toFixed(2)})`;
}

function parseCssColorToken(raw: string): RgbaColor | null {
  const token = raw.trim().toLowerCase();
  if (!token) return null;

  const hex = token.match(/^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i);
  if (hex) {
    const v = hex[1];
    if (v.length === 3 || v.length === 4) {
      const r = parseInt(v[0] + v[0], 16);
      const g = parseInt(v[1] + v[1], 16);
      const b = parseInt(v[2] + v[2], 16);
      const a = v.length === 4 ? parseInt(v[3] + v[3], 16) / 255 : 1;
      return { r, g, b, a };
    }
    const r = parseInt(v.slice(0, 2), 16);
    const g = parseInt(v.slice(2, 4), 16);
    const b = parseInt(v.slice(4, 6), 16);
    const a = v.length === 8 ? parseInt(v.slice(6, 8), 16) / 255 : 1;
    return { r, g, b, a };
  }

  const rgb = token.match(
    /^rgba?\(\s*([\d.]+)\s*[,\s]\s*([\d.]+)\s*[,\s]\s*([\d.]+)(?:\s*[,/]\s*([\d.]+%?))?\s*\)$/,
  );
  if (rgb) {
    const r = clamp(Number(rgb[1]), 0, 255);
    const g = clamp(Number(rgb[2]), 0, 255);
    const b = clamp(Number(rgb[3]), 0, 255);
    let a = 1;
    if (rgb[4] !== undefined) {
      a = rgb[4].endsWith("%") ? clamp(parseFloat(rgb[4]) / 100, 0, 1) : clamp(Number(rgb[4]), 0, 1);
    }
    return { r, g, b, a };
  }

  const hsl = token.match(
    /^hsla?\(\s*([\d.]+)(?:deg)?\s*[,\s]\s*([\d.]+)%\s*[,\s]\s*([\d.]+)%(?:\s*[,/]\s*([\d.]+%?))?\s*\)$/,
  );
  if (hsl) {
    const h = Number(hsl[1]);
    const s = clamp(Number(hsl[2]) / 100, 0, 1);
    const l = clamp(Number(hsl[3]) / 100, 0, 1);
    let a = 1;
    if (hsl[4] !== undefined) {
      a = hsl[4].endsWith("%") ? clamp(parseFloat(hsl[4]) / 100, 0, 1) : clamp(Number(hsl[4]), 0, 1);
    }
    const [r, g, b] = hslToRgb(h, s, l);
    return { r, g, b, a };
  }

  return null;
}

const COLOR_TOKEN_RE =
  /#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{4}|[0-9a-fA-F]{3})\b|rgba?\(\s*[\d.]+\s*[,\s]\s*[\d.]+\s*[,\s]\s*[\d.]+(?:\s*[,/]\s*[\d.]+%?)?\s*\)|hsla?\(\s*[\d.]+(?:deg)?\s*[,\s]\s*[\d.]+%\s*[,\s]\s*[\d.]+%(?:\s*[,/]\s*[\d.]+%?)?\s*\)/gi;

function extractColorsFromValue(val: string): RgbaColor[] {
  const out: RgbaColor[] = [];
  COLOR_TOKEN_RE.lastIndex = 0;
  let m: RegExpExecArray | null;
  while ((m = COLOR_TOKEN_RE.exec(val)) !== null) {
    const parsed = parseCssColorToken(m[0]);
    if (parsed) out.push(parsed);
  }
  return out;
}

/**
 * Applies perceptual HSL guardrails so extracted accents remain calm, legible (>= 4.5:1 text contrast),
 * and well-balanced on both porcelain-light and deep-slate-dark adaptive surfaces.
 */
function buildGuardedPalette(
  hue: number,
  sat: number,
  lightness: number,
  isDarkCard: boolean,
): CardAccentPalette {
  const h = ((hue % 360) + 360) % 360;
  if (isDarkCard) {
    const accentS = clamp(sat, 0.45, 0.75);
    const accentL = clamp(lightness, 0.62, 0.74);
    const inkS = clamp(sat, 0.32, 0.55);
    let inkL = clamp(lightness, 0.74, 0.82);
    const darkBgLum = relativeLuminance(0x1b, 0x1d, 0x22);
    for (let step = 0; step < 6; step++) {
      const [r, g, b] = hslToRgb(h, inkS, inkL);
      if (contrastRatio(relativeLuminance(r, g, b), darkBgLum) >= 4.5) break;
      inkL = clamp(inkL + 0.03, 0.74, 0.92);
    }
    return {
      accentHex: hslToHex(h, accentS, accentL),
      accentInkHex: hslToHex(h, inkS, inkL),
      tintRgba: hslToRgba(h, clamp(sat, 0.40, 0.68), 0.62, 0.08),
      borderRgba: hslToRgba(h, clamp(sat, 0.38, 0.66), 0.60, 0.24),
      isDarkCard: true,
    };
  }

  const accentS = clamp(sat, 0.42, 0.72);
  const accentL = clamp(lightness, 0.46, 0.60);
  const inkS = clamp(sat, 0.35, 0.58);
  let inkL = clamp(lightness, 0.30, 0.40);
  const lightBgLum = 1.0; // Pure white #FFFFFF
  for (let step = 0; step < 8; step++) {
    const [r, g, b] = hslToRgb(h, inkS, inkL);
    if (contrastRatio(relativeLuminance(r, g, b), lightBgLum) >= 4.5) break;
    inkL = clamp(inkL - 0.03, 0.18, 0.40);
  }
  return {
    accentHex: hslToHex(h, accentS, accentL),
    accentInkHex: hslToHex(h, inkS, inkL),
    tintRgba: hslToRgba(h, clamp(sat, 0.40, 0.68), 0.52, 0.05),
    borderRgba: hslToRgba(h, clamp(sat, 0.38, 0.65), 0.50, 0.16),
    isDarkCard: false,
  };
}

export function createNeutralCardAccentPalette(isDarkCard = false): CardAccentPalette {
  return isDarkCard ? { ...NEUTRAL_DARK_ACCENT } : { ...NEUTRAL_LIGHT_ACCENT };
}

interface HueBucket {
  weight: number;
  sinSum: number;
  cosSum: number;
  sSum: number;
  lSum: number;
}

function pickDominantHslFromBuckets(buckets: HueBucket[]): HslColor | null {
  let best: HueBucket | null = null;
  for (const b of buckets) {
    if (b.weight > 0 && (!best || b.weight > best.weight)) {
      best = b;
    }
  }
  if (!best || best.weight <= 0) return null;
  const meanRad = Math.atan2(best.sinSum, best.cosSum);
  const h = ((meanRad * 180) / Math.PI + 360) % 360;
  return {
    h,
    s: best.sSum / best.weight,
    l: best.lSum / best.weight,
  };
}

function addChromaticSample(buckets: HueBucket[], color: RgbaColor, weight: number): void {
  if (color.a < 0.25) return;
  const maxC = Math.max(color.r, color.g, color.b);
  const minC = Math.min(color.r, color.g, color.b);
  // Exclude near-gray / Tailwind cool-gray borders (e.g. #d1d5db, #9ca3af) where RGB spread is tiny
  if (maxC - minC < 24) return;
  const { h, s, l } = rgbToHsl(color.r, color.g, color.b);
  // Exclude low-saturation grays, near-white, and near-black tokens
  if (s < 0.16 || l > 0.96 || l < 0.08) return;
  const idx = Math.floor(((h % 360) + 360) % 360 / 12) % 30;
  const b = buckets[idx];
  const rad = (h * Math.PI) / 180;
  const effW = weight * Math.min(1, color.a) * (0.65 + s * 0.6);
  b.weight += effW;
  b.sinSum += Math.sin(rad) * effW;
  b.cosSum += Math.cos(rad) * effW;
  b.sSum += s * effW;
  b.lSum += l * effW;
}

function extractCssSourcesFromHtml(html: string): Array<{ css: string; isContainerInline?: boolean }> {
  const out: Array<{ css: string; isContainerInline?: boolean }> = [];
  if (!html) return out;

  const styleTagRe = /<style\b[^>]*>([\s\S]*?)<\/style>/gi;
  let m: RegExpExecArray | null;
  while ((m = styleTagRe.exec(html)) !== null) {
    if (m[1]?.trim()) out.push({ css: m[1] });
  }

  const inlineStyleRe = /<([a-zA-Z0-9-]+)\b[^>]*\bstyle\s*=\s*(?:"([^"]+)"|'([^']+)')/gi;
  while ((m = inlineStyleRe.exec(html)) !== null) {
    const tag = (m[1] || "").toLowerCase();
    const val = (m[2] ?? m[3] ?? "").trim();
    if (!val) continue;
    const isContainer = /^(?:body|html|main|section|article|div|table|form|aside)$/.test(tag);
    out.push({ css: val, isContainerInline: isContainer });
  }

  return out;
}

function touchLruCache(key: string, val: CardAccentPalette | null): void {
  if (htmlAccentLruCache.has(key)) {
    htmlAccentLruCache.delete(key);
  }
  htmlAccentLruCache.set(key, val);
  if (htmlAccentLruCache.size > MAX_HTML_CACHE_ENTRIES) {
    const oldest = htmlAccentLruCache.keys().next().value;
    if (oldest !== undefined) htmlAccentLruCache.delete(oldest);
  }
}

/**
 * Synchronous, LRU-cached accent & dark-mode detector scanning `<style>` and inline `style="..."`
 * declarations across a card's rendered HTML widget blocks. Returns `null` when no opaque dark
 * container background and no chromatic CSS colors are present (allowing async avatar fallback).
 */
export function extractAccentFromHtmlSync(params: {
  cardId: string;
  htmlSamples: string[];
}): CardAccentPalette | null {
  const nonEmpty = (params.htmlSamples ?? []).filter((s) => Boolean(s && s.trim()));
  if (nonEmpty.length === 0) return null;

  const cacheKey = `${params.cardId || "unknown"}::${fastHashSamples(nonEmpty)}`;
  if (htmlAccentLruCache.has(cacheKey)) {
    const cached = htmlAccentLruCache.get(cacheKey) ?? null;
    touchLruCache(cacheKey, cached);
    return cached ? { ...cached } : null;
  }

  const buckets: HueBucket[] = Array.from({ length: 30 }, () => ({
    weight: 0,
    sinSum: 0,
    cosSum: 0,
    sSum: 0,
    lSum: 0,
  }));

  let bgDarkWeight = 0;
  let bgLightWeight = 0;
  let bgLumSum = 0;
  let bgTotalWeight = 0;

  const declRe = /([a-zA-Z0-9_-]+)\s*:\s*([^;{}]+)/g;

  for (const html of nonEmpty) {
    const sources = extractCssSourcesFromHtml(html);
    for (const src of sources) {
      const cleanedCss = src.css.replace(/\/\*[\s\S]*?\*\//g, "");

      // Parse CSS rule blocks when stylesheet rules exist so container selectors carry higher dark-detection weight.
      if (!src.isContainerInline && cleanedCss.includes("{")) {
        const ruleRe = /([^{}]+)\{([^{}]+)\}/g;
        let rm: RegExpExecArray | null;
        while ((rm = ruleRe.exec(cleanedCss)) !== null) {
          const selector = (rm[1] || "").trim().toLowerCase();
          if (selector.startsWith("@")) continue;
          const body = rm[2] || "";
          const isContainerSel =
            /\b(?:body|html|:root|main|section|article)\b|\.(?:card|panel|container|wrapper|stage|board|sheet|hud|status|oracle-panel|id-card|shell|frame|box)\b/i.test(
              selector,
            );

          declRe.lastIndex = 0;
          let dm: RegExpExecArray | null;
          while ((dm = declRe.exec(body)) !== null) {
            const prop = dm[1].trim().toLowerCase();
            const val = dm[2].trim();
            const colors = extractColorsFromValue(val);
            if (colors.length === 0) continue;

            const isGradient = /(?:linear|radial|conic)-gradient\s*\(/i.test(val);
            const isBorder = prop.startsWith("border") || prop === "outline" || prop === "outline-color";
            const isBgProp = prop === "background" || prop === "background-color" || prop === "background-image";
            const isAccentVar =
              prop.startsWith("--") &&
              /(?:accent|primary|theme|rose|pink|gold|crimson|indigo|cyan|violet|emerald|brand|highlight)/i.test(
                prop,
              );
            const weight = isGradient || isBorder || isAccentVar ? 2 : 1;

            for (const c of colors) {
              addChromaticSample(buckets, c, weight);
              if (isBgProp && c.a >= 0.72) {
                const lum = relativeLuminance(c.r, c.g, c.b);
                const bgW = isContainerSel ? 3 : 1;
                bgLumSum += lum * bgW;
                bgTotalWeight += bgW;
                if (lum < 0.24) bgDarkWeight += bgW;
                else bgLightWeight += bgW;
              }
            }
          }
        }
      } else {
        // Inline `style="..."` declarations
        declRe.lastIndex = 0;
        let dm: RegExpExecArray | null;
        while ((dm = declRe.exec(cleanedCss)) !== null) {
          const prop = dm[1].trim().toLowerCase();
          const val = dm[2].trim();
          const colors = extractColorsFromValue(val);
          if (colors.length === 0) continue;

          const isGradient = /(?:linear|radial|conic)-gradient\s*\(/i.test(val);
          const isBorder = prop.startsWith("border") || prop === "outline" || prop === "outline-color";
          const isBgProp = prop === "background" || prop === "background-color" || prop === "background-image";
          const weight = isGradient || isBorder ? 2 : 1;

          for (const c of colors) {
            addChromaticSample(buckets, c, weight);
            if (isBgProp && c.a >= 0.72) {
              const lum = relativeLuminance(c.r, c.g, c.b);
              const bgW = src.isContainerInline ? 2 : 1;
              bgLumSum += lum * bgW;
              bgTotalWeight += bgW;
              if (lum < 0.24) bgDarkWeight += bgW;
              else bgLightWeight += bgW;
            }
          }
        }
      }
    }
  }

  const avgBgLum = bgTotalWeight > 0 ? bgLumSum / bgTotalWeight : 1.0;
  const isDarkCard = bgTotalWeight > 0 && bgDarkWeight > bgLightWeight && avgBgLum < 0.24;
  const dominant = pickDominantHslFromBuckets(buckets);

  if (!dominant && !isDarkCard) {
    touchLruCache(cacheKey, null);
    return null;
  }

  const palette = dominant
    ? buildGuardedPalette(dominant.h, dominant.s, dominant.l, isDarkCard)
    : createNeutralCardAccentPalette(true);

  touchLruCache(cacheKey, palette);
  return { ...palette };
}

async function extractAccentFromAvatarUrl(
  cardId: string,
  avatarUrl: string,
): Promise<CardAccentPalette | null> {
  if (!avatarUrl || typeof document === "undefined" || typeof Image === "undefined") {
    return null;
  }
  const cacheKey = `${cardId}::${avatarUrl}`;
  const cached = avatarAccentCache.get(cacheKey);
  if (cached) return { ...cached };

  return new Promise<CardAccentPalette | null>((resolve) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    let settled = false;
    const finish = (palette: CardAccentPalette | null) => {
      if (settled) return;
      settled = true;
      if (palette) avatarAccentCache.set(cacheKey, palette);
      resolve(palette ? { ...palette } : null);
    };
    const timer = typeof window !== "undefined" ? window.setTimeout(() => finish(null), 2500) : 0;

    img.onload = () => {
      if (timer) window.clearTimeout(timer);
      try {
        const size = 16;
        const canvas = document.createElement("canvas");
        canvas.width = size;
        canvas.height = size;
        const ctx = canvas.getContext("2d", { willReadFrequently: true });
        if (!ctx) {
          finish(null);
          return;
        }
        ctx.drawImage(img, 0, 0, size, size);
        const data = ctx.getImageData(0, 0, size, size).data;
        const buckets: HueBucket[] = Array.from({ length: 30 }, () => ({
          weight: 0,
          sinSum: 0,
          cosSum: 0,
          sSum: 0,
          lSum: 0,
        }));
        // Skip 2px border edge pixels to focus on the character subject
        for (let y = 2; y < size - 2; y++) {
          for (let x = 2; x < size - 2; x++) {
            const idx = (y * size + x) * 4;
            const a = data[idx + 3] / 255;
            if (a < 0.5) continue;
            addChromaticSample(
              buckets,
              { r: data[idx], g: data[idx + 1], b: data[idx + 2], a },
              1,
            );
          }
        }
        const dominant = pickDominantHslFromBuckets(buckets);
        finish(dominant ? buildGuardedPalette(dominant.h, dominant.s, dominant.l, false) : null);
      } catch {
        // Cross-origin tainted canvas or decode error -> fall back silently to neutral
        finish(null);
      }
    };
    img.onerror = () => {
      if (timer) window.clearTimeout(timer);
      finish(null);
    };
    img.src = avatarUrl;
  });
}

/**
 * Resolves a card's adaptive accent palette:
 * 1. Fast synchronous CSS/HTML extraction from widget samples (LRU cached).
 * 2. Async `16x16` offscreen `<canvas>` fallback on the card's avatar image.
 * 3. Neutral graphite gray fallback when neither CSS nor avatar yields a chromatic cluster.
 */
export async function extractCardAccentPalette(params: {
  cardId: string;
  htmlSamples: string[];
  avatarUrl?: string | null;
}): Promise<CardAccentPalette> {
  const fromHtml = extractAccentFromHtmlSync({
    cardId: params.cardId,
    htmlSamples: params.htmlSamples,
  });
  if (fromHtml) return fromHtml;

  if (params.avatarUrl) {
    const fromAvatar = await extractAccentFromAvatarUrl(params.cardId, params.avatarUrl);
    if (fromAvatar) return fromAvatar;
  }

  return createNeutralCardAccentPalette(false);
}
