import type {
  TheaterStatusDisplayPlacement,
  TheaterStatusExtractMode,
} from "./theaterRichText";

export type TheaterSemanticRole =
  | "narration"
  | "dialogue"
  | "action"
  | "term"
  | "location"
  | "bookTitle";

export interface TheaterRoleStyle {
  color: string;
  bold: boolean;
  italic: boolean;
  underline: boolean;
  subtleBg: boolean;
  /** Relative font size scale (e.g. 0.95, 1.0, 1.04) */
  fontScale: number;
}

export interface TheaterCustomModelPrice {
  /** USD per 1M uncached input tokens */
  inputPerM: number;
  /** USD per 1M cached input tokens */
  cachedPerM: number;
  /** USD per 1M output tokens */
  outputPerM: number;
}

export interface TheaterTypographyConfig {
  presetId: string;
  baseFontSize: number;
  lineHeight: number;
  /** Infer unquoted spoken lines as dialogue in paragraphs mixing `（动作）`/`*动作*` with bare speech */
  inferActionDialogue: boolean;
  worldbookGlossEnabled: boolean;
  worldbookGlossColor: string;
  showModelLogo: boolean;
  showMetricsFooter: boolean;
  showLeftStatusPanel: boolean;
  statusDisplayPlacement: TheaterStatusDisplayPlacement;
  statusExtractMode: TheaterStatusExtractMode;
  showThinkingPanel: boolean;
  /** Allow bare mouse-wheel edge overscroll to flip pages (Alt+Wheel always works) */
  wheelPageFlip: boolean;
  currencyUnit: "CNY" | "USD";
  cnyRate: number;
  customPricing: Record<string, TheaterCustomModelPrice>;
  roles: Record<TheaterSemanticRole, TheaterRoleStyle>;
}

export interface InkSwatch {
  name: string;
  hex: string;
}

/** Curated high-contrast inks harmonized with sunlit #FAF5EA cotton-rag parchment. */
export const PARCHMENT_INK_SWATCHES: InkSwatch[] = [
  { name: "炭墨黑", hex: "#1F1713" },
  { name: "胡桃褐", hex: "#3A2E25" },
  { name: "浅茶褐", hex: "#725E4C" },
  { name: "暗茜红", hex: "#6E242C" },
  { name: "朱砂绯", hex: "#963434" },
  { name: "青金靛", hex: "#2C4170" },
  { name: "黛青蓝", hex: "#255362" },
  { name: "松烟绿", hex: "#2E5641" },
  { name: "古铜金", hex: "#7D5624" },
  { name: "绛紫墨", hex: "#5A3666" },
];

export const SEMANTIC_ROLE_META: Array<{
  key: TheaterSemanticRole;
  label: string;
  tokenHint: string;
}> = [
  { key: "narration", label: "旁白正文", tokenHint: "常规叙述文字" },
  { key: "dialogue", label: "角色对白", tokenHint: "“...” / 「...」" },
  { key: "action", label: "动作与心理", tokenHint: "*...* / （...）" },
  { key: "term", label: "物品 / 魔法 / 专名", tokenHint: "『...』" },
  { key: "location", label: "地点 / 阶段眉标", tokenHint: "【...】" },
  { key: "bookTitle", label: "典籍 / 书名", tokenHint: "《...》 / 〈...〉" },
];

export interface TypographyPalettePreset {
  id: string;
  name: string;
  hint: string;
  previewDots: [string, string, string, string];
  worldbookGlossColor: string;
  roles: Record<TheaterSemanticRole, TheaterRoleStyle>;
}

export const TYPOGRAPHY_PALETTE_PRESETS: TypographyPalettePreset[] = [
  {
    id: "four_ink",
    name: "四墨典籍",
    hint: "对白暗茜红加粗 · 专名青金靛 · 地点古铜金 · 动作浅茶斜体",
    previewDots: ["#3A2E25", "#6E242C", "#2C4170", "#7D5624"],
    worldbookGlossColor: "#2C4170",
    roles: {
      narration: { color: "#3A2E25", bold: false, italic: false, underline: false, subtleBg: false, fontScale: 1.0 },
      dialogue: { color: "#6E242C", bold: true, italic: false, underline: false, subtleBg: false, fontScale: 1.02 },
      action: { color: "#725E4C", bold: false, italic: true, underline: false, subtleBg: false, fontScale: 0.97 },
      term: { color: "#2C4170", bold: true, italic: false, underline: true, subtleBg: false, fontScale: 1.0 },
      location: { color: "#7D5624", bold: true, italic: false, underline: false, subtleBg: true, fontScale: 1.0 },
      bookTitle: { color: "#5A3666", bold: false, italic: false, underline: false, subtleBg: false, fontScale: 1.0 },
    },
  },
  {
    id: "classic_ink",
    name: "素雅深墨",
    hint: "实体书卷观感 · 对白炭墨加粗 · 克制微装饰零艳色",
    previewDots: ["#3A2E25", "#1F1713", "#725E4C", "#7D5624"],
    worldbookGlossColor: "#7D5624",
    roles: {
      narration: { color: "#3A2E25", bold: false, italic: false, underline: false, subtleBg: false, fontScale: 1.0 },
      dialogue: { color: "#1F1713", bold: true, italic: false, underline: false, subtleBg: false, fontScale: 1.02 },
      action: { color: "#725E4C", bold: false, italic: true, underline: false, subtleBg: false, fontScale: 0.96 },
      term: { color: "#3A2E25", bold: true, italic: false, underline: true, subtleBg: false, fontScale: 1.0 },
      location: { color: "#7D5624", bold: true, italic: false, underline: false, subtleBg: true, fontScale: 1.0 },
      bookTitle: { color: "#3A2E25", bold: false, italic: true, underline: false, subtleBg: false, fontScale: 1.0 },
    },
  },
  {
    id: "indigo_dialogue",
    name: "青金对白",
    hint: "冷暖高辨识 · 对白青金靛加粗 · 专名朱砂绯 · 地点古铜金",
    previewDots: ["#3A2E25", "#2C4170", "#963434", "#7D5624"],
    worldbookGlossColor: "#255362",
    roles: {
      narration: { color: "#3A2E25", bold: false, italic: false, underline: false, subtleBg: false, fontScale: 1.0 },
      dialogue: { color: "#2C4170", bold: true, italic: false, underline: false, subtleBg: false, fontScale: 1.02 },
      action: { color: "#725E4C", bold: false, italic: true, underline: false, subtleBg: false, fontScale: 0.97 },
      term: { color: "#963434", bold: true, italic: false, underline: true, subtleBg: false, fontScale: 1.0 },
      location: { color: "#7D5624", bold: true, italic: false, underline: false, subtleBg: true, fontScale: 1.0 },
      bookTitle: { color: "#255362", bold: false, italic: false, underline: false, subtleBg: false, fontScale: 1.0 },
    },
  },
  {
    id: "pine_scroll",
    name: "松烟花笺",
    hint: "清雅松烟绿专名 · 暗茜红地点 · 炭墨黑对白",
    previewDots: ["#3A2E25", "#1F1713", "#2E5641", "#6E242C"],
    worldbookGlossColor: "#2E5641",
    roles: {
      narration: { color: "#3A2E25", bold: false, italic: false, underline: false, subtleBg: false, fontScale: 1.0 },
      dialogue: { color: "#1F1713", bold: true, italic: false, underline: false, subtleBg: false, fontScale: 1.03 },
      action: { color: "#725E4C", bold: false, italic: true, underline: false, subtleBg: false, fontScale: 0.96 },
      term: { color: "#2E5641", bold: true, italic: false, underline: true, subtleBg: false, fontScale: 1.0 },
      location: { color: "#6E242C", bold: true, italic: false, underline: false, subtleBg: true, fontScale: 1.0 },
      bookTitle: { color: "#255362", bold: false, italic: false, underline: false, subtleBg: false, fontScale: 1.0 },
    },
  },
];

const STORAGE_KEY = "elaina_theater_typography_v1";
const SYNC_EVENT = "elaina:theater-typography-changed";

export function createDefaultTypographyConfig(): TheaterTypographyConfig {
  const base = TYPOGRAPHY_PALETTE_PRESETS[0];
  return {
    presetId: base.id,
    baseFontSize: 15.5,
    lineHeight: 1.88,
    inferActionDialogue: true,
    worldbookGlossEnabled: true,
    worldbookGlossColor: base.worldbookGlossColor,
    showModelLogo: true,
    showMetricsFooter: true,
    showLeftStatusPanel: true,
    statusDisplayPlacement: "smart",
    statusExtractMode: "auto",
    showThinkingPanel: true,
    wheelPageFlip: false,
    currencyUnit: "CNY",
    cnyRate: 7.25,
    customPricing: {},
    roles: JSON.parse(JSON.stringify(base.roles)),
  };
}

export function applyPalettePreset(
  current: TheaterTypographyConfig,
  presetId: string,
): TheaterTypographyConfig {
  const found = TYPOGRAPHY_PALETTE_PRESETS.find((p) => p.id === presetId);
  if (!found) return current;
  return {
    ...current,
    presetId: found.id,
    worldbookGlossColor: found.worldbookGlossColor,
    roles: JSON.parse(JSON.stringify(found.roles)),
  };
}

export function loadTheaterTypographyConfig(): TheaterTypographyConfig {
  const fallback = createDefaultTypographyConfig();
  if (typeof window === "undefined") return fallback;
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return fallback;
    const parsed = JSON.parse(raw) as Partial<TheaterTypographyConfig>;
    const mergedRoles = { ...fallback.roles };
    if (parsed.roles && typeof parsed.roles === "object") {
      for (const { key } of SEMANTIC_ROLE_META) {
        const incoming = parsed.roles[key];
        if (incoming && typeof incoming === "object") {
          mergedRoles[key] = {
            ...fallback.roles[key],
            ...incoming,
          };
        }
      }
    }
    return {
      presetId: typeof parsed.presetId === "string" ? parsed.presetId : fallback.presetId,
      baseFontSize:
        typeof parsed.baseFontSize === "number"
          ? Math.max(12, Math.min(24, parsed.baseFontSize))
          : fallback.baseFontSize,
      lineHeight:
        typeof parsed.lineHeight === "number"
          ? Math.max(1.4, Math.min(2.4, parsed.lineHeight))
          : fallback.lineHeight,
      inferActionDialogue:
        typeof parsed.inferActionDialogue === "boolean"
          ? parsed.inferActionDialogue
          : fallback.inferActionDialogue,
      worldbookGlossEnabled:
        typeof parsed.worldbookGlossEnabled === "boolean"
          ? parsed.worldbookGlossEnabled
          : fallback.worldbookGlossEnabled,
      worldbookGlossColor:
        typeof parsed.worldbookGlossColor === "string" && parsed.worldbookGlossColor.trim()
          ? parsed.worldbookGlossColor
          : fallback.worldbookGlossColor,
      showModelLogo:
        typeof parsed.showModelLogo === "boolean" ? parsed.showModelLogo : fallback.showModelLogo,
      showMetricsFooter:
        typeof parsed.showMetricsFooter === "boolean"
          ? parsed.showMetricsFooter
          : fallback.showMetricsFooter,
      showLeftStatusPanel:
        typeof parsed.showLeftStatusPanel === "boolean"
          ? parsed.showLeftStatusPanel
          : fallback.showLeftStatusPanel,
      statusDisplayPlacement:
        parsed.statusDisplayPlacement === "smart" ||
        parsed.statusDisplayPlacement === "left" ||
        parsed.statusDisplayPlacement === "footer" ||
        parsed.statusDisplayPlacement === "hidden"
          ? parsed.statusDisplayPlacement
          : parsed.showLeftStatusPanel === false
            ? "hidden"
            : fallback.statusDisplayPlacement,
      statusExtractMode:
        parsed.statusExtractMode === "auto" ||
        parsed.statusExtractMode === "standard_only" ||
        parsed.statusExtractMode === "preserve_raw"
          ? parsed.statusExtractMode
          : fallback.statusExtractMode,
      showThinkingPanel:
        typeof parsed.showThinkingPanel === "boolean"
          ? parsed.showThinkingPanel
          : fallback.showThinkingPanel,
      wheelPageFlip:
        typeof parsed.wheelPageFlip === "boolean"
          ? parsed.wheelPageFlip
          : fallback.wheelPageFlip,
      currencyUnit: parsed.currencyUnit === "USD" ? "USD" : "CNY",
      cnyRate:
        typeof parsed.cnyRate === "number" && parsed.cnyRate > 0 ? parsed.cnyRate : fallback.cnyRate,
      customPricing:
        parsed.customPricing && typeof parsed.customPricing === "object"
          ? parsed.customPricing
          : {},
      roles: mergedRoles,
    };
  } catch {
    return fallback;
  }
}

export function resolveTurnCostUsd(
  metrics: {
    model: string;
    promptTokens: number;
    cachedTokens: number;
    completionTokens: number;
    estimatedCostUsd?: number | null;
  },
  config: TheaterTypographyConfig,
  profile?: {
    priceInputPerM?: number | null;
    priceCachedInputPerM?: number | null;
    priceOutputPerM?: number | null;
    priceCurrency?: string | null;
  } | null,
): number | null {
  if (
    profile &&
    (typeof profile.priceInputPerM === "number" ||
      typeof profile.priceCachedInputPerM === "number" ||
      typeof profile.priceOutputPerM === "number")
  ) {
    const inP = Math.max(0, profile.priceInputPerM ?? 0);
    const cacheP = Math.max(0, profile.priceCachedInputPerM ?? inP * 0.25);
    const outP = Math.max(0, profile.priceOutputPerM ?? 0);
    const uncached = Math.max(0, metrics.promptTokens - metrics.cachedTokens);
    const raw =
      (uncached * inP + metrics.cachedTokens * cacheP + metrics.completionTokens * outP) /
      1_000_000;
    const isCny = (profile.priceCurrency ?? "USD").toUpperCase() === "CNY";
    return isCny ? raw / (config.cnyRate || 7.25) : raw;
  }
  const custom = config.customPricing[metrics.model];
  if (custom) {
    const uncached = Math.max(0, metrics.promptTokens - metrics.cachedTokens);
    return (
      (uncached * custom.inputPerM +
        metrics.cachedTokens * custom.cachedPerM +
        metrics.completionTokens * custom.outputPerM) /
      1_000_000
    );
  }
  return typeof metrics.estimatedCostUsd === "number" ? metrics.estimatedCostUsd : null;
}

export function formatTurnCost(usd: number | null, config: TheaterTypographyConfig): string {
  if (usd === null || !Number.isFinite(usd)) return "—";
  if (config.currencyUnit === "USD") {
    return usd < 0.0001 ? "<$0.0001" : `$${usd.toFixed(usd < 0.01 ? 4 : 3)}`;
  }
  const cny = usd * (config.cnyRate || 7.25);
  return cny < 0.0001 ? "<¥0.0001" : `¥${cny.toFixed(cny < 0.01 ? 4 : 3)}`;
}

export function formatCompactTokens(n: number): string {
  if (n >= 10_000) return `${(n / 1000).toFixed(1)}k`;
  if (n >= 1_000) return `${(n / 1000).toFixed(2)}k`;
  return String(n);
}

export function saveTheaterTypographyConfig(config: TheaterTypographyConfig): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(config));
    window.dispatchEvent(new CustomEvent(SYNC_EVENT, { detail: config }));
  } catch {
    // Ignore storage quota errors in restricted WebViews
  }
}

export function subscribeTheaterTypography(
  listener: (config: TheaterTypographyConfig) => void,
): () => void {
  if (typeof window === "undefined") return () => {};
  const onCustom = (e: Event) => {
    const detail = (e as CustomEvent<TheaterTypographyConfig>).detail;
    listener(detail ?? loadTheaterTypographyConfig());
  };
  const onStorage = (e: StorageEvent) => {
    if (e.key === STORAGE_KEY) {
      listener(loadTheaterTypographyConfig());
    }
  };
  window.addEventListener(SYNC_EVENT, onCustom);
  window.addEventListener("storage", onStorage);
  return () => {
    window.removeEventListener(SYNC_EVENT, onCustom);
    window.removeEventListener("storage", onStorage);
  };
}
