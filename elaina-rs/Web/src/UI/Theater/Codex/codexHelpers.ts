import {
  THEATER_LOREBOOK_POSITION_SHORT_LABELS,
  type TheaterLorebookPosition,
  type TheaterModelProfile,
  type TheaterPromptRole,
  type TheaterSPresetConfig,
} from "../../../Service/theaterApi";
import type { TheaterWorldbookGlossTerm } from "../theaterRichText";
import type { CodexSection, CodexUiTokens } from "./codexTypes";

export const TYPOGRAPHY_PREVIEW_SAMPLE = `【黄昏 · 旧教学楼心理社活动室】
夕阳穿过百叶窗，在木桌上拉出细长的暖金格纹。（她将刚泡好的红茶推到桌沿，眼尾弯起一道温柔的弧度）
“学弟，这本《妮可冒险谭》里夹着的『星尘胸针』，你刚才一直盯着看呢。”
（她退开半步，声音轻轻飘过来）不过学弟，你要是哪天待着觉得闷了，心理社活动室随时欢迎你来。`;

export const TYPOGRAPHY_PREVIEW_TERMS: TheaterWorldbookGlossTerm[] = [
  {
    term: "心理社活动室",
    entryName: "心理社活动室",
    worldbookName: "示例世界书",
    content: "位于旧教学楼三层东侧，朝西的落地窗在黄昏时会洒满暖金色斜阳，茶柜里常备伯爵红茶。",
    category: "location",
  },
  {
    term: "红茶",
    entryName: "伯爵红茶",
    worldbookName: "记忆表册 · 物品栏",
    content: "活动室茶柜常备的暖香红茶，泡开时带着淡淡佛手柑气息。",
    category: "item",
  },
];

export const CODEX_SECTION_GUIDES: Record<CodexSection, string> = {
  presets:
    "管理提示词拼装顺序、采样参数、输出协议与 SPreset 隔离扩展；选定某卷后可设为全局默认或仅绑定本场。",
  worldbooks:
    "按关键词或语义召回背景设定；内嵌世界书随角色卡自动生效，独立世界书可设为全局激活或按场次挂载。",
  regex:
    "全局正则作用于展示文本或发送前提示词，与预设和角色卡内正则按序叠加。",
  models:
    "按供应商与模型 ID 定制专属 Max Tokens、温度、协议兼容与单价，优先级高于预设默认采样。",
  personas:
    "管理不同剧本中的玩家身份设定与称呼，发送与渲染时自动替换 {{user}} 宏。",
  typography:
    "定制正文墨色、字号、对话与动作语义高亮、状态栏展示方式及导戏快捷词。",
  updates:
    "管理订阅的角色卡与世界书远端更新源，按需拉取最新修订。",
  inspector:
    "只读预览本场发往模型的最终提示词拼装与 SPreset 处理结果。",
};

export function createEmptySPresetConfig(): TheaterSPresetConfig {
  return {
    chatSquash: {
      enabled: false,
      role: "user",
      userPrefix: "",
      userSuffix: "",
      charPrefix: "",
      charSuffix: "",
      enableStopString: false,
      stopString: "",
      enableSquashedSeparator: false,
      squashedSeparatorString: "\n",
    },
    toolBindings: {},
    finalRequestProcessing: { enabled: false, script: "" },
    outputPreprocessing: {
      enabled: false,
      script: "",
      consumeToolCalls: false,
      toolCallFormatter: { enabled: false, script: "" },
    },
    forcedPostProcessing: { enabled: false, mode: "" },
  };
}

export function formatByteSize(text?: string | null): string {
  const len = text ? new TextEncoder().encode(text).length : 0;
  if (len >= 1024) return `${(len / 1024).toFixed(1)} KB`;
  return `${len} B`;
}

export function createEmptyModelProfile(provider = "", model = ""): TheaterModelProfile {
  return {
    id: "",
    provider,
    model,
    displayName: null,
    vendorLogo: null,
    temperature: null,
    topP: null,
    topK: null,
    frequencyPenalty: null,
    presencePenalty: null,
    maxTokens: null,
    contextBudgetChars: null,
    contextBudgetTokens: null,
    thinkingMode: null,
    roleMergeStrategy: null,
    prefillMode: null,
    includeStreamUsage: null,
    priceInputPerM: null,
    priceCachedInputPerM: null,
    priceOutputPerM: null,
    priceCurrency: "USD",
    notes: "",
    updatedAt: "",
  };
}

export function parseOptionalNum(raw: string): number | null {
  const t = raw.trim();
  if (!t) return null;
  const n = Number(t);
  return Number.isFinite(n) ? n : null;
}

export function parseOptionalInt(raw: string): number | null {
  const n = parseOptionalNum(raw);
  return n === null ? null : Math.max(0, Math.round(n));
}

export function makeClientId(prefix: string): string {
  return `${prefix}_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 7)}`;
}

export const ROLE_LABEL: Record<TheaterPromptRole, string> = {
  system: "SYS",
  user: "USR",
  assistant: "AST",
};

export const POS_LABEL: Record<TheaterLorebookPosition, string> =
  THEATER_LOREBOOK_POSITION_SHORT_LABELS;

export function buildCodexUiTokens(
  embeddedInSettings: boolean,
  proseMonoMode: boolean,
  isDarkCodex: boolean,
): CodexUiTokens {
  const inputCls = "grimoire-ledger-input";
  const proseTextareaCls = `${inputCls} !px-3.5 !py-3 ${
    proseMonoMode
      ? "font-mono !text-[12.5px] !leading-[1.7]"
      : "font-sans !text-[13.5px] !leading-[1.8] tracking-[0.015em]"
  } ${isDarkCodex ? "!text-[#D4DAE4]" : ""}`;
  return {
    cardBg: "grimoire-folio-pane",
    inputCls,
    selectTone: embeddedInSettings ? "parchment" : "auto",
    proseTextareaCls,
    btnPrimary: "grimoire-seal-btn",
    btnInk: "grimoire-brass-btn",
    checkCls: "h-3.5 w-3.5 cursor-pointer accent-[#8E3535]",
  };
}
