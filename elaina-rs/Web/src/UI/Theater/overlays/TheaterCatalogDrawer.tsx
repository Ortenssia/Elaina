import React from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { elainaLineartFace } from "../../../assets/grimoireAssets";
import {
  theaterApi,
  type TheaterCharacterCard,
  type TheaterSession,
  type TheaterSessionSummary,
  type TheaterStateSnapshot,
} from "../../../Service/theaterApi";
import { GrimoireButton } from "../../Grimoire/GrimoireControls";
import { theaterFoley } from "../theaterFoley";
import { analyzeCardCompatibility } from "../cardCompatibility";

export interface TheaterBookcaseEntry {
  card: TheaterCharacterCard;
  sessions: TheaterSessionSummary[];
  isCurrentCard: boolean;
}

export interface TheaterCatalogDrawerProps {
  cards: TheaterCharacterCard[];
  sessions: TheaterSessionSummary[];
  activeSession: TheaterSession | null;
  activeCard: TheaterCharacterCard | null;
  theaterSnapshot: TheaterStateSnapshot | null;
  fileInputRef: React.RefObject<HTMLInputElement | null>;
  drawerSearch: string;
  setDrawerSearch: (v: string) => void;
  bookcaseData: {
    entries: TheaterBookcaseEntry[];
    orphanedSessions: TheaterSessionSummary[];
  };
  expandedCardIds: Record<string, boolean>;
  setExpandedCardIds: React.Dispatch<React.SetStateAction<Record<string, boolean>>>;
  greetingSelections: Record<string, number>;
  setGreetingSelections: React.Dispatch<React.SetStateAction<Record<string, number>>>;
  editingVoiceCardId: string | null;
  setEditingVoiceCardId: (id: string | null) => void;
  voiceDraftMode: "default" | "gpt-sovits-v5turbo";
  setVoiceDraftMode: (m: "default" | "gpt-sovits-v5turbo") => void;
  voiceDraftModel: string;
  setVoiceDraftModel: (v: string) => void;
  voiceDraftLang: string;
  setVoiceDraftLang: (v: string) => void;
  voiceDraftRefAudio: string;
  setVoiceDraftRefAudio: (v: string) => void;
  confirmDeleteSessionId: string | null;
  setConfirmDeleteSessionId: (id: string | null) => void;
  renamingSessionId: string | null;
  setRenamingSessionId: (id: string | null) => void;
  renameSessionDraft: string;
  setRenameSessionDraft: (v: string) => void;
  confirmDeleteCardId: string | null;
  setConfirmDeleteCardId: (id: string | null) => void;
  resolveCardThumbPath: (card: TheaterCharacterCard) => string | null;
  formatRelativeTimeShort: (iso?: string | null) => string;
  onClose: () => void;
  onImportFiles: (files: FileList | null) => Promise<void>;
  onToggleMemoryScope: () => void;
  onToggleFlowback: () => void;
  onSessionUpdated: (session: TheaterSession) => void;
  onRefreshCatalog: () => Promise<void>;
  onSelectSession: (sessionId: string) => Promise<void>;
  onCreateSessionForCard: (cardId: string, greetingIndexOverride?: number) => Promise<void>;
  onEnsureFullCard?: (cardId: string) => Promise<TheaterCharacterCard | null>;
  onOpenOpeningPicker: (card: TheaterCharacterCard) => void;
  onRenameSession: (sessionId: string) => Promise<void>;
  onDeleteSession: (sessionId: string) => Promise<void>;
  onDeleteCard: (cardId: string) => Promise<void>;
  onSaveCardVoice: (cardId: string) => Promise<void>;
  onShowNotice: (msg: string) => void;
}

export const TheaterCatalogDrawer: React.FC<TheaterCatalogDrawerProps> = ({
  cards,
  sessions,
  activeSession,
  activeCard,
  theaterSnapshot,
  fileInputRef,
  drawerSearch,
  setDrawerSearch,
  bookcaseData,
  expandedCardIds,
  setExpandedCardIds,
  greetingSelections,
  setGreetingSelections: _setGreetingSelections,
  editingVoiceCardId,
  setEditingVoiceCardId,
  voiceDraftMode,
  setVoiceDraftMode,
  voiceDraftModel,
  setVoiceDraftModel,
  voiceDraftLang,
  setVoiceDraftLang,
  voiceDraftRefAudio,
  setVoiceDraftRefAudio,
  confirmDeleteSessionId,
  setConfirmDeleteSessionId,
  renamingSessionId,
  setRenamingSessionId,
  renameSessionDraft,
  setRenameSessionDraft,
  confirmDeleteCardId,
  setConfirmDeleteCardId,
  resolveCardThumbPath,
  formatRelativeTimeShort,
  onClose,
  onImportFiles,
  onToggleMemoryScope,
  onToggleFlowback,
  onSessionUpdated,
  onRefreshCatalog,
  onSelectSession,
  onCreateSessionForCard,
  onEnsureFullCard,
  onOpenOpeningPicker,
  onRenameSession,
  onDeleteSession,
  onDeleteCard,
  onSaveCardVoice,
  onShowNotice,
}) => {
  return (
    <aside className="parchment-page theater-subpanel absolute top-[52px] bottom-0 left-0 z-40 w-[396px] max-w-[92vw] border-r border-t border-[#C5A265]/65 p-4 flex flex-col gap-3 shadow-[14px_0_40px_rgba(68,50,30,0.22)] text-[#2F231D]">
      {/* Drawer Header */}
      <div className="flex items-center justify-between gap-2 border-b border-[#C5A265]/35 pb-2">
        <div className="min-w-0">
          <h2
            style={{ fontFamily: "var(--font-display)" }}
            className="text-[15px] font-semibold text-[#2F231D] truncate"
          >
            冒险谭 · 角色与卷宗
          </h2>
          <div className="text-[10px] text-[#8E6F42]">
            {cards.length} 位人物 · {sessions.length} 篇存档（自动记忆阅读进度）
          </div>
        </div>
        <button
          type="button"
          onClick={() => {
            theaterFoley.playDrawerRustle();
            onClose();
          }}
          className="shrink-0 text-[#6F6256] hover:text-[#2F231D] text-xs font-medium cursor-pointer"
        >
          收起 ✕
        </button>
      </div>

      {/* Prominent Full-Width Filigree Card Import Button */}
      <div>
        <input
          ref={fileInputRef}
          type="file"
          accept=".png,.jpg,.jpeg,.webp,.json,.charx"
          className="hidden"
          onChange={(e) => void onImportFiles(e.target.files)}
        />
        <GrimoireButton
          variant="seal"
          size="md"
          onClick={() => {
            theaterFoley.playClick("soft");
            fileInputRef.current?.click();
          }}
          title="导入酒馆角色卡 (PNG / CHARX / JPEG / WebP / JSON)"
          className="w-full py-2"
        >
          <span>✦</span>
          <span>导入酒馆角色卡（PNG / CHARX / JSON）</span>
        </GrimoireButton>
      </div>

      {/* Focused Active Session Strip */}
      {activeSession && (
        <div className="border-b border-[#D8C39C] pb-2.5 flex flex-col gap-2 text-[11px]">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5 min-w-0">
              <button
                type="button"
                onClick={onToggleMemoryScope}
                className={`grimoire-stamp shrink-0 cursor-pointer ${
                  activeSession.memoryScope === "companion_shared" ? "" : "indigo"
                }`}
                title="记忆防火墙：外部角色卡独立存档、不污染主桌宠长期记忆"
              >
                {activeSession.memoryScope === "companion_shared" ? "共享记忆" : "记忆隔离"}
              </button>
              {activeSession.memoryScope === "companion_shared" && (
                <button
                  type="button"
                  onClick={onToggleFlowback}
                  className={`grimoire-stamp shrink-0 cursor-pointer ${
                    activeSession.flowbackOptIn ? "" : "brass"
                  }`}
                  title="是否允许本篇章剧情回流到主伴侣长期记忆"
                >
                  {activeSession.flowbackOptIn ? "回流开" : "回流关"}
                </button>
              )}
            </div>
            {(theaterSnapshot?.presets?.length ?? 0) > 0 && (() => {
              const currentPid =
                activeSession.presetId ?? theaterSnapshot?.activePresetId ?? "";
              const isGlobalDefault =
                Boolean(currentPid) && currentPid === theaterSnapshot?.activePresetId;
              return (
                <div className="flex items-center gap-1 min-w-0">
                  <select
                    value={currentPid}
                    onChange={async (e) => {
                      const pid = e.target.value;
                      try {
                        const updated = await theaterApi.updateSettings(activeSession.id, {
                          presetId: pid,
                        });
                        onSessionUpdated(updated);
                        await onRefreshCatalog();
                        onShowNotice("已切换本场叙事预设");
                      } catch (err) {
                        onShowNotice(`切换预设失败：${String(err)}`);
                      }
                    }}
                    className="grimoire-ledger-input !w-auto max-w-[168px] !py-0.5 !text-[11px]"
                    title="切换本场使用的叙事预设"
                  >
                    {(theaterSnapshot?.presets ?? []).map((p) => (
                      <option key={p.id} value={p.id}>
                        预设：{p.name}
                      </option>
                    ))}
                  </select>
                  <button
                    type="button"
                    disabled={!currentPid || isGlobalDefault}
                    onClick={async () => {
                      if (!currentPid || isGlobalDefault) return;
                      try {
                        await theaterApi.setActivePreset(currentPid);
                        await onRefreshCatalog();
                        onShowNotice("已将该预设设为全局默认（后续新开篇章自动沿用）");
                      } catch (err) {
                        onShowNotice(`设为默认预设失败：${String(err)}`);
                      }
                    }}
                    className={`shrink-0 rounded-[4px] border px-1.5 py-0.5 text-[10px] transition-colors ${
                      isGlobalDefault
                        ? "border-[#C5A265]/45 bg-[#EFE4CE]/70 text-[#8A714C] cursor-default"
                        : "border-[#9C3845]/50 bg-[#FBF4E7] text-[#7A2A34] hover:bg-[#F3E2D4] cursor-pointer"
                    }`}
                    title={
                      isGlobalDefault
                        ? "当前预设已是全局默认，新开篇章会自动使用"
                        : "设为全局默认预设，后续所有新开角色卡篇章都会自动使用此预设"
                    }
                  >
                    {isGlobalDefault ? "全局默认" : "设为默认"}
                  </button>
                </div>
              );
            })()}
          </div>

          {(theaterSnapshot?.worldbooks?.length ?? 0) > 0 && (
            <div className="flex flex-wrap gap-1">
              {(theaterSnapshot?.worldbooks ?? []).map((wb) => {
                const normWbName = wb.name
                  .trim()
                  .replace(/\.json$/i, "")
                  .trim()
                  .toLowerCase();
                const isCardLinked = Boolean(
                  normWbName &&
                    (activeCard?.linkedWorldbooks ?? []).some(
                      (link) =>
                        link
                          .trim()
                          .replace(/\.json$/i, "")
                          .trim()
                          .toLowerCase() === normWbName,
                    ),
                );
                const isManuallyMounted = (activeSession.worldbookIds ?? []).includes(wb.id);
                const lockedAuto = wb.enabledGlobally || isCardLinked;
                const mounted = lockedAuto || isManuallyMounted;
                return (
                  <button
                    key={wb.id}
                    type="button"
                    disabled={lockedAuto}
                    onClick={async () => {
                      const set = new Set(activeSession.worldbookIds ?? []);
                      if (set.has(wb.id)) set.delete(wb.id);
                      else set.add(wb.id);
                      try {
                        const updated = await theaterApi.updateSettings(activeSession.id, {
                          worldbookIds: Array.from(set),
                        });
                        onSessionUpdated(updated);
                        await onRefreshCatalog();
                      } catch (err) {
                        onShowNotice(`挂载世界书失败：${String(err)}`);
                      }
                    }}
                    title={
                      wb.enabledGlobally
                        ? "全局启用世界书（所有角色卡自动引用）"
                        : isCardLinked
                          ? "角色卡声明绑定的专用世界书（自动引用）"
                          : isManuallyMounted
                            ? "已挂载并按角色卡记住（同卡新开篇章自动沿用，点击取消）"
                            : "点击挂载到当前角色卡（自动按卡记忆）"
                    }
                    className={`grimoire-stamp ${
                      lockedAuto ? "cursor-default" : "cursor-pointer"
                    } ${mounted ? "" : "brass opacity-75"}`}
                  >
                    {wb.enabledGlobally
                      ? "★ "
                      : isCardLinked
                        ? "🔗 "
                        : isManuallyMounted
                          ? "✓ "
                          : "+ "}
                    {wb.name}
                  </button>
                );
              })}
            </div>
          )}
        </div>
      )}

      {/* Unified Search Input */}
      <input
        type="search"
        value={drawerSearch}
        onChange={(e) => setDrawerSearch(e.target.value)}
        placeholder="检索角色名或篇章标题……"
        className="grimoire-ledger-input !text-[11.5px]"
      />

      {/* Unified Character-Card Bookcase */}
      <div className="flex-1 min-h-0 overflow-y-auto flex flex-col gap-2 pr-1">
        {bookcaseData.entries.map(({ card, sessions: cardSessions, isCurrentCard }) => {
          const expanded = Boolean(expandedCardIds[card.id] || drawerSearch.trim());
          const compat = analyzeCardCompatibility(card);
          const classifiedOpenings = compat.openings;
          const greetingCount = 1 + (card.alternateGreetingCount ?? card.alternateGreetings?.length ?? 0);
          const lorebookCount = card.lorebookCount ?? card.lorebook.length;
          const recommendedGreetingIdx = compat.recommendedGreetingIndex;
          const selectedGreetingIdx = greetingSelections[card.id] ?? recommendedGreetingIdx;
          const selectedOpening =
            classifiedOpenings.find((o) => o.index === selectedGreetingIdx) ??
            classifiedOpenings[0] ??
            null;
          const isEditingVoice = editingVoiceCardId === card.id;
          const thumbPath = resolveCardThumbPath(card);
          const thumbSrc = thumbPath ? convertFileSrc(thumbPath) : null;
          const latestCardSession = cardSessions[0] ?? null;

          return (
            <div
              key={card.id}
              className={`grimoire-folio-pane transition-colors ${
                isCurrentCard
                  ? "!border-[#8E3535]/60 shadow-[inset_3px_0_0_#8E3535]"
                  : "hover:!border-[#B08A4E]/75"
              }`}
            >
              <div className="flex items-center gap-2.5 px-2.5 py-2">
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    const willExpand = !expanded;
                    setExpandedCardIds((prev) => ({ ...prev, [card.id]: willExpand }));
                    if (willExpand && card.isSummary) {
                      void onEnsureFullCard?.(card.id);
                    }
                  }}
                  className="flex min-w-0 flex-1 items-center gap-2.5 text-left cursor-pointer"
                >
                  <div className="h-9 w-9 shrink-0 overflow-hidden rounded-[2px] border border-[#C5A265]/65 bg-[#F3EBD8] flex items-center justify-center">
                    {thumbSrc ? (
                      <img src={thumbSrc} alt={card.name} className="h-full w-full object-cover" />
                    ) : (
                      <img
                        src={elainaLineartFace}
                        alt={card.name}
                        className="h-full w-full object-cover opacity-85"
                        style={{ mixBlendMode: "multiply" }}
                      />
                    )}
                  </div>
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5">
                      <span
                        style={{ fontFamily: "var(--font-display)" }}
                        className="truncate text-[12.5px] font-semibold text-[#2F231D]"
                      >
                        {card.name}
                      </span>
                      <span className="shrink-0 text-[10px] text-[#8E6F42]">
                        {expanded ? "▴" : "▾"}
                      </span>
                    </div>
                    <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[10px] text-[#6E5C4B]">
                      <span>{card.memoryScope === "companion_shared" ? "主伴侣" : "酒馆卡"}</span>
                      {compat.tier !== "native" && (
                        <span
                          title={compat.summary}
                          className={`rounded border px-1 py-[0.5px] text-[9px] font-medium ${
                            compat.tier === "frontend_ready"
                              ? "border-[#38487E]/40 bg-[#EAEFF9] text-[#2B3D70]"
                              : compat.tier === "host_script_limited"
                                ? "border-[#B05B3E]/45 bg-[#F9EAE4] text-[#8E3522]"
                                : "border-[#B8A586]/50 bg-[#F2EADA] text-[#78654C]"
                          }`}
                        >
                          {compat.badgeLabel}
                        </span>
                      )}
                      <span>·</span>
                      <span>世界书 {lorebookCount}</span>
                      <span>·</span>
                      <span className="font-medium text-[#7A5926]">{cardSessions.length} 卷</span>
                    </div>
                  </div>
                </button>

                {isCurrentCard ? (
                  <span className="grimoire-stamp shrink-0">阅读中</span>
                ) : latestCardSession ? (
                  <GrimoireButton
                    variant="parchment"
                    size="xs"
                    onClick={() => void onSelectSession(latestCardSession.id)}
                    className="shrink-0"
                    title={`继续阅读「${latestCardSession.title}」`}
                  >
                    继续
                  </GrimoireButton>
                ) : (
                  <GrimoireButton
                    variant="seal"
                    size="xs"
                    onClick={() => void onCreateSessionForCard(card.id)}
                    className="shrink-0"
                  >
                    开始
                  </GrimoireButton>
                )}
              </div>

              {expanded && (
                <div className="border-t border-[#D8C39C]/75 bg-[#FAF4E7]/85 px-2.5 py-2 space-y-2">
                  {cardSessions.length > 0 ? (
                    <div className="divide-y divide-[#E4D5B8]/65">
                      {cardSessions.map((s) => {
                        const isCurrentSess = activeSession?.id === s.id;
                        const isConfirmingDel = confirmDeleteSessionId === s.id;
                        const isRenaming = renamingSessionId === s.id;
                        return (
                          <div
                            key={s.id}
                            className={`group/sess flex items-center gap-1.5 px-2 py-1.5 transition-colors ${
                              isCurrentSess
                                ? "bg-[#F3E5D8]/75 shadow-[inset_2px_0_0_#8E3535]"
                                : "hover:bg-[#F3E9D6]/65"
                            }`}
                          >
                            {isRenaming ? (
                              <div className="flex min-w-0 flex-1 items-center gap-1">
                                <input
                                  type="text"
                                  autoFocus
                                  value={renameSessionDraft}
                                  onChange={(e) => setRenameSessionDraft(e.target.value)}
                                  onKeyDown={(e) => {
                                    if (e.key === "Enter") void onRenameSession(s.id);
                                    else if (e.key === "Escape") setRenamingSessionId(null);
                                  }}
                                  className="min-w-0 flex-1 rounded border border-[#38487E]/55 bg-[#FFFDF8] px-1.5 py-0.5 text-[11px] text-[#2F231D] focus:outline-none"
                                />
                                <button
                                  type="button"
                                  onClick={() => void onRenameSession(s.id)}
                                  className="shrink-0 rounded bg-[#38487E] px-1.5 py-0.5 text-[10px] text-[#FFF8EC] cursor-pointer"
                                >
                                  存
                                </button>
                                <button
                                  type="button"
                                  onClick={() => setRenamingSessionId(null)}
                                  className="shrink-0 rounded border border-[#D4C2A2] px-1 py-0.5 text-[10px] text-[#6B5A48] cursor-pointer"
                                >
                                  ✕
                                </button>
                              </div>
                            ) : (
                              <>
                                <button
                                  type="button"
                                  onClick={() => void onSelectSession(s.id)}
                                  className="min-w-0 flex-1 text-left cursor-pointer"
                                >
                                  <div className="flex items-center gap-1.5 min-w-0">
                                    <span className="truncate text-[11.5px] font-medium text-[#2F231D]">
                                      {s.title}
                                    </span>
                                    {typeof s.greetingIndex === "number" && (
                                      <span className="shrink-0 rounded border border-[#C5A265]/55 bg-[#F4E9D6] px-1 py-[0.5px] text-[9.5px] font-medium text-[#7A4F24]">
                                        开场白 {s.greetingIndex + 1}
                                      </span>
                                    )}
                                  </div>
                                  <div className="mt-0.5 text-[10px] text-[#7D6C5C]">
                                    共 {s.turnCount} 幕
                                    {s.updatedAt ? ` · ${formatRelativeTimeShort(s.updatedAt)}` : ""}
                                  </div>
                                  {s.openingPreview && (
                                    <div className="mt-0.5 truncate font-serif text-[10px] text-[#8E7B64]">
                                      {s.openingPreview}
                                    </div>
                                  )}
                                </button>

                                {isConfirmingDel ? (
                                  <div
                                    className="flex shrink-0 items-center gap-1"
                                    onClick={(e) => e.stopPropagation()}
                                  >
                                    <button
                                      type="button"
                                      onClick={(e) => {
                                        e.stopPropagation();
                                        void onDeleteSession(s.id);
                                      }}
                                      className="rounded bg-[#8E2D2D] px-1.5 py-0.5 text-[10px] font-medium text-[#FFF8EC] hover:bg-[#742222] cursor-pointer"
                                    >
                                      确认删
                                    </button>
                                    <button
                                      type="button"
                                      onClick={(e) => {
                                        e.stopPropagation();
                                        setConfirmDeleteSessionId(null);
                                      }}
                                      className="rounded border border-[#D4C2A2] bg-[#FAF5EA] px-1 py-0.5 text-[10px] text-[#6B5A48] cursor-pointer"
                                    >
                                      取消
                                    </button>
                                  </div>
                                ) : (
                                  <div
                                    className="flex shrink-0 items-center gap-0.5 opacity-45 group-hover/sess:opacity-100 transition-opacity"
                                    onClick={(e) => e.stopPropagation()}
                                  >
                                    <button
                                      type="button"
                                      onClick={(e) => {
                                        e.stopPropagation();
                                        theaterFoley.playClick("soft");
                                        setConfirmDeleteSessionId(null);
                                        setRenamingSessionId(s.id);
                                        setRenameSessionDraft(s.title);
                                      }}
                                      title="重命名此篇章"
                                      className="rounded px-1 py-0.5 text-[10.5px] text-[#6E5A44] hover:bg-[#EDE2CC] hover:text-[#2F231D] cursor-pointer"
                                    >
                                      ✎
                                    </button>
                                    <button
                                      type="button"
                                      onClick={(e) => {
                                        e.stopPropagation();
                                        theaterFoley.playClick("soft");
                                        setRenamingSessionId(null);
                                        setConfirmDeleteSessionId(s.id);
                                      }}
                                      title="删除此篇章存档"
                                      className="rounded px-1.5 py-0.5 text-[10px] text-[#8E6F42] hover:bg-[#FBEDE9] hover:text-[#8E2D2D] cursor-pointer"
                                    >
                                      删除
                                    </button>
                                  </div>
                                )}
                              </>
                            )}
                          </div>
                        );
                      })}
                    </div>
                  ) : (
                    <div className="px-1 text-[10.5px] text-[#8B7A68]">
                      尚无存档，点击下方「+ 新开一篇」开启新旅程。
                    </div>
                  )}

                  {compat.warnings.length > 0 && (
                    <div className="rounded-[6px] border border-[#C67B5C]/45 bg-[#FBF0EA] px-2 py-1 text-[10px] leading-snug text-[#7E3422]">
                      ▲ {compat.warnings[0]}
                    </div>
                  )}

                  {selectedOpening && (greetingCount > 1 || selectedOpening.kind !== "narrative") && (
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        onOpenOpeningPicker(card);
                      }}
                      title="点击预览全部开场白正文并挑选（自动区分正文开局、交互入口与仅占位符）"
                      className="w-full rounded-[7px] border border-[#D9C49D]/80 bg-[#FBF6EA]/90 px-2 py-1.5 text-left transition-colors hover:border-[#9E3B49]/55 hover:bg-[#FFFDF7] cursor-pointer"
                    >
                      <div className="flex items-center justify-between gap-1.5">
                        <div className="flex min-w-0 items-center gap-1.5">
                          <span
                            className={`shrink-0 rounded border px-1 py-[0.5px] text-[9.5px] font-medium ${
                              selectedOpening.kind === "narrative"
                                ? "border-[#4B6B4F]/45 bg-[#EAF2E8] text-[#2F5234]"
                                : selectedOpening.kind === "interactive_launcher"
                                  ? "border-[#38487E]/45 bg-[#E8EEF8] text-[#293A6E]"
                                  : "border-[#A9563B]/50 bg-[#F9EAE4] text-[#8E3522]"
                            }`}
                          >
                            {selectedOpening.badgeLabel}
                          </span>
                          <span className="truncate text-[10.5px] font-medium text-[#3A2B1D]">
                            #{selectedOpening.ordinal} {selectedOpening.title}
                          </span>
                        </div>
                        <span className="shrink-0 text-[10px] font-medium text-[#7A2A34]">
                          {greetingCount > 1 ? `预览/挑选 (${greetingCount}) ▸` : "查看 ▸"}
                        </span>
                      </div>
                      <div className="mt-0.5 line-clamp-1 font-serif text-[10px] text-[#7A664E]">
                        {selectedOpening.previewSnippet}
                      </div>
                    </button>
                  )}

                  <div className="flex flex-wrap items-center justify-between gap-1.5 border-t border-[#E6D7BC] pt-1.5 text-[10.5px]">
                    <div className="flex items-center gap-1.5">
                      <button
                        type="button"
                        onClick={() => void onCreateSessionForCard(card.id)}
                        className="rounded-md bg-[#9E3B49] hover:bg-[#862E3B] px-2 py-0.5 text-[10.5px] font-medium text-[#FAF7F2] cursor-pointer"
                      >
                        + 新开一篇
                      </button>
                      {greetingCount > 1 && (
                        <button
                          type="button"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            onOpenOpeningPicker(card);
                          }}
                          title="打开双栏开场白预览器挑选新开篇章的开场白"
                          className="rounded-md border border-[#C5A265]/45 bg-[#F4ECE0] px-1.5 py-0.5 text-[10px] text-[#5C4936] hover:border-[#38487E]/50 hover:text-[#38487E] cursor-pointer"
                        >
                          挑选开场白 {selectedGreetingIdx + 1}/{greetingCount} ▾
                        </button>
                      )}
                    </div>

                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          if (isEditingVoice) {
                            setEditingVoiceCardId(null);
                          } else {
                            setEditingVoiceCardId(card.id);
                            setVoiceDraftMode(
                              card.voiceBinding?.provider === "gpt-sovits-v5turbo"
                                ? "gpt-sovits-v5turbo"
                                : "default",
                            );
                            setVoiceDraftModel(card.voiceBinding?.model ?? "");
                            setVoiceDraftLang(card.voiceBinding?.language ?? "ja");
                            setVoiceDraftRefAudio(card.voiceBinding?.refAudioPath ?? "");
                          }
                        }}
                        className={`rounded-md border px-1.5 py-0.5 text-[10px] cursor-pointer ${
                          isEditingVoice
                            ? "border-[#38487E]/55 bg-[#E6ECF8] text-[#2D4178]"
                            : "border-[#C5A265]/40 bg-[#F4ECE0] text-[#5C4B3B] hover:border-[#A88652]"
                        }`}
                      >
                        声线
                      </button>
                      {card.id !== "companion.elaina" &&
                        (confirmDeleteCardId === card.id ? (
                          <button
                            type="button"
                            onClick={() => void onDeleteCard(card.id)}
                            className="rounded-md bg-[#8E2D2D] px-1.5 py-0.5 text-[10px] font-medium text-[#FFF8EC] cursor-pointer"
                          >
                            确认移卡
                          </button>
                        ) : (
                          <button
                            type="button"
                            onClick={() => {
                              theaterFoley.playClick("soft");
                              setConfirmDeleteCardId(card.id);
                            }}
                            className="rounded-md border border-transparent px-1.5 py-0.5 text-[10px] text-[#8E6F42] hover:border-[#D49D96] hover:bg-[#FBEDE9] hover:text-[#8E2D2D] cursor-pointer"
                          >
                            移卡
                          </button>
                        ))}
                    </div>
                  </div>

                  {isEditingVoice && (
                    <div className="flex flex-col gap-1.5 pt-2 border-t border-[#C5A265]/30 text-[11px]">
                      <div className="flex items-center gap-1.5">
                        <select
                          value={voiceDraftMode}
                          onChange={(e) =>
                            setVoiceDraftMode(e.target.value as "default" | "gpt-sovits-v5turbo")
                          }
                          className="flex-1 px-2 py-1 rounded-lg bg-[#FAF5E9] border border-[#C5A265]/50 text-[#2F231D]"
                        >
                          <option value="default">跟随当前伴侣主声擎</option>
                          <option value="gpt-sovits-v5turbo">GPT-SoVITS V5Turbo 专属音色</option>
                        </select>
                        <select
                          value={voiceDraftLang}
                          onChange={(e) => setVoiceDraftLang(e.target.value)}
                          className="px-2 py-1 rounded-lg bg-[#FAF5E9] border border-[#C5A265]/50 text-[#2F231D]"
                        >
                          <option value="ja">日语</option>
                          <option value="zh">中文</option>
                          <option value="en">英文</option>
                        </select>
                      </div>
                      {voiceDraftMode === "gpt-sovits-v5turbo" && (
                        <input
                          type="text"
                          value={voiceDraftModel}
                          onChange={(e) => setVoiceDraftModel(e.target.value)}
                          placeholder="模型权重名（如 Fran / Saya）"
                          className="px-2.5 py-1 rounded-lg bg-[#FAF5E9] border border-[#C5A265]/50 text-[#2F231D] placeholder:text-[#8E7D6E]"
                        />
                      )}
                      <input
                        type="text"
                        value={voiceDraftRefAudio}
                        onChange={(e) => setVoiceDraftRefAudio(e.target.value)}
                        placeholder="参考音频路径（Data/Theater/Voices/xxx.wav）"
                        className="px-2.5 py-1 rounded-lg bg-[#FAF5E9] border border-[#C5A265]/50 text-[#2F231D] placeholder:text-[#8E7D6E]"
                      />
                      <div className="flex justify-end gap-1.5 mt-0.5">
                        <button
                          type="button"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            setEditingVoiceCardId(null);
                          }}
                          className="px-2.5 py-1 rounded-lg bg-[#EFE7D6] text-[#5D4F44] cursor-pointer"
                        >
                          取消
                        </button>
                        <button
                          type="button"
                          onClick={() => void onSaveCardVoice(card.id)}
                          className="px-2.5 py-1 rounded-lg bg-[#38487E] text-[#FBF7EE] font-medium cursor-pointer"
                        >
                          保存声线
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              )}
            </div>
          );
        })}

        {bookcaseData.entries.length === 0 && bookcaseData.orphanedSessions.length === 0 && (
          <div className="py-8 text-center text-xs text-[#8E7B68]">
            没有匹配「{drawerSearch}」的角色或篇章
          </div>
        )}

        {bookcaseData.orphanedSessions.length > 0 && (
          <details className="rounded-xl border border-[#C5A265]/35 bg-[#F4ECDC]/70 p-2.5 text-[11px]">
            <summary className="cursor-pointer select-none font-medium text-[#7A6347]">
              已移除角色的旧档（{bookcaseData.orphanedSessions.length}）
            </summary>
            <div className="mt-2 space-y-1">
              {bookcaseData.orphanedSessions.map((s) => {
                const isConfirmingDel = confirmDeleteSessionId === s.id;
                return (
                  <div
                    key={s.id}
                    className="flex items-center gap-1.5 rounded-lg border border-[#DFCFAF] bg-[#FAF5E9] px-2.5 py-1.5"
                  >
                    <button
                      type="button"
                      onClick={() => void onSelectSession(s.id)}
                      className="min-w-0 flex-1 text-left cursor-pointer"
                    >
                      <div className="truncate font-medium text-[#2F231D]">{s.title}</div>
                      <div className="text-[10px] text-[#7D6C5C]">共 {s.turnCount} 幕</div>
                    </button>
                    {isConfirmingDel ? (
                      <div
                        className="flex shrink-0 items-center gap-1"
                        onClick={(e) => e.stopPropagation()}
                      >
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            void onDeleteSession(s.id);
                          }}
                          className="shrink-0 rounded bg-[#8E2D2D] px-1.5 py-0.5 text-[10px] text-[#FFF8EC] hover:bg-[#742222] cursor-pointer"
                        >
                          确认删
                        </button>
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            setConfirmDeleteSessionId(null);
                          }}
                          className="shrink-0 rounded border border-[#D4C2A2] bg-[#FAF5EA] px-1 py-0.5 text-[10px] text-[#6B5A48] cursor-pointer"
                        >
                          取消
                        </button>
                      </div>
                    ) : (
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          setConfirmDeleteSessionId(s.id);
                        }}
                        className="shrink-0 rounded px-1.5 py-0.5 text-[10px] text-[#8E6F42] hover:text-[#8E2D2D] cursor-pointer"
                      >
                        删除
                      </button>
                    )}
                  </div>
                );
              })}
            </div>
          </details>
        )}
      </div>
    </aside>
  );
};
