import { useEffect, useState } from "react";
import {
  inferUniversalStatusTheme,
  type TheaterCharacterCard,
  type TheaterInlineIllustration,
} from "../../../Service/theaterApi";

export type TheaterIllustrationLayoutMode = "illustrated_novel" | "classic" | "text_only";

export type TheaterIllustrationFrameStyle =
  | "auto"
  | "polaroid"
  | "editorial"
  | "parchment"
  | "ink"
  | "dossier"
  | "holo"
  | "minimal";

export type TheaterConcreteIllustrationFrameStyle = Exclude<
  TheaterIllustrationFrameStyle,
  "auto"
>;

export type TheaterIllustrationLayoutOverride =
  | "float-left"
  | "float-right"
  | "banner"
  | "spread";

export type TheaterResolvedIllustrationLayout =
  | TheaterIllustrationLayoutOverride
  | "hidden";

export const ILLUSTRATION_LAYOUT_MODE_OPTIONS: ReadonlyArray<{
  value: TheaterIllustrationLayoutMode;
  label: string;
  hint: string;
}> = [
  {
    value: "illustrated_novel",
    label: "插画环绕",
    hint: "竖图左右交替环绕正文，宽图自动横幅排布",
  },
  {
    value: "classic",
    label: "经典居中",
    hint: "全部插画以居中横幅卡片独立成行",
  },
  {
    value: "text_only",
    label: "纯文字阅读",
    hint: "暂时隐藏正文内嵌插画，不改动存档数据",
  },
];

export const ILLUSTRATION_FRAME_STYLE_OPTIONS: ReadonlyArray<{
  value: TheaterIllustrationFrameStyle;
  label: string;
  hint: string;
}> = [
  { value: "auto", label: "自动随题材", hint: "按当前角色卡题材自动匹配画框" },
  { value: "polaroid", label: "拍立得", hint: "校园日常 · 暖白留边、胶带与微倾质感" },
  { value: "editorial", label: "杂志画册", hint: "现代都市 · 干净摄影画幅与克制图注" },
  { value: "parchment", label: "羊皮典籍", hint: "西幻奇幻 · 羊皮纸衬底与细黄铜双框" },
  { value: "ink", label: "宣纸水墨", hint: "古风仙侠 · 宣纸晕染、细墨线与朱砂小印" },
  { value: "dossier", label: "卷宗档案", hint: "推理悬疑 · 档案纸卡、编号章与注记栏" },
  { value: "holo", label: "全息终端", hint: "科幻赛博 · 青灰角标细框与轻遥测标" },
  { value: "minimal", label: "极简无框", hint: "克制圆角画幅，悬停轻显图注" },
];

export const ILLUSTRATION_LAYOUT_OVERRIDE_OPTIONS: ReadonlyArray<{
  value: TheaterIllustrationLayoutOverride;
  label: string;
}> = [
  { value: "float-left", label: "左浮" },
  { value: "float-right", label: "右浮" },
  { value: "banner", label: "横幅" },
  { value: "spread", label: "跨栏" },
];

const CAMPUS_POLAROID_KEYWORDS = [
  "校园",
  "学园",
  "高校",
  "高中",
  "大学",
  "青春",
  "日常",
  "社团",
  "恋爱",
  "甜宠",
  "夏令营",
  "海边",
  "学姐",
  "学妹",
  "同学",
  "教室",
  "校服",
  "campus",
  "school",
  "high school",
  "slice of life",
  "academy",
  "romance",
];

const MYSTERY_DOSSIER_KEYWORDS = [
  "推理",
  "悬疑",
  "侦探",
  "案件",
  "档案",
  "调查",
  "怪谈",
  "克苏鲁",
  "密室",
  "警局",
  "刑侦",
  "犯罪",
  "审讯",
  "特工",
  "谍战",
  "诡异",
  "mystery",
  "detective",
  "noir",
  "thriller",
  "casefile",
  "investigation",
  "cthulhu",
  "coc",
];

const SCIFI_HOLO_KEYWORDS = [
  "科幻",
  "赛博",
  "赛博朋克",
  "机甲",
  "星际",
  "太空",
  "宇宙",
  "未来",
  "义体",
  "量子",
  "飞船",
  "人工智能",
  "仿生人",
  "殖民地",
  "空间站",
  "cyberpunk",
  "sci-fi",
  "scifi",
  "mecha",
  "space",
  "futuristic",
  "starship",
  "android",
];

const OVERRIDES_STORAGE_KEY = "elaina.theater.illusLayoutOverrides.v1";
const OVERRIDES_SYNC_EVENT = "elaina:theater-illus-layout-overrides-changed";
const OVERRIDES_MAX_ENTRIES = 200;

function isValidLayoutOverride(raw: unknown): raw is TheaterIllustrationLayoutOverride {
  return (
    raw === "float-left" ||
    raw === "float-right" ||
    raw === "banner" ||
    raw === "spread"
  );
}

export function isValidIllustrationLayoutMode(
  raw: unknown,
): raw is TheaterIllustrationLayoutMode {
  return raw === "illustrated_novel" || raw === "classic" || raw === "text_only";
}

export function isValidIllustrationFrameStyle(
  raw: unknown,
): raw is TheaterIllustrationFrameStyle {
  return (
    raw === "auto" ||
    raw === "polaroid" ||
    raw === "editorial" ||
    raw === "parchment" ||
    raw === "ink" ||
    raw === "dossier" ||
    raw === "holo" ||
    raw === "minimal"
  );
}

/**
 * Resolves the concrete tactile frame style from user preference + active card genre metadata.
 */
export function resolveIllustrationFrameStyle(
  pref: TheaterIllustrationFrameStyle | undefined,
  card?: TheaterCharacterCard | null,
  isDarkSurface = false,
): TheaterConcreteIllustrationFrameStyle {
  void isDarkSurface;
  if (pref && pref !== "auto" && isValidIllustrationFrameStyle(pref)) {
    return pref;
  }
  if (!card) {
    return "parchment";
  }

  const nameLc = (card.name ?? "").toLowerCase();
  const tagsLc = Array.isArray(card.tags) ? card.tags.map((t) => t.toLowerCase()) : [];
  const bodyLc = `${card.description ?? ""} ${card.scenario ?? ""}`
    .slice(0, 2400)
    .toLowerCase();

  const score = (keywords: readonly string[]): number => {
    let pts = 0;
    for (const kw of keywords) {
      if (nameLc.includes(kw)) pts += 2;
      for (const tag of tagsLc) {
        if (tag.includes(kw)) pts += 3;
      }
      if (bodyLc.includes(kw)) pts += 1;
    }
    return pts;
  };

  const holoScore = score(SCIFI_HOLO_KEYWORDS);
  const dossierScore = score(MYSTERY_DOSSIER_KEYWORDS);
  const campusScore = score(CAMPUS_POLAROID_KEYWORDS);

  const universalTheme = inferUniversalStatusTheme(card);
  if (universalTheme === "xianxia" && holoScore < 3 && dossierScore < 3) {
    return "ink";
  }
  if (universalTheme === "fantasy" && holoScore < 3 && dossierScore < 3) {
    return "parchment";
  }

  const maxGenre = Math.max(holoScore, dossierScore, campusScore);
  if (maxGenre >= 2) {
    if (holoScore === maxGenre) return "holo";
    if (dossierScore === maxGenre) return "dossier";
    if (campusScore === maxGenre) return "polaroid";
  }

  return "editorial";
}

/**
 * Parses an illustration size string (`"832x1216"`, `"1536×1024"`, `"16:9"`) into a CSS
 * `aspect-ratio` string and wide-banner classification (`w / h >= 1.45`).
 */
export function parseIllustrationAspectRatio(size?: string | null): {
  ratio: string;
  isWide: boolean;
} {
  if (!size || typeof size !== "string") {
    return { ratio: "4 / 3", isWide: false };
  }
  const m = size.trim().match(/(\d+(?:\.\d+)?)\s*[xX×:*]\s*(\d+(?:\.\d+)?)/);
  if (!m) {
    return { ratio: "4 / 3", isWide: false };
  }
  const w = Number.parseFloat(m[1]);
  const h = Number.parseFloat(m[2]);
  if (!Number.isFinite(w) || !Number.isFinite(h) || w <= 0 || h <= 0) {
    return { ratio: "4 / 3", isWide: false };
  }
  const aspect = w / h;
  const clampedW = Math.round(w);
  const clampedH = Math.round(h);
  return {
    ratio: `${Math.max(1, clampedW)} / ${Math.max(1, clampedH)}`,
    isWide: aspect >= 1.45,
  };
}

export function loadIllustrationLayoutOverrides(): Record<
  string,
  TheaterIllustrationLayoutOverride
> {
  if (typeof window === "undefined") return {};
  try {
    const raw = window.localStorage.getItem(OVERRIDES_STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return {};
    const out: Record<string, TheaterIllustrationLayoutOverride> = {};
    for (const [k, v] of Object.entries(parsed)) {
      if (k && isValidLayoutOverride(v)) {
        out[k] = v;
      }
    }
    return out;
  } catch {
    return {};
  }
}

export function setIllustrationLayoutOverride(
  illustrationId: string,
  nextLayout: TheaterIllustrationLayoutOverride | null,
): Record<string, TheaterIllustrationLayoutOverride> {
  const current = loadIllustrationLayoutOverrides();
  if (!illustrationId) return current;
  delete current[illustrationId];
  if (nextLayout && isValidLayoutOverride(nextLayout)) {
    current[illustrationId] = nextLayout;
  }
  const keys = Object.keys(current);
  if (keys.length > OVERRIDES_MAX_ENTRIES) {
    const excess = keys.length - OVERRIDES_MAX_ENTRIES;
    for (let i = 0; i < excess; i += 1) {
      delete current[keys[i]];
    }
  }
  if (typeof window !== "undefined") {
    try {
      window.localStorage.setItem(OVERRIDES_STORAGE_KEY, JSON.stringify(current));
    } catch {
      // ignore storage quota errors
    }
    window.dispatchEvent(new CustomEvent(OVERRIDES_SYNC_EVENT, { detail: current }));
  }
  return current;
}

export function useIllustrationLayoutOverrides(): Record<
  string,
  TheaterIllustrationLayoutOverride
> {
  const [overrides, setOverrides] = useState<
    Record<string, TheaterIllustrationLayoutOverride>
  >(() => loadIllustrationLayoutOverrides());

  useEffect(() => {
    if (typeof window === "undefined") return;
    const onSync = () => {
      setOverrides(loadIllustrationLayoutOverrides());
    };
    window.addEventListener(OVERRIDES_SYNC_EVENT, onSync);
    window.addEventListener("storage", onSync);
    return () => {
      window.removeEventListener(OVERRIDES_SYNC_EVENT, onSync);
      window.removeEventListener("storage", onSync);
    };
  }, []);

  return overrides;
}

/**
 * Resolves the effective layout variant for a given illustration item.
 */
export function resolveIllustrationLayout(
  item: Pick<TheaterInlineIllustration, "id" | "size" | "status" | "imagePath">,
  index: number,
  mode: TheaterIllustrationLayoutMode | undefined,
  override?: TheaterIllustrationLayoutOverride | null,
): TheaterResolvedIllustrationLayout {
  const effectiveMode = isValidIllustrationLayoutMode(mode) ? mode : "illustrated_novel";
  if (effectiveMode === "text_only") {
    return "hidden";
  }
  // Pending/planning/error cards render as full-width status banners so controls remain legible.
  if (!item.imagePath || item.status !== "ready") {
    return "banner";
  }
  if (effectiveMode === "classic") {
    return "banner";
  }
  if (override && isValidLayoutOverride(override)) {
    return override;
  }
  const { isWide } = parseIllustrationAspectRatio(item.size);
  if (isWide) {
    return "banner";
  }
  return index % 2 === 0 ? "float-left" : "float-right";
}
