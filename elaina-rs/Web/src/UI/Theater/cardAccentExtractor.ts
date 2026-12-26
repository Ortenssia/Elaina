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

const NAMED_CSS_RGB: Record<string, [number, number, number]> = {
  black: [0, 0, 0],
  white: [255, 255, 255],
  gray: [128, 128, 128],
  grey: [128, 128, 128],
  silver: [192, 192, 192],
  red: [220, 38, 38],
  crimson: [196, 30, 58],
  pink: [244, 114, 182],
  hotpink: [236, 72, 153],
  orange: [234, 88, 12],
  gold: [212, 160, 23],
  yellow: [234, 179, 8],
  green: [22, 163, 74],
  teal: [13, 148, 136],
  cyan: [6, 182, 212],
  aqua: [6, 182, 212],
  blue: [37, 99, 235],
  indigo: [67, 56, 202],
  purple: [147, 51, 234],
  violet: [124, 58, 237],
  magenta: [192, 38, 211],
  brown: [124, 68, 38],
};

function parseCssColorToken(raw: string): RgbaColor | null {
  const token = raw.trim().toLowerCase();
  if (!token) return null;

  if (NAMED_CSS_RGB[token]) {
    const [r, g, b] = NAMED_CSS_RGB[token];
    return { r, g, b, a: 1 };
  }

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
  /#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{4}|[0-9a-fA-F]{3})\b|rgba?\(\s*[\d.]+\s*[,\s]\s*[\d.]+\s*[,\s]\s*[\d.]+(?:\s*[,/]\s*[\d.]+%?)?\s*\)|hsla?\(\s*[\d.]+(?:deg)?\s*[,\s]\s*[\d.]+%\s*[,\s]\s*[\d.]+%(?:\s*[,/]\s*[\d.]+%?)?\s*\)|\b(?:black|white|crimson|hotpink|indigo|violet|magenta|purple|cyan|aqua|teal|gold)\b/gi;

function stripAtRuleBlocks(css: string): string {
  if (!css.includes("@")) return css;
  let out = "";
  let i = 0;
  while (i < css.length) {
    if (css[i] === "@") {
      const rest = css.slice(i);
      const atMatch = rest.match(/^@(?:media|keyframes|-webkit-keyframes|supports|container|layer)\b/i);
      if (atMatch) {
        const braceIdx = css.indexOf("{", i + atMatch[0].length);
        const semiIdx = css.indexOf(";", i + atMatch[0].length);
        if (braceIdx !== -1 && (semiIdx === -1 || braceIdx < semiIdx)) {
          let depth = 1;
          let j = braceIdx + 1;
          while (j < css.length && depth > 0) {
            if (css[j] === "{") depth += 1;
            else if (css[j] === "}") depth -= 1;
            j += 1;
          }
          i = j;
          continue;
        }
      }
    }
    out += css[i];
    i += 1;
  }
  return out;
}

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

/**
 * Re-derives `accentHex`, `accentInkHex`, `tintRgba`, and `borderRgba` for a target dark/light
 * surface whenever a user explicitly overrides a card's stage theme (e.g. `nocturne` on a light
 * card or `vellum` on a dark card), preventing light-mode dark ink from landing on dark stages.
 */
export function rebalancePaletteForSurface(
  palette: CardAccentPalette,
  targetIsDark: boolean,
): CardAccentPalette {
  const parsed = parseCssColorToken(palette.accentHex);
  const proseExtras = {
    ...(palette.dialogueHex ? { dialogueHex: palette.dialogueHex } : {}),
    ...(palette.actionHex ? { actionHex: palette.actionHex } : {}),
  };
  if (!parsed) {
    return { ...createNeutralCardAccentPalette(targetIsDark), ...proseExtras };
  }
  const hsl = rgbToHsl(parsed.r, parsed.g, parsed.b);
  if (hsl.s < 0.14) {
    return { ...createNeutralCardAccentPalette(targetIsDark), ...proseExtras };
  }
  return {
    ...buildGuardedPalette(hsl.h, hsl.s, hsl.l, targetIsDark),
    ...proseExtras,
  };
}

/**
 * Adapts a hex color for high-contrast chromatic readability on dark (`#1B1D22`) or light (`#FFFFFF`)
 * stage surfaces while preserving hue. Returns `null` if the input is unparseable or below `minSaturation`.
 */
export function adaptHexColorForStageSurface(
  rawColor: string | null | undefined,
  isDarkSurface: boolean,
  options?: { minSaturation?: number; targetLightness?: [number, number] },
): string | null {
  if (!rawColor) return null;
  const parsed = parseCssColorToken(rawColor);
  if (!parsed || parsed.a < 0.25) return null;
  const hsl = rgbToHsl(parsed.r, parsed.g, parsed.b);
  const minSat = options?.minSaturation ?? 0.14;
  if (hsl.s < minSat) return null;

  const h = hsl.h;
  if (isDarkSurface) {
    const s = clamp(hsl.s, 0.45, 0.88);
    const [loL, hiL] = options?.targetLightness ?? [0.70, 0.82];
    let l = clamp(hsl.l, loL, hiL);
    const darkBgLum = relativeLuminance(0x1b, 0x1d, 0x22);
    for (let step = 0; step < 8; step += 1) {
      const [r, g, b] = hslToRgb(h, s, l);
      if (contrastRatio(relativeLuminance(r, g, b), darkBgLum) >= 5.2) break;
      l = clamp(l + 0.03, loL, 0.90);
    }
    return hslToHex(h, s, l);
  }

  const s = clamp(hsl.s, 0.38, 0.82);
  const [loL, hiL] = options?.targetLightness ?? [0.28, 0.42];
  let l = clamp(hsl.l, loL, hiL);
  const lightBgLum = 1.0;
  for (let step = 0; step < 8; step += 1) {
    const [r, g, b] = hslToRgb(h, s, l);
    if (contrastRatio(relativeLuminance(r, g, b), lightBgLum) >= 4.8) break;
    l = clamp(l - 0.03, 0.18, hiL);
  }
  return hslToHex(h, s, l);
}

/**
 * Statically extracts card-authored prose quote (`q` / `--SmartThemeQuoteColor`) and
 * italic/thought (`em` / `--SmartThemeEmColor`) colors from enabled `tavernHelperScripts`
 * CSS without executing any card JavaScript.
 */
export function extractProseColorsFromCardScripts(
  scripts: Array<{ enabled?: boolean; content?: string }> | null | undefined,
): { dialogueHex?: string; actionHex?: string } {
  if (!Array.isArray(scripts) || scripts.length === 0) return {};
  let dialogueHex: string | undefined;
  let actionHex: string | undefined;

  const pickColorFromRuleBody = (body: string): string | undefined => {
    const colorMatch = body.match(/(?:^|[;\s{])color\s*:\s*([^;!\n}]+)/i);
    if (!colorMatch) return undefined;
    const parsed = parseCssColorToken(colorMatch[1]);
    if (!parsed || parsed.a < 0.35) return undefined;
    return rgbToHex(parsed.r, parsed.g, parsed.b);
  };

  const extractCssVarColor = (src: string, lowerSrc: string, varNameLower: string): string | undefined => {
    const idx = lowerSrc.indexOf(varNameLower);
    if (idx === -1) return undefined;
    const slice = src.slice(idx + varNameLower.length, idx + varNameLower.length + 80);
    const m = slice.match(/^\s*:\s*([^;!\r\n}]+)/);
    if (!m) return undefined;
    const parsed = parseCssColorToken(m[1]);
    if (!parsed || parsed.a < 0.35) return undefined;
    return rgbToHex(parsed.r, parsed.g, parsed.b);
  };

  for (const script of scripts) {
    if (!script?.enabled || !script.content) continue;
    const src = script.content;
    const lowerSrc = src.toLowerCase();

    // Linear O(N) bounded-window scan around each `.mes_text` occurrence (zero ReDoS risk
    // on multi-MB minified tavernHelper scripts).
    let searchPos = 0;
    while ((!dialogueHex || !actionHex) && searchPos < lowerSrc.length) {
      const hitIdx = lowerSrc.indexOf(".mes_text", searchPos);
      if (hitIdx === -1) break;
      searchPos = hitIdx + 9;

      let selStart = Math.max(0, hitIdx - 240);
      for (let i = hitIdx - 1; i >= selStart; i -= 1) {
        const ch = src[i];
        if (ch === "{" || ch === "}" || ch === ";") {
          selStart = i + 1;
          break;
        }
      }

      const maxOpen = Math.min(src.length, hitIdx + 240);
      let openBrace = -1;
      for (let i = hitIdx + 9; i < maxOpen; i += 1) {
        const ch = src[i];
        if (ch === "{") {
          openBrace = i;
          break;
        }
        if (ch === "}" || ch === ";") break;
      }
      if (openBrace === -1) continue;

      const closeBrace = src.indexOf("}", openBrace + 1);
      if (closeBrace === -1 || closeBrace - openBrace > 2048) continue;

      const selector = src.slice(selStart, openBrace);
      if (/\.user|is_user\s*=\s*["']?true/i.test(selector)) continue;
      const body = src.slice(openBrace + 1, closeBrace);

      if (!dialogueHex && /\bq\b/i.test(selector)) {
        const found = pickColorFromRuleBody(body);
        if (found) dialogueHex = found;
      }
      if (
        !actionHex &&
        /(?:p\s*>\s*)?\bem\b/i.test(selector) &&
        !/blockquote|summary|\bli\b/i.test(selector)
      ) {
        const found = pickColorFromRuleBody(body);
        if (found) actionHex = found;
      }
    }

    if (!dialogueHex) {
      dialogueHex = extractCssVarColor(src, lowerSrc, "--smartthemequotecolor");
    }
    if (!actionHex) {
      actionHex = extractCssVarColor(src, lowerSrc, "--smartthemeemcolor");
    }

    if (dialogueHex && actionHex) break;
  }

  return {
    ...(dialogueHex ? { dialogueHex } : {}),
    ...(actionHex ? { actionHex } : {}),
  };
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
  let containerDarkWeight = 0;
  let containerLightWeight = 0;
  let containerLumSum = 0;
  let containerBgTotalWeight = 0;
  let containerLightTextWeight = 0;
  let containerDarkTextWeight = 0;
  let rootExplicitDarkScheme = false;
  let rootExplicitLightScheme = false;
  let rootBgDarkWeight = 0;
  let rootBgLightWeight = 0;

  const ROOT_SEL_RE =
    /(?:^|[\s,+>~])(?:body|html|:root)(?=$|[\s,+>~.#:\[])/i;
  const CONTAINER_SEL_RE =
    /(?:^|[\s,+>~])(?:body|html|:root|main|section|article)\b|(?:[.#][a-z0-9_-]*(?:root|wrap|wrapper|card|panel|container|stage|board|sheet|hud|status|shell|frame|box|app|modal|window|page|dossier|archive|theme|bg)\b)/i;
  const DECORATIVE_BG_SEL_RE =
    /(?:btn|button|tab|badge|tag|pill|chip|dot|bar|fill|progress|meter|track|slider|sticker|avatar|thumb|icon|tip|tooltip|toast|label|highlight|accent|glow|spark|active|hover|focus|\.on\b|::before|::after)/i;

  const declRe = /([a-zA-Z0-9_-]+)\s*:\s*([^;{}]+)/g;

  for (const html of nonEmpty) {
    const sources = extractCssSourcesFromHtml(html);

    // Pre-pass: collect CSS custom property definitions (`--bg`, `--font`, `--theme`, etc.) so
    // `background: var(--bg)` and `color: var(--font)` resolve accurately during dark detection.
    const cssVarMap = new Map<string, string>();
    for (const src of sources) {
      const cleanedPre = stripAtRuleBlocks(src.css.replace(/\/\*[\s\S]*?\*\//g, ""));
      declRe.lastIndex = 0;
      let vm: RegExpExecArray | null;
      while ((vm = declRe.exec(cleanedPre)) !== null) {
        const p = vm[1].trim().toLowerCase();
        if (p.startsWith("--")) {
          const v = vm[2].trim();
          if (v && !v.includes("var(") && !cssVarMap.has(p)) {
            cssVarMap.set(p, v);
          }
        }
      }
    }
    const resolveCssVars = (val: string): string => {
      if (!val.includes("var(") || cssVarMap.size === 0) return val;
      return val.replace(
        /var\(\s*(--[a-zA-Z0-9_-]+)(?:\s*,\s*([^)]+))?\s*\)/g,
        (_m, name: string, fallback?: string) =>
          cssVarMap.get(name.toLowerCase()) ?? fallback?.trim() ?? "",
      );
    };

    for (const src of sources) {
      const cleanedCss = stripAtRuleBlocks(src.css.replace(/\/\*[\s\S]*?\*\//g, ""));

      // Parse CSS rule blocks when stylesheet rules exist so root & container selectors carry
      // proportional dark-detection weight without gradient accent stops outvoting `:root`/`body`.
      if (!src.isContainerInline && cleanedCss.includes("{")) {
        const ruleRe = /([^{}]+)\{([^{}]+)\}/g;
        let rm: RegExpExecArray | null;
        while ((rm = ruleRe.exec(cleanedCss)) !== null) {
          const selector = (rm[1] || "").trim().toLowerCase();
          if (selector.startsWith("@")) continue;
          const body = rm[2] || "";
          const isDecorativeSel = DECORATIVE_BG_SEL_RE.test(selector);
          const isRootSel = !isDecorativeSel && ROOT_SEL_RE.test(selector);
          const isContainerSel = isRootSel || (!isDecorativeSel && CONTAINER_SEL_RE.test(selector));

          declRe.lastIndex = 0;
          let dm: RegExpExecArray | null;
          while ((dm = declRe.exec(body)) !== null) {
            const prop = dm[1].trim().toLowerCase();
            const rawVal = dm[2].trim();
            if (prop === "color-scheme" && isRootSel) {
              const schemeNorm = rawVal.replace(/\s*!important\s*$/i, "").trim().toLowerCase();
              if (schemeNorm === "dark") {
                rootExplicitDarkScheme = true;
              } else if (schemeNorm === "light") {
                rootExplicitLightScheme = true;
              }
              continue;
            }
            const val = resolveCssVars(rawVal);
            const colors = extractColorsFromValue(val);
            if (colors.length === 0) continue;

            const isConicGradient = /conic-gradient\s*\(/i.test(val);
            const isGradient = /(?:linear|radial|conic)-gradient\s*\(/i.test(val);
            const isBorder = prop.startsWith("border") || prop === "outline" || prop === "outline-color";
            const isBgProp = prop === "background" || prop === "background-color" || prop === "background-image";
            const isTextColor = prop === "color";
            const isAccentVar =
              prop.startsWith("--") &&
              /(?:accent|primary|theme|rose|pink|gold|crimson|indigo|cyan|violet|emerald|brand|highlight)/i.test(
                prop,
              );
            const weight = isGradient || isBorder || isAccentVar ? 2 : 1;

            for (const c of colors) {
              addChromaticSample(buckets, c, weight);
              if (isTextColor && isContainerSel && c.a >= 0.72) {
                const lum = relativeLuminance(c.r, c.g, c.b);
                const textW = isRootSel ? 6 : 2;
                if (lum >= 0.55) containerLightTextWeight += textW;
                else if (lum <= 0.25) containerDarkTextWeight += textW;
              }
            }

            if (isBgProp && !isDecorativeSel && !isConicGradient) {
              if (isGradient) {
                // Aggregate multi-stop gradients into a single average-luminance vote so decorative
                // highlight/bar gradients on `.panel-*` or `.box-*` never outvote `:root`/`body`.
                const opaqueStops = colors.filter((c) => c.a >= 0.72);
                if (opaqueStops.length > 0) {
                  let lumSum = 0;
                  for (const c of opaqueStops) {
                    lumSum += relativeLuminance(c.r, c.g, c.b);
                  }
                  const avgStopLum = lumSum / opaqueStops.length;
                  const gradBgW = isRootSel ? 12 : isContainerSel ? 2 : 1;
                  bgLumSum += avgStopLum * gradBgW;
                  bgTotalWeight += gradBgW;
                  if (avgStopLum < 0.24) bgDarkWeight += gradBgW;
                  else bgLightWeight += gradBgW;
                  if (isContainerSel) {
                    containerLumSum += avgStopLum * gradBgW;
                    containerBgTotalWeight += gradBgW;
                    if (avgStopLum < 0.24) containerDarkWeight += gradBgW;
                    else containerLightWeight += gradBgW;
                  }
                  if (isRootSel) {
                    if (avgStopLum < 0.24) rootBgDarkWeight += gradBgW;
                    else rootBgLightWeight += gradBgW;
                  }
                }
              } else {
                const solidBgW = isRootSel ? 24 : isContainerSel ? 6 : 1;
                for (const c of colors) {
                  const lum = relativeLuminance(c.r, c.g, c.b);
                  if (c.a >= 0.72) {
                    bgLumSum += lum * solidBgW;
                    bgTotalWeight += solidBgW;
                    if (lum < 0.24) bgDarkWeight += solidBgW;
                    else bgLightWeight += solidBgW;
                    if (isContainerSel) {
                      containerLumSum += lum * solidBgW;
                      containerBgTotalWeight += solidBgW;
                      if (lum < 0.24) containerDarkWeight += solidBgW;
                      else containerLightWeight += solidBgW;
                    }
                    if (isRootSel) {
                      if (lum < 0.24) rootBgDarkWeight += solidBgW;
                      else rootBgLightWeight += solidBgW;
                    }
                  } else if (isContainerSel && c.a >= 0.45 && lum < 0.16) {
                    // Dark translucent card surfaces (e.g. `rgba(10, 8, 14, 0.55)`) reinforce dark theme
                    const transW = isRootSel ? 8 : 3;
                    containerLumSum += lum * transW;
                    containerBgTotalWeight += transW;
                    containerDarkWeight += transW;
                    if (isRootSel) rootBgDarkWeight += transW;
                  }
                }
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
          const val = resolveCssVars(dm[2].trim());
          const colors = extractColorsFromValue(val);
          if (colors.length === 0) continue;

          const isConicGradient = /conic-gradient\s*\(/i.test(val);
          const isGradient = /(?:linear|radial|conic)-gradient\s*\(/i.test(val);
          const isBorder = prop.startsWith("border") || prop === "outline" || prop === "outline-color";
          const isBgProp = prop === "background" || prop === "background-color" || prop === "background-image";
          const isTextColor = prop === "color";
          const weight = isGradient || isBorder ? 2 : 1;

          for (const c of colors) {
            addChromaticSample(buckets, c, weight);
            if (isTextColor && src.isContainerInline && c.a >= 0.72) {
              const lum = relativeLuminance(c.r, c.g, c.b);
              if (lum >= 0.55) containerLightTextWeight += 1;
              else if (lum <= 0.25) containerDarkTextWeight += 1;
            }
          }
          if (isBgProp && !isConicGradient) {
            const opaqueStops = colors.filter((c) => c.a >= 0.72);
            if (isGradient && opaqueStops.length > 0) {
              const avgStopLum =
                opaqueStops.reduce((sum, c) => sum + relativeLuminance(c.r, c.g, c.b), 0) /
                opaqueStops.length;
              const bgW = src.isContainerInline ? 2 : 1;
              bgLumSum += avgStopLum * bgW;
              bgTotalWeight += bgW;
              if (avgStopLum < 0.24) bgDarkWeight += bgW;
              else bgLightWeight += bgW;
              if (src.isContainerInline) {
                containerLumSum += avgStopLum * bgW;
                containerBgTotalWeight += bgW;
                if (avgStopLum < 0.24) containerDarkWeight += bgW;
                else containerLightWeight += bgW;
              }
            } else {
              for (const c of opaqueStops) {
                const lum = relativeLuminance(c.r, c.g, c.b);
                const bgW = src.isContainerInline ? 4 : 1;
                bgLumSum += lum * bgW;
                bgTotalWeight += bgW;
                if (lum < 0.24) bgDarkWeight += bgW;
                else bgLightWeight += bgW;
                if (src.isContainerInline) {
                  containerLumSum += lum * bgW;
                  containerBgTotalWeight += bgW;
                  if (lum < 0.24) containerDarkWeight += bgW;
                  else containerLightWeight += bgW;
                }
              }
            }
          }
        }
      }
    }
  }

  const avgContainerBgLum =
    containerBgTotalWeight > 0 ? containerLumSum / containerBgTotalWeight : 1.0;
  const avgBgLum = bgTotalWeight > 0 ? bgLumSum / bgTotalWeight : 1.0;
  const explicitRootSaysDark =
    rootExplicitDarkScheme &&
    !rootExplicitLightScheme &&
    rootBgDarkWeight >= rootBgLightWeight;
  const containerSaysDark =
    containerBgTotalWeight > 0 &&
    containerDarkWeight > containerLightWeight &&
    (avgContainerBgLum < 0.24 ||
      (avgContainerBgLum < 0.34 && containerLightTextWeight > containerDarkTextWeight));
  const fallbackSaysDark =
    containerBgTotalWeight === 0 &&
    bgTotalWeight > 0 &&
    bgDarkWeight > bgLightWeight &&
    avgBgLum < 0.24;
  const isDarkCard = explicitRootSaysDark || containerSaysDark || fallbackSaysDark;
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
