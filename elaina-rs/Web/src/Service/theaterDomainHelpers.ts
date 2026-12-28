/**
 * Pure Theater domain helpers, constants, and IPC turn/blob hydration utilities.
 * Re-exported via `Service/theaterApi.ts` for backwards-compatible imports.
 */

import { isMvuVariableUpdateDebugScript } from "../UI/Theater/renderers/theaterDisplayRegex";
import type {
  TheaterCameraCue,
  TheaterWeatherKind,
  TheaterLorebookPosition,
  TheaterRenderMode,
  TheaterResolvedRenderPipeline,
  TheaterRegexScript,
  TheaterPresetPromptCapabilities,
  TheaterPreset,
  TheaterWorldbook,
  TheaterLedgerQuantityState,
  TheaterCharacterCard,
  TheaterTurn,
  TheaterStoryNode,
  TheaterBranchPersonaState,
  TheaterUniversalResolvedTheme,
  TheaterUniversalWorldState,
  TheaterSession,
  TheaterModelProfile,
} from "./theaterTypes";
export const THEATER_LOREBOOK_POSITION_OPTIONS: Array<{
  value: TheaterLorebookPosition;
  label: string;
}> = [
  { value: "before_char", label: "角色设定前" },
  { value: "after_char", label: "角色设定后" },
  { value: "an_top", label: "作者注释前" },
  { value: "an_bottom", label: "作者注释后" },
  { value: "em_top", label: "示例对话前" },
  { value: "em_bottom", label: "示例对话后" },
  { value: "at_depth", label: "对话深度 @D" },
  { value: "outlet", label: "Outlet 命名出口" },
];

export const THEATER_LOREBOOK_POSITION_LABELS: Record<TheaterLorebookPosition, string> = {
  before_char: "角色设定前",
  after_char: "角色设定后",
  an_top: "作者注释前",
  an_bottom: "作者注释后",
  em_top: "示例对话前",
  em_bottom: "示例对话后",
  at_depth: "对话深度 @D",
  outlet: "Outlet 命名出口",
};

export const THEATER_LOREBOOK_POSITION_SHORT_LABELS: Record<TheaterLorebookPosition, string> = {
  before_char: "角色前",
  after_char: "角色后",
  an_top: "注前",
  an_bottom: "注后",
  em_top: "例前",
  em_bottom: "例后",
  at_depth: "深度 @D",
  outlet: "Outlet",
};

export function isSPresetRequestActive(preset: TheaterPreset | null | undefined): boolean {
  if (!preset || preset.spresetEnabled === false || !preset.spreset) return false;
  const sp = preset.spreset;
  return (
    (sp.finalRequestProcessing?.enabled && Boolean(sp.finalRequestProcessing.script?.trim())) ||
    Boolean(sp.chatSquash?.enabled) ||
    Object.values(sp.toolBindings ?? {}).some((t) => t.enabled)
  );
}

export function isSPresetOutputActive(preset: TheaterPreset | null | undefined): boolean {
  if (!preset || preset.spresetEnabled === false || !preset.spreset) return false;
  const op = preset.spreset.outputPreprocessing;
  if (!op?.enabled) return false;
  return (
    Boolean(op.script?.trim()) ||
    Boolean(op.consumeToolCalls && op.toolCallFormatter?.enabled && op.toolCallFormatter.script?.trim())
  );
}

export function resolveEffectivePresetCapabilities(
  preset: Pick<TheaterPreset, "builtin" | "capabilities"> | null | undefined,
): TheaterPresetPromptCapabilities {
  if (preset?.capabilities) {
    return { ...preset.capabilities };
  }
  const builtin = Boolean(preset?.builtin);
  return {
    injectStageProtocol: builtin,
    wrapMarkerHeaders: builtin,
    preferRawHistory: !builtin,
    sinkDynamicLoreToTail: builtin,
  };
}

export const WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD = 16;
export const WORLD_LAWS_MAX_PER_CARD = 12;

export function formatTheaterLedgerAmount(
  amount: number,
  unit: string,
  scale = 0,
): string {
  const safeScale = Number.isFinite(scale) && scale > 0 ? Math.min(6, Math.trunc(scale)) : 0;
  const numeric = safeScale > 0 ? amount / 10 ** safeScale : amount;
  const formatted = numeric.toLocaleString("en-US", {
    minimumFractionDigits: safeScale > 0 ? safeScale : 0,
    maximumFractionDigits: safeScale,
  });
  const trimmedUnit = unit.trim();
  return trimmedUnit ? `${formatted} ${trimmedUnit}` : formatted;
}

export function formatTheaterLedgerQuantity(
  quantity: TheaterLedgerQuantityState | null | undefined,
  unit: string,
  fallbackScale = 0,
): string {
  if (!quantity || quantity.kind !== "known") {
    return "未知";
  }
  const scale = typeof quantity.scale === "number" ? quantity.scale : fallbackScale;
  return formatTheaterLedgerAmount(quantity.amount, unit, scale);
}

export function resolveActiveBranchPersonaState(
  session: TheaterSession | null | undefined,
  targetNodeId?: string | null,
): TheaterBranchPersonaState | null {
  if (!session?.branchPersonaDossiers) return null;
  const dossiers = session.branchPersonaDossiers;
  const nodes = session.storyNodes ?? [];
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const visited = new Set<string>();
  const ancestorIds = new Set<string>();
  let curId: string | null | undefined = targetNodeId ?? session.activeLeafId;
  let hit: TheaterBranchPersonaState | null = null;
  while (curId && !visited.has(curId)) {
    visited.add(curId);
    ancestorIds.add(curId);
    if (!hit && dossiers[curId]) {
      hit = dossiers[curId];
    }
    curId = byId.get(curId)?.parentId;
  }
  const resolved = hit ?? dossiers["__root__"] ?? dossiers["root"] ?? null;
  if (!resolved) return null;
  if (targetNodeId !== undefined && targetNodeId !== null) {
    return {
      ...resolved,
      entries: (resolved.entries ?? []).filter(
        (entry) =>
          entry.enabled &&
          (!entry.sourceNodeId || ancestorIds.has(entry.sourceNodeId)),
      ),
    };
  }
  return resolved;
}

export function resolveActiveBranchUniversalState(
  session: TheaterSession | null | undefined,
  targetNodeId?: string | null,
): TheaterUniversalWorldState | null {
  if (!session?.branchUniversalStates) return null;
  const states = session.branchUniversalStates;
  const nodes = session.storyNodes ?? [];
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const visited = new Set<string>();
  let curId: string | null | undefined = targetNodeId ?? session.activeLeafId;
  while (curId && !visited.has(curId)) {
    visited.add(curId);
    const hit = states[curId];
    if (hit) return hit;
    curId = byId.get(curId)?.parentId;
  }
  return states["__root__"] ?? states["root"] ?? null;
}

// Canonical keyword lists & scoring weights mirroring Rust
// `crates/core/src/domain/stage/universal_state.rs::infer_universal_theme`
// and `crates/core/src/runtime/theater/universal_state.rs::resolve_card_theme`.
const UNIVERSAL_THEME_XIANXIA_KEYWORDS = [
  "修仙",
  "仙侠",
  "武侠",
  "古风",
  "古代",
  "宗门",
  "灵气",
  "灵力",
  "筑基",
  "金丹",
  "元婴",
  "化神",
  "渡劫",
  "飞升",
  "丹药",
  "灵石",
  "法宝",
  "剑修",
  "道友",
  "仙子",
  "师尊",
  "师兄",
  "师姐",
  "魔尊",
  "江湖",
  "门派",
  "朝堂",
  "宫廷",
  "皇宫",
  "王府",
  "陛下",
  "娘娘",
  "客栈",
  "书院",
  "仙途",
  "仙门",
  "道侣",
  "xianxia",
  "wuxia",
  "cultivation",
];

const UNIVERSAL_THEME_FANTASY_KEYWORDS = [
  "西幻",
  "奇幻",
  "魔法",
  "魔力",
  "魔导",
  "精灵",
  "矮人",
  "魔王",
  "勇者",
  "骑士",
  "圣殿",
  "教会",
  "圣女",
  "龙族",
  "龙裔",
  "巨龙",
  "地下城",
  "迷宫",
  "冒险者",
  "公会",
  "炼金",
  "巫师",
  "魔女",
  "法师",
  "吟游诗人",
  "剑与魔法",
  "异世界",
  "王国",
  "帝国",
  "公爵",
  "伯爵",
  "魔物",
  "魔兽",
  "法杖",
  "魔药",
  "fantasy",
  "magic",
  "mage",
  "wizard",
  "witch",
  "elf",
  "dragon",
  "dungeon",
  "guild",
  "knight",
  "isekai",
];

const UNIVERSAL_THEME_MODERN_KEYWORDS = [
  "现代",
  "都市",
  "校园",
  "大学",
  "高中",
  "职场",
  "公司",
  "总裁",
  "手机",
  "微信",
  "地铁",
  "公寓",
  "咖啡厅",
  "咖啡馆",
  "医院",
  "警察",
  "侦探",
  "赛博",
  "科幻",
  "机甲",
  "星际",
  "娱乐圈",
  "偶像",
  "直播",
  "酒吧",
  "便利店",
  "写字楼",
  "日常",
  "modern",
  "urban",
  "campus",
  "office",
  "cyberpunk",
  "sci-fi",
  "contemporary",
  "slice of life",
];

export function inferUniversalStatusTheme(
  card?: TheaterCharacterCard | null,
  worldbooks?: TheaterWorldbook[] | null,
): TheaterUniversalResolvedTheme {
  const nameLc = (card?.name ?? "").toLowerCase();
  const tagsLc = Array.isArray(card?.tags) ? card.tags.map((t) => t.toLowerCase()) : [];
  const descLc = Array.from(card?.description ?? "").slice(0, 4000).join("").toLowerCase();

  const hints: string[] = [];
  for (const entry of (card?.lorebook ?? []).slice(0, 12)) {
    if (entry.name?.trim()) hints.push(entry.name);
  }
  for (const wb of (worldbooks ?? []).slice(0, 6)) {
    if (wb.name?.trim()) hints.push(wb.name);
    if (wb.description?.trim()) hints.push(wb.description);
    for (const entry of (wb.entries ?? []).slice(0, 8)) {
      if (entry.name?.trim()) hints.push(entry.name);
    }
  }
  const hintsLc = hints
    .slice(0, 24)
    .map((h) => Array.from(h).slice(0, 320).join(""))
    .join(" ")
    .toLowerCase();

  const scoreKeywords = (keywords: string[]): number => {
    let pts = 0;
    for (const kw of keywords) {
      if (nameLc.includes(kw)) pts += 2;
      for (const tag of tagsLc) {
        if (tag.includes(kw)) pts += 3;
      }
      if (descLc.includes(kw)) pts += 1;
      if (hintsLc.includes(kw)) pts += 1;
    }
    return pts;
  };

  const xianxiaScore = scoreKeywords(UNIVERSAL_THEME_XIANXIA_KEYWORDS);
  const fantasyScore = scoreKeywords(UNIVERSAL_THEME_FANTASY_KEYWORDS);
  const modernScore = scoreKeywords(UNIVERSAL_THEME_MODERN_KEYWORDS);

  if (xianxiaScore > fantasyScore && xianxiaScore > modernScore && xianxiaScore > 0) {
    return "xianxia";
  }
  if (fantasyScore > xianxiaScore && fantasyScore > modernScore && fantasyScore > 0) {
    return "fantasy";
  }
  if (xianxiaScore === fantasyScore && xianxiaScore > modernScore && xianxiaScore > 0) {
    return "xianxia";
  }
  return "modern";
}

export const MANAGED_COLAB_PROVIDER_ID = "__colab_comfy__";
export const MANAGED_COLAB_WORKFLOW_ID = "colab_anima_managed";

export function findMatchingModelProfile(
  profiles: TheaterModelProfile[] | undefined,
  provider?: string | null,
  model?: string | null,
): TheaterModelProfile | null {
  if (!profiles || profiles.length === 0) return null;
  const prov = (provider ?? "").trim().toLowerCase();
  const mod = (model ?? "").trim().toLowerCase();
  if (!mod) return null;
  if (prov) {
    const exact = profiles.find(
      (p) => p.provider.trim().toLowerCase() === prov && p.model.trim().toLowerCase() === mod,
    );
    if (exact) return exact;
  }
  return (
    profiles.find((p) => !p.provider.trim() && p.model.trim().toLowerCase() === mod) ?? null
  );
}

export function resolveCardExpressionSprite(
  card: Pick<TheaterCharacterCard, "avatarPath" | "expressionSprites"> | null | undefined,
  emotion?: string | null,
): string | null {
  if (!card) return null;
  const sprites = card.expressionSprites ?? {};
  const key = (emotion ?? "").trim().toLowerCase();
  if (key && sprites[key]) return sprites[key];
  const aliasMap: Record<string, string[]> = {
    gentle: ["gentle", "warm", "smile", "neutral", "normal"],
    happy: ["happy", "joy", "smile", "excited"],
    shy: ["shy", "embarrassed", "blush"],
    embarrassed: ["embarrassed", "shy", "blush"],
    blush: ["blush", "shy", "embarrassed"],
    sad: ["sad", "sorrow", "cry", "sigh"],
    sigh: ["sigh", "sad", "calm"],
    angry: ["angry", "annoyed", "mad"],
    surprised: ["surprised", "shock", "shocked"],
    teasing: ["teasing", "smug", "proud", "happy"],
    proud: ["proud", "smug", "happy"],
    smug: ["smug", "teasing", "proud"],
    calm: ["calm", "neutral", "normal", "gentle"],
  };
  for (const candidate of aliasMap[key] ?? []) {
    if (sprites[candidate]) return sprites[candidate];
  }
  return sprites.neutral ?? sprites.normal ?? sprites.calm ?? card.avatarPath ?? null;
}

export function inferTheaterWeather(
  lighting?: string | null,
  bgmMood?: string | null,
  sceneTag?: string | null,
): TheaterWeatherKind {
  const key = `${sceneTag ?? ""} ${lighting ?? ""} ${bgmMood ?? ""}`.toLowerCase();
  if (key.includes("snow") || key.includes("blizzard")) return "snow";
  if (key.includes("rain") || key.includes("storm")) return "rain";
  if (key.includes("fire") || key.includes("hearth") || key.includes("ember")) return "embers";
  if (key.includes("sakura") || key.includes("cherry") || key.includes("petal")) return "sakura";
  if (key.includes("library") || key.includes("dusk") || key.includes("morning")) return "dust";
  return "none";
}

export function mapTheaterEmotionToMascotMood(emotion?: string | null): string {
  switch ((emotion ?? "").trim().toLowerCase()) {
    case "happy":
      return "Happy";
    case "teasing":
      return "Teasing";
    case "surprised":
      return "Curious";
    case "shy":
      return "Embarrassed";
    case "sad":
      return "Sigh";
    case "angry":
      return "Angry";
    case "proud":
      return "Proud";
    case "smug":
      return "Smug";
    case "gentle":
    case "calm":
    default:
      return "Normal";
  }
}

export function mapTheaterCameraToStageCue(
  camera?: TheaterCameraCue | null,
): "center" | "focus_speaker" | "close_up" | "wide" | "shake" {
  switch (camera) {
    case "close_up":
      return "close_up";
    case "wide":
      return "wide";
    case "shake":
      return "shake";
    case "focus_speaker":
      return "focus_speaker";
    case "center":
    default:
      return "center";
  }
}

export const THEATER_PERSONA_CARD_NATIVE_ID = "__card_native__";

export function isTheaterNarratorSpeaker(speakerId?: string | null): boolean {
  const trimmed = (speakerId ?? "").trim().toLowerCase();
  return trimmed === "旁白" || trimmed === "narrator" || trimmed === "system";
}

function looksLikeStructuredInlineHtmlUi(text: string): boolean {
  if (!text || !text.includes("<")) return false;
  // Structured multi-cell HTML table UI (e.g. stat sheets, schedules, inventory grids).
  if (/<table\b[^>]*>[\s\S]*?<tr\b[^>]*>[\s\S]*?<t[dh]\b/i.test(text)) {
    return true;
  }
  // Container/block HTML elements carrying inline layout or card box-model CSS.
  const blockStyleRe =
    /<(?:div|section|article|aside|header|footer|nav|main|fieldset|table|details)\b[^>]*\bstyle\s*=\s*(?:"([^"]+)"|'([^']+)')/gi;
  let blockStyledCount = 0;
  let m: RegExpExecArray | null;
  while ((m = blockStyleRe.exec(text)) !== null) {
    const styleVal = (m[1] ?? m[2] ?? "").toLowerCase();
    if (!styleVal.trim()) continue;
    blockStyledCount += 1;
    // Explicit flex/grid/table layout on a container tag is a strong light-frontend signal.
    if (/\bdisplay\s*:\s*(?:inline-)?(?:flex|grid|table)\b/i.test(styleVal)) {
      return true;
    }
    // Box-model / visual card properties (require >= 2 distinct cues to avoid false-positiving a single margin/color div).
    const visualCueMatches = styleVal.match(
      /\b(?:background(?:-color|-image)?|linear-gradient|radial-gradient|border(?:-radius|-left|-right|-top|-bottom)?|padding|box-shadow|backdrop-filter|grid-template|flex-direction|justify-content|align-items|gap|max-width|min-width|width)\s*:/gi,
    );
    if (visualCueMatches && visualCueMatches.length >= 2) {
      return true;
    }
  }
  // Multi-element inline-styled block structure (e.g. nested styled cards / HUD strips).
  if (blockStyledCount >= 2) {
    return true;
  }
  // Styled block wrapping embedded media/interactive elements (`<img>`, `<svg>`, `<button>`).
  if (
    blockStyledCount >= 1 &&
    /<(?:img|svg|button|progress|meter)\b/i.test(text)
  ) {
    return true;
  }
  return false;
}

function looksLikeCardHtmlWidgetScript(script: TheaterRegexScript): boolean {
  if (!script.enabled || !script.markdownOnly || script.promptOnly) return false;
  if (isMvuVariableUpdateDebugScript(script)) return false;
  if (script.placement && script.placement.length > 0 && !script.placement.includes("ai_output")) {
    return false;
  }
  const rep = (script.replaceString ?? "").toLowerCase();
  if (!rep.trim()) return false;
  if (
    rep.includes("<!doctype") ||
    rep.includes("<html") ||
    rep.includes("<script") ||
    rep.includes("<style") ||
    rep.includes("<iframe") ||
    rep.includes("```html") ||
    rep.includes("```htm")
  ) {
    return true;
  }
  if (looksLikeStructuredInlineHtmlUi(script.replaceString ?? "")) {
    return true;
  }
  const combined = `${script.name ?? ""} ${script.findRegex ?? ""}`.toLowerCase();
  const isStatusPlaceholder =
    combined.includes("statusplaceholderimpl") ||
    combined.includes("状态栏") ||
    combined.includes("状态面板") ||
    combined.includes("statusbar") ||
    combined.includes("status_bar");
  return (
    isStatusPlaceholder &&
    (rep.includes("<div") || rep.includes("<table") || rep.includes("<svg"))
  );
}

function looksLikeRawEmbeddedHtmlFrontend(text: string | null | undefined): boolean {
  if (!text) return false;
  const lower = text.toLowerCase();
  if (
    lower.includes("<!doctype html") ||
    /<html[\s>]/i.test(text) ||
    /<script[\s>]/i.test(text) ||
    /<iframe[\s>]/i.test(text)
  ) {
    return true;
  }
  if (/<style[\s>][\s\S]*?<\/style>/i.test(text) && /<(?:div|section|table|main|article|form|button)\b/i.test(text)) {
    return true;
  }
  const fencedHtmlMatch = text.match(/```(?:html|htm)\s*\r?\n([\s\S]*?)```/i);
  if (fencedHtmlMatch) {
    const inner = fencedHtmlMatch[1].toLowerCase();
    if (
      inner.includes("<!doctype") ||
      inner.includes("<html") ||
      inner.includes("<style") ||
      inner.includes("<script") ||
      inner.includes("<div") ||
      inner.includes("<table")
    ) {
      return true;
    }
  }
  if (looksLikeStructuredInlineHtmlUi(text)) {
    return true;
  }
  return false;
}

/**
 * Deterministic `Auto` detector for card-authored HTML/CSS/JS frontends.
 * Plain-text cards, MVU-only cards, and presets with simple `<details>`/`<div>` prose badges
 * resolve to `false` (Grimoire), while light- and heavy-frontend cards resolve to `true`.
 */
export function detectCardHasTavernFrontend(params: {
  card?: Pick<
    TheaterCharacterCard,
    "firstMes" | "alternateGreetings" | "regexScripts" | "hasTavernFrontend"
  > | null;
  turnRawOutput?: string | null;
  turnDisplayText?: string | null;
}): boolean {
  if (params.card?.hasTavernFrontend) {
    return true;
  }
  const cardScripts = params.card?.regexScripts ?? [];
  if (cardScripts.some(looksLikeCardHtmlWidgetScript)) {
    return true;
  }
  if (
    looksLikeRawEmbeddedHtmlFrontend(params.turnRawOutput) ||
    looksLikeRawEmbeddedHtmlFrontend(params.turnDisplayText)
  ) {
    return true;
  }
  if (looksLikeRawEmbeddedHtmlFrontend(params.card?.firstMes)) {
    return true;
  }
  for (const alt of params.card?.alternateGreetings ?? []) {
    if (looksLikeRawEmbeddedHtmlFrontend(alt)) {
      return true;
    }
  }
  return false;
}

export function resolveTheaterRenderPipeline(params: {
  preferredMode?: TheaterRenderMode | null;
  card?: Pick<TheaterCharacterCard, "firstMes" | "alternateGreetings" | "regexScripts"> | null;
  turnRawOutput?: string | null;
  turnDisplayText?: string | null;
}): TheaterResolvedRenderPipeline {
  if (params.preferredMode === "grimoire") return "grimoire";
  if (params.preferredMode === "tavern_compat") return "tavern_compat";
  return detectCardHasTavernFrontend(params) ? "tavern_compat" : "grimoire";
}

export interface TheaterIndexTts25SampleRefAudio {
  label: string;
  path: string;
}

export interface TheaterIndexTts25EmotionPreset {
  id: string;
  label: string;
  emoAlpha: number;
  emoVector: number[];
}

export interface TheaterIndexTts25Metadata {
  providerId: string;
  ready: boolean;
  bundleDir?: string | null;
  defaultRefAudioPath?: string | null;
  sampleRefAudios: TheaterIndexTts25SampleRefAudio[];
  emotionLabels: string[];
  emotionPresets: TheaterIndexTts25EmotionPreset[];
}

export const DEFAULT_INDEXTTS25_EMOTION_LABELS: string[] = [
  "开心",
  "愤怒",
  "悲伤",
  "恐惧",
  "厌恶",
  "低落",
  "惊喜",
  "平静",
];

export const DEFAULT_INDEXTTS25_EMOTION_PRESETS: TheaterIndexTts25EmotionPreset[] = [
  { id: "neutral", label: "自然原声", emoAlpha: 0.0, emoVector: [0, 0, 0, 0, 0, 0, 0, 0] },
  { id: "gentle", label: "温柔轻语", emoAlpha: 0.65, emoVector: [0.15, 0, 0, 0, 0, 0.1, 0, 0.65] },
  { id: "teasing", label: "俏皮挑逗", emoAlpha: 0.7, emoVector: [0.55, 0, 0, 0, 0, 0, 0.25, 0] },
  { id: "shy_flustered", label: "羞怯微颤", emoAlpha: 0.7, emoVector: [0.15, 0, 0, 0.25, 0, 0, 0.45, 0] },
  { id: "melancholy", label: "低落委屈", emoAlpha: 0.7, emoVector: [0, 0, 0.45, 0, 0, 0.5, 0, 0] },
  { id: "intense", label: "冷厉压迫", emoAlpha: 0.7, emoVector: [0, 0.65, 0, 0, 0.2, 0, 0, 0] },
];

/**
 * Reconstruct the active linear `TheaterTurn[]` timeline from `storyNodes` + `activeLeafId`,
 * matching Rust `TheaterSession::path_node_refs` + `TheaterSession::turns_for_node_refs` verbatim:
 * - Linear `Map<string, TheaterStoryNode>` with first-match duplicate-ID semantics.
 * - Walks `activeLeafId -> parentId` with a `Set<string>` cycle guard, then reverses to root->leaf order.
 * - Emits a `user` turn whenever `node.userInput != null` or `node.userAttachments` is non-empty.
 * - Emits the `stage` turn with `id: node.id`, `statData: node.statData ?? node.stageTurn.statData ?? null`,
 *   and inherits `node.extra` onto `stage.extra` when `stage.extra` is empty and `node.userInput == null`.
 */
export function deriveTurnsFromStoryNodes(
  storyNodes: TheaterStoryNode[],
  activeLeafId?: string | null,
): TheaterTurn[] {
  if (!activeLeafId || !Array.isArray(storyNodes) || storyNodes.length === 0) {
    return [];
  }

  const byId = new Map<string, TheaterStoryNode>();
  for (const node of storyNodes) {
    if (!byId.has(node.id)) {
      byId.set(node.id, node);
    }
  }

  const visited = new Set<string>();
  const revPath: TheaterStoryNode[] = [];
  let cursor: string | null | undefined = activeLeafId;
  while (cursor && !visited.has(cursor)) {
    const node = byId.get(cursor);
    if (!node) break;
    visited.add(cursor);
    revPath.push(node);
    cursor = node.parentId;
  }
  revPath.reverse();

  const out: TheaterTurn[] = [];
  for (const node of revPath) {
    const hasUserInput = node.userInput !== null && node.userInput !== undefined;
    const hasUserAttachments =
      Array.isArray(node.userAttachments) && node.userAttachments.length > 0;
    const nodeExtra =
      node.extra && typeof node.extra === "object" && Object.keys(node.extra).length > 0
        ? node.extra
        : undefined;

    if (hasUserInput || hasUserAttachments) {
      out.push({
        id: `user_${node.id}`,
        role: "user",
        userInput: node.userInput ?? null,
        userAttachments: hasUserAttachments ? [...(node.userAttachments ?? [])] : [],
        beats: [],
        suggestedActions: [],
        backgroundPath: node.stageTurn.backgroundPath ?? null,
        cgPath: null,
        cgPrompt: null,
        inlineIllustrations: [],
        thinkingText: null,
        metrics: null,
        rawOutput: null,
        statData: null,
        extra: nodeExtra ? { ...nodeExtra } : {},
        createdAt: node.createdAt,
      });
    }

    const stageHasExtra = Boolean(
      node.stageTurn.extra &&
        typeof node.stageTurn.extra === "object" &&
        Object.keys(node.stageTurn.extra).length > 0,
    );
    const stageExtra =
      !stageHasExtra && !hasUserInput && nodeExtra
        ? { ...nodeExtra }
        : node.stageTurn.extra;

    out.push({
      ...node.stageTurn,
      id: node.id,
      statData: node.statData ?? node.stageTurn.statData ?? null,
      ...(stageExtra !== undefined ? { extra: stageExtra } : {}),
    });
  }

  return out;
}

function cloneJsonValue<T>(value: T): T {
  if (value === null || typeof value !== "object") {
    return value;
  }
  if (Array.isArray(value)) {
    return value.map((item) => cloneJsonValue(item)) as unknown as T;
  }
  const src = value as Record<string, unknown>;
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(src)) {
    out[k] = cloneJsonValue(v);
  }
  return out as T;
}

function resolveIpcBlobRefs(
  value: unknown,
  blobs: Record<string, unknown>,
): unknown {
  if (value === null || typeof value !== "object" || Array.isArray(value)) {
    return value;
  }
  const obj = value as Record<string, unknown>;
  const keys = Object.keys(obj);
  if (
    keys.length === 1 &&
    keys[0] === "$elainaBlobRef" &&
    typeof obj.$elainaBlobRef === "string" &&
    Object.prototype.hasOwnProperty.call(blobs, obj.$elainaBlobRef)
  ) {
    return cloneJsonValue(blobs[obj.$elainaBlobRef]);
  }
  let changed = false;
  const out: Record<string, unknown> = {};
  for (const key of keys) {
    const child = obj[key];
    const resolved = resolveIpcBlobRefs(child, blobs);
    if (resolved !== child) {
      changed = true;
    }
    out[key] = resolved;
  }
  return changed ? out : obj;
}

function hydrateIpcDedupBlobs(session: TheaterSession): TheaterSession {
  const raw = session as TheaterSession & {
    ipcDedupBlobs?: Record<string, unknown>;
    chatMetadata?: Record<string, unknown>;
  };
  const blobs = raw.ipcDedupBlobs;
  if (!blobs || typeof blobs !== "object" || Array.isArray(blobs)) {
    return session;
  }
  const hasBlobs = Object.keys(blobs).length > 0;
  const { ipcDedupBlobs: _stripped, ...rest } = raw;
  if (!hasBlobs) {
    return rest as TheaterSession;
  }

  let nextChatMetadata = rest.chatMetadata;
  if (nextChatMetadata && typeof nextChatMetadata === "object") {
    nextChatMetadata = resolveIpcBlobRefs(nextChatMetadata, blobs) as Record<
      string,
      unknown
    >;
  }

  let nextStoryNodes = rest.storyNodes;
  if (Array.isArray(nextStoryNodes) && nextStoryNodes.length > 0) {
    let anyNodeChanged = false;
    const mapped = nextStoryNodes.map((node) => {
      const nodeAny = node as TheaterStoryNode & {
        chatMetadata?: Record<string, unknown> | null;
      };
      const resolvedCm =
        nodeAny.chatMetadata && typeof nodeAny.chatMetadata === "object"
          ? (resolveIpcBlobRefs(nodeAny.chatMetadata, blobs) as Record<
              string,
              unknown
            >)
          : nodeAny.chatMetadata;
      const resolvedExtra =
        nodeAny.extra && typeof nodeAny.extra === "object"
          ? (resolveIpcBlobRefs(nodeAny.extra, blobs) as Record<
              string,
              unknown
            >)
          : nodeAny.extra;
      if (
        resolvedCm !== nodeAny.chatMetadata ||
        resolvedExtra !== nodeAny.extra
      ) {
        anyNodeChanged = true;
        return {
          ...nodeAny,
          ...(resolvedCm !== undefined ? { chatMetadata: resolvedCm } : {}),
          ...(resolvedExtra !== undefined ? { extra: resolvedExtra } : {}),
        };
      }
      return node;
    });
    if (anyNodeChanged) {
      nextStoryNodes = mapped;
    }
  }

  return {
    ...rest,
    ...(nextChatMetadata !== undefined
      ? { chatMetadata: nextChatMetadata }
      : {}),
    ...(nextStoryNodes !== undefined ? { storyNodes: nextStoryNodes } : {}),
  } as TheaterSession;
}

/**
 * Ensures any `TheaterSession` returned from IPC has:
 * 1) Transport-level `ipcDedupBlobs` (`{ "$elainaBlobRef": "bN" }`) transparently restored
 *    across `chatMetadata`, `storyNodes[*].chatMetadata`, and `storyNodes[*].extra`.
 * 2) Derived `turns` populated from `storyNodes` whenever IPC omitted redundant `turns`
 *    (`turnsDerivedFromStoryNodes` or empty `turns`).
 */
export function hydrateDerivedSessionTurns(session: TheaterSession): TheaterSession {
  if (!session || typeof session !== "object") return session;
  const resolvedSession = hydrateIpcDedupBlobs(session);
  const storyNodes = resolvedSession.storyNodes;
  if (
    Array.isArray(storyNodes) &&
    storyNodes.length > 0 &&
    (resolvedSession.turnsDerivedFromStoryNodes ||
      !Array.isArray(resolvedSession.turns) ||
      resolvedSession.turns.length === 0)
  ) {
    const effectiveLeafId =
      resolvedSession.activeLeafId ?? storyNodes[storyNodes.length - 1]?.id ?? null;
    return {
      ...resolvedSession,
      turns: deriveTurnsFromStoryNodes(storyNodes, effectiveLeafId),
    };
  }
  return resolvedSession;
}
