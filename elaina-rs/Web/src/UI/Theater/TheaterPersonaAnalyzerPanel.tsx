import React, { useMemo, useRef, useState } from "react";
import {
  resolveActiveBranchPersonaState,
  type TheaterPersonaAnalyzerConfig,
  type TheaterPersonaDossierEntry,
  type TheaterPersonaDossierGroup,
  type TheaterSession,
} from "../../Service/theaterApi";
import { GrimoireButton, GrimoireCheckbox } from "../Grimoire/GrimoireControls";
import { theaterFoley } from "./theaterFoley";

const AnalyzerSparkIcon: React.FC<{ className?: string }> = ({ className = "h-3.5 w-3.5" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <path d="M8 2.25 9.45 6.55 13.75 8 9.45 9.45 8 13.75 6.55 9.45 2.25 8 6.55 6.55Z" />
  </svg>
);

const AnalyzerSpinIcon: React.FC<{ className?: string; spinning?: boolean }> = ({
  className = "h-3.5 w-3.5",
  spinning = false,
}) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={`${className} ${spinning ? "animate-spin" : ""}`}
  >
    <path d="M13 8a5 5 0 1 1-1.46-3.54" />
    <polyline points="13 3 13 6 10 6" />
  </svg>
);

const AnalyzerSlidersIcon: React.FC<{ className?: string }> = ({ className = "h-3.5 w-3.5" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <line x1="2.5" y1="4.5" x2="13.5" y2="4.5" />
    <circle cx="5.75" cy="4.5" r="1.4" />
    <line x1="2.5" y1="8.5" x2="13.5" y2="8.5" />
    <circle cx="10.25" cy="8.5" r="1.4" />
    <line x1="2.5" y1="12.5" x2="13.5" y2="12.5" />
    <circle cx="7.25" cy="12.5" r="1.4" />
  </svg>
);

const AnalyzerUploadIcon: React.FC<{ className?: string }> = ({ className = "h-3.5 w-3.5" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <path d="M8 10.75V3.25" />
    <polyline points="5 6.25 8 3.25 11 6.25" />
    <path d="M3 11.75v1a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1v-1" />
  </svg>
);

const AnalyzerDownloadIcon: React.FC<{ className?: string }> = ({ className = "h-3.5 w-3.5" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <path d="M8 3.25v7.5" />
    <polyline points="5 7.75 8 10.75 11 7.75" />
    <path d="M3 11.75v1a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1v-1" />
  </svg>
);

const AnalyzerEditIcon: React.FC<{ className?: string }> = ({ className = "h-3 w-3" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <path d="M11.25 2.75 13.25 4.75 5.5 12.5 2.75 13.25 3.5 10.5Z" />
  </svg>
);

const AnalyzerTrashIcon: React.FC<{ className?: string }> = ({ className = "h-3 w-3" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <path d="M3 4.5h10" />
    <path d="M6 4.5V3.25a.75.75 0 0 1 .75-.75h2.5a.75.75 0 0 1 .75.75V4.5" />
    <path d="M4.5 4.5 5.2 12.6a1 1 0 0 0 1 .9h3.6a1 1 0 0 0 1-.9l.7-8.1" />
  </svg>
);

const GROUP_LABELS: Record<TheaterPersonaDossierGroup, string> = {
  active: "在场",
  history: "历史",
  pinned: "固定",
};

export interface TheaterPersonaAnalyzerPanelProps {
  activeSession: TheaterSession;
  availableModelGroups: Array<{ provider: string; models: string[] }>;
  running: boolean;
  saving: boolean;
  onUpdateAnalyzer: (payload: {
    enabled?: boolean;
    config?: TheaterPersonaAnalyzerConfig;
    initDefault?: boolean;
    importRubyJson?: string;
  }) => Promise<void>;
  onRunAnalyzer: (taskId?: string) => Promise<void>;
  onUpdateDossierEntry: (payload: {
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

/**
 * Magazine-style branch-isolated Dynamic Persona Analyzer panel inside `备忘 -> 动态人设`.
 * Supports built-in universal template, RUBY JSON template import/export, @D2 KV-cache-safe
 * injection controls, per-task manual execution, and inline dossier card editing.
 */
export const TheaterPersonaAnalyzerPanel: React.FC<TheaterPersonaAnalyzerPanelProps> = ({
  activeSession,
  availableModelGroups,
  running,
  saving,
  onUpdateAnalyzer,
  onRunAnalyzer,
  onUpdateDossierEntry,
  onShowNotice,
}) => {
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [rubyPasteOpen, setRubyPasteOpen] = useState(false);
  const [rubyJsonDraft, setRubyJsonDraft] = useState("");
  const [groupFilter, setGroupFilter] = useState<"all" | TheaterPersonaDossierGroup>("all");
  const [editingEntryId, setEditingEntryId] = useState<string | null>(null);
  const [editTitle, setEditTitle] = useState("");
  const [editContent, setEditContent] = useState("");
  const [editKeywords, setEditKeywords] = useState("");
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  const enabled = Boolean(activeSession.personaAnalyzerEnabled);
  const config = activeSession.personaAnalyzerConfig ?? null;
  const branchState = useMemo(
    () => resolveActiveBranchPersonaState(activeSession),
    [activeSession],
  );
  const allEntries = branchState?.entries ?? [];

  const filteredEntries = useMemo(() => {
    if (groupFilter === "all") return allEntries;
    return allEntries.filter((e) => e.group === groupFilter);
  }, [allEntries, groupFilter]);

  const groupCounts = useMemo(() => {
    const counts = { all: allEntries.length, active: 0, history: 0, pinned: 0 };
    for (const e of allEntries) {
      if (e.group === "active") counts.active += 1;
      else if (e.group === "history") counts.history += 1;
      else if (e.group === "pinned") counts.pinned += 1;
    }
    return counts;
  }, [allEntries]);

  const selectedModelValue =
    config?.providerOverride && config?.modelOverride
      ? `${config.providerOverride}::${config.modelOverride}`
      : "";

  const handlePatchConfig = (patch: Partial<TheaterPersonaAnalyzerConfig>) => {
    if (!config) return;
    void onUpdateAnalyzer({
      config: { ...config, ...patch },
    });
  };

  const handleImportRubyFile = async (files: FileList | null) => {
    const file = files?.[0];
    if (!file) return;
    try {
      const text = await file.text();
      if (!text.trim()) {
        onShowNotice("所选 RUBY 模板文件为空");
        return;
      }
      await onUpdateAnalyzer({ importRubyJson: text });
      setRubyPasteOpen(false);
      setRubyJsonDraft("");
    } catch (err) {
      onShowNotice(`读取 RUBY 模板失败：${String(err)}`);
    } finally {
      if (fileInputRef.current) fileInputRef.current.value = "";
    }
  };

  const handleExportConfig = () => {
    if (!config) {
      onShowNotice("当前尚未初始化动态人设模板");
      return;
    }
    try {
      const blob = new Blob([JSON.stringify(config, null, 2)], {
        type: "application/json;charset=utf-8",
      });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `elaina-persona-analyzer-${activeSession.id}.json`;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      URL.revokeObjectURL(url);
      onShowNotice("已导出当前动态人设配置 JSON");
    } catch (err) {
      onShowNotice(`导出配置失败：${String(err)}`);
    }
  };

  const startEditEntry = (entry: TheaterPersonaDossierEntry) => {
    setEditingEntryId(entry.id);
    setEditTitle(entry.title);
    setEditContent(entry.content);
    setEditKeywords(entry.extraKeys.join(", "));
  };

  const commitEditEntry = async (entryId: string) => {
    const extraKeys = editKeywords
      .split(/[,，\n]/)
      .map((s) => s.trim())
      .filter(Boolean);
    await onUpdateDossierEntry({
      entryId,
      title: editTitle.trim(),
      content: editContent.trim(),
      extraKeys,
    });
    setEditingEntryId(null);
  };

  return (
    <div
      data-testid="persona-analyzer-panel"
      className="flex-1 min-h-0 overflow-y-auto space-y-3.5 p-4 text-[12px]"
    >
      {/* Header Controls & Status Strip */}
      <div className="space-y-2.5 border-b border-[#DECBA8] pb-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <label className="inline-flex items-center gap-2 cursor-pointer">
            <GrimoireCheckbox
              checked={enabled}
              disabled={saving}
              ariaLabel="启用动态人设分析"
              onChange={(next) => {
                theaterFoley.playClick("soft");
                void onUpdateAnalyzer({
                  enabled: next,
                  ...(next && !config ? { initDefault: true } : {}),
                });
              }}
            />
            <span className="font-semibold text-[12.5px] text-[#2F231D]">
              启用动态人设分析
            </span>
          </label>

          <div className="flex items-center gap-1.5">
            <GrimoireButton
              variant="seal"
              size="sm"
              disabled={running || saving}
              onClick={() => {
                theaterFoley.playClick("brass");
                void onRunAnalyzer();
              }}
              title="立即按当前分支增量剧情执行所有已启用分析任务"
            >
              <span className="inline-flex items-center gap-1.5">
                <AnalyzerSpinIcon spinning={running} className="h-3 w-3" />
                <span>{running ? "分析中…" : "立即分析"}</span>
              </span>
            </GrimoireButton>
            <GrimoireButton
              variant="parchment"
              size="sm"
              aria-expanded={settingsOpen}
              onClick={() => {
                theaterFoley.playClick("soft");
                setSettingsOpen((v) => !v);
              }}
            >
              <span className="inline-flex items-center gap-1">
                <AnalyzerSlidersIcon className="h-3 w-3" />
                <span>设置 &amp; 模板</span>
              </span>
            </GrimoireButton>
          </div>
        </div>

        {/* Plain-language auto-run status line (technical options live inside 设置 & 模板) */}
        <div className="text-[11px] text-[#6E5C48]">
          {enabled
            ? `已开启 · 每 ${config?.cycleLength ?? 4} 幕在后台自动更新角色心理与关系档案（不打断前台对话），细节可在「设置 & 模板」调整。`
            : `已关闭 · 开启后每 ${config?.cycleLength ?? 4} 幕会在后台自动追踪角色心理与关系变化，平时无需手动操作。`}
        </div>

        {branchState?.lastError && (
          <div className="rounded-lg border border-[#9E3B49]/40 bg-[#9E3B49]/10 px-2.5 py-1.5 text-[11px] text-[#7A2A34]">
            最近分析异常：{branchState.lastError}
          </div>
        )}
      </div>

      {/* Collapsible Settings & RUBY Template Import/Export */}
      {settingsOpen && (
        <div
          data-testid="persona-analyzer-settings"
          className="space-y-3 rounded-xl border border-[#D4BD95]/85 bg-[#FBF6EA]/85 p-3"
        >
          <div className="grid grid-cols-2 gap-2.5">
            <label className="block space-y-1">
              <span className="text-[11px] font-medium text-[#5D4A35]">分析周期（幕）</span>
              <input
                type="number"
                min={2}
                max={30}
                disabled={!config || saving}
                value={config?.cycleLength ?? 4}
                onChange={(e) => {
                  const val = Math.max(2, Math.min(30, Number(e.target.value) || 4));
                  handlePatchConfig({ cycleLength: val });
                }}
                className="grimoire-ledger-input w-full !py-1 text-[11.5px] tabular-nums"
              />
            </label>

            <label className="block space-y-1">
              <span className="text-[11px] font-medium text-[#5D4A35]">后台副模型</span>
              <select
                disabled={!config || saving}
                value={selectedModelValue}
                onChange={(e) => {
                  const raw = e.target.value;
                  if (!raw) {
                    handlePatchConfig({ providerOverride: null, modelOverride: null });
                    return;
                  }
                  const [prov, ...rest] = raw.split("::");
                  handlePatchConfig({
                    providerOverride: prov || null,
                    modelOverride: rest.join("::") || null,
                  });
                }}
                className="grimoire-ledger-input w-full !py-1 text-[11.5px]"
              >
                <option value="">跟随默认副模型</option>
                {availableModelGroups.map((g) => (
                  <optgroup key={g.provider} label={g.provider}>
                    {g.models.map((m) => (
                      <option key={`${g.provider}::${m}`} value={`${g.provider}::${m}`}>
                        {m}
                      </option>
                    ))}
                  </optgroup>
                ))}
              </select>
            </label>
          </div>

          <div className="flex flex-wrap items-center gap-4 pt-0.5">
            <label className="inline-flex items-center gap-1.5 cursor-pointer text-[11.5px] text-[#3B2E24]">
              <GrimoireCheckbox
                checked={config?.useKvSafeDepth ?? true}
                disabled={!config || saving}
                ariaLabel="@D2 保护 KV 缓存"
                onChange={(checked) => handlePatchConfig({ useKvSafeDepth: checked })}
              />
              <span>@D2 保护 KV 缓存</span>
            </label>
            <label className="inline-flex items-center gap-1.5 cursor-pointer text-[11.5px] text-[#3B2E24]">
              <GrimoireCheckbox
                checked={config?.sanitizeCliches ?? true}
                disabled={!config || saving}
                ariaLabel="分析结果机械去八股"
                onChange={(checked) => handlePatchConfig({ sanitizeCliches: checked })}
              />
              <span>分析结果机械去八股</span>
            </label>
          </div>

          {/* RUBY Import / Export Actions */}
          <div className="space-y-2 border-t border-[#DECBA8]/70 pt-2.5">
            <div className="flex items-center justify-between gap-2 text-[11px] text-[#5D4A35]">
              <span>当前模板来源</span>
              <span className="grimoire-stamp !py-0 !text-[10.5px]">
                {config?.sourceLabel?.toUpperCase().includes("RUBY") ? "RUBY 模板" : "通用模板"}
              </span>
            </div>
            <div className="flex flex-wrap items-center gap-1.5">
              <input
                ref={fileInputRef}
                type="file"
                accept=".json,application/json"
                className="hidden"
                onChange={(e) => void handleImportRubyFile(e.target.files)}
              />
              <GrimoireButton
                variant="parchment"
                size="xs"
                disabled={saving}
                onClick={() => fileInputRef.current?.click()}
              >
                <span className="inline-flex items-center gap-1">
                  <AnalyzerUploadIcon className="h-3 w-3" />
                  <span>导入 RUBY 文件</span>
                </span>
              </GrimoireButton>
              <GrimoireButton
                variant="parchment"
                size="xs"
                disabled={saving}
                onClick={() => setRubyPasteOpen((v) => !v)}
              >
                导入 RUBY JSON
              </GrimoireButton>
              <GrimoireButton
                variant="parchment"
                size="xs"
                disabled={!config}
                onClick={handleExportConfig}
              >
                <span className="inline-flex items-center gap-1">
                  <AnalyzerDownloadIcon className="h-3 w-3" />
                  <span>导出配置 JSON</span>
                </span>
              </GrimoireButton>
              <GrimoireButton
                variant="parchment"
                size="xs"
                disabled={saving}
                onClick={() => {
                  theaterFoley.playClick("soft");
                  void onUpdateAnalyzer({ initDefault: true });
                }}
              >
                重置通用默认模板
              </GrimoireButton>
            </div>

            {rubyPasteOpen && (
              <div className="space-y-1.5">
                <textarea
                  rows={4}
                  value={rubyJsonDraft}
                  onChange={(e) => setRubyJsonDraft(e.target.value)}
                  aria-label="粘贴 RUBY JSON 模板"
                  placeholder="粘贴 RUBY 扩展预设 JSON 或角色卡 extensions.RubyAnalyzer JSON…"
                  className="grimoire-ledger-area w-full p-2 font-mono text-[11px]"
                />
                <div className="flex items-center justify-end gap-1.5">
                  <GrimoireButton
                    variant="parchment"
                    size="xs"
                    onClick={() => {
                      setRubyPasteOpen(false);
                      setRubyJsonDraft("");
                    }}
                  >
                    取消
                  </GrimoireButton>
                  <GrimoireButton
                    variant="seal"
                    size="xs"
                    disabled={saving || !rubyJsonDraft.trim()}
                    onClick={() => {
                      void onUpdateAnalyzer({ importRubyJson: rubyJsonDraft }).then(() => {
                        setRubyPasteOpen(false);
                        setRubyJsonDraft("");
                      });
                    }}
                  >
                    确认导入
                  </GrimoireButton>
                </div>
              </div>
            )}
          </div>

          {/* Configured Tasks Summary */}
          {config && config.tasks.length > 0 && (
            <div className="space-y-1.5 border-t border-[#DECBA8]/70 pt-2.5">
              <div className="text-[11px] font-semibold text-[#5D4A35]">
                分析任务列表 ({config.tasks.length})
              </div>
              <div className="space-y-1.5">
                {config.tasks.map((task) => (
                  <div
                    key={task.id}
                    className="flex items-center justify-between gap-2 rounded-lg border border-[#DECBA8]/70 bg-[#FFFDF8]/75 px-2.5 py-1.5 text-[11px]"
                  >
                    <div className="min-w-0 flex-1">
                      <label className="inline-flex items-center gap-1.5 cursor-pointer max-w-full">
                        <GrimoireCheckbox
                          checked={task.enabled}
                          disabled={saving}
                          ariaLabel={task.displayName || task.outputKey || task.id}
                          onChange={(checked) => {
                            const nextTasks = config.tasks.map((t) =>
                              t.id === task.id ? { ...t, enabled: checked } : t,
                            );
                            handlePatchConfig({ tasks: nextTasks });
                          }}
                        />
                        <span className="truncate font-medium text-[#2F231D]">
                          {task.displayName || task.outputKey || task.id}
                        </span>
                      </label>
                      <div className="mt-0.5 pl-5 text-[10px] text-[#7D6A50] truncate">
                        {task.manualOnly
                          ? "仅手动触发"
                          : `周期位 ${task.cyclePositions.join("/") || "-"}`}
                        {" · "}输出条目「{task.outputKey || "动态人设档案"}」
                      </div>
                    </div>
                    <GrimoireButton
                      variant="parchment"
                      size="xs"
                      disabled={running || saving}
                      onClick={() => void onRunAnalyzer(task.id)}
                    >
                      执行
                    </GrimoireButton>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      )}

      {/* Group Filter Pills (shown only when there are multiple dossier entries) */}
      {allEntries.length > 1 && (
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-1" role="group" aria-label="档案分组筛选">
            {(
              [
                { key: "all", label: `全部 (${groupCounts.all})` },
                { key: "active", label: `在场 (${groupCounts.active})` },
                { key: "history", label: `历史 (${groupCounts.history})` },
                { key: "pinned", label: `固定 (${groupCounts.pinned})` },
              ] as const
            ).map((item) => (
              <button
                key={item.key}
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setGroupFilter(item.key);
                }}
                className={`rounded-full border px-2.5 py-0.5 text-[10.5px] transition-colors cursor-pointer ${
                  groupFilter === item.key
                    ? "border-[#8E3535]/60 bg-[#9E3B49]/12 font-semibold text-[#7A2A34]"
                    : "border-[#C5A265]/45 bg-[#FBF6EA]/75 text-[#6B5741] hover:border-[#9E3B49]/45"
                }`}
              >
                {item.label}
              </button>
            ))}
          </div>
          <span className="text-[10px] text-[#8A7455]">按分支隔离</span>
        </div>
      )}

      {/* Dossier Entries List or Empty State */}
      <div data-testid="persona-analyzer-dossiers" className="space-y-2.5">
        {filteredEntries.length === 0 ? (
          <div className="rounded-xl border border-dashed border-[#D6C19B] bg-[#FBF6EA]/70 px-4 py-5 text-center space-y-2.5">
            <div className="flex items-center justify-center gap-1.5 text-[12px] font-medium text-[#4A3826]">
              <AnalyzerSparkIcon className="h-3.5 w-3.5" />
              <span>
                {allEntries.length === 0
                  ? "当前分支尚无动态人设档案"
                  : `「${GROUP_LABELS[groupFilter as TheaterPersonaDossierGroup]}」分组下暂无条目`}
              </span>
            </div>
            <p className="text-[11px] leading-relaxed text-[#7F6B51]">
              后台按周期增量提炼角色心理弧光、关系推进与潜台词动机，默认注入 @D2 零破缓存。
            </p>
            {allEntries.length === 0 && (
              <div className="flex flex-wrap items-center justify-center gap-2 pt-0.5">
                {!enabled ? (
                  <GrimoireButton
                    variant="seal"
                    size="sm"
                    disabled={saving}
                    onClick={() => {
                      theaterFoley.playClick("brass");
                      void onUpdateAnalyzer({ enabled: true, initDefault: !config });
                    }}
                  >
                    启用通用动态人设模板
                  </GrimoireButton>
                ) : (
                  <GrimoireButton
                    variant="seal"
                    size="sm"
                    disabled={running || saving}
                    onClick={() => {
                      theaterFoley.playClick("brass");
                      void onRunAnalyzer();
                    }}
                  >
                    {running ? "正在生成首份分析…" : "立即生成首份分析"}
                  </GrimoireButton>
                )}
              </div>
            )}
          </div>
        ) : (
          filteredEntries.map((entry) => {
            const isEditing = editingEntryId === entry.id;
            const keywords = Array.from(
              new Set([entry.outputKey, ...entry.extraKeys].filter((k) => k?.trim())),
            );
            return (
              <article
                key={entry.id}
                data-testid="persona-dossier-card"
                className={`rounded-xl border border-[#D4BD95]/80 bg-[#FFFDF8]/88 p-3 space-y-2 transition-opacity ${
                  entry.enabled ? "" : "opacity-60"
                }`}
              >
                {isEditing ? (
                  <div className="space-y-2">
                    <input
                      type="text"
                      value={editTitle}
                      onChange={(e) => setEditTitle(e.target.value)}
                      aria-label="编辑档案标题"
                      className="grimoire-ledger-input w-full !py-1 text-[12px] font-semibold"
                    />
                    <textarea
                      rows={5}
                      value={editContent}
                      onChange={(e) => setEditContent(e.target.value)}
                      aria-label="编辑档案内容"
                      className="grimoire-ledger-area w-full p-2 font-serif text-[12px] leading-relaxed"
                    />
                    <input
                      type="text"
                      value={editKeywords}
                      onChange={(e) => setEditKeywords(e.target.value)}
                      aria-label="编辑触发关键词"
                      placeholder="额外触发关键词（逗号分隔）"
                      className="grimoire-ledger-input w-full !py-1 text-[11px]"
                    />
                    <div className="flex items-center justify-end gap-1.5">
                      <GrimoireButton
                        variant="parchment"
                        size="xs"
                        onClick={() => setEditingEntryId(null)}
                      >
                        取消
                      </GrimoireButton>
                      <GrimoireButton
                        variant="seal"
                        size="xs"
                        disabled={saving}
                        onClick={() => void commitEditEntry(entry.id)}
                      >
                        保存修改
                      </GrimoireButton>
                    </div>
                  </div>
                ) : (
                  <>
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0 flex-1 space-y-1">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <h4 className="font-semibold text-[12.5px] text-[#2F231D] truncate">
                            {entry.title || entry.outputKey}
                          </h4>
                          <span className="grimoire-stamp indigo">
                            {GROUP_LABELS[entry.group] ?? entry.group}
                          </span>
                          {entry.sanitizedHits > 0 && (
                            <span className="grimoire-stamp brass">
                              去八股 ×{entry.sanitizedHits}
                            </span>
                          )}
                        </div>
                        {keywords.length > 0 && (
                          <div className="flex flex-wrap gap-1">
                            {keywords.map((kw) => (
                              <span
                                key={`${entry.id}-kw-${kw}`}
                                className="rounded border border-[#C5A265]/40 bg-[#F4EBD7]/65 px-1.5 py-[0.5px] text-[10px] text-[#6B5334]"
                              >
                                {kw}
                              </span>
                            ))}
                          </div>
                        )}
                      </div>

                      <select
                        aria-label={`切换 ${entry.title || entry.outputKey} 分组`}
                        value={entry.group}
                        disabled={saving}
                        onChange={(e) =>
                          void onUpdateDossierEntry({
                            entryId: entry.id,
                            group: e.target.value as TheaterPersonaDossierGroup,
                          })
                        }
                        className="grimoire-ledger-input !w-auto !py-0.5 !px-1.5 text-[10.5px]"
                      >
                        <option value="active">在场</option>
                        <option value="history">历史</option>
                        <option value="pinned">固定</option>
                      </select>
                    </div>

                    <div className="whitespace-pre-wrap break-words font-serif text-[12px] leading-[1.72] text-[#3B2E24] select-text">
                      {entry.content}
                    </div>

                    <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[#E6D6B8]/70 pt-2 text-[10.5px]">
                      <div className="flex items-center gap-2">
                        <button
                          type="button"
                          disabled={saving}
                          onClick={() =>
                            void onUpdateDossierEntry({
                              entryId: entry.id,
                              enabled: !entry.enabled,
                            })
                          }
                          className={`rounded border px-1.5 py-0.5 cursor-pointer ${
                            entry.enabled
                              ? "border-[#38487E]/45 bg-[#38487E]/10 text-[#2F4176] font-medium"
                              : "border-[#C5A265]/45 text-[#7D6A50]"
                          }`}
                        >
                          {entry.enabled ? "已启用" : "已停用"}
                        </button>
                        <button
                          type="button"
                          disabled={saving}
                          onClick={() =>
                            void onUpdateDossierEntry({
                              entryId: entry.id,
                              constant: !entry.constant,
                            })
                          }
                          className={`rounded border px-1.5 py-0.5 cursor-pointer ${
                            entry.constant
                              ? "border-[#9E3B49]/45 bg-[#9E3B49]/10 text-[#7A2A34] font-medium"
                              : "border-[#C5A265]/45 text-[#7D6A50]"
                          }`}
                        >
                          {entry.constant ? "常驻注入" : "关键词触发"}
                        </button>
                      </div>

                      <div className="flex items-center gap-2 text-[#6B5741]">
                        <button
                          type="button"
                          disabled={running || saving}
                          onClick={() => void onRunAnalyzer(entry.taskId)}
                          className="inline-flex items-center gap-1 hover:text-[#7A2A34] disabled:opacity-45 cursor-pointer"
                          title="重新执行该条目对应的分析任务"
                        >
                          <AnalyzerSpinIcon spinning={running} className="h-3 w-3" />
                          <span>重跑</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => startEditEntry(entry)}
                          className="inline-flex items-center gap-1 hover:text-[#2F4176] cursor-pointer"
                        >
                          <AnalyzerEditIcon />
                          <span>编辑</span>
                        </button>
                        <button
                          type="button"
                          disabled={saving}
                          onClick={() =>
                            void onUpdateDossierEntry({
                              entryId: entry.id,
                              delete: true,
                            })
                          }
                          className="inline-flex items-center gap-1 hover:text-[#9E3B49] disabled:opacity-45 cursor-pointer"
                        >
                          <AnalyzerTrashIcon />
                          <span>删除</span>
                        </button>
                      </div>
                    </div>
                  </>
                )}
              </article>
            );
          })
        )}
      </div>
    </div>
  );
};
