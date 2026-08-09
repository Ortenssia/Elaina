import type { SettingsTab } from "../../Service/settingsTypes";

// ── Tab visibility policy ───────────────────────────────────────────

type TabVisibility = "default" | "advanced";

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
  preferences: {
    key: "preferences",
    label: "星仪调律",
    hint: "语言、窗口与交互设备",
    sigil: "☽",
    title: "星仪调律",
    subtitle: "管理界面语言、输入输出、窗口行为与本地运行偏好。",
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
    hint: "角色心智、互动与声音",
    sigil: "🧬",
    title: "Lumos 角色中枢",
    subtitle: "统一管理 Elaina 的心智状态、主动行为、演绎风格、关系与声音。",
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
    title: "角色与旅程",
    hint: "角色、外观与记忆",
    tabs: ["life", "wardrobe", "memory"],
  },
  {
    title: "星仪与引擎",
    hint: "交互偏好与模型服务",
    tabs: ["preferences", "models", "providers"],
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
