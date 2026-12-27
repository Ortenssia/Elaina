import {
  THEATER_LOREBOOK_POSITION_SHORT_LABELS,
  type TheaterLorebookPosition,
  type TheaterModelProfile,
  type TheaterPromptRole,
  type TheaterRegexScript,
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

export interface PromptOnlyShellStripRisk {
  tags: string[];
  reason: string;
}

const PROMPT_ONLY_SHELL_SAFE_MIN_DEPTH = 6;
const SHELL_BODY_WILDCARD_RE = /(?:\[\\s\\S\]|\.\*|\.\+|\[\^<\]|\[\^\\\]\])/;
const SHELL_EDGE_LEAD_RE =
  /^(?:\^|\\s[*+?]?|\[[ \t\r\n\\trns]*\][*+?]?|\(\?:[ \t\r\n\\trns|]+\)[*+?]?)+/;
const SHELL_EDGE_TRAIL_RE =
  /(?:\$|\\s[*+?]?|\[[ \t\r\n\\trns]*\][*+?]?|\\r\?\\n\??|\(\?:\\r\?\\n\)[*+?]?)+$/;

const BRACKET_OPT_SLASH_SHELL_RE =
  /^\\\[(?:\\\/|\/|\[\\?\/\]|\(\?:\\?\/\))\?(?:\(\?:|\()?([A-Za-z0-9_\u4e00-\u9fff|-]+)\)?(?:\\b|\\s[*+?]?|\[[^\]]*\][*+?]?)*\\\]$/;
const ANGLE_OPT_SLASH_SHELL_RE =
  /^<(?:\\\/|\/|\[\\?\/\]|\(\?:\\?\/\))\?(?:\(\?:|\()?([A-Za-z0-9_\u4e00-\u9fff|-]+)\)?(?:\\b|\\s[*+?]?|\[[^\]]*\][*+?]?|(?:\\\/|\/)\?)*>$/;

const BRACKET_OPEN_ONLY_RE =
  /^\\\[(?:\(\?:|\()?([A-Za-z0-9_\u4e00-\u9fff|-]+)\)?(?:\\b|\\s[*+?]?|\[[^\]]*\][*+?]?)*\\\]$/;
const BRACKET_CLOSE_ONLY_RE =
  /^\\\[(?:\\\/|\/)(?:\(\?:|\()?([A-Za-z0-9_\u4e00-\u9fff|-]+)\)?(?:\\b|\\s[*+?]?|\[[^\]]*\][*+?]?)*\\\]$/;
const ANGLE_OPEN_ONLY_RE =
  /^<(?:\(\?:|\()?([A-Za-z0-9_\u4e00-\u9fff|-]+)\)?(?:\\b|\\s[*+?]?|\[[^\]]*\][*+?]?)*>$/;
const ANGLE_CLOSE_ONLY_RE =
  /^<(?:\\\/|\/)(?:\(\?:|\()?([A-Za-z0-9_\u4e00-\u9fff|-]+)\)?(?:\\b|\\s[*+?]?|\[[^\]]*\][*+?]?)*>$/;

const BRACKET_FULL_BODY_LEAD_RE =
  /^\\\[(?:\(\?:|\()?([A-Za-z0-9_\u4e00-\u9fff|-]+)\)?(?:\\b|\\s[*+?]?|\[[^\]]*\][*+?]?)*\\\]/;
const ANGLE_FULL_BODY_LEAD_RE =
  /^<(?:\(\?:|\()?([A-Za-z0-9_\u4e00-\u9fff|-]+)\)?(?:\\b|\\s[*+?]?|\[[^\]]*\][*+?]?)*>/;

function stripJsRegexLiteral(raw: string): string {
  const trimmed = raw.trim();
  if (trimmed.startsWith("/")) {
    const lastSlash = trimmed.lastIndexOf("/");
    if (lastSlash > 0 && /^[gimsuydv]*$/.test(trimmed.slice(lastSlash + 1))) {
      return trimmed.slice(1, lastSlash);
    }
  }
  return trimmed;
}

function splitTopLevelAlternation(pattern: string): string[] {
  const parts: string[] = [];
  let escaped = false;
  let inCharClass = false;
  let parenDepth = 0;
  let start = 0;

  for (let i = 0; i < pattern.length; i += 1) {
    const ch = pattern[i];
    if (escaped) {
      escaped = false;
      continue;
    }
    if (ch === "\\") {
      escaped = true;
      continue;
    }
    if (inCharClass) {
      if (ch === "]") inCharClass = false;
      continue;
    }
    if (ch === "[") {
      inCharClass = true;
      continue;
    }
    if (ch === "(") {
      parenDepth += 1;
      continue;
    }
    if (ch === ")") {
      if (parenDepth > 0) parenDepth -= 1;
      continue;
    }
    if (ch === "|" && parenDepth === 0) {
      parts.push(pattern.slice(start, i));
      start = i + 1;
    }
  }
  parts.push(pattern.slice(start));
  return parts;
}

function unwrapSingleOuterGroup(branch: string): string {
  let cur = branch.trim();
  for (let guard = 0; guard < 4; guard += 1) {
    const trimmed = cur.replace(SHELL_EDGE_LEAD_RE, "").replace(SHELL_EDGE_TRAIL_RE, "").trim();
    if (!trimmed.startsWith("(") || !trimmed.endsWith(")")) {
      return trimmed;
    }
    // Verify the opening '(' matches the very last ')'
    let escaped = false;
    let inCharClass = false;
    let depth = 0;
    let matchesEnd = true;
    for (let i = 0; i < trimmed.length; i += 1) {
      const ch = trimmed[i];
      if (escaped) {
        escaped = false;
        continue;
      }
      if (ch === "\\") {
        escaped = true;
        continue;
      }
      if (inCharClass) {
        if (ch === "]") inCharClass = false;
        continue;
      }
      if (ch === "[") {
        inCharClass = true;
        continue;
      }
      if (ch === "(") {
        depth += 1;
      } else if (ch === ")") {
        depth -= 1;
        if (depth === 0 && i < trimmed.length - 1) {
          matchesEnd = false;
          break;
        }
      }
    }
    if (!matchesEnd || depth !== 0) {
      return trimmed;
    }
    // Do not unwrap lookarounds such as (?=...) or (?!...)
    if (/^\(\?[=!<]/.test(trimmed)) {
      return trimmed;
    }
    cur = trimmed.startsWith("(?:") ? trimmed.slice(3, -1) : trimmed.slice(1, -1);
  }
  return cur.trim();
}

function collectNormalizedBranches(pattern: string, depth = 0): string[] {
  if (depth > 3) return [pattern];
  const rawBranches = splitTopLevelAlternation(pattern);
  const out: string[] = [];
  for (const rawBranch of rawBranches) {
    const trimmed = rawBranch.replace(SHELL_EDGE_LEAD_RE, "").replace(SHELL_EDGE_TRAIL_RE, "").trim();
    if (!trimmed) continue;
    const unwrapped = unwrapSingleOuterGroup(trimmed);
    if (unwrapped !== trimmed) {
      const inner = splitTopLevelAlternation(unwrapped);
      if (inner.length > 1) {
        for (const sub of inner) {
          out.push(...collectNormalizedBranches(sub, depth + 1));
        }
        continue;
      }
      out.push(unwrapped);
    } else {
      out.push(trimmed);
    }
  }
  return out;
}

function splitTagAlternatives(groupBody: string): string[] {
  return groupBody
    .split("|")
    .map((s) => s.trim())
    .filter((s) => s.length > 0);
}

/**
 * Detects enabled `promptOnly` regex scripts that delete only opening/closing wrapper tags
 * (e.g. `\[\/?(?:SYS|QUEST|CHAT)\]` or `<\/?(?:CHAT|QUEST)>`) while leaving the inner body
 * intact in prompt history, which can teach the LLM to emit tagless structured text after `minDepth`.
 */
export function detectPromptOnlyShellStripRisk(
  script: TheaterRegexScript,
): PromptOnlyShellStripRisk | null {
  if (!script || script.enabled === false) return null;
  if (!script.promptOnly || script.markdownOnly) return null;
  if ((script.replaceString ?? "").trim() !== "") return null;
  if (script.minDepth != null && script.minDepth >= PROMPT_ONLY_SHELL_SAFE_MIN_DEPTH) {
    return null;
  }

  const pattern = stripJsRegexLiteral(script.findRegex ?? "");
  if (!pattern) return null;

  const branches = collectNormalizedBranches(pattern);
  if (branches.length === 0) return null;

  const bodyStrippedLower = new Set<string>();
  const optSlashTags: string[] = [];
  const openOnlyTags = new Map<string, string>();
  const closeOnlyTags = new Map<string, string>();

  for (const branch of branches) {
    const bracketShell = branch.match(BRACKET_OPT_SLASH_SHELL_RE);
    if (bracketShell?.[1]) {
      optSlashTags.push(...splitTagAlternatives(bracketShell[1]));
      continue;
    }

    const angleShell = branch.match(ANGLE_OPT_SLASH_SHELL_RE);
    if (angleShell?.[1]) {
      optSlashTags.push(...splitTagAlternatives(angleShell[1]));
      continue;
    }

    // Track paired full-body removals so tags already removed with their body are not flagged
    if (SHELL_BODY_WILDCARD_RE.test(branch)) {
      const bracketFull = branch.match(BRACKET_FULL_BODY_LEAD_RE);
      if (bracketFull?.[1] && /(?:\\\[\\?\/|\\\d|\$)/.test(branch)) {
        for (const tag of splitTagAlternatives(bracketFull[1])) {
          bodyStrippedLower.add(tag.toLowerCase());
        }
        continue;
      }
      const angleFull = branch.match(ANGLE_FULL_BODY_LEAD_RE);
      if (angleFull?.[1] && /(?:<\\?\/|\\\d|\$)/.test(branch)) {
        for (const tag of splitTagAlternatives(angleFull[1])) {
          bodyStrippedLower.add(tag.toLowerCase());
        }
        continue;
      }
      continue;
    }

    // Also detect paired separate open-only and close-only tag branches (e.g. `\[SYS\]|\[\/SYS\]`)
    const bOpen = branch.match(BRACKET_OPEN_ONLY_RE);
    if (bOpen?.[1]) {
      for (const tag of splitTagAlternatives(bOpen[1])) {
        const key = `bracket:${tag.toLowerCase()}`;
        if (!openOnlyTags.has(key)) openOnlyTags.set(key, tag);
      }
      continue;
    }
    const bClose = branch.match(BRACKET_CLOSE_ONLY_RE);
    if (bClose?.[1]) {
      for (const tag of splitTagAlternatives(bClose[1])) {
        const key = `bracket:${tag.toLowerCase()}`;
        if (!closeOnlyTags.has(key)) closeOnlyTags.set(key, tag);
      }
      continue;
    }
    const aOpen = branch.match(ANGLE_OPEN_ONLY_RE);
    if (aOpen?.[1]) {
      for (const tag of splitTagAlternatives(aOpen[1])) {
        const key = `angle:${tag.toLowerCase()}`;
        if (!openOnlyTags.has(key)) openOnlyTags.set(key, tag);
      }
      continue;
    }
    const aClose = branch.match(ANGLE_CLOSE_ONLY_RE);
    if (aClose?.[1]) {
      for (const tag of splitTagAlternatives(aClose[1])) {
        const key = `angle:${tag.toLowerCase()}`;
        if (!closeOnlyTags.has(key)) closeOnlyTags.set(key, tag);
      }
    }
  }

  const riskyTags: string[] = [];
  const seenLower = new Set<string>();
  const pushIfRisky = (tag: string) => {
    const lower = tag.toLowerCase();
    if (bodyStrippedLower.has(lower) || seenLower.has(lower)) return;
    seenLower.add(lower);
    riskyTags.push(tag);
  };

  for (const tag of optSlashTags) {
    pushIfRisky(tag);
  }
  for (const [key, tag] of openOnlyTags) {
    if (closeOnlyTags.has(key)) {
      pushIfRisky(tag);
    }
  }

  if (riskyTags.length === 0) return null;

  return {
    tags: riskyTags,
    reason: `此规则仅删除起止标签外壳（如 ${riskyTags.slice(0, 6).join(" / ")}）而保留内部正文，历史对话超过 minDepth 后模型可能模仿无标签写法，导致私聊/任务等卡片无法渲染。剧场运行时在发送历史时也会自动保留活跃展示标签外壳，但禁用或修改此规则可确保该角色卡在所有宿主中均保持干净。`,
  };
}
