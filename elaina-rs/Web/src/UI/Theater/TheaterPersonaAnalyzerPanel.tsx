import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD,
  WORLD_LAWS_MAX_PER_CARD,
  formatTheaterLedgerAmount,
  formatTheaterLedgerQuantity,
  resolveActiveBranchPersonaState,
  theaterApi,
  type TheaterBudgetTier,
  type TheaterCardWorldLawsCache,
  type TheaterLedgerObligation,
  type TheaterLedgerObligationKind,
  type TheaterLedgerObligationStatus,
  type TheaterLedgerOp,
  type TheaterMindAgendaStatus,
  type TheaterMindAwarenessKind,
  type TheaterMindAxis,
  type TheaterMindClaim,
  type TheaterMindEventStatus,
  type TheaterMindEvidenceRef,
  type TheaterMindHistoryPage,
  type TheaterMindReviewAction,
  type TheaterMindStabilityKind,
  type TheaterPersonaAnalyzerConfig,
  type TheaterPersonaDossierEntry,
  type TheaterPersonaDossierGroup,
  type TheaterPlayMode,
  type TheaterResourceLedgerSummary,
  type TheaterSession,
  type TheaterStoryNode,
  type TheaterWorldLawItem,
  type WorldAudienceScope,
  type WorldCuratedRule,
  type WorldLawsDistillationPreview,
} from "../../Service/theaterApi";
import { GrimoireButton, GrimoireCheckbox } from "../Grimoire/GrimoireControls";
import { Select } from "../ui/select";
import { theaterSessionStore, useTheaterSessionStore } from "./stores/theaterSessionStore";
import { theaterFoley } from "./theaterFoley";
import {
  BookOpenIcon,
  CheckIcon,
  ChevronLeftIcon,
  ClockIcon,
  DownloadIcon,
  PencilIcon,
  PlusIcon,
  RefreshCwIcon,
  SlidersIcon,
  SparklesIcon,
  Trash2Icon,
  UploadIcon,
  UsersIcon,
  XIcon,
} from "./TheaterIcons";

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
      "轻是论 · 按主要 NPC 独立建卡，提炼存在底色、知情诠释与当下动向，日常克制不戏精。",
  },
  {
    key: "living_mind_deep",
    label: "深度博弈",
    summary:
      "完整是论 · 按人物独立建卡（本质之是 / 在世诠释 / 为他面具 / 向未来生成）。",
  },
  {
    key: "living_mind_four",
    label: "四元意识",
    badge: "试用",
    badgeTone: "trial",
    summary:
      "四元意识（试用）· 场域 / 本体 / 认识 / 目的四环建模，支持分支履历、隐性假设隔离与导演审阅。",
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

const FOUR_PART_AXES: Array<{
  key: TheaterMindAxis;
  heading: string;
  subtitle: string;
  borderClass: string;
  labelClass: string;
}> = [
  {
    key: "field",
    heading: "眼里的世界",
    subtitle: "场域 · 规则与可想象选项",
    borderClass: "border-l-[#38487E]",
    labelClass: "text-[#38487E]",
  },
  {
    key: "ontology",
    heading: "什么不可替代",
    subtitle: "本体 · 不可交换的构成性承诺",
    borderClass: "border-l-[#9E3B49]",
    labelClass: "text-[#7A2A34]",
  },
  {
    key: "epistemology",
    heading: "她知道什么",
    subtitle: "认识 · 归因、疑虑与自知框架",
    borderClass: "border-l-[#B3863F]",
    labelClass: "text-[#7A541C]",
  },
  {
    key: "teleology",
    heading: "她在追求什么",
    subtitle: "目的 · 宣称与实际意图、底线",
    borderClass: "border-l-[#4F6D52]",
    labelClass: "text-[#3B5940]",
  },
];

const STABILITY_LABELS: Record<TheaterMindStabilityKind, string> = {
  tentative: "试探",
  habitual: "习惯",
  identity_bound: "身份绑定",
  author_fixed: "作者锚定",
};

const AWARENESS_LABELS: Record<TheaterMindAwarenessKind, string> = {
  avowed: "本人自陈",
  implicit_hypothesis: "隐性推测（未自知）",
  recognized: "本人已察觉",
};

const BELIEF_LEVEL_LABELS: Record<string, string> = {
  known: "已确知",
  partially_informed: "部分知情",
  unaware: "尚不知情",
  misled: "被误导",
};

const EVENT_STATUS_LABELS: Record<TheaterMindEventStatus, string> = {
  proposed: "待审阅提案",
  confirmed: "已确认生效",
  rejected: "已驳回",
  withdrawn: "已撤回（保留历史）",
  needs_review: "需复核",
};

const AGENDA_STATUS_LABELS: Record<TheaterMindAgendaStatus, string> = {
  intent: "意图",
  opportunity: "契机",
  action: "行动中",
  outcome: "已落定",
  deferred: "暂缓",
  cancelled: "已取消",
};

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

const OBLIGATION_KIND_LABELS: Record<TheaterLedgerObligationKind, string> = {
  debt: "欠款",
  delivery: "交付",
  supply_contract: "供货",
  lease: "租约",
  custom: "契约",
};

const OBLIGATION_STATUS_LABELS: Record<TheaterLedgerObligationStatus, string> = {
  open: "未决",
  partially_settled: "部分履约",
  fulfilled: "已结清",
  waived: "已豁免",
  disputed: "争议中",
  cancelled: "已取消",
};

function makeLedgerReceiptId(prefix: string): string {
  return `${prefix}_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 8)}`;
}

function parseDecimalToScaledInt(
  raw: string,
  fixedScale?: number,
): { amount: number; scale: number } | null {
  const cleaned = raw.trim().replace(/,/g, "");
  if (!cleaned) return null;
  if (!/^\d+(?:\.\d+)?$/.test(cleaned)) return null;
  const num = Number(cleaned);
  if (!Number.isFinite(num) || num < 0) return null;
  if (typeof fixedScale === "number") {
    const safeScale = Math.max(0, Math.min(6, Math.trunc(fixedScale)));
    const scaled = Math.round(num * 10 ** safeScale);
    if (!Number.isSafeInteger(scaled)) return null;
    return { amount: scaled, scale: safeScale };
  }
  const dotIdx = cleaned.indexOf(".");
  const fracLen = dotIdx >= 0 ? Math.min(2, cleaned.length - dotIdx - 1) : 0;
  const scaled = Math.round(num * 10 ** fracLen);
  if (!Number.isSafeInteger(scaled)) return null;
  return { amount: scaled, scale: fracLen };
}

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

function extractNodePreviewText(node: TheaterStoryNode | undefined): string {
  if (!node) return "";
  const beatsText = (node.stageTurn?.beats ?? [])
    .map((b) => b.displayText?.trim())
    .filter(Boolean)
    .join("\n");
  const fallback = node.stageTurn?.rawOutput?.trim() ?? "";
  const full = beatsText || fallback;
  if (full.length <= 420) return full;
  return `${full.slice(0, 420)}…`;
}

interface WorldRuleDraft {
  id: string;
  cardRevision: string;
  title: string;
  premiseAId: string;
  premiseASourceId: string;
  premiseAText: string;
  premiseBId: string;
  premiseBSourceId: string;
  premiseBText: string;
  audience: WorldAudienceScope;
  place: string;
  era: string;
  triggersRaw: string;
  weakestConsequence: string;
  invalidatingEvidenceRaw: string;
  enabled: boolean;
  approvedByDirector: boolean;
}

function createEmptyWorldRuleDraft(defaultCardRevision: string): WorldRuleDraft {
  const id = `world_rule_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`;
  return {
    id,
    cardRevision: defaultCardRevision,
    title: "",
    premiseAId: `${id}_a`,
    premiseASourceId: "",
    premiseAText: "",
    premiseBId: `${id}_b`,
    premiseBSourceId: "",
    premiseBText: "",
    audience: "public",
    place: "",
    era: "",
    triggersRaw: "",
    weakestConsequence: "",
    invalidatingEvidenceRaw: "",
    enabled: true,
    approvedByDirector: true,
  };
}

function worldRuleToDraft(rule: WorldCuratedRule): WorldRuleDraft {
  return {
    id: rule.id,
    cardRevision: rule.cardRevision ?? "",
    title: rule.title ?? "",
    premiseAId: rule.premiseA?.id || `${rule.id}_a`,
    premiseASourceId: rule.premiseA?.sourceId ?? "",
    premiseAText: rule.premiseA?.text ?? "",
    premiseBId: rule.premiseB?.id || `${rule.id}_b`,
    premiseBSourceId: rule.premiseB?.sourceId ?? "",
    premiseBText: rule.premiseB?.text ?? "",
    audience: rule.scope?.audience === "restricted" ? "restricted" : "public",
    place: rule.scope?.place ?? "",
    era: rule.scope?.era ?? "",
    triggersRaw: (rule.triggers ?? []).join(", "),
    weakestConsequence: rule.weakestConsequence ?? "",
    invalidatingEvidenceRaw: (rule.invalidatingEvidence ?? []).join(", "),
    enabled: Boolean(rule.enabled),
    approvedByDirector: Boolean(rule.approvedByDirector),
  };
}

function splitCommaList(raw: string): string[] {
  return raw
    .split(/[,，\n]/)
    .map((s) => s.trim())
    .filter(Boolean);
}

function countUnicodeScalars(text: string): number {
  return Array.from(text).length;
}

export interface TheaterPersonaAnalyzerPanelProps {
  activeSession: TheaterSession;
  availableModelGroups: Array<{ provider: string; models: string[] }>;
  running: boolean;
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
  saving,
  directorMode: controlledDirectorMode,
  onDirectorModeChange,
  onUpdateAnalyzer,
  onRunAnalyzer,
  onUpdateDossierEntry,
  onShowNotice,
}) => {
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

  // Director Mode MindJournal state (strictly cleared on session/branch switch)
  const [historyPage, setHistoryPage] = useState<TheaterMindHistoryPage | null>(null);
  const [historyLoading, setHistoryLoading] = useState(false);
  const [historyError, setHistoryError] = useState<string | null>(null);
  const [selectedActorId, setSelectedActorId] = useState<string | null>(null);
  const [mobileShowDetail, setMobileShowDetail] = useState(false);
  const [reviewBusyTargetId, setReviewBusyTargetId] = useState<string | null>(null);
  const [reviewConflictReason, setReviewConflictReason] = useState<string | null>(null);
  const [editingClaimId, setEditingClaimId] = useState<string | null>(null);
  const [claimEditDraft, setClaimEditDraft] = useState("");
  const [claimEditReason, setClaimEditReason] = useState("");
  const [deltasExpanded, setDeltasExpanded] = useState(false);
  const [loadingMoreDeltas, setLoadingMoreDeltas] = useState(false);
  const [inspectedSource, setInspectedSource] = useState<{
    nodeId?: string;
    evidenceId?: string;
  } | null>(null);

  // W2a opt-in local world inference toggle (strictly independent of personaAnalyzer / universalStatus)
  const [worldInferenceEnabled, setWorldInferenceEnabled] = useState<boolean>(
    Boolean(activeSession.worldInferenceEnabled),
  );
  const [worldInferenceSaving, setWorldInferenceSaving] = useState(false);

  // W2b director-curated rules state (strictly gated inside Director View, capped at 8/card)
  const theaterSnapshot = useTheaterSessionStore((s) => s.theaterSnapshot);
  const activeCard = useTheaterSessionStore((s) => s.activeCard);
  const activeCardId = activeSession.cardId;
  const defaultCardRevision = useMemo(() => {
    const ver = activeCard?.characterVersion?.trim();
    return ver || "v1";
  }, [activeCard?.characterVersion]);

  const storeCardWorldRules = useMemo<WorldCuratedRule[]>(() => {
    if (!activeCardId) return [];
    const raw = theaterSnapshot?.cardWorldInferenceRules?.[activeCardId];
    return Array.isArray(raw)
      ? raw.slice(0, WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD)
      : [];
  }, [theaterSnapshot?.cardWorldInferenceRules, activeCardId]);

  const [worldRules, setWorldRules] = useState<WorldCuratedRule[]>(storeCardWorldRules);
  const [worldRulesExpanded, setWorldRulesExpanded] = useState(false);
  const [worldRulesSaving, setWorldRulesSaving] = useState(false);
  const [worldRuleDraft, setWorldRuleDraft] = useState<WorldRuleDraft | null>(null);
  const [editingWorldRuleId, setEditingWorldRuleId] = useState<string | null>(null);
  const [worldRuleFormError, setWorldRuleFormError] = useState<string | null>(null);

  // Phase 5A: Universal Per-Card World Laws cache (0 extra per-turn LLM calls)
  const storeCardWorldLaws = useMemo<TheaterCardWorldLawsCache | null>(() => {
    if (!activeCardId) return null;
    return theaterSnapshot?.cardWorldLaws?.[activeCardId] ?? null;
  }, [theaterSnapshot?.cardWorldLaws, activeCardId]);
  const [worldLawsCache, setWorldLawsCache] = useState<TheaterCardWorldLawsCache | null>(
    storeCardWorldLaws,
  );
  const [worldLawsPreview, setWorldLawsPreview] = useState<WorldLawsDistillationPreview | null>(
    null,
  );
  const [worldLawsStale, setWorldLawsStale] = useState(false);
  const [worldLawsLoading, setWorldLawsLoading] = useState(false);
  const [worldLawsDistilling, setWorldLawsDistilling] = useState(false);
  const [worldLawsSaving, setWorldLawsSaving] = useState(false);
  const [worldLawsError, setWorldLawsError] = useState<string | null>(null);
  const [worldLawsExpanded, setWorldLawsExpanded] = useState(true);
  const worldLawsFetchSeqRef = useRef(0);

  // Phase 5.1A: Unified Play Mode & 3-Tier Token Budget selector
  const activePlayMode: TheaterPlayMode = activeSession.playMode ?? "original";
  const activeBudgetTier: TheaterBudgetTier = activeSession.budgetTier ?? "standard";
  const [modeBudgetSaving, setModeBudgetSaving] = useState(false);

  // Lean Phase 5B: Deterministic Obligation / Contract tracker
  const [ledgerSummary, setLedgerSummary] = useState<TheaterResourceLedgerSummary | null>(
    activeSession.resourceLedgerSummary ?? null,
  );
  const [ledgerLoading, setLedgerLoading] = useState(false);
  const [ledgerBusyId, setLedgerBusyId] = useState<string | null>(null);
  const [ledgerError, setLedgerError] = useState<string | null>(null);
  const [closedObligationsExpanded, setClosedObligationsExpanded] = useState(false);
  const [newObligationOpen, setNewObligationOpen] = useState(false);
  const [newObTitle, setNewObTitle] = useState("");
  const [newObKind, setNewObKind] = useState<TheaterLedgerObligationKind>("debt");
  const [newObCreditor, setNewObCreditor] = useState("");
  const [newObDebtor, setNewObDebtor] = useState("");
  const [newObUnit, setNewObUnit] = useState("G");
  const [newObAmount, setNewObAmount] = useState("");
  const [newObDueHint, setNewObDueHint] = useState("");
  const [activeLedgerAction, setActiveLedgerAction] = useState<{
    obligationId: string;
    mode: "settle" | "extend";
  } | null>(null);
  const [settleAmountInput, setSettleAmountInput] = useState("");
  const [settleResourceId, setSettleResourceId] = useState("");
  const [extendDueInput, setExtendDueInput] = useState("");
  const ledgerFetchSeqRef = useRef(0);

  const fetchSeqRef = useRef(0);
  const activeSessionId = activeSession.id;
  const activeLeafId = activeSession.activeLeafId ?? "";
  const mindSummary = activeSession.mindJournalSummary;
  const journalRevision = mindSummary?.journalRevision ?? 0;

  useEffect(() => {
    setWorldInferenceEnabled(Boolean(activeSession.worldInferenceEnabled));
  }, [activeSessionId, activeSession.worldInferenceEnabled]);

  useEffect(() => {
    setWorldRules(storeCardWorldRules);
  }, [activeCardId, storeCardWorldRules]);

  // Phase 5A / 5.1B: Fetch per-card World Laws cache & token/coverage preview on card or tier change
  useEffect(() => {
    const seq = ++worldLawsFetchSeqRef.current;
    setWorldLawsError(null);
    if (!activeCardId) {
      setWorldLawsCache(null);
      setWorldLawsPreview(null);
      setWorldLawsStale(false);
      return;
    }
    setWorldLawsCache(storeCardWorldLaws);
    setWorldLawsLoading(true);
    void theaterApi
      .getCardWorldLaws(activeCardId, {
        sessionId: activeSessionId,
        budgetTier: activeBudgetTier,
      })
      .then((res) => {
        if (seq !== worldLawsFetchSeqRef.current) return;
        setWorldLawsCache(res?.cache ?? null);
        setWorldLawsPreview(res?.preview ?? null);
        setWorldLawsStale(Boolean(res?.isStale));
      })
      .catch(() => {
        if (seq !== worldLawsFetchSeqRef.current) return;
        // Keep snapshot cache if available without blocking UI
      })
      .finally(() => {
        if (seq === worldLawsFetchSeqRef.current) {
          setWorldLawsLoading(false);
        }
      });
  }, [activeCardId, activeSessionId, activeBudgetTier, storeCardWorldLaws]);

  // Lean Phase 5B: Sync deterministic ledger summary from active session or fetch on branch switch
  useEffect(() => {
    const seq = ++ledgerFetchSeqRef.current;
    setLedgerError(null);
    setActiveLedgerAction(null);
    setSettleAmountInput("");
    setExtendDueInput("");
    if (activeSession.resourceLedgerSummary) {
      setLedgerSummary(activeSession.resourceLedgerSummary);
      setLedgerLoading(false);
      return;
    }
    if (!activeSessionId) {
      setLedgerSummary(null);
      return;
    }
    setLedgerLoading(true);
    void theaterApi
      .getResourceLedger(activeSessionId)
      .then((res) => {
        if (seq !== ledgerFetchSeqRef.current) return;
        setLedgerSummary(res?.summary ?? null);
      })
      .catch(() => {
        if (seq !== ledgerFetchSeqRef.current) return;
        setLedgerSummary(null);
      })
      .finally(() => {
        if (seq === ledgerFetchSeqRef.current) {
          setLedgerLoading(false);
        }
      });
  }, [activeSessionId, activeLeafId, activeSession.resourceLedgerSummary]);

  // Immediate stale-state cleanup on session switch (also exits Director Mode)
  useEffect(() => {
    fetchSeqRef.current += 1;
    setDirectorMode(false);
    setHistoryPage(null);
    setSelectedActorId(null);
    setHistoryError(null);
    setReviewConflictReason(null);
    setEditingClaimId(null);
    setInspectedSource(null);
    setMobileShowDetail(false);
    setDeltasExpanded(false);
    setWorldRulesExpanded(false);
    setWorldRuleDraft(null);
    setEditingWorldRuleId(null);
    setWorldRuleFormError(null);
    setNewObligationOpen(false);
    setActiveLedgerAction(null);
    setLedgerError(null);
    setClosedObligationsExpanded(false);
  }, [activeSessionId, setDirectorMode]);

  // Immediate stale-state cleanup on branch switch (leafId change) so previous
  // branch's async actor details never flash.
  useEffect(() => {
    fetchSeqRef.current += 1;
    setHistoryPage(null);
    setHistoryError(null);
    setReviewConflictReason(null);
    setEditingClaimId(null);
    setInspectedSource(null);
    setDeltasExpanded(false);
  }, [activeLeafId]);

  useEffect(() => {
    if (!editingEntryId && !editingClaimId) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      setEditingEntryId(null);
      setEditingClaimId(null);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [editingEntryId, editingClaimId]);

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

  // Story node lookup map for read-only source turn previews (NEVER calls selectNode!)
  const storyNodeMap = useMemo(() => {
    const map = new Map<string, { node: TheaterStoryNode; index: number }>();
    const nodes = activeSession.storyNodes ?? [];
    nodes.forEach((node, index) => {
      map.set(node.id, { node, index: index + 1 });
    });
    return map;
  }, [activeSession.storyNodes]);

  const evidenceMap = useMemo(() => {
    const map = new Map<string, TheaterMindEvidenceRef>();
    for (const ev of historyPage?.evidence ?? []) {
      map.set(ev.id, ev);
    }
    return map;
  }, [historyPage?.evidence]);

  const fetchMindHistory = useCallback(
    async (opts?: {
      actorId?: string | null;
      cursor?: number;
      appendDeltas?: boolean;
    }) => {
      const seq = ++fetchSeqRef.current;
      const reqSessionId = activeSessionId;
      const reqLeafId = activeLeafId || undefined;
      if (opts?.appendDeltas) {
        setLoadingMoreDeltas(true);
      } else {
        setHistoryLoading(true);
        setHistoryError(null);
      }
      try {
        const page = await theaterApi.getMindHistory({
          sessionId: reqSessionId,
          leafId: reqLeafId,
          actorId: opts?.actorId ?? undefined,
          directorMode: true,
          cursor: opts?.cursor ?? 0,
          limit: 30,
        });
        // Discard stale response if session/branch/request changed mid-flight (T11)
        if (seq !== fetchSeqRef.current) return;
        if (page.sessionId && page.sessionId !== reqSessionId) return;

        setHistoryPage((prev) => {
          if (opts?.appendDeltas && prev && prev.selectedActorId === page.selectedActorId) {
            const seenDeltaIds = new Set(prev.deltas.map((d) => d.id));
            const mergedDeltas = [
              ...prev.deltas,
              ...page.deltas.filter((d) => !seenDeltaIds.has(d.id)),
            ];
            const seenEvIds = new Set(prev.evidence.map((e) => e.id));
            const mergedEvidence = [
              ...prev.evidence,
              ...page.evidence.filter((e) => !seenEvIds.has(e.id)),
            ];
            return {
              ...page,
              deltas: mergedDeltas,
              evidence: mergedEvidence,
            };
          }
          return page;
        });
        if (page.selectedActorId) {
          setSelectedActorId(page.selectedActorId);
        } else if (page.actors.length > 0 && !opts?.actorId) {
          setSelectedActorId(page.actors[0].actorId);
        }
      } catch (err) {
        if (seq !== fetchSeqRef.current) return;
        setHistoryError(String(err));
      } finally {
        if (seq === fetchSeqRef.current) {
          setHistoryLoading(false);
          setLoadingMoreDeltas(false);
        }
      }
    },
    [activeSessionId, activeLeafId],
  );

  // Fetch MindJournal history whenever Director Mode is active or session/leaf/journalRevision updates
  useEffect(() => {
    if (!directorMode) return;
    void fetchMindHistory({ actorId: selectedActorId });
  }, [directorMode, activeSessionId, activeLeafId, journalRevision, selectedActorId, fetchMindHistory]);

  const handleReviewMindChange = async (params: {
    actorId: string;
    expectedRevision: number;
    targetId: string;
    action: TheaterMindReviewAction;
    editedText?: string;
    reason?: string;
    successNotice: string;
  }) => {
    const seq = fetchSeqRef.current;
    setReviewBusyTargetId(params.targetId);
    setReviewConflictReason(null);
    try {
      const res = await theaterApi.reviewMindChange({
        sessionId: activeSessionId,
        leafId: activeLeafId || undefined,
        actorId: params.actorId,
        expectedRevision: params.expectedRevision,
        targetId: params.targetId,
        action: params.action,
        editedText: params.editedText,
        reason: params.reason,
      });
      if (seq !== fetchSeqRef.current) return;
      if (!res.applied) {
        const msg =
          res.conflictReason ||
          `版本已变更（当前最新 r${res.actorRevision}），请刷新后再操作。`;
        setReviewConflictReason(msg);
        onShowNotice(`审阅未生效：${msg}`);
        return;
      }
      setEditingClaimId(null);
      setClaimEditDraft("");
      setClaimEditReason("");
      if (res.actorView) {
        setHistoryPage((prev) =>
          prev
            ? {
                ...prev,
                journalRevision: res.journalRevision,
                actors: res.summary?.actors ?? prev.actors,
                actorView: res.actorView,
              }
            : prev,
        );
      }
      onShowNotice(params.successNotice);
      // Reload full paged history (including new delta) for this actor
      void fetchMindHistory({ actorId: params.actorId });
    } catch (err) {
      if (seq !== fetchSeqRef.current) return;
      const msg = String(err);
      setReviewConflictReason(msg);
      onShowNotice(`审阅请求失败：${msg}`);
    } finally {
      if (seq === fetchSeqRef.current) {
        setReviewBusyTargetId(null);
      }
    }
  };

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
    ? "未启用（不调用旁路模型）"
    : activeCadence === "manual"
      ? "仅手动触发（不自动调用旁路）"
      : `自动旁路推演（每 ${config?.cycleLength ?? 2} 轮）`;

  const cardPrefStatus = (() => {
    const src = (config?.sourceLabel ?? "").trim();
    if (!src) return "会话默认模板";
    if (src.toLowerCase().includes("card") || src.includes("角色卡")) {
      return `继承卡内偏好（${src}）`;
    }
    if (rubyActive) return `卡内 / 导入 RUBY（${src}）`;
    return `模板：${activeModeMeta.label}`;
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

  const persistCardWorldRules = async (
    nextRules: WorldCuratedRule[],
    successNotice: string,
  ): Promise<boolean> => {
    if (!activeCardId || worldRulesSaving) return false;
    const capped = nextRules.slice(0, WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD);
    setWorldRulesSaving(true);
    setWorldRuleFormError(null);
    try {
      const res = await theaterApi.setCardWorldRules({
        cardId: activeCardId,
        rules: capped,
      });
      const committed = Array.isArray(res?.rules)
        ? res.rules.slice(0, WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD)
        : capped;
      setWorldRules(committed);
      const handlers = theaterSessionStore.getHandlers();
      handlers.setTheaterSnapshot((prev) => {
        if (!prev) return prev;
        return {
          ...prev,
          cardWorldInferenceRules: res?.cardWorldInferenceRules ?? {
            ...(prev.cardWorldInferenceRules ?? {}),
            [activeCardId]: committed,
          },
        };
      });
      onShowNotice(successNotice);
      return true;
    } catch (err) {
      const msg = String(err);
      setWorldRuleFormError(`保存失败：${msg}`);
      onShowNotice(`保存世界规律失败：${msg}`);
      return false;
    } finally {
      setWorldRulesSaving(false);
    }
  };

  const handleOpenAddWorldRule = () => {
    if (worldRules.length >= WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD) {
      onShowNotice(`每张角色卡最多保存 ${WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD} 条世界规律`);
      return;
    }
    theaterFoley.playClick("soft");
    setWorldRulesExpanded(true);
    setEditingWorldRuleId(null);
    setWorldRuleFormError(null);
    setWorldRuleDraft(createEmptyWorldRuleDraft(defaultCardRevision));
  };

  const handleOpenEditWorldRule = (rule: WorldCuratedRule) => {
    theaterFoley.playClick("soft");
    setWorldRulesExpanded(true);
    setEditingWorldRuleId(rule.id);
    setWorldRuleFormError(null);
    setWorldRuleDraft(worldRuleToDraft(rule));
  };

  const handleSaveWorldRuleDraft = async () => {
    if (!worldRuleDraft) return;
    const title = worldRuleDraft.title.trim();
    const premiseASourceId = worldRuleDraft.premiseASourceId.trim();
    const premiseAText = worldRuleDraft.premiseAText.trim();
    const premiseBSourceId = worldRuleDraft.premiseBSourceId.trim();
    const premiseBText = worldRuleDraft.premiseBText.trim();
    const weakestConsequence = worldRuleDraft.weakestConsequence.trim();

    if (!title) {
      setWorldRuleFormError("请填写规律标题。");
      return;
    }
    if (!premiseASourceId || !premiseAText || !premiseBSourceId || !premiseBText) {
      setWorldRuleFormError("前提 A 与前提 B 均须填写来源 ID 与具体内容。");
      return;
    }
    if (premiseASourceId === premiseBSourceId) {
      setWorldRuleFormError("前提 A 与前提 B 必须来自两个独立来源（来源 ID 不可相同）。");
      return;
    }
    if (!weakestConsequence) {
      setWorldRuleFormError("请填写最弱具体后果（供场景观测，≤120 字）。");
      return;
    }

    const nextRule: WorldCuratedRule = {
      id: worldRuleDraft.id.trim() || `world_rule_${Date.now().toString(36)}`,
      cardRevision: worldRuleDraft.cardRevision.trim() || defaultCardRevision,
      title,
      premiseA: {
        id: worldRuleDraft.premiseAId.trim() || `${worldRuleDraft.id}_a`,
        sourceId: premiseASourceId,
        text: premiseAText,
      },
      premiseB: {
        id: worldRuleDraft.premiseBId.trim() || `${worldRuleDraft.id}_b`,
        sourceId: premiseBSourceId,
        text: premiseBText,
      },
      scope: {
        audience: worldRuleDraft.audience,
        ...(worldRuleDraft.place.trim() ? { place: worldRuleDraft.place.trim() } : {}),
        ...(worldRuleDraft.era.trim() ? { era: worldRuleDraft.era.trim() } : {}),
      },
      triggers: splitCommaList(worldRuleDraft.triggersRaw),
      weakestConsequence,
      invalidatingEvidence: splitCommaList(worldRuleDraft.invalidatingEvidenceRaw),
      enabled: worldRuleDraft.enabled,
      approvedByDirector: worldRuleDraft.approvedByDirector,
    };

    const isEditing = editingWorldRuleId !== null;
    if (!isEditing && worldRules.length >= WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD) {
      setWorldRuleFormError(
        `已达每卡上限（最多 ${WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD} 条）。`,
      );
      return;
    }

    const nextList = isEditing
      ? worldRules.map((r) => (r.id === editingWorldRuleId ? nextRule : r))
      : [...worldRules, nextRule];

    const ok = await persistCardWorldRules(
      nextList,
      isEditing ? `已更新世界规律「${title}」` : `已新增世界规律「${title}」`,
    );
    if (ok) {
      setWorldRuleDraft(null);
      setEditingWorldRuleId(null);
    }
  };

  const handleToggleWorldRuleField = async (
    ruleId: string,
    field: "enabled" | "approvedByDirector",
  ) => {
    const target = worldRules.find((r) => r.id === ruleId);
    if (!target) return;
    const nextVal = !target[field];
    const nextList = worldRules.map((r) =>
      r.id === ruleId ? { ...r, [field]: nextVal } : r,
    );
    await persistCardWorldRules(
      nextList,
      field === "enabled"
        ? nextVal
          ? `已启用规律「${target.title}」`
          : `已停用规律「${target.title}」`
        : nextVal
          ? `已确认规律「${target.title}」`
          : `已取消导演确认「${target.title}」`,
    );
  };

  const handleDeleteWorldRule = async (rule: WorldCuratedRule) => {
    const nextList = worldRules.filter((r) => r.id !== rule.id);
    const ok = await persistCardWorldRules(nextList, `已删除世界规律「${rule.title}」`);
    if (ok && editingWorldRuleId === rule.id) {
      setWorldRuleDraft(null);
      setEditingWorldRuleId(null);
    }
  };

  // Phase 5A: Universal Per-Card World Laws handlers
  const worldLaws = worldLawsCache?.laws ?? [];
  const enabledWorldLawsCount = worldLaws.filter((l) => l.enabled).length;

  const syncCardWorldLawsIntoSnapshot = (cache: TheaterCardWorldLawsCache) => {
    if (!activeCardId) return;
    const handlers = theaterSessionStore.getHandlers();
    handlers.setTheaterSnapshot((prev) => {
      if (!prev) return prev;
      return {
        ...prev,
        cardWorldLaws: {
          ...(prev.cardWorldLaws ?? {}),
          [activeCardId]: cache,
        },
      };
    });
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
            ? "原卡模式（0 额外模型调用）"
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

  const handleDistillCardWorldLaws = async (forceRefresh: boolean) => {
    if (!activeCardId || worldLawsDistilling || worldLawsSaving) return;
    theaterFoley.playClick("brass");
    setWorldLawsDistilling(true);
    setWorldLawsError(null);
    try {
      const res = await theaterApi.distillCardWorldLaws({
        cardId: activeCardId,
        sessionId: activeSessionId,
        forceRefresh,
        budgetTier: activeBudgetTier,
      });
      setWorldLawsCache(res.cache);
      if (res.preview) setWorldLawsPreview(res.preview);
      setWorldLawsStale(false);
      setWorldLawsExpanded(true);
      syncCardWorldLawsIntoSnapshot(res.cache);
      onShowNotice(
        res.cached
          ? `已读取本卡世界规律缓存（${res.cache.laws.length} 条 · 0 额外调用）`
          : `已提炼 ${res.generatedCount} 条本卡世界规律并缓存`,
      );
    } catch (err) {
      const msg = String(err);
      setWorldLawsError(msg);
      onShowNotice(`提炼世界规律失败：${msg}`);
    } finally {
      setWorldLawsDistilling(false);
    }
  };

  const persistCardWorldLaws = async (
    nextLaws: TheaterWorldLawItem[],
    successNotice: string,
  ) => {
    if (!activeCardId || worldLawsSaving || worldLawsDistilling) return;
    setWorldLawsSaving(true);
    setWorldLawsError(null);
    try {
      const res = await theaterApi.saveCardWorldLaws({
        cardId: activeCardId,
        laws: nextLaws.slice(0, WORLD_LAWS_MAX_PER_CARD),
      });
      setWorldLawsCache(res.cache);
      syncCardWorldLawsIntoSnapshot(res.cache);
      onShowNotice(successNotice);
    } catch (err) {
      const msg = String(err);
      setWorldLawsError(`保存失败：${msg}`);
      onShowNotice(`保存世界规律失败：${msg}`);
    } finally {
      setWorldLawsSaving(false);
    }
  };

  const handleToggleWorldLawEnabled = (law: TheaterWorldLawItem, enabledNext: boolean) => {
    theaterFoley.playClick("soft");
    const nextLaws = worldLaws.map((item) =>
      item.id === law.id
        ? { ...item, enabled: enabledNext, userEdited: true }
        : item,
    );
    void persistCardWorldLaws(
      nextLaws,
      enabledNext ? `已启用世界规律「${law.title}」` : `已停用世界规律「${law.title}」`,
    );
  };

  const handleDeleteWorldLaw = (law: TheaterWorldLawItem) => {
    theaterFoley.playClick("soft");
    const nextLaws = worldLaws.filter((item) => item.id !== law.id);
    void persistCardWorldLaws(nextLaws, `已删除世界规律「${law.title}」`);
  };

  // Lean Phase 5B: Deterministic Obligation / Ledger handlers
  const openObligations = ledgerSummary?.openObligations ?? [];
  const closedObligations = ledgerSummary?.closedObligations ?? [];
  const ledgerResources = ledgerSummary?.resources ?? [];

  const applyLedgerOpAndSync = async (params: {
    busyKey: string;
    receiptPrefix: string;
    op: TheaterLedgerOp;
    note?: string;
    successNotice: string;
  }): Promise<boolean> => {
    if (!activeSessionId || ledgerBusyId !== null) return false;
    setLedgerBusyId(params.busyKey);
    setLedgerError(null);
    try {
      const res = await theaterApi.applyLedgerOp({
        sessionId: activeSessionId,
        receiptId: makeLedgerReceiptId(params.receiptPrefix),
        op: params.op,
        note: params.note,
      });
      setLedgerSummary(res.summary);
      const handlers = theaterSessionStore.getHandlers();
      if (res.session) {
        handlers.onSessionUpdated(res.session);
      } else {
        handlers.setActiveSession((prev) =>
          prev && prev.id === activeSessionId
            ? { ...prev, resourceLedgerSummary: res.summary }
            : prev,
        );
      }
      onShowNotice(params.successNotice);
      return true;
    } catch (err) {
      const msg = String(err);
      setLedgerError(msg);
      onShowNotice(`契约核销未生效：${msg}`);
      return false;
    } finally {
      setLedgerBusyId(null);
    }
  };

  const handleConfirmPartialSettlement = async (ob: TheaterLedgerObligation) => {
    const parsed = parseDecimalToScaledInt(settleAmountInput, ob.scale);
    if (!parsed || parsed.amount <= 0) {
      setLedgerError("请输入大于 0 的履约数量。");
      return;
    }
    theaterFoley.playClick("brass");
    const ok = await applyLedgerOpAndSync({
      busyKey: ob.id,
      receiptPrefix: "settle",
      op: {
        op: "record_settlement",
        obligationId: ob.id,
        amount: parsed.amount,
        ...(settleResourceId ? { resourceId: settleResourceId } : {}),
        markFulfilled: false,
      },
      note: `部分履约 ${settleAmountInput.trim()} ${ob.unit}`.trim(),
      successNotice: `已登记「${ob.title}」部分履约`,
    });
    if (ok) {
      setActiveLedgerAction(null);
      setSettleAmountInput("");
      setSettleResourceId("");
    }
  };

  const handleMarkObligationFulfilled = async (ob: TheaterLedgerObligation) => {
    theaterFoley.playClick("brass");
    const ok = await applyLedgerOpAndSync({
      busyKey: ob.id,
      receiptPrefix: "fulfill",
      op: {
        op: "transition_obligation",
        obligationId: ob.id,
        nextStatus: "fulfilled",
      },
      note: "玩家/导演标记结清",
      successNotice: `已标记「${ob.title}」结清，关联催收规则即时终止`,
    });
    if (ok && activeLedgerAction?.obligationId === ob.id) {
      setActiveLedgerAction(null);
    }
  };

  const handleConfirmExtendDue = async (ob: TheaterLedgerObligation) => {
    const nextDue = extendDueInput.trim();
    if (!nextDue) {
      setLedgerError("请填写新的期限提示。");
      return;
    }
    theaterFoley.playClick("soft");
    const ok = await applyLedgerOpAndSync({
      busyKey: ob.id,
      receiptPrefix: "extend",
      op: {
        op: "extend_due",
        obligationId: ob.id,
        newDueHint: nextDue,
      },
      note: `展期至 ${nextDue}`,
      successNotice: `已为「${ob.title}」展期至「${nextDue}」`,
    });
    if (ok) {
      setActiveLedgerAction(null);
      setExtendDueInput("");
    }
  };

  const handleCreateObligation = async () => {
    const title = newObTitle.trim();
    const creditor = newObCreditor.trim();
    const debtor = newObDebtor.trim();
    const unit = newObUnit.trim();
    const dueHint = newObDueHint.trim();
    if (!title) {
      setLedgerError("请填写契约或事项标题。");
      return;
    }
    if (!creditor || !debtor) {
      setLedgerError("请填写债权方与债务方。");
      return;
    }
    let scale = 0;
    let remaining: { kind: "unknown" } | { kind: "known"; amount: number; scale?: number } = {
      kind: "unknown",
    };
    if (newObAmount.trim()) {
      const parsed = parseDecimalToScaledInt(newObAmount);
      if (!parsed || parsed.amount <= 0) {
        setLedgerError("剩余数量请填写正数，或留空记为「未知」。");
        return;
      }
      scale = parsed.scale;
      remaining = { kind: "known", amount: parsed.amount, scale };
    }
    const id = `ob_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`;
    theaterFoley.playClick("brass");
    const ok = await applyLedgerOpAndSync({
      busyKey: "__create__",
      receiptPrefix: "upsert_ob",
      op: {
        op: "upsert_obligation",
        id,
        title,
        kind: newObKind,
        creditor,
        debtor,
        unit,
        scale,
        remaining,
        dueHint: dueHint || null,
        extinguishesRuleIds: [],
        extinguishesAgendaTags: [],
        evidenceNote: "",
      },
      note: `登记契约「${title}」`,
      successNotice: `已记录新契约「${title}」`,
    });
    if (ok) {
      setNewObligationOpen(false);
      setNewObTitle("");
      setNewObCreditor("");
      setNewObDebtor("");
      setNewObAmount("");
      setNewObDueHint("");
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

  const startEditClaim = (claim: TheaterMindClaim) => {
    setEditingClaimId(claim.id);
    setClaimEditDraft(claim.text);
    setClaimEditReason("");
  };

  const renderNodeChip = (nodeId: string, prefix?: string) => {
    const hit = storyNodeMap.get(nodeId);
    const label = hit ? `#${hit.index}` : nodeId.slice(0, 8);
    return (
      <button
        key={`${prefix ?? "n"}-${nodeId}`}
        type="button"
        onClick={() => {
          theaterFoley.playClick("soft");
          setInspectedSource({ nodeId });
        }}
        title={`只读查看节点 ${nodeId}（不移动当前续写分支）`}
        className="inline-flex items-center gap-1 rounded border border-[#D4C09B] bg-[#FFFDF8] px-1.5 py-0.5 font-mono text-[11px] text-[#38487E] transition-colors hover:border-[#38487E] hover:bg-[#EEF1F8] cursor-pointer"
      >
        {prefix ? <span className="font-sans text-[#7D6A50]">{prefix}</span> : null}
        <span>{label}</span>
      </button>
    );
  };

  const renderEvidenceChip = (evidenceId: string) => {
    const ev = evidenceMap.get(evidenceId);
    return (
      <button
        key={`ev-${evidenceId}`}
        type="button"
        onClick={() => {
          theaterFoley.playClick("soft");
          setInspectedSource({ evidenceId, nodeId: ev?.nodeId });
        }}
        title={ev ? `${ev.kind} · ${ev.sourceId}` : `查看证据 ${evidenceId}`}
        className={`inline-flex items-center gap-1 rounded border px-1.5 py-0.5 font-mono text-[11px] transition-colors cursor-pointer ${
          ev?.invalidated
            ? "border-[#D4C09B] bg-[#F5ECD9] text-[#8A7455] line-through"
            : "border-[#C5A265]/60 bg-[#FBF6EA] text-[#5D4A35] hover:border-[#7A2A34] hover:text-[#7A2A34]"
        }`}
      >
        <span>证:{ev ? ev.kind : evidenceId.slice(0, 8)}</span>
      </button>
    );
  };

  const activeActorView = historyPage?.actorView;
  const directorActors = historyPage?.actors ?? [];
  const unresolvedConflicts = (activeActorView?.conflicts ?? []).filter((c) => !c.resolved);

  const inspectedEvidence = inspectedSource?.evidenceId
    ? evidenceMap.get(inspectedSource.evidenceId)
    : undefined;
  const inspectedNodeId = inspectedSource?.nodeId ?? inspectedEvidence?.nodeId;
  const inspectedNodeInfo = inspectedNodeId ? storyNodeMap.get(inspectedNodeId) : undefined;

  return (
    <div
      data-testid="persona-analyzer-panel"
      className="flex-1 min-h-0 overflow-y-auto space-y-4 p-4 font-sans text-[12.5px]"
    >
      {/* Phase 5.1A: Unified Play Mode & Modern Long-Context Token Budget Card */}
      <div
        data-testid="theater-play-mode-card"
        className="rounded-xl border border-[#C5A265]/75 bg-[#FBF6EA] p-3 space-y-2.5"
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="font-semibold text-[12.5px] text-[#2F231D]">
              游玩模式 · 统一入口
            </span>
            {rubyActive && config && (
              <span className="rounded-full border border-[#9E3B49]/35 bg-[#F8E7E2] px-2 py-0.5 text-[10.5px] font-medium text-[#7A2A34]">
                已自动保护本卡 RUBY 任务（{config.tasks.length} 项）
              </span>
            )}
          </div>
          <span className="text-[11px] text-[#7D6A50]">
            同卡新开存档自动继承 · 既有存档保持原配置
          </span>
        </div>

        <div
          role="group"
          aria-label="游玩模式"
          className="grid grid-cols-3 gap-1.5"
        >
          {(
            [
              {
                key: "original" as const,
                label: "原卡模式",
                badge: null,
                desc: "仅原卡与预设 · 0 额外调用",
              },
              {
                key: "immersive" as const,
                label: "沉浸模式",
                badge: "推荐",
                desc: "世界细节 + 四元意识(每4轮) · 256K",
              },
              {
                key: "deep_sim" as const,
                label: "深度模拟",
                badge: null,
                desc: "四元意识(每2轮) + 全量世界 · 512K–1M",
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
                className={`rounded-lg border px-2.5 py-2 text-left transition-colors cursor-pointer disabled:opacity-55 ${
                  selected
                    ? "border-[#38487E] bg-[#38487E] text-[#FBF7EE]"
                    : "border-[#D4C09B] bg-[#FFFDF8] text-[#3B2E24] hover:border-[#7A541C]"
                }`}
              >
                <div className="flex items-center justify-between gap-1">
                  <span className="font-semibold text-[12px]">{item.label}</span>
                  {item.badge && (
                    <span
                      className={`rounded-full px-1.5 py-0.5 text-[10px] leading-none ${
                        selected
                          ? "border border-[#FBF7EE]/45 text-[#FBF7EE]"
                          : "bg-[#EEF1F8] text-[#38487E]"
                      }`}
                    >
                      {item.badge}
                    </span>
                  )}
                </div>
                <div
                  className={`mt-1 text-[10.5px] leading-snug ${
                    selected ? "text-[#FBF7EE]/85" : "text-[#6E5C48]"
                  }`}
                >
                  {item.desc}
                </div>
              </button>
            );
          })}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[#E4D3B3] pt-2">
          <div className="space-y-0.5">
            <span className="text-[11.5px] font-medium text-[#5D4A35]">
              Token 预算档位（长上下文统一计量）
            </span>
            <div className="text-[10.5px] text-[#7D6A50]">
              {activeBudgetTier === "light"
                ? "正文 64K · 输出预留 8K · 世界提炼 32K · 意识分析 16K"
                : activeBudgetTier === "deep"
                  ? "正文 512K–1M · 输出预留 32K · 世界提炼 256K · 意识分析 128K"
                  : "正文 256K · 输出预留 16K · 世界提炼 96K · 意识分析 64K"}
            </div>
          </div>
          <div
            role="group"
            aria-label="Token 预算档位"
            className="inline-flex rounded-md border border-[#D4C09B] bg-[#FFFDF8] p-0.5"
          >
            {(
              [
                { key: "light" as const, label: "轻量 64K" },
                { key: "standard" as const, label: "标准 256K" },
                { key: "deep" as const, label: "深度 512K–1M" },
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
                  className={`rounded px-2 py-1 text-[11px] leading-tight transition-colors cursor-pointer disabled:opacity-55 ${
                    selected
                      ? "bg-[#38487E] text-[#FBF7EE] font-semibold"
                      : "text-[#5D4A35] hover:bg-[#F5ECD9]"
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

        {/* 4-Mode Segmented Switcher (opt-in living_mind_four alongside existing 3) */}
        <div className="space-y-2">
          <div
            data-testid="consciousness-mode-switcher"
            role="group"
            aria-label="意识推演模式"
            className="grid grid-cols-2 gap-1.5 rounded-lg border border-[#D4C09B] bg-[#F5ECD9] p-1 sm:grid-cols-4"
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
                  className={`flex items-center justify-center gap-1 rounded-md border px-2 py-1.5 text-[12px] leading-tight transition-colors cursor-pointer disabled:cursor-not-allowed ${
                    selected
                      ? "border-[#38487E] bg-[#38487E] text-[#FBF7EE] font-semibold"
                      : "border-transparent bg-transparent text-[#5D4A35] hover:bg-[#FFFDF8] hover:text-[#2F231D]"
                  }`}
                >
                  <span className="truncate">{mode.label}</span>
                  {mode.badge && (
                    <span
                      className={`shrink-0 rounded-full px-1.5 py-0.5 text-[10.5px] leading-none ${
                        selected
                          ? "border border-[#FBF7EE]/40 text-[#FBF7EE]"
                          : mode.badgeTone === "trial"
                            ? "bg-[#F8E7E2] text-[#7A2A34]"
                            : "bg-[#EEF1F8] text-[#38487E]"
                      }`}
                    >
                      {mode.badge}
                    </span>
                  )}
                  {mode.key === "universal" && rubyActive && !selected && (
                    <span className="shrink-0 rounded-full bg-[#F8E7E2] px-1.5 py-0.5 text-[10.5px] leading-none text-[#7A2A34]">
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

        {/* Concise Status Summary & Spoiler-Gated Director Mode Toggle */}
        <div className="rounded-lg border border-[#D8C29B] bg-[#F5ECD9] px-3 py-2 text-[12px] text-[#5D4A35] space-y-1.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="inline-flex items-center gap-1.5">
              <SparklesIcon className="h-3.5 w-3.5 shrink-0 text-[#7A2A34]" />
              <span>@D2 打包注入 · 关闭即零缓存损耗 · 随分支回溯</span>
            </span>
            <span className="shrink-0 font-medium text-[#7D6A50]">
              {enabled ? "已开启" : "未开启"}
            </span>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 border-t border-[#DECBA8] pt-1.5 text-[11.5px] text-[#6E5C48]">
            <span>{backgroundCallStatus}</span>
            <span>{cardPrefStatus}</span>
            <span className="inline-flex items-center gap-1 font-mono">
              <ClockIcon className="h-3 w-3 shrink-0" />
              <span>{lastUpdateStatus}</span>
            </span>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[#DECBA8] pt-2">
            <span className="text-[11.5px] text-[#6E5C48]">
              {directorMode
                ? "当前处于导演视角（含离场线索、隐性推测与待审阅演进）"
                : "当前处于玩家视角（已隐藏离场线索、私密推测与未确认提案）"}
            </span>
            {directorMode ? (
              <button
                type="button"
                data-testid="exit-director-mode-btn"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setDirectorMode(false);
                }}
                className="shrink-0 rounded-full border border-[#38487E] bg-[#38487E] px-3 py-1 text-[11.5px] font-semibold text-[#FBF7EE] transition-colors hover:opacity-90 cursor-pointer"
              >
                退出导演视角
              </button>
            ) : (
              <button
                type="button"
                data-testid="enter-director-mode-btn"
                onClick={() => {
                  theaterFoley.playClick("brass");
                  setDirectorMode(true);
                }}
                className="shrink-0 rounded-full border border-[#9E3B49] bg-[#FFFDF8] px-3 py-1 text-[11.5px] font-semibold text-[#7A2A34] transition-colors hover:bg-[#F8E7E2] cursor-pointer"
              >
                进入导演视角（含剧透）
              </button>
            )}
          </div>
        </div>

        {/* Failure fallback notice — preserves last good state instead of blanking */}
        {latestErrorMsg && (
          <div className="rounded-lg border border-[#9E3B49]/45 bg-[#F8E7E2] px-3 py-2 text-[12px] leading-relaxed text-[#7A2A34]">
            最近推演异常（已保留上次可用状态，未清空既有档案）：{latestErrorMsg}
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

          {/* W2a Opt-in Local World Details Toggle (strictly independent of Consciousness / Status) */}
          <div
            data-testid="world-inference-optin-block"
            className="space-y-1.5 border-t border-[#DECBA8] pt-3"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <label className="inline-flex items-center gap-2 cursor-pointer text-[12.5px] text-[#2F231D]">
                <GrimoireCheckbox
                  checked={worldInferenceEnabled}
                  disabled={worldInferenceSaving}
                  ariaLabel="世界细节（本地试验）"
                  onChange={(checked) => void handleToggleWorldInference(checked)}
                />
                <span className="font-semibold">世界细节（本地试验）</span>
              </label>
              <span
                className={`rounded-full px-2 py-0.5 text-[11px] font-medium ${
                  worldInferenceEnabled
                    ? "border border-[#38487E]/40 bg-[#EEF1F8] text-[#38487E]"
                    : "border border-[#D4C09B] bg-[#FFFDF8] text-[#7D6A50]"
                }`}
              >
                {worldInferenceSaving
                  ? "保存中…"
                  : worldInferenceEnabled
                    ? "已开启 · 零额外请求"
                    : "默认关闭"}
              </span>
            </div>
            <p className="pl-6 text-[11.5px] leading-relaxed text-[#6E5C48]">
              使用当前剧情中已知的日程与约定，不额外请求模型；启用可能增加少量正文输入（≤120 字）
            </p>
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

      {/* ==================================================================== */}
      {/* PHASE 5A + 5B: WORLD LAWS CACHE & DETERMINISTIC OBLIGATIONS TRACKER */}
      {/* ==================================================================== */}
      <section aria-label="世界规律与契约核销" className="space-y-3">
        {/* Phase 5A: Universal Per-Card World Laws */}
        <div
          data-testid="card-world-laws-section"
          className="rounded-xl border border-[#D4C09B] bg-[#FFFDF8] p-3 space-y-2.5"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <button
              type="button"
              aria-expanded={worldLawsExpanded}
              onClick={() => {
                theaterFoley.playClick("soft");
                setWorldLawsExpanded((v) => !v);
              }}
              className="flex min-w-0 flex-1 items-center gap-1.5 text-left cursor-pointer"
            >
              <SparklesIcon className="h-3.5 w-3.5 shrink-0 text-[#38487E]" />
              <span className="truncate font-semibold text-[12.5px] text-[#2F231D]">
                世界基本规律（按卡缓存 · 0 额外回合开销）
              </span>
              <span className="shrink-0 grimoire-stamp indigo !py-0.5 !px-1.5 !text-[10.5px]">
                {worldLawsLoading
                  ? "读取中"
                  : worldLaws.length > 0
                    ? `${enabledWorldLawsCount}/${worldLaws.length}`
                    : "0 条"}
              </span>
              {worldLawsStale && (
                <span className="shrink-0 rounded-full border border-[#C5A265] bg-[#FBF3E0] px-2 py-0.5 text-[10.5px] font-medium text-[#7A541C]">
                  卡内容已变 · 建议刷新
                </span>
              )}
            </button>

            <div className="flex shrink-0 items-center gap-1.5">
              <GrimoireButton
                variant={worldLaws.length === 0 ? "seal" : "parchment"}
                size="sm"
                data-testid="distill-card-world-laws-btn"
                disabled={!activeCardId || worldLawsDistilling || worldLawsSaving}
                onClick={() => void handleDistillCardWorldLaws(worldLaws.length > 0)}
              >
                <span className="inline-flex items-center gap-1">
                  <RefreshCwIcon
                    className={`h-3.5 w-3.5 shrink-0 ${worldLawsDistilling ? "animate-spin" : ""}`}
                  />
                  <span>
                    {worldLawsDistilling
                      ? "提炼中…"
                      : worldLaws.length === 0
                        ? "AI 提炼本卡世界规律"
                        : "重新提炼"}
                  </span>
                </span>
              </GrimoireButton>
            </div>
          </div>

          {worldLawsError && (
            <div
              data-testid="card-world-laws-error"
              className="rounded-lg border border-[#9E3B49]/45 bg-[#F8E7E2] px-2.5 py-1.5 text-[11.5px] leading-snug text-[#7A2A34]"
            >
              {worldLawsError}
            </div>
          )}

          {worldLawsPreview && (
            <div
              data-testid="card-world-laws-preview"
              className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[#E4D3B3] bg-[#FBF6EA] px-2.5 py-1.5 text-[11px] text-[#5D4A35]"
            >
              <span>
                取材覆盖{" "}
                <strong className="font-mono text-[#2F231D]">
                  {worldLawsPreview.includedEntryCount} / {worldLawsPreview.eligibleEntryCount}
                </strong>{" "}
                条世界书（{worldLawsPreview.coveragePct}%）· 目标{" "}
                {worldLawsPreview.targetLawsMin}–{worldLawsPreview.targetLawsMax} 条
              </span>
              <span className="font-mono text-[#6E5C48]">
                预计提炼输入 ~{worldLawsPreview.estimatedInputTokens.toLocaleString()} /{" "}
                {Math.round(worldLawsPreview.budgetTokens / 1024)}K tok（1 次调用 · 后续缓存 0 调用）
              </span>
            </div>
          )}

          {worldLawsExpanded && (
            <div className="space-y-2 border-t border-[#E4D3B3] pt-2.5">
              {worldLaws.length === 0 ? (
                <p className="text-[11.5px] leading-relaxed text-[#6E5C48]">
                  一次性从当前角色卡与绑定世界书中按主题分层取材，提炼{" "}
                  {worldLawsPreview
                    ? `${worldLawsPreview.targetLawsMin}–${worldLawsPreview.targetLawsMax}`
                    : "6–12"}{" "}
                  条结构性世界规律并按卡指纹缓存；后续回合按场景关键词本地投影，0 额外模型请求。
                </p>
              ) : (
                <div className="space-y-2">
                  {worldLaws.map((law) => (
                    <div
                      key={law.id}
                      data-testid="card-world-law-item"
                      className={`rounded-lg border border-[#E4D3B3] bg-[#FBF6EA] p-2.5 space-y-1.5 transition-opacity ${
                        law.enabled ? "" : "opacity-60"
                      }`}
                    >
                      <div className="flex items-start justify-between gap-2">
                        <label className="flex min-w-0 flex-1 items-start gap-2 cursor-pointer">
                          <GrimoireCheckbox
                            checked={law.enabled}
                            disabled={worldLawsSaving || worldLawsDistilling}
                            ariaLabel={`启用世界规律 ${law.title}`}
                            onChange={(checked) => handleToggleWorldLawEnabled(law, checked)}
                          />
                          <div className="min-w-0 flex-1 space-y-1">
                            <div className="flex flex-wrap items-center gap-1.5">
                              <span className="font-semibold text-[12.5px] text-[#2F231D]">
                                {law.title}
                              </span>
                              {law.audience === "restricted" && (
                                <span className="rounded bg-[#F8E7E2] px-1.5 py-0.5 text-[10.5px] font-medium text-[#7A2A34]">
                                  受限
                                </span>
                              )}
                              {law.userEdited && (
                                <span className="rounded bg-[#EEF1F8] px-1.5 py-0.5 text-[10.5px] text-[#38487E]">
                                  保留编辑
                                </span>
                              )}
                            </div>
                            <p className="text-[12px] leading-relaxed text-[#4A3826] break-words">
                              <span>{law.premise}</span>
                              <span className="mx-1.5 font-mono text-[#7D6A50]">→</span>
                              <span className="font-medium text-[#2F231D]">
                                {law.consequencePattern}
                              </span>
                            </p>
                            {law.triggerKeywords.length > 0 && (
                              <div className="flex flex-wrap gap-1 pt-0.5">
                                {law.triggerKeywords.map((kw, idx) => (
                                  <span
                                    key={`${law.id}-kw-${idx}`}
                                    className="rounded border border-[#D4C09B] bg-[#FFFDF8] px-1.5 py-0.5 text-[10.5px] text-[#5D4A35]"
                                  >
                                    {kw}
                                  </span>
                                ))}
                              </div>
                            )}
                          </div>
                        </label>

                        <button
                          type="button"
                          disabled={worldLawsSaving || worldLawsDistilling}
                          onClick={() => handleDeleteWorldLaw(law)}
                          aria-label={`删除世界规律 ${law.title}`}
                          title="删除该条世界规律"
                          className="shrink-0 inline-flex h-6 w-6 items-center justify-center rounded border border-transparent text-[#8A7455] transition-colors hover:border-[#9E3B49]/40 hover:bg-[#F8E7E2] hover:text-[#9E3B49] disabled:opacity-45 cursor-pointer"
                        >
                          <Trash2Icon className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>

        {/* Lean Phase 5B: Deterministic Obligations / Contracts */}
        <div
          data-testid="resource-ledger-obligations-section"
          className="rounded-xl border border-[#D4C09B] bg-[#FFFDF8] p-3 space-y-2.5"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-1.5 min-w-0">
              <span className="font-semibold text-[12.5px] text-[#2F231D]">
                契约与未决事项（确定性核销）
              </span>
              <span className="grimoire-stamp brass !py-0.5 !px-1.5 !text-[10.5px]">
                {ledgerLoading ? "读取中" : `未决 ${openObligations.length}`}
              </span>
              {closedObligations.length > 0 && (
                <span className="grimoire-stamp indigo !py-0.5 !px-1.5 !text-[10.5px]">
                  已结 {closedObligations.length}
                </span>
              )}
            </div>

            <GrimoireButton
              variant="parchment"
              size="sm"
              data-testid="toggle-new-obligation-form-btn"
              disabled={ledgerBusyId !== null}
              onClick={() => {
                theaterFoley.playClick("soft");
                setLedgerError(null);
                setNewObligationOpen((v) => !v);
              }}
            >
              <span className="inline-flex items-center gap-1">
                <PlusIcon className="h-3.5 w-3.5" />
                <span>记录新契约</span>
              </span>
            </GrimoireButton>
          </div>

          {ledgerError && (
            <div
              data-testid="resource-ledger-error"
              className="rounded-lg border border-[#9E3B49]/45 bg-[#F8E7E2] px-2.5 py-1.5 text-[11.5px] leading-snug text-[#7A2A34]"
            >
              {ledgerError}
            </div>
          )}

          {ledgerResources.length > 0 && (
            <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
              {ledgerResources.map((res) => (
                <span
                  key={res.id}
                  className="inline-flex items-center gap-1 rounded-md border border-[#DECBA8] bg-[#FBF6EA] px-2 py-0.5 text-[#4A3826]"
                >
                  <span className="font-medium">{res.label}</span>
                  <span className="font-mono text-[#38487E]">
                    {formatTheaterLedgerQuantity(res.balance, res.unit, res.scale)}
                  </span>
                </span>
              ))}
            </div>
          )}

          {/* Compact collapsible "+ 记录新契约" form */}
          {newObligationOpen && (
            <div
              data-testid="new-obligation-form"
              className="rounded-lg border border-[#38487E]/40 bg-[#FBF6EA] p-2.5 space-y-2"
            >
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-[minmax(0,1fr)_104px]">
                <input
                  type="text"
                  value={newObTitle}
                  onChange={(e) => setNewObTitle(e.target.value)}
                  placeholder="契约/事项标题（如：修缮费欠款、月租）"
                  aria-label="契约标题"
                  className="grimoire-ledger-input w-full !py-1.5 text-[12px]"
                />
                <Select
                  tone="auto"
                  size="sm"
                  aria-label="契约类型"
                  value={newObKind}
                  onChange={(val) => setNewObKind(val as TheaterLedgerObligationKind)}
                  options={[
                    { value: "debt", label: "欠款" },
                    { value: "delivery", label: "交付" },
                    { value: "supply_contract", label: "供货" },
                    { value: "lease", label: "租约" },
                    { value: "custom", label: "其他" },
                  ]}
                />
              </div>

              <div className="grid grid-cols-2 gap-2">
                <input
                  type="text"
                  value={newObCreditor}
                  onChange={(e) => setNewObCreditor(e.target.value)}
                  placeholder="债权方（收方）"
                  aria-label="债权方"
                  className="grimoire-ledger-input w-full !py-1 text-[12px]"
                />
                <input
                  type="text"
                  value={newObDebtor}
                  onChange={(e) => setNewObDebtor(e.target.value)}
                  placeholder="债务方（付方）"
                  aria-label="债务方"
                  className="grimoire-ledger-input w-full !py-1 text-[12px]"
                />
              </div>

              <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
                <input
                  type="text"
                  value={newObAmount}
                  onChange={(e) => setNewObAmount(e.target.value)}
                  placeholder="剩余数量（留空=未知）"
                  aria-label="剩余数量"
                  className="grimoire-ledger-input w-full !py-1 text-[12px] tabular-nums"
                />
                <input
                  type="text"
                  value={newObUnit}
                  onChange={(e) => setNewObUnit(e.target.value)}
                  placeholder="单位（如 G / 灵石）"
                  aria-label="单位"
                  className="grimoire-ledger-input w-full !py-1 text-[12px]"
                />
                <input
                  type="text"
                  value={newObDueHint}
                  onChange={(e) => setNewObDueHint(e.target.value)}
                  placeholder="期限提示（可选）"
                  aria-label="期限提示"
                  className="grimoire-ledger-input w-full !py-1 text-[12px]"
                />
              </div>

              <div className="flex items-center justify-end gap-1.5 pt-0.5">
                <GrimoireButton
                  variant="parchment"
                  size="sm"
                  disabled={ledgerBusyId === "__create__"}
                  onClick={() => {
                    setNewObligationOpen(false);
                    setLedgerError(null);
                  }}
                >
                  取消
                </GrimoireButton>
                <GrimoireButton
                  variant="seal"
                  size="sm"
                  disabled={ledgerBusyId === "__create__"}
                  onClick={() => void handleCreateObligation()}
                >
                  {ledgerBusyId === "__create__" ? "保存中…" : "确认登记"}
                </GrimoireButton>
              </div>
            </div>
          )}

          {/* Open obligations list */}
          {openObligations.length === 0 ? (
            <p className="text-[11.5px] leading-relaxed text-[#6E5C48]">
              当前分支暂无未决契约或欠款。点击「+ 记录新契约」登记后，可一键核销并即时终止关联催收规则与离场议程。
            </p>
          ) : (
            <div className="space-y-2">
              {openObligations.map((ob) => {
                const isBusy = ledgerBusyId === ob.id;
                const isSettling =
                  activeLedgerAction?.obligationId === ob.id &&
                  activeLedgerAction.mode === "settle";
                const isExtending =
                  activeLedgerAction?.obligationId === ob.id &&
                  activeLedgerAction.mode === "extend";
                return (
                  <div
                    key={ob.id}
                    data-testid="ledger-open-obligation-card"
                    className="rounded-lg border border-[#E4D3B3] bg-[#FBF6EA] p-2.5 space-y-2"
                  >
                    <div className="flex flex-wrap items-start justify-between gap-2">
                      <div className="min-w-0 flex-1 space-y-0.5">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="font-semibold text-[12.5px] text-[#2F231D]">
                            {ob.title}
                          </span>
                          <span className="rounded bg-[#FFFDF8] border border-[#D4C09B] px-1.5 py-0.5 text-[10.5px] text-[#5D4A35]">
                            {OBLIGATION_KIND_LABELS[ob.kind] ?? ob.kind}
                          </span>
                          <span className="grimoire-stamp brass !py-0.5 !px-1.5 !text-[10.5px]">
                            {OBLIGATION_STATUS_LABELS[ob.status] ?? ob.status}
                          </span>
                        </div>
                        <div className="flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-[11.5px] text-[#6E5C48]">
                          <span>
                            {ob.creditor} → {ob.debtor}
                          </span>
                          {ob.dueHint && <span>期限：{ob.dueHint}</span>}
                          {ob.settledTotal > 0 && (
                            <span className="font-mono">
                              已履约 {formatTheaterLedgerAmount(ob.settledTotal, ob.unit, ob.scale)}
                            </span>
                          )}
                        </div>
                      </div>

                      <div className="shrink-0 text-right">
                        <div className="text-[10.5px] text-[#7D6A50]">剩余</div>
                        <div className="font-mono text-[12.5px] font-semibold text-[#7A2A34]">
                          {formatTheaterLedgerQuantity(ob.remaining, ob.unit, ob.scale)}
                        </div>
                      </div>
                    </div>

                    {/* 1-tap contextual actions */}
                    <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
                      <button
                        type="button"
                        disabled={isBusy}
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          setLedgerError(null);
                          if (isSettling) {
                            setActiveLedgerAction(null);
                          } else {
                            setSettleAmountInput("");
                            setActiveLedgerAction({ obligationId: ob.id, mode: "settle" });
                          }
                        }}
                        className={`rounded-full border px-2.5 py-0.5 text-[11.5px] font-medium transition-colors cursor-pointer disabled:opacity-45 ${
                          isSettling
                            ? "border-[#38487E] bg-[#EEF1F8] text-[#38487E]"
                            : "border-[#D4C09B] bg-[#FFFDF8] text-[#5D4A35] hover:border-[#38487E] hover:text-[#38487E]"
                        }`}
                      >
                        部分履约
                      </button>

                      <button
                        type="button"
                        disabled={isBusy}
                        onClick={() => void handleMarkObligationFulfilled(ob)}
                        className="inline-flex items-center gap-1 rounded-full border border-[#4F6D52]/55 bg-[#FFFDF8] px-2.5 py-0.5 text-[11.5px] font-medium text-[#3B5940] transition-colors hover:border-[#4F6D52] hover:bg-[#EAF4EC] disabled:opacity-45 cursor-pointer"
                      >
                        <CheckIcon className="h-3 w-3 shrink-0" />
                        <span>{isBusy ? "处理中…" : "标记结清"}</span>
                      </button>

                      <button
                        type="button"
                        disabled={isBusy}
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          setLedgerError(null);
                          if (isExtending) {
                            setActiveLedgerAction(null);
                          } else {
                            setExtendDueInput(ob.dueHint ?? "");
                            setActiveLedgerAction({ obligationId: ob.id, mode: "extend" });
                          }
                        }}
                        className={`rounded-full border px-2.5 py-0.5 text-[11.5px] font-medium transition-colors cursor-pointer disabled:opacity-45 ${
                          isExtending
                            ? "border-[#38487E] bg-[#EEF1F8] text-[#38487E]"
                            : "border-[#D4C09B] bg-[#FFFDF8] text-[#5D4A35] hover:border-[#7A541C] hover:text-[#7A541C]"
                        }`}
                      >
                        展期
                      </button>
                    </div>

                    {isSettling && (
                      <div className="flex flex-wrap items-center gap-1.5 rounded-md border border-[#38487E]/35 bg-[#FFFDF8] p-2">
                        <input
                          type="text"
                          value={settleAmountInput}
                          onChange={(e) => setSettleAmountInput(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter") {
                              void handleConfirmPartialSettlement(ob);
                            }
                          }}
                          placeholder={`本次履约数量${ob.unit ? `（${ob.unit}）` : ""}`}
                          aria-label="本次履约数量"
                          className="grimoire-ledger-input min-w-[120px] flex-1 !py-1 text-[12px] tabular-nums"
                        />
                        {ledgerSummary &&
                          ledgerSummary.resources.some(
                            (r) =>
                              r.owner.kind === "theater_managed" &&
                              (!ob.unit || r.unit === ob.unit),
                          ) && (
                            <Select
                              tone="auto"
                              size="sm"
                              aria-label="同步扣款账户"
                              value={settleResourceId}
                              onChange={(val) => setSettleResourceId(val)}
                              options={[
                                { value: "", label: "仅核销契约（不扣账户）" },
                                ...ledgerSummary.resources
                                  .filter(
                                    (r) =>
                                      r.owner.kind === "theater_managed" &&
                                      (!ob.unit || r.unit === ob.unit),
                                  )
                                  .map((r) => ({
                                    value: r.id,
                                    label: `同步扣减：${r.label}（${formatTheaterLedgerQuantity(r.balance, r.unit, r.scale)}）`,
                                  })),
                              ]}
                            />
                          )}
                        <GrimoireButton
                          variant="seal"
                          size="sm"
                          disabled={isBusy}
                          onClick={() => void handleConfirmPartialSettlement(ob)}
                        >
                          确认核销
                        </GrimoireButton>
                        <GrimoireButton
                          variant="parchment"
                          size="sm"
                          disabled={isBusy}
                          onClick={() => {
                            setActiveLedgerAction(null);
                            setSettleResourceId("");
                          }}
                        >
                          取消
                        </GrimoireButton>
                      </div>
                    )}

                    {isExtending && (
                      <div className="flex flex-wrap items-center gap-1.5 rounded-md border border-[#C5A265]/60 bg-[#FFFDF8] p-2">
                        <input
                          type="text"
                          value={extendDueInput}
                          onChange={(e) => setExtendDueInput(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter") {
                              void handleConfirmExtendDue(ob);
                            }
                          }}
                          placeholder="新期限提示（如：下月初 / 宽限七日）"
                          aria-label="新期限提示"
                          className="grimoire-ledger-input min-w-[140px] flex-1 !py-1 text-[12px]"
                        />
                        <GrimoireButton
                          variant="seal"
                          size="sm"
                          disabled={isBusy}
                          onClick={() => void handleConfirmExtendDue(ob)}
                        >
                          确认展期
                        </GrimoireButton>
                        <GrimoireButton
                          variant="parchment"
                          size="sm"
                          disabled={isBusy}
                          onClick={() => setActiveLedgerAction(null)}
                        >
                          取消
                        </GrimoireButton>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}

          {/* Collapsible closed obligations */}
          {closedObligations.length > 0 && (
            <div className="border-t border-[#E4D3B3] pt-2 space-y-1.5">
              <button
                type="button"
                aria-expanded={closedObligationsExpanded}
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setClosedObligationsExpanded((v) => !v);
                }}
                className="flex w-full items-center justify-between text-[11.5px] font-medium text-[#6E5C48] hover:text-[#2F231D] cursor-pointer"
              >
                <span>已结清 / 已取消（{closedObligations.length}）</span>
                <span>{closedObligationsExpanded ? "收起 ▲" : "展开 ▼"}</span>
              </button>

              {closedObligationsExpanded && (
                <div className="space-y-1.5">
                  {closedObligations.map((ob) => (
                    <div
                      key={ob.id}
                      data-testid="ledger-closed-obligation-card"
                      className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[#E4D3B3] bg-[#F5ECD9]/60 px-2.5 py-1.5 text-[11.5px] text-[#6E5C48]"
                    >
                      <div className="min-w-0 flex-1 space-y-0.5">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="font-medium text-[#4A3826] line-through">
                            {ob.title}
                          </span>
                          <span className="rounded bg-[#FFFDF8] px-1.5 py-0.5 text-[10.5px] text-[#3B5940]">
                            {OBLIGATION_STATUS_LABELS[ob.status] ?? ob.status}
                          </span>
                        </div>
                        <div className="text-[11px] text-[#7D6A50]">
                          {ob.creditor} → {ob.debtor}
                          {ob.dueHint ? ` · 原期限：${ob.dueHint}` : ""}
                        </div>
                      </div>
                      {ob.settledTotal > 0 && (
                        <span className="shrink-0 font-mono text-[11px] text-[#5D4A35]">
                          累计履约 {formatTheaterLedgerAmount(ob.settledTotal, ob.unit, ob.scale)}
                        </span>
                      )}
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>
      </section>

      {/* ==================================================================== */}
      {/* SPOILER-GATED DIRECTOR MODE VIEW (Responsive 2-col desktop / 1-col mobile) */}
      {/* ==================================================================== */}
      {directorMode && (
        <section
          data-testid="director-mind-view"
          aria-label="导演视角四元意识履历"
          className="space-y-3"
        >
          <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[#9E3B49]/45 bg-[#F8E7E2] px-3.5 py-2.5 text-[12px] text-[#7A2A34]">
            <div className="space-y-0.5">
              <div className="font-semibold">
                导演视角（含剧透） · 分支履历与审阅
              </div>
              <div className="text-[11.5px] text-[#7A2A34]/90">
                此处展示四元主张、客观信念、观察者推测（非角色事实）及待审阅演进；点选节点仅为只读溯源，不改变续写位置。
              </div>
            </div>
            <GrimoireButton
              variant="parchment"
              size="sm"
              disabled={historyLoading}
              onClick={() => {
                theaterFoley.playClick("soft");
                void fetchMindHistory({ actorId: selectedActorId });
              }}
            >
              <span className="inline-flex items-center gap-1">
                <RefreshCwIcon
                  className={`h-3.5 w-3.5 ${historyLoading ? "animate-spin" : ""}`}
                />
                <span>刷新履历</span>
              </span>
            </GrimoireButton>
          </div>

          {reviewConflictReason && (
            <div
              data-testid="director-review-conflict"
              className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[#9E3B49] bg-[#F8E7E2] px-3 py-2 text-[12px] text-[#7A2A34]"
            >
              <span>版本冲突：{reviewConflictReason}</span>
              <button
                type="button"
                onClick={() => {
                  setReviewConflictReason(null);
                  void fetchMindHistory({ actorId: selectedActorId });
                }}
                className="shrink-0 rounded border border-[#9E3B49] bg-[#FFFDF8] px-2 py-0.5 text-[11.5px] font-medium text-[#7A2A34] hover:bg-[#F5ECD9] cursor-pointer"
              >
                刷新最新状态
              </button>
            </div>
          )}

          {historyError && (
            <div className="rounded-lg border border-[#9E3B49]/45 bg-[#F8E7E2] px-3 py-2 text-[12px] text-[#7A2A34]">
              读取四元履历失败：{historyError}
            </div>
          )}

          {historyLoading && !historyPage ? (
            <div className="rounded-xl border border-[#D4C09B] bg-[#FBF6EA] px-4 py-8 text-center text-[12.5px] text-[#6E5C48]">
              正在加载当前分支的人物意识履历…
            </div>
          ) : directorActors.length === 0 ? (
            <div className="rounded-xl border border-dashed border-[#D4C09B] bg-[#FBF6EA] px-4 py-6 text-center space-y-2.5">
              <div className="flex items-center justify-center gap-1.5 text-[13px] font-semibold text-[#2F231D]">
                <UsersIcon className="h-4 w-4 text-[#7A2A34]" />
                <span>当前分支尚无四元意识履历记录</span>
              </div>
              <p className="text-[12px] leading-relaxed text-[#6E5C48]">
                {isFourAxisMode
                  ? "切换到「四元意识（试用）」并推进剧情或点击「立刻推演」后，人物的四元主张、信念、隐性推测与演进提案将在此按分支归档。"
                  : "当前未使用「四元意识（试用）」模板。你可以切换到「四元意识」体验四环建模与导演审阅，或在下方检视传统意识卡片（含离场角色）。"}
              </p>
              {!isFourAxisMode && (
                <div className="pt-1">
                  <GrimoireButton
                    variant="seal"
                    size="sm"
                    disabled={saving}
                    onClick={() => handleSelectMode("living_mind_four")}
                  >
                    切换至「四元意识 · 试用」
                  </GrimoireButton>
                </div>
              )}
            </div>
          ) : (
            <div className="grid grid-cols-1 gap-3 md:grid-cols-[200px_minmax(0,1fr)]">
              {/* Left Column: Actor List (hidden on mobile when inspecting detail) */}
              <div
                className={`space-y-2 ${mobileShowDetail ? "hidden md:block" : "block"}`}
              >
                <div className="flex items-center justify-between text-[12px] font-semibold text-[#5D4A35]">
                  <span className="inline-flex items-center gap-1.5">
                    <UsersIcon className="h-3.5 w-3.5 text-[#7A2A34]" />
                    <span>人物列表 ({directorActors.length})</span>
                  </span>
                  {historyPage && (
                    <span className="font-mono text-[11px] text-[#7D6A50]">
                      r{historyPage.journalRevision}
                    </span>
                  )}
                </div>

                <div className="space-y-1.5">
                  {directorActors.map((actor) => {
                    const isSelected =
                      (selectedActorId ?? historyPage?.selectedActorId) === actor.actorId;
                    return (
                      <button
                        key={actor.actorId}
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          setSelectedActorId(actor.actorId);
                          setMobileShowDetail(true);
                          setInspectedSource(null);
                          setEditingClaimId(null);
                        }}
                        className={`w-full rounded-lg border p-2.5 text-left transition-colors cursor-pointer ${
                          isSelected
                            ? "border-[#38487E] bg-[#EEF1F8]"
                            : "border-[#D4C09B] bg-[#FFFDF8] hover:border-[#9E3B49]"
                        }`}
                      >
                        <div className="flex items-center justify-between gap-1.5">
                          <span className="truncate font-semibold text-[12.5px] text-[#2F231D]">
                            {actor.canonicalName}
                          </span>
                          <span className="shrink-0 font-mono text-[11px] text-[#7D6A50]">
                            r{actor.revision}
                          </span>
                        </div>
                        {actor.aliases.length > 0 && (
                          <div className="mt-0.5 truncate text-[11px] text-[#7D6A50]">
                            别名：{actor.aliases.join(" / ")}
                          </div>
                        )}
                        <div className="mt-1.5 flex flex-wrap gap-1 text-[10.5px]">
                          <span className="rounded bg-[#F5ECD9] px-1.5 py-0.5 text-[#5D4A35]">
                            主张 {actor.claimCount}
                          </span>
                          {actor.pendingEventCount > 0 && (
                            <span className="rounded bg-[#F8E7E2] px-1.5 py-0.5 font-medium text-[#7A2A34]">
                              待审 {actor.pendingEventCount}
                            </span>
                          )}
                          {actor.activeAgendaCount > 0 && (
                            <span className="rounded bg-[#EEF1F8] px-1.5 py-0.5 text-[#38487E]">
                              议程 {actor.activeAgendaCount}
                            </span>
                          )}
                          {actor.lockedClaimCount > 0 && (
                            <span className="rounded bg-[#F5ECD9] px-1.5 py-0.5 text-[#7A541C]">
                              锁定 {actor.lockedClaimCount}
                            </span>
                          )}
                          {actor.hasConflict && (
                            <span className="rounded bg-[#9E3B49] px-1.5 py-0.5 font-medium text-[#FBF7EE]">
                              冲突
                            </span>
                          )}
                        </div>
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* Right Column: Selected Actor Detail + Read-only Source Preview */}
              <div
                className={`space-y-3 min-w-0 ${
                  mobileShowDetail ? "block" : "hidden md:block"
                }`}
              >
                <div className="md:hidden">
                  <button
                    type="button"
                    onClick={() => setMobileShowDetail(false)}
                    className="inline-flex items-center gap-1 rounded-md border border-[#D4C09B] bg-[#FFFDF8] px-2.5 py-1 text-[12px] font-medium text-[#5D4A35] cursor-pointer"
                  >
                    <ChevronLeftIcon className="h-3.5 w-3.5" />
                    <span>返回人物列表</span>
                  </button>
                </div>

                {!activeActorView ? (
                  <div className="rounded-xl border border-[#D4C09B] bg-[#FBF6EA] p-4 text-center text-[12.5px] text-[#6E5C48]">
                    {historyLoading ? "正在读取人物详情…" : "请选择左侧一位人物查看四元履历。"}
                  </div>
                ) : (
                  <>
                    {/* Actor Header */}
                    <div className="rounded-xl border border-[#D4C09B] bg-[#FFFDF8] p-3 space-y-1.5">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex flex-wrap items-center gap-1.5 min-w-0">
                          <h3 className="text-[14px] font-semibold text-[#2F231D] truncate">
                            {activeActorView.actor.canonicalName}
                          </h3>
                          <span className="grimoire-stamp indigo !py-0.5 !px-2 !text-[11px]">
                            版本 r{activeActorView.revision}
                          </span>
                          <span className="grimoire-stamp brass !py-0.5 !px-2 !text-[11px]">
                            来源：{activeActorView.actor.source}
                          </span>
                        </div>
                        {activeActorView.actor.firstSeenNodeId &&
                          renderNodeChip(activeActorView.actor.firstSeenNodeId, "初见")}
                      </div>
                      {activeActorView.actor.aliases.length > 0 && (
                        <div className="text-[11.5px] text-[#7D6A50]">
                          别名：{activeActorView.actor.aliases.join("、")}
                        </div>
                      )}
                    </div>

                    {/* Read-Only Source Turn / Evidence Preview Box (never moves continuation leaf!) */}
                    {inspectedSource && (
                      <div
                        data-testid="director-readonly-source-preview"
                        className="rounded-xl border border-[#38487E]/50 bg-[#EEF1F8] p-3 space-y-2 text-[12px]"
                      >
                        <div className="flex items-center justify-between gap-2">
                          <div className="inline-flex items-center gap-1.5 font-semibold text-[#38487E]">
                            <BookOpenIcon className="h-3.5 w-3.5 shrink-0" />
                            <span>只读溯源预览（不移动当前续写分支点）</span>
                          </div>
                          <button
                            type="button"
                            onClick={() => setInspectedSource(null)}
                            aria-label="关闭溯源预览"
                            className="inline-flex h-6 w-6 items-center justify-center rounded border border-[#38487E]/30 bg-[#FFFDF8] text-[#38487E] hover:bg-[#F5ECD9] cursor-pointer"
                          >
                            <XIcon className="h-3.5 w-3.5" />
                          </button>
                        </div>

                        {inspectedEvidence && (
                          <div className="rounded-lg border border-[#D4C09B] bg-[#FFFDF8] p-2.5 space-y-1">
                            <div className="flex flex-wrap items-center justify-between gap-1 text-[11.5px]">
                              <span className="font-semibold text-[#2F231D]">
                                证据：{inspectedEvidence.kind} · {inspectedEvidence.sourceId}
                              </span>
                              <span className="font-mono text-[#7D6A50]">
                                scope={inspectedEvidence.scope} · owner={inspectedEvidence.owner}
                              </span>
                            </div>
                            {inspectedEvidence.invalidated && (
                              <div className="text-[11px] font-medium text-[#7A2A34]">
                                该证据已被标记为失效（已作废，仅保留追溯记录）
                              </div>
                            )}
                            <p className="whitespace-pre-wrap break-words font-serif text-[12.5px] leading-relaxed text-[#3B2E24]">
                              {inspectedEvidence.excerpt || "（无摘录）"}
                            </p>
                          </div>
                        )}

                        {inspectedNodeId && (
                          <div className="rounded-lg border border-[#D4C09B] bg-[#FFFDF8] p-2.5 space-y-1">
                            <div className="flex items-center justify-between gap-2 text-[11.5px]">
                              <span className="font-semibold text-[#2F231D]">
                                {inspectedNodeInfo
                                  ? `剧情节点 #${inspectedNodeInfo.index}`
                                  : `剧情节点 ${inspectedNodeId}`}
                              </span>
                              <span className="font-mono text-[#7D6A50]">{inspectedNodeId}</span>
                            </div>
                            {inspectedNodeInfo ? (
                              <>
                                {inspectedNodeInfo.node.userInput?.trim() && (
                                  <div className="rounded bg-[#FBF6EA] px-2 py-1 text-[11.5px] text-[#5D4A35]">
                                    <span className="font-semibold">玩家输入：</span>
                                    {inspectedNodeInfo.node.userInput.trim().slice(0, 180)}
                                  </div>
                                )}
                                <p className="whitespace-pre-wrap break-words font-serif text-[12.5px] leading-relaxed text-[#3B2E24]">
                                  {extractNodePreviewText(inspectedNodeInfo.node) || "（节点无正文）"}
                                </p>
                              </>
                            ) : (
                              <div className="text-[11.5px] text-[#7D6A50]">
                                未在当前已加载节点树中找到该节点 ID（可能位于已归档或远端分支）。
                              </div>
                            )}
                          </div>
                        )}
                      </div>
                    )}

                    {/* Unresolved Sync / Revision Conflicts */}
                    {unresolvedConflicts.length > 0 && (
                      <div className="space-y-2 rounded-xl border border-[#9E3B49] bg-[#F8E7E2] p-3">
                        <div className="text-[12.5px] font-semibold text-[#7A2A34]">
                          待处理冲突 ({unresolvedConflicts.length}) · 自动更新已为该人物暂停
                        </div>
                        {unresolvedConflicts.map((conflict) => (
                          <div
                            key={conflict.id}
                            className="rounded-lg border border-[#9E3B49]/40 bg-[#FFFDF8] p-2.5 space-y-1.5 text-[12px]"
                          >
                            <div className="font-medium text-[#2F231D]">{conflict.reason}</div>
                            <div className="font-mono text-[11px] text-[#7D6A50]">
                              共同确认基线 r{conflict.commonConfirmedRevision} · 本地{" "}
                              {conflict.localDeltaId.slice(0, 8)} vs 远端{" "}
                              {conflict.remoteDeltaId.slice(0, 8)}
                            </div>
                            <div className="flex justify-end">
                              <GrimoireButton
                                variant="seal"
                                size="sm"
                                disabled={reviewBusyTargetId === conflict.id}
                                onClick={() =>
                                  void handleReviewMindChange({
                                    actorId: activeActorView.actor.actorId,
                                    expectedRevision: activeActorView.revision,
                                    targetId: conflict.id,
                                    action: "resolve_conflict",
                                    successNotice: "已标记冲突为已解决",
                                  })
                                }
                              >
                                标记冲突已解决
                              </GrimoireButton>
                            </div>
                          </div>
                        ))}
                      </div>
                    )}

                    {/* 1. Four-Part Axis View: 本人承认的理由 / 主张 (Claims) */}
                    <div className="space-y-2.5">
                      <div className="flex items-center justify-between gap-2">
                        <h4 className="text-[12.5px] font-semibold text-[#2F231D]">
                          本人承认的理由 / 四元主张
                        </h4>
                        <span className="text-[11px] text-[#7D6A50]">
                          仅包含可回溯证据的主张；可锁定防改写或手动修订
                        </span>
                      </div>

                      {FOUR_PART_AXES.map((axis) => {
                        const axisClaims = activeActorView.claims.filter(
                          (c) => c.axis === axis.key && c.active,
                        );
                        return (
                          <div
                            key={axis.key}
                            data-testid={`mind-axis-${axis.key}`}
                            className={`rounded-xl border border-[#D4C09B] border-l-[3px] ${axis.borderClass} bg-[#FFFDF8] p-3 space-y-2`}
                          >
                            <div className="flex flex-wrap items-center justify-between gap-1.5">
                              <span className={`font-semibold text-[13px] ${axis.labelClass}`}>
                                {axis.heading}
                              </span>
                              <span className="text-[11px] text-[#7D6A50]">{axis.subtitle}</span>
                            </div>

                            {axisClaims.length === 0 ? (
                              <div className="text-[11.5px] text-[#8A7455]">
                                暂无已确认的{axis.heading}记录。
                              </div>
                            ) : (
                              <div className="space-y-2">
                                {axisClaims.map((claim) => {
                                  const isEditingThis = editingClaimId === claim.id;
                                  const isBusy = reviewBusyTargetId === claim.id;
                                  return (
                                    <div
                                      key={claim.id}
                                      className="rounded-lg border border-[#E4D3B3] bg-[#FBF6EA] p-2.5 space-y-1.5"
                                    >
                                      {isEditingThis ? (
                                        <div className="space-y-2">
                                          <textarea
                                            rows={3}
                                            value={claimEditDraft}
                                            onChange={(e) => setClaimEditDraft(e.target.value)}
                                            aria-label="修订主张内容"
                                            className="grimoire-ledger-area w-full p-2 font-serif text-[12.5px]"
                                          />
                                          <input
                                            type="text"
                                            value={claimEditReason}
                                            onChange={(e) => setClaimEditReason(e.target.value)}
                                            placeholder="修订理由（可选）"
                                            aria-label="修订理由"
                                            className="grimoire-ledger-input w-full !py-1 text-[12px]"
                                          />
                                          <div className="flex justify-end gap-1.5">
                                            <GrimoireButton
                                              variant="parchment"
                                              size="sm"
                                              onClick={() => setEditingClaimId(null)}
                                            >
                                              取消
                                            </GrimoireButton>
                                            <GrimoireButton
                                              variant="seal"
                                              size="sm"
                                              disabled={isBusy || !claimEditDraft.trim()}
                                              onClick={() =>
                                                void handleReviewMindChange({
                                                  actorId: activeActorView.actor.actorId,
                                                  expectedRevision: activeActorView.revision,
                                                  targetId: claim.id,
                                                  action: "edit_claim",
                                                  editedText: claimEditDraft.trim(),
                                                  reason: claimEditReason.trim() || undefined,
                                                  successNotice: "已保存修订并锁定该主张",
                                                })
                                              }
                                            >
                                              保存并锁定
                                            </GrimoireButton>
                                          </div>
                                        </div>
                                      ) : (
                                        <>
                                          <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
                                            <span className="grimoire-stamp brass !py-0.5 !px-1.5 !text-[10.5px]">
                                              {STABILITY_LABELS[claim.stability] ?? claim.stability}
                                            </span>
                                            {claim.manualLock && (
                                              <span className="grimoire-stamp !py-0.5 !px-1.5 !text-[10.5px]">
                                                已锁定
                                                {claim.lockedBy ? ` (${claim.lockedBy})` : ""}
                                              </span>
                                            )}
                                            {claim.targetId && (
                                              <span className="rounded bg-[#F5ECD9] px-1.5 py-0.5 text-[#5D4A35]">
                                                对象：{claim.targetId}
                                              </span>
                                            )}
                                            {claim.conditions && (
                                              <span className="rounded bg-[#F5ECD9] px-1.5 py-0.5 text-[#5D4A35]">
                                                条件：{claim.conditions}
                                              </span>
                                            )}
                                            <span className="ml-auto font-mono text-[#8A7455]">
                                              r{claim.revision}
                                            </span>
                                          </div>

                                          <div className="whitespace-pre-wrap break-words font-serif text-[13px] leading-[1.65] text-[#2F231D] select-text">
                                            {claim.text}
                                          </div>

                                          {claim.basis && (
                                            <div className="text-[11.5px] text-[#6E5C48]">
                                              依据：{claim.basis}
                                            </div>
                                          )}

                                          {claim.resistanceFactors.length > 0 && (
                                            <div className="text-[11px] text-[#7D6A50]">
                                              阻力因子：{claim.resistanceFactors.join(" · ")}
                                            </div>
                                          )}

                                          {claim.unresolvedCounterexamples.length > 0 && (
                                            <div className="rounded border border-[#D4C09B] bg-[#FFFDF8] px-2 py-1 text-[11.5px] text-[#7A2A34]">
                                              未消解反例：
                                              {claim.unresolvedCounterexamples.join("；")}
                                            </div>
                                          )}

                                          <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
                                            <div className="flex flex-wrap gap-1">
                                              {claim.evidenceIds.map((evId) =>
                                                renderEvidenceChip(evId),
                                              )}
                                            </div>

                                            <div className="flex items-center gap-1.5">
                                              <button
                                                type="button"
                                                disabled={isBusy}
                                                onClick={() =>
                                                  void handleReviewMindChange({
                                                    actorId: activeActorView.actor.actorId,
                                                    expectedRevision: activeActorView.revision,
                                                    targetId: claim.id,
                                                    action: claim.manualLock
                                                      ? "unlock_claim"
                                                      : "lock_claim",
                                                    successNotice: claim.manualLock
                                                      ? "已解锁该主张"
                                                      : "已锁定该主张，旁路推演不可覆盖",
                                                  })
                                                }
                                                className="rounded-full border border-[#D4C09B] bg-[#FFFDF8] px-2 py-0.5 text-[11px] font-medium text-[#5D4A35] hover:border-[#38487E] hover:text-[#38487E] disabled:opacity-45 cursor-pointer"
                                              >
                                                {claim.manualLock ? "解锁" : "锁定"}
                                              </button>
                                              <button
                                                type="button"
                                                disabled={isBusy}
                                                onClick={() => startEditClaim(claim)}
                                                className="rounded-full border border-[#D4C09B] bg-[#FFFDF8] px-2 py-0.5 text-[11px] font-medium text-[#5D4A35] hover:border-[#7A2A34] hover:text-[#7A2A34] disabled:opacity-45 cursor-pointer"
                                              >
                                                编辑
                                              </button>
                                            </div>
                                          </div>
                                        </>
                                      )}
                                    </div>
                                  );
                                })}
                              </div>
                            )}
                          </div>
                        );
                      })}
                    </div>

                    {/* 2. 客观事实与信念 (Beliefs) */}
                    <div
                      data-testid="mind-section-beliefs"
                      className="rounded-xl border border-[#D4C09B] bg-[#FFFDF8] p-3 space-y-2"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <h4 className="text-[12.5px] font-semibold text-[#2F231D]">
                          客观事实与信念 ({activeActorView.beliefs.length})
                        </h4>
                        <span className="text-[11px] text-[#7D6A50]">
                          区分已确知、存疑与被误导的信息渠道
                        </span>
                      </div>
                      {activeActorView.beliefs.length === 0 ? (
                        <div className="text-[11.5px] text-[#8A7455]">暂无独立信念条目。</div>
                      ) : (
                        <div className="space-y-2">
                          {activeActorView.beliefs.map((belief) => (
                            <div
                              key={belief.id}
                              className={`rounded-lg border border-[#E4D3B3] bg-[#FBF6EA] p-2.5 space-y-1 text-[12px] ${
                                belief.supersededBy ? "opacity-65" : ""
                              }`}
                            >
                              <div className="flex flex-wrap items-center justify-between gap-1.5">
                                <div className="flex flex-wrap items-center gap-1.5">
                                  <span className="grimoire-stamp indigo !py-0.5 !px-1.5 !text-[10.5px]">
                                    {BELIEF_LEVEL_LABELS[belief.level] ?? belief.level}
                                  </span>
                                  <span className="font-medium text-[#2F231D]">
                                    {belief.factRef}
                                  </span>
                                  {belief.supersededBy && (
                                    <span className="rounded bg-[#F5ECD9] px-1.5 py-0.5 text-[10.5px] text-[#8A7455]">
                                      已被后续认知取代
                                    </span>
                                  )}
                                </div>
                                {belief.asOfNodeId && renderNodeChip(belief.asOfNodeId, "节点")}
                              </div>
                              <p className="font-serif text-[12.5px] leading-relaxed text-[#3B2E24]">
                                {belief.believedDetail}
                              </p>
                              {belief.openQuestion && (
                                <div className="rounded bg-[#FFFDF8] px-2 py-1 text-[11.5px] text-[#7A541C]">
                                  已知未知（未解疑问）：{belief.openQuestion}
                                </div>
                              )}
                              <div className="text-[11px] text-[#7D6A50]">
                                渠道：{belief.source}
                              </div>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>

                    {/* 3. 观察者推测（仅分析，非角色既定事实） */}
                    <div
                      data-testid="mind-section-interpretations"
                      className="rounded-xl border border-[#C5A265]/75 bg-[#FBF6EA] p-3 space-y-2"
                    >
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <h4 className="text-[12.5px] font-semibold text-[#7A2A34]">
                          观察者推测（仅分析） ({activeActorView.interpretations.length})
                        </h4>
                        <span className="rounded-full border border-[#9E3B49]/40 bg-[#F8E7E2] px-2 py-0.5 text-[10.5px] font-medium text-[#7A2A34]">
                          非角色事实 · 不直接写入正文内心独白
                        </span>
                      </div>
                      {activeActorView.interpretations.length === 0 ? (
                        <div className="text-[11.5px] text-[#8A7455]">暂无观察者推测。</div>
                      ) : (
                        <div className="space-y-2">
                          {activeActorView.interpretations.map((interp) => (
                            <div
                              key={interp.id}
                              className="rounded-lg border border-dashed border-[#C5A265] bg-[#FFFDF8] p-2.5 space-y-1.5 text-[12px]"
                            >
                              <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
                                <span className="grimoire-stamp !py-0.5 !px-1.5 !text-[10.5px]">
                                  {AWARENESS_LABELS[interp.awareness] ?? interp.awareness}
                                </span>
                                {interp.directorOnly && (
                                  <span className="rounded bg-[#F8E7E2] px-1.5 py-0.5 text-[10.5px] text-[#7A2A34]">
                                    仅导演可见
                                  </span>
                                )}
                              </div>
                              <p className="font-serif text-[12.5px] leading-relaxed text-[#3B2E24]">
                                {interp.hypothesis}
                              </p>
                              {interp.alternatives.length > 0 && (
                                <div className="space-y-0.5 text-[11.5px] text-[#5D4A35]">
                                  <span className="font-medium">竞争解释：</span>
                                  <span>{interp.alternatives.join(" / ")}</span>
                                </div>
                              )}
                              <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
                                {interp.supportEvidenceIds.length > 0 && (
                                  <span className="text-[11px] text-[#3B5940]">支持：</span>
                                )}
                                {interp.supportEvidenceIds.map((id) => renderEvidenceChip(id))}
                                {interp.counterEvidenceIds.length > 0 && (
                                  <span className="text-[11px] text-[#7A2A34]">反证：</span>
                                )}
                                {interp.counterEvidenceIds.map((id) => renderEvidenceChip(id))}
                              </div>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>

                    {/* 4. 活跃议程 (Agendas) */}
                    {activeActorView.agendas.length > 0 && (
                      <div className="rounded-xl border border-[#D4C09B] bg-[#FFFDF8] p-3 space-y-2">
                        <h4 className="text-[12.5px] font-semibold text-[#2F231D]">
                          独立议程 ({activeActorView.agendas.length})
                        </h4>
                        <div className="space-y-2">
                          {activeActorView.agendas.map((agenda) => (
                            <div
                              key={agenda.id}
                              className="rounded-lg border border-[#E4D3B3] bg-[#FBF6EA] p-2.5 space-y-1 text-[12px]"
                            >
                              <div className="flex flex-wrap items-center justify-between gap-1.5">
                                <span className="font-medium text-[#2F231D]">
                                  {agenda.intent}
                                </span>
                                <span className="grimoire-stamp indigo !py-0.5 !px-1.5 !text-[10.5px]">
                                  {AGENDA_STATUS_LABELS[agenda.status] ?? agenda.status}
                                </span>
                              </div>
                              <div className="flex flex-wrap gap-2 text-[11px] text-[#6E5C48]">
                                {agenda.authority && <span>权限：{agenda.authority}</span>}
                                {agenda.timeWindow && <span>窗口：{agenda.timeWindow}</span>}
                                {agenda.storyDeadline && <span>期限：{agenda.storyDeadline}</span>}
                              </div>
                              {agenda.preconditions.length > 0 && (
                                <div className="text-[11px] text-[#7D6A50]">
                                  前提：{agenda.preconditions.join("；")}
                                </div>
                              )}
                              {agenda.disclosedTo.length > 0 && (
                                <div className="text-[11px] text-[#7D6A50]">
                                  已告知：{agenda.disclosedTo.join("、")}
                                </div>
                              )}
                            </div>
                          ))}
                        </div>
                      </div>
                    )}

                    {/* 5. 人物历程与审阅 (Events + Deltas) */}
                    <div
                      data-testid="mind-section-events"
                      className="rounded-xl border border-[#D4C09B] bg-[#FFFDF8] p-3 space-y-2.5"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <h4 className="text-[12.5px] font-semibold text-[#2F231D]">
                          人物历程 · 转变事件 ({activeActorView.events.length})
                        </h4>
                        <span className="text-[11px] text-[#7D6A50]">
                          确认后仅自当前节点生效，不改写早先剧情
                        </span>
                      </div>

                      {activeActorView.events.length === 0 ? (
                        <div className="text-[11.5px] text-[#8A7455]">
                          暂无转变事件提案或已确认转变。
                        </div>
                      ) : (
                        <div className="space-y-2.5">
                          {activeActorView.events.map((evt) => {
                            const isBusy = reviewBusyTargetId === evt.id;
                            return (
                              <div
                                key={evt.id}
                                className="rounded-lg border border-[#D4C09B] bg-[#FBF6EA] p-2.5 space-y-2 text-[12px]"
                              >
                                <div className="flex flex-wrap items-center justify-between gap-1.5">
                                  <span
                                    className={`grimoire-stamp !py-0.5 !px-2 !text-[11px] ${
                                      evt.status === "confirmed"
                                        ? "indigo"
                                        : evt.status === "proposed" || evt.status === "needs_review"
                                          ? ""
                                          : "brass"
                                    }`}
                                  >
                                    {EVENT_STATUS_LABELS[evt.status] ?? evt.status}
                                  </span>
                                  <span className="font-mono text-[11px] text-[#7D6A50]">
                                    r{evt.revision}
                                  </span>
                                </div>

                                {evt.statusReason && (
                                  <div className="text-[11.5px] text-[#7A2A34]">
                                    备注：{evt.statusReason}
                                  </div>
                                )}

                                {/* Three-timestamp read-only provenance badges */}
                                <div className="flex flex-wrap items-center gap-1.5">
                                  {evt.originNodeIds.map((nid) => renderNodeChip(nid, "起源"))}
                                  {evt.recognizedAtNodeId &&
                                    renderNodeChip(evt.recognizedAtNodeId, "察觉")}
                                  {evt.effectiveFromNodeId &&
                                    renderNodeChip(evt.effectiveFromNodeId, "生效")}
                                </div>

                                <div className="space-y-1 text-[12px]">
                                  {evt.failingAssumption && (
                                    <div>
                                      <span className="font-semibold text-[#5D4A35]">
                                        失效前提：
                                      </span>
                                      <span className="text-[#2F231D]">
                                        {evt.failingAssumption}
                                      </span>
                                    </div>
                                  )}
                                  {evt.distinguishingChoice && (
                                    <div>
                                      <span className="font-semibold text-[#5D4A35]">
                                        可验证区分选择：
                                      </span>
                                      <span className="text-[#2F231D]">
                                        {evt.distinguishingChoice}
                                      </span>
                                    </div>
                                  )}
                                </div>

                                {/* Before / After / Retained claims diff */}
                                <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-3 text-[11.5px]">
                                  <div className="rounded border border-[#E4D3B3] bg-[#FFFDF8] p-2 space-y-0.5">
                                    <div className="font-semibold text-[#7D6A50]">原有主张</div>
                                    {evt.beforeClaims.length > 0 ? (
                                      evt.beforeClaims.map((c, idx) => (
                                        <div key={idx} className="text-[#4A3826]">
                                          · {c}
                                        </div>
                                      ))
                                    ) : (
                                      <div className="text-[#8A7455]">—</div>
                                    )}
                                  </div>
                                  <div className="rounded border border-[#38487E]/35 bg-[#EEF1F8]/65 p-2 space-y-0.5">
                                    <div className="font-semibold text-[#38487E]">变更后主张</div>
                                    {evt.afterClaims.length > 0 ? (
                                      evt.afterClaims.map((c, idx) => (
                                        <div key={idx} className="text-[#2F231D]">
                                          · {c}
                                        </div>
                                      ))
                                    ) : (
                                      <div className="text-[#8A7455]">—</div>
                                    )}
                                  </div>
                                  <div className="rounded border border-[#4F6D52]/35 bg-[#FFFDF8] p-2 space-y-0.5">
                                    <div className="font-semibold text-[#3B5940]">保留未变</div>
                                    {evt.retainedClaims.length > 0 ? (
                                      evt.retainedClaims.map((c, idx) => (
                                        <div key={idx} className="text-[#4A3826]">
                                          · {c}
                                        </div>
                                      ))
                                    ) : (
                                      <div className="text-[#8A7455]">—</div>
                                    )}
                                  </div>
                                </div>

                                {evt.reinterpretsEvidenceIds.length > 0 && (
                                  <div className="flex flex-wrap items-center gap-1">
                                    <span className="text-[11px] text-[#7D6A50]">重释旧证：</span>
                                    {evt.reinterpretsEvidenceIds.map((evId) =>
                                      renderEvidenceChip(evId),
                                    )}
                                  </div>
                                )}

                                {/* Director Review Actions */}
                                <div className="flex flex-wrap items-center justify-end gap-1.5 border-t border-[#E4D3B3] pt-2">
                                  {(evt.status === "proposed" || evt.status === "needs_review") && (
                                    <>
                                      <GrimoireButton
                                        variant="seal"
                                        size="sm"
                                        disabled={isBusy}
                                        onClick={() =>
                                          void handleReviewMindChange({
                                            actorId: activeActorView.actor.actorId,
                                            expectedRevision: activeActorView.revision,
                                            targetId: evt.id,
                                            action: "confirm_event",
                                            successNotice: "已确认该转变事件（自当前节点生效）",
                                          })
                                        }
                                      >
                                        确认演进
                                      </GrimoireButton>
                                      <GrimoireButton
                                        variant="parchment"
                                        size="sm"
                                        disabled={isBusy}
                                        onClick={() =>
                                          void handleReviewMindChange({
                                            actorId: activeActorView.actor.actorId,
                                            expectedRevision: activeActorView.revision,
                                            targetId: evt.id,
                                            action: "reject_event",
                                            successNotice: "已驳回该转变提案",
                                          })
                                        }
                                      >
                                        驳回提案
                                      </GrimoireButton>
                                    </>
                                  )}
                                  {evt.status === "confirmed" && (
                                    <GrimoireButton
                                      variant="parchment"
                                      size="sm"
                                      disabled={isBusy}
                                      onClick={() =>
                                        void handleReviewMindChange({
                                          actorId: activeActorView.actor.actorId,
                                          expectedRevision: activeActorView.revision,
                                          targetId: evt.id,
                                          action: "withdraw_event",
                                          successNotice: "已撤回该转变事件（已追加撤回记录，保留既有正文）",
                                        })
                                      }
                                    >
                                      撤回（保留历史）
                                    </GrimoireButton>
                                  )}
                                </div>
                              </div>
                            );
                          })}
                        </div>
                      )}

                      {/* Collapsible Delta Log */}
                      {historyPage && historyPage.deltas.length > 0 && (
                        <div className="border-t border-[#E4D3B3] pt-2 space-y-2">
                          <button
                            type="button"
                            onClick={() => setDeltasExpanded((v) => !v)}
                            className="flex w-full items-center justify-between text-[12px] font-medium text-[#5D4A35] hover:text-[#2F231D] cursor-pointer"
                          >
                            <span>增量变更日志 ({historyPage.deltas.length})</span>
                            <span>{deltasExpanded ? "收起 ▲" : "展开 ▼"}</span>
                          </button>

                          {deltasExpanded && (
                            <div className="space-y-1.5">
                              {historyPage.deltas.map((delta) => (
                                <div
                                  key={delta.id}
                                  className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[#E4D3B3] bg-[#FBF6EA] px-2.5 py-1.5 text-[11.5px]"
                                >
                                  <div className="flex flex-wrap items-center gap-1.5">
                                    {renderNodeChip(delta.nodeId, "节点")}
                                    <span className="font-mono text-[#38487E]">
                                      r{delta.baseRevision}→r{delta.revision}
                                    </span>
                                    <span className="rounded bg-[#FFFDF8] px-1.5 py-0.5 text-[#5D4A35]">
                                      {delta.origin}
                                    </span>
                                    <span className="text-[#7D6A50]">
                                      {delta.ops.length} 项变更
                                    </span>
                                  </div>
                                  <span className="font-mono text-[11px] text-[#8A7455]">
                                    {formatShortTime(delta.createdAt) ?? ""}
                                  </span>
                                </div>
                              ))}

                              {typeof historyPage.nextCursor === "number" && (
                                <div className="flex justify-center pt-1">
                                  <GrimoireButton
                                    variant="parchment"
                                    size="sm"
                                    disabled={loadingMoreDeltas}
                                    onClick={() =>
                                      void fetchMindHistory({
                                        actorId: activeActorView.actor.actorId,
                                        cursor: historyPage.nextCursor,
                                        appendDeltas: true,
                                      })
                                    }
                                  >
                                    {loadingMoreDeltas ? "加载中…" : "加载更早变更"}
                                  </GrimoireButton>
                                </div>
                              )}
                            </div>
                          )}
                        </div>
                      )}
                    </div>
                  </>
                )}
              </div>
            </div>
          )}

          {/* ================================================================ */}
          {/* W2b COLLAPSIBLE DIRECTOR CURATED WORLD RULES (<=8 / card, Director-only) */}
          {/* ================================================================ */}
          <div
            data-testid="director-world-curated-rules"
            className="rounded-xl border border-[#D4C09B] bg-[#FFFDF8] p-3 space-y-2.5"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <button
                type="button"
                aria-expanded={worldRulesExpanded}
                data-testid="director-world-rules-toggle"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setWorldRulesExpanded((v) => !v);
                }}
                className="flex min-w-0 flex-1 items-center justify-between gap-2 text-left cursor-pointer"
              >
                <div className="flex flex-wrap items-center gap-1.5 min-w-0">
                  <span className="font-semibold text-[13px] text-[#2F231D]">
                    世界规律（导演确认 · 最多 8 条）
                  </span>
                  <span className="grimoire-stamp indigo !py-0.5 !px-1.5 !text-[10.5px]">
                    {worldRules.length}/{WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD}
                  </span>
                </div>
                <span className="shrink-0 text-[11.5px] text-[#7D6A50]">
                  {worldRulesExpanded ? "收起 ▲" : "展开 ▼"}
                </span>
              </button>

              <GrimoireButton
                variant="parchment"
                size="sm"
                disabled={
                  worldRulesSaving ||
                  worldRules.length >= WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD
                }
                onClick={handleOpenAddWorldRule}
              >
                <span className="inline-flex items-center gap-1">
                  <PlusIcon className="h-3.5 w-3.5" />
                  <span>
                    {worldRules.length >= WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD
                      ? "已达 8 条上限"
                      : "新增规律"}
                  </span>
                </span>
              </GrimoireButton>
            </div>

            {worldRulesExpanded && (
              <div className="space-y-3 border-t border-[#E4D3B3] pt-2.5">
                <p className="text-[11.5px] leading-relaxed text-[#6E5C48]">
                  仅在开启「世界细节（本地试验）」且两项前提来源均有效、未被反证作废时触发；每条须由导演确认，且完全不额外调用模型。
                </p>

                {worldRuleFormError && (
                  <div className="rounded-lg border border-[#9E3B49]/45 bg-[#F8E7E2] px-2.5 py-1.5 text-[11.5px] text-[#7A2A34]">
                    {worldRuleFormError}
                  </div>
                )}

                {/* Add / Edit Rule Form (Mobile single-column friendly) */}
                {worldRuleDraft && (
                  <div
                    data-testid="director-world-rule-editor"
                    className="rounded-xl border border-[#38487E]/45 bg-[#FBF6EA] p-3 space-y-2.5"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="font-semibold text-[12.5px] text-[#38487E]">
                        {editingWorldRuleId ? "编辑世界规律" : "新增世界规律"}
                      </span>
                      <button
                        type="button"
                        onClick={() => {
                          setWorldRuleDraft(null);
                          setEditingWorldRuleId(null);
                          setWorldRuleFormError(null);
                        }}
                        aria-label="取消编辑世界规律"
                        className="inline-flex h-6 w-6 items-center justify-center rounded border border-[#D4C09B] bg-[#FFFDF8] text-[#6E5C48] hover:text-[#2F231D] cursor-pointer"
                      >
                        <XIcon className="h-3.5 w-3.5" />
                      </button>
                    </div>

                    <div className="grid grid-cols-1 gap-2 sm:grid-cols-[minmax(0,1fr)_120px]">
                      <label className="block space-y-1">
                        <span className="text-[11.5px] font-medium text-[#5D4A35]">规律标题</span>
                        <input
                          type="text"
                          value={worldRuleDraft.title}
                          onChange={(e) =>
                            setWorldRuleDraft((d) => (d ? { ...d, title: e.target.value } : d))
                          }
                          placeholder="如：长寿族目击者与古战史料"
                          className="grimoire-ledger-input w-full !py-1.5 text-[12px]"
                        />
                      </label>
                      <label className="block space-y-1">
                        <span className="text-[11.5px] font-medium text-[#5D4A35]">卡修订版</span>
                        <input
                          type="text"
                          value={worldRuleDraft.cardRevision}
                          onChange={(e) =>
                            setWorldRuleDraft((d) =>
                              d ? { ...d, cardRevision: e.target.value } : d,
                            )
                          }
                          placeholder={defaultCardRevision}
                          className="grimoire-ledger-input w-full !py-1.5 font-mono text-[12px]"
                        />
                      </label>
                    </div>

                    <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                      <div className="rounded-lg border border-[#DECBA8] bg-[#FFFDF8] p-2.5 space-y-1.5">
                        <div className="text-[11.5px] font-semibold text-[#38487E]">前提 A</div>
                        <input
                          type="text"
                          value={worldRuleDraft.premiseASourceId}
                          onChange={(e) =>
                            setWorldRuleDraft((d) =>
                              d ? { ...d, premiseASourceId: e.target.value } : d,
                            )
                          }
                          placeholder="来源 ID（如 lore_war_500y）"
                          aria-label="前提 A 来源 ID"
                          className="grimoire-ledger-input w-full !py-1 font-mono text-[11.5px]"
                        />
                        <textarea
                          rows={2}
                          value={worldRuleDraft.premiseAText}
                          onChange={(e) =>
                            setWorldRuleDraft((d) =>
                              d ? { ...d, premiseAText: e.target.value } : d,
                            )
                          }
                          placeholder="前提 A 事实陈述…"
                          aria-label="前提 A 内容"
                          className="grimoire-ledger-area w-full p-2 text-[12px]"
                        />
                      </div>

                      <div className="rounded-lg border border-[#DECBA8] bg-[#FFFDF8] p-2.5 space-y-1.5">
                        <div className="text-[11.5px] font-semibold text-[#7A541C]">前提 B</div>
                        <input
                          type="text"
                          value={worldRuleDraft.premiseBSourceId}
                          onChange={(e) =>
                            setWorldRuleDraft((d) =>
                              d ? { ...d, premiseBSourceId: e.target.value } : d,
                            )
                          }
                          placeholder="来源 ID（如 lore_longevity）"
                          aria-label="前提 B 来源 ID"
                          className="grimoire-ledger-input w-full !py-1 font-mono text-[11.5px]"
                        />
                        <textarea
                          rows={2}
                          value={worldRuleDraft.premiseBText}
                          onChange={(e) =>
                            setWorldRuleDraft((d) =>
                              d ? { ...d, premiseBText: e.target.value } : d,
                            )
                          }
                          placeholder="前提 B 事实陈述（须独立于前提 A）…"
                          aria-label="前提 B 内容"
                          className="grimoire-ledger-area w-full p-2 text-[12px]"
                        />
                      </div>
                    </div>

                    <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
                      <label className="block space-y-1">
                        <span className="text-[11.5px] font-medium text-[#5D4A35]">可见范围</span>
                        <Select
                          tone="auto"
                          size="sm"
                          aria-label="世界规律可见范围"
                          value={worldRuleDraft.audience}
                          onChange={(val) =>
                            setWorldRuleDraft((d) =>
                              d
                                ? {
                                    ...d,
                                    audience: val === "restricted" ? "restricted" : "public",
                                  }
                                : d,
                            )
                          }
                          options={[
                            { value: "public", label: "公开 (public)" },
                            { value: "restricted", label: "受限 (restricted)" },
                          ]}
                        />
                      </label>
                      <label className="block space-y-1">
                        <span className="text-[11.5px] font-medium text-[#5D4A35]">
                          地点（可选）
                        </span>
                        <input
                          type="text"
                          value={worldRuleDraft.place}
                          onChange={(e) =>
                            setWorldRuleDraft((d) => (d ? { ...d, place: e.target.value } : d))
                          }
                          placeholder="如：档案馆"
                          className="grimoire-ledger-input w-full !py-1.5 text-[12px]"
                        />
                      </label>
                      <label className="block space-y-1">
                        <span className="text-[11.5px] font-medium text-[#5D4A35]">
                          时代（可选）
                        </span>
                        <input
                          type="text"
                          value={worldRuleDraft.era}
                          onChange={(e) =>
                            setWorldRuleDraft((d) => (d ? { ...d, era: e.target.value } : d))
                          }
                          placeholder="如：战后第五世纪"
                          className="grimoire-ledger-input w-full !py-1.5 text-[12px]"
                        />
                      </label>
                    </div>

                    <label className="block space-y-1">
                      <div className="flex items-center justify-between gap-2 text-[11.5px]">
                        <span className="font-medium text-[#5D4A35]">
                          最弱具体后果（不替角色决定，仅提供可观测事实）
                        </span>
                        <span
                          className={`font-mono ${
                            countUnicodeScalars(worldRuleDraft.weakestConsequence) > 120
                              ? "font-semibold text-[#9E3B49]"
                              : "text-[#7D6A50]"
                          }`}
                        >
                          {countUnicodeScalars(worldRuleDraft.weakestConsequence)}/120 字
                        </span>
                      </div>
                      <textarea
                        rows={2}
                        value={worldRuleDraft.weakestConsequence}
                        onChange={(e) =>
                          setWorldRuleDraft((d) =>
                            d ? { ...d, weakestConsequence: e.target.value } : d,
                          )
                        }
                        placeholder="如：史学家可尝试向长寿族求证亲历者记忆，但具体证人是否存在与可靠性仍未知。"
                        className="grimoire-ledger-area w-full p-2 text-[12px]"
                      />
                    </label>

                    <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                      <label className="block space-y-1">
                        <span className="text-[11.5px] font-medium text-[#5D4A35]">
                          触发词（逗号分隔）
                        </span>
                        <input
                          type="text"
                          value={worldRuleDraft.triggersRaw}
                          onChange={(e) =>
                            setWorldRuleDraft((d) =>
                              d ? { ...d, triggersRaw: e.target.value } : d,
                            )
                          }
                          placeholder="如：古战, 史料, 档案馆"
                          className="grimoire-ledger-input w-full !py-1.5 text-[12px]"
                        />
                      </label>
                      <label className="block space-y-1">
                        <span className="text-[11.5px] font-medium text-[#5D4A35]">
                          作废反证（逗号分隔，出现即自动失效）
                        </span>
                        <input
                          type="text"
                          value={worldRuleDraft.invalidatingEvidenceRaw}
                          onChange={(e) =>
                            setWorldRuleDraft((d) =>
                              d ? { ...d, invalidatingEvidenceRaw: e.target.value } : d,
                            )
                          }
                          placeholder="如：长寿族全部迁离, 史料已焚毁"
                          className="grimoire-ledger-input w-full !py-1.5 text-[12px]"
                        />
                      </label>
                    </div>

                    <div className="rounded-lg border border-dashed border-[#C5A265] bg-[#FFFDF8] px-2.5 py-1.5 text-[11.5px] text-[#6E5C48]">
                      反事实预览：若撤去「前提 A」或「前提 B」，本条推演即自动失效
                    </div>

                    <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
                      <div className="flex flex-wrap items-center gap-3 text-[12px] text-[#3B2E24]">
                        <label className="inline-flex items-center gap-1.5 cursor-pointer">
                          <GrimoireCheckbox
                            checked={worldRuleDraft.enabled}
                            ariaLabel="启用该世界规律"
                            onChange={(checked) =>
                              setWorldRuleDraft((d) => (d ? { ...d, enabled: checked } : d))
                            }
                          />
                          <span>启用</span>
                        </label>
                        <label className="inline-flex items-center gap-1.5 cursor-pointer">
                          <GrimoireCheckbox
                            checked={worldRuleDraft.approvedByDirector}
                            ariaLabel="导演已确认"
                            onChange={(checked) =>
                              setWorldRuleDraft((d) =>
                                d ? { ...d, approvedByDirector: checked } : d,
                              )
                            }
                          />
                          <span>导演已确认</span>
                        </label>
                      </div>

                      <div className="flex items-center gap-1.5">
                        <GrimoireButton
                          variant="parchment"
                          size="sm"
                          disabled={worldRulesSaving}
                          onClick={() => {
                            setWorldRuleDraft(null);
                            setEditingWorldRuleId(null);
                            setWorldRuleFormError(null);
                          }}
                        >
                          取消
                        </GrimoireButton>
                        <GrimoireButton
                          variant="seal"
                          size="sm"
                          disabled={worldRulesSaving}
                          onClick={() => void handleSaveWorldRuleDraft()}
                        >
                          {worldRulesSaving ? "保存中…" : "保存规律"}
                        </GrimoireButton>
                      </div>
                    </div>
                  </div>
                )}

                {/* Rules List */}
                {worldRules.length === 0 ? (
                  <div className="rounded-lg border border-dashed border-[#D4C09B] bg-[#FBF6EA] px-3 py-4 text-center text-[12px] text-[#6E5C48]">
                    当前角色卡尚无导演确认的世界规律（最多 8 条）。点击右上角「新增规律」添加两条独立前提构成的受控推演。
                  </div>
                ) : (
                  <div className="space-y-2.5">
                    {worldRules.map((rule) => (
                      <article
                        key={rule.id}
                        data-testid="director-world-rule-card"
                        className={`rounded-lg border border-[#D4C09B] bg-[#FBF6EA] p-2.5 space-y-2 text-[12px] ${
                          rule.enabled ? "" : "opacity-65"
                        }`}
                      >
                        <div className="flex flex-wrap items-center justify-between gap-1.5">
                          <div className="flex flex-wrap items-center gap-1.5 min-w-0">
                            <span className="font-semibold text-[12.5px] text-[#2F231D] truncate">
                              {rule.title}
                            </span>
                            <span className="grimoire-stamp indigo !py-0.5 !px-1.5 !text-[10.5px]">
                              {rule.scope.audience === "restricted" ? "受限" : "公开"}
                            </span>
                            {rule.approvedByDirector ? (
                              <span className="grimoire-stamp !py-0.5 !px-1.5 !text-[10.5px]">
                                导演已确认
                              </span>
                            ) : (
                              <span className="grimoire-stamp brass !py-0.5 !px-1.5 !text-[10.5px]">
                                待确认
                              </span>
                            )}
                            {rule.cardRevision && (
                              <span className="font-mono text-[10.5px] text-[#7D6A50]">
                                rev:{rule.cardRevision}
                              </span>
                            )}
                          </div>
                          {(rule.scope.place || rule.scope.era) && (
                            <span className="text-[11px] text-[#7D6A50]">
                              {[rule.scope.place, rule.scope.era].filter(Boolean).join(" · ")}
                            </span>
                          )}
                        </div>

                        <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
                          <div className="rounded border border-[#E4D3B3] bg-[#FFFDF8] p-2 space-y-0.5">
                            <div className="flex items-center justify-between gap-1 text-[11px]">
                              <span className="font-semibold text-[#38487E]">前提 A</span>
                              <span className="truncate font-mono text-[#7D6A50]">
                                {rule.premiseA.sourceId}
                              </span>
                            </div>
                            <div className="text-[12px] leading-snug text-[#2F231D]">
                              {rule.premiseA.text}
                            </div>
                          </div>

                          <div className="rounded border border-[#E4D3B3] bg-[#FFFDF8] p-2 space-y-0.5">
                            <div className="flex items-center justify-between gap-1 text-[11px]">
                              <span className="font-semibold text-[#7A541C]">前提 B</span>
                              <span className="truncate font-mono text-[#7D6A50]">
                                {rule.premiseB.sourceId}
                              </span>
                            </div>
                            <div className="text-[12px] leading-snug text-[#2F231D]">
                              {rule.premiseB.text}
                            </div>
                          </div>
                        </div>

                        <div className="rounded border border-[#4F6D52]/35 bg-[#FFFDF8] p-2 space-y-1">
                          <div className="flex items-center justify-between gap-2 text-[11px]">
                            <span className="font-semibold text-[#3B5940]">最弱具体后果</span>
                            <span className="font-mono text-[#7D6A50]">
                              {countUnicodeScalars(rule.weakestConsequence)} 字
                            </span>
                          </div>
                          <div className="font-serif text-[12.5px] leading-relaxed text-[#2F231D]">
                            {rule.weakestConsequence}
                          </div>
                        </div>

                        {rule.triggers.length > 0 && (
                          <div className="flex flex-wrap items-center gap-1 text-[11px] text-[#5D4A35]">
                            <span className="font-medium">触发词：</span>
                            {rule.triggers.map((t, idx) => (
                              <span
                                key={`${rule.id}-tr-${idx}`}
                                className="rounded border border-[#D4C09B] bg-[#FFFDF8] px-1.5 py-0.5"
                              >
                                {t}
                              </span>
                            ))}
                          </div>
                        )}

                        <div className="text-[11.5px] text-[#7A2A34]">
                          <span className="font-medium">作废反证：</span>
                          <span>
                            {rule.invalidatingEvidence.length > 0
                              ? rule.invalidatingEvidence.join("；")
                              : "无（仅随前提撤销失效）"}
                          </span>
                        </div>

                        <div className="rounded border border-dashed border-[#C5A265] bg-[#FFFDF8] px-2 py-1 text-[11px] text-[#6E5C48]">
                          若撤去「前提 A」或「前提 B」，本条推演即自动失效
                        </div>

                        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[#E4D3B3] pt-2 text-[11.5px]">
                          <div className="flex flex-wrap items-center gap-1.5">
                            <button
                              type="button"
                              disabled={worldRulesSaving}
                              onClick={() => void handleToggleWorldRuleField(rule.id, "enabled")}
                              className={`rounded-full border px-2 py-0.5 transition-colors cursor-pointer disabled:opacity-50 ${
                                rule.enabled
                                  ? "border-[#38487E] bg-[#EEF1F8] font-medium text-[#38487E]"
                                  : "border-[#D4C09B] bg-[#FFFDF8] text-[#6E5C48]"
                              }`}
                            >
                              {rule.enabled ? "已启用" : "已停用"}
                            </button>
                            <button
                              type="button"
                              disabled={worldRulesSaving}
                              onClick={() =>
                                void handleToggleWorldRuleField(rule.id, "approvedByDirector")
                              }
                              className={`rounded-full border px-2 py-0.5 transition-colors cursor-pointer disabled:opacity-50 ${
                                rule.approvedByDirector
                                  ? "border-[#9E3B49] bg-[#F8E7E2] font-medium text-[#7A2A34]"
                                  : "border-[#D4C09B] bg-[#FFFDF8] text-[#6E5C48]"
                              }`}
                            >
                              {rule.approvedByDirector ? "取消确认" : "确认生效"}
                            </button>
                          </div>

                          <div className="flex items-center gap-1.5">
                            <button
                              type="button"
                              disabled={worldRulesSaving}
                              onClick={() => handleOpenEditWorldRule(rule)}
                              className="inline-flex items-center gap-1 rounded-full border border-[#D4C09B] bg-[#FFFDF8] px-2 py-0.5 font-medium text-[#5D4A35] hover:border-[#38487E] hover:text-[#38487E] disabled:opacity-50 cursor-pointer"
                            >
                              <PencilIcon className="h-3 w-3" />
                              <span>编辑</span>
                            </button>
                            <button
                              type="button"
                              disabled={worldRulesSaving}
                              onClick={() => void handleDeleteWorldRule(rule)}
                              className="inline-flex items-center gap-1 rounded-full border border-[#D4C09B] bg-[#FFFDF8] px-2 py-0.5 font-medium text-[#9E3B49] hover:border-[#9E3B49] hover:bg-[#F8E7E2] disabled:opacity-50 cursor-pointer"
                            >
                              <Trash2Icon className="h-3 w-3" />
                              <span>删除</span>
                            </button>
                          </div>
                        </div>
                      </article>
                    ))}
                  </div>
                )}
              </div>
            )}
          </div>
        </section>
      )}

      {/* ==================================================================== */}
      {/* PLAYER VIEW FOR FOUR-PART MODE (Spoiler-Safe Gate — NO hidden counts!) */}
      {/* ==================================================================== */}
      {!directorMode && isFourAxisMode && (
        <div
          data-testid="four-axis-player-gate"
          className="rounded-xl border border-[#D4C09B] bg-[#FBF6EA] px-4 py-5 text-center space-y-3"
        >
          <div className="flex items-center justify-center gap-1.5 text-[13.5px] font-semibold text-[#2F231D]">
            <SparklesIcon className="h-4 w-4 text-[#7A2A34]" />
            <span>四元意识（试用） · 玩家视角</span>
          </div>
          <p className="text-[12.5px] leading-relaxed text-[#6E5C48]">
            当前处于防剧透的玩家视角，仅保留状态与控制栏。人物的四元主张、离场线索、隐性假设与待审阅演进提案已默认折叠隐藏。
          </p>
          <div className="flex flex-wrap items-center justify-center gap-2 pt-1">
            <GrimoireButton
              variant="seal"
              size="sm"
              onClick={() => {
                theaterFoley.playClick("brass");
                setDirectorMode(true);
              }}
            >
              进入导演视角（含剧透）
            </GrimoireButton>
          </div>
        </div>
      )}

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

          <div data-testid="persona-analyzer-dossiers" className="space-y-3">
            {filteredEntries.length === 0 ? (
              !isFourAxisMode && (
                <div className="rounded-xl border border-dashed border-[#D4C09B] bg-[#FBF6EA] px-4 py-6 text-center space-y-3">
                  <div className="flex items-center justify-center gap-1.5 text-[13.5px] font-semibold text-[#2F231D]">
                    <SparklesIcon className="h-4 w-4 text-[#7A2A34]" />
                    <span>
                      {visibleLegacyEntries.length === 0
                        ? "当前分支尚无可见意识档案"
                        : `「${GROUP_LABELS[groupFilter as TheaterPersonaDossierGroup]}」分组下暂无卡片`}
                    </span>
                  </div>
                  <p className="text-[12.5px] leading-relaxed text-[#6E5C48]">
                    旁路增量记录角色的知情边界、内心潜台词与独立议程，默认打包注入 @D2 且随剧情分支自动回溯。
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
                          {running ? "正在推演首份意识档案…" : "立刻推演首份意识档案"}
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
        </>
      )}
    </div>
  );
};
