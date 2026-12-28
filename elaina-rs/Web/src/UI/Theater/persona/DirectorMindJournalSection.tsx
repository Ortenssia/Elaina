import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  theaterApi,
  type TheaterMindAgendaStatus,
  type TheaterMindAwarenessKind,
  type TheaterMindAxis,
  type TheaterMindClaim,
  type TheaterMindEventStatus,
  type TheaterMindEvidenceRef,
  type TheaterMindHistoryPage,
  type TheaterMindReviewAction,
  type TheaterMindStabilityKind,
  type TheaterSession,
  type TheaterStoryNode,
} from "../../../Service/theaterApi";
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
    setEditingClaimId(null);
    setInspectedSource(null);
    setMobileShowDetail(false);
    setDeltasExpanded(false);
  }, [activeSessionId]);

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
    if (!editingClaimId) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      setEditingClaimId(null);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [editingClaimId]);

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

  if (!directorMode) return null;

  return (
    <>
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
                    onClick={onSelectFourAxisMode}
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

          <DirectorCuratedRulesSection
            activeSessionId={activeSessionId}
            activeCardId={activeCardId}
            defaultCardRevision={defaultCardRevision}
            onShowNotice={onShowNotice}
          />
        </section>
      )}
    </>
  );
};
