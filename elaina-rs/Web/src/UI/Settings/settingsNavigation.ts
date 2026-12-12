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
    hint: "模型、声音与接口",
    sigil: "✧",
    title: "魔力回路",
    subtitle: "配置服务接口、主对话模型与语音合成引擎。",
    visibility: "default",
  },
  preferences: {
    key: "preferences",
    label: "星仪调律",
    hint: "上下文预算、窗口与高级参数",
    sigil: "☽",
    title: "星仪调律",
    subtitle: "高级调节：对话与记忆 Token 预算、模型采样参数与窗口兼容性。",
    visibility: "advanced",
  },
  wardrobe: {
    key: "wardrobe",
    label: "魔女衣橱",
    hint: "装扮、声线与试听",
    sigil: "✿",
    title: "魔女衣橱",
    subtitle: "切换角色与服装、导入工坊装扮包，并试听当前声线。",
    visibility: "default",
  },
  memory: {
    key: "memory",
    label: "记忆与世界书",
    hint: "记住的事与世界书规则",
    sigil: "▣",
    title: "记忆与世界书",
    subtitle: "翻看她记住的旅人信息、管理世界书设定规则，或清理历史记忆。",
    visibility: "default",
  },
  system: {
    key: "system",
    label: "系统核心",
    hint: "调度器、平台与内存",
    sigil: "◈",
    title: "系统核心",
    subtitle: "管理调度任务、平台兼容性、记忆诊断与内存整理。",
    visibility: "advanced",
  },
  life: {
    key: "life",
    label: "Lumos",
    hint: "陪伴节奏、语气与称呼",
    sigil: "✦",
    title: "陪伴与性格",
    subtitle: "决定她怎么和你说话、多久主动搭话、如何称呼你，以及她的工具权限。",
    visibility: "default",
  },
};

// ── Chapter definitions ─────────────────────────────────────────────

export const DEFAULT_CHAPTERS: ChapterDefinition[] = [
  {
    title: "角色与陪伴",
    hint: "陪伴节奏、衣橱与记忆",
    tabs: ["life", "wardrobe", "memory"],
  },
  {
    title: "连接与引擎",
    hint: "模型与语音服务",
    tabs: ["models"],
  },
];

export const ADVANCED_CHAPTER: ChapterDefinition = {
  title: "高级 / 开发者",
  hint: "预算、窗口与诊断",
  tabs: ["preferences", "system"],
};
