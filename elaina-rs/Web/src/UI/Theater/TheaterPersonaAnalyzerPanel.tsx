import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  resolveActiveBranchPersonaState,
  theaterApi,
  type TheaterBudgetTier,
  type TheaterPersonaAnalyzerConfig,
  type TheaterPersonaDossierEntry,
  type TheaterPersonaDossierGroup,
  type TheaterPlayMode,
  type TheaterSession,
} from "../../Service/theaterApi";
import { GrimoireButton, GrimoireCheckbox } from "../Grimoire/GrimoireControls";
import { Select } from "../ui/select";
import { theaterSessionStore, useTheaterSessionStore } from "./stores/theaterSessionStore";
import { theaterFoley } from "./theaterFoley";
import {
  ClockIcon,
  CompassIcon,
  DownloadIcon,
  PencilIcon,
  RefreshCwIcon,
  SlidersIcon,
  SparklesIcon,
  Trash2Icon,
  UploadIcon,
} from "./TheaterIcons";
import { DirectorMindJournalSection } from "./persona/DirectorMindJournalSection";
import { WorldLawsAndObligationsSection } from "./persona/WorldLawsAndObligationsSection";

type ConsciousnessModeKey =
  | "living_mind_lite"
  | "living_mind_deep"
  | "living_mind_four"
  | "universal";

interface ConsciousnessModeOption {
  key: ConsciousnessModeKey;
  label: string;
  badge?: string;
  badgeTone?: "recommended" | "trial";
  summary: string;
}

const CONSCIOUSNESS_MODES: ConsciousnessModeOption[] = [
  {
    key: "living_mind_lite",
    label: "日常松弛",
    badge: "推荐",
    badgeTone: "recommended",
    summary:
      "按主要角色分别建档，记录性格底色、当前处境与近期动向，日常克制不串戏。",
  },
  {
    key: "living_mind_deep",
    label: "深度博弈",
    summary:
      "完整人物档案，细致追踪核心性格、视角滤镜、外在态度与潜在动向。",
  },
  {
    key: "living_mind_four",
    label: "四元意识",
    badge: "试用",
    badgeTone: "trial",
    summary:
      "分别记录角色所处局势、自我定位、已知/未知信息边界与真实动机，减少串戏与全知剧透。",
  },
  {
    key: "universal",
    label: "通用 / RUBY",
    summary: "兼容通用角色侧写，以及卡内或外部导入的 RUBY 模板。",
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
  if (tid === "living_mind_four" || src === "living-mind-four" || src === "living_mind_four") {
    return "living_mind_four";
  }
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

function formatShortTime(ts?: number | null): string | null {
  if (!ts || !Number.isFinite(ts)) return null;
  const ms = ts > 1_000_000_000_000 ? ts : ts * 1000;
  try {
    const d = new Date(ms);
    if (Number.isNaN(d.getTime())) return null;
    const hh = String(d.getHours()).padStart(2, "0");
    const mm = String(d.getMinutes()).padStart(2, "0");
    const ss = String(d.getSeconds()).padStart(2, "0");
    return `${hh}:${mm}:${ss}`;
  } catch {
    return null;
  }
}

export function formatPersonaAnalyzerError(raw: string): {
  message: string;
  rawDetail?: string;
} {
  const trimmed = raw.trim();
  if (!trimmed) return { message: "" };

  let actorPrefix = "";
  let body = trimmed;
  const actorMatch = trimmed.match(/^(actor_[^\s:：]+)\s*[:：]\s*([\s\S]+)$/);
  if (actorMatch) {
    const rawActorId = actorMatch[1].replace(/^actor_/, "").trim();
    actorPrefix = rawActorId ? `角色「${rawActorId}」：` : "";
    body = actorMatch[2].trim();
  }

  let friendly: string | null = null;
  if (/exceeds maximum length/i.test(body)) {
    friendly = "模型单条描述超出长度上限，已自动拦截（重试即可恢复）";
  } else if (/exceeds maximum item count|exceeds cap/i.test(body)) {
    friendly = "模型单次返回的条目数超出上限，已自动拦截";
  } else if (/stale or mismatched source_fingerprint/i.test(body)) {
    friendly = "推演期间剧情已发生变化，本次旧结果已跳过，请重新推演";
  } else if (/stale base_revision/i.test(body)) {
    friendly = "心智档案版本已更新，本次旧推演结果已跳过";
  } else if (/unknown or invalidated evidence_id/i.test(body)) {
    friendly = "推演引用了已失效或不存在的剧情依据，本次结果未写入";
  } else if (/empty analyzer response/i.test(body)) {
    friendly = "模型本次返回了空内容，未更新档案";
  } else if (
    /missing required|JSON root must be an object|does not contain a JSON object/i.test(body)
  ) {
    friendly = "模型返回格式不符合结构化要求，本次未写入档案";
  } else if (/player profiling is forbidden/i.test(body)) {
    friendly = "推演尝试写入玩家侧写，已按规则拦截";
  } else if (/unresolved sync conflict/i.test(body)) {
    friendly = "分支同步存在未解决冲突，请先完成同步后再推演";
  } else if (/unauthorized privileged op|analyzer cannot invalidate evidence/i.test(body)) {
    friendly = "模型尝试执行受限操作，已自动拦截";
  }

  if (!friendly) {
    return { message: trimmed };
  }
  const message = `${actorPrefix}${friendly}`;
  return message !== trimmed ? { message, rawDetail: trimmed } : { message };
}

export interface TheaterPersonaAnalyzerPanelProps {
  activeSession: TheaterSession;
  availableModelGroups: Array<{ provider: string; models: string[] }>;
  running: boolean;
  cancelling?: boolean;
  saving: boolean;
  /** Optional controlled spoiler-gated Director Mode state (managed by drawer). */
  directorMode?: boolean;
  onDirectorModeChange?: (next: boolean) => void;
  onUpdateAnalyzer: (payload: {
    enabled?: boolean;
    config?: TheaterPersonaAnalyzerConfig;
    initDefault?: boolean;
    templateId?: string;
    importRubyJson?: string;
  }) => Promise<void>;
  onRunAnalyzer: (taskId?: string) => Promise<void>;
  onCancelAnalyzer?: () => Promise<void>;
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
 * Consciousness Engine panel (`意识`).
 * Supports Living Mind Lite (`日常松弛`), Living Mind Deep (`深度博弈`), opt-in
 * Living Mind Four (`四元意识 · 试用`), and Universal/RUBY templates.
 *
 * Strictly separates Player View (spoiler-safe, never exposing hidden offstage
 * counts, secret titles, or unconfirmed proposal counts) from explicit
 * spoiler-gated Director Mode (`进入导演视角（含剧透）`).
 */
export const TheaterPersonaAnalyzerPanel: React.FC<TheaterPersonaAnalyzerPanelProps> = ({
  activeSession,
  availableModelGroups,
  running,
  cancelling: controlledCancelling = false,
  saving,
  directorMode: controlledDirectorMode,
  onDirectorModeChange,
  onUpdateAnalyzer,
  onRunAnalyzer,
  onCancelAnalyzer,
  onUpdateDossierEntry,
  onShowNotice,
}) => {
  const [localCancelling, setLocalCancelling] = useState(false);
  const effectiveCancelling = controlledCancelling || localCancelling;
  const [localDirectorMode, setLocalDirectorMode] = useState(false);
  const directorMode = controlledDirectorMode ?? localDirectorMode;
  const setDirectorMode = useCallback(
    (next: boolean) => {
      if (onDirectorModeChange) {
        onDirectorModeChange(next);
      } else {
        setLocalDirectorMode(next);
      }
    },
    [onDirectorModeChange],
  );

  const [settingsOpen, setSettingsOpen] = useState(false);
  const [rubyPasteOpen, setRubyPasteOpen] = useState(false);
  const [rubyJsonDraft, setRubyJsonDraft] = useState("");
  const [groupFilter, setGroupFilter] = useState<"all" | TheaterPersonaDossierGroup>("all");
  const [editingEntryId, setEditingEntryId] = useState<string | null>(null);
  const [editTitle, setEditTitle] = useState("");
  const [editContent, setEditContent] = useState("");
  const [editKeywords, setEditKeywords] = useState("");
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  // W2a opt-in local world inference toggle (strictly independent of personaAnalyzer / universalStatus)
  const [worldInferenceEnabled, setWorldInferenceEnabled] = useState<boolean>(
    Boolean(activeSession.worldInferenceEnabled),
  );
  const [worldInferenceSaving, setWorldInferenceSaving] = useState(false);

  const theaterSnapshot = useTheaterSessionStore((s) => s.theaterSnapshot);
  const activeCard = useTheaterSessionStore((s) => s.activeCard);
  const activeCardId = activeSession.cardId;
  const cachedWorldLawsCount = useMemo(() => {
    if (!activeCardId) return 0;
    return theaterSnapshot?.cardWorldLaws?.[activeCardId]?.laws?.length ?? 0;
  }, [theaterSnapshot?.cardWorldLaws, activeCardId]);
  const defaultCardRevision = useMemo(() => {
    const ver = activeCard?.characterVersion?.trim();
    return ver || "v1";
  }, [activeCard?.characterVersion]);

  // Phase 5.1A: Unified Play Mode & 3-Tier Token Budget selector
  const activePlayMode: TheaterPlayMode = activeSession.playMode ?? "original";
  const activeBudgetTier: TheaterBudgetTier = activeSession.budgetTier ?? "standard";
  const [modeBudgetSaving, setModeBudgetSaving] = useState(false);

  const activeSessionId = activeSession.id;
  const mindSummary = activeSession.mindJournalSummary;
  const journalRevision = mindSummary?.journalRevision ?? 0;

  useEffect(() => {
    setWorldInferenceEnabled(Boolean(activeSession.worldInferenceEnabled));
  }, [activeSessionId, activeSession.worldInferenceEnabled]);

  // Reset Director Mode on session switch
  useEffect(() => {
    setDirectorMode(false);
    setLocalCancelling(false);
  }, [activeSessionId, setDirectorMode]);

  useEffect(() => {
    if (!running) setLocalCancelling(false);
  }, [running]);

  const handleCancelClick = useCallback(async () => {
    if (effectiveCancelling) return;
    theaterFoley.playClick("soft");
    if (onCancelAnalyzer) {
      await onCancelAnalyzer();
      return;
    }
    setLocalCancelling(true);
    try {
      const res = await theaterApi.cancelPersonaAnalyzer(activeSessionId);
      onShowNotice(res?.cancelled ? "已发送中止请求" : "已中止动态人设分析");
    } catch (err) {
      setLocalCancelling(false);
      onShowNotice(`中止动态人设分析失败：${String(err)}`);
    }
  }, [activeSessionId, effectiveCancelling, onCancelAnalyzer, onShowNotice]);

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
  const isRestrictedPerspective =
    activeSession.universalStatusConfig?.perspectiveMode === "restricted_present";

  const activeMode = resolveActiveMode(config);
  const isFourAxisMode = activeMode === "living_mind_four";
  const activeModeMeta =
    CONSCIOUSNESS_MODES.find((m) => m.key === activeMode) ?? CONSCIOUSNESS_MODES[0];
  const activeCadence = resolveActiveCadence(config);
  const rubyActive = isRubySource(config);
  const rubyTaskCount = rubyActive && config ? config.tasks.length : 0;
  const hasProtectedNativeRuby = rubyTaskCount > 0;
  const mainContextBudgetLabel =
    activeBudgetTier === "light"
      ? "64K"
      : activeBudgetTier === "deep"
        ? "512K"
        : "256K";
  const fourPartRuntimeLabel = !enabled
    ? "已关闭"
    : rubyActive
      ? "未运行 · 原卡 RUBY 优先"
      : isFourAxisMode
        ? activeCadence === "manual"
          ? "仅手动"
          : `运行中（每 ${config?.cycleLength ?? 4} 轮）`
        : `${activeModeMeta.label}（${
            activeCadence === "manual" ? "仅手动" : `每 ${config?.cycleLength ?? 2} 轮`
          }）`;

  // Player-view legacy dossier filtering:
  // Under `restricted_present` in Player View, never display offstage/latent dossiers
  // or disclose their hidden count (T11).
  const visibleLegacyEntries = useMemo(() => {
    if (directorMode || !isRestrictedPerspective) return allEntries;
    return allEntries.filter((entry) => {
      const presence = entry.ontologyMind?.presence;
      return presence !== "offstage" && presence !== "latent";
    });
  }, [allEntries, directorMode, isRestrictedPerspective]);

  const filteredEntries = useMemo(() => {
    if (groupFilter === "all") return visibleLegacyEntries;
    return visibleLegacyEntries.filter((e) => e.group === groupFilter);
  }, [visibleLegacyEntries, groupFilter]);

  const groupCounts = useMemo(() => {
    const counts = { all: visibleLegacyEntries.length, active: 0, history: 0, pinned: 0 };
    for (const e of visibleLegacyEntries) {
      if (e.group === "active") counts.active += 1;
      else if (e.group === "history") counts.history += 1;
      else if (e.group === "pinned") counts.pinned += 1;
    }
    return counts;
  }, [visibleLegacyEntries]);

  const selectedModelValue =
    config?.providerOverride && config?.modelOverride
      ? `${config.providerOverride}::${config.modelOverride}`
      : "";

  const backgroundCallStatus = !enabled
    ? "未启用（不消耗额外额度）"
    : activeCadence === "manual"
      ? "仅手动触发"
      : `每 ${config?.cycleLength ?? 2} 轮自动推演`;

  const cardPrefStatus = (() => {
    const src = (config?.sourceLabel ?? "").trim();
    if (!src) return "会话默认模板";
    if (src.toLowerCase().includes("card") || src.includes("角色卡")) {
      return `继承本卡偏好（${src}）`;
    }
    if (rubyActive) return `本卡 / 导入 RUBY（${src}）`;
    return `模式：${activeModeMeta.label}`;
  })();

  const lastUpdateStatus = (() => {
    const formatted = formatShortTime(branchState?.lastRunAt);
    if (formatted) {
      return journalRevision > 0
        ? `最近更新 ${formatted} · r${journalRevision}`
        : `最近更新 ${formatted}`;
    }
    if (journalRevision > 0) {
      return `已同步 · 履历 r${journalRevision}`;
    }
    return "尚未更新";
  })();

  const latestErrorMsg = branchState?.lastError || mindSummary?.lastError || null;

  const handlePatchConfig = (patch: Partial<TheaterPersonaAnalyzerConfig>) => {
    if (!config) return;
    void onUpdateAnalyzer({
      config: { ...config, ...patch },
    });
  };

  // Strictly independent opt-in toggle for W2a local world inference.
  // Never enables personaAnalyzerEnabled, universalStatusConfig, or any remote model task.
  const handleToggleWorldInference = async (next: boolean) => {
    if (worldInferenceSaving) return;
    theaterFoley.playClick("soft");
    setWorldInferenceSaving(true);
    try {
      const res = await theaterApi.updateWorldInference({
        sessionId: activeSessionId,
        enabled: next,
      });
      const resolved = Boolean(res.worldInferenceEnabled);
      setWorldInferenceEnabled(resolved);
      const handlers = theaterSessionStore.getHandlers();
      if (res.session) {
        handlers.onSessionUpdated(res.session);
      } else {
        handlers.setActiveSession((prev) =>
          prev && prev.id === activeSessionId
            ? { ...prev, worldInferenceEnabled: resolved }
            : prev,
        );
      }
      onShowNotice(
        resolved
          ? "已开启「世界细节（本地试验）」（不额外请求模型）"
          : "已关闭「世界细节（本地试验）」",
      );
    } catch (err) {
      onShowNotice(`更新世界细节开关失败：${String(err)}`);
    } finally {
      setWorldInferenceSaving(false);
    }
  };

  const handleApplyPlayModeOrBudget = async (patch: {
    playMode?: TheaterPlayMode;
    budgetTier?: TheaterBudgetTier;
  }) => {
    if (modeBudgetSaving || saving) return;
    theaterFoley.playClick("brass");
    setModeBudgetSaving(true);
    try {
      const updated = await theaterApi.updateSettings(activeSessionId, patch);
      theaterSessionStore.getHandlers().onSessionUpdated(updated);
      if (patch.playMode) {
        const label =
          patch.playMode === "original"
            ? hasProtectedNativeRuby
              ? "原卡模式（保留原卡 RUBY，仍可能产生分析调用）"
              : "原卡模式（无额外系统调用）"
            : patch.playMode === "immersive"
              ? "沉浸模式（本地世界细节 + 四元意识每 4 轮 + 标准 256K 预算）"
              : "深度模拟模式（四元意识每 2 轮 + 深度 512K–1M 预算）";
        onShowNotice(`已切换至${label}，同卡新存档将自动继承`);
      } else if (patch.budgetTier) {
        const tLabel =
          patch.budgetTier === "light"
            ? "轻量（64K / 世界 32K / 意识 16K）"
            : patch.budgetTier === "standard"
              ? "标准（256K / 世界 96K / 意识 64K）"
              : "深度（512K–1M / 世界 256K / 意识 128K）";
        onShowNotice(`已切换 Token 预算档位：${tLabel}`);
      }
    } catch (err) {
      onShowNotice(`切换游玩模式或预算档位失败：${String(err)}`);
    } finally {
      setModeBudgetSaving(false);
    }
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
      className="flex-1 min-h-0 overflow-y-auto space-y-4 p-4 font-sans text-[13px] leading-[1.6] text-[var(--th-ink-primary)]"
    >
      {/* Concise Plain-Language Drawer Intro */}
      <div className="flex items-center justify-between gap-2 px-0.5 text-[12.5px] text-[var(--th-ink-muted)]">
        <span className="inline-flex items-center gap-1.5 min-w-0">
          <CompassIcon className="h-3.5 w-3.5 shrink-0 text-[var(--th-accent)]" />
          <span className="truncate">人物心智与世界推演 · 随当前剧情分支自动记录</span>
        </span>
      </div>

      {/* Phase 5.1A: Unified Play Mode & Modern Long-Context Token Budget Card */}
      <div
        data-testid="theater-play-mode-card"
        className="rounded-xl border border-[var(--th-border)] bg-[var(--th-bg-surface)] p-4 space-y-3.5"
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <SparklesIcon className="h-4 w-4 shrink-0 text-[var(--th-accent)]" />
            <span className="font-semibold text-[13.5px] text-[var(--th-ink-primary)]">
              游玩模式
            </span>
            {rubyActive && config && (
              <span className="rounded-full border border-[var(--th-border)] bg-[var(--th-accent-soft)] px-2 py-0.5 text-[12px] font-medium text-[var(--th-accent)]">
                已保留本卡 RUBY（{config.tasks.length} 项）
              </span>
            )}
          </div>
          <span className="text-[12px] text-[var(--th-ink-muted)]">
            同卡新存档自动继承
          </span>
        </div>

        <div
          role="group"
          aria-label="游玩模式"
          className="grid grid-cols-1 gap-2 sm:grid-cols-3"
        >
          {(
            [
              {
                key: "original" as const,
                label: "原卡模式",
                badge: null,
                desc: hasProtectedNativeRuby
                  ? "保留原卡 RUBY，无额外系统推演"
                  : "仅原卡与预设，零额外调用",
              },
              {
                key: "immersive" as const,
                label: "沉浸模式",
                badge: "推荐",
                desc: "世界细节 + 每4轮心智 · 256K",
              },
              {
                key: "deep_sim" as const,
                label: "深度模拟",
                badge: null,
                desc: "每2轮心智 + 全量世界 · 512K+",
              },
            ] as const
          ).map((item) => {
            const selected = activePlayMode === item.key;
            return (
              <button
                key={item.key}
                type="button"
                disabled={modeBudgetSaving || saving}
                aria-pressed={selected}
                data-testid={`play-mode-${item.key}`}
                onClick={() => void handleApplyPlayModeOrBudget({ playMode: item.key })}
                className={`rounded-lg border px-3 py-2.5 text-left transition-colors cursor-pointer disabled:opacity-55 ${
                  selected
                    ? "border-[var(--th-accent)] bg-[var(--th-accent)] text-[var(--th-accent-ink)]"
                    : "border-[var(--th-border)] bg-[var(--th-bg-elevated)] text-[var(--th-ink-primary)] hover:border-[var(--th-border-strong)]"
                }`}
              >
                <div className="flex items-center justify-between gap-1.5">
                  <span className="font-semibold text-[13px]">{item.label}</span>
                  {item.badge && (
                    <span
                      className={`rounded-full px-1.5 py-0.5 text-[11.5px] leading-none font-medium ${
                        selected
                          ? "border border-current opacity-90"
                          : "bg-[var(--th-accent-soft)] text-[var(--th-accent)]"
                      }`}
                    >
                      {item.badge}
                    </span>
                  )}
                </div>
                <div
                  className={`mt-1 text-[12px] leading-[1.5] ${
                    selected ? "opacity-90" : "text-[var(--th-ink-muted)]"
                  }`}
                >
                  {item.desc}
                </div>
              </button>
            );
          })}
        </div>

        {/* P0-2: Real-time effective runtime state readout */}
        <div
          data-testid="play-mode-runtime-status"
          className="rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-3 py-2.5 space-y-1.5 text-[12px] leading-[1.55]"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-semibold text-[var(--th-ink-secondary)]">当前运行状态</span>
            {activePlayMode === "original" && hasProtectedNativeRuby && (
              <span className="text-[12px] font-medium text-[var(--th-accent)]">
                原卡模式 · 保留原卡 RUBY
              </span>
            )}
          </div>
          <div className="flex flex-wrap items-center gap-x-3.5 gap-y-1 text-[var(--th-ink-secondary)]">
            <span>
              世界细节：
              <strong className="font-medium text-[var(--th-ink-primary)]">
                {worldInferenceEnabled ? "已开启" : "未开启"}
              </strong>
            </span>
            <span>
              世界规律：
              <strong className="font-medium text-[var(--th-ink-primary)]">
                {cachedWorldLawsCount > 0 ? `已提炼 ${cachedWorldLawsCount} 条` : "尚未提炼"}
              </strong>
            </span>
            <span>
              原卡 RUBY：
              <strong className="font-medium text-[var(--th-ink-primary)]">
                {hasProtectedNativeRuby ? `已保留 ${rubyTaskCount} 条` : "无"}
              </strong>
            </span>
            <span>
              心智推演：
              <strong className="font-medium text-[var(--th-ink-primary)]">
                {fourPartRuntimeLabel}
              </strong>
            </span>
            <span>
              上下文预算：
              <strong className="font-mono font-medium text-[var(--th-accent)]">
                {mainContextBudgetLabel}
              </strong>
            </span>
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2.5 border-t border-[var(--th-border)] pt-3">
          <div className="space-y-0.5">
            <span className="text-[12.5px] font-medium text-[var(--th-ink-secondary)]">
              上下文预算档位
            </span>
            <div className="text-[12px] text-[var(--th-ink-muted)]">
              {activeBudgetTier === "light"
                ? "正文 64K · 输出 8K · 世界 32K · 意识 16K"
                : activeBudgetTier === "deep"
                  ? "正文 512K–1M · 输出 32K · 世界 256K · 意识 128K"
                  : "正文 256K · 输出 16K · 世界 96K · 意识 64K"}
            </div>
          </div>
          <div
            role="group"
            aria-label="Token 预算档位"
            className="inline-flex rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-elevated)] p-0.5"
          >
            {(
              [
                { key: "light" as const, label: "轻量 64K" },
                { key: "standard" as const, label: "标准 256K" },
                { key: "deep" as const, label: "深度 512K+" },
              ] as const
            ).map((tier) => {
              const selected = activeBudgetTier === tier.key;
              return (
                <button
                  key={tier.key}
                  type="button"
                  disabled={modeBudgetSaving || saving}
                  aria-pressed={selected}
                  data-testid={`budget-tier-${tier.key}`}
                  onClick={() => void handleApplyPlayModeOrBudget({ budgetTier: tier.key })}
                  className={`rounded-md px-2.5 py-1 text-[12px] leading-tight transition-colors cursor-pointer disabled:opacity-55 ${
                    selected
                      ? "bg-[var(--th-accent)] text-[var(--th-accent-ink)] font-semibold"
                      : "text-[var(--th-ink-secondary)] hover:bg-[var(--th-bg-hover)]"
                  }`}
                >
                  {tier.label}
                </button>
              );
            })}
          </div>
        </div>
      </div>

      {/* Top Action Bar: Master Toggle + Run + Advanced & RUBY */}
      <div className="space-y-3.5 border-b border-[var(--th-border)] pb-4">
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
            <span className="font-semibold text-[13.5px] text-[var(--th-ink-primary)]">
              启用意识引擎
            </span>
          </label>

          <div className="flex items-center gap-2">
            <GrimoireButton
              variant="seal"
              size="sm"
              disabled={running || saving}
              onClick={() => {
                theaterFoley.playClick("brass");
                void onRunAnalyzer();
              }}
              title="立即按当前分支最新剧情更新角色心智档案"
            >
              <span className="inline-flex items-center gap-1.5">
                <RefreshCwIcon
                  className={`h-3.5 w-3.5 shrink-0 ${running ? "animate-spin" : ""}`}
                />
                <span>{running ? "推演中…" : "立刻推演"}</span>
              </span>
            </GrimoireButton>
            {running && (
              <button
                type="button"
                data-testid="persona-analyzer-cancel-btn"
                disabled={effectiveCancelling}
                onClick={() => void handleCancelClick()}
                title="立即中止当前进行中的心智推演与剩余任务"
                className="inline-flex items-center gap-1 rounded-md border border-[var(--th-danger)] bg-[var(--th-danger)] px-3 py-1.5 text-[12.5px] font-medium text-[var(--th-ink-inverse)] shadow-xs transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-60 cursor-pointer"
              >
                <span>{effectiveCancelling ? "正在中止…" : "中止推演"}</span>
              </button>
            )}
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

        {/* 4-Mode Segmented Switcher (opt-in living_mind_four alongside existing 3) */}
        <div className="space-y-2">
          <div
            data-testid="consciousness-mode-switcher"
            role="group"
            aria-label="意识推演模式"
            className="grid grid-cols-2 gap-1.5 rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-subtle)] p-1 sm:grid-cols-4"
          >
            {CONSCIOUSNESS_MODES.map((mode) => {
              const selected = activeMode === mode.key;
              return (
                <button
                  key={mode.key}
                  type="button"
                  disabled={saving}
                  aria-pressed={selected}
                  data-testid={`consciousness-mode-${mode.key}`}
                  onClick={() => handleSelectMode(mode.key)}
                  className={`flex items-center justify-center gap-1.5 rounded-md border px-2.5 py-1.5 text-[12.5px] leading-tight transition-colors cursor-pointer disabled:cursor-not-allowed ${
                    selected
                      ? "border-[var(--th-accent)] bg-[var(--th-accent)] text-[var(--th-accent-ink)] font-semibold"
                      : "border-transparent bg-transparent text-[var(--th-ink-secondary)] hover:bg-[var(--th-bg-elevated)] hover:text-[var(--th-ink-primary)]"
                  }`}
                >
                  <span className="truncate">{mode.label}</span>
                  {mode.badge && (
                    <span
                      className={`shrink-0 rounded-full px-1.5 py-0.5 text-[11.5px] leading-none ${
                        selected
                          ? "border border-current opacity-90"
                          : "bg-[var(--th-accent-soft)] text-[var(--th-accent)]"
                      }`}
                    >
                      {mode.badge}
                    </span>
                  )}
                  {mode.key === "universal" && rubyActive && !selected && (
                    <span className="shrink-0 rounded-full bg-[var(--th-accent-soft)] px-1.5 py-0.5 text-[11.5px] leading-none text-[var(--th-accent)]">
                      RUBY
                    </span>
                  )}
                </button>
              );
            })}
          </div>

          <p className="text-[12.5px] leading-[1.6] text-[var(--th-ink-secondary)]">
            {activeModeMeta.summary}
          </p>
        </div>

        {/* Compact Cadence & Sidecar Model Strip */}
        <div className="grid grid-cols-1 gap-3 rounded-xl border border-[var(--th-border)] bg-[var(--th-bg-surface)] p-3.5 sm:grid-cols-[minmax(0,1fr)_minmax(0,190px)] sm:items-end">
          <div className="space-y-1.5 min-w-0">
            <div className="flex items-center justify-between gap-2 text-[12.5px] font-medium text-[var(--th-ink-secondary)]">
              <span>更新节奏</span>
              {activeCadence === null && config && (
                <span className="font-mono text-[12px] text-[var(--th-ink-muted)]">
                  每 {config.cycleLength} 轮
                </span>
              )}
            </div>
            <div
              role="group"
              aria-label="更新节奏"
              className="grid grid-cols-4 gap-1 rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-elevated)] p-0.5"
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
                    className={`rounded-md px-2 py-1.5 text-[12px] leading-tight transition-colors cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed ${
                      isSelected
                        ? "bg-[var(--th-accent)] text-[var(--th-accent-ink)] font-semibold"
                        : "text-[var(--th-ink-secondary)] hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)]"
                    }`}
                  >
                    {opt.label}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="space-y-1.5 min-w-0">
            <span className="block text-[12.5px] font-medium text-[var(--th-ink-secondary)]">
              分析模型
            </span>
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

        {/* Unified Status Summary & Single Spoiler-Gated Archive View Toggle */}
        <div
          data-testid={!directorMode && isFourAxisMode ? "four-axis-player-gate" : undefined}
          className="rounded-xl border border-[var(--th-border)] bg-[var(--th-bg-subtle)] p-3.5 text-[12.5px] text-[var(--th-ink-secondary)] space-y-2.5"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span
              title="按当前剧情分支自动打包注入 @D2；关闭时零额外缓存与模型消耗"
              className="inline-flex items-center gap-1.5 font-medium text-[var(--th-ink-primary)]"
            >
              <SparklesIcon className="h-4 w-4 shrink-0 text-[var(--th-accent)]" />
              <span>自动心智推演 · 关闭时不消耗额外额度</span>
            </span>
            <span className="shrink-0 rounded-full border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-2.5 py-0.5 text-[12px] font-medium text-[var(--th-ink-secondary)]">
              {enabled ? "已开启" : "未开启"}
            </span>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-x-3.5 gap-y-1 border-t border-[var(--th-border)] pt-2 text-[12px] text-[var(--th-ink-muted)]">
            <span>{backgroundCallStatus}</span>
            <span>{cardPrefStatus}</span>
            <span className="inline-flex items-center gap-1 font-mono">
              <ClockIcon className="h-3.5 w-3.5 shrink-0" />
              <span>{lastUpdateStatus}</span>
            </span>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2.5 border-t border-[var(--th-border)] pt-2.5">
            <span className="text-[12.5px] leading-[1.55] text-[var(--th-ink-secondary)]">
              {directorMode
                ? "完整档案模式：已展开角色私密想法、场外动向与审阅记录"
                : "防剧透模式：已隐藏角色私密想法与场外动向"}
            </span>
            {directorMode ? (
              <button
                type="button"
                data-testid="exit-director-mode-btn"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setDirectorMode(false);
                }}
                className="shrink-0 rounded-full border border-[var(--th-accent)] bg-[var(--th-accent)] px-3.5 py-1.5 text-[12.5px] font-semibold text-[var(--th-accent-ink)] transition-opacity hover:opacity-90 cursor-pointer"
              >
                返回防剧透模式
              </button>
            ) : (
              <button
                type="button"
                data-testid="enter-director-mode-btn"
                onClick={() => {
                  theaterFoley.playClick("brass");
                  setDirectorMode(true);
                }}
                className="shrink-0 rounded-full border border-[var(--th-accent)] bg-[var(--th-bg-elevated)] px-3.5 py-1.5 text-[12.5px] font-semibold text-[var(--th-accent)] transition-colors hover:bg-[var(--th-accent-soft)] cursor-pointer"
              >
                查看完整推演档案（含剧透）
              </button>
            )}
          </div>
        </div>

        {/* Failure fallback notice — preserves last good state instead of blanking */}
        {latestErrorMsg &&
          (() => {
            const formattedError = formatPersonaAnalyzerError(latestErrorMsg);
            return (
              <div
                title={formattedError.rawDetail}
                className="rounded-lg border border-[var(--th-danger)] bg-[var(--th-danger-soft)] px-3.5 py-2.5 text-[12.5px] leading-[1.6] text-[var(--th-danger)] space-y-1.5"
              >
                <div>
                  最近推演异常（已保留上次可用状态，未清空既有档案）：{formattedError.message}
                </div>
                {formattedError.rawDetail && (
                  <details className="text-[12px] text-[var(--th-ink-secondary)]">
                    <summary className="cursor-pointer select-none font-medium text-[var(--th-danger)]">
                      查看原始详情
                    </summary>
                    <div className="mt-1 rounded border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-2.5 py-1.5 font-mono text-[11.5px] leading-[1.5] text-[var(--th-ink-secondary)] break-all select-text">
                      {formattedError.rawDetail}
                    </div>
                  </details>
                )}
              </div>
            );
          })()}
      </div>

      {/* Collapsible Advanced & RUBY Template Controls */}
      {settingsOpen && (
        <div
          data-testid="persona-analyzer-settings"
          className="space-y-4 rounded-xl border border-[var(--th-border)] bg-[var(--th-bg-surface)] p-4"
        >
          <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
            <label className="block space-y-1.5">
              <span className="text-[12.5px] font-medium text-[var(--th-ink-secondary)]">
                自定义周期（轮）
              </span>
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
                className="grimoire-ledger-input w-full !py-1.5 text-[13px] tabular-nums"
              />
            </label>

            <div className="flex flex-col justify-end gap-2.5">
              <label className="inline-flex items-center gap-2 cursor-pointer text-[13px] text-[var(--th-ink-primary)]">
                <GrimoireCheckbox
                  checked={config?.useKvSafeDepth ?? true}
                  disabled={!config || saving}
                  ariaLabel="@D2 保护 KV 缓存"
                  onChange={(checked) => handlePatchConfig({ useKvSafeDepth: checked })}
                />
                <span>@D2 保护 KV 缓存</span>
              </label>
              <label className="inline-flex items-center gap-2 cursor-pointer text-[13px] text-[var(--th-ink-primary)]">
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

          {/* W2a Opt-in Local World Details Toggle (strictly independent of Consciousness / Status) */}
          <div
            data-testid="world-inference-optin-block"
            className="space-y-1.5 border-t border-[var(--th-border)] pt-3.5"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <label className="inline-flex items-center gap-2 cursor-pointer text-[13px] text-[var(--th-ink-primary)]">
                <GrimoireCheckbox
                  checked={worldInferenceEnabled}
                  disabled={worldInferenceSaving}
                  ariaLabel="世界细节（本地试验）"
                  onChange={(checked) => void handleToggleWorldInference(checked)}
                />
                <span className="font-semibold">世界细节（本地自动提醒）</span>
              </label>
              <span
                className={`rounded-full border px-2.5 py-0.5 text-[12px] font-medium ${
                  worldInferenceEnabled
                    ? "border-[var(--th-accent)] bg-[var(--th-accent-soft)] text-[var(--th-accent)]"
                    : "border-[var(--th-border)] bg-[var(--th-bg-elevated)] text-[var(--th-ink-muted)]"
                }`}
              >
                {worldInferenceSaving
                  ? "保存中…"
                  : worldInferenceEnabled
                    ? "已开启 · 零额外请求"
                    : "默认关闭"}
              </span>
            </div>
            <p className="pl-6 text-[12px] leading-[1.6] text-[var(--th-ink-muted)]">
              结合当前剧情里的日程与约定在本地生成简短提醒，不额外请求模型（最多约 120 字）。
            </p>
          </div>

          {config?.disciplineNote && (
            <div className="space-y-1.5 border-t border-[var(--th-border)] pt-3">
              <div className="text-[12.5px] font-medium text-[var(--th-ink-secondary)]">
                当前演出纪律说明
              </div>
              <p className="rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-3.5 py-2.5 text-[12.5px] leading-[1.6] text-[var(--th-ink-secondary)]">
                {config.disciplineNote}
              </p>
            </div>
          )}

          {/* RUBY Import / Export Actions */}
          <div className="space-y-2.5 border-t border-[var(--th-border)] pt-3.5">
            <div className="flex items-center justify-between gap-2 text-[12.5px] text-[var(--th-ink-secondary)]">
              <span className="font-medium">当前模板来源</span>
              <span className="rounded-full border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-2.5 py-0.5 text-[12px] font-medium text-[var(--th-ink-primary)]">
                {rubyActive
                  ? "RUBY 模板"
                  : activeMode === "living_mind_four"
                    ? "四元意识 · 试用"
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
                  className="grimoire-ledger-area w-full p-2.5 font-mono text-[12.5px]"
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
            <div className="space-y-2 border-t border-[var(--th-border)] pt-3.5">
              <div className="text-[12.5px] font-semibold text-[var(--th-ink-secondary)]">
                推演任务列表 ({config.tasks.length})
              </div>
              <div className="space-y-2">
                {config.tasks.map((task) => (
                  <div
                    key={task.id}
                    className="flex items-center justify-between gap-2.5 rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-3 py-2.5 text-[12.5px]"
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
                        <span className="truncate font-medium text-[13px] text-[var(--th-ink-primary)]">
                          {task.displayName || task.outputKey || task.id}
                        </span>
                      </label>
                      <div className="mt-1 pl-6 text-[12px] text-[var(--th-ink-muted)] truncate">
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

      <WorldLawsAndObligationsSection
        activeSession={activeSession}
        activeCardId={activeCardId}
        activeBudgetTier={activeBudgetTier}
        directorMode={directorMode}
        onShowNotice={onShowNotice}
      />

      <DirectorMindJournalSection
        activeSession={activeSession}
        activeCardId={activeCardId}
        defaultCardRevision={defaultCardRevision}
        directorMode={directorMode}
        isFourAxisMode={isFourAxisMode}
        saving={saving}
        onSelectFourAxisMode={() => handleSelectMode("living_mind_four")}
        onShowNotice={onShowNotice}
      />

      {/* ==================================================================== */}
      {/* LEGACY DOSSIER LIST (Shown in Lite/Deep/Universal, or Director fallback) */}
      {/* ==================================================================== */}
      {(!isFourAxisMode || (directorMode && allEntries.length > 0)) && (
        <>
          {visibleLegacyEntries.length > 1 && (
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div
                className="flex flex-wrap items-center gap-1.5"
                role="group"
                aria-label="档案分组筛选"
              >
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
                    className={`rounded-full border px-3 py-1 text-[12px] transition-colors cursor-pointer ${
                      groupFilter === item.key
                        ? "border-[var(--th-accent)] bg-[var(--th-accent-soft)] font-semibold text-[var(--th-accent)]"
                        : "border-[var(--th-border)] bg-[var(--th-bg-surface)] text-[var(--th-ink-secondary)] hover:border-[var(--th-border-strong)]"
                    }`}
                  >
                    {item.label}
                  </button>
                ))}
              </div>
              <span className="text-[12px] text-[var(--th-ink-muted)]">按分支独立保存</span>
            </div>
          )}

          <div data-testid="persona-analyzer-dossiers" className="space-y-3">
            {filteredEntries.length === 0 ? (
              !isFourAxisMode && (
                <div className="rounded-xl border border-dashed border-[var(--th-border)] bg-[var(--th-bg-surface)] px-4 py-6 text-center space-y-3">
                  <div className="flex items-center justify-center gap-1.5 text-[13.5px] font-semibold text-[var(--th-ink-primary)]">
                    <SparklesIcon className="h-4 w-4 text-[var(--th-accent)]" />
                    <span>
                      {visibleLegacyEntries.length === 0
                        ? "当前分支尚无可见人物档案"
                        : `「${GROUP_LABELS[groupFilter as TheaterPersonaDossierGroup]}」分组下暂无卡片`}
                    </span>
                  </div>
                  <p className="text-[12.5px] leading-[1.6] text-[var(--th-ink-muted)]">
                    随剧情分支自动记录角色的知情边界、内心想法与近期动向，回溯分支时自动同步。
                  </p>
                  {visibleLegacyEntries.length === 0 && (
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
                          {running ? "正在推演首份人物档案…" : "立刻推演首份人物档案"}
                        </GrimoireButton>
                      )}
                    </div>
                  )}
                </div>
              )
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
                    className={`rounded-xl border border-[var(--th-border)] bg-[var(--th-bg-elevated)] p-4 space-y-3 transition-opacity ${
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
                          className="grimoire-ledger-input w-full !py-1.5 text-[13.5px] font-semibold"
                        />
                        <textarea
                          rows={5}
                          value={editContent}
                          onChange={(e) => setEditContent(e.target.value)}
                          aria-label="编辑档案内容"
                          className="grimoire-ledger-area w-full p-2.5 font-serif text-[13px] leading-[1.65]"
                        />
                        <input
                          type="text"
                          value={editKeywords}
                          onChange={(e) => setEditKeywords(e.target.value)}
                          aria-label="编辑触发关键词"
                          placeholder="额外触发关键词（逗号分隔）"
                          className="grimoire-ledger-input w-full !py-1.5 text-[12.5px]"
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
                              <h4 className="font-semibold text-[13.5px] text-[var(--th-ink-primary)] truncate">
                                {entry.ontologyMind?.characterName || entry.title || entry.outputKey}
                              </h4>
                              {entry.ontologyMind && (
                                <span className="rounded-full border border-[var(--th-border)] bg-[var(--th-accent-soft)] px-2 py-0.5 text-[12px] font-medium text-[var(--th-accent)]">
                                  {ONTOLOGY_PRESENCE_LABELS[entry.ontologyMind.presence] ?? "在场"}
                                </span>
                              )}
                              <span className="rounded-full border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-2 py-0.5 text-[12px] font-medium text-[var(--th-ink-secondary)]">
                                {GROUP_LABELS[entry.group] ?? entry.group}
                              </span>
                              {entry.sanitizedHits > 0 && (
                                <span className="rounded-full border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-2 py-0.5 text-[12px] text-[var(--th-ink-muted)]">
                                  去八股 ×{entry.sanitizedHits}
                                </span>
                              )}
                            </div>
                            {!entry.ontologyMind && keywords.length > 0 && (
                              <div className="flex flex-wrap gap-1.5">
                                {keywords.map((kw) => (
                                  <span
                                    key={`${entry.id}-kw-${kw}`}
                                    className="rounded-md border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-2 py-0.5 text-[12px] text-[var(--th-ink-secondary)]"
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
                          <div className="space-y-2.5 select-text">
                            {ONTOLOGY_AXES.map((axis) => {
                              const val = entry.ontologyMind?.[axis.key]?.trim();
                              if (!val) return null;
                              return (
                                <div
                                  key={`${entry.id}-${axis.key}`}
                                  className={`rounded-lg border border-[var(--th-border)] border-l-[3px] ${axis.borderClass} bg-[var(--th-bg-surface)] px-3.5 py-2.5 space-y-1`}
                                >
                                  <div className="flex items-center justify-between gap-2 text-[12px]">
                                    <span className={`font-semibold ${axis.labelClass}`}>
                                      {axis.label}
                                    </span>
                                    <span className="text-[var(--th-ink-muted)]">{axis.tag}</span>
                                  </div>
                                  <div className="whitespace-pre-wrap break-words font-serif text-[13px] leading-[1.7] text-[var(--th-ink-primary)]">
                                    {val}
                                  </div>
                                </div>
                              );
                            })}
                          </div>
                        ) : (
                          <div className="whitespace-pre-wrap break-words font-serif text-[13px] leading-[1.75] text-[var(--th-ink-primary)] select-text">
                            {entry.content}
                          </div>
                        )}

                        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--th-border)] pt-3 text-[12px]">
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
                                  ? "border-[var(--th-accent)] bg-[var(--th-accent-soft)] text-[var(--th-accent)] font-medium"
                                  : "border-[var(--th-border)] bg-[var(--th-bg-surface)] text-[var(--th-ink-muted)]"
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
                                  ? "border-[var(--th-accent)] bg-[var(--th-accent-soft)] text-[var(--th-accent)] font-medium"
                                  : "border-[var(--th-border)] bg-[var(--th-bg-surface)] text-[var(--th-ink-muted)]"
                              }`}
                            >
                              {entry.constant ? "常驻注入" : "关键词触发"}
                            </button>
                          </div>

                          <div className="flex items-center gap-1.5 text-[var(--th-ink-secondary)]">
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
                              className="inline-flex items-center gap-1 rounded-full border border-[var(--th-border)] bg-[var(--th-bg-surface)] px-2.5 py-0.5 text-[12px] font-medium text-[var(--th-ink-secondary)] transition-colors hover:border-[var(--th-accent)] hover:text-[var(--th-accent)] disabled:opacity-45 cursor-pointer"
                              title="重新推演该卡片对应的人物档案"
                            >
                              <RefreshCwIcon
                                className={`h-3.5 w-3.5 ${running ? "animate-spin" : ""}`}
                              />
                              <span>重推</span>
                            </button>
                            <button
                              type="button"
                              onClick={() => startEditEntry(entry)}
                              className="inline-flex items-center gap-1 rounded-full border border-[var(--th-border)] bg-[var(--th-bg-surface)] px-2.5 py-0.5 text-[12px] font-medium text-[var(--th-ink-secondary)] transition-colors hover:border-[var(--th-border-strong)] hover:text-[var(--th-ink-primary)] cursor-pointer"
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
                              className="inline-flex items-center gap-1 rounded-full border border-[var(--th-border)] bg-[var(--th-bg-surface)] px-2.5 py-0.5 text-[12px] font-medium text-[var(--th-danger)] transition-colors hover:border-[var(--th-danger)] hover:bg-[var(--th-danger-soft)] disabled:opacity-45 cursor-pointer"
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
        </>
      )}
    </div>
  );
};
