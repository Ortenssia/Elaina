// ═══════════════════════════════════════════════════════════════════════════
// capabilityLabels.ts — Capability ID → display name + emoji + color mapping
// ═══════════════════════════════════════════════════════════════════════════
// Used by CapabilityBubble UI to show a capability only while it is actually
// executing. Generic dialogue thinking has its own status badge and must not
// masquerade as a world-book lookup.
// ═══════════════════════════════════════════════════════════════════════════

export type CapabilityCategory = "web" | "world" | "system" | "coding" | "knowledge" | "renderer";

export interface CapabilityLabel {
  label: string;
  emoji: string;
  category: CapabilityCategory;
}

export const CAPABILITY_LABELS: Record<string, CapabilityLabel> = {
  // ── Knowledge (memory) ──────────────────────────────────────────────
  "capability.world_book_search": {
    label: "翻阅世界书",
    emoji: "📖",
    category: "knowledge",
  },

  // ── World Artifacts ─────────────────────────────────────────────────
  "capability.write_world_artifact": {
    label: "写入知识",
    emoji: "✍️",
    category: "world",
  },
  "capability.list_world_artifacts": {
    label: "整理知识库",
    emoji: "📋",
    category: "world",
  },
  "capability.read_world_artifact": {
    label: "读取知识",
    emoji: "📄",
    category: "world",
  },
  "capability.search_world_artifacts": {
    label: "搜索知识库",
    emoji: "🔍",
    category: "world",
  },
  "capability.manage_todos": {
    label: "管理待办",
    emoji: "✅",
    category: "world",
  },

  // ── Web ─────────────────────────────────────────────────────────────
  "capability.web_search": {
    label: "搜索网络",
    emoji: "🌐",
    category: "web",
  },
  "capability.read_web_page": {
    label: "阅读网页",
    emoji: "📰",
    category: "web",
  },
  "capability.extract_web_links": {
    label: "提取链接",
    emoji: "🔗",
    category: "web",
  },
  "capability.clip_web_page_to_world": {
    label: "剪藏网页",
    emoji: "✂️",
    category: "web",
  },
  "capability.open_elaina_browser": {
    label: "打开观测镜",
    emoji: "🔭",
    category: "web",
  },
  "capability.close_elaina_browser": {
    label: "关闭观测镜",
    emoji: "🚪",
    category: "web",
  },
  "capability.clear_browser_page_cache": {
    label: "清理缓存",
    emoji: "🧹",
    category: "web",
  },

  // ── System ──────────────────────────────────────────────────────────
  "capability.read_file": {
    label: "读取文件",
    emoji: "📁",
    category: "system",
  },
  "capability.set_system_volume": {
    label: "调节音量",
    emoji: "🔊",
    category: "system",
  },
  "capability.read_system_time": {
    label: "读取系统时间",
    emoji: "🕐",
    category: "system",
  },

  // ── Renderer ────────────────────────────────────────────────────────
  "capability.change_avatar_skin": {
    label: "更换衣装",
    emoji: "👗",
    category: "renderer",
  },

  // ── Coding Agent ────────────────────────────────────────────────────
  "capability.coding_agent_start_session": {
    label: "启动编程会话",
    emoji: "🚀",
    category: "coding",
  },
  "capability.coding_agent_send_message": {
    label: "与编程代理通信",
    emoji: "💬",
    category: "coding",
  },
  "capability.coding_agent_cancel_session": {
    label: "取消编程会话",
    emoji: "🛑",
    category: "coding",
  },
  "capability.coding_agent_read_status": {
    label: "查看会话状态",
    emoji: "📊",
    category: "coding",
  },
  "capability.coding_agent_read_log_tail": {
    label: "查看会话日志",
    emoji: "📝",
    category: "coding",
  },
  "capability.coding_agent_collect_diff": {
    label: "收集代码变更",
    emoji: "📦",
    category: "coding",
  },
  "capability.coding_agent_collect_artifacts": {
    label: "收集产物",
    emoji: "🗂️",
    category: "coding",
  },
  "capability.coding_agent_approve_step": {
    label: "审批操作",
    emoji: "✔️",
    category: "coding",
  },
  "capability.coding_agent_discard_session": {
    label: "丢弃会话",
    emoji: "🗑️",
    category: "coding",
  },
};

export function getCapabilityLabel(capabilityId: string): CapabilityLabel | null {
  return CAPABILITY_LABELS[capabilityId] ?? null;
}

const CATEGORY_COLORS: Record<CapabilityCategory, string> = {
  web:       "#67e8f9",
  world:     "var(--elaina-purple-glow, #a855f7)",
  system:    "var(--elaina-gold, #f59e0b)",
  coding:    "#34d399",
  knowledge: "#818cf8",
  renderer:  "#f9a8d4",
};

export function getCategoryColor(category: CapabilityCategory): string {
  return CATEGORY_COLORS[category];
}

const CATEGORY_BORDER_CLASS: Record<CapabilityCategory, string> = {
  web:       "border-[#67e8f9]",
  world:     "border-[var(--elaina-purple-glow)]",
  system:    "border-[var(--elaina-gold)]",
  coding:    "border-[#34d399]",
  knowledge: "border-[#818cf8]",
  renderer:  "border-[#f9a8d4]",
};

export function getCategoryBorderClass(category: CapabilityCategory): string {
  return CATEGORY_BORDER_CLASS[category];
}
