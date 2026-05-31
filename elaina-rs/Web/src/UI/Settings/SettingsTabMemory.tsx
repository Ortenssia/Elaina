import React from "react";
import type { ClearScopes, NewLoreDraft, SettingsTab } from "../../Service/settingsTypes";

interface LoreEntry {
  key: string;
  value: string;
  is_active: boolean;
  source: string;
  secondary_keys: string;
  priority: number;
  insertion_position: string;
  scan_depth: number;
  scope: string;
  match_mode: string;
  case_sensitive: boolean;
}

interface MemoryCounts {
  dialogue_history: number;
  user_facts: number;
  episodic_milestones: number;
  world_book_total: number;
  world_book_custom: number;
}

interface SettingsTabMemoryProps {
  settingsTab: SettingsTab;
  memoryCounts: MemoryCounts;
  clearScopes: ClearScopes;
  loreEntries: LoreEntry[];
  newLore: NewLoreDraft;
  onSetClearScopes: (scopes: ClearScopes) => void;
  onSetNewLore: (lore: NewLoreDraft) => void;
  onClearMemory: () => void;
  onSaveLore: () => void;
  onDeleteLore: (key: string) => void;
}

export const SettingsTabMemory: React.FC<SettingsTabMemoryProps> = ({
  settingsTab,
  memoryCounts,
  clearScopes,
  loreEntries,
  newLore,
  onSetClearScopes,
  onSetNewLore,
  onClearMemory,
  onSaveLore,
  onDeleteLore,
}) => {
  if (settingsTab !== "memory") {
    return null;
  }

  return (
    <div className="flex flex-col gap-3.5 text-xs text-[var(--elaina-text-main)]">
      <div className="bg-[var(--elaina-bg-deep)]/45 border border-[var(--elaina-border-glass)] p-3 rounded-xl text-[10px] text-[var(--elaina-text-muted)] flex flex-col gap-1.5">
        <div className="flex justify-between">
          <span>对话记录:</span>
          <span className="font-bold text-[var(--elaina-gold)] drop-shadow-[0_0_4px_var(--elaina-gold-glow)]">{memoryCounts.dialogue_history} 条</span>
        </div>
        <div className="flex justify-between">
          <span>关于您的事实:</span>
          <span className="font-bold text-[var(--elaina-gold)] drop-shadow-[0_0_4px_var(--elaina-gold-glow)]">{memoryCounts.user_facts} 条</span>
        </div>
        <div className="flex justify-between">
          <span>关系里程碑:</span>
          <span className="font-bold text-[var(--elaina-gold)] drop-shadow-[0_0_4px_var(--elaina-gold-glow)]">{memoryCounts.episodic_milestones} 条</span>
        </div>
        <div className="flex justify-between">
          <span>世界书规则:</span>
          <span className="font-bold text-[var(--elaina-gold)] drop-shadow-[0_0_4px_var(--elaina-gold-glow)]">{memoryCounts.world_book_total} 条</span>
        </div>
        <div className="flex justify-between">
          <span>自动捕获世界书:</span>
          <span className="font-bold text-[var(--elaina-gold)] drop-shadow-[0_0_4px_var(--elaina-gold-glow)]">{memoryCounts.world_book_custom} 条</span>
        </div>
      </div>

      <div className="bg-[var(--elaina-bg-deep)]/30 border border-[var(--elaina-border-glass)] rounded-2xl p-3.5 text-[var(--elaina-text-main)] flex flex-col gap-2.5 backdrop-blur-xl">
        <div className="font-bold text-[11px] text-[var(--elaina-gold)] drop-shadow-[0_0_4px_var(--elaina-gold-glow)] px-0.5 flex items-center gap-1">
          <span>📖</span> 世界书设定书写
        </div>
        <input
          value={newLore.key}
          onChange={(e) => onSetNewLore({ ...newLore, key: e.target.value })}
          className="px-2.5 py-1.5 rounded-lg bg-[var(--elaina-bg-deep)]/80 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] focus:outline-none focus:border-[var(--elaina-primary-light)] focus:ring-1 focus:ring-[var(--elaina-primary-light)] text-[11px]"
          placeholder="激活关键词，例如：灰之魔女, イレイナ"
        />
        <textarea
          value={newLore.value}
          onChange={(e) => onSetNewLore({ ...newLore, value: e.target.value })}
          className="px-2.5 py-1.5 rounded-lg bg-[var(--elaina-bg-deep)]/80 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] focus:outline-none focus:border-[var(--elaina-primary-light)] focus:ring-1 focus:ring-[var(--elaina-primary-light)] text-[11px] min-h-[70px] resize-y"
          placeholder="设定注入内容，会在最近的对话命中关键词时注入上下文"
        />
        <div className="grid grid-cols-[1fr_80px] gap-2.5">
          <input
            value={newLore.secondary_keys}
            onChange={(e) => onSetNewLore({ ...newLore, secondary_keys: e.target.value })}
            className="px-2.5 py-1.5 rounded-lg bg-[var(--elaina-bg-deep)]/80 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] focus:outline-none focus:border-[var(--elaina-primary-light)] focus:ring-1 focus:ring-[var(--elaina-primary-light)] text-[11px]"
            placeholder="可选二级关键词，逗号分隔"
          />
          <input
            type="number"
            value={newLore.priority}
            onChange={(e) => onSetNewLore({ ...newLore, priority: Number(e.target.value) })}
            className="px-2.5 py-1.5 rounded-lg bg-[var(--elaina-bg-deep)]/80 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] focus:outline-none focus:border-[var(--elaina-primary-light)] focus:ring-1 focus:ring-[var(--elaina-primary-light)] text-[11px]"
            title="触发注入优先级"
            placeholder="优先级"
          />
        </div>
        <div className="grid grid-cols-3 gap-2.5">
          <select
            value={newLore.match_mode}
            onChange={(e) => onSetNewLore({ ...newLore, match_mode: e.target.value })}
            className="px-2.5 py-1.5 rounded-lg bg-[var(--elaina-bg-deep)]/80 border border-[var(--elaina-border-glass)] text-white focus:outline-none focus:ring-1 focus:ring-[var(--elaina-primary-light)] text-[11px] cursor-pointer"
          >
            <option value="substring" className="bg-[var(--elaina-bg-surface)]">子串匹配</option>
            <option value="word" className="bg-[var(--elaina-bg-surface)]">词边界</option>
            <option value="regex" className="bg-[var(--elaina-bg-surface)]">正则</option>
            <option value="exact" className="bg-[var(--elaina-bg-surface)]">精确</option>
          </select>
          <select
            value={newLore.insertion_position}
            onChange={(e) => onSetNewLore({ ...newLore, insertion_position: e.target.value })}
            className="px-2.5 py-1.5 rounded-lg bg-[var(--elaina-bg-deep)]/80 border border-[var(--elaina-border-glass)] text-white focus:outline-none focus:ring-1 focus:ring-[var(--elaina-primary-light)] text-[11px] cursor-pointer"
          >
            <option value="in_context" className="bg-[var(--elaina-bg-surface)]">上下文内</option>
            <option value="before_system" className="bg-[var(--elaina-bg-surface)]">系统前</option>
            <option value="after_system" className="bg-[var(--elaina-bg-surface)]">系统后</option>
          </select>
          <input
            type="number"
            value={newLore.scan_depth}
            onChange={(e) => onSetNewLore({ ...newLore, scan_depth: Number(e.target.value) })}
            className="px-2.5 py-1.5 rounded-lg bg-[var(--elaina-bg-deep)]/80 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] focus:outline-none focus:border-[var(--elaina-primary-light)] focus:ring-1 focus:ring-[var(--elaina-primary-light)] text-[11px]"
            title="扫描深度（最近N轮对话）"
            placeholder="扫描深度"
          />
        </div>
        <div className="grid grid-cols-2 gap-2.5">
          <input
            value={newLore.scope}
            onChange={(e) => onSetNewLore({ ...newLore, scope: e.target.value })}
            className="px-2.5 py-1.5 rounded-lg bg-[var(--elaina-bg-deep)]/80 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] focus:outline-none focus:border-[var(--elaina-primary-light)] focus:ring-1 focus:ring-[var(--elaina-primary-light)] text-[11px]"
            placeholder="作用域 (global 或服装标签)"
          />
          <label className="flex items-center gap-1.5 text-[11px] text-[var(--elaina-text-muted)] hover:text-white cursor-pointer select-none">
            <input
              type="checkbox"
              checked={newLore.case_sensitive}
              onChange={(e) => onSetNewLore({ ...newLore, case_sensitive: e.target.checked })}
              className="rounded bg-[var(--elaina-bg-deep)] border-[var(--elaina-border-glass)] text-[var(--elaina-primary)] focus:ring-[var(--elaina-primary)]"
            />
            区分大小写
          </label>
        </div>
        <label className="flex items-center gap-1.5 text-[11px] text-[var(--elaina-text-muted)] hover:text-white cursor-pointer select-none">
          <input
            type="checkbox"
            checked={newLore.is_active}
            onChange={(e) => onSetNewLore({ ...newLore, is_active: e.target.checked })}
            className="rounded bg-[var(--elaina-bg-deep)] border-[var(--elaina-border-glass)] text-[var(--elaina-primary)] focus:ring-[var(--elaina-primary)]"
          />
          启用该条目
        </label>
        <button
          onClick={onSaveLore}
          className="w-full py-2 text-xs font-bold text-white bg-emerald-600/90 hover:bg-emerald-500 rounded-lg active:scale-[0.98] transition-all shadow-[0_2px_8px_rgba(16,185,129,0.2)]"
        >
          保存世界书条目
        </button>
        <div className="max-h-[140px] overflow-y-auto flex flex-col gap-1.5 pr-0.5 scrollbar-thin scrollbar-thumb-[var(--elaina-primary)]">
          {loreEntries.slice(0, 20).map((entry) => (
            <div
              key={entry.key}
              className="grid grid-cols-[1fr_auto] gap-2 items-start bg-[var(--elaina-bg-surface)]/25 border border-[var(--elaina-border-glass)] rounded-xl p-2.5 hover:bg-[var(--elaina-bg-surface)]/45 transition-all"
            >
              <div>
                <div className="font-bold text-[11px] text-[var(--elaina-gold)]">
                  {entry.is_active ? "●" : "○"} {entry.key}
                </div>
                <div className="text-[10px] text-[var(--elaina-text-muted)] line-clamp-2 mt-0.5">{entry.value}</div>
                <div className="text-[9px] text-[var(--elaina-text-muted)] opacity-60 mt-1">
                  {entry.match_mode} · P{entry.priority} · {entry.scope}
                </div>
              </div>
              <button
                onClick={() => onDeleteLore(entry.key)}
                className="text-[10px] px-2 py-1 rounded-lg bg-rose-950/40 border border-rose-500/30 text-rose-300 hover:bg-rose-900/50 transition-all font-semibold"
              >
                删除
              </button>
            </div>
          ))}
        </div>
      </div>

      <div className="flex flex-col gap-2.5 border-t border-[var(--elaina-border-glass)] pt-3.5 text-[11px]">
        <span className="text-[var(--elaina-text-muted)] font-bold mb-0.5 px-0.5">选择清理选项:</span>
        <label className="flex items-center gap-2 text-[var(--elaina-text-muted)] hover:text-white cursor-pointer select-none px-0.5">
          <input
            type="checkbox"
            checked={clearScopes.dialogue_history}
            onChange={(e) => onSetClearScopes({ ...clearScopes, dialogue_history: e.target.checked })}
            className="rounded bg-[var(--elaina-bg-deep)] border-[var(--elaina-border-glass)] text-[var(--elaina-primary)] focus:ring-[var(--elaina-primary)]"
          />
          <span>对话历史与全文索引</span>
        </label>
        <label className="flex items-center gap-2 text-[var(--elaina-text-muted)] hover:text-white cursor-pointer select-none px-0.5">
          <input
            type="checkbox"
            checked={clearScopes.user_facts}
            onChange={(e) => onSetClearScopes({ ...clearScopes, user_facts: e.target.checked })}
            className="rounded bg-[var(--elaina-bg-deep)] border-[var(--elaina-border-glass)] text-[var(--elaina-primary)] focus:ring-[var(--elaina-primary)]"
          />
          <span>关于您的事实记忆</span>
        </label>
        <label className="flex items-center gap-2 text-[var(--elaina-text-muted)] hover:text-white cursor-pointer select-none px-0.5">
          <input
            type="checkbox"
            checked={clearScopes.episodic_milestones}
            onChange={(e) => onSetClearScopes({ ...clearScopes, episodic_milestones: e.target.checked })}
            className="rounded bg-[var(--elaina-bg-deep)] border-[var(--elaina-border-glass)] text-[var(--elaina-primary)] focus:ring-[var(--elaina-primary)]"
          />
          <span>关系里程碑</span>
        </label>
        <label className="flex items-center gap-2 text-[var(--elaina-text-muted)] hover:text-white cursor-pointer select-none px-0.5">
          <input
            type="checkbox"
            checked={clearScopes.custom_lore}
            onChange={(e) => onSetClearScopes({ ...clearScopes, custom_lore: e.target.checked })}
            className="rounded bg-[var(--elaina-bg-deep)] border-[var(--elaina-border-glass)] text-[var(--elaina-primary)] focus:ring-[var(--elaina-primary)]"
          />
          <span>自动捕获的世界书</span>
        </label>
        <label className="flex items-center gap-2 border-t border-[var(--elaina-border-glass)] pt-2.5 mt-1 cursor-pointer select-none px-0.5">
          <input
            type="checkbox"
            checked={clearScopes.reset_character_state}
            onChange={(e) => onSetClearScopes({ ...clearScopes, reset_character_state: e.target.checked })}
            className="rounded bg-[var(--elaina-bg-deep)] border-[var(--elaina-border-glass)] text-[var(--elaina-primary)] focus:ring-[var(--elaina-primary)]"
          />
          <span className="text-rose-400 font-bold drop-shadow-[0_0_4px_rgba(244,63,94,0.25)]">重置亲密度与当前心情</span>
        </label>
      </div>

      <button
        onClick={onClearMemory}
        className="w-full py-2.5 text-xs font-bold text-white bg-gradient-to-r from-red-600 to-rose-500 hover:opacity-90 rounded-xl active:scale-[0.98] transition-all shadow-[0_4px_12px_rgba(225,29,72,0.3)]"
      >
        🗑️ 清除所选记忆
      </button>
    </div>
  );
};
