import React from "react";
import { Select } from "../ui/select";
import { MemoryJobsPanel } from "./MemoryJobsPanel";
import type { ClearScopes, NewLoreDraft } from "../../Service/settingsTypes";
import type { LoreEntry, MemoryCounts } from "../../Service/commandBus";

interface SettingsTabMemoryProps {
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

const INPUT_CLASS =
  "w-full px-3 py-2 rounded-lg bg-[#18141F] border border-[#C4A265]/26 text-[#F5F0E8] text-xs focus:outline-none focus:border-[#DFC086]/60 focus:ring-1 focus:ring-[#DFC086]/32";

export const SettingsTabMemory: React.FC<SettingsTabMemoryProps> = ({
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
  return (
    <div className="flex flex-col gap-3 text-xs text-[var(--elaina-text-main)]">
      <MemoryJobsPanel />
      {/* Memory counts */}
      <div className="bg-[var(--elaina-bg-deep)]/25 border border-[var(--elaina-border-glass)] p-3 rounded-xl text-[10px] text-[var(--elaina-text-muted)] flex flex-col gap-1.5">
        <div className="flex justify-between">
          <span>对话记录:</span>
          <span className="font-bold text-[var(--elaina-gold)]">{memoryCounts.dialogue_history} 条</span>
        </div>
        <div className="flex justify-between">
          <span>关于您的事实:</span>
          <span className="font-bold text-[var(--elaina-gold)]">{memoryCounts.user_facts} 条</span>
        </div>
        <div className="flex justify-between">
          <span>关系里程碑:</span>
          <span className="font-bold text-[var(--elaina-gold)]">{memoryCounts.episodic_milestones} 条</span>
        </div>
        <div className="flex justify-between">
          <span>世界书规则:</span>
          <span className="font-bold text-[var(--elaina-gold)]">{memoryCounts.world_book_total} 条</span>
        </div>
        <div className="flex justify-between">
          <span>自动捕获世界书:</span>
          <span className="font-bold text-[var(--elaina-gold)]">{memoryCounts.world_book_custom} 条</span>
        </div>
      </div>

      {/* World book / lore section */}
      <div className="bg-[var(--elaina-bg-deep)]/25 border border-[var(--elaina-border-glass)] rounded-xl p-3.5 text-[var(--elaina-text-main)] flex flex-col gap-2.5">
        <div style={{ fontFamily: "var(--font-display)" }} className="font-semibold text-[13px] tracking-[0.06em] text-[#E6C98F] px-0.5">
          世界书设定书写
        </div>
        <input
          value={newLore.key}
          onChange={(e) => onSetNewLore({ ...newLore, key: e.target.value })}
          className={INPUT_CLASS}
          placeholder="激活关键词，例如：灰之魔女, イレイナ"
        />
        <textarea
          value={newLore.value}
          onChange={(e) => onSetNewLore({ ...newLore, value: e.target.value })}
          className={`${INPUT_CLASS} min-h-[70px] resize-y`}
          placeholder="设定注入内容，会在最近的对话命中关键词时注入上下文"
        />
        <div className="grid grid-cols-[1fr_80px] gap-2.5">
          <input
            value={newLore.secondary_keys}
            onChange={(e) => onSetNewLore({ ...newLore, secondary_keys: e.target.value })}
            className={INPUT_CLASS}
            placeholder="可选二级关键词，逗号分隔"
          />
          <input
            type="number"
            value={newLore.priority}
            onChange={(e) => onSetNewLore({ ...newLore, priority: Number(e.target.value) })}
            className={INPUT_CLASS}
            title="触发注入优先级"
            placeholder="优先级"
          />
        </div>
        <div className="grid grid-cols-3 gap-2.5">
          <Select
            value={newLore.match_mode}
            onChange={(match_mode) => onSetNewLore({ ...newLore, match_mode })}
            className={INPUT_CLASS}
            options={[
              { value: "substring", label: "子串匹配" },
              { value: "word", label: "词边界" },
              { value: "regex", label: "正则" },
              { value: "exact", label: "精确" },
            ]}
          />
          <Select
            value={newLore.insertion_position}
            onChange={(insertion_position) => onSetNewLore({ ...newLore, insertion_position })}
            className={INPUT_CLASS}
            options={[
              { value: "in_context", label: "上下文内" },
              { value: "before_system", label: "系统前" },
              { value: "after_system", label: "系统后" },
            ]}
          />
          <input
            type="number"
            value={newLore.scan_depth}
            onChange={(e) => onSetNewLore({ ...newLore, scan_depth: Number(e.target.value) })}
            className={INPUT_CLASS}
            title="扫描深度（最近N轮对话）"
            placeholder="扫描深度"
          />
        </div>
        <div className="grid grid-cols-2 gap-2.5">
          <input
            value={newLore.scope}
            onChange={(e) => onSetNewLore({ ...newLore, scope: e.target.value })}
            className={INPUT_CLASS}
            placeholder="作用域 (global 或服装标签)"
          />
          <label className="flex items-center gap-1.5 text-[11px] text-[var(--elaina-text-muted)] hover:text-[var(--elaina-text-main)] cursor-pointer select-none">
            <input
              type="checkbox"
              checked={newLore.case_sensitive}
              onChange={(e) => onSetNewLore({ ...newLore, case_sensitive: e.target.checked })}
              className="rounded border-[var(--elaina-border-glass)] text-[var(--elaina-gold)] focus:ring-[var(--elaina-gold)]/50"
            />
            区分大小写
          </label>
        </div>
        <label className="flex items-center gap-1.5 text-[11px] text-[var(--elaina-text-muted)] hover:text-[var(--elaina-text-main)] cursor-pointer select-none">
          <input
            type="checkbox"
            checked={newLore.is_active}
            onChange={(e) => onSetNewLore({ ...newLore, is_active: e.target.checked })}
            className="rounded border-[var(--elaina-border-glass)] text-[var(--elaina-gold)] focus:ring-[var(--elaina-gold)]/50"
          />
          启用该条目
        </label>
        <button
          type="button"
          onClick={onSaveLore}
          className="w-full py-2 text-xs font-semibold text-[#FAF5EB] bg-[linear-gradient(145deg,#464B89_0%,#322F61_100%)] hover:brightness-112 border border-[#DFC086]/46 rounded-lg active:scale-[0.98] transition-all cursor-pointer"
        >
          保存世界书条目
        </button>
        <div className="max-h-[140px] overflow-y-auto flex flex-col gap-1.5 pr-0.5 scrollbar-thin scrollbar-thumb-[var(--elaina-primary)]">
          {loreEntries.length === 0 ? (
            <div className="flex flex-col items-center justify-center py-6 text-[var(--elaina-text-muted)]">
              <span className="text-lg mb-1.5 opacity-50">◇</span>
              <span className="text-[11px]">暂无世界书条目</span>
            </div>
          ) : (
            loreEntries.slice(0, 20).map((entry) => (
              <div
                key={entry.key}
                className="grid grid-cols-[1fr_auto] gap-2 items-start bg-[var(--elaina-bg-surface)]/25 border border-[var(--elaina-border-glass)] rounded-lg p-2.5 hover:bg-[var(--elaina-bg-surface)]/40 transition-all"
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
            ))
          )}
        </div>
      </div>

      {/* Clear options */}
      <div className="flex flex-col gap-2.5 border-t border-[var(--elaina-border-glass)] pt-3.5 text-[11px]">
        <span className="text-[var(--elaina-text-muted)] font-bold mb-0.5 px-0.5">选择清理选项:</span>
        <label className="flex items-center gap-2 text-[var(--elaina-text-muted)] hover:text-[var(--elaina-text-main)] cursor-pointer select-none px-0.5">
          <input
            type="checkbox"
            checked={clearScopes.dialogue_history}
            onChange={(e) => onSetClearScopes({ ...clearScopes, dialogue_history: e.target.checked })}
            className="rounded border-[var(--elaina-border-glass)] text-[var(--elaina-gold)] focus:ring-[var(--elaina-gold)]/50"
          />
          <span>对话历史与全文索引</span>
        </label>
        <label className="flex items-center gap-2 text-[var(--elaina-text-muted)] hover:text-[var(--elaina-text-main)] cursor-pointer select-none px-0.5">
          <input
            type="checkbox"
            checked={clearScopes.user_facts}
            onChange={(e) => onSetClearScopes({ ...clearScopes, user_facts: e.target.checked })}
            className="rounded border-[var(--elaina-border-glass)] text-[var(--elaina-gold)] focus:ring-[var(--elaina-gold)]/50"
          />
          <span>关于您的事实记忆</span>
        </label>
        <label className="flex items-center gap-2 text-[var(--elaina-text-muted)] hover:text-[var(--elaina-text-main)] cursor-pointer select-none px-0.5">
          <input
            type="checkbox"
            checked={clearScopes.episodic_milestones}
            onChange={(e) => onSetClearScopes({ ...clearScopes, episodic_milestones: e.target.checked })}
            className="rounded border-[var(--elaina-border-glass)] text-[var(--elaina-gold)] focus:ring-[var(--elaina-gold)]/50"
          />
          <span>关系里程碑</span>
        </label>
        <label className="flex items-center gap-2 text-[var(--elaina-text-muted)] hover:text-[var(--elaina-text-main)] cursor-pointer select-none px-0.5">
          <input
            type="checkbox"
            checked={clearScopes.custom_lore}
            onChange={(e) => onSetClearScopes({ ...clearScopes, custom_lore: e.target.checked })}
            className="rounded border-[var(--elaina-border-glass)] text-[var(--elaina-gold)] focus:ring-[var(--elaina-gold)]/50"
          />
          <span>自动捕获的世界书</span>
        </label>
        <label className="flex items-center gap-2 border-t border-[var(--elaina-border-glass)] pt-2.5 mt-1 cursor-pointer select-none px-0.5">
          <input
            type="checkbox"
            checked={clearScopes.reset_character_state}
            onChange={(e) => onSetClearScopes({ ...clearScopes, reset_character_state: e.target.checked })}
            className="rounded border-[var(--elaina-border-glass)] text-red-400 focus:ring-red-400/50"
          />
          <span className="text-red-400 font-bold">重置亲密度与当前心情</span>
        </label>
      </div>

      {/* Danger button */}
      <button
        type="button"
        onClick={onClearMemory}
        className="w-full py-2 text-xs font-semibold rounded-xl border border-[#C87A86]/36 bg-[#9E3B49]/14 text-[#EAB6BE] hover:bg-[#9E3B49]/26 active:scale-[0.98] transition-all cursor-pointer"
      >
        清除所选记忆
      </button>
    </div>
  );
};
