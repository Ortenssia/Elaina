import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { theaterApi } from "../../../Service/theaterApi";
import type {
  TheaterIdeologyDomainState,
  TheaterIdeologyMotion,
  TheaterIdeologyPole,
  TheaterIdeologyTargetDomain,
  TheaterIdeologyTension,
  TheaterMindAgendaStatus,
  TheaterMindEvidenceRef,
  TheaterMindHistoryPage,
  TheaterMindReviewAction,
  TheaterSession,
  TheaterStoryNode,
} from "../../../Service/theaterTypes";
import { GrimoireButton } from "../../Grimoire/GrimoireControls";
import { theaterFoley } from "../theaterFoley";
import {
  BookOpenIcon,
  ChevronLeftIcon,
  RefreshCwIcon,
  UsersIcon,
  XIcon,
} from "../TheaterIcons";
import { DirectorCuratedRulesSection } from "./DirectorCuratedRulesSection";

interface DomainDisplaySpec {
  key: Exclude<TheaterIdeologyTargetDomain, "eros">;
  titleZh: string;
  titleEn: string;
  subtitle: string;
  slot1Label: string;
  slot2Label: string;
  slot3Label: string;
  borderClass: string;
  labelClass: string;
}

const FOUR_DOMAINS: DomainDisplaySpec[] = [
  {
    key: "fieldology",
    titleZh: "场域论",
    titleEn: "Fieldology",
    subtitle: "规则地图 · 禁忌边界 · 场域裂缝",
    slot1Label: "世界前提与隐性规则",
    slot2Label: "可想象边界与禁忌",
    slot3Label: "场域裂缝（滑动张力）",
    borderClass: "border-l-[#38487E]",
    labelClass: "text-[#38487E]",
  },
  {
    key: "ontology",
    titleZh: "本体论",
    titleEn: "Ontology",
    subtitle: "硬现实与表象 · 存有支点 · 本体矛盾",
    slot1Label: "硬现实 vs 表象工具",
    slot2Label: "存有支点（我之为我）",
    slot3Label: "本体矛盾与撕扯",
    borderClass: "border-l-[#9E3B49]",
    labelClass: "text-[#7A2A34]",
  },
  {
    key: "epistemology",
    titleZh: "认识论",
    titleEn: "Epistemology",
    subtitle: "真值判准 · 否认防线 · 结构盲区",
    slot1Label: "真值判准与解码滤镜",
    slot2Label: "否认与合理化防线",
    slot3Label: "结构性盲区",
    borderClass: "border-l-[#B3863F]",
    labelClass: "text-[#7A541C]",
  },
  {
    key: "teleology",
    titleZh: "目的论",
    titleEn: "Teleology",
    subtitle: "终极合法性 · 代价红线 · 宣称与驱动",
    slot1Label: "终极合法性与价值归宿",
    slot2Label: "代价排序与硬红线",
    slot3Label: "宣称目标 vs 深层驱动",
    borderClass: "border-l-[#4F6D52]",
    labelClass: "text-[#3B5940]",
  },
];

const POLE_LABELS: Record<TheaterIdeologyPole, string> = {
  order: "秩序",
  conflict: "冲突",
  center: "中心",
  void: "虚无",
};

const MOTION_LABELS: Record<TheaterIdeologyMotion, string> = {
  anchored: "固守",
  oscillating: "震荡",
  sliding: "滑移",
  rupturing: "临界",
};

const DOMAIN_KEY_LABELS: Record<string, string> = {
  fieldology: "场域论 · Fieldology",
  field: "场域论 · Fieldology",
  ontology: "本体论 · Ontology",
  epistemology: "认识论 · Epistemology",
  teleology: "目的论 · Teleology",
  eros: "爱欲结构 · Eros",
};

const BELIEF_LEVEL_LABELS: Record<string, string> = {
  known: "已确知",
  partially_informed: "部分知情",
  unaware: "尚不知情",
  misled: "被误导",
};

const AGENDA_STATUS_LABELS: Record<TheaterMindAgendaStatus, string> = {
  intent: "意图",
  opportunity: "契机",
  action: "行动中",
  outcome: "已落定",
  deferred: "暂缓",
  cancelled: "已取消",
};

const POLE_OPTIONS: TheaterIdeologyPole[] = ["order", "conflict", "center", "void"];
const MOTION_OPTIONS: TheaterIdeologyMotion[] = [
  "anchored",
  "oscillating",
  "sliding",
  "rupturing",
];

function formatTensionVector(t: TheaterIdeologyTension): string {
  const primary = POLE_LABELS[t.primary] ?? t.primary;
  const motion = MOTION_LABELS[t.motion] ?? t.motion;
  if (t.pulling && t.pulling !== t.primary) {
    const pulling = POLE_LABELS[t.pulling] ?? t.pulling;
    const arrow =
      t.motion === "oscillating"
        ? "⇄"
        : t.motion === "sliding" || t.motion === "rupturing"
          ? "━━▶"
          : "↔";
    return `${primary} ${arrow} ${pulling} · ${motion}`;
  }
  return `${primary} · ${motion}`;
}

function tensionBadgeClass(motion: TheaterIdeologyMotion): string {
  switch (motion) {
    case "rupturing":
      return "border-[#9E3B49] bg-[#F8E7E2] text-[#7A2A34]";
    case "sliding":
      return "border-[#B3863F] bg-[#F5ECD9] text-[#7A541C]";
    case "oscillating":
      return "border-[#38487E] bg-[#EEF1F8] text-[#38487E]";
    case "anchored":
    default:
      return "border-[#D4C09B] bg-[#FBF6EA] text-[#5D4A35]";
  }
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

interface DomainEditDraft {
  targetDomain: TheaterIdeologyTargetDomain;
  primary: TheaterIdeologyPole;
  pulling: TheaterIdeologyPole | "";
  motion: TheaterIdeologyMotion;
  field1: string;
  field2: string;
  field3: string;
  causalLoop: string;
}

export interface DirectorMindJournalSectionProps {
  activeSession: TheaterSession;
  activeCardId: string;
  defaultCardRevision: string;
  directorMode: boolean;
  isFourAxisMode: boolean;
  saving: boolean;
  onSelectFourAxisMode: () => void;
  onShowNotice: (msg: string) => void;
}

export const DirectorMindJournalSection: React.FC<DirectorMindJournalSectionProps> = ({
  activeSession,
  activeCardId,
  defaultCardRevision,
  directorMode,
  isFourAxisMode,
  saving,
  onSelectFourAxisMode,
  onShowNotice,
}) => {
  const [historyPage, setHistoryPage] = useState<TheaterMindHistoryPage | null>(null);
  const [historyLoading, setHistoryLoading] = useState(false);
  const [historyError, setHistoryError] = useState<string | null>(null);
  const [selectedActorId, setSelectedActorId] = useState<string | null>(null);
  const [mobileShowDetail, setMobileShowDetail] = useState(false);
  const [reviewBusyTargetId, setReviewBusyTargetId] = useState<string | null>(null);
  const [reviewConflictReason, setReviewConflictReason] = useState<string | null>(null);
  const [domainEditDraft, setDomainEditDraft] = useState<DomainEditDraft | null>(null);
  const [shiftsExpanded, setShiftsExpanded] = useState(true);
  const [deltasExpanded, setDeltasExpanded] = useState(false);
  const [loadingMoreDeltas, setLoadingMoreDeltas] = useState(false);
  const [inspectedSource, setInspectedSource] = useState<{
    nodeId?: string;
    evidenceId?: string;
  } | null>(null);

  const fetchSeqRef = useRef(0);
  const activeSessionId = activeSession.id;
  const activeLeafId = activeSession.activeLeafId ?? "";
  const mindSummary = activeSession.mindJournalSummary;
  const journalRevision = mindSummary?.journalRevision ?? 0;

  useEffect(() => {
    fetchSeqRef.current += 1;
    setHistoryPage(null);
    setSelectedActorId(null);
    setHistoryError(null);
    setReviewConflictReason(null);
    setDomainEditDraft(null);
    setInspectedSource(null);
    setMobileShowDetail(false);
    setDeltasExpanded(false);
  }, [activeSessionId]);

  useEffect(() => {
    fetchSeqRef.current += 1;
    setHistoryPage(null);
    setHistoryError(null);
    setReviewConflictReason(null);
    setDomainEditDraft(null);
    setInspectedSource(null);
    setDeltasExpanded(false);
  }, [activeLeafId]);

  useEffect(() => {
    if (!domainEditDraft) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      setDomainEditDraft(null);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [domainEditDraft]);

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

  useEffect(() => {
    if (!directorMode) return;
    void fetchMindHistory({ actorId: selectedActorId });
  }, [
    directorMode,
    activeSessionId,
    activeLeafId,
    journalRevision,
    selectedActorId,
    fetchMindHistory,
  ]);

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
        onShowNotice(`操作未生效：${msg}`);
        return;
      }
      setDomainEditDraft(null);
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
        className="inline-flex items-center gap-1 rounded border border-[#D4C09B] bg-[#FFFDF8] px-2 py-0.5 font-mono text-[12px] text-[#38487E] transition-colors hover:border-[#38487E] hover:bg-[#EEF1F8] cursor-pointer"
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
        className={`inline-flex items-center gap-1 rounded border px-2 py-0.5 font-mono text-[12px] transition-colors cursor-pointer ${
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
  const ideology = activeActorView?.ideology;
  const hasIdeologyContent = Boolean(
    ideology &&
      (ideology.causalLoop?.trim() ||
        ideology.fieldology ||
        ideology.ontology ||
        ideology.epistemology ||
        ideology.teleology ||
        ideology.eros),
  );

  const inspectedEvidence = inspectedSource?.evidenceId
    ? evidenceMap.get(inspectedSource.evidenceId)
    : undefined;
  const inspectedNodeId = inspectedSource?.nodeId ?? inspectedEvidence?.nodeId;
  const inspectedNodeInfo = inspectedNodeId ? storyNodeMap.get(inspectedNodeId) : undefined;

  if (!directorMode) return null;

  const openDomainEditor = (
    targetDomain: TheaterIdeologyTargetDomain,
    existing?: TheaterIdeologyDomainState | null,
  ) => {
    if (targetDomain === "eros") {
      const eros = ideology?.eros;
      setDomainEditDraft({
        targetDomain: "eros",
        primary: eros?.tension.primary ?? "center",
        pulling: eros?.tension.pulling ?? "",
        motion: eros?.tension.motion ?? "oscillating",
        field1: eros?.loveVsLustSplit ?? "",
        field2: eros?.desireVsJouissance ?? "",
        field3: eros?.intimacyTabooAndTrigger ?? "",
        causalLoop: ideology?.causalLoop ?? "",
      });
      return;
    }
    setDomainEditDraft({
      targetDomain,
      primary: existing?.tension.primary ?? "order",
      pulling: existing?.tension.pulling ?? "",
      motion: existing?.tension.motion ?? "anchored",
      field1: existing?.foundation ?? "",
      field2: existing?.anchorOrBoundary ?? "",
      field3: existing?.fissureOrTension ?? "",
      causalLoop: ideology?.causalLoop ?? "",
    });
  };

  const submitDomainEditor = () => {
    if (!activeActorView || !domainEditDraft) return;
    const tension: TheaterIdeologyTension = {
      primary: domainEditDraft.primary,
      pulling:
        domainEditDraft.pulling && domainEditDraft.pulling !== domainEditDraft.primary
          ? domainEditDraft.pulling
          : undefined,
      motion: domainEditDraft.motion,
    };
    const payload = JSON.stringify({
      tension,
      field1: domainEditDraft.field1.trim(),
      field2: domainEditDraft.field2.trim(),
      field3: domainEditDraft.field3.trim(),
      causalLoop:
        domainEditDraft.targetDomain !== "eros" && domainEditDraft.causalLoop.trim()
          ? domainEditDraft.causalLoop.trim()
          : undefined,
    });
    void handleReviewMindChange({
      actorId: activeActorView.actor.actorId,
      expectedRevision: activeActorView.revision,
      targetId: domainEditDraft.targetDomain,
      action: "edit_ideology_domain",
      editedText: payload,
      successNotice: `已保存并锁定「${DOMAIN_KEY_LABELS[domainEditDraft.targetDomain] ?? domainEditDraft.targetDomain}」`,
    });
  };

  const renderDomainEditorForm = (
    slot1Label: string,
    slot2Label: string,
    slot3Label: string,
    showCausalLoop: boolean,
  ) => {
    if (!domainEditDraft) return null;
    const isBusy = reviewBusyTargetId === domainEditDraft.targetDomain;
    return (
      <div className="space-y-2.5 rounded-lg border border-[#C5A265]/75 bg-[#FBF6EA] p-3 text-[13px]">
        <div className="space-y-2">
          <div className="space-y-1">
            <span className="block text-[12px] font-medium text-[#5D4A35]">主导极</span>
            <div className="flex flex-wrap gap-1.5">
              {POLE_OPTIONS.map((p) => {
                const active = domainEditDraft.primary === p;
                return (
                  <button
                    key={`primary-${p}`}
                    type="button"
                    onClick={() =>
                      setDomainEditDraft((prev) =>
                        prev
                          ? {
                              ...prev,
                              primary: p,
                              pulling: prev.pulling === p ? "" : prev.pulling,
                            }
                          : prev,
                      )
                    }
                    className={`rounded-full border px-2.5 py-0.5 text-[12px] font-medium cursor-pointer transition-colors ${
                      active
                        ? "border-[#38487E] bg-[#38487E] text-[#FBF7EE]"
                        : "border-[#D4C09B] bg-[#FFFDF8] text-[#5D4A35] hover:border-[#38487E]"
                    }`}
                  >
                    {POLE_LABELS[p]}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="space-y-1">
            <span className="block text-[12px] font-medium text-[#5D4A35]">牵引极</span>
            <div className="flex flex-wrap gap-1.5">
              <button
                type="button"
                onClick={() =>
                  setDomainEditDraft((prev) => (prev ? { ...prev, pulling: "" } : prev))
                }
                className={`rounded-full border px-2.5 py-0.5 text-[12px] font-medium cursor-pointer transition-colors ${
                  domainEditDraft.pulling === ""
                    ? "border-[#5D4A35] bg-[#5D4A35] text-[#FBF7EE]"
                    : "border-[#D4C09B] bg-[#FFFDF8] text-[#5D4A35] hover:border-[#5D4A35]"
                }`}
              >
                无（单极）
              </button>
              {POLE_OPTIONS.filter((p) => p !== domainEditDraft.primary).map((p) => {
                const active = domainEditDraft.pulling === p;
                return (
                  <button
                    key={`pulling-${p}`}
                    type="button"
                    onClick={() =>
                      setDomainEditDraft((prev) => (prev ? { ...prev, pulling: p } : prev))
                    }
                    className={`rounded-full border px-2.5 py-0.5 text-[12px] font-medium cursor-pointer transition-colors ${
                      active
                        ? "border-[#9E3B49] bg-[#9E3B49] text-[#FBF7EE]"
                        : "border-[#D4C09B] bg-[#FFFDF8] text-[#5D4A35] hover:border-[#9E3B49]"
                    }`}
                  >
                    {POLE_LABELS[p]}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="space-y-1">
            <span className="block text-[12px] font-medium text-[#5D4A35]">动态势态</span>
            <div className="flex flex-wrap gap-1.5">
              {MOTION_OPTIONS.map((m) => {
                const active = domainEditDraft.motion === m;
                return (
                  <button
                    key={`motion-${m}`}
                    type="button"
                    onClick={() =>
                      setDomainEditDraft((prev) => (prev ? { ...prev, motion: m } : prev))
                    }
                    className={`rounded-full border px-2.5 py-0.5 text-[12px] font-medium cursor-pointer transition-colors ${
                      active
                        ? "border-[#7A541C] bg-[#7A541C] text-[#FBF7EE]"
                        : "border-[#D4C09B] bg-[#FFFDF8] text-[#5D4A35] hover:border-[#7A541C]"
                    }`}
                  >
                    {MOTION_LABELS[m]}
                  </button>
                );
              })}
            </div>
          </div>
        </div>

        <label className="block space-y-1">
          <span className="block text-[12px] font-medium text-[#5D4A35]">{slot1Label}</span>
          <textarea
            rows={2}
            value={domainEditDraft.field1}
            onChange={(e) =>
              setDomainEditDraft((prev) => (prev ? { ...prev, field1: e.target.value } : prev))
            }
            className="grimoire-ledger-area w-full p-2 text-[13px] leading-[1.6]"
          />
        </label>

        <label className="block space-y-1">
          <span className="block text-[12px] font-medium text-[#5D4A35]">{slot2Label}</span>
          <textarea
            rows={2}
            value={domainEditDraft.field2}
            onChange={(e) =>
              setDomainEditDraft((prev) => (prev ? { ...prev, field2: e.target.value } : prev))
            }
            className="grimoire-ledger-area w-full p-2 text-[13px] leading-[1.6]"
          />
        </label>

        <label className="block space-y-1">
          <span className="block text-[12px] font-medium text-[#5D4A35]">{slot3Label}</span>
          <textarea
            rows={2}
            value={domainEditDraft.field3}
            onChange={(e) =>
              setDomainEditDraft((prev) => (prev ? { ...prev, field3: e.target.value } : prev))
            }
            className="grimoire-ledger-area w-full p-2 text-[13px] leading-[1.6]"
          />
        </label>

        {showCausalLoop && (
          <label className="block space-y-1">
            <span className="block text-[12px] font-medium text-[#5D4A35]">
              跨论域动力学（可选更新）
            </span>
            <input
              type="text"
              value={domainEditDraft.causalLoop}
              onChange={(e) =>
                setDomainEditDraft((prev) =>
                  prev ? { ...prev, causalLoop: e.target.value } : prev,
                )
              }
              className="grimoire-ledger-input w-full !py-1.5 text-[13px]"
            />
          </label>
        )}

        <div className="flex justify-end gap-2 pt-1">
          <GrimoireButton
            variant="parchment"
            size="sm"
            onClick={() => setDomainEditDraft(null)}
          >
            取消
          </GrimoireButton>
          <GrimoireButton
            variant="seal"
            size="sm"
            disabled={
              isBusy ||
              (!domainEditDraft.field1.trim() &&
                !domainEditDraft.field2.trim() &&
                !domainEditDraft.field3.trim())
            }
            onClick={submitDomainEditor}
          >
            保存并锁定
          </GrimoireButton>
        </div>
      </div>
    );
  };

  return (
    <section
      data-testid="director-mind-view"
      aria-label="导演视角四元意识履历"
      className="space-y-3.5"
    >
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[#9E3B49]/45 bg-[#F8E7E2] px-4 py-3 text-[13px] text-[#7A2A34]">
        <div className="space-y-0.5">
          <div className="font-semibold text-[14px]">
            导演视角（含剧透） · 动态意识形态张力与爱欲结构
          </div>
          <div className="text-[12.5px] leading-[1.55] text-[#7A2A34]/90">
            展示 Fieldology / Ontology / Epistemology / Teleology 四论动态滑动、爱欲结构（Eros）与滑动轨迹；正文注入自动转为零术语自然约束。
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
          <span className="inline-flex items-center gap-1.5 text-[12.5px]">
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
          className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[#9E3B49] bg-[#F8E7E2] px-3.5 py-2.5 text-[13px] text-[#7A2A34]"
        >
          <span>版本冲突：{reviewConflictReason}</span>
          <button
            type="button"
            onClick={() => {
              setReviewConflictReason(null);
              void fetchMindHistory({ actorId: selectedActorId });
            }}
            className="shrink-0 rounded border border-[#9E3B49] bg-[#FFFDF8] px-2.5 py-1 text-[12px] font-medium text-[#7A2A34] hover:bg-[#F5ECD9] cursor-pointer"
          >
            刷新最新状态
          </button>
        </div>
      )}

      {historyError && (
        <div className="rounded-lg border border-[#9E3B49]/45 bg-[#F8E7E2] px-3.5 py-2.5 text-[13px] text-[#7A2A34]">
          读取四元履历失败：{historyError}
        </div>
      )}

      {historyLoading && !historyPage ? (
        <div className="rounded-xl border border-[#D4C09B] bg-[#FBF6EA] px-4 py-8 text-center text-[13.5px] text-[#6E5C48]">
          正在加载当前分支的人物意识履历…
        </div>
      ) : directorActors.length === 0 ? (
        <div className="rounded-xl border border-dashed border-[#D4C09B] bg-[#FBF6EA] px-4 py-6 text-center space-y-2.5">
          <div className="flex items-center justify-center gap-1.5 text-[14px] font-semibold text-[#2F231D]">
            <UsersIcon className="h-4 w-4 text-[#7A2A34]" />
            <span>当前分支尚无四元意识履历记录</span>
          </div>
          <p className="text-[13px] leading-relaxed text-[#6E5C48]">
            {isFourAxisMode
              ? "推进剧情或点击上方「立刻推演」后，人物的四论动态张力、爱欲结构与滑动轨迹将在此按分支归档。"
              : "当前未使用「四元意识（试用）」模板。切换至「四元意识」即可启用四论动态张力与爱欲结构建模。"}
          </p>
          {!isFourAxisMode && (
            <div className="pt-1">
              <GrimoireButton
                variant="seal"
                size="sm"
                disabled={saving}
                onClick={onSelectFourAxisMode}
              >
                切换至「四元意识 · 试用」
              </GrimoireButton>
            </div>
          )}
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-3.5 md:grid-cols-[190px_minmax(0,1fr)]">
          {/* Left Column: Actor List */}
          <div className={`space-y-2 ${mobileShowDetail ? "hidden md:block" : "block"}`}>
            <div className="flex items-center justify-between text-[13px] font-semibold text-[#5D4A35]">
              <span className="inline-flex items-center gap-1.5">
                <UsersIcon className="h-3.5 w-3.5 text-[#7A2A34]" />
                <span>人物 ({directorActors.length})</span>
              </span>
              {historyPage && (
                <span className="font-mono text-[12px] text-[#7D6A50]">
                  r{historyPage.journalRevision}
                </span>
              )}
            </div>

            <div className="space-y-2">
              {directorActors.map((actor) => {
                const isSelected =
                  (selectedActorId ?? historyPage?.selectedActorId) === actor.actorId;
                const domainCount = actor.ideologyDomainCount ?? 0;
                const shiftCount = actor.ideologyShiftCount ?? 0;
                return (
                  <button
                    key={actor.actorId}
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      setSelectedActorId(actor.actorId);
                      setMobileShowDetail(true);
                      setInspectedSource(null);
                      setDomainEditDraft(null);
                    }}
                    className={`w-full rounded-xl border p-2.5 text-left transition-colors cursor-pointer ${
                      isSelected
                        ? "border-[#38487E] bg-[#EEF1F8]"
                        : "border-[#D4C09B] bg-[#FFFDF8] hover:border-[#9E3B49]"
                    }`}
                  >
                    <div className="flex items-center justify-between gap-1.5">
                      <span className="truncate font-semibold text-[13.5px] text-[#2F231D]">
                        {actor.canonicalName}
                      </span>
                      <span className="shrink-0 font-mono text-[12px] text-[#7D6A50]">
                        r{actor.revision}
                      </span>
                    </div>
                    <div className="mt-1.5 flex flex-wrap gap-1.5 text-[12px]">
                      <span className="rounded bg-[#F5ECD9] px-1.5 py-0.5 text-[#5D4A35]">
                        论域 {domainCount}/4
                      </span>
                      {actor.hasErosAxis && (
                        <span className="rounded bg-[#F8E7E2] px-1.5 py-0.5 font-medium text-[#7A2A34]">
                          爱欲
                        </span>
                      )}
                      {shiftCount > 0 && (
                        <span className="rounded bg-[#EEF1F8] px-1.5 py-0.5 text-[#38487E]">
                          滑动 {shiftCount}
                        </span>
                      )}
                      {actor.lockedClaimCount > 0 && (
                        <span className="rounded bg-[#F5ECD9] px-1.5 py-0.5 text-[#7A541C]">
                          锁 {actor.lockedClaimCount}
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

          {/* Right Column: Selected Actor Dynamic Ideology Matrix */}
          <div
            className={`space-y-3.5 min-w-0 ${
              mobileShowDetail ? "block" : "hidden md:block"
            }`}
          >
            <div className="md:hidden">
              <button
                type="button"
                onClick={() => setMobileShowDetail(false)}
                className="inline-flex items-center gap-1 rounded-md border border-[#D4C09B] bg-[#FFFDF8] px-3 py-1.5 text-[13px] font-medium text-[#5D4A35] cursor-pointer"
              >
                <ChevronLeftIcon className="h-3.5 w-3.5" />
                <span>返回人物列表</span>
              </button>
            </div>

            {!activeActorView ? (
              <div className="rounded-xl border border-[#D4C09B] bg-[#FBF6EA] p-4 text-center text-[13.5px] text-[#6E5C48]">
                {historyLoading ? "正在读取人物详情…" : "请选择左侧人物查看四元意识。"}
              </div>
            ) : (
              <>
                {/* Actor Header + Cross-Domain Causal Loop */}
                <div className="rounded-xl border border-[#D4C09B] bg-[#FFFDF8] p-3.5 space-y-2">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex flex-wrap items-center gap-2 min-w-0">
                      <h3 className="text-[15.5px] font-semibold text-[#2F231D] truncate">
                        {activeActorView.actor.canonicalName}
                      </h3>
                      <span className="grimoire-stamp indigo !py-0.5 !px-2 !text-[12px]">
                        r{activeActorView.revision}
                      </span>
                      <span className="grimoire-stamp brass !py-0.5 !px-2 !text-[12px]">
                        来源：{activeActorView.actor.source}
                      </span>
                    </div>
                    {activeActorView.actor.firstSeenNodeId &&
                      renderNodeChip(activeActorView.actor.firstSeenNodeId, "初见")}
                  </div>

                  {ideology?.causalLoop?.trim() && (
                    <div className="rounded-lg border border-[#D4C09B] bg-[#FBF6EA] px-3 py-2 text-[13px] leading-[1.65] text-[#2F231D]">
                      <span className="font-semibold text-[#7A2A34]">跨论域动力学：</span>
                      <span className="select-text">{ideology.causalLoop}</span>
                    </div>
                  )}
                </div>

                {/* Read-Only Source Turn / Evidence Preview Box */}
                {inspectedSource && (
                  <div
                    data-testid="director-readonly-source-preview"
                    className="rounded-xl border border-[#38487E]/50 bg-[#EEF1F8] p-3.5 space-y-2 text-[13px]"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <div className="inline-flex items-center gap-1.5 font-semibold text-[#38487E]">
                        <BookOpenIcon className="h-4 w-4 shrink-0" />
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
                        <div className="flex flex-wrap items-center justify-between gap-1 text-[12px]">
                          <span className="font-semibold text-[#2F231D]">
                            证据：{inspectedEvidence.kind} · {inspectedEvidence.sourceId}
                          </span>
                          <span className="font-mono text-[#7D6A50]">
                            owner={inspectedEvidence.owner}
                          </span>
                        </div>
                        <p className="whitespace-pre-wrap break-words font-serif text-[13px] leading-relaxed text-[#3B2E24]">
                          {inspectedEvidence.excerpt || "（无摘录）"}
                        </p>
                      </div>
                    )}

                    {inspectedNodeId && (
                      <div className="rounded-lg border border-[#D4C09B] bg-[#FFFDF8] p-2.5 space-y-1">
                        <div className="flex items-center justify-between gap-2 text-[12px]">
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
                              <div className="rounded bg-[#FBF6EA] px-2.5 py-1 text-[12.5px] text-[#5D4A35]">
                                <span className="font-semibold">玩家输入：</span>
                                {inspectedNodeInfo.node.userInput.trim().slice(0, 180)}
                              </div>
                            )}
                            <p className="whitespace-pre-wrap break-words font-serif text-[13px] leading-relaxed text-[#3B2E24]">
                              {extractNodePreviewText(inspectedNodeInfo.node) || "（节点无正文）"}
                            </p>
                          </>
                        ) : (
                          <div className="text-[12.5px] text-[#7D6A50]">
                            未在当前节点树中找到该节点 ID。
                          </div>
                        )}
                      </div>
                    )}
                  </div>
                )}

                {/* Unresolved Conflicts */}
                {unresolvedConflicts.length > 0 && (
                  <div className="space-y-2 rounded-xl border border-[#9E3B49] bg-[#F8E7E2] p-3.5">
                    <div className="text-[13px] font-semibold text-[#7A2A34]">
                      待处理同步冲突 ({unresolvedConflicts.length})
                    </div>
                    {unresolvedConflicts.map((conflict) => (
                      <div
                        key={conflict.id}
                        className="rounded-lg border border-[#9E3B49]/40 bg-[#FFFDF8] p-2.5 space-y-1.5 text-[13px]"
                      >
                        <div className="font-medium text-[#2F231D]">{conflict.reason}</div>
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
                            标记已解决
                          </GrimoireButton>
                        </div>
                      </div>
                    ))}
                  </div>
                )}

                {/* Empty Notice when actor hasn't been analyzed with dynamic ideology model yet */}
                {!hasIdeologyContent && (
                  <div className="rounded-xl border border-dashed border-[#D4C09B] bg-[#FBF6EA] px-4 py-4 text-[13px] leading-[1.6] text-[#5D4A35]">
                    该角色尚未按「四论动态张力 + 爱欲结构」完成推演。点击上方「立刻推演」或继续推进一轮剧情，即可自动生成最新意识形态矩阵。
                  </div>
                )}

                {/* 1. 2x2 Four-Domain Dynamic Tension Matrix */}
                <div className="grid grid-cols-1 gap-3 xl:grid-cols-2">
                  {FOUR_DOMAINS.map((spec) => {
                    const dom: TheaterIdeologyDomainState | undefined = ideology?.[spec.key];
                    const isEditingThis = domainEditDraft?.targetDomain === spec.key;
                    const isBusy = reviewBusyTargetId === spec.key;
                    return (
                      <div
                        key={spec.key}
                        data-testid={`mind-domain-${spec.key}`}
                        className={`rounded-xl border border-[#D4C09B] border-l-[4px] ${spec.borderClass} bg-[#FFFDF8] p-3.5 space-y-2.5 flex flex-col`}
                      >
                        <div className="flex flex-wrap items-start justify-between gap-2">
                          <div className="space-y-0.5 min-w-0">
                            <div className="flex flex-wrap items-center gap-1.5">
                              <span className={`font-semibold text-[14.5px] ${spec.labelClass}`}>
                                {spec.titleZh}
                              </span>
                              <span className="font-mono text-[12px] text-[#7D6A50]">
                                {spec.titleEn}
                              </span>
                              {dom?.manualLock && (
                                <span className="grimoire-stamp !py-0.5 !px-1.5 !text-[12px]">
                                  已锁定
                                </span>
                              )}
                            </div>
                            <div className="text-[12px] text-[#7D6A50]">{spec.subtitle}</div>
                          </div>

                          {dom && (
                            <span
                              className={`shrink-0 rounded-full border px-2.5 py-0.5 text-[12px] font-semibold ${tensionBadgeClass(
                                dom.tension.motion,
                              )}`}
                            >
                              {formatTensionVector(dom.tension)}
                            </span>
                          )}
                        </div>

                        {isEditingThis ? (
                          renderDomainEditorForm(
                            spec.slot1Label,
                            spec.slot2Label,
                            spec.slot3Label,
                            true,
                          )
                        ) : !dom ? (
                          <div className="flex-1 flex flex-col justify-between gap-2 pt-1">
                            <div className="text-[13px] text-[#8A7455]">
                              暂未推演出{spec.titleZh}动态张力。
                            </div>
                            <div className="flex justify-end">
                              <button
                                type="button"
                                onClick={() => openDomainEditor(spec.key, null)}
                                className="rounded-full border border-[#D4C09B] bg-[#FBF6EA] px-2.5 py-1 text-[12px] font-medium text-[#5D4A35] hover:border-[#7A2A34] hover:text-[#7A2A34] cursor-pointer"
                              >
                                手动填写
                              </button>
                            </div>
                          </div>
                        ) : (
                          <>
                            <div className="space-y-2 flex-1">
                              {dom.foundation && (
                                <div className="rounded-lg border border-[#E4D3B3] bg-[#FBF6EA] px-3 py-2 space-y-0.5">
                                  <div className="text-[12px] font-semibold text-[#6E5C48]">
                                    {spec.slot1Label}
                                  </div>
                                  <p className="whitespace-pre-wrap break-words text-[13.5px] leading-[1.65] text-[#2F231D] select-text">
                                    {dom.foundation}
                                  </p>
                                </div>
                              )}
                              {dom.anchorOrBoundary && (
                                <div className="rounded-lg border border-[#E4D3B3] bg-[#FBF6EA] px-3 py-2 space-y-0.5">
                                  <div className="text-[12px] font-semibold text-[#6E5C48]">
                                    {spec.slot2Label}
                                  </div>
                                  <p className="whitespace-pre-wrap break-words text-[13.5px] leading-[1.65] text-[#2F231D] select-text">
                                    {dom.anchorOrBoundary}
                                  </p>
                                </div>
                              )}
                              {dom.fissureOrTension && (
                                <div className="rounded-lg border border-[#C5A265]/65 bg-[#FFFDF8] px-3 py-2 space-y-0.5">
                                  <div className="text-[12px] font-semibold text-[#7A2A34]">
                                    {spec.slot3Label}
                                  </div>
                                  <p className="whitespace-pre-wrap break-words text-[13.5px] leading-[1.65] text-[#2F231D] select-text">
                                    {dom.fissureOrTension}
                                  </p>
                                </div>
                              )}
                            </div>

                            <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[#E4D3B3] pt-2">
                              <div className="flex flex-wrap items-center gap-1.5">
                                {dom.evidenceIds.map((evId) => renderEvidenceChip(evId))}
                                {dom.updatedAtNodeId &&
                                  renderNodeChip(dom.updatedAtNodeId, "更新")}
                              </div>
                              <div className="flex items-center gap-1.5">
                                <button
                                  type="button"
                                  disabled={isBusy}
                                  onClick={() =>
                                    void handleReviewMindChange({
                                      actorId: activeActorView.actor.actorId,
                                      expectedRevision: activeActorView.revision,
                                      targetId: spec.key,
                                      action: dom.manualLock
                                        ? "unlock_ideology_domain"
                                        : "lock_ideology_domain",
                                      successNotice: dom.manualLock
                                        ? `已解锁「${spec.titleZh}」`
                                        : `已锁定「${spec.titleZh}」，旁路推演不可覆写`,
                                    })
                                  }
                                  className="rounded-full border border-[#D4C09B] bg-[#FFFDF8] px-2.5 py-0.5 text-[12px] font-medium text-[#5D4A35] hover:border-[#38487E] hover:text-[#38487E] disabled:opacity-45 cursor-pointer"
                                >
                                  {dom.manualLock ? "解锁" : "锁定"}
                                </button>
                                <button
                                  type="button"
                                  disabled={isBusy}
                                  onClick={() => openDomainEditor(spec.key, dom)}
                                  className="rounded-full border border-[#D4C09B] bg-[#FFFDF8] px-2.5 py-0.5 text-[12px] font-medium text-[#5D4A35] hover:border-[#7A2A34] hover:text-[#7A2A34] disabled:opacity-45 cursor-pointer"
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

                {/* 2. Dedicated Love & Sex (爱欲与亲密结构 · Eros) Card */}
                <div
                  data-testid="mind-domain-eros"
                  className="rounded-xl border border-[#9E3B49]/55 border-l-[4px] border-l-[#9E3B49] bg-[#FFFDF8] p-3.5 space-y-2.5"
                >
                  <div className="flex flex-wrap items-start justify-between gap-2">
                    <div className="space-y-0.5">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="font-semibold text-[14.5px] text-[#7A2A34]">
                          爱欲与亲密结构
                        </span>
                        <span className="font-mono text-[12px] text-[#7D6A50]">Eros</span>
                        {ideology?.eros?.manualLock && (
                          <span className="grimoire-stamp !py-0.5 !px-1.5 !text-[12px]">
                            已锁定
                          </span>
                        )}
                      </div>
                      <div className="text-[12px] text-[#7D6A50]">
                        爱与性切分 · 渴望 vs 享乐驱动 · 亲密底线与失控开关（严禁混入物理数值）
                      </div>
                    </div>

                    {ideology?.eros && (
                      <span
                        className={`shrink-0 rounded-full border px-2.5 py-0.5 text-[12px] font-semibold ${tensionBadgeClass(
                          ideology.eros.tension.motion,
                        )}`}
                      >
                        {formatTensionVector(ideology.eros.tension)}
                      </span>
                    )}
                  </div>

                  {domainEditDraft?.targetDomain === "eros" ? (
                    renderDomainEditorForm(
                      "爱与性的切分/绑定",
                      "情感渴望 vs 享乐驱动",
                      "亲密底线、羞耻防线与失控开关",
                      false,
                    )
                  ) : !ideology?.eros ? (
                    <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-dashed border-[#D4C09B] bg-[#FBF6EA] px-3 py-2.5 text-[13px] text-[#6E5C48]">
                      <span>该角色当前暂无爱欲与亲密纠缠记录（非亲密角色可留空）。</span>
                      <button
                        type="button"
                        onClick={() => openDomainEditor("eros", null)}
                        className="rounded-full border border-[#D4C09B] bg-[#FFFDF8] px-2.5 py-1 text-[12px] font-medium text-[#7A2A34] hover:border-[#7A2A34] cursor-pointer"
                      >
                        手动补充
                      </button>
                    </div>
                  ) : (
                    <>
                      <div className="grid grid-cols-1 gap-2.5 md:grid-cols-3">
                        <div className="rounded-lg border border-[#E4D3B3] bg-[#FBF6EA] px-3 py-2.5 space-y-1">
                          <div className="text-[12px] font-semibold text-[#7A2A34]">
                            爱与性的切分 / 绑定
                          </div>
                          <p className="whitespace-pre-wrap break-words text-[13.5px] leading-[1.65] text-[#2F231D] select-text">
                            {ideology.eros.loveVsLustSplit || "—"}
                          </p>
                        </div>
                        <div className="rounded-lg border border-[#E4D3B3] bg-[#FBF6EA] px-3 py-2.5 space-y-1">
                          <div className="text-[12px] font-semibold text-[#7A2A34]">
                            情感渴望 vs 享乐驱动
                          </div>
                          <p className="whitespace-pre-wrap break-words text-[13.5px] leading-[1.65] text-[#2F231D] select-text">
                            {ideology.eros.desireVsJouissance || "—"}
                          </p>
                        </div>
                        <div className="rounded-lg border border-[#C5A265]/75 bg-[#FFFDF8] px-3 py-2.5 space-y-1">
                          <div className="text-[12px] font-semibold text-[#7A2A34]">
                            亲密底线与失控开关
                          </div>
                          <p className="whitespace-pre-wrap break-words text-[13.5px] leading-[1.65] text-[#2F231D] select-text">
                            {ideology.eros.intimacyTabooAndTrigger || "—"}
                          </p>
                        </div>
                      </div>

                      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[#E4D3B3] pt-2">
                        <div className="flex flex-wrap items-center gap-1.5">
                          {ideology.eros.evidenceIds.map((evId) => renderEvidenceChip(evId))}
                          {ideology.eros.updatedAtNodeId &&
                            renderNodeChip(ideology.eros.updatedAtNodeId, "更新")}
                        </div>
                        <div className="flex items-center gap-1.5">
                          <button
                            type="button"
                            disabled={reviewBusyTargetId === "eros"}
                            onClick={() =>
                              void handleReviewMindChange({
                                actorId: activeActorView.actor.actorId,
                                expectedRevision: activeActorView.revision,
                                targetId: "eros",
                                action: ideology.eros?.manualLock
                                  ? "unlock_ideology_domain"
                                  : "lock_ideology_domain",
                                successNotice: ideology.eros?.manualLock
                                  ? "已解锁「爱欲结构」"
                                  : "已锁定「爱欲结构」，旁路推演不可覆写",
                              })
                            }
                            className="rounded-full border border-[#D4C09B] bg-[#FFFDF8] px-2.5 py-0.5 text-[12px] font-medium text-[#5D4A35] hover:border-[#38487E] hover:text-[#38487E] disabled:opacity-45 cursor-pointer"
                          >
                            {ideology.eros.manualLock ? "解锁" : "锁定"}
                          </button>
                          <button
                            type="button"
                            disabled={reviewBusyTargetId === "eros"}
                            onClick={() => openDomainEditor("eros", null)}
                            className="rounded-full border border-[#D4C09B] bg-[#FFFDF8] px-2.5 py-0.5 text-[12px] font-medium text-[#5D4A35] hover:border-[#7A2A34] hover:text-[#7A2A34] disabled:opacity-45 cursor-pointer"
                          >
                            编辑
                          </button>
                        </div>
                      </div>
                    </>
                  )}
                </div>

                {/* 3. Ideology Sliding Trajectory (滑动轨迹) */}
                {(ideology?.shifts?.length ?? 0) > 0 && (
                  <div
                    data-testid="mind-section-shifts"
                    className="rounded-xl border border-[#D4C09B] bg-[#FFFDF8] p-3.5 space-y-2.5"
                  >
                    <button
                      type="button"
                      onClick={() => setShiftsExpanded((v) => !v)}
                      className="flex w-full items-center justify-between gap-2 text-[13.5px] font-semibold text-[#2F231D] cursor-pointer"
                    >
                      <span>意识形态滑动轨迹 ({ideology?.shifts.length ?? 0})</span>
                      <span className="text-[12px] font-normal text-[#7D6A50]">
                        {shiftsExpanded ? "收起 ▲" : "展开 ▼"}
                      </span>
                    </button>

                    {shiftsExpanded && (
                      <div className="space-y-2">
                        {[...(ideology?.shifts ?? [])].reverse().map((shift) => {
                          const isBusy = reviewBusyTargetId === shift.id;
                          return (
                            <div
                              key={shift.id}
                              className={`rounded-lg border border-[#E4D3B3] bg-[#FBF6EA] p-3 space-y-1.5 text-[13px] ${
                                shift.reverted ? "opacity-60" : ""
                              }`}
                            >
                              <div className="flex flex-wrap items-center justify-between gap-2">
                                <div className="flex flex-wrap items-center gap-1.5">
                                  <span className="font-semibold text-[#38487E]">
                                    {DOMAIN_KEY_LABELS[shift.targetDomain] ?? shift.targetDomain}
                                  </span>
                                  <span className="rounded bg-[#FFFDF8] px-2 py-0.5 text-[12px] text-[#5D4A35]">
                                    {formatTensionVector(shift.fromTension)} ⟶{" "}
                                    {formatTensionVector(shift.toTension)}
                                  </span>
                                  {shift.reverted && (
                                    <span className="rounded bg-[#F5ECD9] px-1.5 py-0.5 text-[12px] text-[#7D6A50]">
                                      已回滚
                                    </span>
                                  )}
                                </div>
                                <div className="flex items-center gap-1.5">
                                  {shift.nodeId && renderNodeChip(shift.nodeId, "节点")}
                                  <span className="font-mono text-[12px] text-[#7D6A50]">
                                    r{shift.revision}
                                  </span>
                                </div>
                              </div>

                              {shift.summary && (
                                <p className="text-[13px] leading-[1.6] text-[#2F231D]">
                                  {shift.summary}
                                </p>
                              )}
                              {shift.failingPremise && (
                                <div className="text-[12.5px] text-[#7A2A34]">
                                  <span className="font-semibold">失灵旧前提：</span>
                                  <span>{shift.failingPremise}</span>
                                </div>
                              )}

                              <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
                                <div className="flex flex-wrap gap-1.5">
                                  {shift.evidenceIds.map((evId) => renderEvidenceChip(evId))}
                                </div>
                                {!shift.reverted && (
                                  <button
                                    type="button"
                                    disabled={isBusy}
                                    onClick={() =>
                                      void handleReviewMindChange({
                                        actorId: activeActorView.actor.actorId,
                                        expectedRevision: activeActorView.revision,
                                        targetId: shift.id,
                                        action: "revert_ideology_shift",
                                        reason: "导演手动回滚滑动",
                                        successNotice: "已回滚此次滑动并恢复先前张力状态",
                                      })
                                    }
                                    className="rounded-full border border-[#D4C09B] bg-[#FFFDF8] px-2.5 py-0.5 text-[12px] font-medium text-[#7A2A34] hover:border-[#7A2A34] disabled:opacity-45 cursor-pointer"
                                  >
                                    回滚此次滑动
                                  </button>
                                )}
                              </div>
                            </div>
                          );
                        })}
                      </div>
                    )}
                  </div>
                )}

                {/* 4. 认知边界 (Beliefs) */}
                <div
                  data-testid="mind-section-beliefs"
                  className="rounded-xl border border-[#D4C09B] bg-[#FFFDF8] p-3.5 space-y-2"
                >
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <h4 className="text-[13.5px] font-semibold text-[#2F231D]">
                      认知边界与信念 ({activeActorView.beliefs.length})
                    </h4>
                    <span className="text-[12px] text-[#7D6A50]">
                      区分已确知、存疑与被误导的信息渠道
                    </span>
                  </div>
                  {activeActorView.beliefs.length === 0 ? (
                    <div className="text-[13px] text-[#8A7455]">暂无独立信念条目。</div>
                  ) : (
                    <div className="space-y-2">
                      {activeActorView.beliefs.map((belief) => (
                        <div
                          key={belief.id}
                          className={`rounded-lg border border-[#E4D3B3] bg-[#FBF6EA] p-2.5 space-y-1 text-[13px] ${
                            belief.supersededBy ? "opacity-65" : ""
                          }`}
                        >
                          <div className="flex flex-wrap items-center justify-between gap-1.5">
                            <div className="flex flex-wrap items-center gap-1.5">
                              <span className="grimoire-stamp indigo !py-0.5 !px-2 !text-[12px]">
                                {BELIEF_LEVEL_LABELS[belief.level] ?? belief.level}
                              </span>
                              <span className="font-medium text-[#2F231D]">{belief.factRef}</span>
                              {belief.supersededBy && (
                                <span className="rounded bg-[#F5ECD9] px-1.5 py-0.5 text-[12px] text-[#8A7455]">
                                  已被后续认知取代
                                </span>
                              )}
                            </div>
                            {belief.asOfNodeId && renderNodeChip(belief.asOfNodeId, "节点")}
                          </div>
                          <p className="text-[13px] leading-relaxed text-[#3B2E24]">
                            {belief.believedDetail}
                          </p>
                          {belief.openQuestion && (
                            <div className="rounded bg-[#FFFDF8] px-2.5 py-1 text-[12.5px] text-[#7A541C]">
                              未解疑问：{belief.openQuestion}
                            </div>
                          )}
                          <div className="text-[12px] text-[#7D6A50]">渠道：{belief.source}</div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                {/* 5. 独立议程 (Agendas) */}
                {activeActorView.agendas.length > 0 && (
                  <div className="rounded-xl border border-[#D4C09B] bg-[#FFFDF8] p-3.5 space-y-2">
                    <h4 className="text-[13.5px] font-semibold text-[#2F231D]">
                      独立议程 ({activeActorView.agendas.length})
                    </h4>
                    <div className="space-y-2">
                      {activeActorView.agendas.map((agenda) => (
                        <div
                          key={agenda.id}
                          className="rounded-lg border border-[#E4D3B3] bg-[#FBF6EA] p-2.5 space-y-1 text-[13px]"
                        >
                          <div className="flex flex-wrap items-center justify-between gap-1.5">
                            <span className="font-medium text-[#2F231D]">{agenda.intent}</span>
                            <span className="grimoire-stamp indigo !py-0.5 !px-2 !text-[12px]">
                              {AGENDA_STATUS_LABELS[agenda.status] ?? agenda.status}
                            </span>
                          </div>
                          <div className="flex flex-wrap gap-2 text-[12px] text-[#6E5C48]">
                            {agenda.authority && <span>权限：{agenda.authority}</span>}
                            {agenda.timeWindow && <span>窗口：{agenda.timeWindow}</span>}
                            {agenda.storyDeadline && <span>期限：{agenda.storyDeadline}</span>}
                          </div>
                        </div>
                      ))}
                    </div>
                  </div>
                )}

                {/* 6. Collapsible Delta Log */}
                {historyPage && historyPage.deltas.length > 0 && (
                  <div className="rounded-xl border border-[#D4C09B] bg-[#FFFDF8] p-3.5 space-y-2">
                    <button
                      type="button"
                      onClick={() => setDeltasExpanded((v) => !v)}
                      className="flex w-full items-center justify-between text-[13px] font-medium text-[#5D4A35] hover:text-[#2F231D] cursor-pointer"
                    >
                      <span>增量变更日志 ({historyPage.deltas.length})</span>
                      <span>{deltasExpanded ? "收起 ▲" : "展开 ▼"}</span>
                    </button>

                    {deltasExpanded && (
                      <div className="space-y-1.5">
                        {historyPage.deltas.map((delta) => (
                          <div
                            key={delta.id}
                            className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[#E4D3B3] bg-[#FBF6EA] px-2.5 py-1.5 text-[12.5px]"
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
                            <span className="font-mono text-[12px] text-[#8A7455]">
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
              </>
            )}
          </div>
        </div>
      )}

      <DirectorCuratedRulesSection
        activeSessionId={activeSessionId}
        activeCardId={activeCardId}
        defaultCardRevision={defaultCardRevision}
        onShowNotice={onShowNotice}
      />
    </section>
  );
};
