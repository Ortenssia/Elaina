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
    label: "魔力回路",
    hint: "接口、模型与路由",
    sigil: "✧",
    title: "魔力回路",
    subtitle: "配置服务接口、刷新模型列表，并绑定思考、感知与声音所用的模型。",
    visibility: "default",
  },
  preferences: {
    key: "preferences",
    label: "星仪调律",
    hint: "对话预算、语言与窗口",
    sigil: "☽",
    title: "星仪调律",
    subtitle: "统一调节对话与记忆预算、模型回应参数、语言和窗口偏好。",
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
    label: "记忆与世界书",
    hint: "规则管理与清理",
    sigil: "▣",
    title: "记忆与世界书",
    subtitle: "管理世界书关键词注入规则、记忆库条数统计与清理范围。",
    visibility: "default",
  },
  codex: {
    key: "codex",
    label: "剧场藏书阁",
    hint: "预设、世界书与正则",
    sigil: "✎",
    title: "剧场藏书阁",
    subtitle: "统一管理《妮可冒险谭》的叙事预设、深度注入槽位、酒馆世界书与正则脚本。",
    visibility: "default",
  },
  system: {
    key: "system",
    label: "系统核心",
    hint: "调度器、平台与内存",
    sigil: "◈",
    title: "系统核心",
    subtitle: "管理调度任务、平台兼容性、记忆统计与内存整理。",
    visibility: "advanced",
  },
  life: {
    key: "life",
    label: "Lumos",
    hint: "角色心智、互动与声音",
    sigil: "✦",
    title: "Lumos 角色中枢",
    subtitle: "统一管理 Elaina 的心智状态、主动行为、演绎风格、关系与声音。",
    visibility: "default",
  },
};

// ── Chapter definitions ─────────────────────────────────────────────

export const DEFAULT_CHAPTERS: ChapterDefinition[] = [
  {
    title: "角色与旅程",
    hint: "角色、外观、记忆与藏书阁",
    tabs: ["life", "wardrobe", "memory", "codex"],
  },
  {
    title: "星仪与引擎",
    hint: "交互偏好与模型服务",
    tabs: ["preferences", "models"],
  },
];

export const ADVANCED_CHAPTER: ChapterDefinition = {
  title: "高级 / 开发者",
  hint: "系统与诊断",
  tabs: ["system"],
};
