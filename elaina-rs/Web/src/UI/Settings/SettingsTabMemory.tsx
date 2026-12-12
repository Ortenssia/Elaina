import React from "react";
import { Select } from "../ui/select";
import { MemoryJobsPanel } from "./MemoryJobsPanel";
import type { ClearScopes, NewLoreDraft } from "../../Service/settingsTypes";
import type {
  LifeStateSnapshot,
  LoreEntry,
  MemoryCounts,
  MemoryProfile,
} from "../../Service/commandBus";

interface SettingsTabMemoryProps {
  developerMode?: boolean;
  memoryCounts: MemoryCounts;
  memoryProfile?: MemoryProfile | null;
  lifeState?: LifeStateSnapshot | null;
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
  "w-full px-3 py-2 rounded-lg bg-[#FDFBF6] border border-[#C5A265]/46 text-[#2F2722] placeholder:text-[#9A8B7C] text-xs focus:outline-none focus:border-[#38487E]/62 focus:ring-1 focus:ring-[#38487E]/28";

export const SettingsTabMemory: React.FC<SettingsTabMemoryProps> = ({
  developerMode = false,
  memoryCounts,
  memoryProfile,
  lifeState,
  clearScopes,
  loreEntries,
  newLore,
  onSetClearScopes,
  onSetNewLore,
  onClearMemory,
  onSaveLore,
  onDeleteLore,
}) => {
  const sharedMemories = lifeState?.relationship?.key_shared_memories ?? [];
  const milestones = lifeState?.relationship?.milestones ?? [];
  const auditItems = memoryProfile?.audit ?? [];
  const hasVisibleFacts = auditItems.length > 0 || sharedMemories.length > 0 || milestones.length > 0;

  return (
    <div className="flex flex-col gap-4 text-xs text-[var(--elaina-text-main)]">
      {/* Compact 4-card overview strip */}
      <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
        {[
          { label: "对话记录", value: memoryCounts.dialogue_history },
          { label: "记住的事实", value: memoryCounts.user_facts },
          { label: "关系里程碑", value: memoryCounts.episodic_milestones },
          { label: "世界书条目", value: memoryCounts.world_book_total },
        ].map((metric) => (
          <div
            key={metric.label}
            className="rounded-xl border border-[#C5A265]/36 bg-[#FBF7EE]/92 px-3 py-2.5 text-center"
          >
            <div className="text-[10.5px] text-[#7D6E5F]">{metric.label}</div>
            <div className="mt-1 text-base font-bold text-[#2B3766]">{metric.value}</div>
          </div>
        ))}
      </div>

      {/* Live remembered facts & shared moments */}
      <section className="parchment-card rounded-2xl p-4 flex flex-col gap-2.5">
        <div className="flex items-baseline justify-between gap-2">
          <h3
            style={{ fontFamily: "var(--font-display)" }}
            className="font-semibold text-[14px] tracking-[0.04em] text-[#7A5E38]"
          >
            她记住的关于你的事
          </h3>
          <span className="text-[10.5px] text-[#7D6E5F]">随日常对话自动沉淀，无需手动录入</span>
        </div>

        {!hasVisibleFacts ? (
          <div className="rounded-xl border border-dashed border-[#C5A265]/40 bg-[#F4ECE0]/50 px-3.5 py-5 text-center text-[11px] text-[#7D6E5F]">
            你们聊过更多日常后，她会自动记住你的偏好、近况与共同经历，并在这里呈现。
          </div>
        ) : (
          <div className="flex max-h-48 flex-col gap-1.5 overflow-y-auto pr-0.5">
            {auditItems.slice(0, 12).map((item, index) => (
              <div
                key={`audit-${index}`}
                className="flex items-start justify-between gap-2 rounded-lg border border-[#C5A265]/28 bg-[#FDFBF6]/90 px-3 py-2"
              >
                <span className="text-[11.5px] leading-relaxed text-[#2F2722]">{item.summary}</span>
                <span className="shrink-0 rounded-full border border-[#C5A265]/34 bg-[#F4ECE0] px-2 py-0.5 text-[9.5px] text-[#7A5E38]">
                  {item.kind}
                </span>
              </div>
            ))}
            {sharedMemories.slice(0, 6).map((item) => (
              <div
                key={`shared-${item.key}`}
                className="flex items-start justify-between gap-2 rounded-lg border border-[#38487E]/22 bg-[#38487E]/04 px-3 py-2"
              >
                <span className="text-[11.5px] leading-relaxed text-[#2F2722]">{item.summary}</span>
                <span className="shrink-0 rounded-full border border-[#38487E]/28 bg-[#FDFBF6] px-2 py-0.5 text-[9.5px] text-[#2B3766]">
                  共同记忆
                </span>
              </div>
            ))}
            {milestones.slice(0, 4).map((m) => (
              <div
                key={`milestone-${m.id}`}
                className="rounded-lg border border-[#C5A265]/32 bg-[#F4ECE0]/70 px-3 py-2"
              >
                <div className="font-semibold text-[11px] text-[#7A5E38]">{m.title}</div>
                <div className="mt-0.5 text-[10.5px] text-[#5C4E42]">{m.description}</div>
              </div>
            ))}
          </div>
        )}
      </section>

      {/* World book / lore section */}
      <section className="parchment-card rounded-2xl p-4 flex flex-col gap-2.5">
        <div className="flex items-baseline justify-between gap-2">
          <h3
            style={{ fontFamily: "var(--font-display)" }}
            className="font-semibold text-[14px] tracking-[0.04em] text-[#7A5E38]"
          >
            世界书设定
          </h3>
          <span className="text-[10.5px] text-[#7D6E5F]">对话提到关键词时自动唤醒设定</span>
        </div>

        <input
          value={newLore.key}
          onChange={(e) => onSetNewLore({ ...newLore, key: e.target.value })}
          className={INPUT_CLASS}
          placeholder="触发关键词，例如：芙兰老师, 扫帚, 某个地点"
        />
        <textarea
          value={newLore.value}
          onChange={(e) => onSetNewLore({ ...newLore, value: e.target.value })}
          className={`${INPUT_CLASS} min-h-[68px] resize-y`}
          placeholder="当对话提到上述关键词时，她需要记起的背景设定…"
        />

        <details className="rounded-xl border border-[#C5A265]/28 bg-[#F4ECE0]/55 px-3 py-2">
          <summary className="cursor-pointer select-none text-[11px] font-medium text-[#6F6256] hover:text-[#38487E]">
            高级触发条件（匹配方式、优先级、作用域）
          </summary>
          <div className="mt-2.5 flex flex-col gap-2.5">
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
            <div className="flex flex-wrap items-center gap-4">
              <input
                value={newLore.scope}
                onChange={(e) => onSetNewLore({ ...newLore, scope: e.target.value })}
                className={`${INPUT_CLASS} flex-1 min-w-[140px]`}
                placeholder="作用域 (global 或服装标签)"
              />
              <label className="flex items-center gap-1.5 text-[11px] text-[#5C4E42] cursor-pointer select-none">
                <input
                  type="checkbox"
                  checked={newLore.case_sensitive}
                  onChange={(e) => onSetNewLore({ ...newLore, case_sensitive: e.target.checked })}
                />
                区分大小写
              </label>
              <label className="flex items-center gap-1.5 text-[11px] text-[#5C4E42] cursor-pointer select-none">
                <input
                  type="checkbox"
                  checked={newLore.is_active}
                  onChange={(e) => onSetNewLore({ ...newLore, is_active: e.target.checked })}
                />
                启用
              </label>
            </div>
          </div>
        </details>

        <button
          type="button"
          onClick={onSaveLore}
          className="w-full py-2 text-xs font-semibold text-[#FBF7EE] bg-[#38487E] hover:bg-[#2F3D6E] border border-[#2C3966] rounded-lg active:scale-[0.98] transition-all cursor-pointer"
        >
          保存世界书条目
        </button>

        <div className="max-h-[160px] overflow-y-auto flex flex-col gap-1.5 pr-0.5">
          {loreEntries.length === 0 ? (
            <div className="flex flex-col items-center justify-center py-4 text-[#7D6E5F]">
              <span className="text-[11px]">暂无自定义世界书条目</span>
            </div>
          ) : (
            loreEntries.slice(0, 20).map((entry) => (
              <div
                key={entry.key}
                className="grid grid-cols-[1fr_auto] gap-2 items-start bg-[#FDFBF6]/85 border border-[#C5A265]/30 rounded-lg p-2.5"
              >
                <div>
                  <div className="font-bold text-[11px] text-[#7A5E38]">
                    {entry.is_active ? "●" : "○"} {entry.key}
                  </div>
                  <div className="text-[10.5px] text-[#5C4E42] line-clamp-2 mt-0.5">{entry.value}</div>
                </div>
                <button
                  type="button"
                  onClick={() => onDeleteLore(entry.key)}
                  className="text-[10px] px-2 py-1 rounded-lg bg-[#A13E4C]/08 border border-[#A13E4C]/35 text-[#9A3342] hover:bg-[#A13E4C]/16 transition-all font-semibold cursor-pointer"
                >
                  删除
                </button>
              </div>
            ))
          )}
        </div>
      </section>

      {developerMode && <MemoryJobsPanel />}

      {/* Collapsible destructive memory cleanup */}
      <details className="rounded-2xl border border-[#A13E4C]/28 bg-[#FBF7EE]/85 p-3.5">
        <summary className="cursor-pointer select-none font-semibold text-[#9A3342]">
          清理记忆与重置关系状态
        </summary>
        <div className="mt-3 flex flex-col gap-2 text-[11px]">
          <label className="flex items-center gap-2 text-[#5C4E42] cursor-pointer select-none">
            <input
              type="checkbox"
              checked={clearScopes.dialogue_history}
              onChange={(e) => onSetClearScopes({ ...clearScopes, dialogue_history: e.target.checked })}
            />
            <span>对话历史与全文索引</span>
          </label>
          <label className="flex items-center gap-2 text-[#5C4E42] cursor-pointer select-none">
            <input
              type="checkbox"
              checked={clearScopes.user_facts}
              onChange={(e) => onSetClearScopes({ ...clearScopes, user_facts: e.target.checked })}
            />
            <span>关于您的事实记忆</span>
          </label>
          <label className="flex items-center gap-2 text-[#5C4E42] cursor-pointer select-none">
            <input
              type="checkbox"
              checked={clearScopes.episodic_milestones}
              onChange={(e) => onSetClearScopes({ ...clearScopes, episodic_milestones: e.target.checked })}
            />
            <span>关系里程碑</span>
          </label>
          <label className="flex items-center gap-2 text-[#5C4E42] cursor-pointer select-none">
            <input
              type="checkbox"
              checked={clearScopes.custom_lore}
              onChange={(e) => onSetClearScopes({ ...clearScopes, custom_lore: e.target.checked })}
            />
            <span>自动捕获的世界书</span>
          </label>
          <label className="flex items-center gap-2 border-t border-[#C5A265]/28 pt-2 mt-1 cursor-pointer select-none">
            <input
              type="checkbox"
              checked={clearScopes.reset_character_state}
              onChange={(e) => onSetClearScopes({ ...clearScopes, reset_character_state: e.target.checked })}
            />
            <span className="text-[#9A3342] font-bold">重置亲密度与当前心情</span>
          </label>
          <button
            type="button"
            onClick={onClearMemory}
            className="mt-2 w-full py-2 text-xs font-semibold rounded-xl border border-[#A13E4C]/38 bg-[#A13E4C]/08 text-[#9A3342] hover:bg-[#A13E4C]/16 active:scale-[0.98] transition-all cursor-pointer"
          >
            清除所选记忆
          </button>
        </div>
      </details>
    </div>
  );
};
