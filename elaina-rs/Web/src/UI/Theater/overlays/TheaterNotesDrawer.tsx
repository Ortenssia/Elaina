import React from "react";
import {
  resolveActiveBranchPersonaState,
  THEATER_PERSONA_CARD_NATIVE_ID,
  type TheaterChronicleEntry,
  type TheaterCompactionSettings,
  type TheaterMemoryTable,
  type TheaterPersonaAnalyzerConfig,
  type TheaterPersonaDossierGroup,
  type TheaterSession,
  type TheaterStateSnapshot,
} from "../../../Service/theaterApi";
import { GrimoireButton, GrimoireCheckbox } from "../../Grimoire/GrimoireControls";
import { theaterFoley } from "../theaterFoley";
import { TheaterMemoryLedgerPanel } from "../TheaterMemoryLedgerPanel";
import { TheaterPersonaAnalyzerPanel } from "../TheaterPersonaAnalyzerPanel";

export type TheaterNotesTabId = "persona" | "chronicles" | "tables" | "analyzer";

export interface TheaterNotesDrawerProps {
  activeSession: TheaterSession;
  theaterSnapshot: TheaterStateSnapshot | null;
  notesTab: TheaterNotesTabId;
  setNotesTab: (tab: TheaterNotesTabId) => void;
  totalPages: number;
  sending: boolean;
  effectiveModel: string;
  availableModelGroups: Array<{ provider: string; models: string[] }>;
  branchChronicleStats: {
    onBranch: TheaterChronicleEntry[];
    hiddenCount: number;
    unarchivedCount: number;
    nextBatchCount: number;
    activeSmallCount: number;
    archiveRecommended: boolean;
  };
  compactionDraft: TheaterCompactionSettings;
  setCompactionDraft: React.Dispatch<React.SetStateAction<TheaterCompactionSettings>>;
  archivingBatch: boolean;
  consolidatingChronicles: boolean;
  editingChronicleId: string | null;
  setEditingChronicleId: (id: string | null) => void;
  editingChronicleTitle: string;
  setEditingChronicleTitle: (v: string) => void;
  editingChronicleContent: string;
  setEditingChronicleContent: (v: string) => void;
  savingMemoryTables: boolean;
  refreshingMemoryTables: boolean;
  savingNotes: boolean;
  summarizingSession: boolean;
  notePersonaDraft: string;
  setNotePersonaDraft: (v: string) => void;
  noteUserNameOverrideDraft: string;
  setNoteUserNameOverrideDraft: (v: string) => void;
  noteDepthDraft: number;
  setNoteDepthDraft: (v: number) => void;
  noteRoleDraft: "system" | "user" | "assistant";
  setNoteRoleDraft: (v: "system" | "user" | "assistant") => void;
  noteAuthorDraft: string;
  setNoteAuthorDraft: (v: string) => void;
  noteSummaryDraft: string;
  setNoteSummaryDraft: (v: string) => void;
  onClose: () => void;
  onOpenCodexSection: (sec: "personas" | "inspector") => void;
  onUpdateMemoryTables: (opts: {
    tables?: TheaterMemoryTable[];
    enabled?: boolean;
    autoExtract?: boolean;
    updateMode?: "sidecar" | "inline" | "manual";
    initDefault?: boolean;
    upgradeTemplate?: boolean;
  }) => Promise<void>;
  onRefreshMemoryTables: () => Promise<void>;
  onArchiveBatch: () => Promise<void>;
  onConsolidateChronicles: () => Promise<void>;
  onToggleChronicleHide: (entry: TheaterChronicleEntry) => Promise<void>;
  onSaveChronicleEdit: () => Promise<void>;
  onPromoteChronicle: (entry: TheaterChronicleEntry) => Promise<void>;
  onDeleteChronicle: (entry: TheaterChronicleEntry) => Promise<void>;
  onSummarizeCurrentSession: () => Promise<void>;
  onSaveStoryNotes: () => Promise<void>;
  personaAnalyzerRunning: boolean;
  personaAnalyzerSaving: boolean;
  onUpdatePersonaAnalyzer: (payload: {
    enabled?: boolean;
    config?: TheaterPersonaAnalyzerConfig;
    initDefault?: boolean;
    importRubyJson?: string;
  }) => Promise<void>;
  onRunPersonaAnalyzer: (taskId?: string) => Promise<void>;
  onUpdatePersonaDossierEntry: (payload: {
    entryId: string;
    title?: string;
    content?: string;
    group?: TheaterPersonaDossierGroup;
    enabled?: boolean;
    constant?: boolean;
    extraKeys?: string[];
    delete?: boolean;
  }) => Promise<void>;
  onShowNotice: (msg: string) => void;
}

export const TheaterNotesDrawer: React.FC<TheaterNotesDrawerProps> = ({
  activeSession,
  theaterSnapshot,
  notesTab,
  setNotesTab,
  totalPages,
  sending,
  effectiveModel,
  availableModelGroups,
  branchChronicleStats,
  compactionDraft,
  setCompactionDraft,
  archivingBatch,
  consolidatingChronicles,
  editingChronicleId,
  setEditingChronicleId,
  editingChronicleTitle,
  setEditingChronicleTitle,
  editingChronicleContent,
  setEditingChronicleContent,
  savingMemoryTables,
  refreshingMemoryTables,
  savingNotes,
  summarizingSession,
  notePersonaDraft,
  setNotePersonaDraft,
  noteUserNameOverrideDraft,
  setNoteUserNameOverrideDraft,
  noteDepthDraft,
  setNoteDepthDraft,
  noteRoleDraft,
  setNoteRoleDraft,
  noteAuthorDraft,
  setNoteAuthorDraft,
  noteSummaryDraft,
  setNoteSummaryDraft,
  onClose,
  onOpenCodexSection,
  onUpdateMemoryTables,
  onRefreshMemoryTables,
  onArchiveBatch,
  onConsolidateChronicles,
  onToggleChronicleHide,
  onSaveChronicleEdit,
  onPromoteChronicle,
  onDeleteChronicle,
  onSummarizeCurrentSession,
  onSaveStoryNotes,
  personaAnalyzerRunning,
  personaAnalyzerSaving,
  onUpdatePersonaAnalyzer,
  onRunPersonaAnalyzer,
  onUpdatePersonaDossierEntry,
  onShowNotice,
}) => {
  const activePersonaBranchState = resolveActiveBranchPersonaState(activeSession);
  const enabledPersonaDossierCount = (activePersonaBranchState?.entries ?? []).filter(
    (e) => e.enabled,
  ).length;

  return (
    <aside
      className={`grimoire-sheet theater-subpanel absolute right-3 top-[52px] bottom-3 z-40 max-w-[94vw] flex flex-col text-[#2F2418] overflow-hidden transition-[width] duration-200 ${
        notesTab === "tables" ? "w-[580px]" : notesTab === "analyzer" ? "w-[560px]" : "w-[436px]"
      }`}
    >
      <div className="flex items-center justify-between border-b border-[#D8C29B] bg-[#F4E9D6]/65 px-4 py-2.5">
        <div>
          <div
            style={{ fontFamily: "var(--font-display)" }}
            className="text-[14px] font-semibold tracking-[0.06em] text-[#332418]"
          >
            ✦ 剧情备忘与长篇卷宗
          </div>
          <div className="text-[10.5px] text-[#7D6A50]">
            仅对当前篇章生效 · 批量归档隐藏保缓存 · 结构化记忆表册
          </div>
        </div>
        <button
          type="button"
          onClick={onClose}
          className="px-1.5 py-0.5 text-[12px] text-[#7D6A50] hover:text-[#2F2418] cursor-pointer"
        >
          ✕
        </button>
      </div>

      <div className="grimoire-subtab-bar px-4 pt-1.5 bg-[#F8F1E2]/75">
        <button
          type="button"
          onClick={() => setNotesTab("chronicles")}
          className={`grimoire-subtab ${notesTab === "chronicles" ? "active" : ""}`}
        >
          ✦ 卷宗压缩 ({branchChronicleStats.onBranch.length})
        </button>
        <button
          type="button"
          onClick={() => setNotesTab("tables")}
          className={`grimoire-subtab ${notesTab === "tables" ? "active" : ""}`}
        >
          ▤ 记忆表册
          {activeSession.memoryTableEnabled
            ? ` (${(activeSession.memoryTables ?? []).reduce((a, t) => a + t.rows.length, 0)})`
            : ""}
        </button>
        <button
          type="button"
          onClick={() => setNotesTab("persona")}
          className={`grimoire-subtab ${notesTab === "persona" ? "active" : ""}`}
        >
          ◆ 人设 · 作者注
        </button>
        <button
          type="button"
          data-testid="notes-tab-analyzer"
          onClick={() => setNotesTab("analyzer")}
          className={`grimoire-subtab ${notesTab === "analyzer" ? "active" : ""}`}
        >
          <span>动态人设</span>
          {enabledPersonaDossierCount > 0 ? (
            <span className="tabular-nums">({enabledPersonaDossierCount})</span>
          ) : null}
          {personaAnalyzerRunning && (
            <span
              className="h-1.5 w-1.5 rounded-full bg-current animate-pulse"
              aria-hidden="true"
            />
          )}
        </button>
      </div>

      {notesTab === "analyzer" ? (
        <TheaterPersonaAnalyzerPanel
          activeSession={activeSession}
          availableModelGroups={availableModelGroups}
          running={personaAnalyzerRunning}
          saving={personaAnalyzerSaving}
          onUpdateAnalyzer={onUpdatePersonaAnalyzer}
          onRunAnalyzer={onRunPersonaAnalyzer}
          onUpdateDossierEntry={onUpdatePersonaDossierEntry}
          onShowNotice={onShowNotice}
        />
      ) : notesTab === "tables" ? (
        <TheaterMemoryLedgerPanel
          tables={activeSession.memoryTables ?? []}
          enabled={Boolean(activeSession.memoryTableEnabled)}
          autoExtract={activeSession.memoryTableAutoExtract ?? true}
          updateMode={
            activeSession.memoryTableUpdateMode ??
            (activeSession.memoryTableAutoExtract === false ? "manual" : "sidecar")
          }
          busy={savingMemoryTables}
          refreshing={refreshingMemoryTables}
          onUpdate={onUpdateMemoryTables}
          onRefreshWithAi={onRefreshMemoryTables}
        />
      ) : notesTab === "chronicles" ? (
        <div className="flex-1 min-h-0 overflow-y-auto space-y-4 p-4 text-[12px]">
          <div className="border-b border-[#DECBA8] pb-3 space-y-2.5">
            <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-[#5D4A35]">
              <span>
                本分支共 <strong className="font-mono text-[#2F231D]">{totalPages}</strong> 幕 ·
                已归档隐藏{" "}
                <strong className="font-mono text-[#38487E]">
                  {branchChronicleStats.hiddenCount}
                </strong>{" "}
                幕 · 活跃原文{" "}
                <strong className="font-mono text-[#8E3535]">
                  {branchChronicleStats.unarchivedCount}
                </strong>{" "}
                幕
              </span>
            </div>

            {branchChronicleStats.archiveRecommended && (
              <div className="border-l-2 border-[#8E3535] bg-[#F4E6D8]/70 px-2.5 py-1.5 text-[11px] text-[#6E262E]">
                未归档原文已达批次水位，建议点击下方「批量归档」锁入卷宗，保持前端 Prompt 静止以维持高缓存命中。
              </div>
            )}

            <div className="flex flex-wrap items-center gap-2">
              <GrimoireButton
                variant="seal"
                size="sm"
                disabled={archivingBatch || sending || branchChronicleStats.nextBatchCount < 1}
                onClick={() => void onArchiveBatch()}
                title="将最早一批未归档旧幕压成锁定「小总结」并隐藏其原文"
              >
                {archivingBatch
                  ? "正在编纂卷宗…"
                  : branchChronicleStats.nextBatchCount > 0
                    ? `✦ 批量归档前 ${branchChronicleStats.nextBatchCount} 幕（小总结）`
                    : `保留最近 ${compactionDraft.keepRecentRawChapters} 幕内暂无需归档`}
              </GrimoireButton>
              <GrimoireButton
                variant="parchment"
                size="sm"
                disabled={
                  consolidatingChronicles || sending || branchChronicleStats.activeSmallCount < 2
                }
                onClick={() => void onConsolidateChronicles()}
                title="当本分支积累 ≥2 条小总结时，可合并压缩为一条阶段大总结"
              >
                {consolidatingChronicles
                  ? "合并大总结中…"
                  : `✦ 合并大总结 (${branchChronicleStats.activeSmallCount})`}
              </GrimoireButton>
            </div>
          </div>

          <div className="space-y-2.5">
            <div className="grimoire-section-rule justify-between">
              <span>当前分支已锁定卷宗</span>
              <span className="font-normal text-[10px] text-[#8A7455]">
                回退分岔自动隔离不同时间线
              </span>
            </div>

            {branchChronicleStats.onBranch.length === 0 ? (
              <div className="border border-dashed border-[#D6C19B] bg-[#FBF6EA]/70 px-3 py-4 text-center text-[11px] leading-relaxed text-[#7F6B51]">
                暂无归档卷宗。长对话超过{" "}
                <span className="font-mono">
                  {compactionDraft.keepRecentRawChapters + compactionDraft.archiveBatchSize}
                </span>{" "}
                幕时，批量压成「小总结」并隐藏旧原文，即可长篇不失忆且保住云端 Prompt Cache。
              </div>
            ) : (
              <div className="divide-y divide-[#E2D0B0]/85 border-y border-[#D8C29B]/80">
                {branchChronicleStats.onBranch.map((entry) => {
                  const isEditing = editingChronicleId === entry.id;
                  return (
                    <div key={entry.id} className="py-2.5 space-y-1.5">
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex min-w-0 items-center gap-1.5">
                          <span
                            className={`grimoire-stamp shrink-0 ${
                              entry.tier === "grand" ? "" : "indigo"
                            }`}
                          >
                            {entry.tier === "grand" ? "大总结" : "小总结"}
                          </span>
                          <span className="truncate font-semibold text-[#2F231D]">
                            {entry.title}
                          </span>
                          {entry.coveredNodeIds.length > 0 && (
                            <span className="shrink-0 font-mono text-[10px] text-[#8C7554]">
                              {entry.coveredNodeIds.length} 幕
                            </span>
                          )}
                        </div>
                        <div className="flex shrink-0 items-center gap-1.5 text-[10.5px]">
                          <button
                            type="button"
                            onClick={() => void onToggleChronicleHide(entry)}
                            className={`cursor-pointer px-1.5 py-0.5 border text-[10px] ${
                              entry.hideCoveredTurns
                                ? "border-[#38487E]/45 bg-[#38487E]/10 text-[#2E3C6C]"
                                : "border-[#C5A265]/45 bg-[#F5ECD9] text-[#7D6648]"
                            }`}
                            title="切换是否对模型隐藏该卷宗覆盖的原始楼层（仅影响上下文，不影响翻书回看）"
                          >
                            {entry.hideCoveredTurns ? "已隐藏原文" : "保留原文"}
                          </button>
                        </div>
                      </div>

                      {isEditing ? (
                        <div className="space-y-2 pt-1">
                          <input
                            type="text"
                            value={editingChronicleTitle}
                            onChange={(e) => setEditingChronicleTitle(e.target.value)}
                            className="grimoire-ledger-input !text-[11.5px]"
                          />
                          <textarea
                            rows={5}
                            value={editingChronicleContent}
                            onChange={(e) => setEditingChronicleContent(e.target.value)}
                            className="grimoire-ledger-area font-serif !text-[11.5px] resize-y"
                          />
                          <div className="flex justify-end gap-2">
                            <GrimoireButton
                              variant="subtle"
                              size="xs"
                              onClick={() => setEditingChronicleId(null)}
                            >
                              取消
                            </GrimoireButton>
                            <GrimoireButton
                              variant="seal"
                              size="xs"
                              onClick={() => void onSaveChronicleEdit()}
                            >
                              保存修订
                            </GrimoireButton>
                          </div>
                        </div>
                      ) : (
                        <>
                          <p className="font-serif text-[11.5px] leading-[1.65] text-[#463626] whitespace-pre-wrap select-text">
                            {entry.content}
                          </p>
                          <div className="flex flex-wrap items-center justify-end gap-2.5 pt-0.5 text-[10.5px]">
                            <button
                              type="button"
                              onClick={() => {
                                setEditingChronicleId(entry.id);
                                setEditingChronicleTitle(entry.title);
                                setEditingChronicleContent(entry.content);
                              }}
                              className="text-[#6E5941] hover:text-[#2F231D] cursor-pointer"
                            >
                              编辑
                            </button>
                            <button
                              type="button"
                              onClick={() => void onPromoteChronicle(entry)}
                              className="text-[#38487E] hover:underline cursor-pointer"
                              title="将此段重要剧情固化为当前角色卡的记忆世界书词条"
                            >
                              固化至世界书
                            </button>
                            <button
                              type="button"
                              onClick={() => void onDeleteChronicle(entry)}
                              className="text-[#9E3B49] hover:underline cursor-pointer"
                              title="删除该卷宗并恢复其覆盖的原始幕次进入上下文"
                            >
                              撤销归档
                            </button>
                          </div>
                        </>
                      )}
                    </div>
                  );
                })}
              </div>
            )}
          </div>

          <div className="space-y-2.5 border-t border-[#DECBA8] pt-3">
            <div className="grimoire-section-rule">
              <span>压缩策略与专用书记官模型</span>
            </div>

            <div className="space-y-2">
              <div className="flex items-start gap-2">
                <GrimoireCheckbox
                  checked={compactionDraft.pruneOldStatusBlocks}
                  onChange={(checked) =>
                    setCompactionDraft((prev) => ({ ...prev, pruneOldStatusBlocks: checked }))
                  }
                  ariaLabel="历史旧状态块自动减脂"
                  className="mt-0.5 shrink-0"
                />
                <button
                  type="button"
                  onClick={() =>
                    setCompactionDraft((prev) => ({
                      ...prev,
                      pruneOldStatusBlocks: !prev.pruneOldStatusBlocks,
                    }))
                  }
                  className="text-left text-[11.5px] leading-snug text-[#3E2F20] cursor-pointer"
                >
                  历史旧 <code className="font-mono text-[10.5px]">[STATUS]</code> 自动减脂
                  <span className="ml-1 text-[10.5px] text-[#836C4E]">
                    （仅保留最新 {compactionDraft.keepRecentStatusTurns} 轮状态块）
                  </span>
                </button>
              </div>
              <div className="flex items-start gap-2">
                <GrimoireCheckbox
                  checked={compactionDraft.autoArchiveEnabled}
                  onChange={(checked) =>
                    setCompactionDraft((prev) => ({ ...prev, autoArchiveEnabled: checked }))
                  }
                  ariaLabel="满批次后后台自动归档"
                  className="mt-0.5 shrink-0"
                />
                <button
                  type="button"
                  onClick={() =>
                    setCompactionDraft((prev) => ({
                      ...prev,
                      autoArchiveEnabled: !prev.autoArchiveEnabled,
                    }))
                  }
                  className="text-left text-[11.5px] leading-snug text-[#3E2F20] cursor-pointer"
                >
                  满批次后后台自动归档
                  <span className="ml-1 text-[10.5px] text-[#836C4E]">
                    （默认关闭，开启后每满一批异步压卷）
                  </span>
                </button>
              </div>
              <div className="flex items-start gap-2">
                <GrimoireCheckbox
                  checked={compactionDraft.historyRagEnabled ?? true}
                  onChange={(checked) =>
                    setCompactionDraft((prev) => ({ ...prev, historyRagEnabled: checked }))
                  }
                  ariaLabel="远古剧情精准召回 (本分支历史 RAG)"
                  className="mt-0.5 shrink-0"
                />
                <button
                  type="button"
                  onClick={() =>
                    setCompactionDraft((prev) => ({
                      ...prev,
                      historyRagEnabled: !(prev.historyRagEnabled ?? true),
                    }))
                  }
                  className="text-left text-[11.5px] leading-snug text-[#3E2F20] cursor-pointer"
                >
                  远古剧情精准召回（本分支历史 RAG）
                  <span className="ml-1 text-[10.5px] text-[#836C4E]">
                    （自动检索已归档与窗口外原文片段，严格不跨分支）
                  </span>
                </button>
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-x-4 gap-y-2 text-[11px] text-[#5C4934]">
              <label className="inline-flex items-center gap-1.5">
                <span>每批归档</span>
                <input
                  type="number"
                  min={3}
                  max={50}
                  value={compactionDraft.archiveBatchSize}
                  onChange={(e) =>
                    setCompactionDraft((prev) => ({
                      ...prev,
                      archiveBatchSize: Math.max(3, Math.min(50, Number(e.target.value) || 10)),
                    }))
                  }
                  className="grimoire-ledger-input !w-12 !px-1 !py-0.5 text-center font-mono !text-[11px]"
                />
                <span>幕</span>
              </label>
              <label className="inline-flex items-center gap-1.5">
                <span>保留原文</span>
                <input
                  type="number"
                  min={2}
                  max={40}
                  value={compactionDraft.keepRecentRawChapters}
                  onChange={(e) =>
                    setCompactionDraft((prev) => ({
                      ...prev,
                      keepRecentRawChapters: Math.max(2, Math.min(40, Number(e.target.value) || 6)),
                    }))
                  }
                  className="grimoire-ledger-input !w-12 !px-1 !py-0.5 text-center font-mono !text-[11px]"
                />
                <span>幕</span>
              </label>
              <label className="inline-flex items-center gap-1.5">
                <span>状态留存</span>
                <input
                  type="number"
                  min={0}
                  max={12}
                  value={compactionDraft.keepRecentStatusTurns}
                  onChange={(e) =>
                    setCompactionDraft((prev) => ({
                      ...prev,
                      keepRecentStatusTurns: Math.max(0, Math.min(12, Number(e.target.value) || 0)),
                    }))
                  }
                  className="grimoire-ledger-input !w-10 !px-1 !py-0.5 text-center font-mono !text-[11px]"
                />
                <span>轮</span>
              </label>
            </div>

            <label className="block space-y-1">
              <span className="text-[11px] text-[#6E5941]">
                专用摘要模型（可选，推荐便宜快速模型如 Flash）
              </span>
              <select
                value={
                  compactionDraft.summaryProvider && compactionDraft.summaryModel
                    ? `${compactionDraft.summaryProvider}::${compactionDraft.summaryModel}`
                    : ""
                }
                onChange={(e) => {
                  const v = e.target.value;
                  if (!v) {
                    setCompactionDraft((prev) => ({
                      ...prev,
                      summaryProvider: null,
                      summaryModel: null,
                    }));
                    return;
                  }
                  const idx = v.indexOf("::");
                  if (idx > 0) {
                    setCompactionDraft((prev) => ({
                      ...prev,
                      summaryProvider: v.slice(0, idx),
                      summaryModel: v.slice(idx + 2),
                    }));
                  }
                }}
                className="grimoire-ledger-input !text-[11.5px]"
              >
                <option value="">跟随当前篇章主模型（{effectiveModel || "默认"}）</option>
                {availableModelGroups.map((g) => (
                  <optgroup key={g.provider} label={g.provider}>
                    {g.models.map((m) => (
                      <option key={`${g.provider}::${m}`} value={`${g.provider}::${m}`}>
                        {g.provider} · {m}
                      </option>
                    ))}
                  </optgroup>
                ))}
              </select>
            </label>
          </div>
        </div>
      ) : (
        <div className="flex-1 min-h-0 overflow-y-auto space-y-5 p-4 text-[12px]">
          <div className="space-y-2">
            <div className="grimoire-section-rule justify-between">
              <div className="flex items-center gap-2">
                <span>I</span>
                <label>
                  玩家人设（<code className="font-mono text-[10.5px]">{"{{user}}"}</code>）
                </label>
              </div>
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  onOpenCodexSection("personas");
                }}
                className="text-[10.5px] font-normal text-[#7A2A34] hover:underline cursor-pointer"
              >
                管理人设档案 →
              </button>
            </div>
            <select
              value={notePersonaDraft}
              onChange={(e) => setNotePersonaDraft(e.target.value)}
              className="grimoire-ledger-input !text-[12px]"
            >
              <option value="">
                跟随全局默认（
                {theaterSnapshot?.personas?.find(
                  (p) => p.id === theaterSnapshot?.defaultPersonaId,
                )?.name ?? "旅人"}
                ）
              </option>
              <option value={THEATER_PERSONA_CARD_NATIVE_ID}>
                ✦ 跟随卡内自带身份（不注入外部人设描述）
              </option>
              {(theaterSnapshot?.personas ?? []).map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                  {p.description.trim() ? ` · ${p.description.trim().slice(0, 18)}` : ""}
                </option>
              ))}
            </select>
            {notePersonaDraft === THEATER_PERSONA_CARD_NATIVE_ID && (
              <p className="text-[10.5px] leading-relaxed text-[#7A5B3A] bg-[#F4EAD8]/75 border border-[#C9B38C]/50 rounded-[3px] px-2.5 py-1.5">
                已关闭外部人设描述注入，本篇完全遵循角色卡与世界书自带的主角身份；保存后该卡下次新开篇章将自动沿用此设定。
              </p>
            )}
            <div className="space-y-1 pt-0.5">
              <div className="flex items-center justify-between text-[10.5px] text-[#6E5B45]">
                <span>
                  本篇称呼覆盖（替换{" "}
                  <code className="font-mono text-[10px]">{"{{user}}"}</code>，留空沿用上方人设名）
                </span>
                <span className="text-[10px] text-[#8E775E]">按卡记忆</span>
              </div>
              <input
                type="text"
                value={noteUserNameOverrideDraft}
                onChange={(e) => setNoteUserNameOverrideDraft(e.target.value)}
                placeholder={`留空沿用当前称呼（如：${
                  theaterSnapshot?.personas?.find(
                    (p) =>
                      p.id ===
                      (notePersonaDraft && notePersonaDraft !== THEATER_PERSONA_CARD_NATIVE_ID
                        ? notePersonaDraft
                        : theaterSnapshot?.defaultPersonaId),
                  )?.name ?? "旅人"
                }）`}
                className="grimoire-ledger-input !text-[12px]"
              />
            </div>
          </div>

          <div className="space-y-2">
            <div className="grimoire-section-rule justify-between">
              <div className="flex items-center gap-2">
                <span>II</span>
                <span>作者注释（Author&apos;s Note）</span>
              </div>
              <div className="flex items-center gap-1.5 font-normal text-[10.5px] text-[#6E5B45]">
                <span>@D</span>
                <input
                  type="number"
                  min={0}
                  max={24}
                  value={noteDepthDraft}
                  onChange={(e) =>
                    setNoteDepthDraft(Math.max(0, Math.min(24, Number(e.target.value) || 0)))
                  }
                  className="grimoire-ledger-input !w-10 !px-1 !py-0.5 text-center font-mono !text-[11px]"
                  title="插入深度：0=最新消息之后，4=倒数第4条消息前（推荐 2~4）"
                />
                <select
                  value={noteRoleDraft}
                  onChange={(e) =>
                    setNoteRoleDraft(e.target.value as "system" | "user" | "assistant")
                  }
                  className="grimoire-ledger-input !w-auto !px-1 !py-0.5 !text-[10.5px]"
                >
                  <option value="system">System</option>
                  <option value="user">User</option>
                  <option value="assistant">Assistant</option>
                </select>
              </div>
            </div>
            <textarea
              rows={4}
              value={noteAuthorDraft}
              onChange={(e) => setNoteAuthorDraft(e.target.value)}
              placeholder="例如：本幕保持黄昏细雨的细腻抒情笔调；强调角色克制中的暗流涌动，不要急于推进结局……"
              className="grimoire-ledger-area font-serif resize-y"
            />
            <div className="text-[10px] leading-snug text-[#8C7554]">
              自动插入倒数第 {noteDepthDraft} 条消息之前（推荐 @D2~@D4），用于稳住当前文风、节奏或短期伏笔，支持 CBS 宏。
            </div>
          </div>

          <div className="space-y-2">
            <div className="grimoire-section-rule justify-between">
              <div className="flex items-center gap-2">
                <span>III</span>
                <span>自由手记 / 补充前情</span>
              </div>
              <GrimoireButton
                variant="parchment"
                size="xs"
                disabled={summarizingSession || sending || totalPages === 0}
                onClick={() => void onSummarizeCurrentSession()}
                className="!text-[#7A2A34]"
              >
                {summarizingSession ? "提炼中…" : "✦ AI 快速提炼"}
              </GrimoireButton>
            </div>
            <textarea
              rows={6}
              value={noteSummaryDraft}
              onChange={(e) => setNoteSummaryDraft(e.target.value)}
              placeholder="随时手写补充设定、临时约定或全局提要（会与左侧「卷宗压缩」共同注入历史记录之前）。"
              className="grimoire-ledger-area font-serif resize-y"
            />
          </div>
        </div>
      )}

      {notesTab !== "tables" && (
        <div className="flex items-center justify-between gap-2 border-t border-[#D8C29B] bg-[#F4E9D6]/85 px-4 py-2.5">
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              onOpenCodexSection("inspector");
            }}
            className="theater-marginalia-btn !text-[11px] !text-[#38487E]"
          >
            拼装透视查看注入 →
          </button>
          <GrimoireButton
            variant="seal"
            size="md"
            disabled={savingNotes}
            onClick={() => void onSaveStoryNotes()}
          >
            {savingNotes ? "保存中…" : "落笔保存"}
          </GrimoireButton>
        </div>
      )}
    </aside>
  );
};
