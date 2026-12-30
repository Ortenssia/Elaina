import React, { useEffect, useMemo, useState } from "react";
import {
  THEATER_PERSONA_CARD_NATIVE_ID,
  type TheaterCharacterCard,
  type TheaterChronicleEntry,
  type TheaterCompactionSettings,
  type TheaterMemoryTable,
  type TheaterSession,
  type TheaterStateSnapshot,
} from "../../../Service/theaterApi";
import { GrimoireButton, GrimoireCheckbox } from "../../Grimoire/GrimoireControls";
import { Select, type SelectGroup, type SelectOption } from "../../ui/select";
import { theaterFoley } from "../theaterFoley";
import {
  CURATED_KOKORO_ZH_FEMALE_VOICES,
  CURATED_KOKORO_ZH_MALE_VOICES,
} from "../theaterVoiceCasting";
import { TheaterMemoryLedgerPanel } from "../TheaterMemoryLedgerPanel";
import { detectCardNativeUserProfile } from "../utils/cardNativeUserDetector";
import { selectCanUseTts, useTheaterSessionStore } from "../stores";

export type TheaterNotesTabId = "persona" | "chronicles" | "tables";

export interface TheaterNotesDrawerProps {
  activeSession: TheaterSession;
  activeCard?: TheaterCharacterCard | null;
  openingText?: string | null;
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
  hasCardStatusBar?: boolean;
  onOpenStatusDock?: () => void;
  availableGuestCards?: TheaterCharacterCard[];
  guestCardIds?: string[];
  speakerVoiceMap?: Record<string, string>;
  onUpdateSessionCast?: (payload: {
    guestCardIds?: string[];
    speakerVoiceMap?: Record<string, string>;
  }) => void | Promise<void>;
  onShowNotice: (msg: string) => void;
}

export const TheaterNotesDrawer: React.FC<TheaterNotesDrawerProps> = ({
  activeSession,
  activeCard,
  openingText,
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
  hasCardStatusBar = false,
  onOpenStatusDock,
  availableGuestCards,
  guestCardIds,
  speakerVoiceMap,
  onUpdateSessionCast,
  onShowNotice,
}) => {
  const canUseTts = useTheaterSessionStore(selectCanUseTts);
  const globalMemoryRoute = useTheaterSessionStore(
    (s) => s.runtimeConfig?.memory_primary ?? null,
  );
  const [castSectionOpen, setCastSectionOpen] = useState(false);
  const [savingCast, setSavingCast] = useState(false);
  const [newSpeakerName, setNewSpeakerName] = useState("");
  const [newSpeakerVoice, setNewSpeakerVoice] = useState<string>("mute");
  const [editingSpeakerKey, setEditingSpeakerKey] = useState<string | null>(null);
  const [editingSpeakerNameDraft, setEditingSpeakerNameDraft] = useState("");
  const [editingSpeakerVoiceDraft, setEditingSpeakerVoiceDraft] = useState<string>("mute");

  const effectiveOpeningText = useMemo(() => {
    if (openingText !== undefined) return openingText;
    if (typeof activeSession.greetingIndex === "number" && activeCard) {
      const raw =
        activeSession.greetingIndex > 0
          ? (activeCard.alternateGreetings?.[activeSession.greetingIndex - 1] ?? "")
          : (activeCard.firstMes ?? "");
      if (raw.trim()) return raw;
    }
    const rootTurn =
      activeSession.storyNodes?.find((n) => !n.parentId)?.stageTurn ??
      activeSession.storyNodes?.[0]?.stageTurn ??
      activeSession.turns?.[0];
    const fromTurn =
      rootTurn?.rawOutput?.trim() ||
      rootTurn?.beats
        ?.map((b) => b.displayText)
        .filter(Boolean)
        .join("\n")
        .trim() ||
      "";
    if (fromTurn) return fromTurn;
    return activeCard?.firstMes?.trim() ? activeCard.firstMes : null;
  }, [openingText, activeSession, activeCard]);

  const detectedCardNativeUser = useMemo(
    () => detectCardNativeUserProfile(activeCard, effectiveOpeningText),
    [activeCard, effectiveOpeningText],
  );
  const activeExternalPersona = useMemo(() => {
    if (notePersonaDraft === THEATER_PERSONA_CARD_NATIVE_ID) return null;
    const pid = notePersonaDraft || theaterSnapshot?.defaultPersonaId || "";
    return theaterSnapshot?.personas?.find((p) => p.id === pid) ?? null;
  }, [notePersonaDraft, theaterSnapshot?.defaultPersonaId, theaterSnapshot?.personas]);

  useEffect(() => {
    if (!editingChronicleId && !editingSpeakerKey) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      const target = e.target as Element | null;
      if (target?.closest('[role="listbox"], [data-radix-popper-content-wrapper]')) return;
      e.preventDefault();
      e.stopPropagation();
      if (editingSpeakerKey) {
        setEditingSpeakerKey(null);
      } else if (editingChronicleId) {
        setEditingChronicleId(null);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [editingChronicleId, editingSpeakerKey, setEditingChronicleId]);

  useEffect(() => {
    setEditingSpeakerKey(null);
    setEditingSpeakerNameDraft("");
    setNewSpeakerName("");
  }, [activeSession.id]);

  const currentGuestIds = useMemo(
    () => guestCardIds ?? activeSession.guestCardIds ?? [],
    [guestCardIds, activeSession.guestCardIds],
  );
  const currentVoiceMap = useMemo(
    () => speakerVoiceMap ?? activeSession.speakerVoiceMap ?? {},
    [speakerVoiceMap, activeSession.speakerVoiceMap],
  );
  const voiceMapEntries = useMemo(
    () => Object.entries(currentVoiceMap),
    [currentVoiceMap],
  );
  const selectableGuestCards = useMemo(
    () => (availableGuestCards ?? []).filter((c) => c.id !== activeSession.cardId),
    [availableGuestCards, activeSession.cardId],
  );
  const knownPresetVoiceSet = useMemo(
    () =>
      new Set<string>([
        "mute",
        ...CURATED_KOKORO_ZH_FEMALE_VOICES,
        ...CURATED_KOKORO_ZH_MALE_VOICES,
      ]),
    [],
  );

  const commitCastUpdate = async (payload: {
    guestCardIds?: string[];
    speakerVoiceMap?: Record<string, string>;
  }) => {
    if (!onUpdateSessionCast || savingCast) return;
    setSavingCast(true);
    try {
      await onUpdateSessionCast(payload);
    } catch (err) {
      onShowNotice(`更新客串与声线分配失败：${String(err)}`);
    } finally {
      setSavingCast(false);
    }
  };

  const handleToggleGuestCard = async (cardId: string) => {
    if (!onUpdateSessionCast || savingCast) return;
    theaterFoley.playClick("soft");
    const exists = currentGuestIds.includes(cardId);
    if (!exists && currentGuestIds.length >= 3) {
      onShowNotice("同场客串最多同时启用 3 位只读角色");
      return;
    }
    const nextIds = exists
      ? currentGuestIds.filter((id) => id !== cardId)
      : [...currentGuestIds, cardId];
    await commitCastUpdate({ guestCardIds: nextIds });
  };

  const handleAddSpeakerVoice = async () => {
    const speaker = newSpeakerName.trim();
    if (!speaker || !onUpdateSessionCast || savingCast) return;
    theaterFoley.playClick("soft");
    const nextMap = { ...currentVoiceMap, [speaker]: newSpeakerVoice };
    setNewSpeakerName("");
    await commitCastUpdate({ speakerVoiceMap: nextMap });
  };

  const handleChangeSpeakerVoice = async (speaker: string, voice: string) => {
    if (!onUpdateSessionCast || savingCast) return;
    const nextMap = { ...currentVoiceMap, [speaker]: voice };
    await commitCastUpdate({ speakerVoiceMap: nextMap });
  };

  const handleRemoveSpeakerVoice = async (speaker: string) => {
    if (!onUpdateSessionCast || savingCast) return;
    theaterFoley.playClick("soft");
    const nextMap = { ...currentVoiceMap };
    delete nextMap[speaker];
    if (editingSpeakerKey === speaker) {
      setEditingSpeakerKey(null);
    }
    await commitCastUpdate({ speakerVoiceMap: nextMap });
  };

  const handleSaveSpeakerEdit = async (originalSpeaker: string) => {
    const nextSpeaker = editingSpeakerNameDraft.trim();
    if (!nextSpeaker || !onUpdateSessionCast || savingCast) return;
    theaterFoley.playClick("soft");
    const nextMap: Record<string, string> = {};
    for (const [k, v] of Object.entries(currentVoiceMap)) {
      if (k === originalSpeaker) continue;
      nextMap[k] = v;
    }
    nextMap[nextSpeaker] = editingSpeakerVoiceDraft;
    setEditingSpeakerKey(null);
    await commitCastUpdate({ speakerVoiceMap: nextMap });
  };

  const buildVoiceSelectProps = (
    currentValue: string,
  ): { options: SelectOption[]; groups: SelectGroup[] } => ({
    options: [
      { value: "mute", label: "静音跳过 (mute)" },
      ...(currentValue && !knownPresetVoiceSet.has(currentValue)
        ? [{ value: currentValue, label: `当前：${currentValue}` }]
        : []),
    ],
    groups: [
      {
        label: "Kokoro 中文女声 (zf_*)",
        options: CURATED_KOKORO_ZH_FEMALE_VOICES.map((v) => ({
          value: v,
          label: `女声 · ${v}`,
        })),
      },
      {
        label: "Kokoro 中文男声 (zm_*)",
        options: CURATED_KOKORO_ZH_MALE_VOICES.map((v) => ({
          value: v,
          label: `男声 · ${v}`,
        })),
      },
    ],
  });

  return (
    <div
      onClick={() => {
        theaterFoley.playDrawerRustle();
        onClose();
      }}
      className="absolute inset-0 z-40 flex justify-end bg-[#1D1714]/28"
    >
      <aside
        role="dialog"
        aria-modal="true"
        aria-label="本场记忆"
        onClick={(e) => e.stopPropagation()}
        className={`grimoire-sheet theater-subpanel relative h-full max-w-[94vw] border-l border-[#C5A265]/65 flex flex-col text-[#2F2418] overflow-hidden shadow-[-14px_0_40px_rgba(68,50,30,0.22)] transition-[width] duration-200 ${
          notesTab === "tables" ? "w-[580px]" : "w-[480px]"
        }`}
      >
      <div className="flex items-center justify-between gap-3 border-b border-[#D8C29B] bg-[#F4E9D6]/65 px-4 py-3">
        <div className="min-w-0">
          <div
            style={{ fontFamily: "var(--font-display)" }}
            className="text-[15px] font-semibold tracking-[0.05em] text-[#332418]"
          >
            本场记忆
          </div>
          <div className="mt-0.5 text-[12px] leading-snug text-[#7D6A50]">
            人设 · 编年史 · 记忆表格
          </div>
        </div>
        <button
          type="button"
          onClick={onClose}
          aria-label="关闭本场记忆抽屉"
          title="关闭"
          className="inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-md border border-[#C5A265]/45 bg-[#FFFDF7]/80 text-[#7D6A50] transition-colors hover:bg-[#EFE2C6] hover:text-[#2F2418] cursor-pointer"
        >
          <svg viewBox="0 0 16 16" fill="none" aria-hidden="true" className="h-4 w-4">
            <path
              d="M4 4L12 12M12 4L4 12"
              stroke="currentColor"
              strokeWidth="1.6"
              strokeLinecap="round"
            />
          </svg>
        </button>
      </div>

      <div className="grimoire-subtab-bar px-4 pt-2 bg-[#F8F1E2]/75">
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
          ◆ 我的人设 · 作者注
        </button>
      </div>

      {notesTab === "tables" ? (
        <div className="flex flex-1 min-h-0 flex-col">
          {hasCardStatusBar && !activeSession.memoryTableEnabled && (
            <div className="mx-4 mt-3 flex items-center justify-between gap-2.5 rounded-lg border border-[#C5A265]/45 bg-[#FBF6EA]/85 px-3.5 py-2.5 text-[12.5px] leading-relaxed text-[#5D4A35]">
              <span>
                当前角色卡已自带状态栏，通用记忆表册主要用于无状态栏的纯文字卡。
              </span>
              {onOpenStatusDock && (
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playDrawerRustle();
                    onOpenStatusDock();
                  }}
                  className="shrink-0 text-[12.5px] font-medium text-[#862D3A] hover:underline cursor-pointer"
                >
                  打开右侧状态栏 →
                </button>
              )}
            </div>
          )}
          <TheaterMemoryLedgerPanel
            tables={activeSession.memoryTables ?? []}
            enabled={Boolean(activeSession.memoryTableEnabled)}
            autoExtract={activeSession.memoryTableAutoExtract ?? true}
            updateMode={
              activeSession.memoryTableUpdateMode ??
              (activeSession.memoryTableAutoExtract === false ? "manual" : "sidecar")
            }
            hasCardStatusBar={hasCardStatusBar}
            busy={savingMemoryTables}
            refreshing={refreshingMemoryTables}
            onUpdate={onUpdateMemoryTables}
            onRefreshWithAi={onRefreshMemoryTables}
          />
        </div>
      ) : notesTab === "chronicles" ? (
        <div className="flex-1 min-h-0 overflow-y-auto space-y-5 p-4 text-[13px]">
          <div className="border-b border-[#DECBA8] pb-3.5 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2 text-[12.5px] text-[#5D4A35]">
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
              <div className="border-l-2 border-[#8E3535] bg-[#F4E6D8]/70 px-3 py-2 text-[12.5px] leading-relaxed text-[#6E262E]">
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

          <div className="space-y-3">
            <div className="grimoire-section-rule justify-between">
              <span>当前分支已锁定卷宗</span>
              <span className="font-normal text-[12px] text-[#8A7455]">
                回退分岔自动隔离不同时间线
              </span>
            </div>

            {branchChronicleStats.onBranch.length === 0 ? (
              <div className="rounded-lg border border-dashed border-[#D6C19B] bg-[#FBF6EA]/70 px-4 py-5 text-center text-[12.5px] leading-relaxed text-[#7F6B51]">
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
                    <div key={entry.id} className="py-3 space-y-2">
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex min-w-0 items-center gap-2">
                          <span
                            className={`grimoire-stamp shrink-0 ${
                              entry.tier === "grand" ? "" : "indigo"
                            }`}
                          >
                            {entry.tier === "grand" ? "大总结" : "小总结"}
                          </span>
                          <span className="truncate text-[13.5px] font-semibold text-[#2F231D]">
                            {entry.title}
                          </span>
                          {entry.coveredNodeIds.length > 0 && (
                            <span className="shrink-0 font-mono text-[12px] text-[#8C7554]">
                              {entry.coveredNodeIds.length} 幕
                            </span>
                          )}
                        </div>
                        <div className="flex shrink-0 items-center gap-1.5 text-[12px]">
                          <button
                            type="button"
                            onClick={() => void onToggleChronicleHide(entry)}
                            className={`cursor-pointer rounded-full border px-2.5 py-0.5 text-[12px] font-medium transition-colors ${
                              entry.hideCoveredTurns
                                ? "border-[#38487E]/45 bg-[#38487E]/10 text-[#2E3C6C] hover:bg-[#38487E]/18"
                                : "border-[#C5A265]/50 bg-[#F5ECD9] text-[#7D6648] hover:bg-[#EDE0C4]"
                            }`}
                            title="切换是否对模型隐藏该卷宗覆盖的原始楼层（仅影响上下文，不影响翻书回看）"
                          >
                            {entry.hideCoveredTurns ? "已隐藏原文" : "保留原文"}
                          </button>
                        </div>
                      </div>

                      {isEditing ? (
                        <div
                          className="space-y-2.5 pt-1"
                          onKeyDown={(e) => {
                            if (e.key === "Escape") {
                              e.preventDefault();
                              e.stopPropagation();
                              setEditingChronicleId(null);
                            }
                          }}
                        >
                          <input
                            type="text"
                            autoFocus
                            value={editingChronicleTitle}
                            onChange={(e) => setEditingChronicleTitle(e.target.value)}
                            className="grimoire-ledger-input !text-[13px]"
                          />
                          <textarea
                            rows={5}
                            value={editingChronicleContent}
                            onChange={(e) => setEditingChronicleContent(e.target.value)}
                            className="grimoire-ledger-area font-sans !px-3 !py-2 !text-[13px] !leading-[1.75] resize-y"
                          />
                          <div className="flex justify-end gap-2">
                            <GrimoireButton
                              variant="subtle"
                              size="sm"
                              onClick={() => setEditingChronicleId(null)}
                            >
                              取消
                            </GrimoireButton>
                            <GrimoireButton
                              variant="seal"
                              size="sm"
                              onClick={() => void onSaveChronicleEdit()}
                            >
                              保存修订
                            </GrimoireButton>
                          </div>
                        </div>
                      ) : (
                        <>
                          <p className="font-serif text-[13px] leading-[1.75] text-[#463626] whitespace-pre-wrap select-text">
                            {entry.content}
                          </p>
                          <div className="flex flex-wrap items-center justify-end gap-2 pt-1 text-[12px]">
                            <button
                              type="button"
                              onClick={() => {
                                setEditingChronicleId(entry.id);
                                setEditingChronicleTitle(entry.title);
                                setEditingChronicleContent(entry.content);
                              }}
                              className="rounded-full border border-[#D4C09B]/85 bg-[#FBF6EA] px-2.5 py-1 text-[12px] font-medium text-[#5C4934] transition-colors hover:border-[#B08A4E] hover:bg-[#F3E8D0] hover:text-[#2F231D] cursor-pointer"
                            >
                              编辑
                            </button>
                            <button
                              type="button"
                              onClick={() => void onPromoteChronicle(entry)}
                              className="rounded-full border border-[#38487E]/35 bg-[#38487E]/[0.06] px-2.5 py-1 text-[12px] font-medium text-[#38487E] transition-colors hover:bg-[#38487E]/14 cursor-pointer"
                              title="将此段重要剧情固化为当前角色卡的记忆世界书词条"
                            >
                              固化至世界书
                            </button>
                            <button
                              type="button"
                              onClick={() => void onDeleteChronicle(entry)}
                              className="rounded-full border border-[#9E3B49]/35 bg-[#9E3B49]/[0.05] px-2.5 py-1 text-[12px] font-medium text-[#9E3B49] transition-colors hover:bg-[#9E3B49]/14 cursor-pointer"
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

          <div className="space-y-3 border-t border-[#DECBA8] pt-3.5">
            <div className="grimoire-section-rule">
              <span>压缩策略与专用书记官模型</span>
            </div>

            <div className="space-y-2.5">
              <div className="flex items-start gap-2.5">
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
                  className="text-left text-[13px] leading-snug text-[#3E2F20] cursor-pointer"
                >
                  <div>
                    历史旧 <code className="font-mono text-[12px]">[STATUS]</code> 自动减脂
                  </div>
                  <div className="mt-0.5 text-[12px] text-[#836C4E]">
                    仅保留最新 {compactionDraft.keepRecentStatusTurns} 轮状态块
                  </div>
                </button>
              </div>
              <div className="flex items-start gap-2.5">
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
                  className="text-left text-[13px] leading-snug text-[#3E2F20] cursor-pointer"
                >
                  <div>满批次后后台自动归档</div>
                  <div className="mt-0.5 text-[12px] text-[#836C4E]">
                    默认关闭，开启后每满一批异步压卷
                  </div>
                </button>
              </div>
              <div className="flex items-start gap-2.5">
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
                  className="text-left text-[13px] leading-snug text-[#3E2F20] cursor-pointer"
                >
                  <div>远古剧情精准召回（本分支历史 RAG）</div>
                  <div className="mt-0.5 text-[12px] text-[#836C4E]">
                    自动检索已归档与窗口外原文片段，严格不跨分支
                  </div>
                </button>
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-x-4 gap-y-2 text-[12.5px] text-[#5C4934]">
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
                  className="grimoire-ledger-input !w-14 !px-1.5 !py-0.5 text-center font-mono !text-[12.5px]"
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
                  className="grimoire-ledger-input !w-14 !px-1.5 !py-0.5 text-center font-mono !text-[12.5px]"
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
                  className="grimoire-ledger-input !w-12 !px-1.5 !py-0.5 text-center font-mono !text-[12.5px]"
                />
                <span>轮</span>
              </label>
            </div>

            <div className="block space-y-1.5">
              <span className="text-[12.5px] text-[#6E5941]">
                专用摘要模型（可选，推荐便宜快速模型如 Flash）
              </span>
              <Select
                tone="auto"
                size="sm"
                aria-label="专用摘要模型"
                value={
                  compactionDraft.summaryProvider && compactionDraft.summaryModel
                    ? `${compactionDraft.summaryProvider}::${compactionDraft.summaryModel}`
                    : ""
                }
                onChange={(v) => {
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
                options={[
                  {
                    value: "",
                    label:
                      globalMemoryRoute?.provider?.trim() && globalMemoryRoute?.model?.trim()
                        ? `跟随全局记忆模型（${globalMemoryRoute.provider.trim()} · ${globalMemoryRoute.model.trim()}）`
                        : `跟随当前篇章主模型（${effectiveModel || "默认"}）`,
                  },
                ]}
                groups={availableModelGroups.map((g) => ({
                  label: g.provider,
                  options: g.models.map((m) => ({
                    value: `${g.provider}::${m}`,
                    label: `${g.provider} · ${m}`,
                  })),
                }))}
              />
            </div>
          </div>
        </div>
      ) : (
        <div className="flex-1 min-h-0 overflow-y-auto space-y-5 p-4 text-[13px]">
          <div className="space-y-2.5">
            <div className="grimoire-section-rule justify-between">
              <div className="flex items-center gap-2">
                <span>I</span>
                <label>
                  玩家人设（<code className="font-mono text-[12px]">{"{{user}}"}</code>）
                </label>
              </div>
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  onOpenCodexSection("personas");
                }}
                className="text-[12px] font-medium text-[#7A2A34] hover:underline cursor-pointer"
              >
                管理人设档案 →
              </button>
            </div>
            {detectedCardNativeUser && notePersonaDraft !== THEATER_PERSONA_CARD_NATIVE_ID && (
              <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[#C98A42]/55 bg-[#FBF0DC] px-3 py-2 text-[12px] text-[#6E4419]">
                <div className="min-w-0 flex-1 leading-relaxed">
                  <div className="font-medium">
                    检测到本卡自带主角设定（{detectedCardNativeUser.source}
                    {detectedCardNativeUser.detectedName
                      ? ` · 主角「${detectedCardNativeUser.detectedName}」`
                      : ""}
                    ）
                  </div>
                  <div className="text-[11.5px] text-[#7E562A]">
                    当前外部人设「{activeExternalPersona?.name ?? "全局默认"}」
                    {activeExternalPersona?.description.trim()
                      ? "含人设描述，可能会与卡内性别或身份设定冲突。"
                      : "会覆盖本篇主角身份。"}
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setNotePersonaDraft(THEATER_PERSONA_CARD_NATIVE_ID);
                    if (detectedCardNativeUser.detectedName && !noteUserNameOverrideDraft.trim()) {
                      setNoteUserNameOverrideDraft(detectedCardNativeUser.detectedName);
                    }
                    onShowNotice("已切换为「卡内自带身份」，请点底部「保存本篇设定」生效");
                  }}
                  className="shrink-0 rounded-[6px] border border-[#9E3B49] bg-[#9E3B49] px-2.5 py-1 text-[11.5px] font-medium text-[#FDF8EE] hover:bg-[#842D39] transition-colors cursor-pointer"
                >
                  切为卡内自带身份
                </button>
              </div>
            )}
            <Select
              tone="auto"
              size="sm"
              aria-label="玩家人设"
              value={notePersonaDraft}
              onChange={(val) => setNotePersonaDraft(val)}
              options={[
                {
                  value: "",
                  label: `跟随全局默认（${
                    theaterSnapshot?.personas?.find(
                      (p) => p.id === theaterSnapshot?.defaultPersonaId,
                    )?.name ?? "旅人"
                  }）`,
                },
                {
                  value: THEATER_PERSONA_CARD_NATIVE_ID,
                  label: "✦ 跟随卡内自带身份（不注入外部人设描述）",
                },
                ...(theaterSnapshot?.personas ?? []).map((p) => ({
                  value: p.id,
                  label: `${p.name}${
                    p.description.trim() ? ` · ${p.description.trim().slice(0, 18)}` : ""
                  }`,
                })),
              ]}
            />
            {notePersonaDraft === THEATER_PERSONA_CARD_NATIVE_ID && (
              <p className="text-[12px] leading-relaxed text-[#7A5B3A] bg-[#F4EAD8]/75 border border-[#C9B38C]/50 rounded-md px-3 py-2">
                已关闭外部人设描述注入，本篇完全遵循角色卡与世界书自带的主角身份
                {detectedCardNativeUser
                  ? `（已识别：${detectedCardNativeUser.source}${
                      detectedCardNativeUser.detectedName
                        ? ` · 主角「${detectedCardNativeUser.detectedName}」`
                        : ""
                    }）`
                  : ""}
                ；保存后该卡下次新开篇章将自动沿用此设定。
              </p>
            )}
            <div className="space-y-1.5 pt-0.5">
              <div className="flex items-center justify-between gap-2 text-[12px] text-[#6E5B45]">
                <span>
                  本篇称呼覆盖（替换{" "}
                  <code className="font-mono text-[12px]">{"{{user}}"}</code>，留空沿用上方人设名）
                </span>
                <span className="shrink-0 text-[12px] text-[#8E775E]">按卡记忆</span>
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
                className="grimoire-ledger-input !text-[13px]"
              />
            </div>
          </div>

          <div className="space-y-2.5">
            <div className="grimoire-section-rule justify-between">
              <div className="flex items-center gap-2">
                <span>II</span>
                <span>作者注释（Author&apos;s Note）</span>
              </div>
              <div className="flex items-center gap-1.5 font-normal text-[12px] text-[#6E5B45]">
                <span>@D</span>
                <input
                  type="number"
                  min={0}
                  max={24}
                  value={noteDepthDraft}
                  onChange={(e) =>
                    setNoteDepthDraft(Math.max(0, Math.min(24, Number(e.target.value) || 0)))
                  }
                  className="grimoire-ledger-input !w-12 !px-1.5 !py-0.5 text-center font-mono !text-[12px]"
                  title="插入深度：0=最新消息之后，4=倒数第4条消息前（推荐 2~4）"
                />
                <Select
                  tone="auto"
                  size="sm"
                  aria-label="作者注释消息角色"
                  value={noteRoleDraft}
                  onChange={(val) =>
                    setNoteRoleDraft(val as "system" | "user" | "assistant")
                  }
                  className="w-auto min-w-[96px]"
                  options={[
                    { value: "system", label: "System" },
                    { value: "user", label: "User" },
                    { value: "assistant", label: "Assistant" },
                  ]}
                />
              </div>
            </div>
            <textarea
              rows={4}
              value={noteAuthorDraft}
              onChange={(e) => setNoteAuthorDraft(e.target.value)}
              placeholder="例如：本幕保持黄昏细雨的细腻抒情笔调；强调角色克制中的暗流涌动，不要急于推进结局……"
              className="grimoire-ledger-area font-sans !px-3 !py-2 !text-[13px] !leading-[1.75] resize-y"
            />
            <div className="text-[12px] leading-relaxed text-[#8C7554]">
              自动插入倒数第 {noteDepthDraft} 条消息之前（推荐 @D2~@D4），用于稳住当前文风、节奏或短期伏笔，支持 CBS 宏。
            </div>
          </div>

          <div className="space-y-2.5">
            <div className="grimoire-section-rule justify-between">
              <div className="flex items-center gap-2">
                <span>III</span>
                <span>自由手记 / 补充前情</span>
              </div>
              <GrimoireButton
                variant="parchment"
                size="sm"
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
              className="grimoire-ledger-area font-sans !px-3 !py-2 !text-[13px] !leading-[1.75] resize-y"
            />
          </div>

          {(onUpdateSessionCast ||
            availableGuestCards ||
            guestCardIds ||
            speakerVoiceMap) && (
            <div className="space-y-3 border-t border-[#DECBA8] pt-3.5">
              <button
                type="button"
                aria-expanded={castSectionOpen}
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setCastSectionOpen((prev) => !prev);
                }}
                className="grimoire-section-rule w-full justify-between cursor-pointer text-left"
              >
                <div className="flex items-center gap-2">
                  <span>IV</span>
                  <span>{canUseTts ? "同场客串与声线分配" : "同场客串角色"}</span>
                </div>
                <div className="flex items-center gap-2 font-normal text-[12px] text-[#7D6A50]">
                  {(currentGuestIds.length > 0 ||
                    (canUseTts && voiceMapEntries.length > 0)) && (
                    <span className="tabular-nums text-[#7A2A34]">
                      {canUseTts
                        ? `客串 ${currentGuestIds.length}/3 · 声线 ${voiceMapEntries.length}`
                        : `客串 ${currentGuestIds.length}/3`}
                    </span>
                  )}
                  <span>{castSectionOpen ? "收起 ▴" : "展开 ▾"}</span>
                </div>
              </button>

              {castSectionOpen && (
                <div className="space-y-4 pt-1">
                  {/* Read-only Guest Cards (max 3) */}
                  <div className="space-y-2.5">
                    <div className="flex items-center justify-between gap-2 text-[12.5px]">
                      <span className="font-medium text-[#3E2F20]">
                        同场客串角色（最多 3 位）
                      </span>
                      <span className="font-mono text-[12px] text-[#8E6F42]">
                        {currentGuestIds.length}/3
                      </span>
                    </div>
                    <p className="text-[12px] leading-relaxed text-[#7A5B3A] bg-[#F4EAD8]/75 border border-[#C9B38C]/50 rounded-md px-3 py-2">
                      只读客串档案注入 @D2，不影响主卡状态栏/MVU
                    </p>

                    {selectableGuestCards.length === 0 ? (
                      <div className="rounded-md border border-dashed border-[#D6C19B] bg-[#FBF6EA]/70 px-3 py-3 text-[12.5px] leading-relaxed text-[#7F6B51]">
                        藏书架中暂无其他角色卡可供客串，导入更多角色卡后可在此勾选。
                      </div>
                    ) : (
                      <div className="max-h-44 overflow-y-auto divide-y divide-[#E2D0B0]/70 rounded-md border border-[#D8C29B]/80 bg-[#FBF6EA]/60">
                        {selectableGuestCards.map((card) => {
                          const checked = currentGuestIds.includes(card.id);
                          const disabledToggle =
                            !onUpdateSessionCast ||
                            savingCast ||
                            (!checked && currentGuestIds.length >= 3);
                          return (
                            <div
                              key={card.id}
                              className={`flex items-center justify-between gap-2 px-3 py-2 text-[13px] ${
                                disabledToggle && !checked ? "opacity-55" : ""
                              }`}
                            >
                              <div className="flex min-w-0 items-center gap-2.5">
                                <GrimoireCheckbox
                                  checked={checked}
                                  disabled={disabledToggle}
                                  onChange={() => void handleToggleGuestCard(card.id)}
                                  ariaLabel={`客串角色 ${card.name}`}
                                  className="shrink-0"
                                />
                                <button
                                  type="button"
                                  disabled={disabledToggle}
                                  onClick={() => void handleToggleGuestCard(card.id)}
                                  className="truncate text-left text-[#2F231D] cursor-pointer disabled:cursor-not-allowed"
                                  title={card.name}
                                >
                                  {card.name}
                                </button>
                              </div>
                              {card.voiceBinding?.model && (
                                <span
                                  className="grimoire-stamp shrink-0 !py-0.5 !px-2 !text-[12px]"
                                  title={`角色卡自带声线：${card.voiceBinding.model}`}
                                >
                                  声线
                                </span>
                              )}
                            </div>
                          );
                        })}
                      </div>
                    )}
                  </div>

                  {/* Speaker -> Voice Map (hidden when TTS is unavailable) */}
                  {canUseTts && (
                  <div className="space-y-2.5 border-t border-[#E2D0B0]/85 pt-3">
                    <div className="flex items-center justify-between gap-2 text-[12.5px]">
                      <span className="font-medium text-[#3E2F20]">角色声线分配表</span>
                      <span className="text-[12px] text-[#8A7455]">
                        多角色配音开启时按说话人匹配
                      </span>
                    </div>

                    {voiceMapEntries.length === 0 ? (
                      <div className="rounded-md border border-dashed border-[#D6C19B] bg-[#FBF6EA]/70 px-3 py-2.5 text-[12.5px] leading-relaxed text-[#7F6B51]">
                        尚未指定角色声线。可为玩家名设为「静音跳过 (mute)」，或为常驻 NPC 固定 Kokoro 声线。
                      </div>
                    ) : (
                      <div className="divide-y divide-[#E2D0B0]/70 rounded-md border border-[#D8C29B]/80 bg-[#FBF6EA]/60">
                        {voiceMapEntries.map(([speaker, voice]) => {
                          const isEditing = editingSpeakerKey === speaker;
                          return (
                            <div
                              key={speaker}
                              className="flex flex-wrap items-center gap-2 px-3 py-2 text-[12.5px]"
                            >
                              {isEditing ? (
                                <>
                                  <input
                                    type="text"
                                    autoFocus
                                    value={editingSpeakerNameDraft}
                                    onChange={(e) => setEditingSpeakerNameDraft(e.target.value)}
                                    onKeyDown={(e) => {
                                      if (e.key === "Enter") {
                                        e.preventDefault();
                                        void handleSaveSpeakerEdit(speaker);
                                      } else if (e.key === "Escape") {
                                        e.preventDefault();
                                        e.stopPropagation();
                                        setEditingSpeakerKey(null);
                                      }
                                    }}
                                    className="grimoire-ledger-input min-w-0 flex-1 !py-1 !text-[12.5px]"
                                    placeholder="说话人姓名"
                                  />
                                  <Select
                                    tone="auto"
                                    size="sm"
                                    aria-label="编辑说话人声线"
                                    value={editingSpeakerVoiceDraft}
                                    onChange={(val) => setEditingSpeakerVoiceDraft(val)}
                                    className="w-auto min-w-[132px] max-w-[170px] shrink-0"
                                    {...buildVoiceSelectProps(editingSpeakerVoiceDraft)}
                                  />
                                  <GrimoireButton
                                    variant="seal"
                                    size="xs"
                                    disabled={savingCast || !editingSpeakerNameDraft.trim()}
                                    onClick={() => void handleSaveSpeakerEdit(speaker)}
                                  >
                                    保存
                                  </GrimoireButton>
                                  <button
                                    type="button"
                                    onClick={() => setEditingSpeakerKey(null)}
                                    className="rounded-full border border-[#D4C09B]/80 px-2.5 py-0.5 text-[12px] text-[#7D6A50] hover:text-[#2F231D] cursor-pointer"
                                  >
                                    取消
                                  </button>
                                </>
                              ) : (
                                <>
                                  <span
                                    className="min-w-0 flex-1 truncate font-medium text-[#2F231D]"
                                    title={speaker}
                                  >
                                    {speaker}
                                  </span>
                                  <Select
                                    tone="auto"
                                    size="sm"
                                    value={voice}
                                    disabled={!onUpdateSessionCast || savingCast}
                                    onChange={(val) =>
                                      void handleChangeSpeakerVoice(speaker, val)
                                    }
                                    aria-label={`${speaker} 的声线`}
                                    className="w-auto min-w-[132px] max-w-[170px] shrink-0"
                                    {...buildVoiceSelectProps(voice)}
                                  />
                                  {onUpdateSessionCast && (
                                    <>
                                      <button
                                        type="button"
                                        disabled={savingCast}
                                        onClick={() => {
                                          theaterFoley.playClick("soft");
                                          setEditingSpeakerKey(speaker);
                                          setEditingSpeakerNameDraft(speaker);
                                          setEditingSpeakerVoiceDraft(voice);
                                        }}
                                        className="shrink-0 rounded-full border border-[#D4C09B]/80 bg-[#FBF6EA] px-2.5 py-0.5 text-[12px] font-medium text-[#5C4934] transition-colors hover:border-[#B08A4E] hover:text-[#2F231D] cursor-pointer disabled:opacity-45"
                                        title="编辑说话人名称与声线"
                                      >
                                        编辑
                                      </button>
                                      <button
                                        type="button"
                                        disabled={savingCast}
                                        onClick={() => void handleRemoveSpeakerVoice(speaker)}
                                        className="inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-full border border-[#9E3B49]/30 bg-[#9E3B49]/[0.05] text-[12px] text-[#9E3B49] transition-colors hover:bg-[#9E3B49]/14 cursor-pointer disabled:opacity-45"
                                        title="移除此声线分配"
                                        aria-label={`移除 ${speaker} 的声线分配`}
                                      >
                                        ×
                                      </button>
                                    </>
                                  )}
                                </>
                              )}
                            </div>
                          );
                        })}
                      </div>
                    )}

                    {onUpdateSessionCast && (
                      <div className="flex flex-wrap items-center gap-2 pt-0.5">
                        <input
                          type="text"
                          value={newSpeakerName}
                          disabled={savingCast}
                          onChange={(e) => setNewSpeakerName(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter") {
                              e.preventDefault();
                              void handleAddSpeakerVoice();
                            }
                          }}
                          placeholder="说话人名（如：店老板 / 旅人）"
                          className="grimoire-ledger-input min-w-[130px] flex-1 !py-1.5 !text-[12.5px]"
                        />
                        <Select
                          tone="auto"
                          size="sm"
                          value={newSpeakerVoice}
                          disabled={savingCast}
                          onChange={(val) => setNewSpeakerVoice(val)}
                          aria-label="选择声线预设"
                          className="w-auto min-w-[132px] max-w-[165px] shrink-0"
                          {...buildVoiceSelectProps(newSpeakerVoice)}
                        />
                        <GrimoireButton
                          variant="parchment"
                          size="sm"
                          disabled={savingCast || !newSpeakerName.trim()}
                          onClick={() => void handleAddSpeakerVoice()}
                        >
                          + 添加
                        </GrimoireButton>
                      </div>
                    )}
                  </div>
                  )}
                </div>
              )}
            </div>
          )}
        </div>
      )}

      {notesTab !== "tables" && (
        <div className="flex items-center justify-between gap-2 border-t border-[#D8C29B] bg-[#F4E9D6]/85 px-4 py-3">
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              onOpenCodexSection("inspector");
            }}
            className="theater-marginalia-btn !text-[12.5px] !text-[#38487E]"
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
    </div>
  );
};
