import type { SettingsTab } from "../../Service/settingsTypes";

// ── Tab visibility policy ───────────────────────────────────────────

export type TabVisibility = "default" | "advanced";

// ── Tab metadata ────────────────────────────────────────────────────

export interface TabDefinition {
  key: SettingsTab;
  label: string;
  hint: string;
  sigil: string;
  title: string;
  subtitle: string;
  visibility: TabVisibility;
}

// ── Chapter definition ──────────────────────────────────────────────

export interface ChapterDefinition {
  title: string;
  hint: string;
  tabs: SettingsTab[];
}

// ── Tab definitions ─────────────────────────────────────────────────

export const TAB_DEFINITIONS: Record<SettingsTab, TabDefinition> = {
  models: {
    key: "models",
    label: "思考回路",
    hint: "模型与路由",
    sigil: "✧",
    title: "思考回路",
    subtitle: "把思考、感知、听写与声音炼成绑定到各自的模型契约。",
    visibility: "default",
  },
  providers: {
    key: "providers",
    label: "魔力源泉",
    hint: "提供商与密钥",
    sigil: "◇",
    title: "魔力源泉",
    subtitle: "管理 OpenAI-compatible 端点、本地服务和模型清单来源。",
    visibility: "default",
  },
  status: {
    key: "status",
    label: "发声状态",
    hint: "状态与语音服务",
    sigil: "◈",
    title: "发声状态",
    subtitle: "查看亲密度、心情、语音服务和当前运行状态。",
    visibility: "default",
  },
  preferences: {
    key: "preferences",
    label: "旅伴守则",
    hint: "称呼、语言、交互习惯",
    sigil: "☽",
    title: "旅伴守则",
    subtitle: "调整你的专属称呼、交互语言、窗口行为与日常语气。",
    visibility: "default",
  },
  wardrobe: {
    key: "wardrobe",
    label: "魔女衣橱",
    hint: "角色与外观",
    sigil: "✿",
    title: "魔女衣橱",
    subtitle: "切换角色、服装与当前外观。",
    visibility: "default",
  },
  companion: {
    key: "companion",
    label: "随心互动",
    hint: "主动感知与陪伴行为",
    sigil: "★",
    title: "随心互动",
    subtitle: "控制她主动感知和吐槽的意愿与频率。",
    visibility: "default",
  },
  memory: {
    key: "memory",
    label: "旅行日记",
    hint: "世界书与记忆",
    sigil: "▣",
    title: "旅行日记",
    subtitle: "整理世界书、记忆计数和清理范围。",
    visibility: "default",
  },
  security: {
    key: "security",
    label: "结界守卫",
    hint: "授权与审计",
    sigil: "⬖",
    title: "结界守卫",
    subtitle: "审计能力调用，授予或撤销法术卷轴（插件）的权限。",
    visibility: "default",
  },
  social: {
    key: "social",
    label: "信件往来",
    hint: "社交平台连接",
    sigil: "◉",
    title: "信件往来",
    subtitle: "连接现实社交平台的接口，以及待发审批。",
    visibility: "default",
  },
  extensions: {
    key: "extensions",
    label: "魔法道具",
    hint: "插件与能力",
    sigil: "⬗",
    title: "魔法道具",
    subtitle: "查看已掌握的插件能力、运行绑定与扩展授权。",
    visibility: "default",
  },
  system: {
    key: "system",
    label: "系统核心",
    hint: "调度器、诊断与服务",
    sigil: "⚙️",
    title: "系统核心",
    subtitle: "检查运行核心、调度任务、诊断证据与安全。",
    visibility: "advanced",
  },
  life: {
    key: "life",
    label: "Lumos",
    hint: "时间感知与天气",
    sigil: "🧬",
    title: "Lumos 生命感知",
    subtitle: "管理 Elaina 的时间感知、天气觉察与心智模型状态。",
    visibility: "default",
  },
  coding: {
    key: "coding",
    label: "编程代理",
    hint: "代码助手、会话与规划",
    sigil: "💻",
    title: "编程代理",
    subtitle: "管理自动编程会话、审查操作与代码差异。",
    visibility: "advanced",
  },
};

// ── Chapter definitions ─────────────────────────────────────────────

export const DEFAULT_CHAPTERS: ChapterDefinition[] = [
  {
    title: "旅途与装扮",
    hint: "外观、身份与交互",
    tabs: ["wardrobe", "preferences"],
  },
  {
    title: "回忆与伴游",
    hint: "回忆与自主行为",
    tabs: ["companion", "life", "memory"],
  },
  {
    title: "魔力与引擎",
    hint: "思维核心与魔力源泉",
    tabs: ["models", "providers", "status"],
  },
  {
    title: "外界与守卫",
    hint: "道具、信件与结界",
    tabs: ["extensions", "social", "security"],
  },
];

export const ADVANCED_CHAPTER: ChapterDefinition = {
  title: "高级 / 开发者",
  hint: "系统、Lumos 与编程",
  tabs: ["system", "coding"],
};

// ── Helpers ─────────────────────────────────────────────────────────

/**
 * Get the list of chapters to display based on developer mode.
 */
export function getVisibleChapters(developerMode: boolean): ChapterDefinition[] {
  if (developerMode) {
    return [...DEFAULT_CHAPTERS, ADVANCED_CHAPTER];
  }
  return DEFAULT_CHAPTERS;
}

/**
 * Get the default landing tab.
 */
export function getDefaultTab(): SettingsTab {
  return "wardrobe";
}

/**
 * Look up tab definition by key.
 */
export function getTabDefinition(tab: SettingsTab): TabDefinition {
  return TAB_DEFINITIONS[tab];
}
