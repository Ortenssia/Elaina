import type {
  CardAccentPalette,
  TheaterStageSurfaceTheme,
} from "../../Sandbox/themeTokens";
import {
  adaptHexColorForStageSurface,
  rebalancePaletteForSurface,
} from "./cardAccentExtractor";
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
  /** Optional explicit CSS font-weight override (e.g., 500 for real WenKai Medium dialogue). */
  fontWeight?: number;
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

export interface TheaterQuickPromptItem {
  id: string;
  label: string;
  /** "ooc" arms the single-turn director guide; "send" sends or prefills directly */
  kind: "ooc" | "send";
  text: string;
}

export const DEFAULT_THEATER_QUICK_PROMPTS: TheaterQuickPromptItem[] = [
  { id: "qp_time", label: "推进时间", kind: "ooc", text: "自然推进至下一时间段，交代环境光影与氛围过渡。" },
  { id: "qp_detail", label: "细腻描写", kind: "ooc", text: "放慢节奏，侧重神态、微动作、触感与环境细节的细腻刻画。" },
  { id: "qp_inner", label: "心理活动", kind: "ooc", text: "多着墨于角色的内心权衡、情绪波动与潜台词。" },
  { id: "qp_scene", label: "切换场景", kind: "ooc", text: "顺势将剧情自然转场到下一个相关地点并引入新互动。" },
  { id: "qp_observe", label: "沉默观察", kind: "send", text: "（我没有立刻开口，只是安静地注视着她的神情与周围的动静。）" },
];

export interface TheaterTypographyConfig {
  presetId: string;
  baseFontSize: number;
  lineHeight: number;
  /** Infer unquoted spoken lines as dialogue in paragraphs mixing `（动作）`/`*动作*` with bare speech */
  inferActionDialogue: boolean;
  worldbookGlossEnabled: boolean;
  worldbookGlossColor: string;
  /** Optional static system-prefix hint asking external presets to wrap items/terms in `『』` and scenes in `【】` */
  injectTypographyGuide: boolean;
  /** Tactile interaction foley sound-pack profile (`study` / `minimal` / `silent` or custom pack ID) */
  foleyProfile: string;
  /** Master interaction foley volume (`0.0..=1.0`) */
  foleyVolume: number;
  showModelLogo: boolean;
  showMetricsFooter: boolean;
  showLeftStatusPanel: boolean;
  statusDisplayPlacement: TheaterStatusDisplayPlacement;
  statusExtractMode: TheaterStatusExtractMode;
  showThinkingPanel: boolean;
  /** Render card-provided markdownOnly HTML/CSS/JS widgets inside a strict sandboxed iframe */
  enableCardHtmlWidgets: boolean;
  /** Allow bare mouse-wheel edge overscroll to flip pages (Alt+Wheel always works) */
  wheelPageFlip: boolean;
  currencyUnit: "CNY" | "USD";
  cnyRate: number;
  customPricing: Record<string, TheaterCustomModelPrice>;
  quickPrompts: TheaterQuickPromptItem[];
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
    baseFontSize: 16.5,
    lineHeight: 1.88,
    inferActionDialogue: true,
    worldbookGlossEnabled: true,
    worldbookGlossColor: base.worldbookGlossColor,
    injectTypographyGuide: false,
    foleyProfile: "study",
    foleyVolume: 0.65,
    showModelLogo: true,
    showMetricsFooter: true,
    showLeftStatusPanel: true,
    statusDisplayPlacement: "smart",
    statusExtractMode: "auto",
    showThinkingPanel: true,
    enableCardHtmlWidgets: true,
    wheelPageFlip: false,
    currencyUnit: "CNY",
    cnyRate: 7.25,
    customPricing: {},
    quickPrompts: DEFAULT_THEATER_QUICK_PROMPTS.map((q) => ({ ...q })),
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
      injectTypographyGuide:
        typeof parsed.injectTypographyGuide === "boolean"
          ? parsed.injectTypographyGuide
          : fallback.injectTypographyGuide,
      foleyProfile:
        typeof parsed.foleyProfile === "string" && parsed.foleyProfile.trim()
          ? parsed.foleyProfile.trim()
          : fallback.foleyProfile,
      foleyVolume:
        typeof parsed.foleyVolume === "number" && Number.isFinite(parsed.foleyVolume)
          ? Math.max(0, Math.min(1, parsed.foleyVolume))
          : fallback.foleyVolume,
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
      enableCardHtmlWidgets:
        typeof parsed.enableCardHtmlWidgets === "boolean"
          ? parsed.enableCardHtmlWidgets
          : fallback.enableCardHtmlWidgets,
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
      quickPrompts:
        Array.isArray(parsed.quickPrompts) && parsed.quickPrompts.length > 0
          ? parsed.quickPrompts.filter(
              (item): item is TheaterQuickPromptItem =>
                Boolean(
                  item &&
                    typeof item.id === "string" &&
                    typeof item.label === "string" &&
                    typeof item.text === "string" &&
                    (item.kind === "ooc" || item.kind === "send"),
                ),
            )
          : fallback.quickPrompts,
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

/**
 * Resolves stage-adapted semantic typography for `TavernCompatRenderer` and `TheaterCanvasStreamView`.
 * Guarantees character dialogue (`“...”` / `「...」`) remains unmistakably distinct from narration
 * across `parchment`, `vellum`, `nocturne`, and dark/light `adaptive` surfaces:
 * 1. Explicit card-authored prose quote color (`.mes_text q` / `--SmartThemeQuoteColor`)
 * 2. Chromatic card accent (in `adaptive` mode)
 * 3. User's chosen `藏书阁` dialogue palette hue adapted for surface contrast
 * 4. High-contrast warm rose-amber fallback (never neutral white-on-gray)
 */
export function resolveEffectiveTavernTypography(params: {
  typography: TheaterTypographyConfig;
  stageTheme: TheaterStageSurfaceTheme;
  cardAccent?: CardAccentPalette | null;
}): TheaterTypographyConfig {
  const { typography, stageTheme, cardAccent } = params;
  const isModernSurface = stageTheme !== "parchment";
  if (!isModernSurface) {
    return {
      ...typography,
      roles: {
        ...typography.roles,
        dialogue: { ...typography.roles.dialogue, fontWeight: 500 },
      },
    };
  }

  const isDarkStage =
    stageTheme === "nocturne" ||
    (stageTheme === "adaptive" && Boolean(cardAccent?.isDarkCard));
  const balancedAccent =
    cardAccent && cardAccent.isDarkCard !== isDarkStage
      ? rebalancePaletteForSurface(cardAccent, isDarkStage)
      : cardAccent;

  const narrationColor = isDarkStage ? "#E5E7EB" : "#1F2328";

  const dialogueColor =
    adaptHexColorForStageSurface(balancedAccent?.dialogueHex, isDarkStage, {
      minSaturation: 0.18,
      targetLightness: isDarkStage ? [0.70, 0.80] : [0.30, 0.44],
    }) ??
    (stageTheme === "adaptive"
      ? adaptHexColorForStageSurface(balancedAccent?.accentHex, isDarkStage, {
          minSaturation: 0.22,
          targetLightness: isDarkStage ? [0.72, 0.82] : [0.28, 0.40],
        })
      : null) ??
    adaptHexColorForStageSurface(typography.roles.dialogue.color, isDarkStage, {
      minSaturation: 0.14,
      targetLightness: isDarkStage ? [0.72, 0.82] : [0.28, 0.40],
    }) ??
    (isDarkStage ? "#F2A8B0" : "#7A2834");

  const actionColor =
    adaptHexColorForStageSurface(balancedAccent?.actionHex, isDarkStage, {
      minSaturation: 0.10,
      targetLightness: isDarkStage ? [0.76, 0.84] : [0.38, 0.50],
    }) ?? (isDarkStage ? "#A5ADBA" : "#6B7280");

  const subtleAccentInk =
    adaptHexColorForStageSurface(
      balancedAccent?.accentHex ?? balancedAccent?.accentInkHex,
      isDarkStage,
      {
        minSaturation: 0.16,
        targetLightness: isDarkStage ? [0.74, 0.84] : [0.28, 0.40],
      },
    ) ?? (isDarkStage ? "#D8B986" : "#374151");

  return {
    ...typography,
    worldbookGlossColor: subtleAccentInk,
    roles: {
      ...typography.roles,
      narration: { ...typography.roles.narration, color: narrationColor },
      dialogue: {
        ...typography.roles.dialogue,
        color: dialogueColor,
        bold: true,
        fontWeight: 500,
        fontScale: Math.max(1.01, typography.roles.dialogue.fontScale ?? 1.02),
      },
      action: { ...typography.roles.action, color: actionColor, italic: true },
      term: { ...typography.roles.term, color: subtleAccentInk, subtleBg: false },
      location: { ...typography.roles.location, color: subtleAccentInk, subtleBg: false },
      bookTitle: { ...typography.roles.bookTitle, color: isDarkStage ? "#D1D5DB" : "#374151" },
    },
  };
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
