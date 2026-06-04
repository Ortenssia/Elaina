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
    label: "模型路由",
    hint: "模型与路由",
    sigil: "✧",
    title: "模型路由",
    subtitle: "把思考、感知、听写与声音炼成绑定到各自的模型契约。",
    visibility: "default",
  },
  providers: {
    key: "providers",
    label: "提供商",
    hint: "提供商与密钥",
    sigil: "◇",
    title: "提供商",
    subtitle: "管理 OpenAI-compatible 端点、本地服务和模型清单来源。",
    visibility: "default",
  },
  status: {
    key: "status",
    label: "语音服务",
    hint: "状态与语音服务",
    sigil: "◈",
    title: "语音服务",
    subtitle: "查看亲密度、心情、语音服务和当前运行状态。",
    visibility: "default",
  },
  preferences: {
    key: "preferences",
    label: "旅伴偏好",
    hint: "语言、窗口、主动陪伴",
    sigil: "☽",
    title: "旅伴偏好",
    subtitle: "调整交互语言、窗口行为、主动陪伴和日常语气。",
    visibility: "default",
  },
  wardrobe: {
    key: "wardrobe",
    label: "角色外观",
    hint: "角色与外观",
    sigil: "✿",
    title: "角色外观",
    subtitle: "切换角色、服装与当前外观。",
    visibility: "default",
  },
  traveler: {
    key: "traveler",
    label: "用户身份",
    hint: "定制您在魔女眼中的身份称呼",
    sigil: "♙",
    title: "用户身份",
    subtitle: "定制您在魔女眼中的身份称呼与背景设定。",
    visibility: "default",
  },
  companion: {
    key: "companion",
    label: "陪伴行为",
    hint: "主动陪伴与吐槽配置",
    sigil: "★",
    title: "陪伴行为",
    subtitle: "配置 Elaina 的主动陪伴、围观吐槽与灵魂共鸣交互。",
    visibility: "default",
  },
  memory: {
    key: "memory",
    label: "记忆书库",
    hint: "世界书与记忆",
    sigil: "▣",
    title: "记忆书库",
    subtitle: "整理世界书、记忆计数和清理范围。",
    visibility: "default",
  },
  security: {
    key: "security",
    label: "权限审计",
    hint: "授权与审计",
    sigil: "⬖",
    title: "权限审计",
    subtitle: "审计能力调用，授予或撤销插件权限。",
    visibility: "default",
  },
  social: {
    key: "social",
    label: "社交账号",
    hint: "社交平台连接",
    sigil: "◉",
    title: "社交账号",
    subtitle: "管理 Elaina 的社交平台连接器、收发消息与待发审批。",
    visibility: "default",
  },
  extensions: {
    key: "extensions",
    label: "扩展能力",
    hint: "插件与能力",
    sigil: "⬗",
    title: "扩展能力",
    subtitle: "查看插件能力、运行时绑定和扩展授权。",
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
    hint: "心智模型与生命演化",
    sigil: "🧬",
    title: "Lumos",
    subtitle: "查看心智模型、作息规律与私人独白。",
    visibility: "advanced",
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
    title: "基础设定",
    hint: "模型、语音与偏好",
    tabs: ["models", "providers", "status", "preferences"],
  },
  {
    title: "个性化",
    hint: "外观、身份与记忆",
    tabs: ["wardrobe", "traveler", "companion", "memory"],
  },
  {
    title: "信任与连接",
    hint: "权限、社交与扩展",
    tabs: ["security", "social", "extensions"],
  },
];

export const ADVANCED_CHAPTER: ChapterDefinition = {
  title: "高级 / 开发者",
  hint: "系统、Lumos 与编程",
  tabs: ["system", "life", "coding"],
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
  return "models";
}

/**
 * Look up tab definition by key.
 */
export function getTabDefinition(tab: SettingsTab): TabDefinition {
  return TAB_DEFINITIONS[tab];
}
