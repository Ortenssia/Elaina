import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  fileToBase64,
  theaterApi,
  type TheaterCharacterCard,
  type TheaterSession,
  type TheaterSessionSummary,
  type TheaterStateSnapshot,
  type TheaterTurn,
  type TheaterVoiceBinding,
  type TheaterWeatherKind,
} from "../../../Service/theaterApi";
import { analyzeCardCompatibility } from "../cardCompatibility";
import {
  classifyCardOpenings,
  pickRecommendedDefaultGreetingIndex,
} from "../openingGreetings";
import { theaterFoley } from "../theaterFoley";
import {
  loadTheaterReadingMemory,
  restoreSavedPageIndex,
  saveTheaterReadingMemory,
} from "../theaterReadingHelpers";
import { theaterStreamStore } from "./theaterStreamStore";

const activeSlashCountBySession = new Map<string, number>();

export function markTheaterSlashRunning(
  sessionId: string | null | undefined,
  running: boolean,
): void {
  const key = sessionId || "__global__";
  const prev = activeSlashCountBySession.get(key) ?? 0;
  if (running) {
    activeSlashCountBySession.set(key, prev + 1);
  } else if (prev <= 1) {
    activeSlashCountBySession.delete(key);
  } else {
    activeSlashCountBySession.set(key, prev - 1);
  }
}

function isTheaterSlashRunning(sessionId?: string | null): boolean {
  if (sessionId) {
    return (activeSlashCountBySession.get(sessionId) ?? 0) > 0;
  }
  return activeSlashCountBySession.size > 0;
}

export interface LoadTheaterStateOptions {
  clearCardCache?: boolean;
  preferSyncedNonEmpty?: boolean;
}

export interface TheaterWarmModuleCache {
  snapshot: TheaterStateSnapshot | null;
  cards: TheaterCharacterCard[];
  sessions: TheaterSessionSummary[];
  activeSession: TheaterSession | null;
  fullCardsById: Map<string, TheaterCharacterCard>;
}

export function createTheaterWarmCache(): TheaterWarmModuleCache {
  return {
    snapshot: null,
    cards: [],
    sessions: [],
    activeSession: null,
    fullCardsById: new Map(),
  };
}

function mergeSlimCardsWithCache(
  warmCache: TheaterWarmModuleCache,
  incomingCards: TheaterCharacterCard[],
): TheaterCharacterCard[] {
  return incomingCards.map((card) => {
    if (!card.isSummary) {
      warmCache.fullCardsById.set(card.id, card);
      return card;
    }
    const cachedFull = warmCache.fullCardsById.get(card.id);
    if (cachedFull) {
      return {
        ...cachedFull,
        name: card.name,
        characterVersion: card.characterVersion ?? cachedFull.characterVersion,
        tags: card.tags,
        avatarPath: card.avatarPath ?? cachedFull.avatarPath,
        memoryScope: card.memoryScope,
        linkedWorldbooks: card.linkedWorldbooks ?? cachedFull.linkedWorldbooks,
        lorebookCount: card.lorebookCount ?? cachedFull.lorebook.length,
        regexCount: card.regexCount ?? cachedFull.regexScripts?.length ?? 0,
        tavernHelperScriptCount:
          card.tavernHelperScriptCount ?? cachedFull.tavernHelperScripts?.length ?? 0,
        alternateGreetingCount:
          card.alternateGreetingCount ?? cachedFull.alternateGreetings?.length ?? 0,
        hasTavernFrontend: card.hasTavernFrontend ?? cachedFull.hasTavernFrontend,
        summaryPreview: card.summaryPreview ?? cachedFull.summaryPreview,
        isSummary: false,
      };
    }
    return card;
  });
}

export interface UseTheaterSessionControllerParams {
  warmCache: TheaterWarmModuleCache;
  fetchInitialBundle?: (
    speculativeCardId: string | null,
    speculativeSessionId?: string,
  ) => Promise<[TheaterStateSnapshot, TheaterSession | null]>;
  activeCardIdRef: React.MutableRefObject<string | null>;
  activeSessionIdRef: React.MutableRefObject<string | null>;
  prefetchCacheRef: React.MutableRefObject<Map<string, Promise<string | null>>>;
  sendingRef: React.MutableRefObject<boolean>;
  slashRunningRef?: React.MutableRefObject<boolean>;
  sending: boolean;
  drawerOpen: boolean;
  viewingPageIndex: number | null;
  setDrawerOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setStreamingTurn: React.Dispatch<React.SetStateAction<TheaterTurn | null>>;
  setLiveAtmosphere: React.Dispatch<
    React.SetStateAction<{
      lighting?: string | null;
      bgmMood?: string | null;
      weather?: TheaterWeatherKind;
    } | null>
  >;
  setViewingPageIndex: React.Dispatch<React.SetStateAction<number | null>>;
  setBeatIndex: React.Dispatch<React.SetStateAction<number>>;
  onBeforeSessionSwitch?: () => void;
  stopAudioAndLease: () => void;
  triggerPageFlip: (mode: "chapter" | "chapter-back" | "leaf", withSound?: boolean) => void;
  showNotice: (msg: string) => void;
}

/**
 * Owns Theater catalog/session/card lifecycle: warm-cache hydration, deduplicated on-demand
 * full-card loading, monotonic `sessionLoadSeqRef` race guarding for rapid session/card switches,
 * real `prefetchCacheRef.clear()` cleanup on session transitions, and card/session CRUD.
 */
export function useTheaterSessionController({
  warmCache,
  fetchInitialBundle,
  activeCardIdRef,
  activeSessionIdRef,
  prefetchCacheRef,
  sendingRef,
  slashRunningRef,
  sending,
  drawerOpen,
  viewingPageIndex,
  setDrawerOpen,
  setStreamingTurn,
  setLiveAtmosphere,
  setViewingPageIndex,
  setBeatIndex,
  onBeforeSessionSwitch,
  stopAudioAndLease,
  triggerPageFlip,
  showNotice,
}: UseTheaterSessionControllerParams) {
  const [theaterSnapshot, setTheaterSnapshot] = useState<TheaterStateSnapshot | null>(
    () => warmCache.snapshot,
  );
  const [cards, setCards] = useState<TheaterCharacterCard[]>(() => warmCache.cards);
  const [sessions, setSessions] = useState<TheaterSessionSummary[]>(() => warmCache.sessions);
  const [activeSession, setActiveSession] = useState<TheaterSession | null>(
    () => warmCache.activeSession,
  );

  const [editingVoiceCardId, setEditingVoiceCardId] = useState<string | null>(null);
  const [confirmDeleteSessionId, setConfirmDeleteSessionId] = useState<string | null>(null);
  const [confirmDeleteCardId, setConfirmDeleteCardId] = useState<string | null>(null);
  const [expandedCardIds, setExpandedCardIds] = useState<Record<string, boolean>>({});
  const [renamingSessionId, setRenamingSessionId] = useState<string | null>(null);
  const [renameSessionDraft, setRenameSessionDraft] = useState("");
  const [voiceDraftMode, setVoiceDraftMode] = useState<"default" | "gpt-sovits-v5turbo">("default");
  const [voiceDraftModel, setVoiceDraftModel] = useState("");
  const [voiceDraftLang, setVoiceDraftLang] = useState("ja");
  const [voiceDraftRefAudio, setVoiceDraftRefAudio] = useState("");
  const [greetingSelections, setGreetingSelections] = useState<Record<string, number>>({});

  const cardsRef = useRef<TheaterCharacterCard[]>(cards);
  cardsRef.current = cards;
  const fullCardInFlightRef = useRef<Map<string, Promise<TheaterCharacterCard | null>>>(new Map());
  const sessionLoadSeqRef = useRef<number>(0);
  const prevSessionIdForPrefetchRef = useRef<string | null>(activeSession?.id ?? null);
  const onBeforeSessionSwitchRef = useRef(onBeforeSessionSwitch);
  onBeforeSessionSwitchRef.current = onBeforeSessionSwitch;

  // Keep `activeSessionIdRef` synchronized for event handlers & async callbacks.
  activeSessionIdRef.current = activeSession?.id ?? null;

  const activeCard = useMemo(() => {
    if (activeSession) {
      return cards.find((c) => c.id === activeSession.cardId) ?? null;
    }
    return cards[0] ?? null;
  }, [cards, activeSession]);
  const missingActiveCard = Boolean(activeSession && !activeCard);
  activeCardIdRef.current = activeCard?.id ?? null;

  // Keep external stream store scoped to the active session before browser paint.
  useLayoutEffect(() => {
    theaterStreamStore.setActiveSession(activeSession?.id ?? null);
  }, [activeSession?.id]);

  // Real session-change prefetch cache cleanup (tracked with a dedicated ref updated only inside effect).
  useEffect(() => {
    const nextId = activeSession?.id ?? null;
    if (
      prevSessionIdForPrefetchRef.current &&
      prevSessionIdForPrefetchRef.current !== nextId
    ) {
      prefetchCacheRef.current.clear();
    }
    prevSessionIdForPrefetchRef.current = nextId;
  }, [activeSession?.id, prefetchCacheRef]);

  const applySlimSnapshot = useCallback(
    (rawState: TheaterStateSnapshot) => {
      const mergedCards = mergeSlimCardsWithCache(warmCache, rawState.cards ?? []);
      const mergedSnapshot: TheaterStateSnapshot = {
        ...rawState,
        cards: mergedCards,
      };
      warmCache.snapshot = mergedSnapshot;
      warmCache.cards = mergedCards;
      warmCache.sessions = rawState.sessions;
      setTheaterSnapshot(mergedSnapshot);
      setCards(mergedCards);
      setSessions(rawState.sessions);
      return mergedSnapshot;
    },
    [warmCache],
  );

  const ensureFullCard = useCallback(
    async (cardId: string, force = false): Promise<TheaterCharacterCard | null> => {
      if (!cardId) return null;
      if (!force) {
        const cached = warmCache.fullCardsById.get(cardId);
        if (cached && !cached.isSummary) return cached;
        const local = cardsRef.current.find((c) => c.id === cardId);
        if (local && !local.isSummary) {
          warmCache.fullCardsById.set(cardId, local);
          return local;
        }
      }
      const existingPromise = fullCardInFlightRef.current.get(cardId);
      if (existingPromise) return existingPromise;

      const req = theaterApi
        .getCard(cardId)
        .then((fullCard) => {
          const normalized: TheaterCharacterCard = { ...fullCard, isSummary: false };
          warmCache.fullCardsById.set(cardId, normalized);
          setCards((prev) => {
            const next = prev.map((c) => (c.id === cardId ? normalized : c));
            warmCache.cards = next;
            return next;
          });
          setTheaterSnapshot((prev) => {
            if (!prev) return prev;
            const nextSnap: TheaterStateSnapshot = {
              ...prev,
              cards: prev.cards.map((c) => (c.id === cardId ? normalized : c)),
            };
            warmCache.snapshot = nextSnap;
            return nextSnap;
          });
          return normalized;
        })
        .catch(() => cardsRef.current.find((c) => c.id === cardId) ?? null)
        .finally(() => {
          fullCardInFlightRef.current.delete(cardId);
        });
      fullCardInFlightRef.current.set(cardId, req);
      return req;
    },
    [warmCache],
  );

  // Automatically hydrate activeCard whenever a session points at a slim summary card.
  useEffect(() => {
    if (activeCard?.id && activeCard.isSummary) {
      void ensureFullCard(activeCard.id);
    }
  }, [activeCard?.id, activeCard?.isSummary, ensureFullCard]);

  // Persist last opened session, card ID & reading page index so reopening returns seamlessly.
  useEffect(() => {
    if (!activeSession?.id) return;
    warmCache.activeSession = activeSession;
    const sid = activeSession.id;
    const cid = activeSession.cardId ?? null;
    saveTheaterReadingMemory((prev) => ({
      lastSessionId: sid,
      lastCardId: cid,
      pageBySession: {
        ...prev.pageBySession,
        [sid]: viewingPageIndex,
      },
    }));
  }, [activeSession, viewingPageIndex, warmCache]);

  // Auto-expand the active character card whenever the drawer opens.
  useEffect(() => {
    if (!drawerOpen || !activeSession?.cardId) return;
    setExpandedCardIds((prev) => ({ ...prev, [activeSession.cardId]: true }));
  }, [drawerOpen, activeSession?.cardId]);

  const isTurnBusy = useCallback(
    () =>
      Boolean(
        sendingRef.current ||
          slashRunningRef?.current ||
          isTheaterSlashRunning(activeSessionIdRef.current),
      ),
    [activeSessionIdRef, sendingRef, slashRunningRef],
  );

  const invalidateWarmCardCache = useCallback(() => {
    warmCache.fullCardsById.clear();
  }, [warmCache]);

  const refreshTheaterCatalog = useCallback(async () => {
    const state = await theaterApi.getState({
      slim: true,
      activeCardId: activeCardIdRef.current,
    });
    // Clear cached non-active full cards so edits made in Workshop/Codex never serve stale entries;
    // the active card itself arrives fresh (`isSummary: false`) in this very `state` snapshot.
    warmCache.fullCardsById.clear();
    applySlimSnapshot(state);
  }, [activeCardIdRef, applySlimSnapshot, warmCache]);

  const loadState = useCallback(
    async (
      selectSessionIdOrOptions?: string | LoadTheaterStateOptions,
      optionsArg?: LoadTheaterStateOptions,
    ) => {
      const selectSessionId =
        typeof selectSessionIdOrOptions === "string" ? selectSessionIdOrOptions : undefined;
      const options =
        typeof selectSessionIdOrOptions === "object" && selectSessionIdOrOptions !== null
          ? selectSessionIdOrOptions
          : optionsArg;
      const loadSeq = ++sessionLoadSeqRef.current;
      try {
        const readingMem = loadTheaterReadingMemory();
        const speculativeSessionId = selectSessionId ?? readingMem.lastSessionId ?? undefined;
        const speculativeCardId =
          readingMem.lastCardId ?? activeCardIdRef.current ?? warmCache.activeSession?.cardId ?? null;

        const [rawState, speculativeSession] = fetchInitialBundle
          ? await fetchInitialBundle(speculativeCardId, speculativeSessionId)
          : await Promise.all([
              theaterApi.getState({ slim: true, activeCardId: speculativeCardId }),
              speculativeSessionId
                ? theaterApi.getSession(speculativeSessionId).catch(() => null)
                : Promise.resolve(null),
            ]);
        if (loadSeq !== sessionLoadSeqRef.current) return;
        if (options?.clearCardCache) {
          warmCache.fullCardsById.clear();
        }
        const state = applySlimSnapshot(rawState);
        // Never swap activeSession or wipe streamingTurn while a turn/slash command is active.
        if (isTurnBusy()) return;

        const rememberedExists =
          readingMem.lastSessionId &&
          state.sessions.some((s) => s.id === readingMem.lastSessionId)
            ? readingMem.lastSessionId
            : undefined;
        const sortedByRecent = [...state.sessions].sort((a, b) => {
          const dt = Date.parse(b.updatedAt || "") - Date.parse(a.updatedAt || "");
          if (Number.isFinite(dt) && dt !== 0) return dt;
          return b.turnCount - a.turnCount;
        });
        const mostRecentlyActive = sortedByRecent[0]?.id;
        const syncedNonEmptyId = options?.preferSyncedNonEmpty
          ? sortedByRecent.find(
              (s) =>
                s.id !== activeSessionIdRef.current &&
                (s.turnCount > 1 || s.cardId !== "companion.elaina"),
            )?.id
          : undefined;
        const targetId =
          selectSessionId ??
          syncedNonEmptyId ??
          rememberedExists ??
          mostRecentlyActive ??
          state.sessions[0]?.id;

        if (targetId) {
          const loaded =
            speculativeSession && speculativeSession.id === targetId
              ? speculativeSession
              : await theaterApi.getSession(targetId);
          if (loadSeq !== sessionLoadSeqRef.current || isTurnBusy()) return;
          if (activeSessionIdRef.current && activeSessionIdRef.current !== loaded.id) {
            prefetchCacheRef.current.clear();
          }
          warmCache.activeSession = loaded;
          activeSessionIdRef.current = loaded.id;
          activeCardIdRef.current = loaded.cardId ?? null;
          theaterStreamStore.setActiveSession(loaded.id);
          setActiveSession(loaded);
          setStreamingTurn(null);
          setLiveAtmosphere(null);
          setViewingPageIndex(selectSessionId ? null : restoreSavedPageIndex(loaded));
          setBeatIndex(0);
          const matchedCard = state.cards.find((c) => c.id === loaded.cardId);
          if (matchedCard?.isSummary) {
            void ensureFullCard(loaded.cardId);
          }
        } else if (state.cards.length > 0) {
          const created = await theaterApi.createSession(state.cards[0].id);
          if (loadSeq !== sessionLoadSeqRef.current || isTurnBusy()) return;
          prefetchCacheRef.current.clear();
          warmCache.activeSession = created;
          activeSessionIdRef.current = created.id;
          activeCardIdRef.current = created.cardId ?? null;
          theaterStreamStore.setActiveSession(created.id);
          setActiveSession(created);
          setStreamingTurn(null);
          setLiveAtmosphere(null);
          setViewingPageIndex(null);
          setBeatIndex(0);
          const refreshed = await theaterApi.getState({
            slim: true,
            activeCardId: state.cards[0].id,
          });
          if (loadSeq !== sessionLoadSeqRef.current) return;
          applySlimSnapshot(refreshed);
        }
      } catch (err) {
        if (loadSeq === sessionLoadSeqRef.current) {
          showNotice(`冒险谭载入失败：${String(err)}`);
        }
      }
    },
    [
      activeCardIdRef,
      activeSessionIdRef,
      applySlimSnapshot,
      ensureFullCard,
      fetchInitialBundle,
      isTurnBusy,
      prefetchCacheRef,
      setBeatIndex,
      setLiveAtmosphere,
      setStreamingTurn,
      setViewingPageIndex,
      showNotice,
      warmCache,
    ],
  );

  const handleSelectSession = useCallback(
    async (sessionId: string) => {
      setConfirmDeleteSessionId(null);
      setRenamingSessionId(null);
      if (activeSession?.id === sessionId) {
        setDrawerOpen(false);
        return;
      }
      if (isTurnBusy()) {
        showNotice("当前篇章正在推演，请先停笔或等待本轮完成后再切换篇章");
        return;
      }
      const loadSeq = ++sessionLoadSeqRef.current;
      try {
        const targetSummary = sessions.find((s) => s.id === sessionId);
        const [loaded] = await Promise.all([
          theaterApi.getSession(sessionId),
          targetSummary?.cardId ? ensureFullCard(targetSummary.cardId) : Promise.resolve(null),
        ]);
        if (loadSeq !== sessionLoadSeqRef.current || isTurnBusy()) return;
        stopAudioAndLease();
        if (loaded.cardId && loaded.cardId !== targetSummary?.cardId) {
          void ensureFullCard(loaded.cardId);
        }
        prefetchCacheRef.current.clear();
        activeSessionIdRef.current = loaded.id;
        activeCardIdRef.current = loaded.cardId ?? null;
        theaterStreamStore.setActiveSession(loaded.id);
        theaterStreamStore.reset(loaded.id);
        warmCache.activeSession = loaded;
        setStreamingTurn(null);
        setLiveAtmosphere(null);
        onBeforeSessionSwitchRef.current?.();
        setActiveSession(loaded);
        setViewingPageIndex(restoreSavedPageIndex(loaded));
        setBeatIndex(0);
        setDrawerOpen(false);
        triggerPageFlip("chapter", true);
      } catch (err) {
        if (loadSeq === sessionLoadSeqRef.current) {
          showNotice(`翻阅篇章失败：${String(err)}`);
        }
      }
    },
    [
      activeCardIdRef,
      activeSession?.id,
      activeSessionIdRef,
      ensureFullCard,
      isTurnBusy,
      prefetchCacheRef,
      sessions,
      setBeatIndex,
      setDrawerOpen,
      setLiveAtmosphere,
      setStreamingTurn,
      setViewingPageIndex,
      showNotice,
      stopAudioAndLease,
      triggerPageFlip,
      warmCache,
    ],
  );

  const handleRenameSession = useCallback(
    async (sessionId: string) => {
      const nextTitle = renameSessionDraft.trim();
      if (!nextTitle) {
        showNotice("篇章标题不能为空");
        return;
      }
      try {
        theaterFoley.playClick("soft");
        const updated = await theaterApi.updateSettings(sessionId, { title: nextTitle });
        if (activeSession?.id === sessionId) {
          setActiveSession(updated);
        }
        await refreshTheaterCatalog();
        setRenamingSessionId(null);
        showNotice("已更新篇章标题");
      } catch (err) {
        showNotice(`重命名失败：${String(err)}`);
      }
    },
    [renameSessionDraft, activeSession?.id, refreshTheaterCatalog, showNotice],
  );

  const handleCreateSessionForCard = useCallback(
    async (cardId: string, greetingIndexOverride?: number) => {
      if (isTurnBusy() || sending) {
        showNotice("当前篇章正在推演，请先停笔或等待本轮完成后再新开篇章");
        return;
      }
      const loadSeq = ++sessionLoadSeqRef.current;
      let targetCard = cards.find((c) => c.id === cardId) ?? null;
      if (targetCard?.isSummary) {
        targetCard = (await ensureFullCard(cardId)) ?? targetCard;
        if (loadSeq !== sessionLoadSeqRef.current || isTurnBusy()) return;
      }
      const recommendedIdx = targetCard
        ? pickRecommendedDefaultGreetingIndex(classifyCardOpenings(targetCard))
        : 0;
      const selectedGreetingIdx =
        greetingIndexOverride !== undefined
          ? greetingIndexOverride
          : (greetingSelections[cardId] ?? recommendedIdx);
      try {
        const created = await theaterApi.createSession(
          cardId,
          undefined,
          selectedGreetingIdx > 0 ? selectedGreetingIdx : undefined,
        );
        if (loadSeq !== sessionLoadSeqRef.current || isTurnBusy()) return;
        stopAudioAndLease();
        prefetchCacheRef.current.clear();
        activeSessionIdRef.current = created.id;
        activeCardIdRef.current = created.cardId ?? null;
        theaterStreamStore.setActiveSession(created.id);
        theaterStreamStore.reset(created.id);
        warmCache.activeSession = created;
        setStreamingTurn(null);
        setLiveAtmosphere(null);
        onBeforeSessionSwitchRef.current?.();
        setActiveSession(created);
        setViewingPageIndex(null);
        setBeatIndex(0);
        const state = await theaterApi.getState({ slim: true, activeCardId: cardId });
        if (loadSeq !== sessionLoadSeqRef.current) return;
        applySlimSnapshot(state);
        setExpandedCardIds((prev) => ({ ...prev, [cardId]: true }));
        setDrawerOpen(false);
        triggerPageFlip("chapter", true);
        if (
          greetingIndexOverride === undefined &&
          greetingSelections[cardId] === undefined &&
          recommendedIdx > 0
        ) {
          showNotice(
            `已自动跳过仅占位符的首条开场白，直接以第 ${recommendedIdx + 1} 条正文开局`,
          );
        }
      } catch (err) {
        if (loadSeq === sessionLoadSeqRef.current) {
          showNotice(`新开篇章失败：${String(err)}`);
        }
      }
    },
    [
      activeCardIdRef,
      activeSessionIdRef,
      isTurnBusy,
      sending,
      cards,
      greetingSelections,
      ensureFullCard,
      stopAudioAndLease,
      prefetchCacheRef,
      warmCache,
      setStreamingTurn,
      setLiveAtmosphere,
      setViewingPageIndex,
      setBeatIndex,
      applySlimSnapshot,
      setDrawerOpen,
      triggerPageFlip,
      showNotice,
    ],
  );

  const handleHotPlaytestCard = useCallback(
    async (card: TheaterCharacterCard): Promise<boolean> => {
      if (isTurnBusy() || sending) {
        showNotice("当前篇章正在推演，请先停笔或等待本轮完成后再开启热试玩");
        return false;
      }
      const loadSeq = ++sessionLoadSeqRef.current;
      try {
        const created = await theaterApi.createSession(card.id);
        if (loadSeq !== sessionLoadSeqRef.current || isTurnBusy()) return false;
        stopAudioAndLease();
        prefetchCacheRef.current.clear();
        activeSessionIdRef.current = created.id;
        activeCardIdRef.current = created.cardId ?? null;
        theaterStreamStore.setActiveSession(created.id);
        theaterStreamStore.reset(created.id);
        warmCache.activeSession = created;
        setStreamingTurn(null);
        setLiveAtmosphere(null);
        onBeforeSessionSwitchRef.current?.();
        setActiveSession(created);
        setViewingPageIndex(null);
        setBeatIndex(0);
        const state = await theaterApi.getState({ slim: true, activeCardId: card.id });
        if (loadSeq === sessionLoadSeqRef.current) {
          applySlimSnapshot(state);
        }
        triggerPageFlip("chapter", true);
        showNotice(`已用草稿「${card.name}」开启热试玩篇章`);
        return true;
      } catch (err) {
        if (loadSeq === sessionLoadSeqRef.current) {
          showNotice(`热试玩开启失败：${String(err)}`);
        }
        return false;
      }
    },
    [
      activeCardIdRef,
      activeSessionIdRef,
      applySlimSnapshot,
      isTurnBusy,
      prefetchCacheRef,
      sending,
      setBeatIndex,
      setLiveAtmosphere,
      setStreamingTurn,
      setViewingPageIndex,
      showNotice,
      stopAudioAndLease,
      triggerPageFlip,
      warmCache,
    ],
  );

  const deleteSession = useCallback(
    async (sessionId: string) => {
      const deletingActive = activeSessionIdRef.current === sessionId;
      if (deletingActive && isTurnBusy()) {
        setConfirmDeleteSessionId(null);
        showNotice("当前篇章正在生成中，请先停笔再删除");
        return;
      }
      const loadSeq = deletingActive ? ++sessionLoadSeqRef.current : sessionLoadSeqRef.current;
      try {
        theaterFoley.playClick("soft");
        await theaterApi.deleteSession(sessionId);
        setConfirmDeleteSessionId(null);
        theaterStreamStore.reset(sessionId);
        const state = await theaterApi.getState({
          slim: true,
          activeCardId: activeCardIdRef.current,
        });
        applySlimSnapshot(state);
        if (deletingActive) {
          if (loadSeq !== sessionLoadSeqRef.current || isTurnBusy()) return;
          stopAudioAndLease();
          prefetchCacheRef.current.clear();
          setStreamingTurn(null);
          setLiveAtmosphere(null);
          onBeforeSessionSwitchRef.current?.();
          setViewingPageIndex(null);
          setBeatIndex(0);
          if (state.sessions.length > 0) {
            const next = await theaterApi.getSession(state.sessions[0].id);
            if (loadSeq !== sessionLoadSeqRef.current || isTurnBusy()) return;
            warmCache.activeSession = next;
            activeSessionIdRef.current = next.id;
            activeCardIdRef.current = next.cardId ?? null;
            theaterStreamStore.setActiveSession(next.id);
            setActiveSession(next);
          } else if (state.cards.length > 0) {
            const created = await theaterApi.createSession(state.cards[0].id);
            if (loadSeq !== sessionLoadSeqRef.current || isTurnBusy()) return;
            warmCache.activeSession = created;
            activeSessionIdRef.current = created.id;
            activeCardIdRef.current = created.cardId ?? null;
            theaterStreamStore.setActiveSession(created.id);
            setActiveSession(created);
            const refreshed = await theaterApi.getState({
              slim: true,
              activeCardId: state.cards[0].id,
            });
            if (loadSeq !== sessionLoadSeqRef.current) return;
            applySlimSnapshot(refreshed);
          } else {
            warmCache.activeSession = null;
            activeSessionIdRef.current = null;
            activeCardIdRef.current = null;
            theaterStreamStore.setActiveSession(null);
            setActiveSession(null);
          }
        }
        showNotice("已删除篇章存档");
      } catch (err) {
        showNotice(`删除篇章失败：${String(err)}`);
      }
    },
    [
      activeSessionIdRef,
      activeCardIdRef,
      applySlimSnapshot,
      isTurnBusy,
      stopAudioAndLease,
      prefetchCacheRef,
      setStreamingTurn,
      setLiveAtmosphere,
      setViewingPageIndex,
      setBeatIndex,
      warmCache,
      showNotice,
    ],
  );

  const handleDeleteCard = useCallback(
    async (cardId: string) => {
      if ((sending || isTurnBusy()) && activeSession?.cardId === cardId) {
        setConfirmDeleteCardId(null);
        showNotice("当前角色卡的篇章正在生成中，请先停笔再移除");
        return;
      }
      try {
        theaterFoley.playClick("soft");
        await theaterApi.deleteCard(cardId);
        warmCache.fullCardsById.delete(cardId);
        setConfirmDeleteCardId(null);
        if (editingVoiceCardId === cardId) setEditingVoiceCardId(null);
        const state = await theaterApi.getState({
          slim: true,
          activeCardId: activeCardIdRef.current,
        });
        applySlimSnapshot(state);
        showNotice("已移除该角色卡（已有篇章存档不受影响）");
      } catch (err) {
        showNotice(`删除角色卡失败：${String(err)}`);
      }
    },
    [
      sending,
      isTurnBusy,
      activeSession?.cardId,
      warmCache,
      editingVoiceCardId,
      activeCardIdRef,
      applySlimSnapshot,
      showNotice,
    ],
  );

  const handleImportFiles = useCallback(
    async (files: FileList | null) => {
      if (!files || files.length === 0) return;
      if (isTurnBusy()) {
        showNotice("当前篇章正在推演，请先停笔或等待本轮完成后再导入角色卡");
        return;
      }
      const file = files[0];
      const loadSeq = ++sessionLoadSeqRef.current;
      try {
        const b64 = await fileToBase64(file);
        const card = await theaterApi.importCard(b64);
        warmCache.fullCardsById.set(card.id, { ...card, isSummary: false });
        const compat = analyzeCardCompatibility(card);
        const session = await theaterApi.createSession(
          card.id,
          undefined,
          compat.recommendedGreetingIndex > 0 ? compat.recommendedGreetingIndex : undefined,
        );
        const state = await theaterApi.getState({ slim: true, activeCardId: card.id });
        applySlimSnapshot(state);
        if (loadSeq !== sessionLoadSeqRef.current || isTurnBusy()) return;
        stopAudioAndLease();
        prefetchCacheRef.current.clear();
        warmCache.activeSession = session;
        activeSessionIdRef.current = session.id;
        activeCardIdRef.current = session.cardId ?? null;
        theaterStreamStore.setActiveSession(session.id);
        theaterStreamStore.reset(session.id);
        setActiveSession(session);
        setStreamingTurn(null);
        setLiveAtmosphere(null);
        onBeforeSessionSwitchRef.current?.();
        setViewingPageIndex(null);
        setBeatIndex(0);
        setDrawerOpen(false);
        triggerPageFlip("chapter", true);
        const spritePart =
          card.visualKind === "portrait_sprites"
            ? `（${Object.keys(card.expressionSprites ?? {}).length} 张表情差分）`
            : "";
        showNotice(
          `已导入「${card.name}」${spritePart} · ${compat.badgeLabel}：${compat.summary}`,
        );
      } catch (err) {
        showNotice(`角色卡导入失败：${String(err)}`);
      }
    },
    [
      activeCardIdRef,
      activeSessionIdRef,
      isTurnBusy,
      warmCache,
      applySlimSnapshot,
      stopAudioAndLease,
      prefetchCacheRef,
      setStreamingTurn,
      setLiveAtmosphere,
      setViewingPageIndex,
      setBeatIndex,
      setDrawerOpen,
      triggerPageFlip,
      showNotice,
    ],
  );

  const handleToggleMemoryScope = useCallback(async () => {
    if (!activeSession) return;
    theaterFoley.playClick("soft");
    const nextScope =
      activeSession.memoryScope === "isolated" ? "companion_shared" : "isolated";
    try {
      const updated = await theaterApi.updateSettings(activeSession.id, {
        memoryScope: nextScope,
      });
      setActiveSession(updated);
      showNotice(
        nextScope === "companion_shared"
          ? "已切换为与主伴侣共享记忆（仅读取；回流需单独开启）"
          : "已切换为严格记忆隔离",
      );
    } catch (err) {
      showNotice(String(err));
    }
  }, [activeSession, showNotice]);

  const handleToggleFlowback = useCallback(async () => {
    if (!activeSession) return;
    theaterFoley.playClick("soft");
    try {
      const updated = await theaterApi.updateSettings(activeSession.id, {
        flowbackOptIn: !activeSession.flowbackOptIn,
      });
      setActiveSession(updated);
      showNotice(
        updated.flowbackOptIn ? "已开启篇章记忆回流至主伴侣" : "已关闭篇章记忆回流",
      );
    } catch (err) {
      showNotice(String(err));
    }
  }, [activeSession, showNotice]);

  const handleCardUpdated = useCallback(
    (nextCard: TheaterCharacterCard) => {
      const normalized: TheaterCharacterCard = nextCard.isSummary
        ? nextCard
        : { ...nextCard, isSummary: false };
      if (!normalized.isSummary) {
        warmCache.fullCardsById.set(normalized.id, normalized);
      }
      setCards((prev) => {
        const exists = prev.some((c) => c.id === normalized.id);
        const next = exists
          ? prev.map((c) => (c.id === normalized.id ? normalized : c))
          : [...prev, normalized];
        warmCache.cards = next;
        return next;
      });
      setTheaterSnapshot((prev) => {
        if (!prev) return prev;
        const existingCards = prev.cards ?? [];
        const exists = existingCards.some((c) => c.id === normalized.id);
        const nextCards = exists
          ? existingCards.map((c) => (c.id === normalized.id ? normalized : c))
          : [...existingCards, normalized];
        const nextSnap: TheaterStateSnapshot = {
          ...prev,
          cards: nextCards,
        };
        warmCache.snapshot = nextSnap;
        return nextSnap;
      });
    },
    [warmCache],
  );

  const handleSaveCardVoice = useCallback(
    async (cardId: string) => {
      theaterFoley.playClick("brass");
      try {
        const binding: TheaterVoiceBinding | null =
          voiceDraftMode === "default" && !voiceDraftRefAudio.trim()
            ? null
            : {
                provider: voiceDraftMode === "default" ? null : voiceDraftMode,
                model: voiceDraftModel.trim() || "default",
                language: voiceDraftLang,
                refAudioPath: voiceDraftRefAudio.trim() || null,
              };
        const updated = await theaterApi.updateCardVoice(cardId, binding);
        handleCardUpdated(updated);
        setEditingVoiceCardId(null);
        prefetchCacheRef.current.clear();
        showNotice(
          binding
            ? `已更新「${updated.name}」的剧场声线绑定`
            : `已恢复「${updated.name}」为默认声线`,
        );
      } catch (err) {
        showNotice(`声线绑定保存失败：${String(err)}`);
      }
    },
    [
      voiceDraftMode,
      voiceDraftModel,
      voiceDraftLang,
      voiceDraftRefAudio,
      handleCardUpdated,
      prefetchCacheRef,
      showNotice,
    ],
  );

  return {
    theaterSnapshot,
    setTheaterSnapshot,
    cards,
    setCards,
    sessions,
    setSessions,
    activeSession,
    setActiveSession,
    activeCard,
    missingActiveCard,
    sessionLoadSeqRef,
    applySlimSnapshot,
    ensureFullCard,
    invalidateWarmCardCache,
    loadState,
    refreshTheaterCatalog,
    handleSelectSession,
    handleRenameSession,
    handleCreateSessionForCard,
    handleHotPlaytestCard,
    deleteSession,
    handleDeleteCard,
    handleImportFiles,
    handleToggleMemoryScope,
    handleToggleFlowback,
    handleSaveCardVoice,
    handleCardUpdated,
    editingVoiceCardId,
    setEditingVoiceCardId,
    confirmDeleteSessionId,
    setConfirmDeleteSessionId,
    confirmDeleteCardId,
    setConfirmDeleteCardId,
    expandedCardIds,
    setExpandedCardIds,
    renamingSessionId,
    setRenamingSessionId,
    renameSessionDraft,
    setRenameSessionDraft,
    voiceDraftMode,
    setVoiceDraftMode,
    voiceDraftModel,
    setVoiceDraftModel,
    voiceDraftLang,
    setVoiceDraftLang,
    voiceDraftRefAudio,
    setVoiceDraftRefAudio,
    greetingSelections,
    setGreetingSelections,
  };
}
