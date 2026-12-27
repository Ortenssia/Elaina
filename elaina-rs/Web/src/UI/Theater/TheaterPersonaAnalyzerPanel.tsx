import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  resolveActiveBranchPersonaState,
  type TheaterPersonaAnalyzerConfig,
  type TheaterPersonaDossierEntry,
  type TheaterPersonaDossierGroup,
  type TheaterSession,
} from "../../Service/theaterApi";
import { GrimoireButton, GrimoireCheckbox } from "../Grimoire/GrimoireControls";
import { Select } from "../ui/select";
import { theaterFoley } from "./theaterFoley";
import {
  DownloadIcon,
  PencilIcon,
  RefreshCwIcon,
  SlidersIcon,
  SparklesIcon,
  Trash2Icon,
  UploadIcon,
} from "./TheaterIcons";

type ConsciousnessModeKey = "living_mind_lite" | "living_mind_deep" | "universal";

interface ConsciousnessModeOption {
  key: ConsciousnessModeKey;
  label: string;
  recommended?: boolean;
  summary: string;
}

const CONSCIOUSNESS_MODES: ConsciousnessModeOption[] = [
  {
    key: "living_mind_lite",
    label: "日常松弛",
    recommended: true,
    summary: "轻是论 · 按主要 NPC 独立建卡，提炼存在底色、知情诠释与当下动向，日常克制不戏精。",
  },
  {
    key: "living_mind_deep",
    label: "深度博弈",
    summary: "完整是论 · 按人物独立建卡（本质之是 / 在世诠释 / 为他面具 / 向未来生成）。",
  },
  {
    key: "universal",
    label: "通用 / RUBY",
    summary: "兼容通用侧写与卡内 / 外部 RUBY JSON 导入。",
  },
];

const ONTOLOGY_PRESENCE_LABELS: Record<string, string> = {
  present: "在场",
  offstage: "离场演化",
  latent: "潜在牵连",
};

const ONTOLOGY_AXES: Array<{
  key: "coreBeing" | "situationalLens" | "beingForOthers" | "becoming";
  label: string;
  tag: string;
  borderClass: string;
  labelClass: string;
}> = [
  {
    key: "coreBeing",
    label: "本质之「是」",
    tag: "稳定基底",
    borderClass: "border-l-[#38487E]",
    labelClass: "text-[#38487E]",
  },
  {
    key: "situationalLens",
    label: "在世诠释",
    tag: "知情 · 滤镜",
    borderClass: "border-l-[#B3863F]",
    labelClass: "text-[#7A541C]",
  },
  {
    key: "beingForOthers",
    label: "为他面具",
    tag: "表里 · 镜映",
    borderClass: "border-l-[#9E3B49]",
    labelClass: "text-[#7A2A34]",
  },
  {
    key: "becoming",
    label: "向未来生成",
    tag: "动向 · 临界",
    borderClass: "border-l-[#4F6D52]",
    labelClass: "text-[#3B5940]",
  },
];

type CadenceKey = "1" | "2" | "4" | "manual";

const CADENCE_OPTIONS: Array<{ key: CadenceKey; label: string; cycle?: number }> = [
  { key: "1", label: "每轮", cycle: 1 },
  { key: "2", label: "每2轮", cycle: 2 },
  { key: "4", label: "每4轮", cycle: 4 },
  { key: "manual", label: "仅手动" },
];

const GROUP_LABELS: Record<TheaterPersonaDossierGroup, string> = {
  active: "在场",
  history: "历史",
  pinned: "固定",
};

function resolveActiveMode(config: TheaterPersonaAnalyzerConfig | null): ConsciousnessModeKey {
  if (!config) return "living_mind_lite";
  const tid = (config.templateId ?? "").trim().toLowerCase();
  const src = (config.sourceLabel ?? "").trim().toLowerCase();
  if (tid === "living_mind_lite" || src === "living-mind-lite") return "living_mind_lite";
  if (tid === "living_mind_deep" || src === "living-mind-deep") return "living_mind_deep";
  return "universal";
}

function isRubySource(config: TheaterPersonaAnalyzerConfig | null): boolean {
  if (!config) return false;
  const tid = (config.templateId ?? "").trim().toLowerCase();
  const src = (config.sourceLabel ?? "").trim().toUpperCase();
  return tid === "ruby" || src.includes("RUBY");
}

function resolveActiveCadence(config: TheaterPersonaAnalyzerConfig | null): CadenceKey | null {
  if (!config) return "2";
  if (config.tasks.length > 0 && config.tasks.every((t) => t.manualOnly)) {
    return "manual";
  }
  if (config.cycleLength === 1) return "1";
  if (config.cycleLength === 2) return "2";
  if (config.cycleLength === 4) return "4";
  return null;
}

export interface TheaterPersonaAnalyzerPanelProps {
  activeSession: TheaterSession;
  availableModelGroups: Array<{ provider: string; models: string[] }>;
  running: boolean;
  saving: boolean;
  onUpdateAnalyzer: (payload: {
    enabled?: boolean;
    config?: TheaterPersonaAnalyzerConfig;
    initDefault?: boolean;
    templateId?: string;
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
 * 3-mode Consciousness Engine panel (`意识`).
 * Supports Living Mind Lite (`日常松弛`), Living Mind Deep (`深度博弈`), and Universal/RUBY
 * templates, compact cadence & sidecar model controls, @D2 zero-cache-loss bundling, and
 * branch-isolated per-card dossiers.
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

  useEffect(() => {
    if (!editingEntryId) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      setEditingEntryId(null);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [editingEntryId]);

  const enabled = Boolean(activeSession.personaAnalyzerEnabled);
  const config = activeSession.personaAnalyzerConfig ?? null;
  const branchState = useMemo(
    () => resolveActiveBranchPersonaState(activeSession),
    [activeSession],
  );
  const allEntries = branchState?.entries ?? [];

  const activeMode = resolveActiveMode(config);
  const activeModeMeta =
    CONSCIOUSNESS_MODES.find((m) => m.key === activeMode) ?? CONSCIOUSNESS_MODES[0];
  const activeCadence = resolveActiveCadence(config);
  const rubyActive = isRubySource(config);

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

  const handleSelectMode = (modeKey: ConsciousnessModeKey) => {
    if (saving) return;
    theaterFoley.playClick("soft");
    void onUpdateAnalyzer({
      templateId: modeKey,
      enabled: true,
    });
  };

  const handleSelectCadence = (option: (typeof CADENCE_OPTIONS)[number]) => {
    if (!config || saving) return;
    theaterFoley.playClick("soft");
    if (option.key === "manual") {
      handlePatchConfig({
        tasks: config.tasks.map((t) => ({ ...t, manualOnly: true })),
      });
      return;
    }
    const nextCycle = option.cycle ?? 2;
    handlePatchConfig({
      cycleLength: nextCycle,
      tasks: config.tasks.map((t) => ({
        ...t,
        manualOnly: false,
        cyclePositions: [nextCycle],
      })),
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
      onShowNotice("当前尚未初始化意识模板");
      return;
    }
    try {
      const blob = new Blob([JSON.stringify(config, null, 2)], {
        type: "application/json;charset=utf-8",
      });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `elaina-consciousness-${activeSession.id}.json`;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      URL.revokeObjectURL(url);
      onShowNotice("已导出当前意识引擎配置 JSON");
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
      className="flex-1 min-h-0 overflow-y-auto space-y-4 p-4 font-sans text-[12.5px]"
    >
      {/* Top Action Bar: Master Toggle + Run + Advanced & RUBY */}
      <div className="space-y-3 border-b border-[#DECBA8] pb-3.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <label className="inline-flex items-center gap-2 cursor-pointer">
            <GrimoireCheckbox
              checked={enabled}
              disabled={saving}
              ariaLabel="启用意识引擎"
              onChange={(next) => {
                theaterFoley.playClick("soft");
                void onUpdateAnalyzer({
                  enabled: next,
                  ...(next && !config ? { templateId: "living_mind_lite" } : {}),
                });
              }}
            />
            <span className="font-semibold text-[13.5px] text-[#2F231D]">
              启用意识引擎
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
              title="立即按当前分支增量剧情执行意识推演"
            >
              <span className="inline-flex items-center gap-1.5">
                <RefreshCwIcon
                  className={`h-3.5 w-3.5 shrink-0 ${running ? "animate-spin" : ""}`}
                />
                <span>{running ? "推演中…" : "立刻推演"}</span>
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
              <span className="inline-flex items-center gap-1.5">
                <SlidersIcon className="h-3.5 w-3.5 shrink-0" />
                <span>高级 &amp; RUBY</span>
              </span>
            </GrimoireButton>
          </div>
        </div>

        {/* 3-Mode Segmented Switcher */}
        <div className="space-y-2">
          <div
            data-testid="consciousness-mode-switcher"
            role="group"
            aria-label="意识推演模式"
            className="grid grid-cols-3 gap-1.5 rounded-lg border border-[#D4C09B] bg-[#F5ECD9] p-1"
          >
            {CONSCIOUSNESS_MODES.map((mode) => {
              const selected = activeMode === mode.key;
              return (
                <button
                  key={mode.key}
                  type="button"
                  disabled={saving}
                  aria-pressed={selected}
                  onClick={() => handleSelectMode(mode.key)}
                  className={`flex items-center justify-center gap-1 rounded-md border px-2 py-1.5 text-[12.5px] leading-tight transition-colors cursor-pointer disabled:cursor-not-allowed ${
                    selected
                      ? "border-[#38487E] bg-[#38487E] text-[#FBF7EE] font-semibold"
                      : "border-transparent bg-transparent text-[#5D4A35] hover:bg-[#FFFDF8] hover:text-[#2F231D]"
                  }`}
                >
                  <span className="truncate">{mode.label}</span>
                  {mode.recommended && (
                    <span
                      className={`shrink-0 rounded-full px-1.5 py-0.5 text-[12px] leading-none ${
                        selected
                          ? "border border-[#FBF7EE]/40 text-[#FBF7EE]"
                          : "bg-[#EEF1F8] text-[#38487E]"
                      }`}
                    >
                      推荐
                    </span>
                  )}
                  {mode.key === "universal" && rubyActive && !selected && (
                    <span className="shrink-0 rounded-full bg-[#F8E7E2] px-1.5 py-0.5 text-[12px] leading-none text-[#7A2A34]">
                      RUBY
                    </span>
                  )}
                </button>
              );
            })}
          </div>

          <p className="text-[12px] leading-relaxed text-[#5D4A35]">
            {activeModeMeta.summary}
          </p>
        </div>

        {/* Compact Cadence & Sidecar Model Strip */}
        <div className="grid grid-cols-1 gap-2.5 rounded-lg border border-[#D8C29B] bg-[#FBF6EA] p-2.5 sm:grid-cols-[minmax(0,1fr)_minmax(0,180px)] sm:items-end">
          <div className="space-y-1.5 min-w-0">
            <div className="flex items-center justify-between gap-2 text-[12px] font-medium text-[#5D4A35]">
              <span>更新节奏</span>
              {activeCadence === null && config && (
                <span className="font-mono text-[12px] text-[#7D6A50]">
                  每 {config.cycleLength} 轮
                </span>
              )}
            </div>
            <div
              role="group"
              aria-label="更新节奏"
              className="grid grid-cols-4 gap-1 rounded-md border border-[#D4C09B] bg-[#FFFDF8] p-0.5"
            >
              {CADENCE_OPTIONS.map((opt) => {
                const isSelected = activeCadence === opt.key;
                return (
                  <button
                    key={opt.key}
                    type="button"
                    disabled={!config || saving}
                    aria-pressed={isSelected}
                    onClick={() => handleSelectCadence(opt)}
                    className={`rounded px-1.5 py-1 text-[12px] leading-tight transition-colors cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed ${
                      isSelected
                        ? "bg-[#38487E] text-[#FBF7EE] font-semibold"
                        : "text-[#5D4A35] hover:bg-[#F5ECD9] hover:text-[#2F231D]"
                    }`}
                  >
                    {opt.label}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="space-y-1.5 min-w-0">
            <span className="block text-[12px] font-medium text-[#5D4A35]">旁路模型</span>
            <Select
              tone="auto"
              size="sm"
              aria-label="旁路模型"
              disabled={!config || saving}
              value={selectedModelValue}
              onChange={(raw) => {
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
              options={[{ value: "", label: "跟随默认模型" }]}
              groups={availableModelGroups.map((g) => ({
                label: g.provider,
                options: g.models.map((m) => ({
                  value: `${g.provider}::${m}`,
                  label: m,
                })),
              }))}
            />
          </div>
        </div>

        {/* Zero-Cache-Loss @D2 & Branch Isolation Badge */}
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[#D8C29B] bg-[#F5ECD9] px-3 py-1.5 text-[12px] text-[#5D4A35]">
          <span className="inline-flex items-center gap-1.5">
            <SparklesIcon className="h-3.5 w-3.5 shrink-0 text-[#7A2A34]" />
            <span>@D2 打包注入 · 关闭即零缓存损耗 · 随分支回溯</span>
          </span>
          <span className="shrink-0 font-medium text-[#7D6A50]">
            {enabled ? "已开启" : "未开启"}
          </span>
        </div>

        {branchState?.lastError && (
          <div className="rounded-lg border border-[#9E3B49]/45 bg-[#F8E7E2] px-3 py-2 text-[12px] leading-relaxed text-[#7A2A34]">
            最近推演异常：{branchState.lastError}
          </div>
        )}
      </div>

      {/* Collapsible Advanced & RUBY Template Controls */}
      {settingsOpen && (
        <div
          data-testid="persona-analyzer-settings"
          className="space-y-3.5 rounded-xl border border-[#D4C09B] bg-[#FBF6EA] p-3.5"
        >
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <label className="block space-y-1.5">
              <span className="text-[12px] font-medium text-[#5D4A35]">自定义周期（轮）</span>
              <input
                type="number"
                min={1}
                max={30}
                disabled={!config || saving}
                value={config?.cycleLength ?? 2}
                onChange={(e) => {
                  const val = Math.max(1, Math.min(30, Number(e.target.value) || 2));
                  handlePatchConfig({
                    cycleLength: val,
                    tasks: (config?.tasks ?? []).map((t) => ({
                      ...t,
                      cyclePositions: [val],
                    })),
                  });
                }}
                className="grimoire-ledger-input w-full !py-1.5 text-[12.5px] tabular-nums"
              />
            </label>

            <div className="flex flex-col justify-end gap-2">
              <label className="inline-flex items-center gap-2 cursor-pointer text-[12.5px] text-[#3B2E24]">
                <GrimoireCheckbox
                  checked={config?.useKvSafeDepth ?? true}
                  disabled={!config || saving}
                  ariaLabel="@D2 保护 KV 缓存"
                  onChange={(checked) => handlePatchConfig({ useKvSafeDepth: checked })}
                />
                <span>@D2 保护 KV 缓存</span>
              </label>
              <label className="inline-flex items-center gap-2 cursor-pointer text-[12.5px] text-[#3B2E24]">
                <GrimoireCheckbox
                  checked={config?.sanitizeCliches ?? true}
                  disabled={!config || saving}
                  ariaLabel="机械去八股"
                  onChange={(checked) => handlePatchConfig({ sanitizeCliches: checked })}
                />
                <span>机械去八股</span>
              </label>
            </div>
          </div>

          {config?.disciplineNote && (
            <div className="space-y-1 border-t border-[#DECBA8] pt-2.5">
              <div className="text-[12px] font-medium text-[#5D4A35]">当前 @D2 演出纪律</div>
              <p className="rounded-lg border border-[#DECBA8] bg-[#FFFDF8] px-3 py-2 text-[12px] leading-relaxed text-[#4A3826]">
                {config.disciplineNote}
              </p>
            </div>
          )}

          {/* RUBY Import / Export Actions */}
          <div className="space-y-2.5 border-t border-[#DECBA8] pt-3">
            <div className="flex items-center justify-between gap-2 text-[12px] text-[#5D4A35]">
              <span className="font-medium">当前模板来源</span>
              <span className="grimoire-stamp !py-0.5 !px-2 !text-[12px]">
                {rubyActive
                  ? "RUBY 模板"
                  : activeMode === "living_mind_lite"
                    ? "日常松弛"
                    : activeMode === "living_mind_deep"
                      ? "深度博弈"
                      : "通用模板"}
              </span>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <input
                ref={fileInputRef}
                type="file"
                accept=".json,application/json"
                className="hidden"
                onChange={(e) => void handleImportRubyFile(e.target.files)}
              />
              <GrimoireButton
                variant="parchment"
                size="sm"
                disabled={saving}
                onClick={() => fileInputRef.current?.click()}
              >
                <span className="inline-flex items-center gap-1.5">
                  <UploadIcon className="h-3.5 w-3.5" />
                  <span>导入 RUBY 文件</span>
                </span>
              </GrimoireButton>
              <GrimoireButton
                variant="parchment"
                size="sm"
                disabled={saving}
                onClick={() => setRubyPasteOpen((v) => !v)}
              >
                粘贴 RUBY JSON
              </GrimoireButton>
              <GrimoireButton
                variant="parchment"
                size="sm"
                disabled={!config}
                onClick={handleExportConfig}
              >
                <span className="inline-flex items-center gap-1.5">
                  <DownloadIcon className="h-3.5 w-3.5" />
                  <span>导出配置</span>
                </span>
              </GrimoireButton>
              <GrimoireButton
                variant="parchment"
                size="sm"
                disabled={saving}
                onClick={() => {
                  theaterFoley.playClick("soft");
                  void onUpdateAnalyzer({ initDefault: true });
                }}
              >
                重置通用模板
              </GrimoireButton>
            </div>

            {rubyPasteOpen && (
              <div className="space-y-2 pt-1">
                <textarea
                  rows={4}
                  value={rubyJsonDraft}
                  onChange={(e) => setRubyJsonDraft(e.target.value)}
                  aria-label="粘贴 RUBY JSON 模板"
                  placeholder="粘贴 RUBY 扩展预设 JSON 或角色卡 extensions.RubyAnalyzer JSON…"
                  className="grimoire-ledger-area w-full p-2.5 font-mono text-[12px]"
                />
                <div className="flex items-center justify-end gap-2">
                  <GrimoireButton
                    variant="parchment"
                    size="sm"
                    onClick={() => {
                      setRubyPasteOpen(false);
                      setRubyJsonDraft("");
                    }}
                  >
                    取消
                  </GrimoireButton>
                  <GrimoireButton
                    variant="seal"
                    size="sm"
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
            <div className="space-y-2 border-t border-[#DECBA8] pt-3">
              <div className="text-[12.5px] font-semibold text-[#5D4A35]">
                推演任务列表 ({config.tasks.length})
              </div>
              <div className="space-y-2">
                {config.tasks.map((task) => (
                  <div
                    key={task.id}
                    className="flex items-center justify-between gap-2.5 rounded-lg border border-[#DECBA8] bg-[#FFFDF8] px-3 py-2 text-[12px]"
                  >
                    <div className="min-w-0 flex-1">
                      <label className="inline-flex items-center gap-2 cursor-pointer max-w-full">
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
                        <span className="truncate font-medium text-[12.5px] text-[#2F231D]">
                          {task.displayName || task.outputKey || task.id}
                        </span>
                      </label>
                      <div className="mt-1 pl-6 text-[12px] text-[#7D6A50] truncate">
                        {task.manualOnly
                          ? "仅手动触发"
                          : `周期位 ${task.cyclePositions.join("/") || "-"}`}
                        {" · "}输出「{task.outputKey || "意识档案"}」
                      </div>
                    </div>
                    <GrimoireButton
                      variant="parchment"
                      size="sm"
                      disabled={running || saving}
                      onClick={() => void onRunAnalyzer(task.id)}
                    >
                      推演
                    </GrimoireButton>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      )}

      {/* Group Filter Pills (shown when multiple dossier entries exist) */}
      {allEntries.length > 1 && (
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-1.5" role="group" aria-label="档案分组筛选">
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
                className={`rounded-full border px-2.5 py-1 text-[12px] transition-colors cursor-pointer ${
                  groupFilter === item.key
                    ? "border-[#8E3535] bg-[#F8E7E2] font-semibold text-[#7A2A34]"
                    : "border-[#D4C09B] bg-[#FBF6EA] text-[#5D4A35] hover:border-[#9E3B49]"
                }`}
              >
                {item.label}
              </button>
            ))}
          </div>
          <span className="text-[12px] text-[#8A7455]">按分支隔离</span>
        </div>
      )}

      {/* Dossier Entries List or Empty State */}
      <div data-testid="persona-analyzer-dossiers" className="space-y-3">
        {filteredEntries.length === 0 ? (
          <div className="rounded-xl border border-dashed border-[#D4C09B] bg-[#FBF6EA] px-4 py-6 text-center space-y-3">
            <div className="flex items-center justify-center gap-1.5 text-[13.5px] font-semibold text-[#2F231D]">
              <SparklesIcon className="h-4 w-4 text-[#7A2A34]" />
              <span>
                {allEntries.length === 0
                  ? "当前分支尚无意识档案"
                  : `「${GROUP_LABELS[groupFilter as TheaterPersonaDossierGroup]}」分组下暂无卡片`}
              </span>
            </div>
            <p className="text-[12.5px] leading-relaxed text-[#6E5C48]">
              旁路增量记录角色的知情边界、内心潜台词与独立议程，默认打包注入 @D2 且随剧情分支自动回溯。
            </p>
            {allEntries.length === 0 && (
              <div className="flex flex-wrap items-center justify-center gap-2 pt-1">
                {!enabled ? (
                  <GrimoireButton
                    variant="seal"
                    size="sm"
                    disabled={saving}
                    onClick={() => {
                      theaterFoley.playClick("brass");
                      void onUpdateAnalyzer({
                        enabled: true,
                        ...(config ? {} : { templateId: "living_mind_lite" }),
                      });
                    }}
                  >
                    开启「日常松弛」意识引擎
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
                    {running ? "正在推演首份意识档案…" : "立刻推演首份意识档案"}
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
                className={`rounded-xl border border-[#D4C09B] bg-[#FFFDF8] p-3.5 space-y-2.5 transition-opacity ${
                  entry.enabled ? "" : "opacity-60"
                }`}
              >
                {isEditing ? (
                  <div
                    className="space-y-2.5"
                    onKeyDown={(e) => {
                      if (e.key === "Escape") {
                        e.preventDefault();
                        e.stopPropagation();
                        setEditingEntryId(null);
                      }
                    }}
                  >
                    <input
                      type="text"
                      autoFocus
                      value={editTitle}
                      onChange={(e) => setEditTitle(e.target.value)}
                      aria-label="编辑档案标题"
                      className="grimoire-ledger-input w-full !py-1.5 text-[13px] font-semibold"
                    />
                    <textarea
                      rows={5}
                      value={editContent}
                      onChange={(e) => setEditContent(e.target.value)}
                      aria-label="编辑档案内容"
                      className="grimoire-ledger-area w-full p-2.5 font-serif text-[13px] leading-relaxed"
                    />
                    <input
                      type="text"
                      value={editKeywords}
                      onChange={(e) => setEditKeywords(e.target.value)}
                      aria-label="编辑触发关键词"
                      placeholder="额外触发关键词（逗号分隔）"
                      className="grimoire-ledger-input w-full !py-1.5 text-[12px]"
                    />
                    <div className="flex items-center justify-end gap-2">
                      <GrimoireButton
                        variant="parchment"
                        size="sm"
                        onClick={() => setEditingEntryId(null)}
                      >
                        取消
                      </GrimoireButton>
                      <GrimoireButton
                        variant="seal"
                        size="sm"
                        disabled={saving}
                        onClick={() => void commitEditEntry(entry.id)}
                      >
                        保存修改
                      </GrimoireButton>
                    </div>
                  </div>
                ) : (
                  <>
                    <div className="flex items-start justify-between gap-2.5">
                      <div className="min-w-0 flex-1 space-y-1.5">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <h4 className="font-semibold text-[13.5px] text-[#2F231D] truncate">
                            {entry.ontologyMind?.characterName || entry.title || entry.outputKey}
                          </h4>
                          {entry.ontologyMind && (
                            <span className="grimoire-stamp !py-0.5 !px-2 !text-[12px]">
                              {ONTOLOGY_PRESENCE_LABELS[entry.ontologyMind.presence] ?? "在场"}
                            </span>
                          )}
                          <span className="grimoire-stamp indigo !py-0.5 !px-2 !text-[12px]">
                            {GROUP_LABELS[entry.group] ?? entry.group}
                          </span>
                          {entry.sanitizedHits > 0 && (
                            <span className="grimoire-stamp brass !py-0.5 !px-2 !text-[12px]">
                              去八股 ×{entry.sanitizedHits}
                            </span>
                          )}
                        </div>
                        {!entry.ontologyMind && keywords.length > 0 && (
                          <div className="flex flex-wrap gap-1.5">
                            {keywords.map((kw) => (
                              <span
                                key={`${entry.id}-kw-${kw}`}
                                className="rounded-md border border-[#D4C09B] bg-[#F5ECD9] px-2 py-0.5 text-[12px] text-[#5D4A35]"
                              >
                                {kw}
                              </span>
                            ))}
                          </div>
                        )}
                      </div>

                      <Select
                        tone="auto"
                        size="sm"
                        aria-label={`切换 ${entry.title || entry.outputKey} 分组`}
                        value={entry.group}
                        disabled={saving}
                        onChange={(val) =>
                          void onUpdateDossierEntry({
                            entryId: entry.id,
                            group: val as TheaterPersonaDossierGroup,
                          })
                        }
                        className="w-auto min-w-[78px] shrink-0"
                        options={[
                          { value: "active", label: "在场" },
                          { value: "history", label: "历史" },
                          { value: "pinned", label: "固定" },
                        ]}
                      />
                    </div>

                    {entry.ontologyMind ? (
                      <div className="space-y-2 select-text">
                        {ONTOLOGY_AXES.map((axis) => {
                          const val = entry.ontologyMind?.[axis.key]?.trim();
                          if (!val) return null;
                          return (
                            <div
                              key={`${entry.id}-${axis.key}`}
                              className={`rounded-lg border border-[#E4D3B3] border-l-[3px] ${axis.borderClass} bg-[#FBF6EA] px-3 py-2 space-y-1`}
                            >
                              <div className="flex items-center justify-between gap-2 text-[12px]">
                                <span className={`font-semibold ${axis.labelClass}`}>
                                  {axis.label}
                                </span>
                                <span className="text-[#7D6A50]">{axis.tag}</span>
                              </div>
                              <div className="whitespace-pre-wrap break-words font-serif text-[13px] leading-[1.7] text-[#3B2E24]">
                                {val}
                              </div>
                            </div>
                          );
                        })}
                      </div>
                    ) : (
                      <div className="whitespace-pre-wrap break-words font-serif text-[13px] leading-[1.75] text-[#3B2E24] select-text">
                        {entry.content}
                      </div>
                    )}

                    <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[#E4D3B3] pt-2.5 text-[12px]">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <button
                          type="button"
                          disabled={saving}
                          onClick={() =>
                            void onUpdateDossierEntry({
                              entryId: entry.id,
                              enabled: !entry.enabled,
                            })
                          }
                          className={`rounded-full border px-2.5 py-0.5 text-[12px] transition-colors cursor-pointer disabled:opacity-50 ${
                            entry.enabled
                              ? "border-[#38487E] bg-[#EEF1F8] text-[#38487E] font-medium"
                              : "border-[#D4C09B] bg-[#FBF6EA] text-[#6E5C48]"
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
                          className={`rounded-full border px-2.5 py-0.5 text-[12px] transition-colors cursor-pointer disabled:opacity-50 ${
                            entry.constant
                              ? "border-[#9E3B49] bg-[#F8E7E2] text-[#7A2A34] font-medium"
                              : "border-[#D4C09B] bg-[#FBF6EA] text-[#6E5C48]"
                          }`}
                        >
                          {entry.constant ? "常驻注入" : "关键词触发"}
                        </button>
                      </div>

                      <div className="flex items-center gap-1.5 text-[#5D4A35]">
                        <button
                          type="button"
                          disabled={running || saving}
                          onClick={() =>
                            void onRunAnalyzer(
                              entry.taskId.startsWith("ontology_npc::")
                                ? undefined
                                : entry.taskId,
                            )
                          }
                          className="inline-flex items-center gap-1 rounded-full border border-[#D4C09B] bg-[#FBF6EA] px-2.5 py-0.5 text-[12px] font-medium text-[#5D4A35] transition-colors hover:border-[#9E3B49] hover:text-[#7A2A34] disabled:opacity-45 cursor-pointer"
                          title="重新推演该卡片对应的意识任务"
                        >
                          <RefreshCwIcon
                            className={`h-3.5 w-3.5 ${running ? "animate-spin" : ""}`}
                          />
                          <span>重推</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => startEditEntry(entry)}
                          className="inline-flex items-center gap-1 rounded-full border border-[#D4C09B] bg-[#FBF6EA] px-2.5 py-0.5 text-[12px] font-medium text-[#5D4A35] transition-colors hover:border-[#38487E] hover:text-[#38487E] cursor-pointer"
                        >
                          <PencilIcon className="h-3.5 w-3.5" />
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
                          className="inline-flex items-center gap-1 rounded-full border border-[#D4C09B] bg-[#FBF6EA] px-2.5 py-0.5 text-[12px] font-medium text-[#9E3B49] transition-colors hover:border-[#9E3B49] hover:bg-[#F8E7E2] disabled:opacity-45 cursor-pointer"
                        >
                          <Trash2Icon className="h-3.5 w-3.5" />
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
